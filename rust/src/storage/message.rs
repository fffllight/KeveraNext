use rusqlite::{Connection, Transaction, params};

use super::Storage;
use crate::{
    domain::{Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
};

impl Storage {
    /// Loads the visible transcript: all messages with inactive swipe variants
    /// filtered out (`variant_group_id IS NULL OR variant_active = 1`).
    pub fn load_messages(&self, conversation_id: &str) -> Result<Vec<Message>, CoreError> {
        let connection = self.lock()?;
        load_messages(&connection, conversation_id)
    }

    /// UI handoff identity and message parts must describe the same DB read.
    /// Continuation leaves messages.generation_id and status unchanged.
    pub(crate) fn load_messages_with_terminal_generations(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<(Message, Option<String>)>, CoreError> {
        let connection = self.lock()?;
        let messages = load_messages(&connection, conversation_id)?;
        let mut statement = connection.prepare(
            "SELECT assistant_message_id, id FROM generations
             WHERE conversation_id = ?1 AND assistant_message_id IS NOT NULL
               AND status IN ('completed', 'cancelled', 'failed', 'interrupted')
             ORDER BY rowid ASC",
        )?;
        let terminal_ids = statement
            .query_map([conversation_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<std::collections::HashMap<_, _>, _>>()?;
        Ok(messages
            .into_iter()
            .map(|message| {
                let terminal_id = terminal_ids.get(&message.id).cloned();
                (message, terminal_id)
            })
            .collect())
    }
}

pub(crate) fn load_messages(
    connection: &Connection,
    conversation_id: &str,
) -> Result<Vec<Message>, CoreError> {
    let mut statement = connection.prepare(
        "SELECT m.id, m.generation_id, m.role, m.status, m.created_at_ms, p.part_json
             FROM messages m
             LEFT JOIN message_parts p ON p.message_id = m.id
             WHERE m.conversation_id = ?1
               AND (m.variant_group_id IS NULL OR m.variant_active = 1)
             ORDER BY m.position ASC, p.part_index ASC",
    )?;
    let mut rows = statement.query([conversation_id])?;
    let mut messages: Vec<Message> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
        if messages.last().is_none_or(|message| message.id != id) {
            let role = MessageRole::parse(row.get_ref(2)?.as_str().map_err(rusqlite::Error::from)?)
                .ok_or_else(|| CoreError::storage(format!("unknown message role for {id}")))?;
            let status =
                MessageStatus::parse(row.get_ref(3)?.as_str().map_err(rusqlite::Error::from)?)
                    .ok_or_else(|| {
                        CoreError::storage(format!("unknown message status for {id}"))
                    })?;
            messages.push(Message {
                parts: Vec::new(),
                id: id.to_owned(),
                conversation_id: conversation_id.to_owned(),
                generation_id: row.get(1)?,
                role,
                status,
                created_at_ms: row.get(4)?,
            });
        }
        if let Some(json) = row
            .get_ref(5)?
            .as_str_or_null()
            .map_err(rusqlite::Error::from)?
        {
            let part = serde_json::from_str(json)
                .map_err(|error| CoreError::storage(error.to_string()))?;
            if let Some(message) = messages.last_mut() {
                message.parts.push(part);
            }
        }
    }
    Ok(messages)
}

pub(super) fn load_parts(
    connection: &Connection,
    message_id: &str,
) -> Result<Vec<MessagePart>, CoreError> {
    let mut statement = connection.prepare(
        "SELECT part_json FROM message_parts WHERE message_id = ?1 ORDER BY part_index ASC",
    )?;
    let rows = statement.query_map([message_id], |row| row.get::<_, String>(0))?;
    rows.map(|row| {
        let json = row?;
        serde_json::from_str(&json).map_err(|error| CoreError::storage(error.to_string()))
    })
    .collect()
}

/// Replaces every text part with `text` at the first text position, so a
/// continued reply (one text part per continuation) collapses into one.
/// Reasoning, tool and attachment parts keep their order.
pub(crate) fn replace_text_parts(parts: &[MessagePart], text: String) -> Vec<MessagePart> {
    let mut text = Some(text);
    let mut replaced = Vec::with_capacity(parts.len());
    for part in parts {
        if matches!(part, MessagePart::Text { .. }) {
            if let Some(text) = text.take() {
                replaced.push(MessagePart::Text { text });
            }
        } else {
            replaced.push(part.clone());
        }
    }
    if let Some(text) = text {
        replaced.insert(0, MessagePart::Text { text });
    }
    replaced
}

pub(crate) fn insert_parts(
    connection: &Connection,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    for (index, part) in parts.iter().enumerate() {
        let json =
            serde_json::to_string(part).map_err(|error| CoreError::storage(error.to_string()))?;
        connection.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES (?1, ?2, ?3)",
            params![message_id, index as i64, json],
        )?;
    }
    Ok(())
}

pub(super) fn reindex_message_attachments(
    transaction: &Transaction<'_>,
    message_id: &str,
    conversation_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    transaction.execute(
        "DELETE FROM message_attachments WHERE message_id = ?1",
        [message_id],
    )?;
    for part in parts {
        match part {
            MessagePart::Image { attachment_id, .. } => {
                transaction.execute(
                    "INSERT OR IGNORE INTO message_attachments(message_id, conversation_id, attachment_id, part_kind)
                     VALUES (?1, ?2, ?3, 'image')",
                    params![message_id, conversation_id, attachment_id],
                )?;
            }
            MessagePart::File { attachment_id, .. } => {
                transaction.execute(
                    "INSERT OR IGNORE INTO message_attachments(message_id, conversation_id, attachment_id, part_kind)
                     VALUES (?1, ?2, ?3, 'file')",
                    params![message_id, conversation_id, attachment_id],
                )?;
            }
            MessagePart::ToolResult {
                result: crate::tool::ToolResult::Success { attachments, .. },
                ..
            } => {
                for att in attachments {
                    let ext = match att.mime_type.as_str() {
                        "image/jpeg" => "jpg",
                        "image/webp" => "webp",
                        "image/gif" => "gif",
                        _ => "png",
                    };
                    let relative_path = format!("assets/{}.{ext}", att.attachment_id);
                    let now = super::now_ms()?;
                    transaction.execute(
                        "INSERT INTO assets(
                           id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, 'generated')
                         ON CONFLICT(id) DO UPDATE SET
                           byte_size = CASE WHEN assets.byte_size = 0 THEN excluded.byte_size ELSE assets.byte_size END,
                           sha256 = CASE WHEN assets.sha256 = '' THEN excluded.sha256 ELSE assets.sha256 END",
                        params![
                            att.attachment_id,
                            att.mime_type,
                            att.byte_size as i64,
                            att.width as i64,
                            att.height as i64,
                            att.sha256,
                            relative_path,
                            now,
                        ],
                    )?;
                    transaction.execute(
                        "INSERT OR IGNORE INTO message_attachments(message_id, conversation_id, attachment_id, part_kind)
                         VALUES (?1, ?2, ?3, 'image')",
                        params![message_id, conversation_id, att.attachment_id],
                    )?;
                }
            }
            _ => {}
        }
    }
    super::generated_image::index_metadata(transaction, message_id, parts)?;
    Ok(())
}
