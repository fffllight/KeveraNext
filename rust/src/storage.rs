use std::{
    collections::HashSet,
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::{
    asset::{Asset, AssetStore},
    domain::{Conversation, GenerationStatus, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    mcp::McpConfig,
    prompt::{
        CharacterPrompt, CustomPromptModule, ExampleDialogueTurn, PersonaPrompt,
        PromptConfiguration,
    },
    provider::ProviderContinuation,
    tool::{ToolCall, ToolResult, ToolRun, ToolRunStatus},
};

pub struct StartedGeneration {
    pub generation_id: String,
    pub assistant_message_id: String,
}

pub struct Storage {
    connection: Mutex<Connection>,
    pub(crate) asset_store: AssetStore,
}

impl Storage {
    pub fn open(data_directory: impl AsRef<Path>) -> Result<Self, CoreError> {
        fs::create_dir_all(data_directory.as_ref())?;
        let asset_store = AssetStore::new(data_directory.as_ref())?;
        let connection = Connection::open(data_directory.as_ref().join("kevera.sqlite3"))?;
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
               created_at_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS conversations (
               id TEXT PRIMARY KEY,
               title TEXT NOT NULL,
               created_at_ms INTEGER NOT NULL,
               updated_at_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
               generation_id TEXT,
               role TEXT NOT NULL,
               status TEXT NOT NULL,
               position INTEGER NOT NULL,
               created_at_ms INTEGER NOT NULL,
               UNIQUE(conversation_id, position)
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
               user_message_id TEXT NOT NULL REFERENCES messages(id),
               assistant_message_id TEXT NOT NULL REFERENCES messages(id),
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
             CREATE TABLE IF NOT EXISTS mcp_config (
               id INTEGER PRIMARY KEY CHECK(id = 1),
               enabled INTEGER NOT NULL,
               server_url TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS prompt_configuration (
               id INTEGER PRIMARY KEY CHECK(id = 1),
               system_prompt TEXT NOT NULL,
               character_name TEXT NOT NULL,
               character_definition TEXT NOT NULL,
               persona_name TEXT NOT NULL,
               persona_content TEXT NOT NULL,
               scenario TEXT NOT NULL,
               example_dialogue_json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS prompt_modules (
               id TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               content TEXT NOT NULL,
               enabled INTEGER NOT NULL,
               position INTEGER NOT NULL UNIQUE
             );
             INSERT OR IGNORE INTO mcp_config(id, enabled, server_url)
             VALUES (1, 0, '');
             INSERT OR IGNORE INTO prompt_configuration(
               id, system_prompt, character_name, character_definition,
               persona_name, persona_content, scenario, example_dialogue_json
             ) VALUES (
               1, 'You are a helpful assistant.', '', '', '', '', '', '[]'
             );",
        )?;

        let storage = Self {
            connection: Mutex::new(connection),
            asset_store,
        };
        storage.recover_interrupted_generations()?;
        storage.recover_interrupted_tool_runs()?;
        Ok(storage)
    }

    pub fn create_conversation(&self, title: &str) -> Result<Conversation, CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::invalid_input(
                "Conversation title cannot be empty.",
            ));
        }
        let now = now_ms()?;
        let conversation = Conversation {
            id: Uuid::new_v4().to_string(),
            title: title.to_owned(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.lock()?.execute(
            "INSERT INTO conversations(id, title, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                conversation.id,
                conversation.title,
                conversation.created_at_ms,
                conversation.updated_at_ms
            ],
        )?;
        Ok(conversation)
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, title, created_at_ms, updated_at_ms
             FROM conversations
             ORDER BY updated_at_ms DESC, created_at_ms DESC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at_ms: row.get(2)?,
                updated_at_ms: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn load_messages(&self, conversation_id: &str) -> Result<Vec<Message>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, generation_id, role, status, created_at_ms
             FROM messages
             WHERE conversation_id = ?1
             ORDER BY position ASC",
        )?;
        let rows = statement.query_map([conversation_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        let records = rows.collect::<Result<Vec<_>, _>>()?;
        let mut messages = Vec::with_capacity(records.len());
        for (id, generation_id, role, status, created_at_ms) in records {
            let role = MessageRole::parse(&role)
                .ok_or_else(|| CoreError::storage(format!("unknown message role for {id}")))?;
            let status = MessageStatus::parse(&status)
                .ok_or_else(|| CoreError::storage(format!("unknown message status for {id}")))?;
            messages.push(Message {
                parts: load_parts(&connection, &id)?,
                id,
                conversation_id: conversation_id.to_owned(),
                generation_id,
                role,
                status,
                created_at_ms,
            });
        }
        Ok(messages)
    }

    pub fn load_prompt_configuration(&self) -> Result<PromptConfiguration, CoreError> {
        let connection = self.lock()?;
        let (
            system_prompt,
            character_name,
            character_definition,
            persona_name,
            persona_content,
            scenario,
            example_dialogue_json,
        ) = connection.query_row(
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
        )?;
        let example_dialogue = serde_json::from_str::<Vec<ExampleDialogueTurn>>(
            &example_dialogue_json,
        )
        .map_err(|error| CoreError::storage(format!("invalid example dialogue: {error}")))?;
        let mut statement = connection.prepare(
            "SELECT id, name, content, enabled, position
             FROM prompt_modules ORDER BY position ASC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            let order = row.get::<_, i64>(4)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? != 0,
                order,
            ))
        })?;
        let custom_modules = rows
            .map(|row| {
                let (id, name, content, enabled, order) = row?;
                let order = u32::try_from(order).map_err(|error| {
                    CoreError::storage(format!("invalid prompt module position: {error}"))
                })?;
                Ok(CustomPromptModule {
                    id,
                    name,
                    content,
                    enabled,
                    order,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        let character = (!character_name.is_empty() || !character_definition.is_empty()).then_some(
            CharacterPrompt {
                name: character_name,
                definition: character_definition,
            },
        );
        let persona =
            (!persona_name.is_empty() || !persona_content.is_empty()).then_some(PersonaPrompt {
                name: persona_name,
                content: persona_content,
            });
        Ok(PromptConfiguration {
            system_prompt,
            character,
            persona,
            scenario,
            example_dialogue,
            custom_modules,
        })
    }

    pub fn save_prompt_fields(&self, configuration: &PromptConfiguration) -> Result<(), CoreError> {
        let examples = serde_json::to_string(&configuration.example_dialogue)
            .map_err(|error| CoreError::storage(error.to_string()))?;
        self.lock()?.execute(
            "UPDATE prompt_configuration
             SET system_prompt = ?1,
                 character_name = ?2,
                 character_definition = ?3,
                 persona_name = ?4,
                 persona_content = ?5,
                 scenario = ?6,
                 example_dialogue_json = ?7
             WHERE id = 1",
            params![
                configuration.system_prompt,
                configuration
                    .character
                    .as_ref()
                    .map(|value| value.name.as_str())
                    .unwrap_or_default(),
                configuration
                    .character
                    .as_ref()
                    .map(|value| value.definition.as_str())
                    .unwrap_or_default(),
                configuration
                    .persona
                    .as_ref()
                    .map(|value| value.name.as_str())
                    .unwrap_or_default(),
                configuration
                    .persona
                    .as_ref()
                    .map(|value| value.content.as_str())
                    .unwrap_or_default(),
                configuration.scenario,
                examples,
            ],
        )?;
        Ok(())
    }

    pub fn add_custom_prompt(
        &self,
        name: &str,
        content: &str,
    ) -> Result<CustomPromptModule, CoreError> {
        let name = validate_prompt_module_name(name)?;
        let id = Uuid::new_v4().to_string();
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let position = transaction.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM prompt_modules",
            [],
            |row| row.get::<_, i64>(0),
        )?;
        transaction.execute(
            "INSERT INTO prompt_modules(id, name, content, enabled, position)
             VALUES (?1, ?2, ?3, 1, ?4)",
            params![id, name, content, position],
        )?;
        transaction.commit()?;
        Ok(CustomPromptModule {
            id,
            name: name.to_owned(),
            content: content.to_owned(),
            enabled: true,
            order: u32::try_from(position).map_err(|error| {
                CoreError::storage(format!("invalid prompt module position: {error}"))
            })?,
        })
    }

    pub fn update_custom_prompt(
        &self,
        id: &str,
        name: &str,
        content: &str,
        enabled: bool,
    ) -> Result<(), CoreError> {
        let name = validate_prompt_module_name(name)?;
        let changed = self.lock()?.execute(
            "UPDATE prompt_modules
             SET name = ?2, content = ?3, enabled = ?4
             WHERE id = ?1",
            params![id, name, content, i64::from(enabled)],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input("Prompt module does not exist."));
        }
        Ok(())
    }

    pub fn delete_custom_prompt(&self, id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        if transaction.execute("DELETE FROM prompt_modules WHERE id = ?1", [id])? == 0 {
            return Err(CoreError::invalid_input("Prompt module does not exist."));
        }
        renumber_prompt_modules(&transaction)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn reorder_custom_prompts(&self, ordered_ids: &[String]) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let current_ids = {
            let mut statement = transaction
                .prepare("SELECT id FROM prompt_modules ORDER BY position ASC, id ASC")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        let requested = ordered_ids.iter().collect::<HashSet<_>>();
        let current = current_ids.iter().collect::<HashSet<_>>();
        if ordered_ids.len() != current_ids.len()
            || requested.len() != ordered_ids.len()
            || requested != current
        {
            return Err(CoreError::invalid_input(
                "Prompt reorder must contain every module exactly once.",
            ));
        }
        for (position, id) in ordered_ids.iter().enumerate() {
            transaction.execute(
                "UPDATE prompt_modules SET position = ?2 WHERE id = ?1",
                params![id, -(i64::try_from(position).unwrap_or(i64::MAX)) - 1],
            )?;
        }
        for (position, id) in ordered_ids.iter().enumerate() {
            transaction.execute(
                "UPDATE prompt_modules SET position = ?2 WHERE id = ?1",
                params![
                    id,
                    i64::try_from(position).map_err(|error| {
                        CoreError::invalid_input(format!("too many prompt modules: {error}"))
                    })?
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn load_mcp_config(&self) -> Result<McpConfig, CoreError> {
        self.lock()?
            .query_row(
                "SELECT enabled, server_url FROM mcp_config WHERE id = 1",
                [],
                |row| {
                    Ok(McpConfig {
                        enabled: row.get::<_, i64>(0)? != 0,
                        server_url: row.get(1)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub(crate) fn save_mcp_config(&self, config: &McpConfig) -> Result<(), CoreError> {
        self.lock()?.execute(
            "UPDATE mcp_config SET enabled = ?1, server_url = ?2 WHERE id = 1",
            params![i64::from(config.enabled), config.server_url],
        )?;
        Ok(())
    }

    pub fn load_provider_continuations(
        &self,
        conversation_id: &str,
        provider: &str,
    ) -> Result<Vec<ProviderContinuation>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT pc.owner_message_id, pc.provider, pc.model, pc.schema_version, pc.payload
             FROM provider_continuations pc
             JOIN messages m ON m.id = pc.owner_message_id
             WHERE m.conversation_id = ?1 AND pc.provider = ?2
             ORDER BY m.position ASC",
        )?;
        let rows = statement.query_map(params![conversation_id, provider], |row| {
            Ok(ProviderContinuation {
                owner_message_id: row.get(0)?,
                provider: row.get(1)?,
                model: row.get(2)?,
                schema_version: row.get(3)?,
                payload: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn asset_store(&self) -> &AssetStore {
        &self.asset_store
    }

    pub fn root_dir(&self) -> &Path {
        self.asset_store.root_dir()
    }

    pub fn insert_asset(&self, asset: &Asset) -> Result<(), CoreError> {
        self.lock()?.execute(
            "INSERT OR IGNORE INTO assets(
               id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                asset.id,
                asset.mime_type,
                asset.byte_size as i64,
                asset.width as i64,
                asset.height as i64,
                asset.sha256,
                asset.relative_path,
                asset.original_file_name,
                asset.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn get_asset(&self, id: &str) -> Result<Option<Asset>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms
             FROM assets WHERE id = ?1",
        )?;
        let mut rows = statement.query_map([id], |row| {
            let byte_size: i64 = row.get(2)?;
            let width: i64 = row.get(3)?;
            let height: i64 = row.get(4)?;
            Ok(Asset {
                id: row.get(0)?,
                mime_type: row.get(1)?,
                byte_size: byte_size as u64,
                width: width as u32,
                height: height as u32,
                sha256: row.get(5)?,
                relative_path: row.get(6)?,
                original_file_name: row.get(7)?,
                created_at_ms: row.get(8)?,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn resolve_asset_file(&self, asset_id: &str) -> Result<std::path::PathBuf, CoreError> {
        use crate::provider::AssetResolver;
        self.resolve_asset(asset_id).map(|(_, path)| path)
    }
}

impl crate::provider::AssetResolver for Storage {
    fn resolve_asset(&self, asset_id: &str) -> Result<(Asset, std::path::PathBuf), CoreError> {
        let asset = self.get_asset(asset_id)?.ok_or_else(|| {
            CoreError::storage(format!("Asset not found in database: {asset_id}"))
        })?;
        let path = self.asset_store.resolve_path(&asset.relative_path)?;
        Ok((asset, path))
    }
}

impl Storage {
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

        let mut unreferenced_paths = Vec::new();
        for asset_id in asset_ids {
            let count: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM message_parts WHERE part_json LIKE '%' || ?1 || '%'",
                [&asset_id],
                |row| row.get(0),
            )?;
            if count == 0 {
                let relative_path: Option<String> = transaction
                    .query_row(
                        "SELECT relative_path FROM assets WHERE id = ?1",
                        [&asset_id],
                        |row| row.get(0),
                    )
                    .optional()?;
                transaction.execute("DELETE FROM assets WHERE id = ?1", [&asset_id])?;
                if let Some(path) = relative_path {
                    unreferenced_paths.push(path);
                }
            }
        }

        transaction.commit()?;

        for path in unreferenced_paths {
            let _ = self.asset_store.delete_file(&path);
        }

        Ok(())
    }

    pub fn start_generation(
        &self,
        conversation_id: &str,
        user_text: &str,
        attachments: &[Asset],
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let trimmed_text = user_text.trim();
        if trimmed_text.is_empty() && attachments.is_empty() {
            return Err(CoreError::invalid_input("Message cannot be empty."));
        }
        let now = now_ms()?;
        let generation_id = Uuid::new_v4().to_string();
        let user_message_id = Uuid::new_v4().to_string();
        let assistant_message_id = Uuid::new_v4().to_string();
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let exists = transaction
            .query_row(
                "SELECT 1 FROM conversations WHERE id = ?1",
                [conversation_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Err(CoreError::invalid_input("Conversation does not exist."));
        }
        for asset in attachments {
            transaction.execute(
                "INSERT OR IGNORE INTO assets(
                   id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    asset.id,
                    asset.mime_type,
                    asset.byte_size as i64,
                    asset.width as i64,
                    asset.height as i64,
                    asset.sha256,
                    asset.relative_path,
                    asset.original_file_name,
                    asset.created_at_ms,
                ],
            )?;
        }
        let next_position: i64 = transaction.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM messages WHERE conversation_id = ?1",
            [conversation_id],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT INTO messages(
               id, conversation_id, generation_id, role, status, position, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                user_message_id,
                conversation_id,
                generation_id,
                MessageRole::User.as_str(),
                MessageStatus::Complete.as_str(),
                next_position,
                now
            ],
        )?;
        let mut user_parts = Vec::new();
        if !trimmed_text.is_empty() {
            user_parts.push(MessagePart::Text {
                text: trimmed_text.to_owned(),
            });
        }
        for asset in attachments {
            user_parts.push(MessagePart::Image {
                attachment_id: asset.id.clone(),
                reference: asset.relative_path.clone(),
                mime_type: asset.mime_type.clone(),
                width: Some(asset.width),
                height: Some(asset.height),
            });
        }
        insert_parts(&transaction, &user_message_id, &user_parts)?;
        transaction.execute(
            "INSERT INTO messages(
               id, conversation_id, generation_id, role, status, position, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                assistant_message_id,
                conversation_id,
                generation_id,
                MessageRole::Assistant.as_str(),
                MessageStatus::Generating.as_str(),
                next_position + 1,
                now
            ],
        )?;
        transaction.execute(
            "INSERT INTO generations(
               id, conversation_id, user_message_id, assistant_message_id,
               provider, status, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                generation_id,
                conversation_id,
                user_message_id,
                assistant_message_id,
                provider,
                GenerationStatus::Generating.as_str(),
                now
            ],
        )?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(StartedGeneration {
            generation_id,
            assistant_message_id,
        })
    }

    pub fn finish_generation(
        &self,
        generation_id: &str,
        assistant_message_id: &str,
        status: GenerationStatus,
        parts: &[MessagePart],
        error: Option<&CoreError>,
    ) -> Result<(), CoreError> {
        self.finish_generation_with_continuation(
            generation_id,
            assistant_message_id,
            status,
            parts,
            error,
            None,
        )
    }

    pub fn finish_generation_with_continuation(
        &self,
        generation_id: &str,
        assistant_message_id: &str,
        status: GenerationStatus,
        parts: &[MessagePart],
        error: Option<&CoreError>,
        continuation: Option<&ProviderContinuation>,
    ) -> Result<(), CoreError> {
        let message_status = match status {
            GenerationStatus::Completed => MessageStatus::Complete,
            GenerationStatus::Cancelled => MessageStatus::Cancelled,
            GenerationStatus::Failed => MessageStatus::Failed,
            GenerationStatus::Interrupted => MessageStatus::Interrupted,
            GenerationStatus::Created | GenerationStatus::Generating => {
                return Err(CoreError::internal(
                    "finish_generation received a nonterminal status",
                ));
            }
        };
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM message_parts WHERE message_id = ?1",
            [assistant_message_id],
        )?;
        insert_parts(&transaction, assistant_message_id, parts)?;
        transaction.execute(
            "UPDATE messages SET status = ?2 WHERE id = ?1",
            params![assistant_message_id, message_status.as_str()],
        )?;
        transaction.execute(
            "DELETE FROM provider_continuations WHERE owner_message_id = ?1",
            [assistant_message_id],
        )?;
        if let Some(continuation) = continuation {
            if continuation.owner_message_id != assistant_message_id {
                return Err(CoreError::internal(
                    "provider continuation owner did not match assistant message",
                ));
            }
            transaction.execute(
                "INSERT INTO provider_continuations(
                   owner_message_id, provider, model, schema_version, payload
                 ) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    continuation.owner_message_id,
                    continuation.provider,
                    continuation.model,
                    continuation.schema_version,
                    continuation.payload
                ],
            )?;
        }
        transaction.execute(
            "UPDATE generations
             SET status = ?2,
                 error_kind = ?3,
                 error_user_message = ?4,
                 error_debug_context = ?5,
                 updated_at_ms = ?6
             WHERE id = ?1",
            params![
                generation_id,
                status.as_str(),
                error.map(|value| format!("{:?}", value.kind)),
                error.map(|value| value.user_message.as_str()),
                error.map(|value| value.debug_context.as_str()),
                now
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn create_tool_run(
        &self,
        generation_id: &str,
        call: &ToolCall,
    ) -> Result<ToolRun, CoreError> {
        let created_at_ms = now_ms()?;
        let run = ToolRun {
            id: Uuid::new_v4().to_string(),
            generation_id: generation_id.to_owned(),
            call_id: call.id.clone(),
            tool_name: call.name.clone(),
            arguments: call.arguments.clone(),
            status: ToolRunStatus::Requested,
            result: None,
            created_at_ms,
            completed_at_ms: None,
        };
        let arguments_json = serde_json::to_string(&run.arguments)
            .map_err(|error| CoreError::storage(error.to_string()))?;
        let connection = self.lock()?;
        let exists = connection
            .query_row(
                "SELECT 1 FROM generations WHERE id = ?1",
                [generation_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Err(CoreError::invalid_input("Generation does not exist."));
        }
        connection.execute(
            "INSERT INTO tool_runs(
               id, generation_id, call_id, tool_name, arguments_json,
               status, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                run.id,
                run.generation_id,
                run.call_id,
                run.tool_name,
                arguments_json,
                run.status.as_str(),
                run.created_at_ms
            ],
        )?;
        Ok(run)
    }

    pub fn mark_tool_run_running(&self, tool_run_id: &str) -> Result<(), CoreError> {
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE tool_runs SET status = 'running'
             WHERE id = ?1 AND status = 'requested'",
            [tool_run_id],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input(
                "Tool run does not exist or is not requested.",
            ));
        }
        Ok(())
    }

    pub fn finish_tool_run(
        &self,
        tool_run_id: &str,
        status: ToolRunStatus,
        result: Option<&ToolResult>,
    ) -> Result<(), CoreError> {
        if !status.is_terminal() {
            return Err(CoreError::internal(
                "finish_tool_run received a nonterminal status",
            ));
        }
        let result_json = result
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| CoreError::storage(error.to_string()))?;
        let completed_at_ms = now_ms()?;
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE tool_runs
             SET status = ?2, result_json = ?3, completed_at_ms = ?4
             WHERE id = ?1 AND status IN ('requested', 'running')",
            params![tool_run_id, status.as_str(), result_json, completed_at_ms],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input(
                "Tool run does not exist or is already terminal.",
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn load_tool_runs(&self, generation_id: &str) -> Result<Vec<ToolRun>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, generation_id, call_id, tool_name, arguments_json,
                    status, result_json, created_at_ms, completed_at_ms
             FROM tool_runs
             WHERE generation_id = ?1
             ORDER BY created_at_ms ASC, id ASC",
        )?;
        let rows = statement.query_map([generation_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, Option<i64>>(8)?,
            ))
        })?;
        let rows = rows.collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(
                |(
                    id,
                    generation_id,
                    call_id,
                    tool_name,
                    arguments_json,
                    status,
                    result_json,
                    created_at_ms,
                    completed_at_ms,
                )| {
                    let status = ToolRunStatus::parse(&status).ok_or_else(|| {
                        CoreError::storage(format!("unknown tool run status for {id}"))
                    })?;
                    let arguments = serde_json::from_str(&arguments_json)
                        .map_err(|error| CoreError::storage(error.to_string()))?;
                    let result = result_json
                        .map(|json| serde_json::from_str(&json))
                        .transpose()
                        .map_err(|error| CoreError::storage(error.to_string()))?;
                    Ok(ToolRun {
                        id,
                        generation_id,
                        call_id,
                        tool_name,
                        arguments,
                        status,
                        result,
                        created_at_ms,
                        completed_at_ms,
                    })
                },
            )
            .collect()
    }

    fn recover_interrupted_generations(&self) -> Result<(), CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let mut statement = transaction.prepare(
            "SELECT id, assistant_message_id
             FROM generations
             WHERE status IN ('created', 'generating')",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let interrupted = rows.collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        for (generation_id, assistant_message_id) in interrupted {
            let error = MessagePart::Error {
                kind: "interrupted".to_owned(),
                message: "Generation was interrupted when the app stopped.".to_owned(),
            };
            transaction.execute(
                "DELETE FROM message_parts WHERE message_id = ?1",
                [&assistant_message_id],
            )?;
            insert_parts(&transaction, &assistant_message_id, &[error])?;
            transaction.execute(
                "UPDATE messages SET status = 'interrupted' WHERE id = ?1",
                [&assistant_message_id],
            )?;
            transaction.execute(
                "UPDATE generations
                 SET status = 'interrupted',
                     error_kind = 'Interrupted',
                     error_user_message = 'Generation was interrupted.',
                     error_debug_context = 'nonterminal generation recovered on startup',
                     updated_at_ms = ?2
                 WHERE id = ?1",
                params![generation_id, now],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    fn recover_interrupted_tool_runs(&self) -> Result<(), CoreError> {
        let now = now_ms()?;
        self.lock()?.execute(
            "UPDATE tool_runs
             SET status = 'interrupted', completed_at_ms = ?1
             WHERE status IN ('requested', 'running')",
            [now],
        )?;
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, CoreError> {
        self.connection
            .lock()
            .map_err(|_| CoreError::internal("SQLite connection lock was poisoned"))
    }
}

fn load_parts(connection: &Connection, message_id: &str) -> Result<Vec<MessagePart>, CoreError> {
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

fn insert_parts(
    transaction: &Transaction<'_>,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    for (index, part) in parts.iter().enumerate() {
        let json =
            serde_json::to_string(part).map_err(|error| CoreError::storage(error.to_string()))?;
        transaction.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES (?1, ?2, ?3)",
            params![message_id, index as i64, json],
        )?;
    }
    Ok(())
}

fn validate_prompt_module_name(name: &str) -> Result<&str, CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid_input(
            "Prompt module name cannot be empty.",
        ));
    }
    Ok(name)
}

fn renumber_prompt_modules(transaction: &Transaction<'_>) -> Result<(), CoreError> {
    let ids = {
        let mut statement =
            transaction.prepare("SELECT id FROM prompt_modules ORDER BY position ASC, id ASC")?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?
    };
    for (position, id) in ids.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_modules SET position = ?2 WHERE id = ?1",
            params![id, -(i64::try_from(position).unwrap_or(i64::MAX)) - 1],
        )?;
    }
    for (position, id) in ids.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_modules SET position = ?2 WHERE id = ?1",
            params![
                id,
                i64::try_from(position).map_err(|error| {
                    CoreError::storage(format!("invalid prompt module position: {error}"))
                })?
            ],
        )?;
    }
    Ok(())
}

fn now_ms() -> Result<i64, CoreError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| CoreError::internal(error.to_string()))?;
    i64::try_from(duration.as_millis())
        .map_err(|error| CoreError::internal(format!("timestamp overflow: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_survive_reopen_and_keep_order() {
        let directory = tempfile::tempdir().unwrap();
        let conversation_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            let conversation = storage.create_conversation("Test").unwrap();
            conversation_id = conversation.id;
            let started = storage
                .start_generation(&conversation_id, "hello", &[], "mock")
                .unwrap();
            storage
                .finish_generation(
                    &started.generation_id,
                    &started.assistant_message_id,
                    GenerationStatus::Completed,
                    &[MessagePart::Text {
                        text: "world".to_owned(),
                    }],
                    None,
                )
                .unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, MessageRole::User);
        assert_eq!(messages[1].role, MessageRole::Assistant);
        assert_eq!(
            messages[1].parts,
            vec![MessagePart::Text {
                text: "world".to_owned()
            }]
        );
    }

    #[test]
    fn reopening_marks_nonterminal_generation_interrupted() {
        let directory = tempfile::tempdir().unwrap();
        let conversation_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            let conversation = storage.create_conversation("Test").unwrap();
            conversation_id = conversation.id;
            storage
                .start_generation(&conversation_id, "hello", &[], "mock")
                .unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Interrupted);
        assert!(matches!(messages[1].parts[0], MessagePart::Error { .. }));
    }

    #[test]
    fn provider_continuation_is_committed_with_completed_message() {
        let directory = tempfile::tempdir().unwrap();
        let conversation_id;
        let assistant_message_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            conversation_id = storage.create_conversation("Test").unwrap().id;
            let started = storage
                .start_generation(&conversation_id, "hello", &[], "gemini_interactions")
                .unwrap();
            assistant_message_id = started.assistant_message_id.clone();
            let continuation = ProviderContinuation {
                owner_message_id: started.assistant_message_id.clone(),
                provider: "gemini_interactions".to_owned(),
                model: "gemini-test".to_owned(),
                schema_version: 1,
                payload: "{\"steps\":[]}".to_owned(),
            };
            storage
                .finish_generation_with_continuation(
                    &started.generation_id,
                    &started.assistant_message_id,
                    GenerationStatus::Completed,
                    &[MessagePart::Text {
                        text: "world".to_owned(),
                    }],
                    None,
                    Some(&continuation),
                )
                .unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        let continuations = reopened
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap();
        assert_eq!(continuations.len(), 1);
        assert_eq!(continuations[0].owner_message_id, assistant_message_id);
        assert_eq!(continuations[0].schema_version, 1);
    }

    #[test]
    fn tool_run_lifecycle_survives_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let generation_id;
        let tool_run_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            let conversation_id = storage.create_conversation("Test").unwrap().id;
            let started = storage
                .start_generation(&conversation_id, "hello", &[], "mock")
                .unwrap();
            generation_id = started.generation_id;
            let call = ToolCall {
                id: "call-1".to_owned(),
                name: "echo".to_owned(),
                arguments: json!({"text": "hello"}),
            };
            let run = storage.create_tool_run(&generation_id, &call).unwrap();
            tool_run_id = run.id.clone();
            storage.mark_tool_run_running(&run.id).unwrap();
            storage
                .finish_tool_run(
                    &run.id,
                    ToolRunStatus::Completed,
                    Some(&ToolResult::Success {
                        output: json!({"text": "hello"}),
                    }),
                )
                .unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        let runs = reopened.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, tool_run_id);
        assert_eq!(runs[0].status, ToolRunStatus::Completed);
        assert_eq!(
            runs[0].result,
            Some(ToolResult::Success {
                output: json!({"text": "hello"})
            })
        );
        assert!(runs[0].completed_at_ms.is_some());
    }

    #[test]
    fn reopening_marks_requested_and_running_tool_runs_interrupted() {
        let directory = tempfile::tempdir().unwrap();
        let generation_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            let conversation_id = storage.create_conversation("Test").unwrap().id;
            let started = storage
                .start_generation(&conversation_id, "hello", &[], "mock")
                .unwrap();
            generation_id = started.generation_id;
            let requested = ToolCall {
                id: "call-requested".to_owned(),
                name: "echo".to_owned(),
                arguments: json!({"text": "requested"}),
            };
            let running = ToolCall {
                id: "call-running".to_owned(),
                name: "echo".to_owned(),
                arguments: json!({"text": "running"}),
            };
            storage.create_tool_run(&generation_id, &requested).unwrap();
            let running = storage.create_tool_run(&generation_id, &running).unwrap();
            storage.mark_tool_run_running(&running.id).unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        let runs = reopened.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 2);
        assert!(runs.iter().all(|run| {
            run.status == ToolRunStatus::Interrupted && run.completed_at_ms.is_some()
        }));
        assert!(runs.iter().all(|run| run.result.is_none()));
    }

    #[test]
    fn mcp_config_survives_reopen_without_transport_state() {
        let directory = tempfile::tempdir().unwrap();
        {
            let storage = Storage::open(directory.path()).unwrap();
            assert_eq!(storage.load_mcp_config().unwrap(), McpConfig::default());
            storage
                .save_mcp_config(&McpConfig {
                    enabled: true,
                    server_url: "http://10.0.2.2:8000/mcp".to_owned(),
                })
                .unwrap();
        }
        let reopened = Storage::open(directory.path()).unwrap();
        assert_eq!(
            reopened.load_mcp_config().unwrap(),
            McpConfig {
                enabled: true,
                server_url: "http://10.0.2.2:8000/mcp".to_owned(),
            }
        );
    }

    #[test]
    fn prompt_configuration_and_module_order_survive_restart() {
        let directory = tempfile::tempdir().unwrap();
        let (a_id, b_id, c_id);
        {
            let storage = Storage::open(directory.path()).unwrap();
            let mut configuration = storage.load_prompt_configuration().unwrap();
            assert_eq!(configuration.system_prompt, "You are a helpful assistant.");
            configuration.system_prompt = "系统 👋".to_owned();
            configuration.character = Some(CharacterPrompt {
                name: "角色".to_owned(),
                definition: "第一行\n第二行".to_owned(),
            });
            configuration.persona = Some(PersonaPrompt {
                name: "ユーザー".to_owned(),
                content: "persona content".to_owned(),
            });
            configuration.scenario = "场景".to_owned();
            configuration.example_dialogue = vec![
                ExampleDialogueTurn {
                    role: crate::prompt::ExampleDialogueRole::User,
                    content: "例子 A".to_owned(),
                },
                ExampleDialogueTurn {
                    role: crate::prompt::ExampleDialogueRole::Assistant,
                    content: "Example B".to_owned(),
                },
            ];
            storage.save_prompt_fields(&configuration).unwrap();

            let a = storage.add_custom_prompt("A", "alpha").unwrap();
            let b = storage.add_custom_prompt("B", "beta").unwrap();
            let c = storage.add_custom_prompt("C", "gamma").unwrap();
            (a_id, b_id, c_id) = (a.id, b.id, c.id);
            storage
                .reorder_custom_prompts(&[c_id.clone(), a_id.clone(), b_id.clone()])
                .unwrap();
            storage
                .update_custom_prompt(&b_id, "B", "beta", false)
                .unwrap();
        }

        let reopened = Storage::open(directory.path()).unwrap();
        let configuration = reopened.load_prompt_configuration().unwrap();
        assert_eq!(configuration.system_prompt, "系统 👋");
        assert_eq!(
            configuration.character.unwrap().definition,
            "第一行\n第二行"
        );
        assert_eq!(configuration.persona.unwrap().name, "ユーザー");
        assert_eq!(configuration.example_dialogue.len(), 2);
        assert_eq!(
            configuration
                .custom_modules
                .iter()
                .map(|module| (module.id.as_str(), module.order, module.enabled))
                .collect::<Vec<_>>(),
            vec![
                (c_id.as_str(), 0, true),
                (a_id.as_str(), 1, true),
                (b_id.as_str(), 2, false),
            ]
        );

        reopened.delete_custom_prompt(&a_id).unwrap();
        let after_delete = reopened.load_prompt_configuration().unwrap();
        assert_eq!(
            after_delete
                .custom_modules
                .iter()
                .map(|module| (module.id.as_str(), module.order))
                .collect::<Vec<_>>(),
            vec![(c_id.as_str(), 0), (b_id.as_str(), 1)]
        );
    }

    #[test]
    fn example_dialogue_does_not_create_conversation_messages() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation = storage.create_conversation("Conversation").unwrap();
        let mut configuration = storage.load_prompt_configuration().unwrap();
        configuration.example_dialogue = vec![
            ExampleDialogueTurn {
                role: crate::prompt::ExampleDialogueRole::User,
                content: "Example user".to_owned(),
            },
            ExampleDialogueTurn {
                role: crate::prompt::ExampleDialogueRole::Assistant,
                content: "Example assistant".to_owned(),
            },
        ];

        storage.save_prompt_fields(&configuration).unwrap();

        assert!(storage.load_messages(&conversation.id).unwrap().is_empty());
    }

    #[test]
    fn prompt_reorder_rejects_partial_or_duplicate_identity_lists() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let a = storage.add_custom_prompt("A", "alpha").unwrap();
        let b = storage.add_custom_prompt("B", "beta").unwrap();

        assert!(
            storage
                .reorder_custom_prompts(std::slice::from_ref(&a.id))
                .is_err()
        );
        assert!(
            storage
                .reorder_custom_prompts(&[a.id.clone(), a.id.clone()])
                .is_err()
        );
        assert_eq!(
            storage
                .load_prompt_configuration()
                .unwrap()
                .custom_modules
                .iter()
                .map(|module| module.id.as_str())
                .collect::<Vec<_>>(),
            vec![a.id.as_str(), b.id.as_str()]
        );
    }

    #[test]
    fn asset_and_images_persist_and_restore_after_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let src_dir = tempfile::tempdir().unwrap();
        let png_bytes = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27,
            0x0A, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let src_path = src_dir.path().join("photo.png");
        fs::write(&src_path, png_bytes).unwrap();

        let storage = Storage::open(directory.path()).unwrap();
        let asset = storage
            .asset_store()
            .import_file(&src_path, Some("photo.png".to_owned()))
            .unwrap();

        let conversation = storage.create_conversation("Chat with Image").unwrap();
        let started = storage
            .start_generation(
                &conversation.id,
                "What is this?",
                std::slice::from_ref(&asset),
                "mock",
            )
            .unwrap();
        storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "It is a 1x1 PNG".to_owned(),
                }],
                None,
            )
            .unwrap();

        // Close storage and reopen
        drop(storage);
        let reopened = Storage::open(directory.path()).unwrap();

        // Verify message was loaded with Image part
        let messages = reopened.load_messages(&conversation.id).unwrap();
        assert_eq!(messages.len(), 2);
        let user_msg = &messages[0];
        assert_eq!(user_msg.parts.len(), 2);
        match &user_msg.parts[0] {
            MessagePart::Text { text } => assert_eq!(text, "What is this?"),
            other => panic!("expected text part, got {:?}", other),
        }
        match &user_msg.parts[1] {
            MessagePart::Image {
                attachment_id,
                reference,
                mime_type,
                width,
                height,
            } => {
                assert_eq!(attachment_id, &asset.id);
                assert_eq!(reference, &asset.relative_path);
                assert_eq!(mime_type, "image/png");
                assert_eq!(*width, Some(1));
                assert_eq!(*height, Some(1));
            }
            other => panic!("expected image part, got {:?}", other),
        }

        // Verify asset metadata query
        let fetched = reopened.get_asset(&asset.id).unwrap().unwrap();
        assert_eq!(fetched.id, asset.id);
        assert_eq!(fetched.mime_type, "image/png");
        assert_eq!(fetched.byte_size, asset.byte_size);
        assert_eq!(fetched.width, 1);
        assert_eq!(fetched.height, 1);

        // Verify file resolution on disk
        let resolved = reopened.resolve_asset_file(&asset.id).unwrap();
        assert!(resolved.exists());
        assert_eq!(fs::read(&resolved).unwrap(), png_bytes);
    }

    #[test]
    fn delete_conversation_cleans_up_orphaned_asset_file_and_row() {
        let directory = tempfile::tempdir().unwrap();
        let src_dir = tempfile::tempdir().unwrap();
        let png_bytes = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27,
            0x0A, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let src1 = src_dir.path().join("img1.png");
        let src2 = src_dir.path().join("img2.png");
        fs::write(&src1, png_bytes).unwrap();
        fs::write(&src2, png_bytes).unwrap();

        let storage = Storage::open(directory.path()).unwrap();
        let asset1 = storage.asset_store().import_file(&src1, None).unwrap();
        let asset2 = storage.asset_store().import_file(&src2, None).unwrap();

        let conv1 = storage.create_conversation("Conv 1").unwrap();
        let conv2 = storage.create_conversation("Conv 2").unwrap();

        // Conv 1 has asset 1 and asset 2
        storage
            .start_generation(&conv1.id, "q1", &[asset1.clone(), asset2.clone()], "mock")
            .unwrap();

        // Conv 2 also has asset 2
        storage
            .start_generation(&conv2.id, "q2", std::slice::from_ref(&asset2), "mock")
            .unwrap();

        let path1 = storage.resolve_asset_file(&asset1.id).unwrap();
        let path2 = storage.resolve_asset_file(&asset2.id).unwrap();
        assert!(path1.exists());
        assert!(path2.exists());

        // Delete Conv 1: asset 1 is unreferenced and should be deleted; asset 2 is still referenced by Conv 2!
        storage.delete_conversation(&conv1.id).unwrap();

        assert!(!path1.exists(), "asset1 file must be deleted");
        assert!(
            storage.get_asset(&asset1.id).unwrap().is_none(),
            "asset1 row must be deleted"
        );

        assert!(
            path2.exists(),
            "asset2 file must remain because conv2 references it"
        );
        assert!(
            storage.get_asset(&asset2.id).unwrap().is_some(),
            "asset2 row must remain"
        );

        // Now delete Conv 2: asset 2 should be deleted
        storage.delete_conversation(&conv2.id).unwrap();
        assert!(!path2.exists(), "asset2 file must now be deleted");
        assert!(
            storage.get_asset(&asset2.id).unwrap().is_none(),
            "asset2 row must now be deleted"
        );
    }
}
