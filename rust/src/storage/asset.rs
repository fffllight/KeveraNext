use rusqlite::{Connection, OptionalExtension, Transaction};

use super::{Storage, StorageExclusiveGuard};
use crate::{asset::Asset, error::CoreError};

impl Storage {
    pub fn get_asset(&self, id: &str) -> Result<Option<Asset>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin
             FROM assets WHERE id = ?1",
        )?;
        let mut rows = statement.query_map([id], |row| {
            let byte_size: i64 = row.get(2)?;
            let width: i64 = row.get(3)?;
            let height: i64 = row.get(4)?;
            let origin_str: String = row.get(9)?;
            let origin = match origin_str.as_str() {
                "generated" => crate::asset::AssetOrigin::Generated,
                _ => crate::asset::AssetOrigin::Upload,
            };
            Ok(Asset {
                id: row.get(0)?,
                mime_type: row.get(1)?,
                byte_size: byte_size as u64,
                width: width as u32,
                height: height as u32,
                sha256: row.get(5)?,
                relative_path: row.get(6)?,
                original_file_name: row.get(7)?,
                created_at_ms: row.get(8)?,
                origin,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn list_all_canonical_assets(&self) -> Result<Vec<Asset>, CoreError> {
        let connection = self.lock()?;
        list_all_canonical_assets_in(&connection)
    }

    pub(crate) fn delete_unpersisted_tool_attachments(
        &self,
        attachments: &[crate::tool::ToolAttachment],
    ) -> Result<(), CoreError> {
        let paths = {
            let connection = self.lock()?;
            let mut paths = Vec::new();
            for attachment in attachments {
                let persisted: bool = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM assets WHERE id = ?1)",
                    [&attachment.attachment_id],
                    |row| row.get(0),
                )?;
                if !persisted {
                    paths.push(crate::asset::tool_attachment_relative_path(attachment));
                }
            }
            paths
        };
        for path in paths {
            self.asset_store.delete_file(&path)?;
        }
        Ok(())
    }

    pub(crate) fn list_all_canonical_assets_exclusive(
        &self,
        exclusive: &StorageExclusiveGuard<'_>,
    ) -> Result<Vec<Asset>, CoreError> {
        let connection = exclusive.lock_connection()?;
        list_all_canonical_assets_in(&connection)
    }
}

fn list_all_canonical_assets_in(connection: &Connection) -> Result<Vec<Asset>, CoreError> {
    let mut statement = connection.prepare(
            "SELECT id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin
             FROM assets ORDER BY created_at_ms ASC",
        )?;
    let rows = statement.query_map([], |row| {
        let byte_size: i64 = row.get(2)?;
        let width: i64 = row.get(3)?;
        let height: i64 = row.get(4)?;
        let origin_str: String = row.get(9)?;
        let origin = match origin_str.as_str() {
            "generated" => crate::asset::AssetOrigin::Generated,
            _ => crate::asset::AssetOrigin::Upload,
        };
        Ok(Asset {
            id: row.get(0)?,
            mime_type: row.get(1)?,
            byte_size: byte_size as u64,
            width: width as u32,
            height: height as u32,
            sha256: row.get(5)?,
            relative_path: row.get(6)?,
            original_file_name: row.get(7)?,
            created_at_ms: row.get(8)?,
            origin,
        })
    })?;
    let mut assets = Vec::new();
    for asset in rows {
        assets.push(asset?);
    }
    Ok(assets)
}

impl Storage {
    pub fn resolve_asset_file(&self, asset_id: &str) -> Result<std::path::PathBuf, CoreError> {
        use crate::provider::AssetResolver;
        self.resolve_asset(asset_id).map(|(_, path)| path)
    }
}

impl crate::provider::AssetResolver for Storage {
    fn resolve_asset(&self, asset_id: &str) -> Result<(Asset, std::path::PathBuf), CoreError> {
        let asset = self.get_asset(asset_id)?.ok_or_else(|| {
            CoreError::storage(format!("Asset not found in database: {asset_id}"))
        })?;
        let path = self.asset_store.resolve_path(&asset.relative_path)?;
        Ok((asset, path))
    }
}

pub(super) fn prune_unreferenced_assets(
    transaction: &Transaction<'_>,
    asset_ids: &[String],
) -> Result<Vec<String>, CoreError> {
    let mut unreferenced_paths = Vec::new();
    for asset_id in asset_ids {
        let count: i64 = transaction.query_row(
            "SELECT
               (SELECT COUNT(*) FROM message_attachments WHERE attachment_id = ?1) +
               (SELECT COUNT(*) FROM characters WHERE card_image_asset_id = ?1) +
               (SELECT COUNT(*) FROM moment_attachments WHERE asset_id = ?1)",
            [asset_id],
            |row| row.get(0),
        )?;
        if count == 0 {
            let relative_path: Option<String> = transaction
                .query_row(
                    "SELECT relative_path FROM assets WHERE id = ?1",
                    [asset_id],
                    |row| row.get(0),
                )
                .optional()?;
            transaction.execute("DELETE FROM assets WHERE id = ?1", [asset_id])?;
            if let Some(path) = relative_path {
                unreferenced_paths.push(path);
            }
        }
    }
    Ok(unreferenced_paths)
}
