use std::collections::HashSet;

use rusqlite::{Connection, Transaction, params};

use super::{Storage, message::load_parts};
use crate::{
    domain::{MessagePart, MessageRole, MessageStatus, SearchResult, SearchResultSource},
    error::CoreError,
};

pub const DEFAULT_SEARCH_LIMIT: u32 = 50;
pub const MAX_SEARCH_LIMIT: u32 = 100;
pub const MAX_QUERY_LENGTH: usize = 256;
const MAX_SNIPPET_CHARS: usize = 160;

impl Storage {
    pub fn search(&self, query: &str, limit: Option<u32>) -> Result<Vec<SearchResult>, CoreError> {
        let trimmed_query = query.trim();
        if trimmed_query.is_empty() {
            return Ok(Vec::new());
        }
        if trimmed_query.chars().count() > MAX_QUERY_LENGTH {
            return Err(CoreError::invalid_input(format!(
                "Search query exceeds maximum length of {MAX_QUERY_LENGTH} characters."
            )));
        }

        let effective_limit = limit
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
            .clamp(1, MAX_SEARCH_LIMIT) as usize;

        let connection = self.lock()?;

        // 1. FTS search on search_documents
        let mut fts_results =
            search_fts_documents(&connection, trimmed_query, effective_limit, false)?;
        if fts_results.len() < effective_limit
            && (!trimmed_query.is_ascii() || trimmed_query.chars().count() < 3)
        {
            fts_results.extend(search_fts_documents(
                &connection,
                trimmed_query,
                effective_limit - fts_results.len(),
                true,
            )?);
        }

        // 2. Character search on canonical characters + conversations
        let character_results =
            search_character_names(&connection, trimmed_query, effective_limit)?;

        // 3. Merge and deduplicate
        // Message hits: each message is independent.
        // Conversation-level hits: only 1 per conversation; Title takes precedence over Character.
        let mut results = Vec::with_capacity(effective_limit);
        let mut seen_conversation_level = HashSet::new();
        let mut seen_messages = HashSet::new();

        for item in fts_results {
            if item.source == SearchResultSource::ConversationTitle {
                if seen_conversation_level.insert(item.conversation_id.clone()) {
                    results.push(item);
                }
            } else if let Some(msg_id) = &item.message_id
                && seen_messages.insert((item.conversation_id.clone(), msg_id.clone()))
            {
                results.push(item);
            }
            if results.len() >= effective_limit {
                return Ok(results);
            }
        }

        for item in character_results {
            if seen_conversation_level.insert(item.conversation_id.clone()) {
                results.push(item);
                if results.len() >= effective_limit {
                    break;
                }
            }
        }

        Ok(results)
    }

    #[cfg(test)]
    pub fn rebuild_search_index(&self) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        rebuild_search_index_in_tx(&tx)?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) fn escape_fts5_query(raw_query: &str) -> Option<String> {
    let mut tokens = Vec::new();
    for token in raw_query.split_whitespace() {
        let sanitized = token.replace('"', "\"\"");
        if !sanitized.is_empty() {
            tokens.push(format!("\"{sanitized}\""));
        }
    }
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn search_fts_documents(
    connection: &Connection,
    raw_query: &str,
    limit: usize,
    substring: bool,
) -> Result<Vec<SearchResult>, CoreError> {
    let Some(fts_query) = escape_fts5_query(raw_query) else {
        return Ok(Vec::new());
    };

    let sql = "SELECT
            sd.document_id,
            sd.conversation_id,
            sd.message_id,
            sd.source,
            sd.content,
            c.title,
            c.is_archived,
            c.last_activity_at_ms,
            ch.name,
            m.created_at_ms
         FROM search_documents sd
         JOIN conversations c ON c.id = sd.conversation_id
         LEFT JOIN characters ch ON ch.id = c.character_id
         LEFT JOIN messages m ON m.id = sd.message_id
         WHERE search_documents MATCH ?1
         ORDER BY bm25(search_documents) ASC, sd.rowid DESC
         LIMIT ?2";

    let sql = if substring {
        sql.replace("WHERE search_documents MATCH ?1", "WHERE sd.rowid NOT IN (SELECT rowid FROM search_documents WHERE search_documents MATCH ?1) AND sd.content LIKE ?3 ESCAPE '\\'")
            .replace("bm25(search_documents) ASC, ", "")
    } else {
        sql.to_owned()
    };
    let pattern = format!("%{}%", escape_like_pattern(raw_query));
    let mut stmt = connection.prepare(&sql)?;
    let limit = limit as i64;
    let parameters: &[&dyn rusqlite::ToSql] = if substring {
        &[&fts_query, &limit, &pattern]
    } else {
        &[&fts_query, &limit]
    };
    let rows = stmt.query_map(parameters, |row| {
        let message_id: Option<String> = row.get(2)?;
        let source_str: String = row.get(3)?;
        let content: String = row.get(4)?;
        let conversation_title: String = row.get(5)?;
        let is_archived: i64 = row.get(6)?;
        let last_activity_at_ms: i64 = row.get(7)?;
        let character_name: Option<String> = row.get(8)?;
        let message_created_at_ms: Option<i64> = row.get(9)?;

        let source =
            SearchResultSource::parse(&source_str).unwrap_or(SearchResultSource::UserMessage);
        let timestamp_ms = match source {
            SearchResultSource::UserMessage | SearchResultSource::AssistantMessage => {
                message_created_at_ms.unwrap_or(last_activity_at_ms)
            }
            SearchResultSource::ConversationTitle | SearchResultSource::Character => {
                last_activity_at_ms
            }
        };

        let snippet = build_snippet(&content, raw_query, MAX_SNIPPET_CHARS);

        Ok(SearchResult {
            conversation_id: row.get(1)?,
            message_id: if message_id.as_deref() == Some("") {
                None
            } else {
                message_id
            },
            conversation_title,
            character_name,
            source,
            snippet,
            timestamp_ms,
            is_archived: is_archived != 0,
        })
    })?;

    let mut results = Vec::new();
    for row in rows {
        results.push(row?);
    }
    Ok(results)
}

fn escape_like_pattern(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len() * 2);
    for ch in raw.chars() {
        if ch == '%' || ch == '_' || ch == '\\' {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn search_character_names(
    connection: &Connection,
    raw_query: &str,
    limit: usize,
) -> Result<Vec<SearchResult>, CoreError> {
    let pattern = format!("%{}%", escape_like_pattern(raw_query));
    let sql = "SELECT
            c.id,
            c.title,
            c.is_archived,
            c.last_activity_at_ms,
            ch.name
         FROM conversations c
         JOIN characters ch ON ch.id = c.character_id
         WHERE ch.name LIKE ?1 ESCAPE '\\'
         ORDER BY c.last_activity_at_ms DESC, c.id ASC
         LIMIT ?2";

    let mut stmt = connection.prepare(sql)?;
    let rows = stmt.query_map(params![pattern, limit as i64], |row| {
        let conv_id: String = row.get(0)?;
        let title: String = row.get(1)?;
        let is_archived: i64 = row.get(2)?;
        let last_activity_at_ms: i64 = row.get(3)?;
        let char_name: String = row.get(4)?;

        let snippet = format!("Character: {char_name}");

        Ok(SearchResult {
            conversation_id: conv_id,
            message_id: None,
            conversation_title: title,
            character_name: Some(char_name),
            source: SearchResultSource::Character,
            snippet,
            timestamp_ms: last_activity_at_ms,
            is_archived: is_archived != 0,
        })
    })?;

    let mut results = Vec::new();
    for row in rows {
        results.push(row?);
    }
    Ok(results)
}

pub(crate) fn build_snippet(content: &str, query: &str, max_chars: usize) -> String {
    let collapsed: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }

    let query_lower = query.to_lowercase();
    let collapsed_lower = collapsed.to_lowercase();

    if let Some(byte_idx) = collapsed_lower.find(&query_lower) {
        let mut lowercase_byte_end = 0;
        let char_match_start = collapsed
            .chars()
            .position(|character| {
                lowercase_byte_end += character.to_lowercase().map(char::len_utf8).sum::<usize>();
                byte_idx < lowercase_byte_end
            })
            .unwrap_or_else(|| collapsed.chars().count());
        let total_chars = collapsed.chars().count();

        let prefix_budget = 30;
        let start_char = char_match_start.saturating_sub(prefix_budget);

        let end_char = (start_char + max_chars).min(total_chars);
        let chars: Vec<char> = collapsed.chars().collect();
        let window: String = chars[start_char..end_char].iter().collect();

        let mut result = String::new();
        if start_char > 0 {
            result.push('…');
        }
        result.push_str(&window);
        if end_char < total_chars {
            result.push('…');
        }
        result
    } else {
        let mut chars = collapsed.chars();
        let truncated: String = chars.by_ref().take(max_chars).collect();
        if chars.next().is_some() {
            format!("{truncated}…")
        } else {
            truncated
        }
    }
}

// --- Synchronous Index Mutation Helpers ---

pub(crate) fn index_conversation_title(
    tx: &Transaction<'_>,
    conversation_id: &str,
    title: &str,
) -> Result<(), CoreError> {
    let doc_id = format!("conv:{conversation_id}");
    tx.execute(
        "DELETE FROM search_documents WHERE document_id = ?1",
        [&doc_id],
    )?;
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        tx.execute(
            "INSERT INTO search_documents(document_id, conversation_id, message_id, source, content)
             VALUES (?1, ?2, '', ?3, ?4)",
            params![
                doc_id,
                conversation_id,
                SearchResultSource::ConversationTitle.as_str(),
                trimmed
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn delete_conversation_search_docs(
    tx: &Transaction<'_>,
    conversation_id: &str,
) -> Result<(), CoreError> {
    tx.execute(
        "DELETE FROM search_documents WHERE conversation_id = ?1",
        [conversation_id],
    )?;
    Ok(())
}

pub(crate) fn index_user_message_parts(
    tx: &Transaction<'_>,
    conversation_id: &str,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    let doc_id = format!("msg:{message_id}");
    tx.execute(
        "DELETE FROM search_documents WHERE document_id = ?1",
        [&doc_id],
    )?;

    let mut text_buf = String::new();
    for part in parts {
        if let MessagePart::Text { text } = part {
            let t = text.trim();
            if !t.is_empty() {
                if !text_buf.is_empty() {
                    text_buf.push(' ');
                }
                text_buf.push_str(t);
            }
        }
    }

    if !text_buf.is_empty() {
        tx.execute(
            "INSERT INTO search_documents(document_id, conversation_id, message_id, source, content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                doc_id,
                conversation_id,
                message_id,
                SearchResultSource::UserMessage.as_str(),
                text_buf
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn index_completed_assistant_message_parts(
    tx: &Transaction<'_>,
    conversation_id: &str,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    let doc_id = format!("msg:{message_id}");
    tx.execute(
        "DELETE FROM search_documents WHERE document_id = ?1",
        [&doc_id],
    )?;

    let mut text_buf = String::new();
    for part in parts {
        // STRICT PRIVACY: Only MessagePart::Text is indexed.
        // Explicitly ignore NativeReasoning, TaggedDraft, ToolCall, ToolResult, Error, Image, etc.
        if let MessagePart::Text { text } = part {
            let t = text.trim();
            if !t.is_empty() {
                if !text_buf.is_empty() {
                    text_buf.push(' ');
                }
                text_buf.push_str(t);
            }
        }
    }

    if !text_buf.is_empty() {
        tx.execute(
            "INSERT INTO search_documents(document_id, conversation_id, message_id, source, content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                doc_id,
                conversation_id,
                message_id,
                SearchResultSource::AssistantMessage.as_str(),
                text_buf
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn delete_message_search_doc(
    tx: &Transaction<'_>,
    message_id: &str,
) -> Result<(), CoreError> {
    let doc_id = format!("msg:{message_id}");
    tx.execute(
        "DELETE FROM search_documents WHERE document_id = ?1",
        [&doc_id],
    )?;
    Ok(())
}

pub(crate) fn delete_messages_search_docs_internal(
    tx: &Transaction<'_>,
    conversation_id: &str,
    threshold_position: i64,
    inclusive: bool,
) -> Result<(), CoreError> {
    let op = if inclusive { ">=" } else { ">" };
    let sql = format!(
        "DELETE FROM search_documents WHERE message_id IN (
            SELECT id FROM messages WHERE conversation_id = ?1 AND position {op} ?2
        )"
    );
    tx.execute(&sql, params![conversation_id, threshold_position])?;
    Ok(())
}

pub(crate) fn rebuild_search_index_in_tx(tx: &Transaction<'_>) -> Result<(), CoreError> {
    tx.execute("DELETE FROM search_documents", [])?;

    // 1. Backfill conversation titles
    {
        let mut stmt = tx.prepare("SELECT id, title FROM conversations")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let conversations = rows.collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        for (conv_id, title) in conversations {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                let doc_id = format!("conv:{conv_id}");
                tx.execute(
                    "INSERT INTO search_documents(document_id, conversation_id, message_id, source, content)
                     VALUES (?1, ?2, '', ?3, ?4)",
                    params![
                        doc_id,
                        conv_id,
                        SearchResultSource::ConversationTitle.as_str(),
                        trimmed
                    ],
                )?;
            }
        }
    }

    // 2. Backfill messages (visible transcript only; inactive swipe variants
    //    are not searchable)
    {
        let mut stmt = tx.prepare(
            "SELECT id, conversation_id, role, status FROM messages
             WHERE variant_group_id IS NULL OR variant_active = 1
             ORDER BY position ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        let messages = rows.collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        for (msg_id, conv_id, role_str, status_str) in messages {
            let role = MessageRole::parse(&role_str);
            let status = MessageStatus::parse(&status_str);

            let should_index = matches!(
                (role, status),
                (Some(MessageRole::User), _)
                    | (Some(MessageRole::Assistant), Some(MessageStatus::Complete))
            );

            if should_index {
                let parts = load_parts(tx, &msg_id)?;
                if role == Some(MessageRole::User) {
                    index_user_message_parts(tx, &conv_id, &msg_id, &parts)?;
                } else {
                    index_completed_assistant_message_parts(tx, &conv_id, &msg_id, &parts)?;
                }
            }
        }
    }

    Ok(())
}
