use rusqlite::params;
use serde_json::Value;

use super::{Storage, message::reindex_message_attachments, now_ms};
use crate::{domain::MessagePart, error::CoreError, tool::ToolResult};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AlbumBucket {
    pub character_id: Option<String>,
    pub character_name: String,
    pub cover_asset_id: String,
    pub photo_count: u32,
    pub latest_photo_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AlbumPhoto {
    pub asset_id: String,
    pub conversation_id: String,
    pub message_id: String,
    pub taken_at_ms: i64,
    pub origin: String,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ScanReport {
    pub scanned_messages: usize,
    pub materialized_images: usize,
    pub failed_images: usize,
}

impl Storage {
    pub fn album_buckets(&self, include_uploads: bool) -> Result<Vec<AlbumBucket>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "WITH ranked_photos AS (
                SELECT
                    c.character_id AS character_id,
                    ma.attachment_id AS asset_id,
                    m.created_at_ms AS taken_at_ms,
                    ROW_NUMBER() OVER (
                        PARTITION BY c.character_id, ma.attachment_id
                        ORDER BY m.created_at_ms ASC, m.id ASC
                    ) AS rn_asset
                FROM message_attachments ma
                JOIN messages m ON m.id = ma.message_id
                JOIN conversations c ON c.id = ma.conversation_id
                JOIN assets a ON a.id = ma.attachment_id
                LEFT JOIN album_hidden_assets h ON h.asset_id = ma.attachment_id
                WHERE h.asset_id IS NULL
                  AND ma.part_kind = 'image'
                  AND (?1 = 1 OR a.origin = 'generated')
            ),
            deduped_photos AS (
                SELECT
                    character_id,
                    asset_id,
                    taken_at_ms,
                    ROW_NUMBER() OVER (
                        PARTITION BY character_id
                        ORDER BY taken_at_ms DESC, asset_id DESC
                    ) AS rn_latest
                FROM ranked_photos
                WHERE rn_asset = 1
            ),
            bucket_summary AS (
                SELECT
                    character_id,
                    COUNT(*) AS photo_count,
                    MAX(taken_at_ms) AS latest_photo_at_ms
                FROM deduped_photos
                GROUP BY character_id
            )
            SELECT
                bs.character_id,
                COALESCE(ch.name, 'Unbound') AS character_name,
                dp.asset_id AS cover_asset_id,
                bs.photo_count,
                bs.latest_photo_at_ms
            FROM bucket_summary bs
            JOIN deduped_photos dp ON dp.character_id IS bs.character_id AND dp.rn_latest = 1
            LEFT JOIN characters ch ON ch.id = bs.character_id
            ORDER BY bs.latest_photo_at_ms DESC",
        )?;
        let rows = statement.query_map([include_uploads as i64], |row| {
            let character_id: Option<String> = row.get(0)?;
            let character_name: String = row.get(1)?;
            let cover_asset_id: String = row.get(2)?;
            let photo_count: i64 = row.get(3)?;
            let latest_photo_at_ms: i64 = row.get(4)?;
            Ok(AlbumBucket {
                character_id,
                character_name,
                cover_asset_id,
                photo_count: photo_count as u32,
                latest_photo_at_ms,
            })
        })?;
        let mut buckets = Vec::new();
        for row in rows {
            buckets.push(row?);
        }
        Ok(buckets)
    }

    pub fn album_photos(
        &self,
        character_id: Option<&str>,
        include_uploads: bool,
    ) -> Result<Vec<AlbumPhoto>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "WITH ranked_photos AS (
                SELECT
                    ma.attachment_id AS asset_id,
                    ma.conversation_id AS conversation_id,
                    ma.message_id AS message_id,
                    m.created_at_ms AS taken_at_ms,
                    a.origin AS origin,
                    a.width AS width,
                    a.height AS height,
                    a.byte_size AS byte_size,
                    ROW_NUMBER() OVER (
                        PARTITION BY ma.attachment_id
                        ORDER BY m.created_at_ms ASC, m.id ASC
                    ) AS rn
                FROM message_attachments ma
                JOIN messages m ON m.id = ma.message_id
                JOIN conversations c ON c.id = ma.conversation_id
                JOIN assets a ON a.id = ma.attachment_id
                LEFT JOIN album_hidden_assets h ON h.asset_id = ma.attachment_id
                WHERE h.asset_id IS NULL
                  AND ma.part_kind = 'image'
                  AND (?2 = 1 OR a.origin = 'generated')
                  AND ((?1 IS NULL AND c.character_id IS NULL) OR c.character_id = ?1)
            )
            SELECT
                asset_id,
                conversation_id,
                message_id,
                taken_at_ms,
                origin,
                width,
                height,
                byte_size
            FROM ranked_photos
            WHERE rn = 1
            ORDER BY taken_at_ms DESC, asset_id DESC",
        )?;
        let rows = statement.query_map(params![character_id, include_uploads as i64], |row| {
            let asset_id: String = row.get(0)?;
            let conversation_id: String = row.get(1)?;
            let message_id: String = row.get(2)?;
            let taken_at_ms: i64 = row.get(3)?;
            let origin: String = row.get(4)?;
            let width: i64 = row.get(5)?;
            let height: i64 = row.get(6)?;
            let byte_size: i64 = row.get(7)?;
            Ok(AlbumPhoto {
                asset_id,
                conversation_id,
                message_id,
                taken_at_ms,
                origin,
                width: width as u32,
                height: height as u32,
                byte_size: byte_size as u64,
            })
        })?;
        let mut photos = Vec::new();
        for row in rows {
            photos.push(row?);
        }
        Ok(photos)
    }

    pub fn set_album_asset_hidden(&self, asset_id: &str, hidden: bool) -> Result<(), CoreError> {
        let connection = self.lock()?;
        if hidden {
            let now = now_ms()?;
            connection.execute(
                "INSERT OR REPLACE INTO album_hidden_assets(asset_id, hidden_at_ms) VALUES (?1, ?2)",
                params![asset_id, now],
            )?;
        } else {
            connection.execute(
                "DELETE FROM album_hidden_assets WHERE asset_id = ?1",
                [asset_id],
            )?;
        }
        Ok(())
    }

    pub fn scan_unmaterialized_tool_images(&self) -> Result<ScanReport, CoreError> {
        let candidate_messages: Vec<(String, String)> = {
            let connection = self.lock()?;
            let mut stmt = connection.prepare(
                "SELECT DISTINCT m.id, m.conversation_id
                 FROM messages m
                 JOIN message_parts mp ON mp.message_id = m.id
                 WHERE mp.part_json LIKE '%\"type\":\"image\"%'
                    OR mp.part_json LIKE '%\"type\": \"image\"%'",
            )?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let mut report = ScanReport {
            scanned_messages: candidate_messages.len(),
            materialized_images: 0,
            failed_images: 0,
        };

        for (message_id, conversation_id) in candidate_messages {
            let mut connection = self.lock()?;
            let tx = connection.transaction()?;
            let mut parts = super::message::load_parts(&tx, &message_id)?;
            let mut message_changed = false;

            for part in &mut parts {
                if let MessagePart::ToolResult {
                    result:
                        ToolResult::Success {
                            output,
                            attachments,
                        },
                    ..
                } = part
                {
                    let Some(content_arr) = output.get_mut("content").and_then(Value::as_array_mut)
                    else {
                        continue;
                    };
                    for block in content_arr.iter_mut() {
                        if block.get("type").and_then(Value::as_str) != Some("image") {
                            continue;
                        }
                        let raw_data = block
                            .get("data")
                            .or_else(|| block.get("dataUrl"))
                            .or_else(|| block.get("data_url"))
                            .and_then(Value::as_str);

                        let Some(data_str) = raw_data else {
                            report.failed_images += 1;
                            continue;
                        };

                        let b64_str = if let Some(idx) = data_str.find(";base64,") {
                            &data_str[idx + 8..]
                        } else if let Some(stripped) = data_str.strip_prefix("data:") {
                            if let Some(comma_idx) = stripped.find(',') {
                                &stripped[comma_idx + 1..]
                            } else {
                                stripped
                            }
                        } else {
                            data_str
                        };

                        use base64::Engine;
                        let bytes = match base64::engine::general_purpose::STANDARD
                            .decode(b64_str.trim())
                        {
                            Ok(b) => b,
                            Err(_) => {
                                report.failed_images += 1;
                                continue;
                            }
                        };

                        let attachment = match crate::asset::materialize_image_bytes(
                            &self.asset_store,
                            &bytes,
                        ) {
                            Ok(att) => att,
                            Err(_) => {
                                report.failed_images += 1;
                                continue;
                            }
                        };

                        *block = serde_json::json!({
                            "type": "text",
                            "text": format!("[generated image: {}]", attachment.attachment_id),
                        });
                        attachments.push(attachment);
                        message_changed = true;
                        report.materialized_images += 1;
                    }
                }
            }

            if message_changed {
                tx.execute(
                    "DELETE FROM message_parts WHERE message_id = ?1",
                    [&message_id],
                )?;
                super::message::insert_parts(&tx, &message_id, &parts)?;
                reindex_message_attachments(&tx, &message_id, &conversation_id, &parts)?;
            }
            tx.commit()?;
        }

        Ok(report)
    }
}
