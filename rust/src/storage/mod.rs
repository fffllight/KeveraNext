pub mod album;
pub mod asset;
pub mod backup;
pub mod conversation;
pub mod generation;
pub mod message;
pub mod mutation;
pub mod prompt_library;
pub mod schema;
pub mod search;
pub mod tool;

#[cfg(test)]
mod tests;

pub use generation::StartedGeneration;
pub use mutation::EditUserMessageParams;
pub use tool::MutationImpact;

use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;

use crate::{asset::AssetStore, error::CoreError};

pub struct Storage {
    connection: Mutex<Connection>,
    pub(crate) asset_store: AssetStore,
    #[cfg(test)]
    pub(crate) fail_terminal_write: std::sync::atomic::AtomicBool,
}

impl Storage {
    pub fn open(data_directory: impl AsRef<Path>) -> Result<Self, CoreError> {
        fs::create_dir_all(data_directory.as_ref())?;
        let asset_store = AssetStore::new(data_directory.as_ref())?;
        let mut connection = Connection::open(data_directory.as_ref().join("kevera.sqlite3"))?;
        schema::init_database(&mut connection)?;

        let storage = Self {
            connection: Mutex::new(connection),
            asset_store,
            #[cfg(test)]
            fail_terminal_write: std::sync::atomic::AtomicBool::new(false),
        };
        storage.recover_interrupted_generations()?;
        storage.recover_interrupted_tool_runs()?;
        Ok(storage)
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>, CoreError> {
        self.connection
            .lock()
            .map_err(|error| CoreError::internal(format!("storage mutex poisoned: {error}")))
    }

    pub fn persist_asset(&self, asset: &crate::asset::Asset) -> Result<(), CoreError> {
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO assets (id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                asset.id,
                asset.mime_type,
                asset.byte_size as i64,
                asset.width as i64,
                asset.height as i64,
                asset.sha256,
                asset.relative_path,
                asset.original_file_name,
                asset.created_at_ms,
                asset.origin.as_str(),
            ],
        )?;
        Ok(())
    }

    pub fn import_asset_from_bytes(
        &self,
        bytes: &[u8],
        original_file_name: Option<String>,
    ) -> Result<crate::asset::Asset, CoreError> {
        let asset = self.asset_store.import_bytes(
            bytes,
            original_file_name,
            crate::asset::AssetOrigin::Upload,
        )?;
        self.persist_asset(&asset)?;
        Ok(asset)
    }

    pub fn asset_store(&self) -> &AssetStore {
        &self.asset_store
    }

    pub fn root_dir(&self) -> &Path {
        self.asset_store.root_dir()
    }

    #[cfg(test)]
    pub fn fail_next_terminal_write(&self) {
        self.fail_terminal_write
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(crate) fn now_ms() -> Result<i64, CoreError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| CoreError::storage(format!("system clock error: {error}")))?;
    i64::try_from(duration.as_millis())
        .map_err(|error| CoreError::storage(format!("timestamp overflow: {error}")))
}
