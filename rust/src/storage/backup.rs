use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

use rusqlite::Connection;

use super::{Storage, StorageExclusiveGuard};
use crate::{
    backup::{BackupManifest, create_sqlite_snapshot},
    error::CoreError,
};

const RESTORE_MARKER: &str = "restore_in_progress";

fn sync_directory(path: &Path) -> Result<(), CoreError> {
    File::open(path)?.sync_all()?;
    Ok(())
}

fn copy_recovery_entry(from: &Path, to: &Path) -> Result<(), CoreError> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_recovery_entry(&entry.path(), &to.join(entry.file_name()))?;
        }
        sync_directory(to)?;
    } else {
        fs::copy(from, to)?;
        File::open(to)?.sync_all()?;
    }
    Ok(())
}

pub(super) fn recover_interrupted_restore(root_dir: &Path) -> Result<(), CoreError> {
    let marker = root_dir.join(RESTORE_MARKER);
    let rollback_dir = root_dir.join("rollback_old");
    if !marker.exists() {
        if rollback_dir.exists() {
            fs::remove_dir_all(&rollback_dir)?;
            sync_directory(root_dir)?;
        }
        return Ok(());
    }

    // The database is always moved last. Its presence in rollback_old is the
    // durable boundary between "nothing was swapped" and "replacement files
    // may exist". Once that boundary is crossed, live files without a matching
    // rollback entry were created by the interrupted replacement and must go.
    let swap_started = rollback_dir.join("kevera.sqlite3").exists();
    for (name, is_directory) in [
        ("kevera.sqlite3-wal", false),
        ("kevera.sqlite3-shm", false),
        ("assets", true),
        ("kevera.sqlite3", false),
    ] {
        let rollback_path = rollback_dir.join(name);
        let live_path = root_dir.join(name);
        if rollback_path.exists() {
            if live_path.exists() {
                if is_directory {
                    fs::remove_dir_all(&live_path)?;
                } else {
                    fs::remove_file(&live_path)?;
                }
            }
            // Keep the originals until marker removal commits recovery. A
            // second interruption can then replay every copy from scratch.
            copy_recovery_entry(&rollback_path, &live_path)?;
        } else if swap_started && live_path.exists() {
            if is_directory {
                fs::remove_dir_all(&live_path)?;
            } else {
                fs::remove_file(&live_path)?;
            }
        }
    }

    if rollback_dir.exists() {
        sync_directory(&rollback_dir)?;
    }
    sync_directory(root_dir)?;
    fs::remove_file(&marker)?;
    sync_directory(root_dir)?;
    if rollback_dir.exists() {
        fs::remove_dir_all(&rollback_dir)?;
        sync_directory(root_dir)?;
    }
    Ok(())
}

fn create_restore_marker(root_dir: &Path) -> Result<(), CoreError> {
    let marker_path = root_dir.join(RESTORE_MARKER);
    let mut marker = File::create(&marker_path)?;
    marker.write_all(b"restore-v1\n")?;
    marker.sync_all()?;
    sync_directory(root_dir)?;
    Ok(())
}

impl Storage {
    pub fn create_database_snapshot(&self, dest_path: &Path) -> Result<(), CoreError> {
        let exclusive = self.reserve_exclusive()?;
        self.create_database_snapshot_exclusive(&exclusive, dest_path)
    }

    pub(crate) fn create_database_snapshot_exclusive(
        &self,
        exclusive: &StorageExclusiveGuard<'_>,
        dest_path: &Path,
    ) -> Result<(), CoreError> {
        let conn = exclusive.lock_connection()?;
        create_sqlite_snapshot(&conn, dest_path)
    }

    pub fn apply_restore(
        &self,
        staging_dir: &Path,
        manifest: &BackupManifest,
    ) -> Result<(), CoreError> {
        let exclusive = self.reserve_exclusive()?;
        self.apply_restore_exclusive(&exclusive, staging_dir, manifest)
    }

    pub(crate) fn apply_restore_exclusive(
        &self,
        exclusive: &StorageExclusiveGuard<'_>,
        staging_dir: &Path,
        manifest: &BackupManifest,
    ) -> Result<(), CoreError> {
        let mut conn_guard = exclusive.lock_connection()?;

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
            if root_dir.join(RESTORE_MARKER).exists() {
                return Err(CoreError::storage(format!(
                    "Previous restore recovery files still exist at {}; refusing to overwrite them",
                    rollback_dir.display()
                )));
            }
            fs::remove_dir_all(&rollback_dir)?;
            sync_directory(root_dir)?;
        }
        fs::create_dir_all(&rollback_dir)?;
        create_restore_marker(root_dir)?;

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
        if live_wal.exists() {
            match fs::rename(&live_wal, &rollback_wal) {
                Ok(()) => {}
                Err(error) => move_errors.push(format!("WAL: {error}")),
            }
        }
        if live_shm.exists() {
            match fs::rename(&live_shm, &rollback_shm) {
                Ok(()) => {}
                Err(error) => move_errors.push(format!("SHM: {error}")),
            }
        }
        if live_assets.exists() {
            match fs::rename(&live_assets, &rollback_assets) {
                Ok(()) => {}
                Err(error) => move_errors.push(format!("assets: {error}")),
            }
        }
        // Move the always-present database last. Its rollback entry is the
        // recovery phase marker proving that every earlier move succeeded.
        if move_errors.is_empty() {
            match fs::rename(&live_db, &rollback_db) {
                Ok(()) => {}
                Err(error) => move_errors.push(format!("database: {error}")),
            }
        }

        let perform_swap = || -> Result<Connection, CoreError> {
            if !move_errors.is_empty() {
                return Err(CoreError::storage(format!(
                    "Failed to move live files to rollback directory: {}",
                    move_errors.join("; ")
                )));
            }

            // Persist both sides of every rename before any replacement file is
            // created. The restore marker is already durable at this point.
            sync_directory(&rollback_dir)?;
            sync_directory(root_dir)?;

            // Copy staged DB to live_db
            fs::copy(&staged_db, &live_db)?;
            File::open(&live_db)?.sync_all()?;

            // Move or copy assets directory
            if staged_assets.exists() {
                if live_assets.exists() {
                    let _ = fs::remove_dir_all(&live_assets);
                }
                fs::create_dir_all(&live_assets)?;
                for entry in fs::read_dir(&staged_assets)? {
                    let entry = entry?;
                    let target = live_assets.join(entry.file_name());
                    fs::copy(entry.path(), &target)?;
                    File::open(target)?.sync_all()?;
                }
            } else {
                fs::create_dir_all(&live_assets)?;
            }
            sync_directory(&live_assets)?;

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

            sync_directory(root_dir)?;
            fs::remove_file(root_dir.join(RESTORE_MARKER))?;
            sync_directory(root_dir)?;

            Ok(new_conn)
        };

        match perform_swap() {
            Ok(new_conn) => {
                *conn_guard = new_conn;
                // Success: clean up rollback_dir
                if let Err(error) = fs::remove_dir_all(&rollback_dir) {
                    tracing::warn!(%error, "could not remove committed restore rollback directory");
                } else if let Err(error) = sync_directory(root_dir) {
                    tracing::warn!(%error, "could not sync committed restore cleanup");
                }
                Ok(())
            }
            Err(swap_err) => {
                let mut rollback_errors = Vec::new();

                if let Err(error) = recover_interrupted_restore(root_dir) {
                    return Err(CoreError::storage(format!(
                        "Restore failed during swap ({swap_err}); rollback recovery failed: {error}"
                    )));
                }

                match live_db
                    .is_file()
                    .then(|| Connection::open(&live_db))
                    .transpose()
                {
                    Ok(Some(mut restored_conn)) => {
                        match crate::storage::schema::init_database(&mut restored_conn) {
                            Ok(()) => *conn_guard = restored_conn,
                            Err(error) => {
                                rollback_errors.push(format!("initialize database: {error}"));
                            }
                        }
                    }
                    Ok(None) => rollback_errors.push("restored database is missing".to_owned()),
                    Err(error) => rollback_errors.push(format!("reopen database: {error}")),
                }

                if rollback_errors.is_empty() {
                    Err(CoreError::storage(format!(
                        "Restore failed during swap and was rolled back: {swap_err}"
                    )))
                } else {
                    Err(CoreError::storage(format!(
                        "Restore failed during swap ({swap_err}); original files were restored but the database could not be reopened: {}",
                        rollback_errors.join("; ")
                    )))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Duration};

    #[test]
    fn recovery_can_restart_after_assets_were_restored() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let rollback = root.join("rollback_old");
        fs::create_dir_all(rollback.join("assets")).unwrap();
        fs::write(rollback.join("assets/original.png"), b"original asset").unwrap();
        fs::write(rollback.join("kevera.sqlite3"), b"original database").unwrap();
        create_restore_marker(root).unwrap();
        // Force a failure after assets have been restored, before the database.
        fs::create_dir(root.join("kevera.sqlite3")).unwrap();
        assert!(recover_interrupted_restore(root).is_err());
        assert_eq!(
            fs::read(root.join("assets/original.png")).unwrap(),
            b"original asset"
        );
        assert!(rollback.join("assets/original.png").exists());
        fs::remove_dir(root.join("kevera.sqlite3")).unwrap();
        recover_interrupted_restore(root).unwrap();
        assert_eq!(
            fs::read(root.join("assets/original.png")).unwrap(),
            b"original asset"
        );
        assert_eq!(
            fs::read(root.join("kevera.sqlite3")).unwrap(),
            b"original database"
        );
        assert!(!root.join(RESTORE_MARKER).exists());
    }

    #[test]
    fn asset_operation_can_commit_while_restore_waits() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(directory.path()).unwrap());
        let operation = storage.reserve_asset_operation().unwrap();
        let asset = storage
            .asset_store()
            .import_bytes(
                crate::card::png_text::MINIMAL_PNG,
                None,
                crate::asset::AssetOrigin::Upload,
            )
            .unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker_storage = Arc::clone(&storage);
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let exclusive = worker_storage.reserve_exclusive().unwrap();
            let conn = exclusive.lock_connection().unwrap();
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM assets", [], |row| row.get(0))
                .unwrap();
            done_tx.send(count).unwrap();
        });
        started_rx.recv().unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(50)).is_err());
        storage.persist_asset(&asset).unwrap();
        drop(operation);
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(2)).unwrap(), 1);
        worker.join().unwrap();
    }

    #[test]
    fn restore_never_overwrites_existing_recovery_files() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let rollback_dir = directory.path().join("rollback_old");
        fs::create_dir_all(&rollback_dir).unwrap();
        create_restore_marker(directory.path()).unwrap();
        let recovery_file = rollback_dir.join("kevera.sqlite3");
        fs::write(&recovery_file, b"recovery data").unwrap();
        let manifest = BackupManifest {
            format: crate::backup::CURRENT_BACKUP_FORMAT.to_owned(),
            format_version: crate::backup::CURRENT_BACKUP_VERSION,
            created_at_ms: 0,
            source_schema_version: 1,
            database: crate::backup::BackupDatabaseMeta {
                path: "database.sqlite".to_owned(),
                size_bytes: 0,
                sha256: String::new(),
            },
            assets: Vec::new(),
            secrets_included: false,
        };

        let error = storage
            .apply_restore(&directory.path().join("staging"), &manifest)
            .unwrap_err();

        assert!(error.debug_context.contains("refusing to overwrite"));
        assert_eq!(fs::read(recovery_file).unwrap(), b"recovery data");
        storage.create_conversation("still live").unwrap();
    }

    #[test]
    fn open_rolls_back_an_interrupted_file_swap_before_opening_sqlite() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        storage.create_conversation("original").unwrap();
        drop(storage);

        let rollback_dir = directory.path().join("rollback_old");
        fs::create_dir(&rollback_dir).unwrap();
        fs::rename(
            directory.path().join("kevera.sqlite3"),
            rollback_dir.join("kevera.sqlite3"),
        )
        .unwrap();
        fs::rename(directory.path().join("assets"), rollback_dir.join("assets")).unwrap();
        create_restore_marker(directory.path()).unwrap();
        fs::write(
            directory.path().join("kevera.sqlite3"),
            b"partial replacement",
        )
        .unwrap();
        fs::create_dir(directory.path().join("assets")).unwrap();
        fs::write(
            directory.path().join("assets/replacement"),
            b"partial replacement",
        )
        .unwrap();
        fs::write(
            directory.path().join("kevera.sqlite3-wal"),
            b"replacement wal",
        )
        .unwrap();
        fs::write(
            directory.path().join("kevera.sqlite3-shm"),
            b"replacement shm",
        )
        .unwrap();

        recover_interrupted_restore(directory.path()).unwrap();
        assert!(!directory.path().join("kevera.sqlite3-wal").exists());
        assert!(!directory.path().join("kevera.sqlite3-shm").exists());
        assert!(!directory.path().join(RESTORE_MARKER).exists());
        assert!(!directory.path().join("rollback_old").exists());
        assert!(!directory.path().join("assets/replacement").exists());

        let reopened = Storage::open(directory.path()).unwrap();
        let conversations = reopened.list_conversations().unwrap();
        assert_eq!(conversations.len(), 1);
        assert_eq!(conversations[0].title, "original");
    }

    #[test]
    fn open_cleans_committed_restore_rollback_left_after_marker_removal() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        storage.create_conversation("live").unwrap();
        drop(storage);

        let rollback_dir = directory.path().join("rollback_old");
        fs::create_dir(&rollback_dir).unwrap();
        fs::write(rollback_dir.join("obsolete"), b"old").unwrap();

        let reopened = Storage::open(directory.path()).unwrap();
        assert!(!rollback_dir.exists());
        assert_eq!(reopened.list_conversations().unwrap()[0].title, "live");
    }

    #[test]
    fn exclusive_storage_gate_blocks_direct_writes_until_released() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(directory.path()).unwrap());
        let exclusive = storage.reserve_exclusive().unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let writer_storage = Arc::clone(&storage);
        let writer = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            writer_storage.create_conversation("after restore").unwrap();
            done_tx.send(()).unwrap();
        });

        started_rx.recv().unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(exclusive);
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        writer.join().unwrap();
        assert_eq!(storage.list_conversations().unwrap().len(), 1);
    }
}
