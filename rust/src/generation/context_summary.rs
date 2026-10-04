use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

use super::{CoreInner, model_tasks};
use crate::{
    api::{model_tasks::ModelTask, providers::RequestHeader},
    context_projection::ContextProjection,
    domain::{Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    prompt::{
        PromptAssembly, PromptSource, budget::PromptBudgetSpec, estimator::estimate_text_tokens,
    },
    provider::{
        CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole,
        Provider,
    },
    storage::context_summary::ContextSummary,
    tool::ToolDefinition,
};

const KEEP_RECENT_TURNS: usize = 3;

#[derive(Clone)]
pub(super) struct BoundSummaryModel {
    id: String,
    identity: String,
    provider: Arc<dyn Provider>,
    budget: PromptBudgetSpec,
}

impl CoreInner {
    fn summary_model_identity(&self, id: &str) -> Result<(String, PromptBudgetSpec), CoreError> {
        let conn = self.storage.lock()?;
        let model = crate::api::providers::model(&conn, id)?;
        let supplier = crate::api::providers::supplier(&conn, &model.provider_id)?;
        let budget = match (
            model.config.context_window_tokens,
            model.config.response_reserve_tokens,
        ) {
            (Some(context_window_tokens), Some(response_reserve_tokens)) => PromptBudgetSpec {
                context_window_tokens,
                response_reserve_tokens,
            },
            _ => {
                return Err(CoreError::invalid_input(
                    "Summary model requires a context window and response reserve.",
                ));
            }
        };
        budget.validate()?;
        Ok((format!("{:?}", (model.config, supplier)), budget))
    }

    pub(crate) fn bind_context_summary_model(
        &self,
        id: &str,
        target: &str,
        key: &str,
        headers: &[RequestHeader],
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        *self
            .summary_model
            .lock()
            .map_err(|_| CoreError::internal("Summary model lock poisoned."))? = None;
        if id.is_empty() {
            return Ok(());
        }
        let profile = self
            .storage
            .get_provider_profile(id)?
            .ok_or_else(|| CoreError::not_found("Summary model missing."))?;
        if model_tasks::profile_credential_target(&profile)? != target {
            return Err(CoreError::invalid_input(
                "Summary credential target changed.",
            ));
        }
        let (identity, budget) = self.summary_model_identity(id)?;
        let (provider, _) = self.build_saved_model(id, key, headers)?;
        *self
            .summary_model
            .lock()
            .map_err(|_| CoreError::internal("Summary model lock poisoned."))? =
            Some(BoundSummaryModel {
                id: id.to_owned(),
                identity,
                provider,
                budget,
            });
        Ok(())
    }

    // Keep the generation type explicit across budget/summary retries without a second request model.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn prepare_context_summary(
        self: Arc<Self>,
        conversation_id: &str,
        current_id: Option<&str>,
        mandatory_id: Option<&str>,
        control: Option<&str>,
        tools: &[ToolDefinition],
        cancellation: &CancellationToken,
        generation_type: &str,
    ) -> Result<Option<PromptAssembly>, CoreError> {
        if !self.storage.context_summary_enabled()? {
            return Ok(None);
        }
        let (messages, previous) = self.storage.summary_transcript(conversation_id)?;
        let cut = coverage_end(&messages, current_id, mandatory_id);
        let old_cut = previous.as_ref().map_or(0, |s| s.covered_message_count);
        if cut <= old_cut {
            return Err(CoreError::invalid_input(
                "No additional complete text turns can be summarized while preserving protected context.",
            ));
        }
        let settings = self.get_model_task_settings(ModelTask::ContextSummary)?;
        let (provider, budget) = if let Some(id) = &settings.model_id {
            let bound = self
                .summary_model
                .lock()
                .map_err(|_| CoreError::internal("Summary model lock poisoned."))?
                .clone()
                .ok_or_else(|| {
                    CoreError::invalid_input("Summary model credentials unavailable.")
                })?;
            if bound.id != *id || bound.identity != self.summary_model_identity(id)?.0 {
                return Err(CoreError::invalid_input(
                    "Summary model changed; reload credentials.",
                ));
            }
            (bound.provider, bound.budget)
        } else {
            (
                self.snapshot_active_provider()?.0,
                self.get_prompt_budget()?
                    .ok_or_else(|| CoreError::invalid_input("Chat model budget unavailable."))?,
            )
        };
        let projected = ContextProjection::project(messages[old_cut..cut].to_vec(), None)?;
        let text = projected
            .messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    CanonicalMessageRole::User => "User",
                    CanonicalMessageRole::Assistant => "Assistant",
                    _ => "System",
                };
                let parts = m
                    .parts
                    .iter()
                    .filter_map(|p| {
                        if let CanonicalMessagePart::Text(t) = p {
                            Some(t.as_str())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("{role}:\n{parts}")
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        if text.is_empty() {
            return Err(CoreError::invalid_input("Summary interval is empty."));
        }
        // Network work must not keep Core alive and prevent its Drop cancellation.
        let core = Arc::downgrade(&self);
        drop(self);
        let text = summarize_batches(
            provider,
            budget,
            &settings.prompt,
            &text,
            previous.as_ref().map(|s| s.text.as_str()),
            cancellation,
            Duration::from_secs(120),
        )
        .await?;
        if cancellation.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let core = core.upgrade().ok_or_else(CoreError::cancelled)?;
        let summary = ContextSummary::new(&messages[..cut], text)?;
        // Check the exact assembled request, including tools and prompt layout,
        // before committing. A successful summary never clips the retained turns.
        let prompt = core.assemble_prompt_with_summary(
            conversation_id,
            "",
            current_id,
            mandatory_id,
            control,
            tools,
            Some(&summary),
            generation_type,
            None,
            false,
            // A dry run selects the summary; it must not commit worldbook effects.
            false,
        )?;
        if !prompt.inspection.iter().any(|e| matches!(&e.source, PromptSource::ContextSummary { fingerprint, .. } if *fingerprint == summary.fingerprint)) {
            return Err(CoreError::prompt_budget_exceeded("Summary and protected suffix do not fit the chat budget."));
        }
        if core.get_model_task_settings(ModelTask::ContextSummary)? != settings
            || cancellation.is_cancelled()
        {
            return Err(CoreError::cancelled());
        }
        core.storage
            .commit_context_summary(conversation_id, &summary, previous.as_ref())?;
        // Re-read and validate persisted identity on the same path used by Inspector.
        Ok(Some(core.assemble_prompt_with_mandatory_history(
            conversation_id,
            "",
            current_id,
            mandatory_id,
            control,
            tools,
            generation_type,
        )?))
    }
}

pub(super) fn coverage_end(
    messages: &[Message],
    current: Option<&str>,
    mandatory: Option<&str>,
) -> usize {
    let mut boundary = messages.len();
    let starts: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| (m.role == MessageRole::User).then_some(i))
        .collect();
    let mut complete_starts = Vec::new();
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(messages.len());
        let turn = &messages[start..end];
        if turn.iter().all(|m| m.status == MessageStatus::Complete)
            && turn.iter().any(|m| m.role == MessageRole::Assistant)
            && !turn
                .iter()
                .any(|m| Some(m.id.as_str()) == current || Some(m.id.as_str()) == mandatory)
        {
            complete_starts.push(start);
        } else {
            boundary = boundary.min(start);
        }
        if turn.iter().any(|m| {
            m.parts.iter().any(|p| {
                matches!(
                    p,
                    MessagePart::Image { .. }
                        | MessagePart::File { .. }
                        | MessagePart::Reference { .. }
                )
            })
        }) {
            boundary = boundary.min(start);
        }
    }
    if complete_starts.len() <= KEEP_RECENT_TURNS {
        return 0;
    }
    boundary = boundary.min(complete_starts[complete_starts.len() - KEEP_RECENT_TURNS]);
    // Covers only a prefix of completed text messages, including any greeting.
    boundary.min(
        messages
            .iter()
            .position(|m| {
                m.status != MessageStatus::Complete
                    || Some(m.id.as_str()) == current
                    || Some(m.id.as_str()) == mandatory
                    || m.parts.iter().any(|p| {
                        matches!(
                            p,
                            MessagePart::Image { .. }
                                | MessagePart::File { .. }
                                | MessagePart::Reference { .. }
                        )
                    })
            })
            .unwrap_or(messages.len()),
    )
}

fn summary_request(
    prompt: &str,
    previous: &str,
    interval: &str,
    token: &CancellationToken,
) -> CanonicalGenerationRequest {
    CanonicalGenerationRequest {
        sampling: None,
        messages: vec![
            CanonicalMessage {
                name: None,
                source_message_id: None,
                role: CanonicalMessageRole::System,
                parts: vec![CanonicalMessagePart::Text(prompt.to_owned())],
            },
            CanonicalMessage {
                name: None,
                source_message_id: None,
                role: CanonicalMessageRole::User,
                parts: vec![CanonicalMessagePart::Text(format!(
                    "Previous summary:\n{previous}\n\nCovered interval:\n{interval}"
                ))],
            },
        ],
        continuations: vec![],
        tool_definitions: vec![],
        response_message_id: uuid::Uuid::new_v4().to_string(),
        asset_resolver: None,
        cancellation: Some(token.clone()),
    }
}

async fn summarize_batches(
    provider: Arc<dyn Provider>,
    budget: PromptBudgetSpec,
    prompt: &str,
    text: &str,
    previous: Option<&str>,
    cancellation: &CancellationToken,
    timeout: Duration,
) -> Result<String, CoreError> {
    let token = cancellation.child_token();
    let _guard = token.clone().drop_guard();
    let work = async {
        let mut previous = previous.unwrap_or_default().to_owned();
        let boundaries: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(text.len()))
            .collect();
        let mut cursor = 0;
        while cursor < boundaries.len() - 1 {
            if token.is_cancelled() {
                return Err(CoreError::cancelled());
            }
            // Binary search UTF-8 boundaries using the same estimator as actual requests.
            let start = boundaries[cursor];
            let (mut low, mut high) = (cursor, boundaries.len() - 1);
            while low < high {
                let mid = (low + high).div_ceil(2);
                if budget
                    .check_request(&summary_request(
                        prompt,
                        &previous,
                        &text[start..boundaries[mid]],
                        &token,
                    ))
                    .is_ok()
                {
                    low = mid;
                } else {
                    high = mid - 1;
                }
            }
            let end = boundaries[low];
            if low == cursor {
                return Err(CoreError::prompt_budget_exceeded(
                    "Summary prompt and previous summary leave no room for the interval.",
                ));
            }
            let request = summary_request(prompt, &previous, &text[start..end], &token);
            budget.check_request(&request)?;
            previous = model_tasks::collect_text(Arc::clone(&provider), request)
                .await?
                .trim()
                .to_owned();
            if previous.is_empty()
                || estimate_text_tokens(&previous) > budget.response_reserve_tokens
            {
                return Err(CoreError::protocol(
                    "Summary was empty or exceeded its output budget.",
                ));
            }
            cursor = low;
        }
        Ok(previous)
    };
    tokio::select! { biased;
        _ = token.cancelled() => Err(CoreError::cancelled()),
        result = tokio::time::timeout(timeout, work) => result.map_err(|_| CoreError::network("Context summary timed out."))?,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::generation::GenerationEvent,
        domain::GenerationStatus,
        generation::{ActiveProvider, EventSink, ProviderKind, ProviderSummary},
        provider::{ProviderEvent, ProviderFinishReason, ProviderFuture, ProviderStream},
        storage::Storage,
    };
    use std::sync::Mutex;
    use tokio::sync::{Notify, mpsc};

    struct RecordingProvider {
        requests: Arc<Mutex<Vec<CanonicalGenerationRequest>>>,
        fail: bool,
        waiting: Option<Arc<Notify>>,
    }
    impl Provider for RecordingProvider {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            let summary = request.messages[0].parts
                == vec![CanonicalMessagePart::Text(
                    model_tasks::default_task_prompt(ModelTask::ContextSummary),
                )];
            self.requests.lock().unwrap().push(request);
            let fail = self.fail;
            let waiting = self.waiting.clone();
            Box::pin(async move {
                if summary && let Some(waiting) = waiting {
                    waiting.notify_one();
                    return std::future::pending().await;
                }
                if summary && fail {
                    return Err(CoreError::network("Summary unavailable"));
                }
                Ok(Box::pin(futures_util::stream::iter([
                    ProviderEvent::TextDelta(if summary { "RELAY" } else { "ANSWER" }.into()),
                    ProviderEvent::Completed {
                        finish_reason: ProviderFinishReason::Stop,
                        continuation: None,
                    },
                ])) as ProviderStream)
            })
        }
    }
    struct Sink(mpsc::UnboundedSender<GenerationEvent>);
    impl EventSink for Sink {
        fn add(&self, event: GenerationEvent) {
            self.0.send(event).unwrap();
        }
        fn add_error(&self, error: CoreError) {
            panic!("{error:?}")
        }
    }
    type Captured = Arc<Mutex<Vec<CanonicalGenerationRequest>>>;
    fn setup(
        fail: bool,
        waiting: Option<Arc<Notify>>,
    ) -> (tempfile::TempDir, Arc<CoreInner>, String, Captured) {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let id = storage.create_conversation("test").unwrap().id;
        for n in 0..6 {
            add_turn(
                &storage,
                &id,
                &format!("USER{n} {}", "文🙂abc".repeat(35)),
                &format!(
                    "ASSISTANT{n} {} <tool>literal prose</tool>",
                    "history ".repeat(30)
                ),
            );
        }
        let core = Arc::new(CoreInner::new(storage).unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        *core.provider.lock().unwrap() = ActiveProvider {
            instance: Arc::new(RecordingProvider {
                requests: requests.clone(),
                fail,
                waiting,
            }),
            summary: ProviderSummary {
                kind: ProviderKind::OpenAiCompatible,
                base_url: None,
                model: "test".into(),
            },
        };
        core.configure_prompt_budget(Some(1700), Some(100)).unwrap();
        core.storage.set_context_summary_enabled(true).unwrap();
        (dir, core, id, requests)
    }
    fn add_turn(storage: &Storage, id: &str, user: &str, reply: &str) {
        let s = storage.start_generation(id, user, &[], "mock").unwrap();
        storage
            .finish_generation(
                &s.generation_id,
                &s.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text { text: reply.into() }],
                None,
            )
            .unwrap();
    }
    fn text(request: &CanonicalGenerationRequest) -> String {
        request
            .messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                CanonicalMessagePart::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    async fn terminal(
        receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>,
    ) -> Vec<GenerationEvent> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut events = vec![];
            while let Some(event) = receiver.recv().await {
                let done = matches!(
                    event,
                    GenerationEvent::Completed { .. }
                        | GenerationEvent::Cancelled { .. }
                        | GenerationEvent::Failed { .. }
                );
                events.push(event);
                if done {
                    return events;
                }
            }
            panic!("missing terminal")
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn summary_generation_preserves_transcript_and_reopens_with_matching_inspector() {
        let (dir, core, id, requests) = setup(false, None);
        let before = core.storage.load_messages(&id).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        let events = terminal(&mut receiver).await;
        assert!(
            matches!(events.last(), Some(GenerationEvent::Completed { .. })),
            "{events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, GenerationEvent::ContextSummaryFailed { .. }))
        );
        let captured = requests.lock().unwrap();
        assert!(captured.len() >= 2);
        let sent = captured.last().unwrap();
        let sent_text = text(sent);
        assert!(sent_text.contains("RELAY") && sent_text.contains("CURRENT"));
        assert!(!sent_text.contains("USER0"));
        for n in 3..6 {
            assert!(sent_text.contains(&format!("USER{n}")));
            assert!(sent_text.contains(&format!("ASSISTANT{n}")));
        }
        assert_eq!(sent_text.matches("CURRENT").count(), 1);
        let summaries = &captured[..captured.len() - 1];
        let summary_input = summaries.iter().map(text).collect::<Vec<_>>().join("\n");
        assert!(!summary_input.contains("CURRENT") && !summary_input.contains("USER3"));
        assert!(summary_input.contains("<tool>literal prose</tool>"));
        assert!(summaries.iter().all(|r| r.tool_definitions.is_empty()
            && r.continuations.is_empty()
            && r.asset_resolver.is_none()));
        drop(captured);
        let after = core.storage.load_messages(&id).unwrap();
        assert_eq!(&after[..before.len()], before.as_slice());
        // Wait for the existing session owner to release its reservation before reopen.
        drop(core);
        let storage = Storage::open(dir.path()).unwrap();
        assert!(storage.context_summary_enabled().unwrap());
        assert_eq!(
            &storage.load_messages(&id).unwrap()[..before.len()],
            before.as_slice()
        );
        let summary = storage.summary_transcript(&id).unwrap().1.unwrap();
        assert_eq!(summary.covered_message_count, 6);
        let reopened = CoreInner::new(storage).unwrap();
        let inspector = reopened.assemble_prompt(&id, "NEXT", None).unwrap();
        let entry = inspector
            .inspection
            .iter()
            .find(|e| matches!(e.source, PromptSource::ContextSummary { .. }))
            .unwrap();
        assert_eq!(entry.content, summary.text);
        assert!(
            !inspector
                .messages
                .iter()
                .any(|m| m.source_message_id.as_deref() == Some(before[0].id.as_str()))
        );
    }

    #[tokio::test]
    async fn summary_reassembly_does_not_repeat_macro_side_effects() {
        use serde_json::{Value, json};

        let (_dir, core, id, requests) = setup(false, None);
        let preset_json = json!({
            "name": "Summary macro preset",
            "prompts": [
                {"identifier": "main", "content": "RUNS {{incvar::runs}}"},
                {"identifier": "chatHistory", "marker": true}
            ],
            "prompt_order": [{"character_id": 100001, "order": [
                {"identifier": "main", "enabled": true},
                {"identifier": "chatHistory", "enabled": true}
            ]}]
        });
        let preset = core
            .storage
            .import_st_preset(
                crate::preset::parse(&serde_json::to_vec(&preset_json).unwrap(), "summary-macro")
                    .unwrap(),
                true,
            )
            .unwrap();
        core.storage
            .update_conversation_profile(&id, None, None, &preset)
            .unwrap();

        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        let events = terminal(&mut receiver).await;
        assert!(matches!(
            events.last(),
            Some(GenerationEvent::Completed { .. })
        ));
        assert!(requests.lock().unwrap().len() >= 2);

        let variables = core
            .storage
            .load_tavern_variables(
                &id,
                crate::tavern::TavernVariableScope::Chat,
                &core.tavern_epoch().unwrap(),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&variables.variables_json).unwrap(),
            json!({"runs": 1}),
            "summary planning and final prompt reassembly must not commit the macro again"
        );
    }

    #[tokio::test]
    async fn summary_batches_use_model_budget_and_consume_every_unicode_character() {
        let requests = Arc::new(Mutex::new(vec![]));
        let provider = Arc::new(RecordingProvider {
            requests: requests.clone(),
            fail: false,
            waiting: None,
        });
        let budget = PromptBudgetSpec {
            context_window_tokens: 240,
            response_reserve_tokens: 20,
        };
        let source = "正文🙂abc<tool>literal</tool>".repeat(200);
        let result = summarize_batches(
            provider,
            budget,
            &model_tasks::default_task_prompt(ModelTask::ContextSummary),
            &source,
            Some("VALID_OLD"),
            &CancellationToken::new(),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(result, "RELAY");
        let captured = requests.lock().unwrap();
        assert!(captured.len() > 2);
        let mut reconstructed = String::new();
        for (i, request) in captured.iter().enumerate() {
            budget.check_request(request).unwrap();
            let CanonicalMessagePart::Text(input) = &request.messages[1].parts[0] else {
                panic!()
            };
            assert!(input.starts_with(if i == 0 {
                "Previous summary:\nVALID_OLD"
            } else {
                "Previous summary:\nRELAY"
            }));
            reconstructed.push_str(input.split_once("\n\nCovered interval:\n").unwrap().1);
        }
        assert_eq!(reconstructed, source);
    }

    #[tokio::test]
    async fn summary_incremental_input_uses_only_new_interval_and_valid_previous() {
        let (_dir, core, id, requests) = setup(false, None);
        let first = core
            .clone()
            .prepare_context_summary(
                &id,
                None,
                None,
                None,
                &[],
                &CancellationToken::new(),
                "normal",
            )
            .await
            .unwrap()
            .unwrap();
        assert!(
            first
                .inspection
                .iter()
                .any(|e| matches!(e.source, PromptSource::ContextSummary { .. }))
        );
        requests.lock().unwrap().clear();
        add_turn(&core.storage, &id, "NEW_USER", "NEW_ANSWER");
        core.clone()
            .prepare_context_summary(
                &id,
                None,
                None,
                None,
                &[],
                &CancellationToken::new(),
                "normal",
            )
            .await
            .unwrap()
            .unwrap();
        let input = requests
            .lock()
            .unwrap()
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(input.contains("Previous summary:\nRELAY") && input.contains("USER3"));
        assert!(
            !input.contains("USER0") && !input.contains("USER4") && !input.contains("NEW_USER")
        );
    }

    #[tokio::test]
    async fn summary_failure_warns_and_sends_original_budgeted_request() {
        let (_dir, core, id, requests) = setup(true, None);
        let expected = core.assemble_prompt(&id, "CURRENT", None).unwrap().messages;
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        let events = terminal(&mut receiver).await;
        assert!(events.iter().any(|e| matches!(e, GenerationEvent::ContextSummaryFailed {error, ..} if error.code == "context_summary_failed")));
        assert!(matches!(
            events.last(),
            Some(GenerationEvent::Completed { .. })
        ));
        let (snapshot, _) = core.observations.subscribe();
        let crate::api::generation::GenerationWatchUpdate::Snapshot { generations, .. } = snapshot
        else {
            panic!("Expected recovery snapshot")
        };
        let generation = generations.last().unwrap();
        assert_eq!(generation.status, "completed");
        assert!(generation.error.is_none());
        let captured = requests.lock().unwrap();
        let sent = captured.last().unwrap();
        assert_eq!(
            sent.messages
                .iter()
                .map(|m| (&m.role, &m.parts))
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|m| (&m.role, &m.parts))
                .collect::<Vec<_>>()
        );
        assert!(core.storage.summary_transcript(&id).unwrap().1.is_none());
    }

    #[tokio::test]
    async fn summary_cancellation_releases_wait_without_db_lock_or_partial_commit() {
        let waiting = Arc::new(Notify::new());
        let (_dir, core, id, requests) = setup(false, Some(waiting.clone()));
        let before = core.storage.load_messages(&id).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), waiting.notified())
            .await
            .unwrap();
        let storage = core.storage.clone();
        let read_id = id.clone();
        let live = tokio::time::timeout(
            Duration::from_secs(1),
            tokio::task::spawn_blocking(move || storage.load_messages(&read_id)),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        assert_eq!(&live[..before.len()], before.as_slice());
        core.cancel_generation(&generation_id).unwrap();
        let events = terminal(&mut receiver).await;
        assert!(matches!(
            events.last(),
            Some(GenerationEvent::Cancelled { .. })
        ));
        assert_eq!(requests.lock().unwrap().len(), 1);
        assert!(core.storage.summary_transcript(&id).unwrap().1.is_none());
    }

    #[tokio::test]
    async fn dropping_core_during_summary_cancels_request_and_releases_ownership() {
        let waiting = Arc::new(Notify::new());
        let (dir, core, id, requests) = setup(false, Some(waiting.clone()));
        let (sender, _receiver) = mpsc::unbounded_channel();
        core.start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), waiting.notified())
            .await
            .unwrap();
        let weak = Arc::downgrade(&core);
        drop(core);
        assert!(weak.upgrade().is_none());
        let captured = requests.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(captured[0].cancellation.as_ref().unwrap().is_cancelled());
        drop(captured);
        let storage = Storage::open(dir.path()).unwrap();
        assert!(storage.summary_transcript(&id).unwrap().1.is_none());
        assert_eq!(
            storage.load_messages(&id).unwrap().last().unwrap().status,
            MessageStatus::Interrupted
        );
    }

    #[test]
    fn summary_coverage_protects_complete_rounds_images_and_continuation() {
        let (_dir, core, id, _) = setup(false, None);
        let mut messages = core.storage.load_messages(&id).unwrap();
        assert_eq!(coverage_end(&messages, None, None), 6);
        assert_eq!(coverage_end(&messages, None, Some(&messages[3].id)), 2);
        messages[2].parts.push(MessagePart::Image {
            attachment_id: "image".into(),
            reference: "image.png".into(),
            mime_type: "image/png".into(),
            width: None,
            height: None,
        });
        assert_eq!(coverage_end(&messages, None, None), 2);
        messages[0].status = MessageStatus::Cancelled;
        assert_eq!(coverage_end(&messages, None, None), 0);
    }
    #[tokio::test]
    async fn summary_selected_model_uses_its_own_budget_and_rejects_changed_binding() {
        let (_dir, core, id, requests) = setup(false, None);
        let profile = crate::storage::provider_profiles::ProviderProfileRow {
            id: "summary-model".into(),
            display_name: "summary".into(),
            kind: "openai_compatible".into(),
            base_url: "https://example.com/v1".into(),
            model: "summary".into(),
            allow_insecure_http: false,
            context_window_tokens: Some(240),
            response_reserve_tokens: Some(20),
            position: 0,
            created_at_ms: 0,
            updated_at_ms: 0,
            reasoning_effort: None,
            use_responses_api: false,
        };
        core.storage.insert_provider_profile(&profile).unwrap();
        core.save_model_task_settings(crate::api::model_tasks::ModelTaskSettings {
            task: ModelTask::ContextSummary,
            model_id: Some(profile.id.clone()),
            prompt: model_tasks::default_task_prompt(ModelTask::ContextSummary),
        })
        .unwrap();
        core.bind_context_summary_model(
            &profile.id,
            &model_tasks::profile_credential_target(&profile).unwrap(),
            "test-key",
            &[],
        )
        .unwrap();
        core.summary_model
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .provider = Arc::new(RecordingProvider {
            requests: requests.clone(),
            fail: false,
            waiting: None,
        });
        core.clone()
            .prepare_context_summary(
                &id,
                None,
                None,
                None,
                &[],
                &CancellationToken::new(),
                "normal",
            )
            .await
            .unwrap()
            .unwrap();
        {
            let captured = requests.lock().unwrap();
            assert!(captured.len() > 3);
            for request in captured.iter() {
                PromptBudgetSpec {
                    context_window_tokens: 240,
                    response_reserve_tokens: 20,
                }
                .check_request(request)
                .unwrap();
            }
        }
        add_turn(&core.storage, &id, "next", "reply");
        core.storage
            .lock()
            .unwrap()
            .execute(
                "UPDATE provider_models SET custom_body = '{\"temperature\":0.2}' WHERE id = ?1",
                [&profile.id],
            )
            .unwrap();
        let calls = requests.lock().unwrap().len();
        assert!(
            core.clone()
                .prepare_context_summary(
                    &id,
                    None,
                    None,
                    None,
                    &[],
                    &CancellationToken::new(),
                    "normal"
                )
                .await
                .is_err()
        );
        assert_eq!(requests.lock().unwrap().len(), calls);
    }

    #[tokio::test]
    async fn summary_corrupt_metadata_falls_back_without_breaking_chat() {
        let (_dir, core, id, requests) = setup(false, None);
        core.storage.lock().unwrap().execute("INSERT INTO context_summaries(conversation_id, summary_json) VALUES (?1, 'invalid')", [&id]).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(id.clone(), "CURRENT".into(), vec![], Arc::new(Sink(sender)))
            .unwrap();
        let events = terminal(&mut receiver).await;
        assert!(
            events
                .iter()
                .any(|e| matches!(e, GenerationEvent::ContextSummaryFailed { .. }))
        );
        assert!(matches!(
            events.last(),
            Some(GenerationEvent::Completed { .. })
        ));
        assert_eq!(requests.lock().unwrap().len(), 1);
        core.storage.set_context_summary_enabled(false).unwrap();
        assert!(core.assemble_prompt(&id, "NEXT", None).is_ok());
    }
    #[tokio::test]
    async fn summary_timeout_cancels_only_the_summary_request() {
        let requests = Arc::new(Mutex::new(vec![]));
        let provider = Arc::new(RecordingProvider {
            requests: requests.clone(),
            fail: false,
            waiting: Some(Arc::new(Notify::new())),
        });
        let parent = CancellationToken::new();
        let result = summarize_batches(
            provider,
            PromptBudgetSpec {
                context_window_tokens: 240,
                response_reserve_tokens: 20,
            },
            &model_tasks::default_task_prompt(ModelTask::ContextSummary),
            "covered text",
            None,
            &parent,
            Duration::from_millis(20),
        )
        .await;
        assert!(result.unwrap_err().debug_context.contains("timed out"));
        assert!(!parent.is_cancelled());
        let captured = requests.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(captured[0].cancellation.as_ref().unwrap().is_cancelled());
    }
    #[tokio::test]
    async fn summary_that_cannot_fit_retained_turns_is_not_committed() {
        let (_dir, core, id, requests) = setup(false, None);
        let before = core.storage.load_messages(&id).unwrap();
        core.configure_prompt_budget(Some(400), Some(100)).unwrap();
        let error = core
            .clone()
            .prepare_context_summary(
                &id,
                None,
                None,
                None,
                &[],
                &CancellationToken::new(),
                "normal",
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "prompt_budget_exceeded");
        assert!(!requests.lock().unwrap().is_empty());
        assert!(core.storage.summary_transcript(&id).unwrap().1.is_none());
        assert_eq!(core.storage.load_messages(&id).unwrap(), before);
    }
}
