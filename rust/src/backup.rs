use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::error::CoreError;
use rusqlite::OptionalExtension;

pub const CURRENT_BACKUP_FORMAT: &str = "kevera-backup";
pub const CURRENT_BACKUP_VERSION: u32 = 1;
const MAX_BACKUP_ENTRY_COUNT: usize = 10_002;
const MAX_BACKUP_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_BACKUP_DATABASE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupManifest {
    pub format: String,
    pub format_version: u32,
    pub created_at_ms: i64,
    pub source_schema_version: u32,
    pub database: BackupDatabaseMeta,
    pub assets: Vec<BackupAssetMeta>,
    pub secrets_included: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_keys: Option<HashMap<String, String>>,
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

fn validate_asset_archive_path(path: &str) -> Result<(), CoreError> {
    let Some(file_name) = path.strip_prefix("assets/") else {
        return Err(CoreError::invalid_input(format!(
            "Invalid asset path in backup manifest: {path}"
        )));
    };
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name == "."
        || file_name == ".."
    {
        return Err(CoreError::invalid_input(format!(
            "Invalid asset path in backup manifest: {path}"
        )));
    }
    Ok(())
}

fn validate_manifest_layout(manifest: &BackupManifest) -> Result<(), CoreError> {
    if manifest.database.path != "database.sqlite" {
        return Err(CoreError::invalid_input(
            "Backup manifest database path must be database.sqlite",
        ));
    }
    if manifest.assets.len().saturating_add(2) > MAX_BACKUP_ENTRY_COUNT {
        return Err(CoreError::invalid_input(
            "Backup manifest contains too many assets",
        ));
    }
    if manifest.database.size_bytes > MAX_BACKUP_DATABASE_BYTES {
        return Err(CoreError::invalid_input(
            "Backup database exceeds the uncompressed size limit",
        ));
    }

    let mut asset_ids = HashSet::with_capacity(manifest.assets.len());
    let mut archive_paths = HashSet::with_capacity(manifest.assets.len());
    let mut total = manifest.database.size_bytes;
    for asset in &manifest.assets {
        validate_asset_archive_path(&asset.archive_path)?;
        if asset.asset_id.is_empty() || !asset_ids.insert(asset.asset_id.as_str()) {
            return Err(CoreError::invalid_input(format!(
                "Duplicate or empty asset id in backup manifest: {}",
                asset.asset_id
            )));
        }
        if !archive_paths.insert(asset.archive_path.as_str()) {
            return Err(CoreError::invalid_input(format!(
                "Duplicate asset path in backup manifest: {}",
                asset.archive_path
            )));
        }
        if asset.size_bytes > crate::asset::MAX_IMAGE_BYTES {
            return Err(CoreError::invalid_input(format!(
                "Asset {} exceeds the uncompressed size limit",
                asset.asset_id
            )));
        }
        total = total
            .checked_add(asset.size_bytes)
            .ok_or_else(|| CoreError::invalid_input("Backup manifest size total overflowed"))?;
    }
    if total > MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES {
        return Err(CoreError::invalid_input(
            "Backup manifest exceeds the total uncompressed size limit",
        ));
    }
    Ok(())
}

#[cfg(test)]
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
    drop(backup);

    // Rows created by older builds may contain secrets in persisted URLs. Keep
    // the live database untouched, but never copy those values into an archive
    // whose manifest promises that secrets are excluded.
    dest_conn.execute_batch("PRAGMA journal_mode = DELETE;")?;
    let mut profiles = dest_conn.prepare("SELECT id, base_url FROM providers")?;
    let provider_rows = profiles
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(profiles);
    let mut mcp_servers = dest_conn.prepare("SELECT id, server_url FROM mcp_servers")?;
    let mcp_rows = mcp_servers
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(mcp_servers);
    let moment_settings = dest_conn
        .query_row(
            "SELECT value_json FROM business_settings WHERE key = ?1",
            [crate::moments::storage::BUSINESS_KEY_MOMENTS],
            |row| row.get::<_, String>(0),
        )
        .optional()?;

    let transaction = dest_conn.transaction()?;
    for (id, base_url) in provider_rows {
        if let Some(sanitized) = sanitize_persisted_url_for_backup(&base_url)? {
            transaction.execute(
                "UPDATE providers SET base_url = ?2 WHERE id = ?1",
                rusqlite::params![id, sanitized],
            )?;
        }
    }
    for (id, server_url) in mcp_rows {
        if let Some(sanitized) = sanitize_persisted_url_for_backup(&server_url)? {
            transaction.execute(
                "UPDATE mcp_servers SET server_url = ?2 WHERE id = ?1",
                rusqlite::params![id, sanitized],
            )?;
        }
    }
    if let Some(settings_json) = moment_settings
        && let Some(sanitized) = sanitize_moment_settings_for_backup(&settings_json)?
    {
        transaction.execute(
            "UPDATE business_settings SET value_json = ?2 WHERE key = ?1",
            rusqlite::params![crate::moments::storage::BUSINESS_KEY_MOMENTS, sanitized],
        )?;
    }
    transaction.commit()?;
    // Rebuild pages so historical credentials in free space cannot enter the archive.
    dest_conn.execute_batch("VACUUM;")?;
    Ok(())
}

fn sanitize_persisted_url_for_backup(value: &str) -> Result<Option<String>, CoreError> {
    let Ok(mut parsed) = reqwest::Url::parse(value) else {
        return Ok(None);
    };
    let mut changed = false;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        parsed
            .set_username("")
            .map_err(|_| CoreError::storage("Failed to remove URL username from backup"))?;
        parsed
            .set_password(None)
            .map_err(|_| CoreError::storage("Failed to remove URL password from backup"))?;
        changed = true;
    }
    if parsed.query().is_some() {
        parsed.set_query(None);
        changed = true;
    }
    if parsed.fragment().is_some() {
        parsed.set_fragment(None);
        changed = true;
    }
    Ok(changed.then(|| parsed.as_str().to_owned()))
}

fn sanitize_moment_settings_for_backup(value: &str) -> Result<Option<String>, CoreError> {
    let mut settings: serde_json::Value = serde_json::from_str(value).map_err(|error| {
        CoreError::storage(format!("Invalid persisted Moment settings: {error}"))
    })?;
    let Some(preset) = settings
        .get_mut("model_preset")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return Ok(None);
    };

    let mut changed = false;
    if preset.contains_key("api_key")
        && preset.get("api_key") != Some(&serde_json::Value::String(String::new()))
    {
        preset.insert(
            "api_key".to_owned(),
            serde_json::Value::String(String::new()),
        );
        changed = true;
    }
    if let Some(base_url) = preset.get("base_url").and_then(serde_json::Value::as_str)
        && let Some(sanitized) = sanitize_persisted_url_for_backup(base_url)?
    {
        preset.insert("base_url".to_owned(), serde_json::Value::String(sanitized));
        changed = true;
    }

    changed
        .then(|| serde_json::to_string(&settings))
        .transpose()
        .map_err(|error| {
            CoreError::storage(format!(
                "Failed to sanitize Moment settings for backup: {error}"
            ))
        })
}

// Secure-storage records retain their endpoint binding; never infer a new target
// from the restored database or allow arbitrary secure-storage keys to be written.
fn validate_backup_api_keys(keys: &HashMap<String, String>) -> Result<(), CoreError> {
    for (name, value) in keys {
        let provider_key = name
            .strip_prefix("profile.")
            .and_then(|name| name.strip_suffix(".api_key"))
            .is_some_and(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            });
        if !provider_key && name != "kevera.moments.preset_api_key" {
            return Err(CoreError::invalid_input("Invalid backup API key record"));
        }
        let record: serde_json::Value = serde_json::from_str(value)
            .map_err(|_| CoreError::invalid_input("Invalid backup API key record"))?;
        if record
            .get("api_key")
            .and_then(|v| v.as_str())
            .is_none_or(|v| v.trim().is_empty())
            || record
                .get("target")
                .and_then(|v| v.as_str())
                .is_none_or(|v| v.is_empty())
        {
            return Err(CoreError::invalid_input("Invalid backup API key record"));
        }
    }
    Ok(())
}

fn parse_backup_api_keys(json: &str) -> Result<HashMap<String, String>, CoreError> {
    if json.len() as u64 > MAX_BACKUP_MANIFEST_BYTES {
        return Err(CoreError::invalid_input(
            "Backup API keys exceed the size limit",
        ));
    }
    let keys = serde_json::from_str(json)
        .map_err(|_| CoreError::invalid_input("Invalid backup API key records"))?;
    validate_backup_api_keys(&keys)?;
    Ok(keys)
}

pub struct RestoredBackup {
    pub api_keys_json: Option<String>,
    pub reinitialize_error: Option<CoreError>,
}

pub fn create_backup_archive(
    snapshot_db_path: &Path,
    assets: &[crate::asset::Asset],
    root_dir: &Path,
    dest_zip_path: &Path,
    created_at_ms: i64,
    source_schema_version: u32,
    api_keys_json: Option<&str>,
) -> Result<BackupManifest, CoreError> {
    if !snapshot_db_path.exists() {
        return Err(CoreError::storage("Snapshot database file does not exist"));
    }

    let db_metadata_size = fs::metadata(snapshot_db_path)?.len();
    if db_metadata_size > MAX_BACKUP_DATABASE_BYTES {
        return Err(CoreError::storage(
            "Snapshot database exceeds the backup size limit",
        ));
    }
    let (db_sha256, db_size) = compute_file_sha256_and_size(snapshot_db_path)?;
    if assets.len().saturating_add(2) > MAX_BACKUP_ENTRY_COUNT {
        return Err(CoreError::storage("Backup contains too many assets"));
    }

    let mut asset_metas = Vec::with_capacity(assets.len());
    let mut total_uncompressed_bytes = db_size;
    for asset in assets {
        crate::asset::validate_asset_relative_path(&asset.relative_path)?;
        let archive_path = asset.relative_path.clone();
        validate_asset_archive_path(&archive_path)?;
        let file_path = root_dir.join(&archive_path);
        if !file_path.exists() {
            return Err(CoreError::storage(format!(
                "Referenced asset file missing on disk: {}",
                asset.id
            )));
        }

        let metadata = fs::symlink_metadata(&file_path)?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(CoreError::storage(format!(
                "Referenced asset path is not a regular file: {}",
                asset.id
            )));
        }
        let metadata_size = metadata.len();
        if metadata_size > crate::asset::MAX_IMAGE_BYTES {
            return Err(CoreError::storage(format!(
                "Asset exceeds the backup size limit: {}",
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
        total_uncompressed_bytes = total_uncompressed_bytes
            .checked_add(file_size)
            .ok_or_else(|| CoreError::storage("Backup size total overflowed"))?;
        if total_uncompressed_bytes > MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES {
            return Err(CoreError::storage(
                "Backup exceeds the total uncompressed size limit",
            ));
        }

        asset_metas.push(BackupAssetMeta {
            asset_id: asset.id.clone(),
            archive_path,
            size_bytes: file_size,
            sha256: file_sha256,
            mime_type: asset.mime_type.clone(),
        });
    }

    let api_keys = api_keys_json.map(parse_backup_api_keys).transpose()?;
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
        secrets_included: api_keys.is_some(),
        api_keys,
    };

    validate_manifest_layout(&manifest)?;

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| CoreError::storage(format!("Failed to serialize backup manifest: {e}")))?;
    if manifest_bytes.len() as u64 > MAX_BACKUP_MANIFEST_BYTES {
        return Err(CoreError::storage("Backup manifest exceeds the size limit"));
    }
    if total_uncompressed_bytes
        .checked_add(manifest_bytes.len() as u64)
        .is_none_or(|total| total > MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES)
    {
        return Err(CoreError::storage(
            "Backup exceeds the total uncompressed size limit",
        ));
    }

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
    if archive.len() > MAX_BACKUP_ENTRY_COUNT {
        return Err(CoreError::invalid_input(format!(
            "Backup archive contains too many entries ({} > {MAX_BACKUP_ENTRY_COUNT})",
            archive.len()
        )));
    }

    let mut seen_entries = HashSet::new();
    let mut seen_files = HashSet::new();
    let mut total_uncompressed_bytes = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| {
            CoreError::invalid_input(format!("Corrupt zip entry at index {i}: {e}"))
        })?;

        let entry_name = entry.name().to_owned();
        if !seen_entries.insert(entry_name.clone()) {
            return Err(CoreError::invalid_input(format!(
                "Duplicate file in backup archive: {entry_name}"
            )));
        }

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
        seen_files.insert(entry_name.clone());

        let entry_limit = if is_manifest {
            MAX_BACKUP_MANIFEST_BYTES
        } else if is_database {
            MAX_BACKUP_DATABASE_BYTES
        } else {
            crate::asset::MAX_IMAGE_BYTES
        };
        if entry.size() > entry_limit {
            return Err(CoreError::invalid_input(format!(
                "Backup entry {entry_name} exceeds its uncompressed size limit of {entry_limit} bytes"
            )));
        }
        if total_uncompressed_bytes.saturating_add(entry.size())
            > MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES
        {
            return Err(CoreError::invalid_input(
                "Backup archive exceeds the total uncompressed size limit",
            ));
        }

        let dest_file_path = staging_dir.join(&entry_name);
        let mut out_file = File::create(&dest_file_path)?;
        let remaining_total = MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES - total_uncompressed_bytes;
        let actual_limit = entry_limit.min(remaining_total);
        let extracted_bytes = std::io::copy(
            &mut (&mut entry).take(actual_limit.saturating_add(1)),
            &mut out_file,
        )
        .map_err(|e| {
            CoreError::invalid_input(format!("Failed to extract entry {entry_name}: {e}"))
        })?;
        if extracted_bytes > actual_limit {
            return Err(CoreError::invalid_input(format!(
                "Backup entry {entry_name} exceeded its extraction size limit"
            )));
        }
        total_uncompressed_bytes = total_uncompressed_bytes.saturating_add(extracted_bytes);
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

    if manifest.secrets_included != manifest.api_keys.is_some() {
        return Err(CoreError::invalid_input(
            "Backup secrets metadata is inconsistent",
        ));
    }
    if let Some(api_keys) = &manifest.api_keys {
        validate_backup_api_keys(api_keys)?;
    }

    validate_manifest_layout(&manifest)?;

    let expected_files: HashSet<_> = std::iter::once("manifest.json".to_owned())
        .chain(std::iter::once(manifest.database.path.clone()))
        .chain(
            manifest
                .assets
                .iter()
                .map(|asset| asset.archive_path.clone()),
        )
        .collect();
    if seen_files != expected_files {
        return Err(CoreError::invalid_input(
            "Backup archive files do not exactly match its manifest",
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
    let staging_dir = staging_db_path.parent().ok_or_else(|| {
        CoreError::invalid_input("Staged database path must have a parent directory")
    })?;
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
    let mut asset_map = HashMap::new();
    for asset in expected_assets {
        if asset_map.insert(asset.asset_id.as_str(), asset).is_some() {
            return Err(CoreError::invalid_input(format!(
                "Duplicate asset id in backup manifest: {}",
                asset.asset_id
            )));
        }
    }

    let mut asset_stmt = conn.prepare(
        "SELECT id, sha256, relative_path, byte_size, mime_type, width, height FROM assets;",
    )?;
    let asset_rows = asset_stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, i64>(6)?,
        ))
    })?;

    for row in asset_rows {
        let (id, sha256, relative_path, byte_size, mime_type, width, height) = row?;
        match asset_map.remove(id.as_str()) {
            Some(expected) => {
                if expected.sha256 != sha256 {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched sha256 in archive"
                    )));
                }
                crate::asset::validate_asset_relative_path(&relative_path).map_err(|_| {
                    CoreError::invalid_input(format!(
                        "Asset {id} in database has an invalid relative path"
                    ))
                })?;
                if expected.archive_path != relative_path {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched path in archive"
                    )));
                }
                let byte_size = u64::try_from(byte_size).map_err(|_| {
                    CoreError::invalid_input(format!(
                        "Asset {id} in database has an invalid byte size"
                    ))
                })?;
                if expected.size_bytes != byte_size {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched byte size in archive"
                    )));
                }
                if expected.mime_type != mime_type {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has mismatched MIME type in archive"
                    )));
                }

                let asset_path = staging_dir.join(&expected.archive_path);
                let (actual_mime_type, _) =
                    crate::asset::sniff_image_format(&asset_path).map_err(|error| {
                        CoreError::invalid_input(format!(
                            "Asset {id} has invalid image content: {}",
                            error.debug_context
                        ))
                    })?;
                if actual_mime_type != mime_type {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} MIME type does not match its file content"
                    )));
                }

                if width <= 0
                    || height <= 0
                    || width > i64::from(crate::asset::MAX_IMAGE_DIMENSION)
                    || height > i64::from(crate::asset::MAX_IMAGE_DIMENSION)
                {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} in database has invalid dimensions"
                    )));
                }
                let actual_dimensions = imagesize::size(&asset_path).map_err(|error| {
                    CoreError::invalid_input(format!(
                        "Asset {id} dimensions could not be read: {error}"
                    ))
                })?;
                if actual_dimensions.width != width as usize
                    || actual_dimensions.height != height as usize
                {
                    return Err(CoreError::invalid_input(format!(
                        "Asset {id} dimensions do not match its file content"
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
    if !asset_map.is_empty() {
        return Err(CoreError::invalid_input(
            "Backup manifest contains assets not referenced by the database",
        ));
    }

    // 5. Ensure schema is fully migrated first so recovery below can rely on
    //    the complete current schema (e.g. tool_runs may be missing in older
    //    archives).
    crate::storage::schema::init_database(&mut conn)?;

    load_staged_logging_settings(&conn)?;
    crate::storage::mcp_servers::list_mcp_servers(&conn)?;

    // 6. Interrupted generation cleanup on the restored database.
    //    A restored archive must never leave generations, messages, or tool
    //    runs in nonterminal states, otherwise the conversation stays busy
    //    forever (retry returns ConversationBusy until the app restarts).
    //    This mirrors the Storage::open startup recovery by design.
    crate::storage::generation::recover_nonterminal_generations_in(
        &mut conn,
        "generation_interrupted",
        "generation_interrupted",
        "nonterminal generation recovered on restore",
    )?;
    crate::storage::generation::recover_nonterminal_tool_runs_in(&mut conn)?;
    crate::storage::provider_profiles::clear_active_provider_profile_id(&conn)?;

    Ok(())
}

pub(crate) fn load_staged_logging_settings(
    conn: &rusqlite::Connection,
) -> Result<crate::logging::LoggingSettings, CoreError> {
    let settings =
        crate::moments::storage::load_business_setting(conn, crate::logging::BUSINESS_KEY_LOGGING)?
            .map(|raw| {
                serde_json::from_str::<crate::logging::LoggingSettings>(&raw)
                    .map_err(|_| CoreError::invalid_input("Invalid logging settings in backup."))
            })
            .transpose()?
            .unwrap_or_default();
    settings.validate()?;
    Ok(settings)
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
            api_keys: None,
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
            err.debug_context.contains("Path traversal")
                || err.debug_context.contains("Path traversal")
        );
    }

    #[test]
    fn zip_archive_security_rejects_missing_secrets_payload() {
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
            secrets_included: true, // Missing credential payload must be rejected.
            api_keys: None,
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
        assert!(err.debug_context.contains("secrets"));
    }

    #[test]
    fn zip_archive_security_rejects_oversized_entries_before_extraction() {
        let temp = tempdir().unwrap();
        let zip_path = temp.path().join("oversized.zip");
        let staging_dir = temp.path().join("staging");

        let zip_file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(zip_file);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("manifest.json", options).unwrap();
        zip.write_all(&vec![b'x'; MAX_BACKUP_MANIFEST_BYTES as usize + 1])
            .unwrap();
        zip.finish().unwrap();

        let error = extract_and_validate_staging(&zip_path, &staging_dir).unwrap_err();
        assert!(error.debug_context.contains("size limit"));
        assert!(!staging_dir.join("manifest.json").exists());
    }

    #[test]
    fn manifest_paths_cannot_escape_staging() {
        let temp = tempdir().unwrap();
        let zip_path = temp.path().join("absolute-db.zip");
        let staging_dir = temp.path().join("staging");
        let manifest = BackupManifest {
            format: CURRENT_BACKUP_FORMAT.to_owned(),
            format_version: CURRENT_BACKUP_VERSION,
            created_at_ms: 0,
            source_schema_version: 1,
            database: BackupDatabaseMeta {
                path: "/dev/zero".to_owned(),
                size_bytes: 0,
                sha256: String::new(),
            },
            assets: Vec::new(),
            secrets_included: false,
            api_keys: None,
        };
        let zip_file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default();
        zip.start_file("manifest.json", options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.start_file("database.sqlite", options).unwrap();
        zip.finish().unwrap();

        let error = extract_and_validate_staging(&zip_path, &staging_dir).unwrap_err();
        assert!(error.debug_context.contains("database path"));
    }

    #[test]
    fn manifest_rejects_duplicate_asset_identity() {
        let duplicate = BackupAssetMeta {
            asset_id: "duplicate".to_owned(),
            archive_path: "assets/one.png".to_owned(),
            size_bytes: 1,
            sha256: "hash".to_owned(),
            mime_type: "image/png".to_owned(),
        };
        let manifest = BackupManifest {
            format: CURRENT_BACKUP_FORMAT.to_owned(),
            format_version: CURRENT_BACKUP_VERSION,
            created_at_ms: 0,
            source_schema_version: 1,
            database: BackupDatabaseMeta {
                path: "database.sqlite".to_owned(),
                size_bytes: 0,
                sha256: String::new(),
            },
            assets: vec![
                duplicate.clone(),
                BackupAssetMeta {
                    archive_path: "assets/two.png".to_owned(),
                    ..duplicate
                },
            ],
            secrets_included: false,
            api_keys: None,
        };

        let error = validate_manifest_layout(&manifest).unwrap_err();
        assert!(error.debug_context.contains("asset id"));
    }

    #[test]
    fn exporter_rejects_more_entries_than_restore_accepts() {
        let temp = tempdir().unwrap();
        let snapshot = temp.path().join("snapshot.sqlite");
        fs::write(&snapshot, []).unwrap();
        let asset = crate::asset::Asset {
            id: "asset".to_owned(),
            mime_type: "image/png".to_owned(),
            byte_size: 0,
            width: 1,
            height: 1,
            sha256: compute_sha256_hex(&[]),
            relative_path: "asset.png".to_owned(),
            original_file_name: None,
            created_at_ms: 0,
            origin: crate::asset::AssetOrigin::Upload,
        };
        let assets = vec![asset; MAX_BACKUP_ENTRY_COUNT - 1];

        let error = create_backup_archive(
            &snapshot,
            &assets,
            temp.path(),
            &temp.path().join("backup.zip"),
            0,
            1,
            None,
        )
        .unwrap_err();
        assert!(error.debug_context.contains("too many assets"));
        assert!(!temp.path().join("backup.zip").exists());
    }

    #[test]
    fn exporter_rejects_asset_paths_outside_the_assets_directory() {
        let temp = tempdir().unwrap();
        let snapshot = temp.path().join("snapshot.sqlite");
        fs::write(&snapshot, []).unwrap();
        fs::write(temp.path().join("kevera.sqlite3"), b"private database").unwrap();
        let asset = crate::asset::Asset {
            id: "asset".to_owned(),
            mime_type: "image/png".to_owned(),
            byte_size: 16,
            width: 1,
            height: 1,
            sha256: compute_sha256_hex(b"private database"),
            relative_path: "kevera.sqlite3".to_owned(),
            original_file_name: None,
            created_at_ms: 0,
            origin: crate::asset::AssetOrigin::Upload,
        };

        let error = create_backup_archive(
            &snapshot,
            &[asset],
            temp.path(),
            &temp.path().join("backup.zip"),
            0,
            1,
            None,
        )
        .unwrap_err();
        assert!(error.debug_context.contains("assets directory"));
        assert!(!temp.path().join("backup.zip").exists());
    }

    #[test]
    fn sqlite_snapshot_strips_legacy_url_secrets_without_mutating_live_data() {
        let temp = tempdir().unwrap();
        let storage = crate::storage::Storage::open(temp.path()).unwrap();
        let live_provider_url = "https://user:secret@example.com/v1?token=provider#private";
        let live_mcp_url = "https://mcp-user:mcp-pass@example.com/mcp?token=mcp#private";
        let live_moment_settings = serde_json::json!({
            "model_preset": {
                "kind": "openai_compatible",
                "base_url": "https://moment-user:moment-pass@example.com/v1?token=moment#private",
                "api_key": "moment-secret",
                "model": "model"
            }
        })
        .to_string();
        {
            let connection = storage.lock().unwrap();
            connection
                .execute_batch("PRAGMA secure_delete=OFF; CREATE TABLE removed_secret(value TEXT);")
                .unwrap();
            connection
                .execute(
                    "INSERT INTO removed_secret VALUES (?1)",
                    ["historical-test-secret".repeat(500)],
                )
                .unwrap();
            connection
                .execute_batch("DROP TABLE removed_secret;")
                .unwrap();
            connection
                .execute(
                    "INSERT INTO providers(
                       id, display_name, kind, base_url, allow_insecure_http,
                       position, created_at_ms, updated_at_ms
                     ) VALUES ('legacy', 'Legacy', 'openai_compatible', ?1, 0, 0, 0, 0)",
                    [live_provider_url],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO mcp_servers(
                       id, display_name, server_url, allow_insecure_http, enabled,
                       position, created_at_ms, updated_at_ms
                     ) VALUES ('legacy-mcp', 'Legacy MCP', ?1, 0, 1, 0, 0, 0)",
                    [live_mcp_url],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO business_settings(key, value_json, updated_at_ms)
                     VALUES (?1, ?2, 0)",
                    rusqlite::params![
                        crate::moments::storage::BUSINESS_KEY_MOMENTS,
                        live_moment_settings
                    ],
                )
                .unwrap();
        }

        let snapshot = temp.path().join("snapshot.sqlite");
        {
            let connection = storage.lock().unwrap();
            create_sqlite_snapshot(&connection, &snapshot).unwrap();
            let still_live: String = connection
                .query_row(
                    "SELECT base_url FROM providers WHERE id = 'legacy'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(still_live, live_provider_url);
            let still_live_mcp: String = connection
                .query_row(
                    "SELECT server_url FROM mcp_servers WHERE id = 'legacy-mcp'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(still_live_mcp, live_mcp_url);
            let still_live_moments: String = connection
                .query_row(
                    "SELECT value_json FROM business_settings WHERE key = ?1",
                    [crate::moments::storage::BUSINESS_KEY_MOMENTS],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(still_live_moments, live_moment_settings);
        }

        let snapshot_connection = rusqlite::Connection::open(&snapshot).unwrap();
        let sanitized_provider: String = snapshot_connection
            .query_row(
                "SELECT base_url FROM providers WHERE id = 'legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(sanitized_provider, "https://example.com/v1");
        let sanitized_mcp: String = snapshot_connection
            .query_row(
                "SELECT server_url FROM mcp_servers WHERE id = 'legacy-mcp'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(sanitized_mcp, "https://example.com/mcp");
        let sanitized_moments: serde_json::Value = snapshot_connection
            .query_row(
                "SELECT value_json FROM business_settings WHERE key = ?1",
                [crate::moments::storage::BUSINESS_KEY_MOMENTS],
                |row| row.get::<_, String>(0),
            )
            .map(|value| serde_json::from_str(&value).unwrap())
            .unwrap();
        assert_eq!(
            sanitized_moments["model_preset"]["base_url"],
            "https://example.com/v1"
        );
        assert_eq!(sanitized_moments["model_preset"]["api_key"], "");
        let archive_path = temp.path().join("sanitized.zip");
        create_backup_archive(
            &snapshot,
            &[],
            storage.root_dir(),
            &archive_path,
            1,
            1,
            None,
        )
        .unwrap();
        let mut archive = zip::ZipArchive::new(File::open(archive_path).unwrap()).unwrap();
        let mut database_bytes = Vec::new();
        archive
            .by_name("database.sqlite")
            .unwrap()
            .read_to_end(&mut database_bytes)
            .unwrap();
        for secret in [
            "historical-test-secret",
            "moment-secret",
            "mcp-pass",
            "moment-pass",
            "user:secret",
        ] {
            assert!(
                !database_bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes()),
                "Secret remains in archived database pages: {secret}"
            );
        }
    }

    #[test]
    fn staged_database_rejects_asset_metadata_that_disagrees_with_the_file() {
        let temp = tempdir().unwrap();
        let storage = crate::storage::Storage::open(temp.path()).unwrap();
        let asset = storage
            .import_asset_from_bytes(crate::asset::tests::MIN_PNG, Some("asset.png".to_owned()))
            .unwrap();
        let expected = BackupAssetMeta {
            asset_id: asset.id.clone(),
            archive_path: asset.relative_path.clone(),
            size_bytes: asset.byte_size,
            sha256: asset.sha256.clone(),
            mime_type: asset.mime_type.clone(),
        };
        let database_path = temp.path().join("kevera.sqlite3");
        drop(storage);

        validate_staged_database(&database_path, std::slice::from_ref(&expected)).unwrap();

        let connection = rusqlite::Connection::open(&database_path).unwrap();
        connection
            .execute(
                "UPDATE assets SET byte_size = -1 WHERE id = ?1",
                [&asset.id],
            )
            .unwrap();
        drop(connection);
        let invalid_size =
            validate_staged_database(&database_path, std::slice::from_ref(&expected)).unwrap_err();
        assert!(invalid_size.debug_context.contains("byte size"));

        let connection = rusqlite::Connection::open(&database_path).unwrap();
        connection
            .execute(
                "UPDATE assets SET byte_size = ?2, mime_type = 'image/jpeg' WHERE id = ?1",
                rusqlite::params![asset.id, asset.byte_size as i64],
            )
            .unwrap();
        drop(connection);
        let invalid_mime =
            validate_staged_database(&database_path, std::slice::from_ref(&expected)).unwrap_err();
        assert!(invalid_mime.debug_context.contains("MIME type"));

        let connection = rusqlite::Connection::open(&database_path).unwrap();
        connection
            .execute(
                "UPDATE assets SET mime_type = ?2, width = -1 WHERE id = ?1",
                rusqlite::params![asset.id, asset.mime_type],
            )
            .unwrap();
        drop(connection);
        let invalid_dimensions =
            validate_staged_database(&database_path, std::slice::from_ref(&expected)).unwrap_err();
        assert!(invalid_dimensions.debug_context.contains("dimensions"));
    }
}

#[cfg(test)]
mod api_key_tests {
    use super::*;

    #[test]
    fn backup_rejects_unbound_and_unrelated_secure_records() {
        for records in [
            serde_json::json!({"profile.example.api_key": "example-key"}),
            serde_json::json!({"unrelated.preference": "example-value"}),
            serde_json::json!({"profile.example.api_key": "{\"api_key\":\"example-key\"}"}),
        ] {
            let error = parse_backup_api_keys(&records.to_string()).unwrap_err();
            assert!(!error.debug_context.contains("example-key"));
        }
    }
}
