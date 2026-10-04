use std::collections::HashMap;

use rusqlite::{OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{
    Storage,
    conversation::create_conversation_with_profile_in,
    message::{insert_parts, load_messages, reindex_message_attachments},
    search::{index_completed_assistant_message_parts, index_user_message_parts},
};
use crate::{
    domain::{Conversation, MessageRole, MessageStatus},
    error::CoreError,
};

impl Storage {
    /// Copies the visible transcript up to and including `message_id` into a new
    /// conversation with the same profile and chat-scoped state.
    ///
    /// Inactive swipe variants, generation records, chat suggestions and the
    /// context summary stay with the source: the branch starts from what the
    /// user sees, and summaries are rebuilt on demand.
    pub(crate) fn branch_conversation(
        &self,
        source_id: &str,
        message_id: &str,
        title: &str,
    ) -> Result<Conversation, CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let (character_id, persona_id, prompt_preset_id): (
            Option<String>,
            Option<String>,
            String,
        ) = tx
            .query_row(
                "SELECT character_id, persona_id, prompt_preset_id FROM conversations WHERE id = ?1",
                [source_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::not_found("Conversation not found."))?;

        let mut messages = load_messages(&tx, source_id)?;
        let end = messages
            .iter()
            .position(|message| message.id == message_id)
            .ok_or_else(|| CoreError::invalid_input("Target message does not exist."))?;
        messages.truncate(end + 1);
        if messages
            .iter()
            .any(|message| message.status == MessageStatus::Generating)
        {
            return Err(CoreError::conversation_busy());
        }

        let conversation = create_conversation_with_profile_in(
            &tx,
            title,
            character_id.as_deref(),
            persona_id.as_deref(),
            Some(&prompt_preset_id),
            false,
        )?;
        let mut copied = HashMap::with_capacity(messages.len());
        for (position, message) in messages.iter().enumerate() {
            let new_id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO messages(id, conversation_id, generation_id, role, status, position, created_at_ms, variant_group_id, variant_active)
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, NULL, 1)",
                params![
                    new_id,
                    conversation.id,
                    message.role.as_str(),
                    message.status.as_str(),
                    position as i64,
                    message.created_at_ms,
                ],
            )?;
            insert_parts(&tx, &new_id, &message.parts)?;
            reindex_message_attachments(&tx, &new_id, &conversation.id, &message.parts)?;
            match (message.role, message.status) {
                (MessageRole::User, _) => {
                    index_user_message_parts(&tx, &conversation.id, &new_id, &message.parts)?
                }
                (MessageRole::Assistant, MessageStatus::Complete) => {
                    index_completed_assistant_message_parts(
                        &tx,
                        &conversation.id,
                        &new_id,
                        &message.parts,
                    )?
                }
                _ => {}
            }
            tx.execute(
                "INSERT INTO provider_continuations(owner_message_id, provider, model, schema_version, payload)
                 SELECT ?2, provider, model, schema_version, payload
                 FROM provider_continuations WHERE owner_message_id = ?1",
                params![message.id, new_id],
            )?;
            tx.execute(
                "INSERT INTO tavern_variables(owner, message_id, revision, variables_json)
                 SELECT 'message:' || ?2, ?2, ?3, variables_json
                 FROM tavern_variables WHERE owner = 'message:' || ?1",
                params![message.id, new_id, Uuid::new_v4().to_string()],
            )?;
            copied.insert(message.id.as_str(), new_id);
        }

        tx.execute(
            "INSERT INTO tavern_variables(owner, conversation_id, revision, variables_json)
             SELECT 'chat:' || ?2, ?2, ?3, variables_json
             FROM tavern_variables WHERE owner = 'chat:' || ?1",
            params![source_id, conversation.id, Uuid::new_v4().to_string()],
        )?;
        tx.execute(
            "INSERT INTO tavern_worldbook_bindings(owner, conversation_id, revision, data_json)
             SELECT 'chat:' || ?2, ?2, ?3, data_json
             FROM tavern_worldbook_bindings WHERE owner = 'chat:' || ?1",
            params![source_id, conversation.id, Uuid::new_v4().to_string()],
        )?;
        copy_scene_snapshots(&tx, source_id, &conversation.id, &copied)?;

        tx.commit()?;
        Ok(conversation)
    }
}

/// Copies the root snapshot and the snapshots anchored to copied messages,
/// keeping parent links that stay inside the branch.
fn copy_scene_snapshots(
    tx: &Transaction<'_>,
    source_id: &str,
    target_id: &str,
    copied_messages: &HashMap<&str, String>,
) -> Result<(), CoreError> {
    let mut statement = tx.prepare(
        "SELECT id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms
         FROM scene_state_snapshots WHERE conversation_id = ?1",
    )?;
    let rows = statement
        .query_map([source_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);

    let mut copied_snapshots = HashMap::new();
    let mut parents = Vec::new();
    for (id, parent_id, anchor_id, revision, state_json, created_at_ms) in rows {
        let anchor = match anchor_id {
            None => None,
            Some(anchor_id) => match copied_messages.get(anchor_id.as_str()) {
                Some(new_anchor) => Some(new_anchor.clone()),
                None => continue,
            },
        };
        let new_id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO scene_state_snapshots(id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6)",
            params![new_id, target_id, anchor, revision, state_json, created_at_ms],
        )?;
        parents.push((new_id.clone(), parent_id));
        copied_snapshots.insert(id, new_id);
    }
    for (new_id, parent_id) in parents {
        if let Some(new_parent) = parent_id.and_then(|parent| copied_snapshots.get(&parent)) {
            tx.execute(
                "UPDATE scene_state_snapshots SET parent_snapshot_id = ?2 WHERE id = ?1",
                params![new_id, new_parent],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use crate::{
        domain::{MessagePart, MessageStatus},
        error::CoreErrorKind,
        storage::{Storage, message},
    };

    fn insert(
        storage: &Storage,
        conversation_id: &str,
        id: &str,
        role: &str,
        status: &str,
        variant: Option<(&str, bool)>,
        parts: &[MessagePart],
    ) {
        let mut connection = storage.lock().unwrap();
        let tx = connection.transaction().unwrap();
        tx.execute(
            "INSERT INTO messages(id, conversation_id, generation_id, role, status, position, created_at_ms, variant_group_id, variant_active)
             SELECT ?1, ?2, NULL, ?3, ?4, COALESCE(MAX(position), -1) + 1, 0, ?5, ?6
             FROM messages WHERE conversation_id = ?2",
            params![
                id,
                conversation_id,
                role,
                status,
                variant.map(|(group, _)| group),
                variant.is_none_or(|(_, active)| active),
            ],
        )
        .unwrap();
        message::insert_parts(&tx, id, parts).unwrap();
        message::reindex_message_attachments(&tx, id, conversation_id, parts).unwrap();
        tx.commit().unwrap();
    }

    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27, 0x0A, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn text(value: &str) -> Vec<MessagePart> {
        vec![MessagePart::Text {
            text: value.to_owned(),
        }]
    }

    #[test]
    fn branch_copies_visible_prefix_and_chat_state() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let source = storage.create_conversation("Source").unwrap();
        let asset = storage.import_asset_from_bytes(PNG, None).unwrap();
        let image = MessagePart::Image {
            reference: asset.relative_path.clone(),
            mime_type: asset.mime_type.clone(),
            width: Some(1),
            height: Some(1),
            attachment_id: asset.id.clone(),
        };
        insert(
            &storage,
            &source.id,
            "u1",
            "user",
            "complete",
            None,
            &[
                MessagePart::Text {
                    text: "hello".into(),
                },
                image,
            ],
        );
        insert(
            &storage,
            &source.id,
            "a1-old",
            "assistant",
            "complete",
            Some(("g", false)),
            &text("old swipe"),
        );
        insert(
            &storage,
            &source.id,
            "a1",
            "assistant",
            "complete",
            Some(("g", true)),
            &text("chosen"),
        );
        insert(
            &storage,
            &source.id,
            "u2",
            "user",
            "complete",
            None,
            &text("later"),
        );
        {
            let connection = storage.lock().unwrap();
            connection
                .execute_batch(&format!(
                    "INSERT INTO tavern_variables(owner, conversation_id, revision, variables_json)
                     VALUES ('chat:{0}', '{0}', 'r', '{{\"mood\":1}}');
                     INSERT INTO tavern_variables(owner, message_id, revision, variables_json)
                     VALUES ('message:a1', 'a1', 'r', '{{\"hp\":2}}');
                     INSERT INTO scene_state_snapshots(id, conversation_id, parent_snapshot_id, anchor_message_id, revision, state_json, created_at_ms)
                     VALUES ('root', '{0}', NULL, NULL, 1, '{{}}', 0),
                            ('s1', '{0}', 'root', 'a1', 1, '{{}}', 1),
                            ('s2', '{0}', 's1', 'u2', 1, '{{}}', 2);",
                    source.id
                ))
                .unwrap();
        }

        let branch = storage
            .branch_conversation(&source.id, "a1", "Branch")
            .unwrap();

        assert_eq!(branch.title, "Branch");
        assert_eq!(branch.prompt_preset_id, source.prompt_preset_id);
        let messages = storage.load_messages(&branch.id).unwrap();
        let texts: Vec<_> = messages
            .iter()
            .map(|message| match &message.parts[0] {
                MessagePart::Text { text } => text.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(texts, ["hello", "chosen"]);
        assert_eq!(messages[0].parts.len(), 2);
        assert!(
            messages
                .iter()
                .all(|message| !["u1", "a1"].contains(&message.id.as_str()))
        );

        let connection = storage.lock().unwrap();
        let count = |sql: &str| -> i64 {
            connection
                .query_row(sql, [&branch.id], |row| row.get(0))
                .unwrap()
        };
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM tavern_variables WHERE conversation_id = ?1 AND json_extract(variables_json, '$.mood') = 1"
            ),
            1
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM tavern_variables v JOIN messages m ON m.id = v.message_id WHERE m.conversation_id = ?1"
            ),
            1
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM scene_state_snapshots s JOIN scene_state_snapshots p ON p.id = s.parent_snapshot_id WHERE s.conversation_id = ?1 AND p.conversation_id = ?1 AND p.anchor_message_id IS NULL"
            ),
            1
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM scene_state_snapshots WHERE conversation_id = ?1"),
            2
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM search_documents WHERE conversation_id = ?1"),
            3
        );
        drop(connection);

        // The branch keeps its own reference to the shared attachment.
        storage.delete_conversation(&source.id).unwrap();
        assert!(storage.get_asset(&asset.id).unwrap().is_some());
        assert!(storage.resolve_asset_file(&asset.id).unwrap().exists());
    }

    #[test]
    fn branch_rejects_hidden_and_generating_messages() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let source = storage.create_conversation("Source").unwrap();
        insert(
            &storage,
            &source.id,
            "old",
            "assistant",
            "complete",
            Some(("g", false)),
            &text("old"),
        );
        insert(
            &storage,
            &source.id,
            "live",
            "assistant",
            MessageStatus::Generating.as_str(),
            Some(("g", true)),
            &[],
        );

        let hidden = storage.branch_conversation(&source.id, "old", "Branch");
        assert_eq!(hidden.unwrap_err().kind, CoreErrorKind::InvalidInput);
        let generating = storage.branch_conversation(&source.id, "live", "Branch");
        assert_eq!(generating.unwrap_err().code, "conversation_busy");
        assert_eq!(storage.list_conversations().unwrap().len(), 1);
    }
}
