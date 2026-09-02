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
    domain::{GenerationStatus, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    provider::{
        CanonicalGenerationRequest, CanonicalMessage, CanonicalMessageRole,
        GeminiInteractionsConfig, GeminiInteractionsProvider, MockProvider, OpenAiCompatibleConfig,
        OpenAiCompatibleProvider, Provider, ProviderContinuation, ProviderEvent,
    },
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

struct SessionContext {
    generation_id: String,
    assistant_message_id: String,
    provider_name: String,
    provider_model: String,
}

pub struct CoreInner {
    pub storage: Arc<Storage>,
    executor: GenerationExecutor,
    provider: Mutex<ActiveProvider>,
    sessions: Mutex<HashMap<String, SessionControl>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Mock,
    OpenAiCompatible,
    Gemini,
}

struct ActiveProvider {
    instance: Arc<dyn Provider>,
    summary: ProviderSummary,
}

impl CoreInner {
    pub fn new(storage: Storage) -> Result<Self, CoreError> {
        Ok(Self {
            storage: Arc::new(storage),
            executor: GenerationExecutor::new()?,
            provider: Mutex::new(ActiveProvider {
                instance: Arc::new(MockProvider::default()),
                summary: ProviderSummary {
                    kind: ProviderKind::Mock,
                    base_url: None,
                    model: "deterministic".to_owned(),
                },
            }),
            sessions: Mutex::new(HashMap::new()),
        })
    }

    pub fn provider_summary(&self) -> Result<ProviderSummary, CoreError> {
        self.provider
            .lock()
            .map(|provider| provider.summary.clone())
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))
    }

    pub fn use_mock_provider(&self) -> Result<ProviderSummary, CoreError> {
        let active = ActiveProvider {
            instance: Arc::new(MockProvider::default()),
            summary: ProviderSummary {
                kind: ProviderKind::Mock,
                base_url: None,
                model: "deterministic".to_owned(),
            },
        };
        let summary = active.summary.clone();
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? = active;
        Ok(summary)
    }

    pub fn configure_open_ai_compatible(
        &self,
        base_url: String,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummary, CoreError> {
        let config = OpenAiCompatibleConfig {
            base_url,
            api_key,
            model,
        };
        let instance = OpenAiCompatibleProvider::new(config.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::OpenAiCompatible,
            base_url: Some(config.base_url.trim().trim_end_matches('/').to_owned()),
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: Arc::new(instance),
                summary: summary.clone(),
            };
        Ok(summary)
    }

    pub fn configure_gemini(
        &self,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummary, CoreError> {
        let config = GeminiInteractionsConfig { api_key, model };
        let instance = GeminiInteractionsProvider::new(config.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::Gemini,
            base_url: None,
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: Arc::new(instance),
                summary: summary.clone(),
            };
        Ok(summary)
    }

    pub fn start_generation(
        self: &Arc<Self>,
        conversation_id: String,
        user_text: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let user_text = user_text.trim().to_owned();
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let prior_messages = self.storage.load_messages(&conversation_id)?;
        let continuations = self
            .storage
            .load_provider_continuations(&conversation_id, provider_name)?;
        let request = canonical_request(prior_messages, &user_text, continuations)?;
        let started = self
            .storage
            .start_generation(&conversation_id, &user_text, provider_name)?;
        let generation_id = started.generation_id.clone();
        let assistant_message_id = started.assistant_message_id.clone();
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let provider_model = provider_summary.model.clone();
        let task_provider_model = provider_model.clone();
        let (start_sender, start_receiver) = tokio::sync::oneshot::channel();
        let storage = Arc::clone(&self.storage);
        let weak_inner = Arc::downgrade(self);
        let task_generation_id = generation_id.clone();
        let task = self.executor.handle().spawn(
            async move {
                if start_receiver.await.is_err() {
                    return;
                }
                run_session(
                    storage,
                    request,
                    provider,
                    SessionContext {
                        generation_id: task_generation_id.clone(),
                        assistant_message_id,
                        provider_name: provider_name.to_owned(),
                        provider_model: task_provider_model,
                    },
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
                provider = provider_name,
                model = %provider_model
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
    request: CanonicalGenerationRequest,
    provider: Arc<dyn Provider>,
    context: SessionContext,
    cancellation: CancellationToken,
    sink: Arc<dyn EventSink>,
) {
    let SessionContext {
        generation_id,
        assistant_message_id,
        provider_name,
        provider_model,
    } = context;
    sink.add(GenerationEvent::Started {
        generation_id: generation_id.clone(),
        assistant_message_id: assistant_message_id.clone(),
    });
    let mut parts = Vec::new();
    let mut stream = tokio::select! {
        biased;
        () = cancellation.cancelled() => {
            finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
            return;
        }
        result = provider.generate(request) => match result {
            Ok(stream) => stream,
            Err(error) => {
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
        },
    };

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
            ProviderEvent::UsageUpdated(usage) => {
                sink.add(GenerationEvent::UsageUpdated {
                    generation_id: generation_id.clone(),
                    input_tokens: usage.input_tokens,
                    output_tokens: usage.output_tokens,
                    total_tokens: usage.total_tokens,
                });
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
                match storage.finish_generation_with_continuation(
                    &generation_id,
                    &assistant_message_id,
                    GenerationStatus::Completed,
                    &parts,
                    None,
                    continuation.as_ref(),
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

fn canonical_request(
    messages: Vec<Message>,
    user_text: &str,
    continuations: Vec<ProviderContinuation>,
) -> Result<CanonicalGenerationRequest, CoreError> {
    let mut projected = Vec::new();
    for message in messages {
        if message.status != MessageStatus::Complete {
            continue;
        }
        let role = match message.role {
            MessageRole::System => CanonicalMessageRole::System,
            MessageRole::User => CanonicalMessageRole::User,
            MessageRole::Assistant => CanonicalMessageRole::Assistant,
            MessageRole::Tool => {
                return Err(CoreError::invalid_input(
                    "Tool messages are not supported by the current provider runtime.",
                ));
            }
        };
        let mut content = String::new();
        for part in message.parts {
            match part {
                MessagePart::Text { text } => content.push_str(&text),
                MessagePart::NativeReasoning { .. } | MessagePart::TaggedDraft { .. } => {}
                MessagePart::Error { .. } => {}
                MessagePart::Image { .. }
                | MessagePart::File { .. }
                | MessagePart::ToolCall { .. }
                | MessagePart::ToolResult { .. }
                | MessagePart::Reference { .. } => {
                    return Err(CoreError::invalid_input(
                        "The conversation contains content unsupported by this provider phase.",
                    ));
                }
            }
        }
        if !content.is_empty() {
            projected.push(CanonicalMessage {
                source_message_id: Some(message.id),
                role,
                content,
            });
        }
    }
    projected.push(CanonicalMessage {
        source_message_id: None,
        role: CanonicalMessageRole::User,
        content: user_text.to_owned(),
    });
    Ok(CanonicalGenerationRequest {
        messages: projected,
        continuations,
    })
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
    use std::time::Duration;

    use super::*;
    use crate::{domain::MessageStatus, error::CoreErrorKind};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::{mpsc, oneshot},
    };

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

    struct TestResponse {
        status: u16,
        reason: &'static str,
        content_type: &'static str,
        chunks: Vec<(Duration, Vec<u8>)>,
    }

    struct TestServer {
        base_url: String,
        request: oneshot::Receiver<String>,
        client_closed: oneshot::Receiver<bool>,
    }

    async fn test_server(response: TestResponse) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (request_sender, request) = oneshot::channel();
        let (closed_sender, client_closed) = oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let raw_request = read_http_request(&mut socket).await;
            let _ = request_sender.send(raw_request);
            let body_length = response
                .chunks
                .iter()
                .map(|(_, chunk)| chunk.len())
                .sum::<usize>();
            let headers = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.status, response.reason, response.content_type, body_length
            );
            if socket.write_all(headers.as_bytes()).await.is_err() {
                let _ = closed_sender.send(true);
                return;
            }
            let (mut reader, mut writer) = tokio::io::split(socket);
            let mut probe = [0_u8; 1];
            for (delay, chunk) in response.chunks {
                tokio::select! {
                    result = reader.read(&mut probe) => {
                        let _ = closed_sender.send(matches!(result, Ok(0) | Err(_)));
                        return;
                    }
                    () = tokio::time::sleep(delay) => {}
                }
                if writer.write_all(&chunk).await.is_err() {
                    let _ = closed_sender.send(true);
                    return;
                }
                let _ = writer.flush().await;
            }
            let _ = writer.shutdown().await;
            let _ = closed_sender.send(false);
        });
        TestServer {
            base_url: format!("http://{address}/v1"),
            request,
            client_closed,
        }
    }

    async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 2048];
        loop {
            let read = socket.read(&mut buffer).await.unwrap();
            assert!(read > 0, "client closed before request completed");
            bytes.extend_from_slice(&buffer[..read]);
            let Some(header_end) = bytes.windows(4).position(|item| item == b"\r\n\r\n") else {
                assert!(
                    bytes.len() < 64 * 1024,
                    "test request headers were too large"
                );
                continue;
            };
            let body_start = header_end + 4;
            let headers = String::from_utf8_lossy(&bytes[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if bytes.len() >= body_start + content_length {
                bytes.truncate(body_start + content_length);
                return String::from_utf8(bytes).unwrap();
            }
        }
    }

    fn configure_network(core: &CoreInner, base_url: String) {
        core.configure_open_ai_compatible(
            base_url,
            "test-secret".to_owned(),
            "test-model".to_owned(),
        )
        .unwrap();
    }

    fn configure_gemini_test(core: &CoreInner, base_url: String) {
        let base_url = base_url.strip_suffix("/v1").unwrap_or(&base_url);
        let instance = GeminiInteractionsProvider::new_with_base_url(
            GeminiInteractionsConfig {
                api_key: "test-gemini-secret".to_owned(),
                model: "test-gemini".to_owned(),
            },
            base_url,
        )
        .unwrap();
        *core.provider.lock().unwrap() = ActiveProvider {
            instance: Arc::new(instance),
            summary: ProviderSummary {
                kind: ProviderKind::Gemini,
                base_url: None,
                model: "test-gemini".to_owned(),
            },
        };
    }

    fn gemini_success(answer: &str, signature: Option<&str>) -> Vec<u8> {
        let thought = signature.map_or_else(String::new, |signature| {
            format!(
                concat!(
                    "event: step.start\n",
                    "data: {{\"index\":0,\"step\":{{\"type\":\"thought\"}},\"event_type\":\"step.start\"}}\n\n",
                    "event: step.delta\n",
                    "data: {{\"index\":0,\"delta\":{{\"signature\":\"{signature}\",\"type\":\"thought_signature\"}},\"event_type\":\"step.delta\"}}\n\n",
                    "event: step.stop\n",
                    "data: {{\"index\":0,\"event_type\":\"step.stop\"}}\n\n"
                ),
                signature = signature,
            )
        });
        let output_index = usize::from(signature.is_some());
        format!(
            concat!(
                "event: interaction.created\n",
                "data: {{\"interaction\":{{\"status\":\"in_progress\"}},\"event_type\":\"interaction.created\"}}\n\n",
                "{thought}",
                "event: step.start\n",
                "data: {{\"index\":{output_index},\"step\":{{\"type\":\"model_output\"}},\"event_type\":\"step.start\"}}\n\n",
                "event: step.delta\n",
                "data: {{\"index\":{output_index},\"delta\":{{\"text\":{answer_json},\"type\":\"text\"}},\"event_type\":\"step.delta\"}}\n\n",
                "event: step.stop\n",
                "data: {{\"index\":{output_index},\"event_type\":\"step.stop\"}}\n\n",
                "event: interaction.completed\n",
                "data: {{\"interaction\":{{\"status\":\"completed\",\"usage\":{{\"total_input_tokens\":2,\"total_output_tokens\":3,\"total_tokens\":5}}}},\"event_type\":\"interaction.completed\"}}\n\n"
            ),
            thought = thought,
            output_index = output_index,
            answer_json = serde_json::to_string(answer).unwrap(),
        )
        .into_bytes()
    }

    fn success_tail() -> Vec<u8> {
        concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"!\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}\n\n",
            "data: [DONE]\n\n"
        )
        .as_bytes()
        .to_vec()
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

    #[tokio::test]
    async fn openai_request_and_streaming_protocol_reach_canonical_events() {
        let reasoning =
            b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think \"},\"finish_reason\":null}]}\r\n\r\n"
                .to_vec();
        let text_event =
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好🙂\"},\"finish_reason\":null}]}\n\n"
                .as_bytes()
                .to_vec();
        let utf8_start = text_event.iter().position(|byte| *byte >= 0x80).unwrap();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, reasoning),
                (
                    Duration::from_millis(5),
                    text_event[..utf8_start + 1].to_vec(),
                ),
                (
                    Duration::from_millis(5),
                    text_event[utf8_start + 1..].to_vec(),
                ),
                (Duration::from_millis(5), success_tail()),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let mut saw_usage = false;
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::UsageUpdated {
                    input_tokens,
                    output_tokens,
                    total_tokens,
                    ..
                } => {
                    assert_eq!(
                        (input_tokens, output_tokens, total_tokens),
                        (Some(3), Some(4), Some(7))
                    );
                    saw_usage = true;
                }
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
                _ => {}
            }
        }
        assert!(saw_usage);
        let raw_request = request.await.unwrap();
        assert!(raw_request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-secret\r\n")
        );
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("content-type: application/json\r\n")
        );
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("accept: text/event-stream\r\n")
        );
        let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
        let json: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(json["model"], "test-model");
        assert_eq!(json["stream"], true);
        assert_eq!(json["messages"][0]["role"], "user");
        assert_eq!(json["messages"][0]["content"], "hello");
        assert!(!client_closed.await.unwrap());

        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert_eq!(
            messages[1].parts,
            [
                MessagePart::NativeReasoning {
                    text: "think ".to_owned()
                },
                MessagePart::Text {
                    text: "你好🙂!".to_owned()
                }
            ]
        );
    }

    #[tokio::test]
    async fn openai_http_statuses_are_structured_and_persisted() {
        for (status, reason, expected) in [
            (401, "Unauthorized", CoreErrorKind::Authentication),
            (429, "Too Many Requests", CoreErrorKind::RateLimit),
            (500, "Internal Server Error", CoreErrorKind::Provider),
            (502, "Bad Gateway", CoreErrorKind::Provider),
            (503, "Service Unavailable", CoreErrorKind::Provider),
        ] {
            let body = if status == 502 {
                b"<html>proxy failure</html>".to_vec()
            } else {
                format!("{{\"error\":{{\"message\":\"status {status}\"}}}}").into_bytes()
            };
            let server = test_server(TestResponse {
                status,
                reason,
                content_type: if status == 502 {
                    "text/html"
                } else {
                    "application/json"
                },
                chunks: vec![(Duration::ZERO, body)],
            })
            .await;
            let (_directory, core, conversation_id) = test_core();
            configure_network(&core, server.base_url);
            let (sender, mut receiver) = mpsc::unbounded_channel();
            core.start_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
            let error = loop {
                if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                    break error;
                }
            };
            assert_eq!(
                error.kind, expected,
                "unexpected category for HTTP {status}"
            );
            assert!(error.debug_context.len() < 9 * 1024);
            let messages = core.storage.load_messages(&conversation_id).unwrap();
            assert_eq!(messages[1].status, MessageStatus::Failed);
        }
    }

    #[tokio::test]
    async fn malformed_json_eof_and_unsupported_tools_fail_explicitly() {
        for (body, expected) in [
            (
                b"data: {\"choices\":\n\n".to_vec(),
                CoreErrorKind::Protocol,
            ),
            (
                b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"},\"finish_reason\":null}]}\n\n"
                    .to_vec(),
                CoreErrorKind::Protocol,
            ),
            (
                b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"call-1\"}]},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n"
                    .to_vec(),
                CoreErrorKind::Provider,
            ),
            (b"data: [DONE]\n\n".to_vec(), CoreErrorKind::Protocol),
        ] {
            let server = test_server(TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, body)],
            })
            .await;
            let (_directory, core, conversation_id) = test_core();
            configure_network(&core, server.base_url);
            let (sender, mut receiver) = mpsc::unbounded_channel();
            core.start_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
            let error = loop {
                if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                    break error;
                }
            };
            assert_eq!(error.kind, expected);
            assert_eq!(
                core.storage.load_messages(&conversation_id).unwrap()[1].status,
                MessageStatus::Failed
            );
        }
    }

    #[tokio::test]
    async fn network_cancel_before_first_event_aborts_http_and_persists_terminal_state() {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::from_secs(5), success_tail())],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        request.await.unwrap();
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                    panic!("cancelled generation emitted content or completion")
                }
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert!(messages[1].parts.is_empty());
    }

    #[tokio::test]
    async fn network_mid_stream_cancel_keeps_partial_content_without_completion() {
        let first =
            b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"},\"finish_reason\":null}]}\n\n"
                .to_vec();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, first),
                (Duration::from_secs(5), success_tail()),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request: _,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(
                conversation_id.clone(),
                "hello".to_owned(),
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
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::Completed { .. } => panic!("cancelled stream completed"),
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert_eq!(
            messages[1].parts,
            [MessagePart::Text {
                text: "hello".to_owned()
            }]
        );
    }

    #[tokio::test]
    async fn gemini_request_continuation_survives_restart_and_is_resubmitted() {
        let first_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("first answer", Some("sig-1")),
            )],
        })
        .await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        let core = Arc::new(CoreInner::new(storage).unwrap());
        configure_gemini_test(&core, first_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "first question".to_owned(),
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
        let first_request = first_server.request.await.unwrap();
        assert!(first_request.starts_with("POST /v1beta/interactions HTTP/1.1\r\n"));
        assert!(
            first_request
                .to_ascii_lowercase()
                .contains("x-goog-api-key: test-gemini-secret\r\n")
        );
        let (_, first_body) = first_request.split_once("\r\n\r\n").unwrap();
        let first_json: serde_json::Value = serde_json::from_str(first_body).unwrap();
        assert_eq!(first_json["stream"], true);
        assert_eq!(first_json["store"], false);
        assert_eq!(first_json["input"][0]["type"], "user_input");
        assert_eq!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .len(),
            1
        );
        drop(core);

        let second_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, gemini_success("second answer", None))],
        })
        .await;
        let reopened = Arc::new(CoreInner::new(Storage::open(directory.path()).unwrap()).unwrap());
        configure_gemini_test(&reopened, second_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        reopened
            .start_generation(
                conversation_id.clone(),
                "second question".to_owned(),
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
        let second_request = second_server.request.await.unwrap();
        let (_, second_body) = second_request.split_once("\r\n\r\n").unwrap();
        let second_json: serde_json::Value = serde_json::from_str(second_body).unwrap();
        assert_eq!(second_json["input"][0]["type"], "user_input");
        assert_eq!(second_json["input"][1]["type"], "thought");
        assert_eq!(second_json["input"][1]["signature"], "sig-1");
        assert_eq!(second_json["input"][2]["type"], "model_output");
        assert_eq!(second_json["input"][3]["type"], "user_input");
    }

    #[tokio::test]
    async fn gemini_continuation_never_reaches_openai_request() {
        let gemini_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("answer", Some("private-sig")),
            )],
        })
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, gemini_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "first".to_owned(),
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

        let openai_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, success_tail())],
        })
        .await;
        configure_network(&core, openai_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id,
            "second".to_owned(),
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
        let request = openai_server.request.await.unwrap();
        assert!(!request.contains("private-sig"));
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let json: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(json["messages"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn gemini_mid_stream_cancel_drops_http_without_persisting_continuation() {
        let partial = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"text\":\"partial\",\"type\":\"text\"},\"event_type\":\"step.delta\"}\n\n"
        )
        .as_bytes()
        .to_vec();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, partial),
                (Duration::from_secs(5), gemini_success("late", None)),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request: _,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(
                conversation_id.clone(),
                "question".to_owned(),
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
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .is_empty()
        );
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert_eq!(
            messages[1].parts,
            [MessagePart::Text {
                text: "partial".to_owned()
            }]
        );
    }

    #[tokio::test]
    async fn gemini_cancel_before_first_event_drops_http_cleanly() {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::from_secs(5), gemini_success("late", None))],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_generation(
                conversation_id.clone(),
                "question".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        request.await.unwrap();
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                    panic!("cancelled Gemini request emitted content or completion")
                }
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Cancelled
        );
    }
}
