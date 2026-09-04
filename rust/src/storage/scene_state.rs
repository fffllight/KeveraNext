use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{Storage, now_ms};
use crate::{
    error::CoreError,
    scene_state::{
        SceneState, SceneStateChange, SceneStateSettings, SceneStateSnapshot,
        compute_scene_state_diff,
    },
};

const SETTINGS_KEY: &str = "scene_state.settings";

impl Storage {
    pub fn get_scene_state_settings(&self) -> Result<SceneStateSettings, CoreError> {
        let connection = self.lock()?;
        let json_opt: Option<String> = connection
            .query_row(
                "SELECT value_json FROM business_settings WHERE key = ?1",
                [SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()?;

        match json_opt {
            Some(json) => {
                serde_json::from_str(&json).map_err(|e| CoreError::storage(e.to_string()))
            }
            None => Ok(SceneStateSettings::default()),
        }
    }

    pub fn set_scene_state_settings(&self, settings: &SceneStateSettings) -> Result<(), CoreError> {
        let now = now_ms()?;
        let json =
            serde_json::to_string(settings).map_err(|e| CoreError::storage(e.to_string()))?;
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO business_settings(key, value_json, updated_at_ms)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
               value_json = excluded.value_json,
               updated_at_ms = excluded.updated_at_ms",
            params![SETTINGS_KEY, json, now],
        )?;
        Ok(())
    }

    pub fn get_active_scene_snapshot(
        &self,
        conversation_id: &str,
    ) -> Result<Option<SceneStateSnapshot>, CoreError> {
        let connection = self.lock()?;
        get_active_scene_snapshot_conn(&connection, conversation_id)
    }

    pub fn get_active_scene_state(&self, conversation_id: &str) -> Result<SceneState, CoreError> {
        let connection = self.lock()?;
        match get_active_scene_snapshot_conn(&connection, conversation_id)? {
            Some(snapshot) => Ok(snapshot.state),
            None => Ok(SceneState::default()),
        }
    }

    pub fn get_scene_snapshot_by_id(
        &self,
        snapshot_id: &str,
    ) -> Result<Option<SceneStateSnapshot>, CoreError> {
        let connection = self.lock()?;
        let mut stmt = connection.prepare(
            "SELECT id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
             FROM scene_state_snapshots
             WHERE id = ?1",
        )?;
        let row_opt = stmt
            .query_row([snapshot_id], |row| {
                Ok(RawSnapshotRow {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    parent_snapshot_id: row.get(2)?,
                    anchor_message_id: row.get(3)?,
                    revision: row.get(4)?,
                    state_json: row.get(5)?,
                    created_at_ms: row.get(6)?,
                })
            })
            .optional()?;

        row_opt.map(RawSnapshotRow::into_snapshot).transpose()
    }

    pub fn get_scene_snapshot_for_message(
        &self,
        message_id: &str,
    ) -> Result<Option<SceneStateSnapshot>, CoreError> {
        let connection = self.lock()?;
        let mut stmt = connection.prepare(
            "SELECT id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
             FROM scene_state_snapshots
             WHERE anchor_message_id = ?1",
        )?;
        let row_opt = stmt
            .query_row([message_id], |row| {
                Ok(RawSnapshotRow {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    parent_snapshot_id: row.get(2)?,
                    anchor_message_id: row.get(3)?,
                    revision: row.get(4)?,
                    state_json: row.get(5)?,
                    created_at_ms: row.get(6)?,
                })
            })
            .optional()?;

        row_opt.map(RawSnapshotRow::into_snapshot).transpose()
    }

    pub fn update_scene_state_manually(
        &self,
        conversation_id: &str,
        state: &SceneState,
        expected_snapshot_id: Option<&str>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshot, CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;

        let bound_character_id: Option<String> = tx
            .query_row(
                "SELECT character_id FROM conversations WHERE id = ?1",
                [conversation_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Conversation does not exist."))?;
        let active_snapshot = get_active_scene_snapshot_conn(&tx, conversation_id)?;
        let matches_expected_snapshot = match (
            expected_snapshot_id,
            expected_revision,
            active_snapshot.as_ref(),
        ) {
            (None, None, None) => true,
            (Some(expected_id), Some(expected_revision), Some(snapshot)) => {
                snapshot.id == expected_id && snapshot.revision == expected_revision
            }
            _ => false,
        };
        if !matches_expected_snapshot {
            return Err(CoreError::invalid_input(
                "Scene State changed since this page was opened. Reload and try again.",
            ));
        }
        let mut allowed_character_ids = active_snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .state
                    .characters
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Some(character_id) = bound_character_id
            && !allowed_character_ids.contains(&character_id)
        {
            allowed_character_ids.push(character_id);
        }
        crate::scene_state::validation::validate_manual_state(state, &allowed_character_ids)
            .map_err(CoreError::invalid_input)?;
        let state_json =
            serde_json::to_string(state).map_err(|e| CoreError::storage(e.to_string()))?;

        // Determine current active anchor:
        let active_assistant_id: Option<String> = tx
            .query_row(
                "SELECT id FROM messages
                 WHERE conversation_id = ?1
                   AND role = 'assistant'
                   AND status = 'complete'
                   AND (variant_group_id IS NULL OR variant_active = 1)
                 ORDER BY position DESC
                 LIMIT 1",
                [conversation_id],
                |row| row.get(0),
            )
            .optional()?;

        let updated_snapshot = if let Some(anchor_id) = active_assistant_id {
            let existing: Option<(String, Option<String>, i64)> = tx
                .query_row(
                    "SELECT id, parent_snapshot_id, revision FROM scene_state_snapshots
                     WHERE conversation_id = ?1 AND anchor_message_id = ?2",
                    params![conversation_id, anchor_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;

            if let Some((snap_id, parent_snapshot_id, rev)) = existing {
                tx.execute(
                    "UPDATE scene_state_snapshots
                     SET revision = ?2, state_json = ?3, created_at_ms = ?4
                     WHERE id = ?1",
                    params![snap_id, rev + 1, state_json, now],
                )?;
                SceneStateSnapshot {
                    id: snap_id,
                    conversation_id: conversation_id.to_owned(),
                    parent_snapshot_id,
                    anchor_message_id: Some(anchor_id),
                    revision: rev + 1,
                    state: state.clone(),
                    created_at_ms: now,
                }
            } else {
                let snap_id = Uuid::new_v4().to_string();
                let parent_snapshot_id =
                    active_snapshot.as_ref().map(|snapshot| snapshot.id.clone());
                tx.execute(
                    "INSERT INTO scene_state_snapshots(
                       id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)",
                    params![
                        snap_id,
                        conversation_id,
                        parent_snapshot_id,
                        anchor_id,
                        state_json,
                        now
                    ],
                )?;
                SceneStateSnapshot {
                    id: snap_id,
                    conversation_id: conversation_id.to_owned(),
                    parent_snapshot_id,
                    anchor_message_id: Some(anchor_id),
                    revision: 1,
                    state: state.clone(),
                    created_at_ms: now,
                }
            }
        } else {
            // Conversation root snapshot (anchor_message_id IS NULL)
            let existing_root: Option<(String, i64)> = tx
                .query_row(
                    "SELECT id, revision FROM scene_state_snapshots
                     WHERE conversation_id = ?1 AND anchor_message_id IS NULL",
                    [conversation_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;

            if let Some((root_id, rev)) = existing_root {
                tx.execute(
                    "UPDATE scene_state_snapshots
                     SET revision = ?2, state_json = ?3, created_at_ms = ?4
                     WHERE id = ?1",
                    params![root_id, rev + 1, state_json, now],
                )?;
                SceneStateSnapshot {
                    id: root_id,
                    conversation_id: conversation_id.to_owned(),
                    parent_snapshot_id: None,
                    anchor_message_id: None,
                    revision: rev + 1,
                    state: state.clone(),
                    created_at_ms: now,
                }
            } else {
                let root_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO scene_state_snapshots(
                       id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
                     ) VALUES (?1, ?2, NULL, NULL, 1, ?3, ?4)",
                    params![root_id, conversation_id, state_json, now],
                )?;
                SceneStateSnapshot {
                    id: root_id,
                    conversation_id: conversation_id.to_owned(),
                    parent_snapshot_id: None,
                    anchor_message_id: None,
                    revision: 1,
                    state: state.clone(),
                    created_at_ms: now,
                }
            }
        };

        tx.commit()?;
        Ok(updated_snapshot)
    }

    pub fn set_scene_state_field_lock(
        &self,
        conversation_id: &str,
        path: &str,
        locked: bool,
        expected_snapshot_id: Option<&str>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshot, CoreError> {
        let active_snapshot = self.get_active_scene_snapshot(conversation_id)?;
        let mut current_state = match active_snapshot {
            Some(snapshot) => snapshot.state,
            None => SceneState::default(),
        };
        let normalized = crate::scene_state::normalize_path(path);
        let mut allowed_character_ids =
            current_state.characters.keys().cloned().collect::<Vec<_>>();
        let conversation = self
            .get_conversation(conversation_id)?
            .ok_or_else(|| CoreError::invalid_input("Conversation does not exist."))?;
        if let Some(character_id) = conversation.character_id
            && !allowed_character_ids.contains(&character_id)
        {
            allowed_character_ids.push(character_id);
        }
        if !crate::scene_state::validation::is_valid_lock_path(&normalized, &allowed_character_ids)
        {
            return Err(CoreError::invalid_input(format!(
                "Scene State lock path '{normalized}' is invalid."
            )));
        }
        if locked {
            current_state.locked_fields.insert(normalized);
        } else {
            current_state.locked_fields.remove(&normalized);
        }
        self.update_scene_state_manually(
            conversation_id,
            &current_state,
            expected_snapshot_id,
            expected_revision,
        )
    }

    pub fn get_base_scene_state_for_generation(
        &self,
        conversation_id: &str,
        generation_id: &str,
        assistant_message_id: &str,
    ) -> Result<(SceneState, Option<String>), CoreError> {
        let connection = self.lock()?;

        // Check generation kind
        let kind: Option<String> = connection
            .query_row(
                "SELECT kind FROM generations WHERE id = ?1",
                [generation_id],
                |row| row.get(0),
            )
            .optional()?;

        if kind.as_deref() == Some("continue") {
            // For continue, base state is the assistant message's current snapshot
            let snap = get_snapshot_for_anchor(&connection, conversation_id, assistant_message_id)?;
            if let Some(s) = snap {
                return Ok((s.state, Some(s.id)));
            }
            if let Some(s) = get_active_scene_snapshot_conn(&connection, conversation_id)? {
                return Ok((s.state, Some(s.id)));
            }
            return Ok((SceneState::default(), None));
        }

        // For normal generations, find the nearest visible completed assistant
        // snapshot before the new placeholder. Failed/cancelled/interrupted
        // messages intentionally have no snapshot and must not reset lineage.
        let pos_opt: Option<i64> = connection
            .query_row(
                "SELECT position FROM messages WHERE id = ?1",
                [assistant_message_id],
                |row| row.get(0),
            )
            .optional()?;

        let previous_snapshot = match pos_opt {
            Some(position) => {
                get_latest_anchored_snapshot_conn(&connection, conversation_id, Some(position))?
            }
            None => get_latest_anchored_snapshot_conn(&connection, conversation_id, None)?,
        };
        if let Some(snap) = previous_snapshot {
            return Ok((snap.state, Some(snap.id)));
        }

        // Fall back to root snapshot
        if let Some(root_snap) = get_root_snapshot(&connection, conversation_id)? {
            return Ok((root_snap.state, Some(root_snap.id)));
        }

        Ok((SceneState::default(), None))
    }

    pub fn list_scene_state_changes(
        &self,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<Vec<SceneStateChange>, CoreError> {
        let connection = self.lock()?;
        let curr_snap = get_snapshot_for_anchor(&connection, conversation_id, message_id)?;
        let Some(curr) = curr_snap else {
            return Ok(Vec::new());
        };

        let before_state = match &curr.parent_snapshot_id {
            Some(parent_id) => {
                let parent_snap = connection
                    .query_row(
                        "SELECT state_json FROM scene_state_snapshots WHERE id = ?1",
                        [parent_id],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?;
                match parent_snap {
                    Some(json) => serde_json::from_str(&json)
                        .map_err(|error| CoreError::storage(error.to_string()))?,
                    None => SceneState::default(),
                }
            }
            None => SceneState::default(),
        };

        Ok(compute_scene_state_diff(&before_state, &curr.state))
    }
}

pub(crate) fn save_scene_snapshot_in_tx(
    tx: &Transaction<'_>,
    conversation_id: &str,
    parent_snapshot_id: Option<&str>,
    anchor_message_id: &str,
    state: &SceneState,
    now: i64,
) -> Result<String, CoreError> {
    let snapshot_id = Uuid::new_v4().to_string();
    let state_json = serde_json::to_string(state).map_err(|e| CoreError::storage(e.to_string()))?;

    // Check if snapshot for this anchor already exists (e.g. continue flow)
    let existing_id: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, revision FROM scene_state_snapshots
             WHERE conversation_id = ?1 AND anchor_message_id = ?2",
            params![conversation_id, anchor_message_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    if let Some((id, rev)) = existing_id {
        tx.execute(
            "UPDATE scene_state_snapshots
             SET revision = ?2, state_json = ?3, created_at_ms = ?4
             WHERE id = ?1",
            params![id, rev + 1, state_json, now],
        )?;
        Ok(id)
    } else {
        tx.execute(
            "INSERT INTO scene_state_snapshots(
               id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)",
            params![
                snapshot_id,
                conversation_id,
                parent_snapshot_id,
                anchor_message_id,
                state_json,
                now
            ],
        )?;
        Ok(snapshot_id)
    }
}

struct RawSnapshotRow {
    id: String,
    conversation_id: String,
    parent_snapshot_id: Option<String>,
    anchor_message_id: Option<String>,
    revision: i64,
    state_json: String,
    created_at_ms: i64,
}

impl RawSnapshotRow {
    fn into_snapshot(self) -> Result<SceneStateSnapshot, CoreError> {
        let state: SceneState = serde_json::from_str(&self.state_json)
            .map_err(|e| CoreError::storage(e.to_string()))?;
        Ok(SceneStateSnapshot {
            id: self.id,
            conversation_id: self.conversation_id,
            parent_snapshot_id: self.parent_snapshot_id,
            anchor_message_id: self.anchor_message_id,
            revision: self.revision,
            state,
            created_at_ms: self.created_at_ms,
        })
    }
}

fn get_active_scene_snapshot_conn(
    conn: &Connection,
    conversation_id: &str,
) -> Result<Option<SceneStateSnapshot>, CoreError> {
    if let Some(snap) = get_latest_anchored_snapshot_conn(conn, conversation_id, None)? {
        return Ok(Some(snap));
    }

    get_root_snapshot(conn, conversation_id)
}

fn get_latest_anchored_snapshot_conn(
    conn: &Connection,
    conversation_id: &str,
    before_position: Option<i64>,
) -> Result<Option<SceneStateSnapshot>, CoreError> {
    let sql = if before_position.is_some() {
        "SELECT s.id, s.conversation_id, s.parent_snapshot_id, s.anchor_message_id,
                s.revision, s.state_json, s.created_at_ms
         FROM messages m
         JOIN scene_state_snapshots s ON s.anchor_message_id = m.id
         WHERE m.conversation_id = ?1
           AND m.role = 'assistant'
           AND m.status = 'complete'
           AND m.position < ?2
           AND (m.variant_group_id IS NULL OR m.variant_active = 1)
         ORDER BY m.position DESC
         LIMIT 1"
    } else {
        "SELECT s.id, s.conversation_id, s.parent_snapshot_id, s.anchor_message_id,
                s.revision, s.state_json, s.created_at_ms
         FROM messages m
         JOIN scene_state_snapshots s ON s.anchor_message_id = m.id
         WHERE m.conversation_id = ?1
           AND m.role = 'assistant'
           AND m.status = 'complete'
           AND (m.variant_group_id IS NULL OR m.variant_active = 1)
         ORDER BY m.position DESC
         LIMIT 1"
    };
    let mut statement = conn.prepare(sql)?;
    let row = match before_position {
        Some(position) => statement
            .query_row(params![conversation_id, position], raw_snapshot_from_row)
            .optional()?,
        None => statement
            .query_row([conversation_id], raw_snapshot_from_row)
            .optional()?,
    };
    row.map(RawSnapshotRow::into_snapshot).transpose()
}

fn raw_snapshot_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawSnapshotRow> {
    Ok(RawSnapshotRow {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        parent_snapshot_id: row.get(2)?,
        anchor_message_id: row.get(3)?,
        revision: row.get(4)?,
        state_json: row.get(5)?,
        created_at_ms: row.get(6)?,
    })
}

fn get_snapshot_for_anchor(
    conn: &Connection,
    conversation_id: &str,
    anchor_message_id: &str,
) -> Result<Option<SceneStateSnapshot>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
         FROM scene_state_snapshots
         WHERE conversation_id = ?1 AND anchor_message_id = ?2",
    )?;
    let row_opt = stmt
        .query_row(params![conversation_id, anchor_message_id], |row| {
            Ok(RawSnapshotRow {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                parent_snapshot_id: row.get(2)?,
                anchor_message_id: row.get(3)?,
                revision: row.get(4)?,
                state_json: row.get(5)?,
                created_at_ms: row.get(6)?,
            })
        })
        .optional()?;

    row_opt.map(RawSnapshotRow::into_snapshot).transpose()
}

fn get_root_snapshot(
    conn: &Connection,
    conversation_id: &str,
) -> Result<Option<SceneStateSnapshot>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
         FROM scene_state_snapshots
         WHERE conversation_id = ?1 AND anchor_message_id IS NULL",
    )?;
    let row_opt = stmt
        .query_row([conversation_id], |row| {
            Ok(RawSnapshotRow {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                parent_snapshot_id: row.get(2)?,
                anchor_message_id: row.get(3)?,
                revision: row.get(4)?,
                state_json: row.get(5)?,
                created_at_ms: row.get(6)?,
            })
        })
        .optional()?;

    row_opt.map(RawSnapshotRow::into_snapshot).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::MessagePart;
    use crate::scene_state::CustomVariableValue;

    #[test]
    fn scene_state_settings_roundtrip_and_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();

        // Defaults
        let default_settings = storage.get_scene_state_settings().unwrap();
        assert!(default_settings.enabled);
        assert!(default_settings.allow_model_updates);
        assert!(default_settings.inject_into_prompt);
        assert!(default_settings.show_state_changes);

        // Update
        let mut custom = default_settings.clone();
        custom.inject_into_prompt = false;
        custom.allow_model_updates = false;
        storage.set_scene_state_settings(&custom).unwrap();

        let loaded = storage.get_scene_state_settings().unwrap();
        assert!(!loaded.inject_into_prompt);
        assert!(!loaded.allow_model_updates);
        assert!(loaded.enabled);
    }

    #[test]
    fn manual_scene_state_edit_and_locks() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let conv = storage.create_conversation("Test").unwrap();

        // Initially empty
        let initial = storage.get_active_scene_state(&conv.id).unwrap();
        assert!(initial.is_empty());

        // Manually update
        let mut state = SceneState::default();
        state.scene.location = Some("Library".to_owned());
        state.scene.time = Some("Evening".to_owned());
        state
            .variables
            .insert("affinity".to_owned(), CustomVariableValue::Number(42.0));

        let saved = storage
            .update_scene_state_manually(&conv.id, &state, None, None)
            .unwrap();
        assert_eq!(saved.state.scene.location.as_deref(), Some("Library"));

        let loaded = storage.get_active_scene_state(&conv.id).unwrap();
        assert_eq!(loaded.scene.location.as_deref(), Some("Library"));
        assert_eq!(loaded.scene.time.as_deref(), Some("Evening"));
        assert_eq!(
            loaded.variables.get("affinity"),
            Some(&CustomVariableValue::Number(42.0))
        );

        // Lock a field
        storage
            .set_scene_state_field_lock(
                &conv.id,
                "scene.location",
                true,
                Some(&saved.id),
                Some(saved.revision),
            )
            .unwrap();
        let locked = storage.get_active_scene_state(&conv.id).unwrap();
        assert!(locked.locked_fields.contains("scene.location"));

        // Unlock
        let locked_snapshot = storage
            .get_active_scene_snapshot(&conv.id)
            .unwrap()
            .unwrap();
        storage
            .set_scene_state_field_lock(
                &conv.id,
                "scene.location",
                false,
                Some(&locked_snapshot.id),
                Some(locked_snapshot.revision),
            )
            .unwrap();
        let unlocked = storage.get_active_scene_state(&conv.id).unwrap();
        assert!(!unlocked.locked_fields.contains("scene.location"));
    }

    #[test]
    fn manual_scene_state_edit_rejects_stale_snapshot_identity_and_revision() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let conversation = storage.create_conversation("Test").unwrap();

        let mut initial = SceneState::default();
        initial.scene.location = Some("Library".to_owned());
        let first_generation = storage
            .start_generation(&conversation.id, "Start", &[], "mock")
            .unwrap();
        storage
            .finish_generation_with_continuation(
                &first_generation.generation_id,
                &first_generation.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "First reply".to_owned(),
                }],
                None,
                None,
                Some((&initial, None)),
            )
            .unwrap();
        let stale_snapshot = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();

        let mut latest = initial.clone();
        latest.scene.location = Some("Courtyard".to_owned());
        let second_generation = storage
            .start_generation(&conversation.id, "Continue", &[], "mock")
            .unwrap();
        storage
            .finish_generation_with_continuation(
                &second_generation.generation_id,
                &second_generation.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Second reply".to_owned(),
                }],
                None,
                None,
                Some((&latest, Some(&stale_snapshot.id))),
            )
            .unwrap();
        let latest_snapshot = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();
        assert_ne!(latest_snapshot.id, stale_snapshot.id);
        assert_eq!(latest_snapshot.revision, stale_snapshot.revision);

        let mut stale_edit = initial;
        stale_edit.scene.location = Some("Tower".to_owned());
        let error = storage
            .update_scene_state_manually(
                &conversation.id,
                &stale_edit,
                Some(&stale_snapshot.id),
                Some(stale_snapshot.revision),
            )
            .unwrap_err();

        assert!(error.user_message.contains("changed"));
        assert_eq!(
            storage
                .get_active_scene_state(&conversation.id)
                .unwrap()
                .scene
                .location
                .as_deref(),
            Some("Courtyard")
        );

        let mut revised = latest;
        revised.scene.location = Some("Garden".to_owned());
        let revised_snapshot = storage
            .update_scene_state_manually(
                &conversation.id,
                &revised,
                Some(&latest_snapshot.id),
                Some(latest_snapshot.revision),
            )
            .unwrap();
        assert_eq!(revised_snapshot.revision, latest_snapshot.revision + 1);

        let revision_error = storage
            .update_scene_state_manually(
                &conversation.id,
                &stale_edit,
                Some(&latest_snapshot.id),
                Some(latest_snapshot.revision),
            )
            .unwrap_err();
        assert!(revision_error.user_message.contains("changed"));
        assert_eq!(
            storage
                .get_active_scene_state(&conversation.id)
                .unwrap()
                .scene
                .location
                .as_deref(),
            Some("Garden")
        );
    }

    #[test]
    fn active_snapshot_tracks_variant_switching() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let conv = storage.create_conversation("Test").unwrap();

        // Initial generation
        let started1 = storage
            .start_generation(&conv.id, "Hello", &[], "mock")
            .unwrap();
        let mut state1 = SceneState::default();
        state1.scene.location = Some("Room A".to_owned());
        storage
            .finish_generation_with_continuation(
                &started1.generation_id,
                &started1.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Reply 1".into(),
                }],
                None,
                None,
                Some((&state1, None)),
            )
            .unwrap();

        // Active state should be Room A
        let snap1 = storage
            .get_active_scene_snapshot(&conv.id)
            .unwrap()
            .unwrap();
        assert_eq!(snap1.state.scene.location.as_deref(), Some("Room A"));
        assert_eq!(
            snap1.anchor_message_id.as_deref(),
            Some(started1.assistant_message_id.as_str())
        );

        // Regenerate assistant variant 2
        let regen = storage
            .prepare_regenerate_assistant_stage_a(&conv.id, &started1.assistant_message_id, "mock")
            .unwrap();
        let mut state2 = SceneState::default();
        state2.scene.location = Some("Room B".to_owned());
        storage
            .finish_generation_with_continuation(
                &regen.generation_id,
                &regen.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Reply 2".into(),
                }],
                None,
                None,
                Some((&state2, Some(&snap1.id))),
            )
            .unwrap();

        // Active state is now Room B
        let snap2 = storage
            .get_active_scene_snapshot(&conv.id)
            .unwrap()
            .unwrap();
        assert_eq!(snap2.state.scene.location.as_deref(), Some("Room B"));
        assert_eq!(
            snap2.anchor_message_id.as_deref(),
            Some(regen.assistant_message_id.as_str())
        );

        // Switch variant back to variant 1
        storage
            .select_variant(&conv.id, &started1.assistant_message_id)
            .unwrap();

        // Active snapshot must now be variant 1 (Room A)!
        let switched_snap = storage
            .get_active_scene_snapshot(&conv.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            switched_snap.state.scene.location.as_deref(),
            Some("Room A")
        );
        assert_eq!(
            switched_snap.anchor_message_id.as_deref(),
            Some(started1.assistant_message_id.as_str())
        );

        storage
            .select_variant(&conv.id, &regen.assistant_message_id)
            .unwrap();
        assert_eq!(
            storage
                .get_active_scene_snapshot(&conv.id)
                .unwrap()
                .unwrap()
                .state
                .scene
                .location
                .as_deref(),
            Some("Room B")
        );
        storage
            .select_variant(&conv.id, &started1.assistant_message_id)
            .unwrap();

        drop(storage);
        let storage = Storage::open(temp.path()).unwrap();
        let reopened_messages = storage.load_messages(&conv.id).unwrap();
        assert!(
            reopened_messages
                .iter()
                .any(|message| message.id == started1.assistant_message_id)
        );
        assert!(
            reopened_messages
                .iter()
                .all(|message| message.id != regen.assistant_message_id)
        );
        assert_eq!(
            storage
                .get_active_scene_snapshot(&conv.id)
                .unwrap()
                .unwrap()
                .state
                .scene
                .location
                .as_deref(),
            Some("Room A")
        );

        // Deleting message cascades snapshot deletion
        storage
            .delete_message_and_subsequent(&conv.id, started1.user_message_id.as_deref().unwrap())
            .unwrap();
        let after_delete = storage.get_active_scene_snapshot(&conv.id).unwrap();
        assert!(after_delete.is_none());
    }

    #[test]
    fn unfinished_and_failed_generations_keep_the_previous_snapshot_after_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let conversation_id;
        let first_snapshot_id;
        {
            let storage = Storage::open(temp.path()).unwrap();
            let conversation = storage.create_conversation("Test").unwrap();
            conversation_id = conversation.id;
            let first = storage
                .start_generation(&conversation_id, "Hello", &[], "mock")
                .unwrap();
            let state = SceneState {
                scene: crate::scene_state::EnvironmentState {
                    location: Some("Room A".to_owned()),
                    ..Default::default()
                },
                ..Default::default()
            };
            storage
                .finish_generation_with_continuation(
                    &first.generation_id,
                    &first.assistant_message_id,
                    crate::domain::GenerationStatus::Completed,
                    &[MessagePart::Text {
                        text: "Reply 1".into(),
                    }],
                    None,
                    None,
                    Some((&state, None)),
                )
                .unwrap();
            first_snapshot_id = storage
                .get_active_scene_snapshot(&conversation_id)
                .unwrap()
                .unwrap()
                .id;

            let cancelled = storage
                .start_generation(&conversation_id, "Again", &[], "mock")
                .unwrap();
            let (base, parent_id) = storage
                .get_base_scene_state_for_generation(
                    &conversation_id,
                    &cancelled.generation_id,
                    &cancelled.assistant_message_id,
                )
                .unwrap();
            assert_eq!(base.scene.location.as_deref(), Some("Room A"));
            assert_eq!(parent_id.as_deref(), Some(first_snapshot_id.as_str()));
            assert_eq!(
                storage
                    .get_active_scene_snapshot(&conversation_id)
                    .unwrap()
                    .unwrap()
                    .id,
                first_snapshot_id
            );
            storage
                .finish_generation(
                    &cancelled.generation_id,
                    &cancelled.assistant_message_id,
                    crate::domain::GenerationStatus::Cancelled,
                    &[],
                    None,
                )
                .unwrap();

            let failed = storage
                .start_generation(&conversation_id, "One more", &[], "mock")
                .unwrap();
            let error = CoreError::provider("test failure");
            storage
                .finish_generation(
                    &failed.generation_id,
                    &failed.assistant_message_id,
                    crate::domain::GenerationStatus::Failed,
                    &[],
                    Some(&error),
                )
                .unwrap();
            assert_eq!(
                storage
                    .get_active_scene_snapshot(&conversation_id)
                    .unwrap()
                    .unwrap()
                    .id,
                first_snapshot_id
            );

            let interrupted = storage
                .start_generation(&conversation_id, "Interrupted", &[], "mock")
                .unwrap();
            let (base, parent_id) = storage
                .get_base_scene_state_for_generation(
                    &conversation_id,
                    &interrupted.generation_id,
                    &interrupted.assistant_message_id,
                )
                .unwrap();
            assert_eq!(base.scene.location.as_deref(), Some("Room A"));
            assert_eq!(parent_id.as_deref(), Some(first_snapshot_id.as_str()));
        }

        let reopened = Storage::open(temp.path()).unwrap();
        let active = reopened
            .get_active_scene_snapshot(&conversation_id)
            .unwrap()
            .unwrap();
        assert_eq!(active.id, first_snapshot_id);
        assert_eq!(active.state.scene.location.as_deref(), Some("Room A"));
    }

    #[test]
    fn continue_updates_the_anchor_snapshot_and_cancel_keeps_it() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let conversation = storage.create_conversation("Test").unwrap();
        let first = storage
            .start_generation(&conversation.id, "Hello", &[], "mock")
            .unwrap();
        let state_a = SceneState {
            scene: crate::scene_state::EnvironmentState {
                location: Some("Room A".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        storage
            .finish_generation_with_continuation(
                &first.generation_id,
                &first.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Reply".into(),
                }],
                None,
                None,
                Some((&state_a, None)),
            )
            .unwrap();
        let first_snapshot = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();

        let continued = storage
            .prepare_continue_assistant_stage_a(
                &conversation.id,
                &first.assistant_message_id,
                "mock",
            )
            .unwrap();
        let (base, parent_id) = storage
            .get_base_scene_state_for_generation(
                &conversation.id,
                &continued.generation_id,
                &continued.assistant_message_id,
            )
            .unwrap();
        assert_eq!(base, state_a);
        assert_eq!(parent_id.as_deref(), Some(first_snapshot.id.as_str()));
        let mut state_b = state_a.clone();
        state_b.scene.location = Some("Room B".to_owned());
        storage
            .finish_generation_with_continuation(
                &continued.generation_id,
                &continued.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: " continued".into(),
                }],
                None,
                None,
                Some((&state_b, parent_id.as_deref())),
            )
            .unwrap();
        let updated = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();
        assert_eq!(updated.id, first_snapshot.id);
        assert_eq!(updated.revision, 2);
        assert_eq!(
            updated.parent_snapshot_id,
            first_snapshot.parent_snapshot_id
        );
        assert_eq!(updated.state, state_b);

        let cancelled = storage
            .prepare_continue_assistant_stage_a(
                &conversation.id,
                &first.assistant_message_id,
                "mock",
            )
            .unwrap();
        storage
            .finish_generation(
                &cancelled.generation_id,
                &cancelled.assistant_message_id,
                crate::domain::GenerationStatus::Cancelled,
                &[],
                None,
            )
            .unwrap();
        assert_eq!(
            storage
                .get_active_scene_snapshot(&conversation.id)
                .unwrap()
                .unwrap()
                .state,
            state_b
        );
    }

    #[test]
    fn retry_uses_the_previous_completed_snapshot_as_its_parent() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let conversation = storage.create_conversation("Test").unwrap();
        let first = storage
            .start_generation(&conversation.id, "Hello", &[], "mock")
            .unwrap();
        let state_a = SceneState {
            scene: crate::scene_state::EnvironmentState {
                location: Some("Room A".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        storage
            .finish_generation_with_continuation(
                &first.generation_id,
                &first.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Reply".into(),
                }],
                None,
                None,
                Some((&state_a, None)),
            )
            .unwrap();
        let snapshot_a = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();

        let failed = storage
            .start_generation(&conversation.id, "Next", &[], "mock")
            .unwrap();
        let error = CoreError::provider("test failure");
        storage
            .finish_generation(
                &failed.generation_id,
                &failed.assistant_message_id,
                crate::domain::GenerationStatus::Failed,
                &[],
                Some(&error),
            )
            .unwrap();
        let retry = storage
            .prepare_retry_generation_stage_a(
                &conversation.id,
                &failed.assistant_message_id,
                "mock",
            )
            .unwrap();
        let (base, parent_id) = storage
            .get_base_scene_state_for_generation(
                &conversation.id,
                &retry.generation_id,
                &retry.assistant_message_id,
            )
            .unwrap();
        assert_eq!(base, state_a);
        assert_eq!(parent_id.as_deref(), Some(snapshot_a.id.as_str()));

        let mut state_b = state_a.clone();
        state_b.scene.location = Some("Room B".to_owned());
        storage
            .finish_generation_with_continuation(
                &retry.generation_id,
                &retry.assistant_message_id,
                crate::domain::GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "Retry reply".into(),
                }],
                None,
                None,
                Some((&state_b, parent_id.as_deref())),
            )
            .unwrap();
        let active = storage
            .get_active_scene_snapshot(&conversation.id)
            .unwrap()
            .unwrap();
        assert_eq!(active.state, state_b);
        assert_eq!(
            active.parent_snapshot_id.as_deref(),
            Some(snapshot_a.id.as_str())
        );

        storage
            .delete_message_and_subsequent(
                &conversation.id,
                retry.user_message_id.as_deref().unwrap(),
            )
            .unwrap();
        assert_eq!(
            storage
                .get_active_scene_snapshot(&conversation.id)
                .unwrap()
                .unwrap()
                .state,
            state_a
        );
    }

    #[test]
    fn manual_updates_reject_unknown_characters_invalid_ranges_and_lock_paths() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();
        let character = storage.create_character("Alice", "Test").unwrap();
        let conversation = storage
            .create_conversation_with_profile("Test", Some(&character.id), None, None)
            .unwrap();

        let mut invalid_character = SceneState::default();
        invalid_character
            .characters
            .insert("not-bound".to_owned(), Default::default());
        assert!(
            storage
                .update_scene_state_manually(&conversation.id, &invalid_character, None, None,)
                .is_err()
        );

        let mut invalid_affect = SceneState::default();
        invalid_affect.characters.insert(
            character.id.clone(),
            crate::scene_state::CharacterRuntimeState {
                affect: crate::scene_state::AffectState {
                    stress: 101,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        assert!(
            storage
                .update_scene_state_manually(&conversation.id, &invalid_affect, None, None)
                .is_err()
        );
        assert!(
            storage
                .set_scene_state_field_lock(
                    &conversation.id,
                    "characters.fake.action",
                    false,
                    None,
                    None,
                )
                .is_err()
        );
    }
}
