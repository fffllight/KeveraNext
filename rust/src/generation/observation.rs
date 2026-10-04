use super::EventSink;
use crate::{
    api::generation::{GenerationEvent, GenerationSnapshot, GenerationWatchUpdate},
    error::CoreError,
    frb_generated::StreamSink,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

struct State {
    revision: u64,
    generations: HashMap<String, GenerationSnapshot>,
    completed: Vec<GenerationSnapshot>,
    drafts: HashMap<String, GenerationSnapshot>,
    subscriptions: HashMap<String, CancellationToken>,
}

pub(crate) struct GenerationObservations {
    state: Mutex<State>,
    updates: broadcast::Sender<GenerationWatchUpdate>,
}

impl Default for GenerationObservations {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                revision: 0,
                generations: HashMap::new(),
                completed: Vec::new(),
                drafts: HashMap::new(),
                subscriptions: HashMap::new(),
            }),
            updates: broadcast::channel(128).0,
        }
    }
}

impl GenerationObservations {
    fn begin(
        &self,
        generation_id: &str,
        conversation_id: &str,
        assistant_message_id: &str,
        operation: &str,
    ) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let revision = state.revision + 1;
        if operation == "impersonate" {
            state.drafts.remove(conversation_id);
        }
        state.generations.insert(
            conversation_id.to_owned(),
            GenerationSnapshot {
                terminal_persisted: false,
                revision,
                generation_id: generation_id.to_owned(),
                conversation_id: conversation_id.to_owned(),
                assistant_message_id: assistant_message_id.to_owned(),
                operation: operation.to_owned(),
                status: "preparing".into(),
                phase: "generating".into(),
                text: String::new(),
                reasoning: String::new(),
                input_tokens: None,
                output_tokens: None,
                total_tokens: None,
                tool_run_id: None,
                tool_name: None,
                tool_state: None,
                error: None,
            },
        );
        state.revision += 1;
        let snapshot = Self::snapshot_locked(&state);
        let _ = self.updates.send(snapshot);
    }

    fn publish(&self, conversation_id: &str, event: GenerationEvent) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.revision += 1;
        let revision = state.revision;
        let Some(snapshot) = state.generations.get_mut(conversation_id) else {
            return;
        };
        snapshot.revision = revision;
        match &event {
            GenerationEvent::ContextSummaryFailed { .. } => {}
            GenerationEvent::Started { .. } => snapshot.status = "running".into(),
            GenerationEvent::TextDelta { delta, .. } => {
                snapshot.text.push_str(delta);
                snapshot.phase = "generating".into();
            }
            GenerationEvent::ReasoningDelta { delta, .. } => {
                snapshot.reasoning.push_str(delta);
                snapshot.phase = "reasoning".into();
            }
            GenerationEvent::UsageUpdated {
                input_tokens,
                output_tokens,
                total_tokens,
                ..
            } => {
                snapshot.input_tokens = *input_tokens;
                snapshot.output_tokens = *output_tokens;
                snapshot.total_tokens = *total_tokens;
            }
            GenerationEvent::ToolStateUpdated {
                tool_run_id,
                tool_name,
                status,
                ..
            } => {
                snapshot.tool_run_id = Some(tool_run_id.clone());
                snapshot.tool_name = Some(tool_name.clone());
                snapshot.tool_state = Some(*status);
                snapshot.phase = if *status == crate::api::generation::ToolStateView::Running {
                    "toolRunning"
                } else {
                    "generating"
                }
                .into();
            }
            GenerationEvent::Completed { .. } => {
                snapshot.status = "completed".into();
                snapshot.terminal_persisted = true;
            }
            GenerationEvent::Cancelled { .. } => {
                snapshot.status = "cancelled".into();
                snapshot.terminal_persisted = true;
            }
            GenerationEvent::Failed {
                error,
                terminal_persisted,
                ..
            } => {
                snapshot.terminal_persisted = *terminal_persisted;
                snapshot.status = "failed".into();
                snapshot.error = Some(error.clone());
            }
        }
        if is_terminal(&event) && snapshot.operation == "impersonate" {
            let draft = snapshot.clone();
            state.drafts.insert(conversation_id.to_owned(), draft);
        }
        let Some(snapshot) = state.generations.get_mut(conversation_id) else {
            return;
        };
        if is_terminal(&event) && snapshot.terminal_persisted && snapshot.operation != "impersonate"
        {
            // Durable messages own terminal content. Retain only the small recovery descriptor.
            snapshot.text = String::new();
            snapshot.reasoning = String::new();
            if matches!(event, GenerationEvent::Completed { .. }) {
                let completed = snapshot.clone();
                state.completed.push(completed);
            }
        }
        let _ = self.updates.send(GenerationWatchUpdate::Event {
            revision,
            conversation_id: conversation_id.to_owned(),
            event,
        });
    }

    fn snapshot_locked(state: &State) -> GenerationWatchUpdate {
        GenerationWatchUpdate::Snapshot {
            revision: state.revision,
            generations: state
                .generations
                .values()
                .chain(state.drafts.values().filter(|draft| {
                    state
                        .generations
                        .get(&draft.conversation_id)
                        .is_none_or(|current| current.generation_id != draft.generation_id)
                }))
                .cloned()
                .collect(),
        }
    }

    pub(super) fn subscribe(
        &self,
    ) -> (
        GenerationWatchUpdate,
        broadcast::Receiver<GenerationWatchUpdate>,
    ) {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (Self::snapshot_locked(&state), self.updates.subscribe())
    }

    pub(crate) fn watch(
        self: &Arc<Self>,
        id: String,
        sink: StreamSink<GenerationWatchUpdate>,
        runtime: &tokio::runtime::Handle,
    ) -> Result<(), CoreError> {
        let cancellation = self
            .state
            .lock()
            .map_err(|_| CoreError::internal("generation observation lock poisoned"))?
            .subscriptions
            .get(&id)
            .cloned()
            .ok_or_else(|| CoreError::invalid_input("Generation subscription is closed."))?;
        let (initial, mut receiver) = self.subscribe();
        let observations = Arc::clone(self);
        runtime.spawn(async move {
            if sink.add(initial).is_ok() {
                loop {
                    let update = tokio::select! {
                        _ = cancellation.cancelled() => break,
                        result = receiver.recv() => match result {
                            Ok(update) => update,
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                let (snapshot, fresh) = observations.subscribe();
                                receiver = fresh;
                                snapshot
                            }
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    };
                    if sink.add(update).is_err() {
                        break;
                    }
                }
            }
            observations.unwatch(&id);
        });
        Ok(())
    }

    pub(crate) fn create_subscription(&self) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        self.state
            .lock()
            .map_err(|_| CoreError::internal("generation observation lock poisoned"))?
            .subscriptions
            .insert(id.clone(), CancellationToken::new());
        Ok(id)
    }

    pub(crate) fn unwatch(&self, id: &str) {
        if let Ok(mut state) = self.state.lock()
            && let Some(token) = state.subscriptions.remove(id)
        {
            token.cancel();
        }
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.generations.clear();
            state.drafts.clear();
            state.completed.clear();
            state.revision += 1;
            let _ = self.updates.send(Self::snapshot_locked(&state));
        }
    }

    pub(crate) fn take_completed(&self) -> Vec<GenerationSnapshot> {
        self.state
            .lock()
            .map(|mut state| std::mem::take(&mut state.completed))
            .unwrap_or_default()
    }

    pub(crate) fn take_draft(&self, conversation_id: &str, generation_id: &str) -> Option<String> {
        let mut state = self.state.lock().ok()?;
        let draft = state.drafts.get(conversation_id)?;
        if draft.generation_id != generation_id {
            return None;
        }
        let draft = state.drafts.remove(conversation_id)?;
        if let Some(current) = state.generations.get_mut(conversation_id)
            && current.generation_id == generation_id
        {
            current.text = String::new();
            current.reasoning = String::new();
        }
        Some(draft.text)
    }
}

fn is_terminal(event: &GenerationEvent) -> bool {
    matches!(
        event,
        GenerationEvent::Completed { .. }
            | GenerationEvent::Cancelled { .. }
            | GenerationEvent::Failed { .. }
    )
}

pub(crate) struct DiscardSink;
impl EventSink for DiscardSink {
    fn add(&self, _: GenerationEvent) {}
    fn add_error(&self, _: CoreError) {}
}

pub(super) struct ObservedSink {
    observations: Arc<GenerationObservations>,
    downstream: Arc<dyn EventSink>,
    generation_id: String,
    conversation_id: String,
    assistant_message_id: String,
    terminal: Mutex<Option<Result<GenerationEvent, CoreError>>>,
    logs: Arc<crate::logging::LogStore>,
}

impl ObservedSink {
    pub(super) fn new(
        observations: Arc<GenerationObservations>,
        downstream: Arc<dyn EventSink>,
        generation_id: &str,
        conversation_id: &str,
        assistant_message_id: &str,
        operation: &str,
        logs: Arc<crate::logging::LogStore>,
    ) -> Self {
        observations.begin(
            generation_id,
            conversation_id,
            assistant_message_id,
            operation,
        );
        Self {
            observations,
            downstream,
            generation_id: generation_id.into(),
            conversation_id: conversation_id.into(),
            assistant_message_id: assistant_message_id.into(),
            terminal: Mutex::new(None),
            logs,
        }
    }

    fn record_error(&self, error: &CoreError) {
        self.logs.append_core_error(
            &format!(
                "Generation {} · conversation {}",
                self.generation_id, self.conversation_id
            ),
            error,
        );
    }

    pub(super) fn fail_start(&self, error: CoreError) {
        self.record_error(&error);
        self.observations.publish(
            &self.conversation_id,
            GenerationEvent::Failed {
                generation_id: self.generation_id.clone(),
                assistant_message_id: self.assistant_message_id.clone(),
                error,
                terminal_persisted: false,
            },
        );
    }

    // Called only after the Core concurrency reservation has been released.
    pub(super) fn finish(&self) {
        let terminal = self
            .terminal
            .lock()
            .ok()
            .and_then(|mut terminal| terminal.take());
        match terminal {
            Some(Ok(event)) => {
                self.observations
                    .publish(&self.conversation_id, event.clone());
                self.downstream.add(event);
            }
            Some(Err(error)) => {
                self.observations.publish(
                    &self.conversation_id,
                    GenerationEvent::Failed {
                        generation_id: self.generation_id.clone(),
                        assistant_message_id: self.assistant_message_id.clone(),
                        error: error.clone(),
                        terminal_persisted: false,
                    },
                );
                self.downstream.add_error(error);
            }
            None => {}
        }
    }
}

impl EventSink for ObservedSink {
    fn add(&self, event: GenerationEvent) {
        if let GenerationEvent::Failed { error, .. }
        | GenerationEvent::ContextSummaryFailed { error, .. } = &event
        {
            self.record_error(error);
        }
        if is_terminal(&event) {
            if let Ok(mut terminal) = self.terminal.lock() {
                *terminal = Some(Ok(event));
            }
        } else {
            self.observations
                .publish(&self.conversation_id, event.clone());
            self.downstream.add(event);
        }
    }
    fn add_error(&self, error: CoreError) {
        self.record_error(&error);
        if let Ok(mut terminal) = self.terminal.lock() {
            *terminal = Some(Err(error));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_observation_resynchronizes_and_claims_completion_once() {
        let observations = GenerationObservations::default();
        observations.begin("g", "c", "m", "send");
        let (_, mut slow) = observations.subscribe();
        for _ in 0..300 {
            observations.publish(
                "c",
                GenerationEvent::TextDelta {
                    generation_id: "g".into(),
                    assistant_message_id: "m".into(),
                    delta: "x".into(),
                },
            );
        }
        assert!(matches!(
            slow.try_recv(),
            Err(broadcast::error::TryRecvError::Lagged(_))
        ));
        let (initial, mut fresh) = observations.subscribe();
        let GenerationWatchUpdate::Snapshot {
            revision,
            generations,
        } = initial
        else {
            panic!()
        };
        assert_eq!(generations[0].text, "x".repeat(300));
        observations.publish(
            "c",
            GenerationEvent::Completed {
                generation_id: "g".into(),
                assistant_message_id: "m".into(),
            },
        );
        let GenerationWatchUpdate::Event {
            revision: next,
            event,
            ..
        } = fresh.try_recv().unwrap()
        else {
            panic!()
        };
        assert_eq!(next, revision + 1);
        assert!(matches!(event, GenerationEvent::Completed { .. }));
        assert_eq!(observations.take_completed().len(), 1);
        assert!(observations.take_completed().is_empty());
        let (terminal, _) = observations.subscribe();
        let GenerationWatchUpdate::Snapshot { generations, .. } = terminal else {
            panic!()
        };
        assert_eq!(generations[0].status, "completed");
        assert!(generations[0].text.is_empty());
    }

    #[test]
    fn failed_snapshot_clears_content_only_after_terminal_persistence() {
        for terminal_persisted in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let observations = Arc::new(GenerationObservations::default());
            let sink = ObservedSink::new(
                Arc::clone(&observations),
                Arc::new(DiscardSink),
                "g",
                "c",
                "m",
                "send",
                Arc::new(crate::logging::LogStore::new(
                    directory.path(),
                    Default::default(),
                )),
            );
            sink.add(GenerationEvent::TextDelta {
                generation_id: "g".into(),
                assistant_message_id: "m".into(),
                delta: "unsaved text".into(),
            });
            sink.add(GenerationEvent::ReasoningDelta {
                generation_id: "g".into(),
                assistant_message_id: "m".into(),
                delta: "unsaved reasoning".into(),
            });
            let error = CoreError::storage("injected failure");
            if terminal_persisted {
                sink.add(GenerationEvent::Failed {
                    generation_id: "g".into(),
                    assistant_message_id: "m".into(),
                    error,
                    terminal_persisted: true,
                });
            } else {
                sink.add_error(error);
            }
            sink.finish();
            let (initial, _) = observations.subscribe();
            let GenerationWatchUpdate::Snapshot { generations, .. } = initial else {
                panic!()
            };
            assert_eq!(generations[0].status, "failed");
            assert_eq!(generations[0].terminal_persisted, terminal_persisted);
            assert_eq!(
                generations[0].text,
                if terminal_persisted {
                    ""
                } else {
                    "unsaved text"
                }
            );
            assert_eq!(
                generations[0].reasoning,
                if terminal_persisted {
                    ""
                } else {
                    "unsaved reasoning"
                }
            );
            assert!(observations.take_completed().is_empty());
            let state = observations.state.lock().unwrap();
            let retained = &state.generations["c"];
            if terminal_persisted {
                assert_eq!(retained.text.capacity(), 0);
                assert_eq!(retained.reasoning.capacity(), 0);
            } else {
                assert!(retained.text.capacity() > 0);
                assert!(retained.reasoning.capacity() > 0);
            }
        }
    }

    #[test]
    fn consumed_draft_releases_both_observation_buffers() {
        let observations = GenerationObservations::default();
        observations.begin("draft", "c", "", "impersonate");
        observations.publish(
            "c",
            GenerationEvent::TextDelta {
                generation_id: "draft".into(),
                assistant_message_id: "".into(),
                delta: "draft".repeat(1024),
            },
        );
        observations.publish(
            "c",
            GenerationEvent::ReasoningDelta {
                generation_id: "draft".into(),
                assistant_message_id: "".into(),
                delta: "reasoning".repeat(1024),
            },
        );
        assert_eq!(observations.take_draft("c", "draft"), None);
        observations.publish(
            "c",
            GenerationEvent::Completed {
                generation_id: "draft".into(),
                assistant_message_id: "".into(),
            },
        );
        assert_eq!(observations.take_draft("c", "wrong"), None);
        assert_eq!(
            observations.take_draft("c", "draft"),
            Some("draft".repeat(1024))
        );
        let state = observations.state.lock().unwrap();
        assert!(state.drafts.is_empty());
        assert_eq!(state.generations["c"].text.capacity(), 0);
        assert_eq!(state.generations["c"].reasoning.capacity(), 0);
    }

    #[test]
    fn draft_survives_navigation_and_normal_generation_until_claimed() {
        let observations = GenerationObservations::default();
        observations.begin("draft", "c", "", "impersonate");
        observations.publish(
            "c",
            GenerationEvent::TextDelta {
                generation_id: "draft".into(),
                assistant_message_id: "".into(),
                delta: "draft text".into(),
            },
        );
        assert_eq!(observations.take_draft("c", "draft"), None);
        observations.publish(
            "c",
            GenerationEvent::Completed {
                generation_id: "draft".into(),
                assistant_message_id: "".into(),
            },
        );
        observations.begin("reply", "c", "m", "send");
        assert!(observations.take_completed().is_empty());
        assert_eq!(observations.take_draft("c", "wrong"), None);
        let (initial, _) = observations.subscribe();
        let GenerationWatchUpdate::Snapshot { generations, .. } = initial else {
            panic!()
        };
        assert_eq!(generations.len(), 2);
        assert_eq!(
            observations.take_draft("c", "draft"),
            Some("draft text".into())
        );
        assert_eq!(observations.take_draft("c", "draft"), None);
    }
}
