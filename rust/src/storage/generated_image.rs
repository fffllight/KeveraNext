use rusqlite::{Transaction, params};
use serde_json::Value;

use crate::{domain::MessagePart, error::CoreError, tool::ToolResult};

fn image_prompt(arguments: &Value) -> Option<&str> {
    fn nonempty(value: &Value) -> Option<&str> {
        value.as_str().filter(|text| !text.trim().is_empty())
    }
    if let Some(prompt) = arguments.get("prompt").and_then(nonempty) {
        return Some(prompt);
    }
    fn collect<'a>(value: &'a Value, prompts: &mut Vec<&'a str>) {
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    if key == "prompt"
                        && let Some(prompt) = nonempty(value)
                    {
                        prompts.push(prompt);
                    }
                    collect(value, prompts);
                }
            }
            Value::Array(values) => values.iter().for_each(|value| collect(value, prompts)),
            _ => {}
        }
    }
    let mut prompts = Vec::new();
    collect(arguments, &mut prompts);
    (prompts.len() == 1).then(|| prompts[0])
}

fn display_title(prompt: Option<&str>) -> String {
    let normalized = prompt
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let title = normalized
        .split(['。', '！', '？', '!', '?', '.', ';', '；', '\n'])
        .map(|sentence| {
            sentence.trim_matches(|c: char| {
                c.is_whitespace() || c.is_ascii_punctuation() || "，、：“”‘’（）【】".contains(c)
            })
        })
        .find(|sentence| !sentence.is_empty())
        .unwrap_or_default();
    if title.chars().count() <= 24 {
        return title.to_owned();
    }
    let prefix: String = title.chars().take(23).collect();
    let shortened = if title.is_ascii() {
        prefix
            .rsplit_once(' ')
            .map_or(prefix.as_str(), |(words, _)| words)
    } else {
        prefix.as_str()
    };
    format!("{}…", shortened.trim_end())
}

pub(super) fn index_metadata(
    tx: &Transaction<'_>,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    let existing = {
        let mut statement = tx.prepare(
            "SELECT asset_id, tool_call_id FROM generated_image_metadata WHERE message_id = ?1",
        )?;
        statement
            .query_map([message_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
    };
    for (asset_id, call_id) in existing {
        let retained = parts.iter().any(|part| matches!(part,
            MessagePart::ToolResult { call_id: id, result: ToolResult::Success { attachments, .. }, .. }
            if *id == call_id && attachments.iter().any(|att| att.attachment_id == asset_id && att.mime_type.starts_with("image/"))
        ));
        if !retained {
            tx.execute("DELETE FROM generated_image_metadata WHERE asset_id = ?1 AND message_id = ?2 AND tool_call_id = ?3",
                params![asset_id, message_id, call_id])?;
        }
    }
    for part in parts {
        let MessagePart::ToolResult {
            call_id,
            name,
            result: ToolResult::Success { attachments, .. },
        } = part
        else {
            continue;
        };
        let mut calls = parts.iter().filter_map(|part| match part {
            MessagePart::ToolCall { call } if call.id == *call_id && call.name == *name => {
                Some(call)
            }
            _ => None,
        });
        let call = calls.next();
        let prompt = if calls.next().is_none() {
            call.and_then(|call| image_prompt(&call.arguments))
        } else {
            None
        };
        let title = display_title(prompt);
        for attachment in attachments
            .iter()
            .filter(|att| att.mime_type.starts_with("image/"))
        {
            // Old databases can contain attachment references without a canonical asset.
            tx.execute(
                "INSERT INTO generated_image_metadata(asset_id, message_id, tool_call_id, prompt, display_title)
                 SELECT ?1, ?2, ?3, ?4, ?5 WHERE EXISTS(SELECT 1 FROM assets WHERE id = ?1)
                 ON CONFLICT(asset_id, message_id, tool_call_id) DO UPDATE SET
                   prompt = excluded.prompt, display_title = excluded.display_title
                 WHERE generated_image_metadata.prompt IS NULL AND excluded.prompt IS NOT NULL",
                params![attachment.attachment_id, message_id, call_id, prompt, title],
            )?;
        }
    }
    Ok(())
}

pub(super) fn migrate(connection: &mut rusqlite::Connection) -> Result<(), CoreError> {
    let tx = connection.transaction()?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'generated_image_metadata')",
        [],
        |row| row.get(0),
    )?;
    if exists {
        return Ok(());
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS generated_image_metadata (
           asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
           message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
           tool_call_id TEXT NOT NULL,
           prompt TEXT,
           display_title TEXT NOT NULL,
           PRIMARY KEY(asset_id, message_id, tool_call_id)
         );
         CREATE INDEX IF NOT EXISTS idx_generated_image_metadata_message
           ON generated_image_metadata(message_id);",
    )?;
    let ids = {
        let mut statement = tx.prepare(
            "SELECT DISTINCT ma.message_id FROM message_attachments ma
             JOIN assets a ON a.id = ma.attachment_id WHERE ma.part_kind = 'image'",
        )?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?
    };
    for id in ids {
        let json_parts = {
            let mut statement = tx.prepare(
                "SELECT part_json FROM message_parts WHERE message_id = ?1 ORDER BY part_index",
            )?;
            statement
                .query_map([&id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        // Backfill must not make an otherwise readable legacy database fail to open.
        let Some(parts) = json_parts
            .iter()
            .map(|json| serde_json::from_str::<MessagePart>(json).ok())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        index_metadata(&tx, &id, &parts)?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prompt_extraction_preserves_text_and_rejects_ambiguity() {
        assert_eq!(
            image_prompt(&json!({"prompt":"  海边少女。柔和光线  ","nested":{"prompt":"other"}})),
            Some("  海边少女。柔和光线  ")
        );
        assert_eq!(
            image_prompt(&json!({"input":{"prompt":"sunset"}})),
            Some("sunset")
        );
        assert_eq!(
            image_prompt(&json!({"a":{"prompt":"one"},"b":{"prompt":"two"}})),
            None
        );
        assert_eq!(
            image_prompt(&json!({"negative_prompt":"bad","prompt":"  "})),
            None
        );
    }

    #[test]
    fn titles_are_short_and_unicode_safe() {
        assert_eq!(display_title(Some("  “海边少女”。柔和光线  ")), "海边少女");
        assert_eq!(
            display_title(Some("A quiet sunset over the distant mountain range")),
            "A quiet sunset over…"
        );
        assert_eq!(display_title(None), "");
        assert_eq!(display_title(Some(&"海".repeat(30))).chars().count(), 24);
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;
    use crate::{
        domain::GenerationStatus,
        storage::Storage,
        tool::{ToolAttachment, ToolCall},
    };
    use serde_json::json;

    fn parts(id: &str, prompt: Value, asset_id: &str) -> Vec<MessagePart> {
        vec![
            MessagePart::ToolCall {
                call: ToolCall {
                    id: id.into(),
                    name: "draw".into(),
                    arguments: prompt,
                },
            },
            MessagePart::ToolResult {
                call_id: id.into(),
                name: "draw".into(),
                result: ToolResult::Success {
                    output: json!({}),
                    attachments: vec![ToolAttachment {
                        attachment_id: asset_id.into(),
                        mime_type: "image/png".into(),
                        width: 1024,
                        height: 768,
                        byte_size: 12,
                        sha256: asset_id.into(),
                    }],
                },
            },
        ]
    }

    #[test]
    fn album_metadata_is_atomic_scoped_and_independent_of_context() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let conv = storage.create_conversation("album").unwrap();
        let first = storage
            .start_generation(&conv.id, "draw", &[], "mock")
            .unwrap();
        let mut first_parts = parts("call", json!({"prompt":"海边少女。柔和光线"}), "image-a");
        first_parts.extend(parts("other", json!({"prompt":"星空"}), "image-b"));
        storage
            .finish_generation(
                &first.generation_id,
                &first.assistant_message_id,
                GenerationStatus::Completed,
                &first_parts,
                None,
            )
            .unwrap();
        let second = storage
            .start_generation(&conv.id, "again", &[], "mock")
            .unwrap();
        storage
            .finish_generation(
                &second.generation_id,
                &second.assistant_message_id,
                GenerationStatus::Completed,
                &parts("call", json!({"prompt":"另一张海边照片"}), "image-a"),
                None,
            )
            .unwrap();
        {
            let conn = storage.lock().unwrap();
            conn.execute(
                "UPDATE messages SET created_at_ms = 1 WHERE id = ?1",
                [&first.assistant_message_id],
            )
            .unwrap();
            conn.execute(
                "UPDATE messages SET created_at_ms = 2 WHERE id = ?1",
                [&second.assistant_message_id],
            )
            .unwrap();
            let count: i64 = conn
                .query_row("SELECT count(*) FROM generated_image_metadata", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(count, 3);
        }
        let photos = storage.album_photos(None).unwrap();
        let photo = photos.iter().find(|p| p.asset_id == "image-a").unwrap();
        assert_eq!(photo.display_title, "海边少女");
        assert_eq!(photo.prompt.as_deref(), Some("海边少女。柔和光线"));
        assert_eq!(
            photos
                .iter()
                .find(|p| p.asset_id == "image-b")
                .unwrap()
                .prompt
                .as_deref(),
            Some("星空")
        );
        let projected = crate::context_projection::ContextProjection::project(
            storage.load_messages(&conv.id).unwrap(),
            None,
        )
        .unwrap();
        {
            let mut conn = storage.lock().unwrap();
            let tx = conn.transaction().unwrap();
            // Removing a result updates associations, but a rollback restores them.
            index_metadata(&tx, &first.assistant_message_id, &[]).unwrap();
            tx.rollback().unwrap();
        }
        assert_eq!(storage.album_photos(None).unwrap(), photos);
        {
            let conn = storage.lock().unwrap();
            conn.execute("DELETE FROM generated_image_metadata", [])
                .unwrap();
        }
        assert_eq!(
            crate::context_projection::ContextProjection::project(
                storage.load_messages(&conv.id).unwrap(),
                None
            )
            .unwrap(),
            projected
        );
        // Simulate a pre-metadata schema and genuinely reopen the database.
        storage
            .lock()
            .unwrap()
            .execute_batch("DROP TABLE generated_image_metadata")
            .unwrap();
        drop(storage);
        let storage = Storage::open(dir.path()).unwrap();
        assert_eq!(storage.album_photos(None).unwrap(), photos);
        storage
            .lock()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER reject_metadata_reindex BEFORE INSERT ON generated_image_metadata
             BEGIN SELECT RAISE(ABORT, 'metadata backfill must not repeat on reopen'); END;",
            )
            .unwrap();
        drop(storage);
        let storage = Storage::open(dir.path()).unwrap();
        assert_eq!(storage.album_photos(None).unwrap(), photos);
        {
            let conn = storage.lock().unwrap();
            conn.execute(
                "DELETE FROM generations WHERE id = ?1",
                [&first.generation_id],
            )
            .unwrap();
            conn.execute(
                "DELETE FROM messages WHERE id = ?1",
                [&first.assistant_message_id],
            )
            .unwrap();
        }
        assert_eq!(
            storage.album_photos(None).unwrap()[0].prompt.as_deref(),
            Some("另一张海边照片")
        );
        storage
            .lock()
            .unwrap()
            .execute("DELETE FROM assets WHERE id = 'image-a'", [])
            .unwrap();
        assert_eq!(
            storage
                .lock()
                .unwrap()
                .query_row("SELECT count(*) FROM generated_image_metadata", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            0
        );
    }

    #[test]
    fn album_metadata_missing_prompt_can_be_filled_without_overwriting_valid_title() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let conv = storage.create_conversation("album").unwrap();
        let started = storage
            .start_generation(&conv.id, "draw", &[], "mock")
            .unwrap();
        let mut missing = parts("call", json!({"prompt":"do not match"}), "image");
        if let MessagePart::ToolCall { call } = &mut missing[0] {
            call.name = "different".into();
        }
        storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &missing,
                None,
            )
            .unwrap();
        assert_eq!(storage.album_photos(None).unwrap()[0].prompt, None);
        assert!(
            storage.album_photos(None).unwrap()[0]
                .display_title
                .is_empty()
        );
        let mut conn = storage.lock().unwrap();
        let tx = conn.transaction().unwrap();
        index_metadata(
            &tx,
            &started.assistant_message_id,
            &parts("call", json!({"prompt":" first prompt "}), "image"),
        )
        .unwrap();
        index_metadata(
            &tx,
            &started.assistant_message_id,
            &parts("call", json!({"prompt":"second prompt"}), "image"),
        )
        .unwrap();
        tx.commit().unwrap();
        drop(conn);
        assert_eq!(
            storage.album_photos(None).unwrap()[0].prompt.as_deref(),
            Some(" first prompt ")
        );
    }
    #[tokio::test]
    async fn album_metadata_survives_backup_restore_and_reopen() {
        use crate::generation::CoreInner;
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let core =
            CoreInner::new_with_debug_tools(Storage::open(dir.path()).unwrap(), false).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        let attachment =
            crate::asset::materialize_image_bytes(core.storage.asset_store(), &bytes).unwrap();
        let conv = core.storage.create_conversation("album backup").unwrap();
        let started = core
            .storage
            .start_generation(&conv.id, "draw", &[], "mock")
            .unwrap();
        let mut image_parts = parts(
            "call",
            json!({"prompt":"海边。日落"}),
            &attachment.attachment_id,
        );
        if let MessagePart::ToolResult {
            result: ToolResult::Success { attachments, .. },
            ..
        } = &mut image_parts[1]
        {
            *attachments = vec![attachment];
        }
        core.storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &image_parts,
                None,
            )
            .unwrap();
        core.storage
            .lock()
            .unwrap()
            .execute(
                "UPDATE generated_image_metadata SET display_title = '持久化标题'",
                [],
            )
            .unwrap();
        let expected = core.storage.album_photos(None).unwrap();
        let backup = core.prepare_full_backup().unwrap();
        core.storage
            .lock()
            .unwrap()
            .execute(
                "UPDATE generated_image_metadata SET display_title = 'changed'",
                [],
            )
            .unwrap();
        core.apply_restore(&backup.local_path).unwrap();
        assert_eq!(core.storage.album_photos(None).unwrap(), expected);
        drop(core);
        let reopened = Storage::open(dir.path()).unwrap();
        assert_eq!(reopened.album_photos(None).unwrap(), expected);
    }
}
