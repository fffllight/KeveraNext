use std::{fs, path::Path};

use rusqlite::Connection;

use super::Storage;
use crate::{
    backup::{BackupManifest, create_sqlite_snapshot},
    error::CoreError,
};

impl Storage {
    pub fn create_database_snapshot(&self, dest_path: &Path) -> Result<(), CoreError> {
        let conn = self.lock()?;
        create_sqlite_snapshot(&conn, dest_path)
    }

    pub fn apply_restore(
        &self,
        staging_dir: &Path,
        manifest: &BackupManifest,
    ) -> Result<(), CoreError> {
        let mut conn_guard = self.lock()?;

        let root_dir = self.root_dir();
        let live_db = root_dir.join("kevera.sqlite3");
        let live_wal = root_dir.join("kevera.sqlite3-wal");
        let live_shm = root_dir.join("kevera.sqlite3-shm");
        let live_assets = root_dir.join("assets");
        let rollback_dir = root_dir.join("rollback_old");

        let staged_db = staging_dir.join(&manifest.database.path);
        let staged_assets = staging_dir.join("assets");

        // 1. Prepare rollback directory
        if rollback_dir.exists() {
            fs::remove_dir_all(&rollback_dir)?;
        }
        fs::create_dir_all(&rollback_dir)?;

        // 2. Temporarily close live connection by replacing it with an in-memory connection
        let temp_conn = Connection::open_in_memory()?;
        let old_conn = std::mem::replace(&mut *conn_guard, temp_conn);
        drop(old_conn); // Released all locks on live_db, live_wal, live_shm

        // 3. Move live files into rollback_old
        let rollback_db = rollback_dir.join("kevera.sqlite3");
        let rollback_wal = rollback_dir.join("kevera.sqlite3-wal");
        let rollback_shm = rollback_dir.join("kevera.sqlite3-shm");
        let rollback_assets = rollback_dir.join("assets");

        let mut move_errors = Vec::new();
        if live_db.exists()
            && let Err(e) = fs::rename(&live_db, &rollback_db)
        {
            move_errors.push(e);
        }
        if live_wal.exists() {
            let _ = fs::rename(&live_wal, &rollback_wal);
        }
        if live_shm.exists() {
            let _ = fs::rename(&live_shm, &rollback_shm);
        }
        if live_assets.exists()
            && let Err(e) = fs::rename(&live_assets, &rollback_assets)
        {
            move_errors.push(e);
        }

        let perform_swap = || -> Result<Connection, CoreError> {
            if !move_errors.is_empty() {
                return Err(CoreError::storage(
                    "Failed to move live files to rollback directory",
                ));
            }

            // Copy staged DB to live_db
            fs::copy(&staged_db, &live_db)?;

            // Move or copy assets directory
            if staged_assets.exists() {
                if live_assets.exists() {
                    let _ = fs::remove_dir_all(&live_assets);
                }
                fs::create_dir_all(&live_assets)?;
                for entry in fs::read_dir(&staged_assets)? {
                    let entry = entry?;
                    let target = live_assets.join(entry.file_name());
                    fs::copy(entry.path(), target)?;
                }
            } else {
                fs::create_dir_all(&live_assets)?;
            }

            // Ensure NO leftover WAL/SHM from previous live db
            let _ = fs::remove_file(&live_wal);
            let _ = fs::remove_file(&live_shm);

            // Open new connection
            let mut new_conn = Connection::open(&live_db)?;
            crate::storage::schema::init_database(&mut new_conn)?;

            // Rebuild FTS5 search index
            let tx = new_conn.transaction()?;
            super::search::rebuild_search_index_in_tx(&tx)?;
            tx.commit()?;

            Ok(new_conn)
        };

        match perform_swap() {
            Ok(new_conn) => {
                *conn_guard = new_conn;
                // Success: clean up rollback_dir
                let _ = fs::remove_dir_all(&rollback_dir);
                Ok(())
            }
            Err(swap_err) => {
                // ROLLBACK:
                let _ = fs::remove_file(&live_db);
                let _ = fs::remove_file(&live_wal);
                let _ = fs::remove_file(&live_shm);
                let _ = fs::remove_dir_all(&live_assets);

                if rollback_db.exists() {
                    let _ = fs::rename(&rollback_db, &live_db);
                }
                if rollback_wal.exists() {
                    let _ = fs::rename(&rollback_wal, &live_wal);
                }
                if rollback_shm.exists() {
                    let _ = fs::rename(&rollback_shm, &live_shm);
                }
                if rollback_assets.exists() {
                    let _ = fs::rename(&rollback_assets, &live_assets);
                }

                // Reopen previous connection
                if let Ok(mut restored_conn) = Connection::open(&live_db) {
                    let _ = crate::storage::schema::init_database(&mut restored_conn);
                    *conn_guard = restored_conn;
                }

                Err(CoreError::storage(format!(
                    "Restore failed during swap and was rolled back: {swap_err}"
                )))
            }
        }
    }
}
