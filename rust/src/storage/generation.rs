use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{
    Storage,
    message::{insert_parts, reindex_message_attachments},
    now_ms,
};
use crate::{
    asset::Asset,
    domain::{GenerationStatus, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    provider::ProviderContinuation,
    tool::{ToolAttachment, ToolCall, ToolResult, ToolRun, ToolRunStatus},
};

#[derive(Debug)]
pub struct StartedGeneration {
    pub generation_id: String,
    pub assistant_message_id: String,
    pub user_message_id: Option<String>,
    pub preserved_prior_variant: bool,
}

/// Phase 17 headless generation handle: impersonate drafts own a generation
/// row but no message rows.
#[derive(Debug)]
pub struct StartedImpersonate {
    pub generation_id: String,
}

struct ToolAttachmentPersistenceGuard<'a> {
    storage: &'a Storage,
    attachments: Vec<ToolAttachment>,
    persisted: bool,
}

impl<'a> ToolAttachmentPersistenceGuard<'a> {
    fn new(storage: &'a Storage, parts: &[MessagePart]) -> Self {
        let attachments = parts
            .iter()
            .filter_map(|part| match part {
                MessagePart::ToolResult {
                    result: ToolResult::Success { attachments, .. },
                    ..
                } => Some(attachments.as_slice()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        Self {
            storage,
            attachments,
            persisted: false,
        }
    }

    fn persist(mut self) {
        self.persisted = true;
    }
}

impl Drop for ToolAttachmentPersistenceGuard<'_> {
    fn drop(&mut self) {
        if self.persisted || self.attachments.is_empty() {
            return;
        }
        if let Err(error) = self
            .storage
            .delete_unpersisted_tool_attachments(&self.attachments)
        {
            tracing::warn!(
                attachment_count = self.attachments.len(),
                ?error,
                "failed to remove unpersisted tool attachments"
            );
        }
    }
}

impl Storage {
    pub(crate) fn load_provider_continuations(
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
               AND (m.variant_group_id IS NULL OR m.variant_active = 1)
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

    pub(crate) fn start_triggered_generation(
        &self,
        conversation_id: &str,
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let now = now_ms()?;
        let generation_id = Uuid::new_v4().to_string();
        let assistant_message_id = Uuid::new_v4().to_string();
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        if transaction
            .query_row(
                "SELECT 1 FROM conversations WHERE id = ?1",
                [conversation_id],
                |_| Ok(()),
            )
            .optional()?
            .is_none()
        {
            return Err(CoreError::invalid_input("Conversation does not exist."));
        }
        let user_message_id: Option<String> = None;
        let position: i64 = transaction.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM messages WHERE conversation_id = ?1",
            [conversation_id],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT INTO messages(id, conversation_id, generation_id, role, status, position, created_at_ms)
             VALUES (?1, ?2, ?3, 'assistant', 'generating', ?4, ?5)",
            params![assistant_message_id, conversation_id, generation_id, position, now])?;
        transaction.execute(
            "INSERT INTO generations(id, conversation_id, user_message_id, assistant_message_id,
                kind, provider, status, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, 'trigger', ?5, 'generating', ?6, ?6)",
            params![
                generation_id,
                conversation_id,
                user_message_id,
                assistant_message_id,
                provider,
                now
            ],
        )?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(StartedGeneration {
            generation_id,
            assistant_message_id,
            user_message_id,
            preserved_prior_variant: false,
        })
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
                   id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms, origin
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'upload')",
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
        reindex_message_attachments(&transaction, &user_message_id, conversation_id, &user_parts)?;
        super::search::index_user_message_parts(
            &transaction,
            conversation_id,
            &user_message_id,
            &user_parts,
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
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(StartedGeneration {
            generation_id,
            assistant_message_id,
            user_message_id: Some(user_message_id),
            preserved_prior_variant: false,
        })
    }

    /// Phase 17 continue: attaches a `continue` generation to an existing
    /// complete assistant message (the visible conversation tail). No message
    /// rows are created or mutated — the continuation text is appended to the
    /// target's parts when the generation completes, and failures roll back to
    /// the untouched original.
    pub fn prepare_continue_assistant_stage_a(
        &self,
        conversation_id: &str,
        assistant_message_id: &str,
        provider: &str,
    ) -> Result<StartedGeneration, CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;

        let (role, status, position): (String, String, i64) = transaction
            .query_row(
                "SELECT role, status, position FROM messages
                 WHERE id = ?1 AND conversation_id = ?2",
                params![assistant_message_id, conversation_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::invalid_input("Assistant message does not exist."))?;

        if role != MessageRole::Assistant.as_str() {
            return Err(CoreError::invalid_input(
                "Only assistant messages can be continued.",
            ));
        }
        if status != MessageStatus::Complete.as_str() {
            return Err(CoreError::invalid_input(
                "Only complete messages can be continued.",
            ));
        }
        let visible_tail: i64 = transaction.query_row(
            "SELECT MAX(position) FROM messages
             WHERE conversation_id = ?1
               AND (variant_group_id IS NULL OR variant_active = 1)",
            [conversation_id],
            |row| row.get(0),
        )?;
        if position != visible_tail {
            return Err(CoreError::invalid_input(
                "Continue is only available for the last reply.",
            ));
        }

        let generation_id = Uuid::new_v4().to_string();
        transaction.execute(
            "INSERT INTO generations(
               id, conversation_id, user_message_id, assistant_message_id, kind,
               provider, status, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, NULL, ?3, 'continue', ?4, ?5, ?6, ?6)",
            params![
                generation_id,
                conversation_id,
                assistant_message_id,
                provider,
                GenerationStatus::Generating.as_str(),
                now
            ],
        )?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(StartedGeneration {
            generation_id,
            assistant_message_id: assistant_message_id.to_owned(),
            user_message_id: None,
            preserved_prior_variant: false,
        })
    }

    /// Phase 17 impersonate: creates a headless generation (no message rows).
    /// The produced text is a composer draft on the Flutter side and is never
    /// persisted as a message.
    pub fn prepare_impersonate_stage_a(
        &self,
        conversation_id: &str,
        provider: &str,
    ) -> Result<StartedImpersonate, CoreError> {
        let now = now_ms()?;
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

        let generation_id = Uuid::new_v4().to_string();
        transaction.execute(
            "INSERT INTO generations(
               id, conversation_id, user_message_id, assistant_message_id, kind,
               provider, status, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, NULL, NULL, 'impersonate', ?3, ?4, ?5, ?5)",
            params![
                generation_id,
                conversation_id,
                provider,
                GenerationStatus::Generating.as_str(),
                now
            ],
        )?;
        transaction.execute(
            "UPDATE conversations SET updated_at_ms = ?2, last_activity_at_ms = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        transaction.commit()?;
        Ok(StartedImpersonate { generation_id })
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
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish_generation_with_continuation(
        &self,
        generation_id: &str,
        assistant_message_id: &str,
        status: GenerationStatus,
        parts: &[MessagePart],
        error: Option<&CoreError>,
        continuation: Option<&ProviderContinuation>,
        scene_state_commit: Option<(&crate::scene_state::SceneState, Option<&str>)>,
    ) -> Result<(), CoreError> {
        if status == GenerationStatus::Created || status == GenerationStatus::Generating {
            return Err(CoreError::internal(
                "finish_generation received a nonterminal status",
            ));
        }
        let attachment_guard = ToolAttachmentPersistenceGuard::new(self, parts);
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        // Real flows always finish an existing generation row; the tolerant
        // default keeps test-injection (and legacy) paths on the message
        // semantics of normal generations.
        let kind: String = transaction
            .query_row(
                "SELECT COALESCE(kind, 'normal') FROM generations WHERE id = ?1",
                [generation_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "normal".to_owned());
        let persists_parts = !matches!(kind.as_str(), "impersonate" | "tavern")
            && (kind != "continue" || status == GenerationStatus::Completed);

        match kind.as_str() {
            "impersonate" | "tavern" => {
                // Draft-only generation: no message row exists, so terminal
                // state is recorded on the generation row alone.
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
                        error.map(|value| value.code.as_str()),
                        error.map(|value| value.debug_context.as_str()),
                        now
                    ],
                )?;
            }
            "continue" => {
                // The target message stays complete. Cancellation retains
                // streamed text; failure and interruption roll back.
                if matches!(
                    status,
                    GenerationStatus::Completed | GenerationStatus::Cancelled
                ) {
                    let conversation_id: String = transaction.query_row(
                        "SELECT conversation_id FROM messages WHERE id = ?1",
                        [assistant_message_id],
                        |row| row.get(0),
                    )?;
                    if status == GenerationStatus::Cancelled {
                        let text_parts: Vec<_> = parts
                            .iter()
                            .filter(|part| matches!(part, MessagePart::Text { text } if !text.is_empty()))
                            .cloned()
                            .collect();
                        append_parts(&transaction, assistant_message_id, &text_parts)?;
                        if !text_parts.is_empty() {
                            write_provider_continuation(&transaction, assistant_message_id, None)?;
                        }
                    } else {
                        append_parts(&transaction, assistant_message_id, parts)?;
                    }
                    transaction.execute(
                        "UPDATE messages SET status = ?2 WHERE id = ?1",
                        params![assistant_message_id, MessageStatus::Complete.as_str()],
                    )?;
                    let all_parts = super::message::load_parts(&transaction, assistant_message_id)?;
                    reindex_message_attachments(
                        &transaction,
                        assistant_message_id,
                        &conversation_id,
                        &all_parts,
                    )?;
                    super::search::index_completed_assistant_message_parts(
                        &transaction,
                        &conversation_id,
                        assistant_message_id,
                        &all_parts,
                    )?;
                    if status == GenerationStatus::Completed {
                        write_provider_continuation(
                            &transaction,
                            assistant_message_id,
                            continuation,
                        )?;
                        if let Some((scene_state, parent_snap_id)) = scene_state_commit {
                            super::scene_state::save_scene_snapshot_in_tx(
                                &transaction,
                                &conversation_id,
                                parent_snap_id,
                                assistant_message_id,
                                scene_state,
                                now,
                            )?;
                        }
                    }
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
                        error.map(|value| value.code.as_str()),
                        error.map(|value| value.debug_context.as_str()),
                        now
                    ],
                )?;
            }
            _ => {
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
                let conversation_id: String = transaction.query_row(
                    "SELECT conversation_id FROM messages WHERE id = ?1",
                    [assistant_message_id],
                    |row| row.get(0),
                )?;
                transaction.execute(
                    "DELETE FROM message_parts WHERE message_id = ?1",
                    [assistant_message_id],
                )?;
                insert_parts(&transaction, assistant_message_id, parts)?;
                reindex_message_attachments(
                    &transaction,
                    assistant_message_id,
                    &conversation_id,
                    parts,
                )?;
                transaction.execute(
                    "UPDATE messages SET status = ?2 WHERE id = ?1",
                    params![assistant_message_id, message_status.as_str()],
                )?;
                if status == GenerationStatus::Completed {
                    super::search::index_completed_assistant_message_parts(
                        &transaction,
                        &conversation_id,
                        assistant_message_id,
                        parts,
                    )?;
                    if let Some((scene_state, parent_snap_id)) = scene_state_commit {
                        super::scene_state::save_scene_snapshot_in_tx(
                            &transaction,
                            &conversation_id,
                            parent_snap_id,
                            assistant_message_id,
                            scene_state,
                            now,
                        )?;
                    }
                } else {
                    super::search::delete_message_search_doc(&transaction, assistant_message_id)?;
                }
                write_provider_continuation(&transaction, assistant_message_id, continuation)?;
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
                        error.map(|value| value.code.as_str()),
                        error.map(|value| value.debug_context.as_str()),
                        now
                    ],
                )?;
            }
        }

        #[cfg(test)]
        if self
            .fail_terminal_write
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(CoreError::storage("Injected terminal persistence failure."));
        }

        transaction.commit()?;

        if persists_parts {
            attachment_guard.persist();
        }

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

    pub(super) fn recover_interrupted_generations(&self) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        recover_nonterminal_generations_in(
            &mut connection,
            STARTUP_PART_MESSAGE,
            STARTUP_USER_MESSAGE,
            STARTUP_DEBUG_CONTEXT,
        )
    }

    pub(super) fn recover_interrupted_tool_runs(&self) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        recover_nonterminal_tool_runs_in(&mut connection)
    }
}

const STARTUP_PART_MESSAGE: &str = "generation_interrupted";
const STARTUP_USER_MESSAGE: &str = "generation_interrupted";
const STARTUP_DEBUG_CONTEXT: &str = "nonterminal generation recovered on startup";

/// Appends parts after any existing ones instead of replacing them (used by
/// Phase 17 continue generations whose target message keeps its original
/// text).
fn append_parts(
    transaction: &Transaction<'_>,
    message_id: &str,
    parts: &[MessagePart],
) -> Result<(), CoreError> {
    let base: i64 = transaction.query_row(
        "SELECT COALESCE(MAX(part_index), -1) + 1 FROM message_parts WHERE message_id = ?1",
        [message_id],
        |row| row.get(0),
    )?;
    for (offset, part) in parts.iter().enumerate() {
        let json =
            serde_json::to_string(part).map_err(|error| CoreError::storage(error.to_string()))?;
        transaction.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES (?1, ?2, ?3)",
            params![message_id, base + offset as i64, json],
        )?;
    }
    Ok(())
}

fn write_provider_continuation(
    transaction: &Transaction<'_>,
    assistant_message_id: &str,
    continuation: Option<&ProviderContinuation>,
) -> Result<(), CoreError> {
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
    Ok(())
}

/// Marks every nonterminal generation (and its assistant message) as
/// interrupted so the database can never stay busy forever.
///
/// Shared by `Storage::open` startup recovery and backup restore validation;
/// the two paths must not drift apart again.
///
/// Phase 17 kind awareness: `continue` generations must not clobber the
/// original text of their (already complete) target message, and `impersonate`
/// generations own no message row at all — both are terminal-marked without
/// message mutation.
pub(crate) fn recover_nonterminal_generations_in(
    connection: &mut Connection,
    part_message: &str,
    user_message: &str,
    debug_context: &str,
) -> Result<(), CoreError> {
    let now = now_ms()?;
    let transaction = connection.transaction()?;
    let interrupted: Vec<(String, Option<String>, String)> = {
        let mut statement = transaction.prepare(
            "SELECT id, assistant_message_id, COALESCE(kind, 'normal')
             FROM generations
             WHERE status IN ('created', 'generating')",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (generation_id, assistant_message_id, kind) in interrupted {
        if !matches!(kind.as_str(), "continue" | "impersonate" | "tavern") {
            let assistant_message_id = assistant_message_id.ok_or_else(|| {
                CoreError::storage(format!(
                    "{kind} generation {generation_id} is missing its assistant message"
                ))
            })?;
            let error = MessagePart::Error {
                kind: "interrupted".to_owned(),
                message: part_message.to_owned(),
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
        }
        transaction.execute(
            "UPDATE generations
             SET status = ?5,
                 error_kind = 'Interrupted',
                 error_user_message = ?3,
                 error_debug_context = ?4,
                 updated_at_ms = ?2
             WHERE id = ?1",
            params![
                generation_id,
                now,
                user_message,
                debug_context,
                GenerationStatus::Interrupted.as_str()
            ],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

/// Marks every nonterminal tool run as interrupted.
///
/// Shared by `Storage::open` startup recovery and backup restore validation.
pub(crate) fn recover_nonterminal_tool_runs_in(
    connection: &mut Connection,
) -> Result<(), CoreError> {
    let now = now_ms()?;
    connection.execute(
        "UPDATE tool_runs
         SET status = 'interrupted', completed_at_ms = ?1
         WHERE status IN ('requested', 'running')",
        [now],
    )?;
    Ok(())
}
