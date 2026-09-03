use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::error::CoreError;

pub const CURRENT_BACKUP_FORMAT: &str = "kevera-backup";
pub const CURRENT_BACKUP_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupManifest {
    pub format: String,
    pub format_version: u32,
    pub created_at_ms: i64,
    pub source_schema_version: u32,
    pub database: BackupDatabaseMeta,
    pub assets: Vec<BackupAssetMeta>,
    pub secrets_included: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupDatabaseMeta {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupAssetMeta {
    pub asset_id: String,
    pub archive_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub mime_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedBackup {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn compute_file_sha256_and_size(path: &Path) -> Result<(String, u64), CoreError> {
    let mut file = File::open(path).map_err(|e| {
        CoreError::storage(format!("Failed to open file for hash verification: {e}"))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total_size = 0u64;
    loop {
        let n = file.read(&mut buffer).map_err(|e| {
            CoreError::storage(format!("Failed to read file for hash verification: {e}"))
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        total_size += n as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total_size))
}

pub fn create_sqlite_snapshot(
    src_conn: &rusqlite::Connection,
    dest_path: &Path,
) -> Result<(), CoreError> {
    let mut dest_conn = rusqlite::Connection::open(dest_path).map_err(|e| {
        CoreError::storage(format!("Failed to create destination snapshot db: {e}"))
    })?;
    let backup = rusqlite::backup::Backup::new(src_conn, &mut dest_conn).map_err(|e| {
        CoreError::storage(format!("Failed to initialize sqlite online backup: {e}"))
    })?;
    backup
        .run_to_completion(100, std::time::Duration::from_millis(1), None)
        .map_err(|e| CoreError::storage(format!("SQLite online backup failed: {e}")))?;
    Ok(())
}

pub fn create_backup_archive(
    snapshot_db_path: &Path,
    assets: &[crate::asset::Asset],
    root_dir: &Path,
    dest_zip_path: &Path,
    created_at_ms: i64,
    source_schema_version: u32,
) -> Result<BackupManifest, CoreError> {
    if !snapshot_db_path.exists() {
        return Err(CoreError::storage("Snapshot database file does not exist"));
    }

    let (db_sha256, db_size) = compute_file_sha256_and_size(snapshot_db_path)?;

    let mut asset_metas = Vec::with_capacity(assets.len());
    for asset in assets {
        let archive_path = if asset.relative_path.starts_with("assets/") {
            asset.relative_path.clone()
        } else {
            format!("assets/{}", asset.relative_path)
        };
        let file_path = root_dir.join(&archive_path);
        if !file_path.exists() {
            return Err(CoreError::storage(format!(
                "Referenced asset file missing on disk: {}",
                asset.id
            )));
        }

        let (file_sha256, file_size) = compute_file_sha256_and_size(&file_path)?;
        if file_size != asset.byte_size || file_sha256 != asset.sha256 {
            return Err(CoreError::storage(format!(
                "Asset hash or size mismatch for asset: {}",
                asset.id
            )));
        }

        asset_metas.push(BackupAssetMeta {
            asset_id: asset.id.clone(),
            archive_path,
            size_bytes: file_size,
            sha256: file_sha256,
            mime_type: asset.mime_type.clone(),
        });
    }

    let manifest = BackupManifest {
        format: CURRENT_BACKUP_FORMAT.to_owned(),
        format_version: CURRENT_BACKUP_VERSION,
        created_at_ms,
        source_schema_version,
        database: BackupDatabaseMeta {
            path: "database.sqlite".to_owned(),
            size_bytes: db_size,
            sha256: db_sha256,
        },
        assets: asset_metas,
        secrets_included: false,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| CoreError::storage(format!("Failed to serialize backup manifest: {e}")))?;

    if let Some(parent) = dest_zip_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let zip_file = File::create(dest_zip_path)?;
    let mut zip = ZipWriter::new(zip_file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1. Write manifest.json
    zip.start_file("manifest.json", options)
        .map_err(|e| CoreError::storage(format!("Failed to write manifest to zip: {e}")))?;
    zip.write_all(&manifest_bytes)
        .map_err(|e| CoreError::storage(format!("Failed to write manifest bytes: {e}")))?;

    // 2. Write database.sqlite
    zip.start_file("database.sqlite", options)
        .map_err(|e| CoreError::storage(format!("Failed to write database to zip: {e}")))?;
    let mut db_reader = File::open(snapshot_db_path)?;
    std::io::copy(&mut db_reader, &mut zip)
        .map_err(|e| CoreError::storage(format!("Failed to stream db to zip: {e}")))?;

    // 3. Write each asset
    for meta in &manifest.assets {
        zip.start_file(&meta.archive_path, options)
            .map_err(|e| CoreError::storage(format!("Failed to write asset entry to zip: {e}")))?;
        let mut asset_reader = File::open(root_dir.join(&meta.archive_path))?;
        std::io::copy(&mut asset_reader, &mut zip)
            .map_err(|e| CoreError::storage(format!("Failed to stream asset to zip: {e}")))?;
    }

    zip.finish()
        .map_err(|e| CoreError::storage(format!("Failed to finalize backup zip: {e}")))?;

    Ok(manifest)
}

pub fn extract_and_validate_staging(
    zip_path: &Path,
    staging_dir: &Path,
) -> Result<BackupManifest, CoreError> {
    if !zip_path.exists() {
        return Err(CoreError::invalid_input(
            "Backup archive file does not exist",
        ));
    }

    fs::create_dir_all(staging_dir)?;
    let assets_staging_dir = staging_dir.join("assets");
    fs::create_dir_all(&assets_staging_dir)?;

    let file = File::open(zip_path)
        .map_err(|e| CoreError::invalid_input(format!("Could not open backup archive: {e}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| CoreError::invalid_input(format!("Invalid zip archive format: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| {
            CoreError::invalid_input(format!("Corrupt zip entry at index {i}: {e}"))
        })?;

        let entry_name = entry.name().to_owned();

        // Security check: path traversal
        if entry_name.contains("..") || entry_name.starts_with('/') || entry_name.starts_with('\\')
        {
            return Err(CoreError::invalid_input(format!(
                "Path traversal detected in archive entry: {entry_name}"
            )));
        }

        // Only allowed files:
        // - "manifest.json"
        // - "database.sqlite"
        // - "assets/<filename>" (where filename has no subdirectories)
        let is_manifest = entry_name == "manifest.json";
        let is_database = entry_name == "database.sqlite";
        let is_asset = if let Some(stripped) = entry_name.strip_prefix("assets/") {
            !stripped.is_empty() && !stripped.contains('/') && !stripped.contains('\\')
        } else {
            false
        };

        if entry.is_dir() {
            if entry_name == "assets" || entry_name == "assets/" {
                continue;
            }
            return Err(CoreError::invalid_input(format!(
                "Unexpected directory in backup archive: {entry_name}"
            )));
        }

        if !is_manifest && !is_database && !is_asset {
            return Err(CoreError::invalid_input(format!(
                "Unexpected file in backup archive: {entry_name}"
            )));
        }

        let dest_file_path = staging_dir.join(&entry_name);
        let mut out_file = File::create(&dest_file_path)?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| {
            CoreError::invalid_input(format!("Failed to extract entry {entry_name}: {e}"))
        })?;
    }

    // Read and validate manifest.json
    let manifest_path = staging_dir.join("manifest.json");
    if !manifest_path.exists() {
        return Err(CoreError::invalid_input(
            "Backup archive is missing manifest.json",
        ));
    }

    let manifest_bytes = fs::read(&manifest_path)?;
    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        CoreError::invalid_input(format!("Malformed manifest.json in backup archive: {e}"))
    })?;

    if manifest.format != CURRENT_BACKUP_FORMAT {
        return Err(CoreError::invalid_input(format!(
            "Unsupported backup format: {}",
            manifest.format
        )));
    }

    if manifest.format_version != CURRENT_BACKUP_VERSION {
        return Err(CoreError::invalid_input(format!(
            "Unsupported backup version: {}",
            manifest.format_version
        )));
    }

    if manifest.secrets_included {
        return Err(CoreError::invalid_input(
            "Backup containing secrets is strictly rejected for restoration",
        ));
    }

    // Validate database.sqlite
    let db_path = staging_dir.join(&manifest.database.path);
    if !db_path.exists() {
        return Err(CoreError::invalid_input(
            "Manifest references database file that was not found in archive",
        ));
    }

    let (db_sha256, db_size) = compute_file_sha256_and_size(&db_path)?;
    if db_size != manifest.database.size_bytes || db_sha256 != manifest.database.sha256 {
        return Err(CoreError::invalid_input(
            "Database file hash or size mismatch in backup archive",
        ));
    }

    // Validate assets
    for asset in &manifest.assets {
        let asset_path = staging_dir.join(&asset.archive_path);
        if !asset_path.exists() {
            return Err(CoreError::invalid_input(format!(
                "Manifest references asset {} that is missing in archive",
                asset.asset_id
            )));
        }

        let (asset_sha256, asset_size) = compute_file_sha256_and_size(&asset_path)?;
        if asset_size != asset.size_bytes || asset_sha256 != asset.sha256 {
            return Err(CoreError::invalid_input(format!(
                "Asset hash or size mismatch for asset: {}",
                asset.asset_id
            )));
        }
    }

    // Check for unmanifested extra asset files in staging
    let mut manifested_asset_files = std::collections::HashSet::new();
    for asset in &manifest.assets {
        if let Some(filename) = asset.archive_path.strip_prefix("assets/") {
            manifested_asset_files.insert(filename.to_owned());
        }
    }

    if let Ok(entries) = fs::read_dir(&assets_staging_dir) {
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !manifested_asset_files.contains(&file_name) {
                return Err(CoreError::invalid_input(format!(
                    "Unmanifested asset file detected in backup archive: {file_name}"
                )));
            }
        }
    }

    Ok(manifest)
}

pub fn validate_staged_database(
    staging_db_path: &Path,
    expected_assets: &[BackupAssetMeta],
) -> Result<(), CoreError> {
    let mut conn = rusqlite::Connection::open(staging_db_path)
        .map_err(|e| CoreError::invalid_input(format!("Could not open staged database: {e}")))?;

    conn.execute_batch("PRAGMA foreign_keys = ON;")?;

    // 1. PRAGMA integrity_check
    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |row| row.get(0))
        .map_err(|e| CoreError::invalid_input(format!("Integrity check failed: {e}")))?;
    if integrity != "ok" {
        return Err(CoreError::invalid_input(format!(
            "SQLite database corruption detected: {integrity}"
        )));
    }

    // 2. PRAGMA foreign_key_check
    let mut fk_stmt = conn.prepare("PRAGMA foreign_key_check;")?;
    let fk_rows = fk_stmt.query([])?;
    if fk_rows.mapped(|_| Ok(())).next().is_some() {
        return Err(CoreError::invalid_input(
            "SQLite database has foreign key violations",
        ));
    }
    drop(fk_stmt);

    // 3. Verify required tables exist
    let required_tables = [
        "assets",
        "conversations",
        "messages",
        "message_parts",
        "generations",
        "characters",
        "personas",
        "prompt_presets",
    ];

    for table in required_tables {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1);",
                [table],
                |row| row.get(0),
            )
            .map_err(|e| CoreError::invalid_input(format!("Failed to query schema tables: {e}")))?;
        if !exists {
            return Err(CoreError::invalid_input(format!(
                "Required database table missing: {table}"
            )));
        }
    }

    // 4. Cross-validate assets table with expected assets from manifest
    let mut asset_map = std::collections::HashMap::new();
    for asset in expected_assets {
        asset_map.insert(asset.asset_id.as_str(), asset);
    }

    let mut asset_stmt = conn.prepare("SELECT id, sha256, relative_path FROM assets;")?;
    let asset_rows = asset_stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;

    for row in asset_rows {
        let (id, sha256, relative_path) = row?;
        match asset_map.get(id.as_str()) {
            Some(expected) => {
                if expected.sha256 != sha256 {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched sha256 in archive"
                    )));
                }
                let expected_archive_path = if relative_path.starts_with("assets/") {
                    relative_path
                } else {
                    format!("assets/{relative_path}")
                };
                if expected.archive_path != expected_archive_path {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched path in archive"
                    )));
                }
            }
            None => {
                return Err(CoreError::invalid_input(format!(
                    "Asset {id} in database has no corresponding file in backup archive"
                )));
            }
        }
    }
    drop(asset_stmt);

    // 5. Ensure schema is fully migrated first so recovery below can rely on
    //    the complete current schema (e.g. tool_runs may be missing in older
    //    archives).
    crate::storage::schema::init_database(&mut conn)?;

    // 6. Interrupted generation cleanup on the restored database.
    //    A restored archive must never leave generations, messages, or tool
    //    runs in nonterminal states, otherwise the conversation stays busy
    //    forever (retry returns ConversationBusy until the app restarts).
    //    This mirrors the Storage::open startup recovery by design.
    crate::storage::generation::recover_nonterminal_generations_in(
        &mut conn,
        "Generation was interrupted by restore.",
        "Generation was interrupted by restore.",
        "nonterminal generation recovered on restore",
    )?;
    crate::storage::generation::recover_nonterminal_tool_runs_in(&mut conn)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn manifest_serialization_round_trip() {
        let manifest = BackupManifest {
            format: "kevera-backup".to_owned(),
            format_version: 1,
            created_at_ms: 1000,
            source_schema_version: 1,
            database: BackupDatabaseMeta {
                path: "database.sqlite".to_owned(),
                size_bytes: 4096,
                sha256: "abcdef123456".to_owned(),
            },
            assets: vec![BackupAssetMeta {
                asset_id: "ast-1".to_owned(),
                archive_path: "assets/img.jpg".to_owned(),
                size_bytes: 2048,
                sha256: "fedcba654321".to_owned(),
                mime_type: "image/jpeg".to_owned(),
            }],
            secrets_included: false,
        };

        let json = serde_json::to_string_pretty(&manifest).unwrap();
        let parsed: BackupManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(manifest, parsed);
        assert!(!parsed.secrets_included);
    }

    #[test]
    fn zip_archive_security_rejects_path_traversal() {
        let temp = tempdir().unwrap();
        let zip_path = temp.path().join("malicious.zip");
        let staging_dir = temp.path().join("staging");

        let zip_file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default();

        zip.start_file("../outside.txt", options).unwrap();
        zip.write_all(b"pwned").unwrap();
        zip.finish().unwrap();

        let res = extract_and_validate_staging(&zip_path, &staging_dir);
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            err.user_message.contains("Path traversal")
                || err.debug_context.contains("Path traversal")
        );
    }

    #[test]
    fn zip_archive_security_rejects_secrets() {
        let temp = tempdir().unwrap();
        let zip_path = temp.path().join("with_secrets.zip");
        let staging_dir = temp.path().join("staging");

        let manifest = BackupManifest {
            format: "kevera-backup".to_owned(),
            format_version: 1,
            created_at_ms: 1000,
            source_schema_version: 1,
            database: BackupDatabaseMeta {
                path: "database.sqlite".to_owned(),
                size_bytes: 4,
                sha256: compute_sha256_hex(b"test"),
            },
            assets: vec![],
            secrets_included: true, // Should be rejected!
        };

        let zip_file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default();

        zip.start_file("manifest.json", options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.start_file("database.sqlite", options).unwrap();
        zip.write_all(b"test").unwrap();
        zip.finish().unwrap();

        let res = extract_and_validate_staging(&zip_path, &staging_dir);
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(err.user_message.contains("secrets"));
    }
}
