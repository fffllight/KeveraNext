use std::sync::Arc;

use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;

use super::{EventSink, core_tool_error};
use crate::{
    api::{GenerationEvent, ToolStateView},
    domain::{GenerationStatus, MessagePart},
    error::CoreError,
    provider::{
        CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole,
        NewProviderContinuation, Provider, ProviderContinuation, ProviderEvent, TokenUsage,
    },
    storage::Storage,
    tool::{ToolExecution, ToolResult, ToolRunStatus, ToolRuntime},
};

pub(super) const MAX_TOOL_ITERATIONS: usize = 8;

pub(super) struct SessionContext {
    pub(super) generation_id: String,
    pub(super) conversation_id: String,
    pub(super) assistant_message_id: String,
    pub(super) provider_name: String,
    pub(super) provider_model: String,
    pub(super) base_scene_state: crate::scene_state::SceneState,
    pub(super) parent_snapshot_id: Option<String>,
    pub(super) allowed_character_ids: Vec<String>,
    pub(super) scene_state_tool: Option<Arc<crate::scene_state::UpdateSceneStateTool>>,
    pub(super) scene_state_enabled: bool,
    pub(super) prompt_budget: Option<crate::prompt::budget::PromptBudgetSpec>,
    /// Present for operations whose assembled prompt must pass through the
    /// Web `generate_after_data`/prompt listeners before the provider request.
    pub(super) prompt_hook: Option<super::tavern::TavernPromptHook>,
}

#[derive(Debug)]
pub(super) enum SessionExit {
    TerminalPersisted,
    TerminalPersistenceFailed(CoreError),
}

pub(super) async fn run_session(
    storage: Arc<Storage>,
    mut request: CanonicalGenerationRequest,
    provider: Arc<dyn Provider>,
    tool_runtime: Arc<ToolRuntime>,
    context: SessionContext,
    cancellation: CancellationToken,
    sink: Arc<dyn EventSink>,
) -> SessionExit {
    let SessionContext {
        generation_id,
        conversation_id,
        assistant_message_id,
        provider_name,
        provider_model,
        base_scene_state,
        parent_snapshot_id,
        allowed_character_ids,
        scene_state_tool,
        scene_state_enabled,
        prompt_budget,
        prompt_hook,
    } = context;
    if let Some(hook) = prompt_hook {
        // The Web hook owns real macro-like expansion; a rejected or failing
        // callback terminates the session before any provider work.
        let settings = super::tavern::PromptSettings {
            model: provider_model.clone(),
            sampling: request.sampling.clone().unwrap_or_default(),
            tools: request.tool_definitions.clone(),
        };
        let (messages, sampling, tools) = match hook
            .hooks
            .request(
                &conversation_id,
                &generation_id,
                request.messages,
                &settings,
                &cancellation,
                hook.sink.as_ref(),
            )
            .await
        {
            Ok(result) => result,
            Err(error) if error.kind == crate::error::CoreErrorKind::Cancelled => {
                return finish_cancelled(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &[],
                    &sink,
                );
            }
            Err(error) => {
                let mut parts = Vec::new();
                return finish_failed(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &mut parts,
                    error,
                    &sink,
                );
            }
        };
        let sampling = match sampling.apply(request.sampling.clone()) {
            Ok(sampling) => sampling,
            Err(error) => {
                let mut parts = Vec::new();
                return finish_failed(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &mut parts,
                    error,
                    &sink,
                );
            }
        };
        // A hook that left a macro-like expression unexpanded would otherwise
        // send the literal placeholder to the provider.
        if super::tavern::requires_macro_like(&messages) {
            let mut parts = Vec::new();
            return finish_failed(
                &storage,
                &generation_id,
                &assistant_message_id,
                &mut parts,
                CoreError::tavern_unsupported("Prompt macro-like expansion requires the Web hook"),
                &sink,
            );
        }
        request.messages = messages;
        request.sampling = sampling;
        request.tool_definitions = tools.apply(request.tool_definitions);
    }
    sink.add(GenerationEvent::Started {
        generation_id: generation_id.clone(),
        assistant_message_id: assistant_message_id.clone(),
    });
    let pending_scene_state = Arc::new(std::sync::Mutex::new(base_scene_state.clone()));
    let _scene_guard = if scene_state_enabled {
        scene_state_tool.as_ref().map(|tool| {
            tool.bind_session(
                generation_id.clone(),
                conversation_id.clone(),
                allowed_character_ids,
                Arc::clone(&pending_scene_state),
            )
        })
    } else {
        None
    };
    let response_prefix = request
        .messages
        .iter()
        .find(|message| message.source_message_id.as_deref() == Some(&request.response_message_id))
        .map(|message| message.parts.clone())
        .unwrap_or_default();
    let mut parts = Vec::new();
    let mut usage = TokenUsage {
        input_tokens: None,
        output_tokens: None,
        total_tokens: None,
    };
    let mut tool_iterations = 0_usize;

    'provider_turn: loop {
        let previous_usage = usage.clone();
        if cancellation.is_cancelled() {
            return finish_cancelled(
                &storage,
                &generation_id,
                &assistant_message_id,
                &parts,
                &sink,
            );
        }
        if let Some(budget) = prompt_budget
            && let Err(error) = budget.check_request(&request)
        {
            return finish_failed(
                &storage,
                &generation_id,
                &assistant_message_id,
                &mut parts,
                error,
                &sink,
            );
        }
        let mut stream = tokio::select! {
            biased;
            () = cancellation.cancelled() => {
                return finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
            }
            result = provider.generate(request.clone()) => match result {
                Ok(stream) => stream,
                Err(error) => {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        error,
                        &sink,
                    );
                }
            },
        };

        loop {
            let event = tokio::select! {
                biased;
                () = cancellation.cancelled() => {
                    return finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
                }
                event = stream.next() => event,
            };
            let Some(event) = event else {
                if cancellation.is_cancelled() {
                    return finish_cancelled(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &parts,
                        &sink,
                    );
                } else {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        CoreError::protocol("provider stream ended without a terminal event"),
                        &sink,
                    );
                }
            };

            match event {
                ProviderEvent::TextDelta(delta) => {
                    append_text_part(&mut parts, &delta, false);
                    sink.add(GenerationEvent::TextDelta {
                        generation_id: generation_id.clone(),
                        assistant_message_id: assistant_message_id.clone(),
                        delta,
                    });
                }
                ProviderEvent::ReasoningDelta(delta) => {
                    append_text_part(&mut parts, &delta, true);
                    sink.add(GenerationEvent::ReasoningDelta {
                        generation_id: generation_id.clone(),
                        assistant_message_id: assistant_message_id.clone(),
                        delta,
                    });
                }
                ProviderEvent::UsageUpdated(update) => {
                    usage = previous_usage.clone();
                    accumulate_usage(&mut usage, update);
                    sink.add(GenerationEvent::UsageUpdated {
                        generation_id: generation_id.clone(),
                        input_tokens: usage.input_tokens,
                        output_tokens: usage.output_tokens,
                        total_tokens: usage.total_tokens,
                    });
                }
                ProviderEvent::ToolCallsRequested {
                    calls,
                    continuation,
                } => {
                    if calls.is_empty() {
                        return finish_failed(
                            &storage,
                            &generation_id,
                            &assistant_message_id,
                            &mut parts,
                            CoreError::protocol("provider requested an empty tool-call turn"),
                            &sink,
                        );
                    }
                    if tool_iterations >= MAX_TOOL_ITERATIONS {
                        return finish_failed(
                            &storage,
                            &generation_id,
                            &assistant_message_id,
                            &mut parts,
                            CoreError::tool(
                                "The model requested too many tool rounds.",
                                "ToolLoopLimitExceeded",
                            ),
                            &sink,
                        );
                    }
                    tool_iterations += 1;
                    if let Some(continuation) = continuation {
                        upsert_current_continuation(
                            &mut request,
                            &assistant_message_id,
                            &provider_name,
                            &provider_model,
                            continuation,
                        );
                    }
                    parts.extend(
                        calls
                            .iter()
                            .cloned()
                            .map(|call| MessagePart::ToolCall { call }),
                    );
                    sync_current_response_message(&mut request, &response_prefix, &parts);
                    for call in calls {
                        let tool_run = match storage.create_tool_run(&generation_id, &call) {
                            Ok(tool_run) => tool_run,
                            Err(error) => {
                                return finish_failed(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &mut parts,
                                    error,
                                    &sink,
                                );
                            }
                        };
                        if let Err(error) = storage.mark_tool_run_running(&tool_run.id) {
                            if let Err(storage_error) =
                                storage.finish_tool_run(&tool_run.id, ToolRunStatus::Failed, None)
                            {
                                sink.add_error(storage_error.clone());
                                return SessionExit::TerminalPersistenceFailed(storage_error);
                            }
                            sink.add(GenerationEvent::ToolStateUpdated {
                                generation_id: generation_id.clone(),
                                tool_run_id: tool_run.id,
                                tool_name: call.name,
                                status: ToolStateView::Failed,
                            });
                            return finish_failed(
                                &storage,
                                &generation_id,
                                &assistant_message_id,
                                &mut parts,
                                error,
                                &sink,
                            );
                        }
                        sink.add(GenerationEvent::ToolStateUpdated {
                            generation_id: generation_id.clone(),
                            tool_run_id: tool_run.id.clone(),
                            tool_name: call.name.clone(),
                            status: ToolStateView::Running,
                        });

                        match tool_runtime.execute(&call, cancellation.clone()).await {
                            Ok(ToolExecution::Cancelled) => {
                                if let Err(error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Cancelled,
                                    None,
                                ) {
                                    sink.add_error(error.clone());
                                    return SessionExit::TerminalPersistenceFailed(error);
                                }
                                return finish_cancelled(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &parts,
                                    &sink,
                                );
                            }
                            Ok(ToolExecution::Result(result @ ToolResult::Success { .. })) => {
                                if let Err(error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Completed,
                                    Some(&result),
                                ) {
                                    cleanup_tool_result_attachments(&storage, &result);
                                    if let Err(storage_error) = storage.finish_tool_run(
                                        &tool_run.id,
                                        ToolRunStatus::Failed,
                                        None,
                                    ) {
                                        sink.add_error(storage_error.clone());
                                        return SessionExit::TerminalPersistenceFailed(
                                            storage_error,
                                        );
                                    }
                                    sink.add(GenerationEvent::ToolStateUpdated {
                                        generation_id: generation_id.clone(),
                                        tool_run_id: tool_run.id,
                                        tool_name: call.name,
                                        status: ToolStateView::Failed,
                                    });
                                    return finish_failed(
                                        &storage,
                                        &generation_id,
                                        &assistant_message_id,
                                        &mut parts,
                                        error,
                                        &sink,
                                    );
                                }
                                parts.push(MessagePart::ToolResult {
                                    call_id: call.id,
                                    name: call.name.clone(),
                                    result,
                                });
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Completed,
                                });
                            }
                            Ok(ToolExecution::Result(result @ ToolResult::Failure { .. })) => {
                                if let Err(storage_error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Failed,
                                    Some(&result),
                                ) {
                                    sink.add_error(storage_error.clone());
                                    return SessionExit::TerminalPersistenceFailed(storage_error);
                                }
                                parts.push(MessagePart::ToolResult {
                                    call_id: call.id,
                                    name: call.name.clone(),
                                    result: result.clone(),
                                });
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Failed,
                                });
                            }
                            Err(tool_error)
                                if matches!(
                                    tool_error.kind,
                                    crate::tool::ToolErrorKind::NotFound
                                        | crate::tool::ToolErrorKind::InvalidArguments
                                ) =>
                            {
                                let result = ToolResult::Failure { error: tool_error };
                                if let Err(storage_error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Failed,
                                    Some(&result),
                                ) {
                                    sink.add_error(storage_error.clone());
                                    return SessionExit::TerminalPersistenceFailed(storage_error);
                                }
                                parts.push(MessagePart::ToolResult {
                                    call_id: call.id,
                                    name: call.name.clone(),
                                    result,
                                });
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Failed,
                                });
                            }
                            Err(tool_error) => {
                                if let Err(storage_error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Failed,
                                    None,
                                ) {
                                    sink.add_error(storage_error.clone());
                                    return SessionExit::TerminalPersistenceFailed(storage_error);
                                }
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Failed,
                                });
                                return finish_failed(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &mut parts,
                                    core_tool_error(tool_error),
                                    &sink,
                                );
                            }
                        }
                        if cancellation.is_cancelled() {
                            return finish_cancelled(
                                &storage,
                                &generation_id,
                                &assistant_message_id,
                                &parts,
                                &sink,
                            );
                        }
                    }
                    sync_current_response_message(&mut request, &response_prefix, &parts);
                    continue 'provider_turn;
                }
                ProviderEvent::Completed {
                    finish_reason,
                    continuation,
                } => {
                    tracing::debug!(?finish_reason, "provider stream completed");
                    let continuation = continuation.map(|continuation| ProviderContinuation {
                        owner_message_id: assistant_message_id.clone(),
                        provider: provider_name,
                        model: provider_model,
                        schema_version: continuation.schema_version,
                        payload: continuation.payload,
                    });
                    let scene_state_commit = if scene_state_enabled {
                        let final_state = pending_scene_state
                            .lock()
                            .ok()
                            .map(|s| s.clone())
                            .unwrap_or_else(|| base_scene_state.clone());
                        Some((final_state, parent_snapshot_id.clone()))
                    } else {
                        None
                    };
                    match storage.finish_generation_with_continuation(
                        &generation_id,
                        &assistant_message_id,
                        GenerationStatus::Completed,
                        &parts,
                        None,
                        continuation.as_ref(),
                        scene_state_commit
                            .as_ref()
                            .map(|(state, parent_id)| (state, parent_id.as_deref())),
                    ) {
                        Ok(()) => {
                            sink.add(GenerationEvent::Completed {
                                generation_id,
                                assistant_message_id,
                            });
                            return SessionExit::TerminalPersisted;
                        }
                        Err(error) => {
                            sink.add_error(error.clone());
                            return SessionExit::TerminalPersistenceFailed(error);
                        }
                    }
                }
                ProviderEvent::Failed(error) => {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        error,
                        &sink,
                    );
                }
            }
        }
    }
}

fn sync_current_response_message(
    request: &mut CanonicalGenerationRequest,
    response_prefix: &[CanonicalMessagePart],
    parts: &[MessagePart],
) {
    let mut canonical_parts = response_prefix.to_vec();
    canonical_parts.extend(parts.iter().filter_map(|part| match part {
        MessagePart::Text { text } => Some(CanonicalMessagePart::Text(text.clone())),
        MessagePart::NativeReasoning { text } => {
            Some(CanonicalMessagePart::Reasoning(text.clone()))
        }
        MessagePart::ToolCall { call } => Some(CanonicalMessagePart::ToolCall(call.clone())),
        MessagePart::ToolResult {
            call_id,
            name,
            result,
        } => Some(CanonicalMessagePart::ToolResult {
            call_id: call_id.clone(),
            name: name.clone(),
            result: result.clone(),
        }),
        MessagePart::TaggedDraft { .. }
        | MessagePart::Image { .. }
        | MessagePart::File { .. }
        | MessagePart::Reference { .. }
        | MessagePart::Error { .. } => None,
    }));
    if let Some(message) = request
        .messages
        .iter_mut()
        .find(|message| message.source_message_id.as_deref() == Some(&request.response_message_id))
    {
        message.parts = canonical_parts;
    } else {
        request.messages.push(CanonicalMessage {
            name: None,
            source_message_id: Some(request.response_message_id.clone()),
            role: CanonicalMessageRole::Assistant,
            parts: canonical_parts,
        });
    }
}

fn upsert_current_continuation(
    request: &mut CanonicalGenerationRequest,
    assistant_message_id: &str,
    provider_name: &str,
    provider_model: &str,
    continuation: NewProviderContinuation,
) {
    request.continuations.retain(|item| {
        item.owner_message_id != assistant_message_id || item.provider != provider_name
    });
    request.continuations.push(ProviderContinuation {
        owner_message_id: assistant_message_id.to_owned(),
        provider: provider_name.to_owned(),
        model: provider_model.to_owned(),
        schema_version: continuation.schema_version,
        payload: continuation.payload,
    });
}

fn accumulate_usage(total: &mut TokenUsage, update: TokenUsage) {
    total.input_tokens = add_optional(total.input_tokens, update.input_tokens);
    total.output_tokens = add_optional(total.output_tokens, update.output_tokens);
    total.total_tokens = add_optional(total.total_tokens, update.total_tokens);
}

fn add_optional(current: Option<u64>, update: Option<u64>) -> Option<u64> {
    match (current, update) {
        (Some(current), Some(update)) => Some(current.saturating_add(update)),
        (Some(current), None) => Some(current),
        (None, Some(update)) => Some(update),
        (None, None) => None,
    }
}

fn cleanup_tool_result_attachments(storage: &Storage, result: &ToolResult) {
    let ToolResult::Success { attachments, .. } = result else {
        return;
    };
    if let Err(error) = storage.delete_unpersisted_tool_attachments(attachments) {
        tracing::warn!(
            attachment_count = attachments.len(),
            ?error,
            "failed to remove tool attachments after tool-run persistence failure"
        );
    }
}

fn finish_cancelled(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &[MessagePart],
    sink: &Arc<dyn EventSink>,
) -> SessionExit {
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Cancelled,
        parts,
        None,
    ) {
        Ok(()) => {
            sink.add(GenerationEvent::Cancelled {
                generation_id: generation_id.to_owned(),
                assistant_message_id: assistant_message_id.to_owned(),
            });
            SessionExit::TerminalPersisted
        }
        Err(error) => {
            sink.add_error(error.clone());
            SessionExit::TerminalPersistenceFailed(error)
        }
    }
}

fn finish_failed(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &mut Vec<MessagePart>,
    error: CoreError,
    sink: &Arc<dyn EventSink>,
) -> SessionExit {
    parts.push(MessagePart::Error {
        kind: format!("{:?}", error.kind).to_lowercase(),
        message: error.code.clone(),
    });
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Failed,
        parts,
        Some(&error),
    ) {
        Ok(()) => {
            sink.add(GenerationEvent::Failed {
                generation_id: generation_id.to_owned(),
                assistant_message_id: assistant_message_id.to_owned(),
                error,
                terminal_persisted: true,
            });
            SessionExit::TerminalPersisted
        }
        Err(storage_error) => {
            sink.add_error(storage_error.clone());
            SessionExit::TerminalPersistenceFailed(storage_error)
        }
    }
}

fn append_text_part(parts: &mut Vec<MessagePart>, delta: &str, reasoning: bool) {
    let last = parts.last_mut();
    match (last, reasoning) {
        (Some(MessagePart::Text { text }), false)
        | (Some(MessagePart::NativeReasoning { text }), true) => text.push_str(delta),
        (_, false) => parts.push(MessagePart::Text {
            text: delta.to_owned(),
        }),
        (_, true) => parts.push(MessagePart::NativeReasoning {
            text: delta.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_turn_sync_preserves_the_existing_continue_response() {
        let mut request = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: Some("assistant-1".to_owned()),
                role: CanonicalMessageRole::Assistant,
                parts: vec![CanonicalMessagePart::Text("original reply".to_owned())],
            }],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "assistant-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };
        let prefix = request.messages[0].parts.clone();
        let current = vec![MessagePart::Text {
            text: " continued".to_owned(),
        }];

        sync_current_response_message(&mut request, &prefix, &current);
        sync_current_response_message(&mut request, &prefix, &current);

        assert_eq!(
            request.messages[0].parts,
            vec![
                CanonicalMessagePart::Text("original reply".to_owned()),
                CanonicalMessagePart::Text(" continued".to_owned()),
            ]
        );
    }

    #[test]
    fn tool_turn_sync_carries_native_reasoning_before_tool_calls() {
        let mut request = CanonicalGenerationRequest {
            sampling: None,
            messages: Vec::new(),
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "assistant-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };
        let call = crate::tool::ToolCall {
            id: "call_1".to_owned(),
            name: "echo".to_owned(),
            arguments: serde_json::json!({}),
        };
        let current = vec![
            MessagePart::NativeReasoning {
                text: "need the tool".to_owned(),
            },
            MessagePart::ToolCall { call: call.clone() },
        ];

        sync_current_response_message(&mut request, &[], &current);

        assert_eq!(
            request.messages[0].parts,
            vec![
                CanonicalMessagePart::Reasoning("need the tool".to_owned()),
                CanonicalMessagePart::ToolCall(call),
            ]
        );
    }
}
