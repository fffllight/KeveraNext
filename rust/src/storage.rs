use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::{
    domain::{Conversation, GenerationStatus, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    mcp::McpConfig,
    provider::ProviderContinuation,
    tool::{ToolCall, ToolResult, ToolRun, ToolRunStatus},
};

pub struct StartedGeneration {
    pub generation_id: String,
    pub assistant_message_id: String,
}

pub struct Storage {
    connection: Mutex<Connection>,
}

impl Storage {
    pub fn open(data_directory: impl AsRef<Path>) -> Result<Self, CoreError> {
        fs::create_dir_all(data_directory.as_ref())?;
        let connection = Connection::open(data_directory.as_ref().join("kevera.sqlite3"))?;
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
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
             INSERT OR IGNORE INTO mcp_config(id, enabled, server_url)
             VALUES (1, 0, '');",
        )?;

        let storage = Self {
            connection: Mutex::new(connection),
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

    pub fn start_generation(
        &self,
        conversation_id: &str,
        user_text: &str,
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let user_text = user_text.trim();
        if user_text.is_empty() {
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
        insert_parts(
            &transaction,
            &user_message_id,
            &[MessagePart::Text {
                text: user_text.to_owned(),
            }],
        )?;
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
                .start_generation(&conversation_id, "hello", "mock")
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
                .start_generation(&conversation_id, "hello", "mock")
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
                .start_generation(&conversation_id, "hello", "gemini_interactions")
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
                .start_generation(&conversation_id, "hello", "mock")
                .unwrap();
            generation_id = started.generation_id;
            let call = ToolCall {
                id: "call-1".to_owned(),
                name: "echo".to_owned(),
                arguments: json!({"text": "hello"}),
            };
            let run = storage.create_tool_run(&generation_id, &call).unwrap();
            assert_eq!(run.status, ToolRunStatus::Requested);
            tool_run_id = run.id;
            storage.mark_tool_run_running(&tool_run_id).unwrap();
            storage
                .finish_tool_run(
                    &tool_run_id,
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
                .start_generation(&conversation_id, "hello", "mock")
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
}
