use rusqlite::params;
use uuid::Uuid;

use super::{Storage, asset::prune_unreferenced_assets, now_ms};
use crate::{
    domain::{Conversation, ConversationSummary, MessagePart, MessageStatus},
    error::CoreError,
};

impl Storage {
    pub fn create_conversation(&self, title: &str) -> Result<Conversation, CoreError> {
        self.create_conversation_with_profile(title, None, None, None)
    }

    pub fn create_conversation_with_profile(
        &self,
        title: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: Option<&str>,
    ) -> Result<Conversation, CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::invalid_input(
                "Conversation title cannot be empty.",
            ));
        }
        let connection = self.lock()?;
        if let Some(char_id) = character_id {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [char_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Character not found."));
            }
        }
        if let Some(p_id) = persona_id {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM personas WHERE id = ?1)",
                [p_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Persona not found."));
            }
        }
        let preset_id = match prompt_preset_id {
            Some(id) => {
                let exists: bool = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE id = ?1)",
                    [id],
                    |row| row.get(0),
                )?;
                if !exists {
                    return Err(CoreError::not_found("Prompt preset not found."));
                }
                id.to_owned()
            }
            None => connection.query_row(
                "SELECT id FROM prompt_presets WHERE is_default = 1 LIMIT 1",
                [],
                |row| row.get(0),
            )?,
        };
        let now = now_ms()?;
        let conversation = Conversation {
            id: Uuid::new_v4().to_string(),
            title: title.to_owned(),
            is_pinned: false,
            is_archived: false,
            created_at_ms: now,
            updated_at_ms: now,
            last_activity_at_ms: now,
            character_id: character_id.map(str::to_owned),
            persona_id: persona_id.map(str::to_owned),
            prompt_preset_id: preset_id,
        };
        drop(connection);

        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        tx.execute(
            "INSERT INTO conversations(id, title, is_pinned, is_archived, created_at_ms, updated_at_ms, last_activity_at_ms, character_id, persona_id, prompt_preset_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                conversation.id,
                conversation.title,
                if conversation.is_pinned { 1 } else { 0 },
                if conversation.is_archived { 1 } else { 0 },
                conversation.created_at_ms,
                conversation.updated_at_ms,
                conversation.last_activity_at_ms,
                conversation.character_id,
                conversation.persona_id,
                conversation.prompt_preset_id,
            ],
        )?;
        super::search::index_conversation_title(&tx, &conversation.id, &conversation.title)?;
        tx.commit()?;
        Ok(conversation)
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, title, is_pinned, is_archived, created_at_ms, updated_at_ms, last_activity_at_ms, character_id, persona_id, prompt_preset_id
             FROM conversations
             ORDER BY is_pinned DESC, last_activity_at_ms DESC, created_at_ms DESC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                is_pinned: row.get::<_, i64>(2)? != 0,
                is_archived: row.get::<_, i64>(3)? != 0,
                created_at_ms: row.get(4)?,
                updated_at_ms: row.get(5)?,
                last_activity_at_ms: row.get(6)?,
                character_id: row.get(7)?,
                persona_id: row.get(8)?,
                prompt_preset_id: row.get(9)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn rename_conversation(&self, conversation_id: &str, title: &str) -> Result<(), CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::invalid_input(
                "Conversation title cannot be empty.",
            ));
        }
        if title.chars().count() > 200 {
            return Err(CoreError::invalid_input(
                "Conversation title cannot exceed 200 characters.",
            ));
        }
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let updated = tx.execute(
            "UPDATE conversations SET title = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![conversation_id, title, now],
        )?;
        if updated == 0 {
            return Err(CoreError::not_found("Conversation not found."));
        }
        super::search::index_conversation_title(&tx, conversation_id, title)?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_conversation_pinned(
        &self,
        conversation_id: &str,
        pinned: bool,
    ) -> Result<(), CoreError> {
        let now = now_ms()?;
        let connection = self.lock()?;
        let updated = connection.execute(
            "UPDATE conversations SET is_pinned = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![conversation_id, if pinned { 1 } else { 0 }, now],
        )?;
        if updated == 0 {
            return Err(CoreError::not_found("Conversation not found."));
        }
        Ok(())
    }

    pub fn set_conversation_archived(
        &self,
        conversation_id: &str,
        archived: bool,
    ) -> Result<(), CoreError> {
        let now = now_ms()?;
        let connection = self.lock()?;
        let updated = connection.execute(
            "UPDATE conversations
             SET is_archived = ?2, is_pinned = 0, updated_at_ms = ?3
             WHERE id = ?1",
            params![conversation_id, if archived { 1 } else { 0 }, now],
        )?;
        if updated == 0 {
            return Err(CoreError::not_found("Conversation not found."));
        }
        Ok(())
    }

    pub fn list_conversation_summaries(
        &self,
        archived: bool,
    ) -> Result<Vec<ConversationSummary>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT
                c.id,
                c.title,
                c.is_pinned,
                c.is_archived,
                c.created_at_ms,
                c.last_activity_at_ms,
                c.character_id,
                ch.name,
                c.persona_id,
                p.name,
                c.prompt_preset_id,
                COALESCE(pr.name, 'Default'),
                lm.id,
                lm.status
             FROM conversations c
             LEFT JOIN characters ch ON ch.id = c.character_id
             LEFT JOIN personas p ON p.id = c.persona_id
             LEFT JOIN prompt_presets pr ON pr.id = c.prompt_preset_id
             LEFT JOIN messages lm ON lm.id = (
                 SELECT id FROM messages WHERE conversation_id = c.id ORDER BY position DESC LIMIT 1
             )
             WHERE c.is_archived = ?1
             ORDER BY c.is_pinned DESC, c.last_activity_at_ms DESC, c.created_at_ms DESC, c.id ASC",
        )?;

        struct SummaryRow {
            id: String,
            title: String,
            is_pinned: bool,
            is_archived: bool,
            created_at_ms: i64,
            last_activity_at_ms: i64,
            character_id: Option<String>,
            character_name: Option<String>,
            persona_id: Option<String>,
            persona_name: Option<String>,
            prompt_preset_id: String,
            prompt_preset_name: String,
            last_message_id: Option<String>,
            last_message_status: Option<String>,
        }

        let rows = statement.query_map([if archived { 1 } else { 0 }], |row| {
            Ok(SummaryRow {
                id: row.get(0)?,
                title: row.get(1)?,
                is_pinned: row.get::<_, i64>(2)? != 0,
                is_archived: row.get::<_, i64>(3)? != 0,
                created_at_ms: row.get(4)?,
                last_activity_at_ms: row.get(5)?,
                character_id: row.get(6)?,
                character_name: row.get(7)?,
                persona_id: row.get(8)?,
                persona_name: row.get(9)?,
                prompt_preset_id: row.get(10)?,
                prompt_preset_name: row.get(11)?,
                last_message_id: row.get(12)?,
                last_message_status: row.get(13)?,
            })
        })?;

        let items: Vec<SummaryRow> = rows.collect::<Result<Vec<_>, _>>()?;
        drop(statement);

        let last_message_ids: Vec<&str> = items
            .iter()
            .filter_map(|it| it.last_message_id.as_deref())
            .collect();

        let mut parts_by_message: std::collections::HashMap<String, Vec<MessagePart>> =
            std::collections::HashMap::new();

        if !last_message_ids.is_empty() {
            for chunk in last_message_ids.chunks(500) {
                let placeholders = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(",");
                let query = format!(
                    "SELECT message_id, part_json FROM message_parts
                     WHERE message_id IN ({placeholders})
                     ORDER BY message_id, part_index ASC"
                );
                let mut part_stmt = connection.prepare(&query)?;
                let part_rows = part_stmt
                    .query_map(rusqlite::params_from_iter(chunk.iter()), |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?;
                for row in part_rows {
                    let (msg_id, part_json) = row?;
                    if let Ok(part) = serde_json::from_str::<MessagePart>(&part_json) {
                        parts_by_message.entry(msg_id).or_default().push(part);
                    }
                }
            }
        }

        let summaries = items
            .into_iter()
            .map(|it| {
                let preview = match (&it.last_message_id, &it.last_message_status) {
                    (Some(msg_id), Some(status)) => {
                        let parts = parts_by_message
                            .get(msg_id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        format_last_message_preview(status, parts)
                    }
                    _ => None,
                };
                ConversationSummary {
                    id: it.id,
                    title: it.title,
                    is_pinned: it.is_pinned,
                    is_archived: it.is_archived,
                    created_at_ms: it.created_at_ms,
                    last_activity_at_ms: it.last_activity_at_ms,
                    character_id: it.character_id,
                    character_name: it.character_name,
                    persona_id: it.persona_id,
                    persona_name: it.persona_name,
                    prompt_preset_id: it.prompt_preset_id,
                    prompt_preset_name: it.prompt_preset_name,
                    last_message_preview: preview,
                }
            })
            .collect();

        Ok(summaries)
    }

    pub fn update_conversation_profile(
        &self,
        conversation_id: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: &str,
    ) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let conv_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM conversations WHERE id = ?1)",
            [conversation_id],
            |row| row.get(0),
        )?;
        if !conv_exists {
            return Err(CoreError::not_found("Conversation not found."));
        }
        if let Some(char_id) = character_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [char_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Character not found."));
            }
        }
        if let Some(p_id) = persona_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM personas WHERE id = ?1)",
                [p_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::not_found("Persona not found."));
            }
        }
        let preset_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE id = ?1)",
            [prompt_preset_id],
            |row| row.get(0),
        )?;
        if !preset_exists {
            return Err(CoreError::not_found("Prompt preset not found."));
        }
        tx.execute(
            "UPDATE conversations
             SET character_id = ?2, persona_id = ?3, prompt_preset_id = ?4
             WHERE id = ?1",
            params![conversation_id, character_id, persona_id, prompt_preset_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_conversation(&self, conversation_id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let mut statement = transaction.prepare(
            "SELECT part_json FROM message_parts
             JOIN messages ON messages.id = message_parts.message_id
             WHERE messages.conversation_id = ?1",
        )?;
        let rows = statement.query_map([conversation_id], |row| row.get::<_, String>(0))?;
        let mut asset_ids = Vec::new();
        for row in rows {
            let part_json = row?;
            if let Ok(MessagePart::Image { attachment_id, .. }) =
                serde_json::from_str::<MessagePart>(&part_json)
            {
                asset_ids.push(attachment_id);
            }
        }
        drop(statement);

        let deleted =
            transaction.execute("DELETE FROM conversations WHERE id = ?1", [conversation_id])?;
        if deleted == 0 {
            return Err(CoreError::invalid_input("Conversation does not exist."));
        }

        super::search::delete_conversation_search_docs(&transaction, conversation_id)?;

        let unreferenced_paths = prune_unreferenced_assets(&transaction, &asset_ids)?;
        transaction.commit()?;

        for path in unreferenced_paths {
            let _ = self.asset_store.delete_file(&path);
        }

        Ok(())
    }
}

fn safe_truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

fn format_last_message_preview(status: &str, parts: &[MessagePart]) -> Option<String> {
    if status == MessageStatus::Failed.as_str() {
        return Some("Generation failed".to_owned());
    }
    if status == MessageStatus::Interrupted.as_str() {
        return Some("Generation interrupted".to_owned());
    }
    if status == MessageStatus::Cancelled.as_str() {
        return Some("Generation cancelled".to_owned());
    }

    // Prioritize text snippet
    for part in parts {
        if let MessagePart::Text { text } = part {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let collapsed: String = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
                return Some(safe_truncate_chars(&collapsed, 140));
            }
        }
    }

    // If no text, check image count
    let image_count = parts
        .iter()
        .filter(|p| matches!(p, MessagePart::Image { .. }))
        .count();
    if image_count == 1 {
        return Some("[Image]".to_owned());
    } else if image_count > 1 {
        return Some(format!("[{image_count} images]"));
    }

    None
}
