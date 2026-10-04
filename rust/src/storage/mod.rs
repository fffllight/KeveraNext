pub mod album;
pub mod asset;
pub mod backup;
mod branch;
pub(crate) mod context_summary;
pub mod conversation;
mod generated_image;
pub mod generation;
pub mod mcp_servers;
pub mod message;
pub mod mutation;
pub mod prompt_library;
pub mod provider_profiles;
pub mod scene_state;
pub mod schema;
pub mod search;
mod tavern;
pub mod tool;

#[cfg(test)]
mod tests;

pub use generation::StartedGeneration;
pub use mutation::EditUserMessageParams;
pub(crate) use tavern::TavernRegexChange;
pub(crate) use tavern::TavernScriptChange;
pub(crate) use tavern::WorldbookCommand;
pub(crate) use tavern::{TavernMessageChange, TavernMessageCreating, TavernSwipeVariableChange};
pub use tool::MutationImpact;

use std::{
    fs,
    ops::{Deref, DerefMut},
    path::Path,
    sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;

use crate::{asset::AssetStore, error::CoreError};

pub(crate) fn insert_asset_row(
    connection: &Connection,
    asset: &crate::asset::Asset,
) -> Result<(), CoreError> {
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

pub struct Storage {
    asset_operation_gate: RwLock<()>,
    operation_gate: RwLock<()>,
    connection: Mutex<Connection>,
    pub(crate) asset_store: AssetStore,
    #[cfg(test)]
    pub(crate) fail_terminal_write: std::sync::atomic::AtomicBool,
}

pub(crate) struct StorageConnectionGuard<'a> {
    _operation: RwLockReadGuard<'a, ()>,
    connection: MutexGuard<'a, Connection>,
}

impl Deref for StorageConnectionGuard<'_> {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        &self.connection
    }
}

impl DerefMut for StorageConnectionGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.connection
    }
}

pub(crate) struct StorageExclusiveGuard<'a> {
    storage: &'a Storage,
    _operation: RwLockWriteGuard<'a, ()>,
    _assets: RwLockWriteGuard<'a, ()>,
}

impl StorageExclusiveGuard<'_> {
    pub(crate) fn lock_connection(&self) -> Result<MutexGuard<'_, Connection>, CoreError> {
        self.storage
            .connection
            .lock()
            .map_err(|error| CoreError::internal(format!("storage mutex poisoned: {error}")))
    }
}

impl Storage {
    pub fn open(data_directory: impl AsRef<Path>) -> Result<Self, CoreError> {
        fs::create_dir_all(data_directory.as_ref())?;
        backup::recover_interrupted_restore(data_directory.as_ref())?;
        let asset_store = AssetStore::new(data_directory.as_ref())?;
        let mut connection = Connection::open(data_directory.as_ref().join("kevera.sqlite3"))?;
        schema::init_database(&mut connection)?;

        let storage = Self {
            asset_operation_gate: RwLock::new(()),
            operation_gate: RwLock::new(()),
            connection: Mutex::new(connection),
            asset_store,
            #[cfg(test)]
            fail_terminal_write: std::sync::atomic::AtomicBool::new(false),
        };
        storage.recover_interrupted_generations()?;
        storage.recover_interrupted_tool_runs()?;
        storage.remove_untracked_asset_files()?;
        Ok(storage)
    }

    pub(crate) fn lock(&self) -> Result<StorageConnectionGuard<'_>, CoreError> {
        let operation = self
            .operation_gate
            .read()
            .map_err(|error| CoreError::internal(format!("storage gate poisoned: {error}")))?;
        let connection = self
            .connection
            .lock()
            .map_err(|error| CoreError::internal(format!("storage mutex poisoned: {error}")))?;
        Ok(StorageConnectionGuard {
            _operation: operation,
            connection,
        })
    }

    pub(crate) fn reserve_exclusive(&self) -> Result<StorageExclusiveGuard<'_>, CoreError> {
        // Asset imports may acquire the database gate after writing files.
        // Wait for those whole operations before taking the database gate.
        let assets = self.asset_operation_gate.write().map_err(|error| {
            CoreError::internal(format!("asset operation gate poisoned: {error}"))
        })?;
        let operation = self
            .operation_gate
            .write()
            .map_err(|error| CoreError::internal(format!("storage gate poisoned: {error}")))?;
        Ok(StorageExclusiveGuard {
            storage: self,
            _operation: operation,
            _assets: assets,
        })
    }

    pub(crate) fn reserve_asset_operation(&self) -> Result<RwLockReadGuard<'_, ()>, CoreError> {
        self.asset_operation_gate
            .read()
            .map_err(|error| CoreError::internal(format!("asset operation gate poisoned: {error}")))
    }

    #[cfg(test)]
    pub fn persist_asset(&self, asset: &crate::asset::Asset) -> Result<(), CoreError> {
        let connection = self.lock()?;
        insert_asset_row(&connection, asset)
    }

    #[cfg(test)]
    pub fn import_asset_from_bytes(
        &self,
        bytes: &[u8],
        original_file_name: Option<String>,
    ) -> Result<crate::asset::Asset, CoreError> {
        let _operation = self
            .operation_gate
            .read()
            .map_err(|error| CoreError::internal(format!("storage gate poisoned: {error}")))?;
        let asset = self.asset_store.import_bytes(
            bytes,
            original_file_name,
            crate::asset::AssetOrigin::Upload,
        )?;
        let persist_result = (|| {
            let connection = self
                .connection
                .lock()
                .map_err(|error| CoreError::internal(format!("storage mutex poisoned: {error}")))?;
            insert_asset_row(&connection, &asset)
        })();
        if let Err(error) = persist_result {
            if let Err(cleanup_error) = self.asset_store.delete_file(&asset.relative_path) {
                tracing::warn!(
                    asset_id = %asset.id,
                    ?cleanup_error,
                    "failed to remove unpersisted asset file"
                );
            }
            return Err(error);
        }
        Ok(asset)
    }

    pub fn asset_store(&self) -> &AssetStore {
        &self.asset_store
    }

    fn remove_untracked_asset_files(&self) -> Result<(), CoreError> {
        let tracked_relative_paths = {
            let connection = self.lock()?;
            let mut statement = connection.prepare("SELECT relative_path FROM assets")?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<std::collections::HashSet<_>, _>>()?
        };
        let removed = self
            .asset_store
            .delete_untracked_files(&tracked_relative_paths)?;
        if removed > 0 {
            tracing::info!(
                removed,
                "removed untracked asset files during startup recovery"
            );
        }
        Ok(())
    }

    pub fn root_dir(&self) -> &Path {
        self.asset_store.root_dir()
    }

    #[cfg(test)]
    pub fn fail_next_terminal_write(&self) {
        self.fail_terminal_write
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn list_provider_profiles(
        &self,
    ) -> Result<Vec<provider_profiles::ProviderProfileRow>, CoreError> {
        let conn = self.lock()?;
        provider_profiles::list_provider_profiles(&conn)
    }

    pub(crate) fn get_provider_profile(
        &self,
        id: &str,
    ) -> Result<Option<provider_profiles::ProviderProfileRow>, CoreError> {
        let conn = self.lock()?;
        provider_profiles::get_provider_profile(&conn, id)
    }

    pub(crate) fn insert_provider_profile(
        &self,
        row: &provider_profiles::ProviderProfileRow,
    ) -> Result<(), CoreError> {
        let conn = self.lock()?;
        provider_profiles::insert_provider_profile(&conn, row)
    }

    #[cfg(test)]
    pub(crate) fn update_provider_profile(
        &self,
        row: &provider_profiles::ProviderProfileRow,
    ) -> Result<(), CoreError> {
        let conn = self.lock()?;
        provider_profiles::update_provider_profile(&conn, row)
    }

    #[cfg(test)]
    pub(crate) fn delete_provider_profile(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.lock()?;
        provider_profiles::delete_provider_profile(&conn, id)
    }

    pub(crate) fn next_provider_profile_position(&self) -> Result<i64, CoreError> {
        let conn = self.lock()?;
        provider_profiles::next_provider_profile_position(&conn)
    }

    pub(crate) fn get_active_provider_profile_id(&self) -> Result<Option<String>, CoreError> {
        let conn = self.lock()?;
        provider_profiles::get_active_provider_profile_id(&conn)
    }

    pub(crate) fn set_active_provider_profile_id(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.lock()?;
        provider_profiles::set_active_provider_profile_id(&conn, id)
    }

    pub(crate) fn clear_active_provider_profile_id(&self) -> Result<(), CoreError> {
        let conn = self.lock()?;
        provider_profiles::clear_active_provider_profile_id(&conn)
    }

    pub(crate) fn list_mcp_servers(&self) -> Result<Vec<mcp_servers::McpServerRow>, CoreError> {
        let conn = self.lock()?;
        mcp_servers::list_mcp_servers(&conn)
    }

    pub(crate) fn get_mcp_server(
        &self,
        id: &str,
    ) -> Result<Option<mcp_servers::McpServerRow>, CoreError> {
        let conn = self.lock()?;
        mcp_servers::get_mcp_server(&conn, id)
    }

    pub(crate) fn insert_mcp_server(
        &self,
        row: &mcp_servers::McpServerRow,
    ) -> Result<(), CoreError> {
        let conn = self.lock()?;
        mcp_servers::insert_mcp_server(&conn, row)
    }

    pub(crate) fn update_mcp_server(
        &self,
        row: &mcp_servers::McpServerRow,
    ) -> Result<(), CoreError> {
        let conn = self.lock()?;
        mcp_servers::update_mcp_server(&conn, row)
    }

    #[cfg(test)]
    pub(crate) fn delete_mcp_server(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.lock()?;
        mcp_servers::delete_mcp_server(&conn, id)
    }

    pub(crate) fn next_mcp_server_position(&self) -> Result<i64, CoreError> {
        let conn = self.lock()?;
        mcp_servers::next_mcp_server_position(&conn)
    }
}

/// One UTC stamp for prompt macros. SQLite supplies the calendar fields so no
/// date arithmetic lives here; Core's JS side converts it to device-local time.
pub(crate) fn now_rfc3339(connection: &rusqlite::Connection) -> Result<String, CoreError> {
    connection
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |row| {
            row.get::<_, String>(0)
        })
        .map_err(Into::into)
}

pub(crate) fn now_ms() -> Result<i64, CoreError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| CoreError::storage(format!("system clock error: {error}")))?;
    i64::try_from(duration.as_millis())
        .map_err(|error| CoreError::storage(format!("timestamp overflow: {error}")))
}
