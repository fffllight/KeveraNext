use std::{collections::VecDeque, time::Duration};

use futures_util::{StreamExt, stream};
use reqwest::{Client, StatusCode, Url, header};
use rustls::{ClientConfig, RootCertStore};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreErrorKind};

use super::{
    CanonicalGenerationRequest, Provider, ProviderEvent, ProviderFinishReason, ProviderFuture,
    ProviderStream, TokenUsage, sse::SseDecoder,
};

const MAX_ERROR_BODY_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug)]
pub(crate) struct OpenAiCompatibleConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

pub(crate) struct OpenAiCompatibleProvider {
    client: Client,
    endpoint: Url,
    api_key: String,
    model: String,
}

impl OpenAiCompatibleProvider {
    pub(crate) fn new(config: OpenAiCompatibleConfig) -> Result<Self, CoreError> {
        let base_url = config.base_url.trim().trim_end_matches('/');
        let api_key = config.api_key.trim();
        let model = config.model.trim();
        if base_url.is_empty() || api_key.is_empty() || model.is_empty() {
            return Err(CoreError::invalid_input(
                "Base URL, API key, and model are required.",
            ));
        }
        let parsed_base = Url::parse(base_url)
            .map_err(|error| CoreError::invalid_input(format!("Base URL is invalid: {error}")))?;
        if !matches!(parsed_base.scheme(), "http" | "https")
            || parsed_base.host_str().is_none()
            || parsed_base.query().is_some()
            || parsed_base.fragment().is_some()
        {
            return Err(CoreError::invalid_input(
                "Base URL must be an HTTP(S) API root without a query or fragment.",
            ));
        }
        if parsed_base
            .path()
            .trim_end_matches('/')
            .ends_with("/chat/completions")
        {
            return Err(CoreError::invalid_input(
                "Base URL must be the API root, not the chat/completions endpoint.",
            ));
        }
        let endpoint = Url::parse(&format!("{base_url}/chat/completions")).map_err(|error| {
            CoreError::invalid_input(format!("Could not build provider endpoint: {error}"))
        })?;
        let root_store = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let tls = ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();
        let client = Client::builder()
            .tls_backend_preconfigured(tls)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| {
                CoreError::internal(format!("could not build HTTP client: {error}"))
            })?;
        Ok(Self {
            client,
            endpoint,
            api_key: api_key.to_owned(),
            model: model.to_owned(),
        })
    }
}

impl Provider for OpenAiCompatibleProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        let client = self.client.clone();
        let endpoint = self.endpoint.clone();
        let api_key = self.api_key.clone();
        let body = ChatCompletionRequest {
            model: self.model.clone(),
            messages: request
                .messages
                .into_iter()
                .map(|message| ChatMessage {
                    role: message.role.as_str(),
                    content: message.content,
                })
                .collect(),
            stream: true,
        };
        Box::pin(async move {
            let endpoint_host = endpoint.host_str().unwrap_or("unknown").to_owned();
            let response = client
                .post(endpoint)
                .bearer_auth(api_key)
                .header(header::ACCEPT, "text/event-stream")
                .json(&body)
                .send()
                .await
                .map_err(|error| CoreError::network(format!("request failed: {error}")))?;
            let status = response.status();
            tracing::debug!(provider = "openai_compatible", %endpoint_host, %status, "provider response");
            if !status.is_success() {
                return Err(decode_http_error(response).await);
            }
            Ok(decode_stream(response.bytes_stream()) as ProviderStream)
        })
    }
}

#[derive(Serialize)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessage>,
    stream: bool,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<UsageDto>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct Delta {
    content: Option<String>,
    reasoning_content: Option<String>,
    reasoning: Option<String>,
    tool_calls: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct UsageDto {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

struct DecodeState<S> {
    body: S,
    sse: SseDecoder,
    pending: VecDeque<ProviderEvent>,
    finish_reason: Option<ProviderFinishReason>,
    terminal: bool,
}

fn decode_stream<S, B>(body: S) -> ProviderStream
where
    S: futures_util::Stream<Item = Result<B, reqwest::Error>> + Send + Unpin + 'static,
    B: AsRef<[u8]> + Send + 'static,
{
    let state = DecodeState {
        body,
        sse: SseDecoder::default(),
        pending: VecDeque::new(),
        finish_reason: None,
        terminal: false,
    };
    Box::pin(stream::unfold(state, |mut state| async move {
        loop {
            if let Some(event) = state.pending.pop_front() {
                return Some((event, state));
            }
            if state.terminal {
                return None;
            }
            match state.body.next().await {
                Some(Ok(bytes)) => match state.sse.push(bytes.as_ref()) {
                    Ok(events) => {
                        for data in events {
                            if let Err(error) = decode_data(&data, &mut state) {
                                state.pending.push_back(ProviderEvent::Failed(error));
                                state.terminal = true;
                                break;
                            }
                            if state.terminal {
                                break;
                            }
                        }
                    }
                    Err(error) => {
                        state.pending.push_back(ProviderEvent::Failed(error));
                        state.terminal = true;
                    }
                },
                Some(Err(error)) => {
                    state
                        .pending
                        .push_back(ProviderEvent::Failed(CoreError::network(format!(
                            "response stream failed: {error}"
                        ))));
                    state.terminal = true;
                }
                None => {
                    if let Err(error) = state.sse.finish().and_then(|events| {
                        for data in events {
                            decode_data(&data, &mut state)?;
                        }
                        Ok(())
                    }) {
                        state.pending.push_back(ProviderEvent::Failed(error));
                    }
                    if !state.terminal {
                        state
                            .pending
                            .push_back(ProviderEvent::Failed(CoreError::protocol(
                                "OpenAI-compatible stream ended before [DONE]",
                            )));
                        state.terminal = true;
                    }
                }
            }
        }
    }))
}

fn decode_data<S>(data: &str, state: &mut DecodeState<S>) -> Result<(), CoreError> {
    if data.trim() == "[DONE]" {
        let finish_reason = state.finish_reason.ok_or_else(|| {
            CoreError::protocol("OpenAI-compatible stream ended without a finish reason")
        })?;
        state
            .pending
            .push_back(ProviderEvent::Completed(finish_reason));
        state.terminal = true;
        return Ok(());
    }
    if state.finish_reason.is_some() {
        let usage_only: StreamChunk = serde_json::from_str(data).map_err(|error| {
            CoreError::protocol(format!("malformed OpenAI stream event: {error}"))
        })?;
        if !usage_only.choices.is_empty() {
            return Err(CoreError::protocol(
                "OpenAI-compatible stream emitted choices after finish reason",
            ));
        }
        push_usage(usage_only.usage, &mut state.pending);
        return Ok(());
    }
    let chunk: StreamChunk = serde_json::from_str(data)
        .map_err(|error| CoreError::protocol(format!("malformed OpenAI stream event: {error}")))?;
    if chunk.choices.len() > 1 {
        return Err(CoreError::protocol(
            "OpenAI-compatible stream returned multiple choices",
        ));
    }
    if let Some(choice) = chunk.choices.into_iter().next() {
        if choice.delta.tool_calls.as_ref().is_some_and(|value| {
            !value.is_null() && value.as_array().is_none_or(|items| !items.is_empty())
        }) {
            return Err(CoreError::provider(
                "tool calls are not supported in the current generation runtime",
            ));
        }
        if let Some(reasoning) = choice
            .delta
            .reasoning_content
            .or(choice.delta.reasoning)
            .filter(|value| !value.is_empty())
        {
            state
                .pending
                .push_back(ProviderEvent::ReasoningDelta(reasoning));
        }
        if let Some(content) = choice.delta.content.filter(|value| !value.is_empty()) {
            state.pending.push_back(ProviderEvent::TextDelta(content));
        }
        if let Some(reason) = choice.finish_reason {
            state.finish_reason = Some(match reason.as_str() {
                "stop" => ProviderFinishReason::Stop,
                "length" => ProviderFinishReason::Length,
                "tool_calls" => {
                    return Err(CoreError::provider(
                        "the model requested tools, which are not supported yet",
                    ));
                }
                "content_filter" => {
                    return Err(CoreError::provider(
                        "the model response was blocked by the provider content filter",
                    ));
                }
                other => {
                    return Err(CoreError::protocol(format!(
                        "unsupported OpenAI finish reason: {other}"
                    )));
                }
            });
        }
    }
    push_usage(chunk.usage, &mut state.pending);
    Ok(())
}

fn push_usage(usage: Option<UsageDto>, pending: &mut VecDeque<ProviderEvent>) {
    if let Some(usage) = usage {
        pending.push_back(ProviderEvent::UsageUpdated(TokenUsage {
            input_tokens: usage.prompt_tokens,
            output_tokens: usage.completion_tokens,
            total_tokens: usage.total_tokens,
        }));
    }
}

async fn decode_http_error(response: reqwest::Response) -> CoreError {
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_owned();
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while body.len() < MAX_ERROR_BODY_BYTES {
        match stream.next().await {
            Some(Ok(bytes)) => {
                let remaining = MAX_ERROR_BODY_BYTES - body.len();
                body.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
            }
            Some(Err(error)) => {
                return CoreError::network(format!(
                    "HTTP {status} error body failed while reading: {error}"
                ));
            }
            None => break,
        }
    }
    let safe_body = String::from_utf8_lossy(&body).replace(['\r', '\n'], " ");
    let message = serde_json::from_slice::<ErrorEnvelope>(&body)
        .ok()
        .and_then(|value| value.error.message)
        .filter(|value| !value.trim().is_empty());
    let debug = format!("HTTP {status}; content-type={content_type}; body={safe_body}");
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CoreError::authentication(
            message.unwrap_or_else(|| "The provider rejected the API credentials.".to_owned()),
            debug,
        ),
        StatusCode::TOO_MANY_REQUESTS => CoreError::rate_limit(
            message.unwrap_or_else(|| "The provider rate limit was reached.".to_owned()),
            debug,
        ),
        _ => CoreError {
            kind: CoreErrorKind::Provider,
            user_message: message
                .unwrap_or_else(|| format!("The model provider returned HTTP {status}.")),
            debug_context: debug,
        },
    }
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorObject,
}

#[derive(Deserialize)]
struct ErrorObject {
    message: Option<String>,
}
