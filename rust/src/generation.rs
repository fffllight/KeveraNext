use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use futures_util::StreamExt;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use crate::{
    api::GenerationEvent,
    domain::{GenerationStatus, MessagePart},
    error::CoreError,
    provider::{CanonicalGenerationRequest, MockProvider, Provider, ProviderEvent},
    storage::Storage,
};

pub trait EventSink: Send + Sync {
    fn add(&self, event: GenerationEvent);
    fn add_error(&self, error: CoreError);
}

struct SessionControl {
    conversation_id: String,
    cancellation: CancellationToken,
    abort: AbortHandle,
}

pub struct CoreInner {
    pub storage: Arc<Storage>,
    executor: GenerationExecutor,
    sessions: Mutex<HashMap<String, SessionControl>>,
}

impl CoreInner {
    pub fn new(storage: Storage) -> Result<Self, CoreError> {
        Ok(Self {
            storage: Arc::new(storage),
            executor: GenerationExecutor::new()?,
            sessions: Mutex::new(HashMap::new()),
        })
    }

    pub fn start_generation(
        self: &Arc<Self>,
        conversation_id: String,
        user_text: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let user_text = user_text.trim().to_owned();
        let started = self
            .storage
            .start_generation(&conversation_id, &user_text)?;
        let generation_id = started.generation_id.clone();
        let assistant_message_id = started.assistant_message_id.clone();
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let (start_sender, start_receiver) = tokio::sync::oneshot::channel();
        let storage = Arc::clone(&self.storage);
        let weak_inner = Arc::downgrade(self);
        let task_generation_id = generation_id.clone();
        let task_conversation_id = conversation_id.clone();
        let task = self.executor.handle().spawn(
            async move {
                if start_receiver.await.is_err() {
                    return;
                }
                run_session(
                    storage,
                    task_conversation_id,
                    user_text,
                    task_generation_id.clone(),
                    assistant_message_id,
                    task_cancellation,
                    sink,
                )
                .await;
                if let Some(inner) = weak_inner.upgrade()
                    && let Ok(mut sessions) = inner.sessions.lock()
                {
                    sessions.remove(&task_generation_id);
                }
            }
            .instrument(tracing::info_span!(
                "generation",
                generation_id = %generation_id,
                conversation_id = %conversation_id,
                provider = "mock",
                model = "deterministic"
            )),
        );
        self.sessions
            .lock()
            .map_err(|_| CoreError::internal("generation controls lock was poisoned"))?
            .insert(
                generation_id.clone(),
                SessionControl {
                    conversation_id,
                    cancellation,
                    abort: task.abort_handle(),
                },
            );
        let _ = start_sender.send(());
        Ok(generation_id)
    }

    pub fn cancel_generation(&self, generation_id: &str) -> Result<bool, CoreError> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| CoreError::internal("generation controls lock was poisoned"))?;
        let Some(control) = sessions.get(generation_id) else {
            return Ok(false);
        };
        control.cancellation.cancel();
        Ok(true)
    }

    pub fn cancel_conversation_generation(&self, conversation_id: &str) -> Result<bool, CoreError> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| CoreError::internal("generation controls lock was poisoned"))?;
        let mut cancelled = false;
        for control in sessions.values() {
            if control.conversation_id == conversation_id {
                control.cancellation.cancel();
                cancelled = true;
            }
        }
        Ok(cancelled)
    }
}

enum GenerationExecutor {
    Borrowed(tokio::runtime::Handle),
    Owned(tokio::runtime::Runtime),
}

impl GenerationExecutor {
    fn new() -> Result<Self, CoreError> {
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => Ok(Self::Borrowed(handle)),
            Err(_) => tokio::runtime::Runtime::new()
                .map(Self::Owned)
                .map_err(|error| {
                    CoreError::internal(format!("could not start async runtime: {error}"))
                }),
        }
    }

    fn handle(&self) -> &tokio::runtime::Handle {
        match self {
            Self::Borrowed(handle) => handle,
            Self::Owned(runtime) => runtime.handle(),
        }
    }
}

impl Drop for CoreInner {
    fn drop(&mut self) {
        if let Ok(sessions) = self.sessions.get_mut() {
            for control in sessions.values() {
                control.cancellation.cancel();
                control.abort.abort();
            }
        }
    }
}

async fn run_session(
    storage: Arc<Storage>,
    _conversation_id: String,
    user_text: String,
    generation_id: String,
    assistant_message_id: String,
    cancellation: CancellationToken,
    sink: Arc<dyn EventSink>,
) {
    sink.add(GenerationEvent::Started {
        generation_id: generation_id.clone(),
        assistant_message_id: assistant_message_id.clone(),
    });
    let request = CanonicalGenerationRequest { user_text };
    let provider = MockProvider {};
    let mut stream = provider.generate(request, cancellation.clone());
    let mut parts = Vec::new();

    loop {
        let event = tokio::select! {
            biased;
            () = cancellation.cancelled() => {
                finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
                return;
            }
            event = stream.next() => event,
        };
        let Some(event) = event else {
            if cancellation.is_cancelled() {
                finish_cancelled(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &parts,
                    &sink,
                );
            } else {
                finish_failed(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &mut parts,
                    CoreError::protocol("provider stream ended without a terminal event"),
                    &sink,
                );
            }
            return;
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
            ProviderEvent::Completed => {
                match storage.finish_generation(
                    &generation_id,
                    &assistant_message_id,
                    GenerationStatus::Completed,
                    &parts,
                    None,
                ) {
                    Ok(()) => sink.add(GenerationEvent::Completed {
                        generation_id,
                        assistant_message_id,
                    }),
                    Err(error) => sink.add_error(error),
                }
                return;
            }
            ProviderEvent::Failed(error) => {
                finish_failed(
                    &storage,
                    &generation_id,
                    &assistant_message_id,
                    &mut parts,
                    error,
                    &sink,
                );
                return;
            }
        }
    }
}

fn finish_cancelled(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &[MessagePart],
    sink: &Arc<dyn EventSink>,
) {
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Cancelled,
        parts,
        None,
    ) {
        Ok(()) => sink.add(GenerationEvent::Cancelled {
            generation_id: generation_id.to_owned(),
            assistant_message_id: assistant_message_id.to_owned(),
        }),
        Err(error) => sink.add_error(error),
    }
}

fn finish_failed(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &mut Vec<MessagePart>,
    error: CoreError,
    sink: &Arc<dyn EventSink>,
) {
    parts.push(MessagePart::Error {
        kind: format!("{:?}", error.kind).to_lowercase(),
        message: error.user_message.clone(),
    });
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Failed,
        parts,
        Some(&error),
    ) {
        Ok(()) => sink.add(GenerationEvent::Failed {
            generation_id: generation_id.to_owned(),
            assistant_message_id: assistant_message_id.to_owned(),
            error,
        }),
        Err(storage_error) => sink.add_error(storage_error),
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
    use crate::domain::MessageStatus;
    use tokio::sync::mpsc;

    struct ChannelSink(mpsc::UnboundedSender<GenerationEvent>);

    impl EventSink for ChannelSink {
        fn add(&self, event: GenerationEvent) {
            let _ = self.0.send(event);
        }

        fn add_error(&self, error: CoreError) {
            panic!("unexpected event stream error: {error:?}");
        }
    }

    fn test_core() -> (tempfile::TempDir, Arc<CoreInner>, String) {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        (
            directory,
            Arc::new(CoreInner::new(storage).unwrap()),
            conversation_id,
        )
    }

    async fn next_event(
        receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>,
    ) -> GenerationEvent {
        tokio::time::timeout(std::time::Duration::from_secs(2), receiver.recv())
            .await
            .expect("generation timed out")
            .expect("event stream ended before terminal event")
    }

    #[tokio::test]
    async fn success_is_persisted_before_completed_event() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert_eq!(
            messages[1].parts,
            vec![MessagePart::Text {
                text: "Mock response: hello".to_owned()
            }]
        );
    }

    #[tokio::test]
    async fn cancellation_stops_and_persists_partial_response() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(
                conversation_id.clone(),
                "a response with several chunks".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::TextDelta { .. }
            ) {
                break;
            }
        }
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert!(!messages[1].parts.is_empty());
    }

    #[tokio::test]
    async fn provider_failure_is_structured_and_persisted() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "/fail".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, crate::error::CoreErrorKind::Provider);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
        assert!(matches!(messages[1].parts[0], MessagePart::Error { .. }));
    }

    #[tokio::test]
    async fn provider_eof_is_protocol_failure_not_cancellation() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "/eof".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, crate::error::CoreErrorKind::Protocol);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
    }

    #[tokio::test]
    async fn conversation_cancel_works_before_started_is_consumed() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "one two three".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        assert!(
            core.cancel_conversation_generation(&conversation_id)
                .unwrap()
        );

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
    }

    #[tokio::test]
    async fn native_reasoning_stays_separate_from_final_text() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "/reason demo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert!(matches!(
            messages[1].parts.as_slice(),
            [
                MessagePart::NativeReasoning { .. },
                MessagePart::Text { .. }
            ]
        ));
    }

    #[tokio::test]
    async fn dropping_core_releases_ownership_and_recovery_marks_interrupted() {
        let (directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "one two three four five six seven eight nine ten".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        assert!(matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Started { .. }
        ));

        let weak_core = Arc::downgrade(&core);
        drop(core);
        assert!(weak_core.upgrade().is_none());

        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Interrupted);
    }
}
