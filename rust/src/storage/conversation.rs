use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{Storage, asset::prune_unreferenced_assets, now_ms};
use crate::{
    domain::{Conversation, ConversationSummary, MessagePart, MessageStatus},
    error::CoreError,
    export::{ConversationExport, build_export_projection, sanitize_filename},
};

impl Storage {
    #[cfg(test)]
    pub fn create_conversation(&self, title: &str) -> Result<Conversation, CoreError> {
        self.create_conversation_with_profile(title, None, None, None, false)
    }

    pub fn create_conversation_with_profile(
        &self,
        title: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: Option<&str>,
        auto_title: bool,
    ) -> Result<Conversation, CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let conversation = create_conversation_with_profile_in(
            &tx,
            title,
            character_id,
            persona_id,
            prompt_preset_id,
            auto_title,
        )?;
        tx.commit()?;
        Ok(conversation)
    }

    pub fn get_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<Option<Conversation>, CoreError> {
        let connection = self.lock()?;
        let conv = connection
            .query_row(
                "SELECT id, title, is_pinned, is_archived, created_at_ms, updated_at_ms, last_activity_at_ms, character_id, persona_id, prompt_preset_id
                 FROM conversations WHERE id = ?1",
                [conversation_id],
                |row| {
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
                },
            )
            .optional()?;
        Ok(conv)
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
            "UPDATE conversations SET title = ?2, updated_at_ms = ?3, auto_title = 0 WHERE id = ?1",
            params![conversation_id, title, now],
        )?;
        if updated == 0 {
            return Err(CoreError::not_found("Conversation not found."));
        }
        super::search::index_conversation_title(&tx, conversation_id, title)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn conversation_auto_title(&self, conversation_id: &str) -> Result<bool, CoreError> {
        self.lock()?
            .query_row(
                "SELECT auto_title FROM conversations WHERE id = ?1",
                [conversation_id],
                |row| row.get(0),
            )
            .map_err(Into::into)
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
                ch.card_image_asset_id,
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
                 SELECT id FROM messages
                 WHERE conversation_id = c.id
                   AND (variant_group_id IS NULL OR variant_active = 1)
                 ORDER BY position DESC LIMIT 1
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
            character_card_image_asset_id: Option<String>,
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
                character_card_image_asset_id: row.get(8)?,
                persona_id: row.get(9)?,
                persona_name: row.get(10)?,
                prompt_preset_id: row.get(11)?,
                prompt_preset_name: row.get(12)?,
                last_message_id: row.get(13)?,
                last_message_status: row.get(14)?,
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
                    character_card_image_asset_id: it.character_card_image_asset_id,
                    persona_id: it.persona_id,
                    persona_name: it.persona_name,
                    prompt_preset_id: it.prompt_preset_id,
                    prompt_preset_name: it.prompt_preset_name,
                    last_message_preview: preview.as_ref().and_then(|value| value.text.clone()),
                    last_message_preview_code: preview
                        .as_ref()
                        .and_then(|value| value.code.map(str::to_owned)),
                    last_message_preview_image_count: preview.and_then(|value| value.image_count),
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
            "SELECT DISTINCT attachment_id FROM message_attachments
             WHERE conversation_id = ?1",
        )?;
        let asset_ids = statement
            .query_map([conversation_id], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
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

    pub fn get_conversation_export_projection(
        &self,
        conversation_id: &str,
    ) -> Result<ConversationExport, CoreError> {
        let connection = self.lock()?;
        let mut conv_stmt = connection.prepare(
            "SELECT
                c.title,
                c.created_at_ms,
                ch.name,
                p.name,
                COALESCE(pr.name, 'Default')
             FROM conversations c
             LEFT JOIN characters ch ON ch.id = c.character_id
             LEFT JOIN personas p ON p.id = c.persona_id
             LEFT JOIN prompt_presets pr ON pr.id = c.prompt_preset_id
             WHERE c.id = ?1",
        )?;
        let conv_row = conv_stmt
            .query_row([conversation_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .optional()?;
        drop(conv_stmt);

        let (title, created_at_ms, character_name, persona_name, prompt_preset_name) =
            conv_row.ok_or_else(|| CoreError::not_found("Conversation not found."))?;

        let mut msg_stmt = connection.prepare(
            "SELECT id, generation_id, role, status, created_at_ms
             FROM messages
             WHERE conversation_id = ?1
               AND (variant_group_id IS NULL OR variant_active = 1)
             ORDER BY position ASC",
        )?;
        let msg_rows = msg_stmt.query_map([conversation_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        let records = msg_rows.collect::<Result<Vec<_>, _>>()?;
        drop(msg_stmt);

        let mut messages = Vec::with_capacity(records.len());
        let mut asset_ids = Vec::new();

        for (id, generation_id, role, status, msg_created_at_ms) in records {
            let role = crate::domain::MessageRole::parse(&role)
                .ok_or_else(|| CoreError::storage(format!("unknown message role for {id}")))?;
            let status = crate::domain::MessageStatus::parse(&status)
                .ok_or_else(|| CoreError::storage(format!("unknown message status for {id}")))?;
            let parts = super::message::load_parts(&connection, &id)?;

            for part in &parts {
                if let MessagePart::Image { attachment_id, .. } = part {
                    asset_ids.push(attachment_id.clone());
                }
            }

            messages.push(crate::domain::Message {
                parts,
                id,
                conversation_id: conversation_id.to_owned(),
                generation_id,
                role,
                status,
                created_at_ms: msg_created_at_ms,
            });
        }

        let mut asset_metadata_map = std::collections::HashMap::new();
        if !asset_ids.is_empty() {
            let mut img_counter = 0;
            for asset_id in &asset_ids {
                if asset_metadata_map.contains_key(asset_id) {
                    continue;
                }
                let mut asset_stmt = connection.prepare(
                    "SELECT original_file_name, mime_type, width, height FROM assets WHERE id = ?1",
                )?;
                let asset_row = asset_stmt
                    .query_row([asset_id], |row| {
                        Ok((
                            row.get::<_, Option<String>>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })
                    .optional()?;
                if let Some((orig_name, mime, width, height)) = asset_row {
                    let display_name =
                        safe_image_display_name(orig_name.as_deref(), &mime, img_counter);
                    img_counter += 1;
                    asset_metadata_map.insert(
                        asset_id.clone(),
                        crate::export::ExportAssetMeta {
                            display_name,
                            mime_type: mime,
                            width: Some(width as u32),
                            height: Some(height as u32),
                        },
                    );
                }
            }
        }

        let exported_at = now_ms()?;
        let header = crate::export::ExportConversationHeader {
            title,
            character_name,
            persona_name,
            prompt_preset_name,
            created_at_ms,
        };

        Ok(build_export_projection(
            header,
            exported_at,
            messages,
            &asset_metadata_map,
        ))
    }
}

pub(crate) fn create_conversation_with_profile_in(
    connection: &rusqlite::Transaction<'_>,
    title: &str,
    character_id: Option<&str>,
    persona_id: Option<&str>,
    prompt_preset_id: Option<&str>,
    auto_title: bool,
) -> Result<Conversation, CoreError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(CoreError::invalid_input(
            "Conversation title cannot be empty.",
        ));
    }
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
    connection.execute(
        "INSERT INTO conversations(id, title, is_pinned, is_archived, created_at_ms, updated_at_ms, last_activity_at_ms, character_id, persona_id, prompt_preset_id, auto_title)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            conversation.id,
            conversation.title,
            i64::from(conversation.is_pinned),
            i64::from(conversation.is_archived),
            conversation.created_at_ms,
            conversation.updated_at_ms,
            conversation.last_activity_at_ms,
            conversation.character_id,
            conversation.persona_id,
            conversation.prompt_preset_id,
            auto_title,
        ],
    )?;
    super::search::index_conversation_title(connection, &conversation.id, &conversation.title)?;
    Ok(conversation)
}

pub(crate) fn insert_outreach_message_in(
    connection: &rusqlite::Transaction<'_>,
    conversation_id: &str,
    text: &str,
    now: i64,
) -> Result<String, CoreError> {
    let max_pos: i64 = connection.query_row(
        "SELECT COALESCE(MAX(position), 0) FROM messages WHERE conversation_id = ?1",
        [conversation_id],
        |row| row.get(0),
    )?;
    let message_id = Uuid::new_v4().to_string();
    connection.execute(
        "INSERT INTO messages(id, conversation_id, generation_id, role, status, position, created_at_ms, variant_group_id, variant_active)
         VALUES (?1, ?2, NULL, 'assistant', 'complete', ?3, ?4, NULL, 1)",
        params![message_id, conversation_id, max_pos + 1, now],
    )?;
    let parts = vec![MessagePart::Text {
        text: text.to_owned(),
    }];
    super::message::insert_parts(connection, &message_id, &parts)?;
    super::search::index_completed_assistant_message_parts(
        connection,
        conversation_id,
        &message_id,
        &parts,
    )?;
    connection.execute(
        "UPDATE conversations SET updated_at_ms = ?1, last_activity_at_ms = ?1 WHERE id = ?2",
        params![now, conversation_id],
    )?;
    Ok(message_id)
}

fn safe_image_display_name(orig_name: Option<&str>, mime_type: &str, index: usize) -> String {
    if let Some(orig) = orig_name {
        let trimmed = orig.trim();
        if !trimmed.is_empty() {
            let file_name = std::path::Path::new(trimmed)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or(trimmed);
            let sanitized = sanitize_filename(file_name);
            if !sanitized.is_empty() && sanitized != "conversation" {
                return sanitized;
            }
        }
    }
    let ext = match mime_type {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };
    if index == 0 {
        format!("image.{ext}")
    } else {
        format!("image-{}.{ext}", index + 1)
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

struct LastMessagePreview {
    text: Option<String>,
    code: Option<&'static str>,
    image_count: Option<u32>,
}

fn format_last_message_preview(status: &str, parts: &[MessagePart]) -> Option<LastMessagePreview> {
    if status == MessageStatus::Failed.as_str() {
        return Some(LastMessagePreview {
            text: None,
            code: Some("generation_failed"),
            image_count: None,
        });
    }
    if status == MessageStatus::Interrupted.as_str() {
        return Some(LastMessagePreview {
            text: None,
            code: Some("generation_interrupted"),
            image_count: None,
        });
    }
    if status == MessageStatus::Cancelled.as_str() {
        return Some(LastMessagePreview {
            text: None,
            code: Some("generation_cancelled"),
            image_count: None,
        });
    }

    // Prioritize text snippet
    for part in parts {
        if let MessagePart::Text { text } = part {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let collapsed: String = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
                return Some(LastMessagePreview {
                    text: Some(safe_truncate_chars(&collapsed, 140)),
                    code: None,
                    image_count: None,
                });
            }
        }
    }

    // If no text, check image count
    let image_count = parts
        .iter()
        .filter(|p| matches!(p, MessagePart::Image { .. }))
        .count();
    if image_count > 0 {
        return Some(LastMessagePreview {
            text: None,
            code: Some("image_count"),
            image_count: Some(image_count as u32),
        });
    }

    None
}
