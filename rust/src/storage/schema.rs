use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use super::now_ms;
use crate::{domain::MessagePart, error::CoreError, prompt::DEFAULT_SYSTEM_PROMPT};

pub fn init_database(connection: &mut Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS assets (
               id TEXT PRIMARY KEY,
               mime_type TEXT NOT NULL,
               byte_size INTEGER NOT NULL,
               width INTEGER NOT NULL,
               height INTEGER NOT NULL,
               sha256 TEXT NOT NULL,
               relative_path TEXT NOT NULL,
               original_file_name TEXT,
               created_at_ms INTEGER NOT NULL,
               origin TEXT NOT NULL DEFAULT 'upload'
             );
             CREATE TABLE IF NOT EXISTS conversations (
               id TEXT PRIMARY KEY,
               title TEXT NOT NULL,
               is_pinned INTEGER NOT NULL DEFAULT 0,
               is_archived INTEGER NOT NULL DEFAULT 0,
               created_at_ms INTEGER NOT NULL,
               updated_at_ms INTEGER NOT NULL,
               last_activity_at_ms INTEGER NOT NULL DEFAULT 0,
               character_id TEXT REFERENCES characters(id) ON DELETE SET NULL,
               persona_id TEXT REFERENCES personas(id) ON DELETE SET NULL,
               prompt_preset_id TEXT REFERENCES prompt_presets(id)
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
               generation_id TEXT,
               role TEXT NOT NULL,
               status TEXT NOT NULL,
               position INTEGER NOT NULL,
               created_at_ms INTEGER NOT NULL,
               variant_group_id TEXT,
               variant_active INTEGER NOT NULL DEFAULT 1,
               UNIQUE(conversation_id, position)
             );
             CREATE TABLE IF NOT EXISTS context_summaries (
               conversation_id TEXT PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
               summary_json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS chat_suggestions (
               message_id TEXT PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
               transcript TEXT NOT NULL,
               result_json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS message_parts (
               message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
               part_index INTEGER NOT NULL,
               part_json TEXT NOT NULL,
               PRIMARY KEY(message_id, part_index)
             );
             CREATE TABLE IF NOT EXISTS generations (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
               user_message_id TEXT REFERENCES messages(id),
               assistant_message_id TEXT REFERENCES messages(id),
               kind TEXT NOT NULL DEFAULT 'normal',
               provider TEXT NOT NULL,
               status TEXT NOT NULL,
               error_kind TEXT,
               error_user_message TEXT,
               error_debug_context TEXT,
               created_at_ms INTEGER NOT NULL,
               updated_at_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS provider_continuations (
               owner_message_id TEXT PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
               provider TEXT NOT NULL,
               model TEXT NOT NULL,
               schema_version INTEGER NOT NULL,
               payload TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS tool_runs (
               id TEXT PRIMARY KEY,
               generation_id TEXT NOT NULL REFERENCES generations(id) ON DELETE CASCADE,
               call_id TEXT NOT NULL,
               tool_name TEXT NOT NULL,
               arguments_json TEXT NOT NULL,
               status TEXT NOT NULL,
               result_json TEXT,
               created_at_ms INTEGER NOT NULL,
               completed_at_ms INTEGER
             );
             CREATE TABLE IF NOT EXISTS scene_state_snapshots (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
               parent_snapshot_id TEXT REFERENCES scene_state_snapshots(id) ON DELETE SET NULL,
               anchor_message_id TEXT REFERENCES messages(id) ON DELETE CASCADE,
               revision INTEGER NOT NULL DEFAULT 1,
               state_json TEXT NOT NULL,
               created_at_ms INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_scene_snapshots_conv
               ON scene_state_snapshots(conversation_id, created_at_ms ASC);
             CREATE UNIQUE INDEX IF NOT EXISTS idx_scene_snapshots_anchor
               ON scene_state_snapshots(conversation_id, anchor_message_id)
               WHERE anchor_message_id IS NOT NULL;
             CREATE UNIQUE INDEX IF NOT EXISTS idx_scene_snapshots_root
               ON scene_state_snapshots(conversation_id)
               WHERE anchor_message_id IS NULL;",
    )?;

    migrate_schema(connection)?;
    super::tavern::init_schema(connection)?;
    Ok(())
}

fn migrate_schema(connection: &mut Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS characters (
           id TEXT PRIMARY KEY,
           name TEXT NOT NULL,
           definition TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL,
           updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS personas (
           id TEXT PRIMARY KEY,
           name TEXT NOT NULL,
           content TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL,
           updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS prompt_presets (
           id TEXT PRIMARY KEY,
           name TEXT NOT NULL,
           system_prompt TEXT NOT NULL,
           scenario TEXT NOT NULL,
           example_dialogue_json TEXT NOT NULL,
           is_default INTEGER NOT NULL,
           created_at_ms INTEGER NOT NULL,
           updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS prompt_preset_modules (
           id TEXT PRIMARY KEY,
           preset_id TEXT NOT NULL REFERENCES prompt_presets(id) ON DELETE CASCADE,
           name TEXT NOT NULL,
           content TEXT NOT NULL,
           enabled INTEGER NOT NULL,
           position INTEGER NOT NULL,
           UNIQUE(preset_id, position)
         );",
    )?;

    let mut stmt = connection.prepare("PRAGMA table_info(conversations)")?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(stmt);

    if !cols.contains("character_id") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN character_id TEXT REFERENCES characters(id) ON DELETE SET NULL",
            [],
        )?;
    }
    if !cols.contains("persona_id") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN persona_id TEXT REFERENCES personas(id) ON DELETE SET NULL",
            [],
        )?;
    }
    if !cols.contains("prompt_preset_id") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN prompt_preset_id TEXT REFERENCES prompt_presets(id)",
            [],
        )?;
    }
    if !cols.contains("is_pinned") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !cols.contains("is_archived") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN is_archived INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !cols.contains("last_activity_at_ms") {
        connection.execute(
            "ALTER TABLE conversations ADD COLUMN last_activity_at_ms INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !cols.contains("auto_title") {
        let tx = connection.transaction()?;
        tx.execute_batch(
            "ALTER TABLE conversations ADD COLUMN auto_title INTEGER NOT NULL DEFAULT 0;
             UPDATE conversations SET auto_title = 1
             WHERE title IN ('New chat', '新建聊天')
                OR title = (SELECT name FROM characters WHERE id = conversations.character_id);",
        )?;
        tx.commit()?;
    }
    connection.execute(
        "UPDATE conversations SET last_activity_at_ms = updated_at_ms WHERE last_activity_at_ms = 0",
        [],
    )?;
    connection.execute(
        "CREATE INDEX IF NOT EXISTS idx_conversations_list
         ON conversations(is_archived, is_pinned, last_activity_at_ms DESC, created_at_ms DESC, id ASC)",
        [],
    )?;

    // Phase 17: swipe variant bookkeeping on messages (probe-style idempotent ALTERs).
    let mut msg_stmt = connection.prepare("PRAGMA table_info(messages)")?;
    let msg_cols = msg_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(msg_stmt);

    if !msg_cols.contains("variant_group_id") {
        connection.execute(
            "ALTER TABLE messages ADD COLUMN variant_group_id TEXT NULL",
            [],
        )?;
    }
    if !msg_cols.contains("variant_active") {
        connection.execute(
            "ALTER TABLE messages ADD COLUMN variant_active INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }

    // Phase 17: generation kinds (normal / continue / impersonate) with nullable
    // user/assistant message references. The NOT NULL + FK constraints cannot be
    // relaxed via ALTER, so legacy tables are rebuilt once (detected by a missing
    // `kind` column). FK enforcement is toggled outside a transaction around the
    // rebuild; tool_runs rows keep their generation_id values across the rename.
    let mut gen_stmt = connection.prepare("PRAGMA table_info(generations)")?;
    let gen_cols = gen_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(gen_stmt);

    if !gen_cols.contains("kind") {
        connection.execute_batch("PRAGMA foreign_keys = OFF;")?;
        let mut rebuild = || -> Result<(), CoreError> {
            let tx = connection.transaction()?;
            tx.execute(
                "CREATE TABLE generations_phase17 (
                   id TEXT PRIMARY KEY,
                   conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                   user_message_id TEXT REFERENCES messages(id),
                   assistant_message_id TEXT REFERENCES messages(id),
                   kind TEXT NOT NULL DEFAULT 'normal',
                   provider TEXT NOT NULL,
                   status TEXT NOT NULL,
                   error_kind TEXT,
                   error_user_message TEXT,
                   error_debug_context TEXT,
                   created_at_ms INTEGER NOT NULL,
                   updated_at_ms INTEGER NOT NULL
                 )",
                [],
            )?;
            tx.execute(
                "INSERT INTO generations_phase17(
                   id, conversation_id, user_message_id, assistant_message_id, kind,
                   provider, status, error_kind, error_user_message, error_debug_context,
                   created_at_ms, updated_at_ms
                 )
                 SELECT id, conversation_id, user_message_id, assistant_message_id, 'normal',
                        provider, status, error_kind, error_user_message, error_debug_context,
                        created_at_ms, updated_at_ms
                 FROM generations",
                [],
            )?;
            tx.execute("DROP TABLE generations", [])?;
            tx.execute("ALTER TABLE generations_phase17 RENAME TO generations", [])?;
            tx.commit()?;
            Ok(())
        };
        rebuild()?;
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    }

    let mut char_stmt = connection.prepare("PRAGMA table_info(characters)")?;
    let char_cols = char_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(char_stmt);

    if !char_cols.contains("first_message") {
        connection.execute(
            "ALTER TABLE characters ADD COLUMN first_message TEXT NULL",
            [],
        )?;
    }
    if !char_cols.contains("alternate_greetings_json") {
        connection.execute(
            "ALTER TABLE characters ADD COLUMN alternate_greetings_json TEXT NOT NULL DEFAULT '[]'",
            [],
        )?;
    }
    if !char_cols.contains("card_image_asset_id") {
        connection.execute(
            "ALTER TABLE characters ADD COLUMN card_image_asset_id TEXT NULL REFERENCES assets(id) ON DELETE SET NULL",
            [],
        )?;
    }

    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS character_card_raw (
           character_id TEXT PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
           raw_json TEXT NOT NULL,
           imported_at_ms INTEGER NOT NULL,
           format TEXT NOT NULL
         );",
    )?;

    let has_old_prompt_config: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='prompt_configuration')",
        [],
        |row| row.get(0),
    )?;

    let now = now_ms()?;

    if has_old_prompt_config {
        let tx = connection.transaction()?;
        let old_config = tx
            .query_row(
                "SELECT system_prompt, character_name, character_definition,
                        persona_name, persona_content, scenario, example_dialogue_json
                 FROM prompt_configuration WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                },
            )
            .optional()?;

        let default_preset_id = if let Some((
            system_prompt,
            char_name,
            char_def,
            p_name,
            p_content,
            scenario,
            examples,
        )) = old_config
        {
            let migrated_char_id = if !char_name.trim().is_empty() || !char_def.trim().is_empty() {
                let id = Uuid::new_v4().to_string();
                let name = if char_name.trim().is_empty() {
                    "Default Character".to_owned()
                } else {
                    char_name.trim().to_owned()
                };
                tx.execute(
                    "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, name, char_def, now, now],
                )?;
                Some(id)
            } else {
                None
            };

            let migrated_persona_id = if !p_name.trim().is_empty() || !p_content.trim().is_empty() {
                let id = Uuid::new_v4().to_string();
                let name = if p_name.trim().is_empty() {
                    "Default Persona".to_owned()
                } else {
                    p_name.trim().to_owned()
                };
                tx.execute(
                    "INSERT INTO personas(id, name, content, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, name, p_content, now, now],
                )?;
                Some(id)
            } else {
                None
            };

            let default_preset_id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
                 VALUES (?1, 'Default', ?2, ?3, ?4, 1, ?5, ?6)",
                params![default_preset_id, system_prompt, scenario, examples, now, now],
            )?;

            tx.execute(
                "UPDATE conversations
                 SET character_id = ?1, persona_id = ?2, prompt_preset_id = ?3
                 WHERE prompt_preset_id IS NULL OR prompt_preset_id = ''",
                params![migrated_char_id, migrated_persona_id, default_preset_id],
            )?;

            default_preset_id
        } else {
            let existing_default: Option<String> = tx
                .query_row(
                    "SELECT id FROM prompt_presets WHERE is_default = 1 ORDER BY created_at_ms ASC, id ASC LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            match existing_default {
                Some(id) => id,
                None => {
                    let default_preset_id = Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
                         VALUES (?1, 'Default', ?2, '', '[]', 1, ?3, ?4)",
                        params![default_preset_id, DEFAULT_SYSTEM_PROMPT, now, now],
                    )?;
                    default_preset_id
                }
            }
        };

        let has_old_modules: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='prompt_modules')",
            [],
            |row| row.get(0),
        )?;
        if has_old_modules {
            tx.execute(
                "INSERT OR IGNORE INTO prompt_preset_modules(id, preset_id, name, content, enabled, position)
                 SELECT id, ?1, name, content, enabled, position FROM prompt_modules",
                params![default_preset_id],
            )?;
            tx.execute("DROP TABLE prompt_modules", [])?;
        }

        tx.execute("DROP TABLE prompt_configuration", [])?;
        tx.commit()?;
    }

    connection.execute("DROP TABLE IF EXISTS prompt_modules", [])?;

    let mut stmt = connection.prepare(
        "SELECT id FROM prompt_presets WHERE is_default = 1 ORDER BY created_at_ms ASC, id ASC",
    )?;
    let defaults = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let canonical_default_id = if defaults.is_empty() {
        let default_preset_id = Uuid::new_v4().to_string();
        connection.execute(
            "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
             VALUES (?1, 'Default', ?2, '', '[]', 1, ?3, ?4)",
            params![default_preset_id, DEFAULT_SYSTEM_PROMPT, now, now],
        )?;
        default_preset_id
    } else {
        for extra_default_id in &defaults[1..] {
            connection.execute(
                "UPDATE prompt_presets SET is_default = 0 WHERE id = ?1",
                [extra_default_id],
            )?;
        }
        defaults[0].clone()
    };

    connection.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_prompt_presets_single_default
         ON prompt_presets(is_default)
         WHERE is_default = 1",
        [],
    )?;

    connection.execute(
        "UPDATE conversations
         SET prompt_preset_id = ?1
         WHERE prompt_preset_id IS NULL OR prompt_preset_id = ''",
        [&canonical_default_id],
    )?;

    let has_search_docs: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='search_documents')",
        [],
        |row| row.get(0),
    )?;

    if !has_search_docs {
        connection.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS search_documents USING fts5(
                document_id UNINDEXED,
                conversation_id UNINDEXED,
                message_id UNINDEXED,
                source UNINDEXED,
                content,
                tokenize = 'unicode61'
             );",
        )?;
        let tx = connection.transaction()?;
        super::search::rebuild_search_index_in_tx(&tx)?;
        tx.commit()?;
    }

    let mut ppm_stmt = connection.prepare("PRAGMA table_info(prompt_preset_modules)")?;
    let ppm_cols = ppm_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(ppm_stmt);

    if !ppm_cols.contains("role") {
        connection.execute(
            "ALTER TABLE prompt_preset_modules ADD COLUMN role TEXT NOT NULL DEFAULT 'system'",
            [],
        )?;
    }
    if !ppm_cols.contains("placement") {
        connection.execute(
            "ALTER TABLE prompt_preset_modules ADD COLUMN placement INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !ppm_cols.contains("injection_depth") {
        connection.execute(
            "ALTER TABLE prompt_preset_modules ADD COLUMN injection_depth INTEGER NOT NULL DEFAULT 4",
            [],
        )?;
    }
    if !ppm_cols.contains("interop_json") {
        connection.execute(
            "ALTER TABLE prompt_preset_modules ADD COLUMN interop_json TEXT",
            [],
        )?;
    }
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS prompt_preset_raw (
            preset_id TEXT PRIMARY KEY REFERENCES prompt_presets(id) ON DELETE CASCADE,
            raw_json TEXT NOT NULL,
            apply_sampling INTEGER NOT NULL DEFAULT 0
        );",
    )?;

    if !ppm_cols.contains("triggers_json") {
        connection.execute(
            "ALTER TABLE prompt_preset_modules ADD COLUMN triggers_json TEXT NOT NULL DEFAULT '[]'",
            [],
        )?;
    }

    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS prompt_preset_layout (
           preset_id TEXT NOT NULL REFERENCES prompt_presets(id) ON DELETE CASCADE,
           entry_kind TEXT NOT NULL CHECK(entry_kind IN ('anchor','module')),
           entry_id TEXT NOT NULL,
           position INTEGER NOT NULL,
           enabled INTEGER NOT NULL DEFAULT 1,
           UNIQUE(preset_id, position),
           UNIQUE(preset_id, entry_kind, entry_id)
         );",
    )?;

    // Imported presets may intentionally have an empty global order. Only native
    // legacy presets need layout backfill; never infer imported order from definitions.
    let mut preset_stmt = connection.prepare("SELECT id FROM prompt_presets WHERE NOT EXISTS (SELECT 1 FROM prompt_preset_raw WHERE preset_id=prompt_presets.id)")?;
    let preset_ids = preset_stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(preset_stmt);

    for preset_id in preset_ids {
        let has_layout: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_preset_layout WHERE preset_id = ?1)",
            [&preset_id],
            |row| row.get(0),
        )?;
        if !has_layout {
            let mut modules_stmt = connection.prepare(
                "SELECT id, enabled FROM prompt_preset_modules WHERE preset_id = ?1 ORDER BY position ASC, id ASC",
            )?;
            let modules = modules_stmt
                .query_map([&preset_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(modules_stmt);

            let mut pos = 0i64;
            for anchor in ["system", "character", "persona", "scenario"] {
                connection.execute(
                    "INSERT OR IGNORE INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
                     VALUES (?1, 'anchor', ?2, ?3, 1)",
                    params![preset_id, anchor, pos],
                )?;
                pos += 1;
            }
            for (mod_id, enabled) in modules {
                connection.execute(
                    "INSERT OR IGNORE INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
                     VALUES (?1, 'module', ?2, ?3, ?4)",
                    params![preset_id, mod_id, pos, i64::from(enabled)],
                )?;
                pos += 1;
            }
            for anchor in ["example_dialogue", "chat_history"] {
                connection.execute(
                    "INSERT OR IGNORE INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
                     VALUES (?1, 'anchor', ?2, ?3, 1)",
                    params![preset_id, anchor, pos],
                )?;
                pos += 1;
            }
        }
    }

    // Self-heal: the `system` and `chat_history` anchors are engine-mandatory
    // (the assembler always emits them), so any legacy disabled rows from
    // before the toggle guard existed are force-enabled here.
    connection.execute(
        "UPDATE prompt_preset_layout SET enabled = 1
         WHERE entry_kind = 'anchor' AND entry_id IN ('system', 'chat_history') AND enabled = 0",
        [],
    )?;

    // Phase 18: album support — asset origin column, attachment index, hidden assets table.
    let mut asset_stmt = connection.prepare("PRAGMA table_info(assets)")?;
    let asset_cols = asset_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<HashSet<String>, _>>()?;
    drop(asset_stmt);

    if !asset_cols.contains("origin") {
        connection.execute(
            "ALTER TABLE assets ADD COLUMN origin TEXT NOT NULL DEFAULT 'upload'",
            [],
        )?;
    }

    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS message_attachments (
           message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
           conversation_id TEXT NOT NULL,
           attachment_id TEXT NOT NULL,
           part_kind TEXT NOT NULL,
           PRIMARY KEY(message_id, attachment_id, part_kind)
         );
         CREATE INDEX IF NOT EXISTS idx_message_attachments_conversation
           ON message_attachments(conversation_id);
         CREATE INDEX IF NOT EXISTS idx_message_attachments_attachment
           ON message_attachments(attachment_id);
         CREATE TABLE IF NOT EXISTS album_hidden_assets (
           asset_id TEXT PRIMARY KEY,
           hidden_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS album_favorite_assets (
           asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
           favorited_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_album_favorite_assets_favorited_at
           ON album_favorite_assets(favorited_at_ms DESC);",
    )?;

    // user_version 1 marks the atomic attachment-index backfill. Normal writes
    // maintain this index; reopening must not scan historical message parts.
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 1 {
        let tx = connection.transaction()?;
        let mut parts_stmt = tx.prepare(
            "SELECT mp.message_id, m.conversation_id, mp.part_json
             FROM message_parts mp
             JOIN messages m ON mp.message_id = m.id",
        )?;
        let rows = parts_stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut items = Vec::new();
        for row in rows {
            let (message_id, conversation_id, part_json) = row?;
            let Ok(part) = serde_json::from_str::<MessagePart>(&part_json) else {
                continue;
            };
            match part {
                MessagePart::Image { attachment_id, .. } => items.push((
                    message_id,
                    conversation_id,
                    attachment_id,
                    "image".to_owned(),
                )),
                MessagePart::File { attachment_id, .. } => items.push((
                    message_id,
                    conversation_id,
                    attachment_id,
                    "file".to_owned(),
                )),
                MessagePart::ToolResult {
                    result: crate::tool::ToolResult::Success { attachments, .. },
                    ..
                } => {
                    items.extend(attachments.into_iter().map(|attachment| {
                        (
                            message_id.clone(),
                            conversation_id.clone(),
                            attachment.attachment_id,
                            "image".to_owned(),
                        )
                    }));
                }
                _ => {}
            }
        }
        drop(parts_stmt);

        for (msg_id, conv_id, att_id, part_kind) in items {
            tx.execute(
                "INSERT OR IGNORE INTO message_attachments(message_id, conversation_id, attachment_id, part_kind)
                 VALUES (?1, ?2, ?3, ?4)",
                params![msg_id, conv_id, att_id, part_kind],
            )?;
        }
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }

    super::generated_image::migrate(connection)?;

    // Phase 19: Moments (朋友圈) text domain tables and business settings.
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS moments (
           id TEXT PRIMARY KEY,
           author_character_id TEXT,
           created_at_ms INTEGER NOT NULL,
           body TEXT NOT NULL,
           image_prompt TEXT,
           model TEXT,
           prompt_version TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS moment_reactions (
           id TEXT PRIMARY KEY,
           moment_id TEXT NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
           author_character_id TEXT,
           kind TEXT NOT NULL,
           body TEXT NOT NULL DEFAULT '',
           reply_to_id TEXT,
           created_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_moment_reactions_moment
           ON moment_reactions(moment_id, created_at_ms ASC);
         CREATE UNIQUE INDEX IF NOT EXISTS idx_moment_reactions_unique_char_like
           ON moment_reactions(moment_id, author_character_id)
           WHERE kind = 'like' AND author_character_id IS NOT NULL;
         CREATE UNIQUE INDEX IF NOT EXISTS idx_moment_reactions_unique_user_like
           ON moment_reactions(moment_id)
           WHERE kind = 'like' AND author_character_id IS NULL;
         CREATE TABLE IF NOT EXISTS moment_jobs (
           id TEXT PRIMARY KEY,
           kind TEXT NOT NULL,
           state TEXT NOT NULL,
           payload_json TEXT NOT NULL,
           model TEXT,
           error TEXT,
           created_at_ms INTEGER NOT NULL,
           finished_at_ms INTEGER
         );
         CREATE INDEX IF NOT EXISTS idx_moment_jobs_state
           ON moment_jobs(state, created_at_ms ASC);
         CREATE TABLE IF NOT EXISTS moment_job_steps (
           job_id TEXT NOT NULL REFERENCES moment_jobs(id) ON DELETE CASCADE,
           character_id TEXT NOT NULL,
           action TEXT NOT NULL,
           state TEXT NOT NULL,
           not_before_ms INTEGER NOT NULL DEFAULT 0,
           outcome_json TEXT,
           error TEXT,
           PRIMARY KEY (job_id, character_id)
         );
         CREATE INDEX IF NOT EXISTS idx_moment_job_steps_due
           ON moment_job_steps(state, not_before_ms ASC);
          CREATE TABLE IF NOT EXISTS business_settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL,
            updated_at_ms INTEGER NOT NULL
          );
          CREATE TABLE IF NOT EXISTS mcp_servers (
            id TEXT PRIMARY KEY,
            display_name TEXT NOT NULL,
            server_url TEXT NOT NULL,
            allow_insecure_http INTEGER NOT NULL DEFAULT 0,
            enabled INTEGER NOT NULL DEFAULT 1,
            position INTEGER NOT NULL DEFAULT 0,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL
          );
          CREATE TABLE IF NOT EXISTS scene_state_snapshots (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
            parent_snapshot_id TEXT REFERENCES scene_state_snapshots(id) ON DELETE SET NULL,
            anchor_message_id TEXT REFERENCES messages(id) ON DELETE CASCADE,
            revision INTEGER NOT NULL DEFAULT 1,
            state_json TEXT NOT NULL,
            created_at_ms INTEGER NOT NULL
          );
          CREATE INDEX IF NOT EXISTS idx_scene_snapshots_conv
            ON scene_state_snapshots(conversation_id, created_at_ms ASC);
          CREATE UNIQUE INDEX IF NOT EXISTS idx_scene_snapshots_anchor
            ON scene_state_snapshots(conversation_id, anchor_message_id)
            WHERE anchor_message_id IS NOT NULL;
          CREATE UNIQUE INDEX IF NOT EXISTS idx_scene_snapshots_root
            ON scene_state_snapshots(conversation_id)
            WHERE anchor_message_id IS NULL;",
    )?;

    // Phase 20: canonical managed-image references for Moments.
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS moment_attachments (
           moment_id TEXT NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
           asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
           position INTEGER NOT NULL,
           PRIMARY KEY(moment_id, asset_id),
           UNIQUE(moment_id, position)
         );
         CREATE INDEX IF NOT EXISTS idx_moment_attachments_asset
           ON moment_attachments(asset_id);",
    )?;

    super::provider_profiles::migrate(connection)?;

    let mut mcp_stmt = connection.prepare("PRAGMA table_info(mcp_config)")?;
    let mcp_exists = mcp_stmt.exists([])?;
    drop(mcp_stmt);

    if mcp_exists {
        let mut col_stmt = connection.prepare("PRAGMA table_info(mcp_config)")?;
        let mcp_cols = col_stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<HashSet<String>, _>>()?;
        drop(col_stmt);

        let query = if mcp_cols.contains("allow_insecure_http") {
            "SELECT enabled, server_url, allow_insecure_http FROM mcp_config WHERE id = 1"
        } else {
            "SELECT enabled, server_url, 0 FROM mcp_config WHERE id = 1"
        };
        let row_opt: Option<(i64, String, i64)> = connection
            .query_row(query, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .optional()?;

        if let Some((enabled, server_url, allow_insecure_http)) = row_opt {
            let trimmed_url = server_url.trim();
            if enabled == 1 && !trimmed_url.is_empty() {
                let now = now_ms()?;
                let new_id = Uuid::new_v4().to_string();
                connection.execute(
                    "INSERT INTO mcp_servers(id, display_name, server_url, allow_insecure_http, enabled, position, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        new_id,
                        "Migrated server",
                        trimmed_url,
                        allow_insecure_http,
                        1,
                        0,
                        now,
                        now
                    ],
                )?;
            }
        }
        connection.execute("DROP TABLE mcp_config", [])?;
    }

    Ok(())
}
