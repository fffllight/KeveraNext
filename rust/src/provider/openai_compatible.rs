use std::collections::{BTreeMap, HashSet, VecDeque};

use futures_util::{StreamExt, stream};
use reqwest::{Client, Url, header};
use serde::{Deserialize, Serialize};

use crate::{
    error::CoreError,
    tool::{ToolCall, ToolDefinition, ToolResult},
};

use super::effort::{ReasoningEffort, openai_allows_sampling, openai_normalize_effort};
use super::{
    CanonicalGenerationRequest, CanonicalMessagePart, CanonicalMessageRole,
    NewProviderContinuation, Provider, ProviderContinuation, ProviderEvent, ProviderFinishReason,
    ProviderFuture, ProviderStream, SamplingParameters, TokenUsage,
    http::{build_http_client, decode_http_error},
    sse::SseDecoder,
};

#[derive(Clone, Debug)]
pub(crate) struct OpenAiCompatibleConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub reasoning_effort: Option<ReasoningEffort>,
    /// Some local chat templates (for example Qwen's) reject any `system` role
    /// that is not the first message. When enabled, the adapter collapses every
    /// system message into one leading message in the serialized request copy.
    pub single_system_message: bool,
}

pub(crate) struct OpenAiCompatibleProvider {
    options: super::request_options::RequestOptions,
    client: Client,
    endpoint: Url,
    api_key: String,
    model: String,
    reasoning_effort: Option<ReasoningEffort>,
    single_system_message: bool,
    echo_reasoning: bool,
    completion_tokens_key: &'static str,
}

impl OpenAiCompatibleProvider {
    pub(crate) fn with_options(mut self, options: super::request_options::RequestOptions) -> Self {
        self.options = options;
        self
    }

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
        if !parsed_base.username().is_empty() || parsed_base.password().is_some() {
            return Err(CoreError::invalid_input(
                "Base URL cannot contain credentials.",
            ));
        }
        if parsed_base.scheme() == "http" && !config.allow_insecure_http {
            return Err(CoreError::invalid_input(
                "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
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
        let client = build_http_client()?;
        Ok(Self {
            options: Default::default(),
            client,
            endpoint,
            api_key: api_key.to_owned(),
            model: model.to_owned(),
            reasoning_effort: config.reasoning_effort,
            single_system_message: config.single_system_message,
            echo_reasoning: echoes_tool_turn_reasoning(parsed_base.host_str(), model),
            completion_tokens_key: completion_tokens_key(parsed_base.host_str(), model),
        })
    }
}

impl Provider for OpenAiCompatibleProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        if let Err(error) = self.options.validate_request(&request) {
            return Box::pin(async move { Err(error) });
        }
        let sampling = request.sampling.clone();
        let headers = self.options.headers.clone();
        let client = self.client.clone();
        let endpoint = self.endpoint.clone();
        let api_key = self.api_key.clone();
        let cancellation = request.cancellation.clone();
        let tool_call_extras = tool_call_extras(&self.model, &request.continuations);
        let body = match build_request(
            &self.model,
            self.reasoning_effort,
            self.single_system_message,
            self.echo_reasoning,
            request,
        ) {
            Ok(mut body) => {
                attach_tool_call_extras(&mut body, &tool_call_extras);
                body
            }
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let mut body = match self.options.apply(body) {
            Ok(body) => body,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        if let Some(sampling) = sampling {
            apply_sampling(
                &mut body,
                &sampling,
                &self.model,
                self.completion_tokens_key,
            );
        }
        Box::pin(async move {
            if let Some(c) = &cancellation
                && c.is_cancelled()
            {
                return Err(CoreError::cancelled());
            }
            let endpoint_host = endpoint.host_str().unwrap_or("unknown").to_owned();
            let response = client
                .post(endpoint)
                .headers(headers.clone())
                .bearer_auth(api_key)
                .header(header::ACCEPT, "text/event-stream")
                .json(&body)
                .send()
                .await
                .map_err(|error| CoreError::network(format!("request failed: {error}")))?;
            let status = response.status();
            tracing::debug!(provider = "openai_compatible", %endpoint_host, %status, "provider response");
            if !status.is_success() {
                return Err(super::request_options::redact_error(
                    &headers,
                    decode_http_error(response).await,
                ));
            }
            Ok(Box::pin(
                decode_stream(response.bytes_stream(), tool_call_extras)
                    .map(move |event| super::request_options::redact_event(&headers, event)),
            ) as ProviderStream)
        })
    }
}

/// Runs on the final body so custom-body `reasoning_effort` overrides count.
fn apply_sampling(
    body: &mut serde_json::Value,
    sampling: &SamplingParameters,
    model: &str,
    tokens_key: &str,
) {
    let wire_effort = body["reasoning_effort"].as_str();
    let allows_sampling = openai_allows_sampling(model, wire_effort);
    for (key, value, gated) in [
        ("temperature", sampling.temperature, true),
        ("top_p", sampling.top_p, true),
        ("frequency_penalty", sampling.frequency_penalty, false),
        ("presence_penalty", sampling.presence_penalty, false),
    ] {
        if let Some(value) = value {
            if gated && !allows_sampling {
                tracing::debug!(provider = "openai_compatible", %model, key, "dropping sampling parameter rejected while reasoning");
                continue;
            }
            body[key] = serde_json::json!(value);
        }
    }
    if let Some(tokens) = sampling.max_output_tokens {
        body[tokens_key] = serde_json::json!(tokens);
    }
}

/// OpenAI deprecated `max_tokens` (o-series and GPT-5 reject it); Azure OpenAI
/// and MiMo only accept `max_completion_tokens`. Other compatible endpoints
/// widely still expect `max_tokens`.
fn completion_tokens_key(host: Option<&str>, model: &str) -> &'static str {
    let host = host.unwrap_or_default().to_ascii_lowercase();
    let model = model.to_ascii_lowercase();
    let name = model.rsplit('/').next().unwrap_or(&model);
    if host == "api.openai.com"
        || host.ends_with("openai.azure.com")
        || host.contains("xiaomimimo")
        || name.starts_with("mimo-")
    {
        "max_completion_tokens"
    } else {
        "max_tokens"
    }
}

#[derive(Serialize, Debug)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<OpenAiTool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
}

#[derive(Serialize, Debug, PartialEq)]
struct ChatMessage {
    role: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<ChatMessageContent>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<AssistantToolCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_content: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(untagged)]
enum ChatMessageContent {
    Text(String),
    Parts(Vec<OpenAiContentPart>),
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
enum OpenAiContentPart {
    Text { text: String },
    ImageUrl { image_url: OpenAiImageUrl },
}

#[derive(Serialize, Debug, PartialEq)]
struct OpenAiImageUrl {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<&'static str>,
}

#[derive(Serialize, Debug, PartialEq)]
struct AssistantToolCall {
    id: String,
    #[serde(rename = "type")]
    call_type: &'static str,
    function: AssistantFunctionCall,
    #[serde(skip_serializing_if = "Option::is_none")]
    extra_content: Option<serde_json::Value>,
}

#[derive(Serialize, Debug, PartialEq)]
struct AssistantFunctionCall {
    name: String,
    arguments: String,
}

#[derive(Serialize, Debug, PartialEq)]
struct OpenAiTool {
    #[serde(rename = "type")]
    tool_type: &'static str,
    function: OpenAiFunctionDefinition,
}

#[derive(Serialize, Debug, PartialEq)]
struct OpenAiFunctionDefinition {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

fn build_request(
    model: &str,
    effort: Option<ReasoningEffort>,
    single_system_message: bool,
    echo_reasoning: bool,
    request: CanonicalGenerationRequest,
) -> Result<ChatCompletionRequest, CoreError> {
    if let Some(c) = &request.cancellation
        && c.is_cancelled()
    {
        return Err(CoreError::cancelled());
    }
    let mut messages = Vec::new();
    for message in request.messages {
        match message.role {
            CanonicalMessageRole::System => {
                let mut text = String::new();
                for part in message.parts {
                    match part {
                        CanonicalMessagePart::Text(value) => text.push_str(&value),
                        CanonicalMessagePart::Reasoning(_) => {}
                        CanonicalMessagePart::Image { .. } => {
                            return Err(CoreError::protocol(
                                "OpenAI system messages cannot contain image parts",
                            ));
                        }
                        CanonicalMessagePart::ToolCall(_)
                        | CanonicalMessagePart::ToolResult { .. } => {
                            return Err(CoreError::protocol(
                                "OpenAI system and user messages cannot contain tool parts",
                            ));
                        }
                    }
                }
                messages.push(ChatMessage {
                    role: "system",
                    name: message.name.clone(),
                    content: Some(ChatMessageContent::Text(text)),
                    tool_calls: Vec::new(),
                    tool_call_id: None,
                    reasoning_content: None,
                });
            }
            CanonicalMessageRole::User => {
                let has_images = message
                    .parts
                    .iter()
                    .any(|part| matches!(part, CanonicalMessagePart::Image { .. }));
                if has_images {
                    let mut content_parts = Vec::new();
                    for part in message.parts {
                        match part {
                            CanonicalMessagePart::Text(value) => {
                                if !value.is_empty() {
                                    content_parts.push(OpenAiContentPart::Text { text: value });
                                }
                            }
                            CanonicalMessagePart::Reasoning(_) => {}
                            CanonicalMessagePart::Image {
                                asset_id,
                                mime_type,
                                ..
                            } => {
                                if let Some(c) = &request.cancellation
                                    && c.is_cancelled()
                                {
                                    return Err(CoreError::cancelled());
                                }
                                if mime_type == "image/gif" {
                                    return Err(CoreError::invalid_input(
                                        "GIF format is not supported for vision requests.",
                                    ));
                                }
                                if !matches!(
                                    mime_type.as_str(),
                                    "image/jpeg" | "image/png" | "image/webp"
                                ) {
                                    return Err(CoreError::invalid_input(format!(
                                        "Image format '{mime_type}' is not supported for vision requests.",
                                    )));
                                }
                                let resolver =
                                    request.asset_resolver.as_ref().ok_or_else(|| {
                                        CoreError::storage(
                                            "Asset resolver is not available for vision request.",
                                        )
                                    })?;
                                let (_asset, path) = resolver.resolve_asset(&asset_id)?;
                                let bytes = std::fs::read(&path).map_err(|e| {
                                    CoreError::storage(format!("Could not read asset file: {e}"))
                                })?;
                                use base64::prelude::{BASE64_STANDARD, Engine};
                                let encoded = BASE64_STANDARD.encode(&bytes);
                                content_parts.push(OpenAiContentPart::ImageUrl {
                                    image_url: OpenAiImageUrl {
                                        url: format!("data:{mime_type};base64,{encoded}"),
                                        detail: None,
                                    },
                                });
                            }
                            CanonicalMessagePart::ToolCall(_)
                            | CanonicalMessagePart::ToolResult { .. } => {
                                return Err(CoreError::protocol(
                                    "OpenAI user messages cannot contain tool parts",
                                ));
                            }
                        }
                    }
                    messages.push(ChatMessage {
                        role: "user",
                        name: message.name.clone(),
                        content: Some(ChatMessageContent::Parts(content_parts)),
                        tool_calls: Vec::new(),
                        tool_call_id: None,
                        reasoning_content: None,
                    });
                } else {
                    let mut text = String::new();
                    for part in message.parts {
                        match part {
                            CanonicalMessagePart::Text(value) => text.push_str(&value),
                            CanonicalMessagePart::Reasoning(_) => {}
                            CanonicalMessagePart::Image { .. } => unreachable!(),
                            CanonicalMessagePart::ToolCall(_)
                            | CanonicalMessagePart::ToolResult { .. } => {
                                return Err(CoreError::protocol(
                                    "OpenAI system and user messages cannot contain tool parts",
                                ));
                            }
                        }
                    }
                    messages.push(ChatMessage {
                        role: "user",
                        name: message.name.clone(),
                        content: Some(ChatMessageContent::Text(text)),
                        tool_calls: Vec::new(),
                        tool_call_id: None,
                        reasoning_content: None,
                    });
                }
            }
            CanonicalMessageRole::Assistant => {
                let mut text = String::new();
                let mut reasoning = String::new();
                let mut calls = Vec::new();
                for part in message.parts {
                    match part {
                        CanonicalMessagePart::Text(value) => text.push_str(&value),
                        CanonicalMessagePart::Reasoning(value) => reasoning.push_str(&value),
                        CanonicalMessagePart::Image { .. } => {
                            return Err(CoreError::protocol(
                                "OpenAI assistant messages cannot contain image parts",
                            ));
                        }
                        CanonicalMessagePart::ToolCall(call) => {
                            calls.push(assistant_tool_call(call)?);
                        }
                        CanonicalMessagePart::ToolResult {
                            call_id,
                            name: _,
                            result,
                        } => {
                            if !text.is_empty() || !calls.is_empty() {
                                messages.push(ChatMessage {
                                    role: "assistant",
                                    name: message.name.clone(),
                                    content: (!text.is_empty()).then_some(
                                        ChatMessageContent::Text(std::mem::take(&mut text)),
                                    ),
                                    reasoning_content: tool_turn_reasoning(
                                        echo_reasoning,
                                        &calls,
                                        &mut reasoning,
                                    ),
                                    tool_calls: std::mem::take(&mut calls),
                                    tool_call_id: None,
                                });
                            }
                            messages.push(ChatMessage {
                                role: "tool",
                                name: None,
                                content: Some(ChatMessageContent::Text(tool_result_content(
                                    result,
                                )?)),
                                tool_calls: Vec::new(),
                                tool_call_id: Some(call_id),
                                reasoning_content: None,
                            });
                        }
                    }
                }
                if !text.is_empty() || !calls.is_empty() {
                    messages.push(ChatMessage {
                        role: "assistant",
                        name: message.name.clone(),
                        content: (!text.is_empty()).then_some(ChatMessageContent::Text(text)),
                        reasoning_content: tool_turn_reasoning(
                            echo_reasoning,
                            &calls,
                            &mut reasoning,
                        ),
                        tool_calls: calls,
                        tool_call_id: None,
                    });
                }
            }
        }
    }
    let tools = request
        .tool_definitions
        .into_iter()
        .map(openai_tool)
        .collect();
    let reasoning_effort = openai_normalize_effort(model, effort);
    let messages = if single_system_message {
        merge_system_messages(messages)
    } else {
        messages
    };
    Ok(ChatCompletionRequest {
        model: model.to_owned(),
        messages,
        stream: true,
        tools,
        reasoning_effort,
    })
}

/// Thinking models from these vendors reject a tool-call continuation whose
/// assistant turn omits the `reasoning_content` it streamed (DeepSeek thinking
/// mode, Kimi thinking, GLM, MiMo, Laguna). Other endpoints may reject the
/// unknown field, so it is only sent where required.
fn echoes_tool_turn_reasoning(host: Option<&str>, model: &str) -> bool {
    let host = host.unwrap_or_default().to_ascii_lowercase();
    let model = model.to_ascii_lowercase();
    let name = model.rsplit('/').next().unwrap_or(&model);
    host.contains("deepseek")
        || host.contains("bigmodel")
        || host == "api.z.ai"
        || host.contains("xiaomimimo")
        || model.contains("deepseek")
        || model.contains("kimi-k2-thinking")
        || model.contains("kimi-k2.")
        || model.contains("kimi-k3")
        || name.starts_with("glm-")
        || name.starts_with("mimo-")
        || name.starts_with("laguna-")
}

/// Reasoning is echoed only on assistant turns that carry tool calls; the final
/// answer's reasoning never re-enters context.
fn tool_turn_reasoning(
    echo_reasoning: bool,
    calls: &[AssistantToolCall],
    reasoning: &mut String,
) -> Option<String> {
    let reasoning = std::mem::take(reasoning);
    (echo_reasoning && !calls.is_empty() && !reasoning.is_empty()).then_some(reasoning)
}

/// Separates the text of each collapsed system message. Two newlines keep the
/// original blocks visually and structurally distinct once they share a message.
const SYSTEM_MERGE_SEPARATOR: &str = "\n\n";

/// Collapses every `system` message into a single leading one, in their original
/// relative order. Only the serialized request copy changes: canonical messages,
/// presets, history and the database keep their own order and roles. A single
/// system message round-trips unchanged, including its `name`; a real merge drops
/// names because one speaker cannot be attributed to the combined content.
fn merge_system_messages(messages: Vec<ChatMessage>) -> Vec<ChatMessage> {
    let system_count = messages.iter().filter(|m| m.role == "system").count();
    if system_count == 0 {
        return messages;
    }
    let mut texts = Vec::with_capacity(system_count);
    let mut sole_name = None;
    let mut rest = Vec::with_capacity(messages.len() - system_count);
    for message in messages {
        if message.role != "system" {
            rest.push(message);
            continue;
        }
        if system_count == 1 {
            sole_name = message.name;
        }
        if let Some(ChatMessageContent::Text(text)) = message.content
            && !text.is_empty()
        {
            texts.push(text);
        }
    }
    rest.insert(
        0,
        ChatMessage {
            role: "system",
            name: sole_name,
            content: Some(ChatMessageContent::Text(texts.join(SYSTEM_MERGE_SEPARATOR))),
            tool_calls: Vec::new(),
            tool_call_id: None,
            reasoning_content: None,
        },
    );
    rest
}

fn openai_tool(definition: ToolDefinition) -> OpenAiTool {
    OpenAiTool {
        tool_type: "function",
        function: OpenAiFunctionDefinition {
            name: definition.name,
            description: definition.description,
            parameters: definition.input_schema,
        },
    }
}

fn assistant_tool_call(call: ToolCall) -> Result<AssistantToolCall, CoreError> {
    if call.id.is_empty() || call.name.is_empty() {
        return Err(CoreError::protocol(
            "OpenAI assistant tool call is missing an id or name",
        ));
    }
    let arguments = serde_json::to_string(&call.arguments).map_err(|error| {
        CoreError::protocol(format!("could not encode tool arguments: {error}"))
    })?;
    Ok(AssistantToolCall {
        id: call.id,
        call_type: "function",
        function: AssistantFunctionCall {
            name: call.name,
            arguments,
        },
        extra_content: None,
    })
}

const CONTINUATION_SCHEMA_VERSION: u32 = 1;

/// Gemini's OpenAI-compatible endpoint returns thought signatures as
/// `tool_calls[].extra_content` and rejects a tool continuation that drops
/// them. They travel as opaque continuation data keyed by tool call id.
fn tool_call_extras(
    model: &str,
    continuations: &[ProviderContinuation],
) -> serde_json::Map<String, serde_json::Value> {
    continuations
        .iter()
        .filter(|continuation| {
            continuation.provider == "openai_compatible"
                && continuation.model == model
                && continuation.schema_version == CONTINUATION_SCHEMA_VERSION
        })
        .filter_map(|continuation| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
                &continuation.payload,
            )
            .ok()
        })
        .flatten()
        .collect()
}

fn attach_tool_call_extras(
    body: &mut ChatCompletionRequest,
    extras: &serde_json::Map<String, serde_json::Value>,
) {
    if extras.is_empty() {
        return;
    }
    for call in body
        .messages
        .iter_mut()
        .flat_map(|message| message.tool_calls.iter_mut())
    {
        call.extra_content = extras.get(&call.id).cloned();
    }
}

fn tool_result_content(result: ToolResult) -> Result<String, CoreError> {
    match result {
        ToolResult::Success { output, .. } => serde_json::to_string(&output),
        // debug_context holds internal diagnostics; the model only sees the message.
        ToolResult::Failure { error } => serde_json::to_string(&serde_json::json!({
            "error": error.message,
        })),
    }
    .map_err(|error| CoreError::protocol(format!("could not encode tool result: {error}")))
}

#[derive(Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<UsageDto>,
    error: Option<serde_json::Value>,
}

/// Relays such as OpenRouter report upstream failures (rate limits, overload,
/// moderation) after the 200 status line as a chunk with an `error` object.
/// Null or empty values are tolerated because some relays always send the key.
fn stream_error(value: Option<serde_json::Value>) -> Option<CoreError> {
    let (code, error_type, message) = match value? {
        serde_json::Value::Object(object) => {
            let code = match object.get("code") {
                Some(serde_json::Value::String(code)) => code.clone(),
                Some(serde_json::Value::Null) | None => String::new(),
                Some(code) => code.to_string(),
            };
            let text = |key: &str| {
                object
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            (code, text("type"), text("message"))
        }
        serde_json::Value::String(message) if !message.trim().is_empty() => {
            (String::new(), String::new(), message)
        }
        _ => return None,
    };
    let message = if message.trim().is_empty() {
        "The provider reported an error mid-stream.".to_owned()
    } else {
        message
    };
    let debug = format!("in-stream error; code={code}; type={error_type}");
    let class = format!("{code} {error_type}").to_ascii_lowercase();
    Some(if class.contains("429") || class.contains("rate_limit") {
        CoreError::rate_limit(message, debug)
    } else if class.contains("401") || class.contains("403") || class.contains("auth") {
        CoreError::authentication(message, debug)
    } else {
        CoreError::provider(format!("{debug}; provider_message={message}"))
    })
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
    refusal: Option<String>,
    reasoning_content: Option<String>,
    reasoning: Option<String>,
    tool_calls: Option<Vec<ToolCallDelta>>,
}

#[derive(Deserialize)]
struct ToolCallDelta {
    index: Option<usize>,
    id: Option<String>,
    #[serde(rename = "type")]
    call_type: Option<String>,
    function: Option<FunctionDelta>,
    extra_content: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Deserialize)]
struct UsageDto {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

struct PartialToolCall {
    id: Option<String>,
    name: Option<String>,
    call_type: Option<String>,
    arguments: String,
    extra_content: Option<serde_json::Value>,
}

struct DecodeState<S> {
    body: S,
    sse: SseDecoder,
    pending: VecDeque<ProviderEvent>,
    tool_calls: BTreeMap<usize, PartialToolCall>,
    /// Extra content of every tool call in this response so far, including
    /// earlier tool rounds, so each continuation carries the whole set.
    tool_call_extras: serde_json::Map<String, serde_json::Value>,
    finish_reason: Option<ProviderFinishReason>,
    tool_calls_finished: bool,
    terminal: bool,
}

fn decode_stream<S, B>(
    body: S,
    tool_call_extras: serde_json::Map<String, serde_json::Value>,
) -> ProviderStream
where
    S: futures_util::Stream<Item = Result<B, reqwest::Error>> + Send + Unpin + 'static,
    B: AsRef<[u8]> + Send + 'static,
{
    let state = DecodeState {
        body,
        sse: SseDecoder::default(),
        pending: VecDeque::new(),
        tool_calls: BTreeMap::new(),
        tool_call_extras,
        finish_reason: None,
        tool_calls_finished: false,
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
                        state.terminal = true;
                    }
                    if !state.terminal {
                        if state.finish_reason.is_some() || state.tool_calls_finished {
                            if let Err(error) = finish_stream(&mut state) {
                                state.pending.push_back(ProviderEvent::Failed(error));
                                state.terminal = true;
                            }
                        } else {
                            state
                                .pending
                                .push_back(ProviderEvent::Failed(CoreError::protocol(
                                    "OpenAI-compatible stream ended without a finish reason",
                                )));
                            state.terminal = true;
                        }
                    }
                }
            }
        }
    }))
}

fn decode_data<S>(data: &str, state: &mut DecodeState<S>) -> Result<(), CoreError> {
    if data.trim() == "[DONE]" {
        return finish_stream(state);
    }
    if state.finish_reason.is_some() || state.tool_calls_finished {
        let usage_only: StreamChunk = serde_json::from_str(data).map_err(|error| {
            CoreError::protocol(format!("malformed OpenAI stream event: {error}"))
        })?;
        if let Some(error) = stream_error(usage_only.error) {
            return Err(error);
        }
        if usage_only.choices.iter().any(|choice| {
            choice.finish_reason.is_some()
                || choice
                    .delta
                    .content
                    .as_deref()
                    .is_some_and(|value| !value.is_empty())
                || choice
                    .delta
                    .refusal
                    .as_deref()
                    .is_some_and(|value| !value.is_empty())
                || choice
                    .delta
                    .reasoning
                    .as_deref()
                    .is_some_and(|value| !value.is_empty())
                || choice
                    .delta
                    .reasoning_content
                    .as_deref()
                    .is_some_and(|value| !value.is_empty())
                || choice
                    .delta
                    .tool_calls
                    .as_ref()
                    .is_some_and(|calls| !calls.is_empty())
        }) {
            return Err(CoreError::protocol(
                "OpenAI-compatible stream emitted choices after finish reason",
            ));
        }
        push_usage(usage_only.usage, &mut state.pending);
        return Ok(());
    }
    let chunk: StreamChunk = serde_json::from_str(data)
        .map_err(|error| CoreError::protocol(format!("malformed OpenAI stream event: {error}")))?;
    if let Some(error) = stream_error(chunk.error) {
        return Err(error);
    }
    if chunk.choices.len() > 1 {
        return Err(CoreError::protocol(
            "OpenAI-compatible stream returned multiple choices",
        ));
    }
    if let Some(choice) = chunk.choices.into_iter().next() {
        if let Some(tool_calls) = choice.delta.tool_calls {
            for tool_call in tool_calls {
                merge_tool_call(tool_call, state)?;
            }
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
        if let Some(refusal) = choice.delta.refusal.filter(|value| !value.is_empty()) {
            state.pending.push_back(ProviderEvent::TextDelta(refusal));
        }
        if let Some(reason) = choice.finish_reason {
            match reason.as_str() {
                "stop" if !state.tool_calls.is_empty() => state.tool_calls_finished = true,
                "stop" => state.finish_reason = Some(ProviderFinishReason::Stop),
                "length" => state.finish_reason = Some(ProviderFinishReason::Length),
                "tool_calls" => state.tool_calls_finished = true,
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
            }
        }
    }
    push_usage(chunk.usage, &mut state.pending);
    Ok(())
}

fn finish_stream<S>(state: &mut DecodeState<S>) -> Result<(), CoreError> {
    if state.tool_calls_finished {
        finish_tool_calls(state)?;
    } else {
        let finish_reason = state.finish_reason.ok_or_else(|| {
            CoreError::protocol("OpenAI-compatible stream ended without a finish reason")
        })?;
        if !state.tool_calls.is_empty() {
            return Err(CoreError::protocol(
                "OpenAI tool calls ended without finish_reason=tool_calls",
            ));
        }
        state.pending.push_back(ProviderEvent::Completed {
            finish_reason,
            continuation: None,
        });
    }
    state.terminal = true;
    Ok(())
}

fn merge_tool_call<S>(
    mut delta: ToolCallDelta,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    delta.id = delta.id.filter(|id| !id.is_empty());
    let name = delta.function.as_ref().and_then(|f| f.name.as_deref());
    let has_arguments = delta
        .function
        .as_ref()
        .and_then(|f| f.arguments.as_deref())
        .is_some_and(|arguments| !arguments.is_empty());
    let extra_content = delta
        .extra_content
        .take()
        .filter(|extra| extra.as_object().is_some_and(|object| !object.is_empty()));
    if delta.id.is_none()
        && name.is_none_or(str::is_empty)
        && !has_arguments
        && extra_content.is_none()
        && delta.call_type.is_none()
    {
        return Ok(());
    }
    let index = delta
        .index
        .unwrap_or_else(|| unindexed_tool_call_index(&delta, &state.tool_calls));
    let entry = state
        .tool_calls
        .entry(index)
        .or_insert_with(|| PartialToolCall {
            id: None,
            name: None,
            call_type: None,
            arguments: String::new(),
            extra_content: None,
        });
    if entry.extra_content.is_none() {
        entry.extra_content = extra_content;
    }
    merge_stable(&mut entry.id, delta.id, "id")?;
    merge_stable(&mut entry.call_type, delta.call_type, "type")?;
    if let Some(call_type) = entry.call_type.as_deref()
        && call_type != "function"
    {
        return Err(CoreError::protocol(format!(
            "unsupported OpenAI tool call type: {call_type}"
        )));
    }
    if let Some(function) = delta.function {
        merge_stable(&mut entry.name, function.name, "name")?;
        if let Some(arguments) = function.arguments {
            entry.arguments.push_str(&arguments);
        }
    }
    Ok(())
}

/// Some compatible servers (including Gemini's) omit `index`. A new id or a
/// second name starts the next call; anything else continues the last one.
fn unindexed_tool_call_index(
    delta: &ToolCallDelta,
    calls: &BTreeMap<usize, PartialToolCall>,
) -> usize {
    let Some((&last, last_call)) = calls.last_key_value() else {
        return 0;
    };
    if let Some(id) = delta.id.as_deref() {
        if let Some((&index, _)) = calls
            .iter()
            .find(|(_, call)| call.id.as_deref() == Some(id))
        {
            return index;
        }
        return last + 1;
    }
    let names_new_call = delta
        .function
        .as_ref()
        .and_then(|f| f.name.as_deref())
        .is_some_and(|name| !name.is_empty() && last_call.name.is_some());
    if names_new_call { last + 1 } else { last }
}

fn merge_stable<T: PartialEq>(
    current: &mut Option<T>,
    incoming: Option<T>,
    field: &str,
) -> Result<(), CoreError> {
    let Some(incoming) = incoming else {
        return Ok(());
    };
    if let Some(current) = current {
        if *current != incoming {
            return Err(CoreError::protocol(format!(
                "OpenAI tool call {field} changed across deltas"
            )));
        }
    } else {
        *current = Some(incoming);
    }
    Ok(())
}

fn finish_tool_calls<S>(state: &mut DecodeState<S>) -> Result<(), CoreError> {
    if state.tool_calls.is_empty() {
        return Err(CoreError::protocol(
            "OpenAI stream requested tool calls without any calls",
        ));
    }
    let mut calls = Vec::with_capacity(state.tool_calls.len());
    let mut call_ids = HashSet::new();
    for (index, partial) in std::mem::take(&mut state.tool_calls) {
        // Some compatible servers never send an id; the continuation only
        // needs ours to match between the assistant call and its result.
        let id = partial
            .id
            .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
        if !call_ids.insert(id.clone()) {
            return Err(CoreError::protocol("OpenAI repeated a tool call id"));
        }
        let name = partial.name.ok_or_else(|| {
            CoreError::protocol(format!(
                "OpenAI tool call index {index} is missing its name"
            ))
        })?;
        if name.is_empty() {
            return Err(CoreError::protocol(format!(
                "OpenAI tool call index {index} has an empty name"
            )));
        }
        if !matches!(partial.call_type.as_deref(), None | Some("function")) {
            return Err(CoreError::protocol(format!(
                "OpenAI tool call index {index} is missing type=function"
            )));
        }
        let arguments: serde_json::Value = if partial.arguments.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&partial.arguments).map_err(|error| {
                CoreError::protocol(format!(
                    "OpenAI tool call index {index} has malformed arguments: {error}"
                ))
            })?
        };
        if !arguments.is_object() {
            return Err(CoreError::protocol(format!(
                "OpenAI tool call index {index} arguments were not a JSON object"
            )));
        }
        if let Some(extra_content) = partial.extra_content {
            state.tool_call_extras.insert(id.clone(), extra_content);
        }
        calls.push(ToolCall {
            id,
            name,
            arguments,
        });
    }
    let continuation = if state.tool_call_extras.is_empty() {
        None
    } else {
        Some(NewProviderContinuation {
            schema_version: CONTINUATION_SCHEMA_VERSION,
            payload: serde_json::to_string(&state.tool_call_extras).map_err(|error| {
                CoreError::internal(format!("could not encode tool call extra content: {error}"))
            })?,
        })
    };
    state.pending.push_back(ProviderEvent::ToolCallsRequested {
        calls,
        continuation,
    });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CoreErrorKind;

    fn request(
        role: CanonicalMessageRole,
        parts: Vec<CanonicalMessagePart>,
        tools: Vec<ToolDefinition>,
    ) -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            sampling: None,
            messages: vec![super::super::CanonicalMessage {
                name: None,
                source_message_id: None,
                role,
                parts,
            }],
            continuations: Vec::new(),
            tool_definitions: tools,
            response_message_id: "response".to_owned(),
            asset_resolver: None,
            cancellation: None,
        }
    }

    #[test]
    fn tool_failure_sends_only_the_message_to_the_model() {
        let content = tool_result_content(ToolResult::Failure {
            error: crate::tool::ToolError::invalid_arguments("bad path", "secret=/data/x"),
        })
        .unwrap();
        assert_eq!(content, r#"{"error":"bad path"}"#);
    }

    #[test]
    fn named_example_serializes_as_metadata_without_rewriting_content() {
        let mut req = request(
            CanonicalMessageRole::System,
            vec![CanonicalMessagePart::Text("unchanged example".into())],
            vec![],
        );
        req.messages[0].name = Some("example_user".into());
        let body =
            serde_json::to_value(build_request("model", None, false, false, req).unwrap()).unwrap();
        assert_eq!(
            body["messages"][0],
            serde_json::json!({
                "role":"system", "name":"example_user", "content":"unchanged example"
            })
        );
    }

    fn message(role: CanonicalMessageRole, text: &str) -> super::super::CanonicalMessage {
        super::super::CanonicalMessage {
            name: None,
            source_message_id: None,
            role,
            parts: vec![CanonicalMessagePart::Text(text.to_owned())],
        }
    }

    fn chat_request(messages: Vec<super::super::CanonicalMessage>) -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            sampling: None,
            messages,
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "response".to_owned(),
            asset_resolver: None,
            cancellation: None,
        }
    }

    fn messages_json(body: ChatCompletionRequest) -> serde_json::Value {
        serde_json::to_value(body).unwrap()["messages"].clone()
    }

    #[test]
    fn single_system_merges_consecutive_and_mid_conversation_system_messages() {
        let req = chat_request(vec![
            message(CanonicalMessageRole::System, "first"),
            message(CanonicalMessageRole::System, "second"),
            message(CanonicalMessageRole::User, "hello"),
            message(CanonicalMessageRole::Assistant, "hi there"),
            message(CanonicalMessageRole::System, "injected later"),
            message(CanonicalMessageRole::User, "again"),
        ]);
        let messages = messages_json(build_request("model", None, true, false, req).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "system", "content": "first\n\nsecond\n\ninjected later"},
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": "hi there"},
                {"role": "user", "content": "again"},
            ])
        );
    }

    #[test]
    fn single_system_without_system_messages_adds_nothing() {
        let req = chat_request(vec![
            message(CanonicalMessageRole::User, "hello"),
            message(CanonicalMessageRole::Assistant, "hi"),
        ]);
        let messages = messages_json(build_request("model", None, true, false, req).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": "hi"},
            ])
        );
    }

    #[test]
    fn single_system_keeps_a_lone_name_but_drops_names_on_a_real_merge() {
        let mut lone = chat_request(vec![
            message(CanonicalMessageRole::System, "alone"),
            message(CanonicalMessageRole::User, "hi"),
        ]);
        lone.messages[0].name = Some("example_user".into());
        let messages = messages_json(build_request("model", None, true, false, lone).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "system", "name": "example_user", "content": "alone"},
                {"role": "user", "content": "hi"},
            ])
        );

        let mut merged = chat_request(vec![
            message(CanonicalMessageRole::System, "first"),
            message(CanonicalMessageRole::User, "hi"),
            message(CanonicalMessageRole::System, "second"),
        ]);
        merged.messages[0].name = Some("example_user".into());
        let messages = messages_json(build_request("model", None, true, false, merged).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "system", "content": "first\n\nsecond"},
                {"role": "user", "content": "hi"},
            ])
        );
    }

    #[test]
    fn disabled_flag_preserves_system_positions() {
        let req = chat_request(vec![
            message(CanonicalMessageRole::System, "first"),
            message(CanonicalMessageRole::User, "hello"),
            message(CanonicalMessageRole::System, "injected later"),
        ]);
        let messages = messages_json(build_request("model", None, false, false, req).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "system", "content": "first"},
                {"role": "user", "content": "hello"},
                {"role": "system", "content": "injected later"},
            ])
        );
    }

    #[test]
    fn single_system_preserves_tool_calls_ids_and_relative_order() {
        let mut assistant = message(CanonicalMessageRole::Assistant, "calling");
        assistant
            .parts
            .push(CanonicalMessagePart::ToolCall(tool_call(
                "call-1",
                "echo",
                serde_json::json!({"text": "hi"}),
            )));
        assistant.parts.push(CanonicalMessagePart::ToolResult {
            call_id: "call-1".to_owned(),
            name: "echo".to_owned(),
            result: ToolResult::Success {
                output: serde_json::json!({"text": "hi"}),
                attachments: Vec::new(),
            },
        });
        let req = chat_request(vec![
            message(CanonicalMessageRole::System, "leader"),
            message(CanonicalMessageRole::User, "hello"),
            message(CanonicalMessageRole::System, "mid"),
            assistant,
        ]);
        let messages = messages_json(build_request("model", None, true, false, req).unwrap());
        assert_eq!(
            messages,
            serde_json::json!([
                {"role": "system", "content": "leader\n\nmid"},
                {"role": "user", "content": "hello"},
                {
                    "role": "assistant",
                    "content": "calling",
                    "tool_calls": [{
                        "id": "call-1",
                        "type": "function",
                        "function": {"name": "echo", "arguments": "{\"text\":\"hi\"}"}
                    }]
                },
                {"role": "tool", "content": "{\"text\":\"hi\"}", "tool_call_id": "call-1"},
            ])
        );
    }

    fn tool_call(id: &str, name: &str, arguments: serde_json::Value) -> ToolCall {
        ToolCall {
            id: id.to_owned(),
            name: name.to_owned(),
            arguments,
        }
    }

    fn tool_definition() -> ToolDefinition {
        ToolDefinition {
            name: "echo".to_owned(),
            description: "Echoes text".to_owned(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
        }
    }

    fn stream_data(events: &[&str]) -> Vec<u8> {
        events
            .iter()
            .flat_map(|event| format!("data: {event}\n\n").into_bytes())
            .collect()
    }

    async fn collect_events(body: Vec<u8>) -> Vec<ProviderEvent> {
        decode_stream(
            stream::iter(vec![Ok::<_, reqwest::Error>(body)]),
            Default::default(),
        )
        .collect()
        .await
    }

    fn reasoning_tool_turn() -> CanonicalGenerationRequest {
        request(
            CanonicalMessageRole::Assistant,
            vec![
                CanonicalMessagePart::Reasoning("need the tool".to_owned()),
                CanonicalMessagePart::ToolCall(tool_call(
                    "call_1",
                    "echo",
                    serde_json::json!({"text": "hi"}),
                )),
                CanonicalMessagePart::ToolResult {
                    call_id: "call_1".to_owned(),
                    name: "echo".to_owned(),
                    result: ToolResult::Success {
                        output: serde_json::json!({"text": "hi"}),
                        attachments: Vec::new(),
                    },
                },
                CanonicalMessagePart::Reasoning("now answer".to_owned()),
                CanonicalMessagePart::Text("done".to_owned()),
            ],
            vec![tool_definition()],
        )
    }

    #[test]
    fn reasoning_is_echoed_only_on_tool_call_turns_of_vendors_that_require_it() {
        let messages = messages_json(
            build_request("deepseek-chat", None, false, true, reasoning_tool_turn()).unwrap(),
        );
        assert_eq!(messages[0]["reasoning_content"], "need the tool");
        assert_eq!(messages[0]["tool_calls"][0]["id"], "call_1");
        assert_eq!(messages[1]["role"], "tool");
        assert_eq!(messages[2]["content"], "done");
        assert!(messages[2].get("reasoning_content").is_none());

        let messages = messages_json(
            build_request("gpt-4o", None, false, false, reasoning_tool_turn()).unwrap(),
        );
        assert!(messages.as_array().unwrap().iter().all(|message| {
            message.get("reasoning_content").is_none()
                && message["content"] != "need the tool"
                && message["content"] != "now answer"
        }));
    }

    #[test]
    fn tool_turn_reasoning_vendor_detection() {
        for (host, model) in [
            ("api.deepseek.com", "deepseek-chat"),
            ("openrouter.ai", "deepseek/deepseek-v3.2"),
            ("api.moonshot.cn", "kimi-k2-thinking"),
            ("api.moonshot.cn", "kimi-k2.5"),
            ("api.moonshot.cn", "kimi-k3"),
            ("open.bigmodel.cn", "glm-4.6"),
            ("api.z.ai", "custom"),
            ("openrouter.ai", "z-ai/glm-4.6"),
            ("api.xiaomimimo.com", "mimo-v2-flash"),
            ("openrouter.ai", "laguna-1"),
        ] {
            assert!(
                echoes_tool_turn_reasoning(Some(host), model),
                "{host} {model}"
            );
        }
        for (host, model) in [
            ("api.openai.com", "gpt-5.1"),
            ("api.moonshot.cn", "kimi-k2-0905-preview"),
            ("api.groq.com", "openai/gpt-oss-120b"),
            ("localhost", "qwen3-32b"),
        ] {
            assert!(
                !echoes_tool_turn_reasoning(Some(host), model),
                "{host} {model}"
            );
        }
    }

    #[tokio::test]
    async fn in_stream_errors_keep_their_class_and_provider_message() {
        let decoded = collect_events(stream_data(&[
            r#"{"error":{"code":429,"message":"Rate limit exceeded upstream"}}"#,
        ]))
        .await;
        let Some(ProviderEvent::Failed(error)) = decoded.last() else {
            panic!("expected a terminal failure");
        };
        assert_eq!(error.kind, CoreErrorKind::RateLimit);
        assert!(error.debug_context.contains("Rate limit exceeded upstream"));

        let decoded = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"content":"partial"}}]}"#,
            r#"{"error":{"code":502,"message":"Upstream overloaded"},"choices":[{"delta":{"content":""},"finish_reason":"error"}]}"#,
        ]))
        .await;
        assert!(matches!(&decoded[0], ProviderEvent::TextDelta(text) if text == "partial"));
        let Some(ProviderEvent::Failed(error)) = decoded.last() else {
            panic!("expected a terminal failure");
        };
        assert_eq!(error.kind, CoreErrorKind::Provider);
        assert!(error.debug_context.contains("Upstream overloaded"));

        let decoded = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            r#"{"error":{"type":"authentication_error","message":"Key revoked"}}"#,
        ]))
        .await;
        let Some(ProviderEvent::Failed(error)) = decoded.last() else {
            panic!("expected a terminal failure");
        };
        assert_eq!(error.kind, CoreErrorKind::Authentication);

        let decoded = collect_events(stream_data(&[
            r#"{"error":null,"choices":[{"delta":{"content":"ok"}}]}"#,
            r#"{"error":"","choices":[{"delta":{},"finish_reason":"stop"}]}"#,
        ]))
        .await;
        assert!(matches!(
            decoded.last(),
            Some(ProviderEvent::Completed { .. })
        ));
    }

    #[test]
    fn maps_tool_definitions_and_continuation_messages() {
        let body = build_request(
            "model",
            None,
            false,
            false,
            request(
                CanonicalMessageRole::Assistant,
                vec![
                    CanonicalMessagePart::Text("before".to_owned()),
                    CanonicalMessagePart::ToolCall(tool_call(
                        "call-1",
                        "echo",
                        serde_json::json!({"text": "hello"}),
                    )),
                    CanonicalMessagePart::ToolResult {
                        call_id: "call-1".to_owned(),
                        name: "echo".to_owned(),
                        result: ToolResult::Success {
                            output: serde_json::json!({"text": "hello"}),
                            attachments: Vec::new(),
                        },
                    },
                ],
                vec![tool_definition()],
            ),
        )
        .unwrap();
        let json = serde_json::to_value(body).unwrap();
        assert_eq!(json["tools"][0]["type"], "function");
        assert_eq!(json["tools"][0]["function"]["name"], "echo");
        assert_eq!(json["messages"][0]["role"], "assistant");
        assert_eq!(json["messages"][0]["tool_calls"][0]["id"], "call-1");
        assert_eq!(json["messages"][1]["role"], "tool");
        assert_eq!(json["messages"][1]["tool_call_id"], "call-1");
        assert_eq!(json["messages"][1]["content"], "{\"text\":\"hello\"}");
    }

    #[test]
    fn omits_tools_when_no_definitions() {
        let body = build_request(
            "model",
            None,
            false,
            false,
            request(
                CanonicalMessageRole::User,
                vec![CanonicalMessagePart::Text("hi".to_owned())],
                vec![],
            ),
        )
        .unwrap();
        let json = serde_json::to_value(body).unwrap();
        assert!(json.get("tools").is_none());
    }

    #[tokio::test]
    async fn unindexed_tool_calls_without_ids_are_split_and_given_ids() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"type":"function","function":{"name":"first","arguments":"{\"n\":"}},{"function":{"arguments":"1}"}},{"type":"function","function":{"name":"second","arguments":"{}"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"id":"","function":{}}]},"finish_reason":"tool_calls"}]}"#,
        ]))
        .await;
        let [
            ProviderEvent::ToolCallsRequested {
                calls,
                continuation: None,
            },
        ] = events.as_slice()
        else {
            panic!("expected one tool call request");
        };
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].name, "first");
        assert_eq!(calls[0].arguments, serde_json::json!({"n": 1}));
        assert_eq!(calls[1].name, "second");
        assert!(calls[0].id.starts_with("call_") && calls[0].id != calls[1].id);
    }

    #[tokio::test]
    async fn gemini_extra_content_round_trips_through_the_continuation() {
        let prior = serde_json::json!({"earlier": {"google": {"thought_signature": "old"}}});
        let events: Vec<_> = decode_stream(
            stream::iter(vec![Ok::<_, reqwest::Error>(stream_data(&[
                r#"{"choices":[{"delta":{"tool_calls":[{"id":"call-1","type":"function","function":{"name":"echo","arguments":"{}"},"extra_content":{"google":{"thought_signature":"sig"}}}]},"finish_reason":"tool_calls"}]}"#,
            ]))]),
            prior.as_object().unwrap().clone(),
        )
        .collect()
        .await;
        let [
            ProviderEvent::ToolCallsRequested {
                calls,
                continuation: Some(continuation),
            },
        ] = events.as_slice()
        else {
            panic!("expected a tool call request with a continuation");
        };
        let payload: serde_json::Value = serde_json::from_str(&continuation.payload).unwrap();
        assert_eq!(payload["earlier"]["google"]["thought_signature"], "old");
        assert_eq!(payload["call-1"]["google"]["thought_signature"], "sig");

        let continuations = [ProviderContinuation {
            owner_message_id: "response".to_owned(),
            provider: "openai_compatible".to_owned(),
            model: "gemini-3-pro".to_owned(),
            schema_version: continuation.schema_version,
            payload: continuation.payload.clone(),
        }];
        let extras = tool_call_extras("gemini-3-pro", &continuations);
        assert!(tool_call_extras("other-model", &continuations).is_empty());
        let mut body = build_request(
            "gemini-3-pro",
            None,
            false,
            false,
            request(
                CanonicalMessageRole::Assistant,
                vec![
                    CanonicalMessagePart::ToolCall(calls[0].clone()),
                    CanonicalMessagePart::ToolCall(tool_call(
                        "call-2",
                        "echo",
                        serde_json::json!({}),
                    )),
                ],
                vec![tool_definition()],
            ),
        )
        .unwrap();
        attach_tool_call_extras(&mut body, &extras);
        let json = serde_json::to_value(body).unwrap();
        let tool_calls = &json["messages"][0]["tool_calls"];
        assert_eq!(
            tool_calls[0]["extra_content"]["google"]["thought_signature"],
            "sig"
        );
        assert!(tool_calls[1].get("extra_content").is_none());
    }

    #[tokio::test]
    async fn accumulates_fragmented_arguments() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call-1","type":"function","function":{"name":"echo","arguments":"{\""}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"text\":\"he"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"llo\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::ToolCallsRequested { calls, continuation: None }] if calls[0].arguments == serde_json::json!({"text":"hello"}))
        );
    }

    #[tokio::test]
    async fn empty_tool_arguments_are_an_empty_object() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call","type":"function","function":{"name":"clock","arguments":"  "}}]},"finish_reason":"tool_calls"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::ToolCallsRequested { calls, .. }] if calls[0].arguments == serde_json::json!({}))
        );
    }

    #[tokio::test]
    async fn completed_reply_without_done_is_retained() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"content":"reply"}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::TextDelta(text), ProviderEvent::Completed { .. }] if text == "reply")
        );
    }

    #[tokio::test]
    async fn compatible_tool_call_can_omit_type_and_finish_with_stop() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call","function":{"name":"clock","arguments":""}}]},"finish_reason":"stop"}]}"#,
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::ToolCallsRequested { calls, .. }] if calls[0].arguments == serde_json::json!({}))
        );
    }

    #[tokio::test]
    async fn empty_choice_after_finish_keeps_usage() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"content":"reply"}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            r#"{"choices":[{"delta":{}}],"usage":{"completion_tokens":3}}"#,
            "[DONE]",
        ]))
        .await;
        assert!(matches!(
            events.as_slice(),
            [
                ProviderEvent::TextDelta(_),
                ProviderEvent::UsageUpdated(_),
                ProviderEvent::Completed { .. }
            ]
        ));
    }

    #[tokio::test]
    async fn incomplete_or_conflicting_streams_still_fail() {
        for events in [
            vec![r#"{"choices":[{"delta":{"content":"partial"}}]}"#],
            vec![r#"{"choices":[{"delta":{},"finish_reason":"unknown"}]}"#],
            vec![
                r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
                r#"{"choices":[{"delta":{"content":"late"}}]}"#,
            ],
        ] {
            let decoded = collect_events(stream_data(&events)).await;
            assert!(matches!(decoded.last(), Some(ProviderEvent::Failed(_))));
        }
    }

    #[tokio::test]
    async fn fragmented_arguments_survive_network_and_utf8_boundaries() {
        let first = serde_json::json!({
            "choices": [{
                "delta": {"tool_calls": [{
                    "index": 0,
                    "id": "call-utf8",
                    "type": "function",
                    "function": {"name": "echo", "arguments": "{\"text\":\"你"}
                }]}
            }]
        });
        let second = serde_json::json!({
            "choices": [{
                "delta": {"tool_calls": [{
                    "index": 0,
                    "function": {"arguments": "好🙂\"}"}
                }]},
                "finish_reason": "tool_calls"
            }]
        });
        let body = stream_data(&[
            &serde_json::to_string(&first).unwrap(),
            &serde_json::to_string(&second).unwrap(),
            "[DONE]",
        ]);
        let split = body
            .windows("🙂".len())
            .position(|window| window == "🙂".as_bytes())
            .unwrap()
            + 1;
        let input = stream::iter(
            [body[..split].to_vec(), body[split..].to_vec()]
                .into_iter()
                .map(Ok::<_, reqwest::Error>),
        );
        let events = decode_stream(input, Default::default())
            .collect::<Vec<_>>()
            .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::ToolCallsRequested { calls, .. }] if calls[0].arguments == serde_json::json!({"text":"你好🙂"}))
        );
    }

    #[tokio::test]
    async fn groups_multiple_interleaved_calls_in_index_order() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":1,"id":"b","type":"function","function":{"name":"second","arguments":"{\"n\":2}"}},{"index":0,"id":"a","type":"function","function":{"name":"first","arguments":"{\"n\":"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"1}"}}]},"finish_reason":"tool_calls"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::ToolCallsRequested { calls, .. }] if calls.iter().map(|call| call.id.as_str()).collect::<Vec<_>>() == ["a", "b"])
        );
    }

    #[tokio::test]
    async fn malformed_arguments_are_protocol_errors() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"echo","arguments":"not-json"}}]},"finish_reason":"tool_calls"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::Failed(error)] if error.kind == CoreErrorKind::Protocol)
        );
    }

    #[tokio::test]
    async fn plain_text_completion_regression() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"content":"hello"}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::TextDelta(text), ProviderEvent::Completed { finish_reason: ProviderFinishReason::Stop, .. }] if text == "hello")
        );
    }

    #[tokio::test]
    async fn bom_and_cr_framing_preserve_text_and_completion() {
        let body = concat!(
            "\u{feff}data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\r\r",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\r\r",
            "data: [DONE]\r\r",
        );
        let chunks = body.bytes().map(|byte| Ok::<_, reqwest::Error>(vec![byte]));
        let events: Vec<_> = decode_stream(stream::iter(chunks), Default::default())
            .collect()
            .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::TextDelta(text), ProviderEvent::Completed { finish_reason: ProviderFinishReason::Stop, .. }] if text == "hello")
        );
    }

    #[tokio::test]
    async fn refusal_delta_is_visible_text() {
        let events = collect_events(stream_data(&[
            r#"{"choices":[{"delta":{"refusal":"I cannot help with that."}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            "[DONE]",
        ]))
        .await;
        assert!(
            matches!(events.as_slice(), [ProviderEvent::TextDelta(text), ProviderEvent::Completed { .. }] if text == "I cannot help with that.")
        );
    }

    struct TestAssetResolver {
        asset: crate::asset::Asset,
        path: std::path::PathBuf,
    }

    impl crate::provider::AssetResolver for TestAssetResolver {
        fn resolve_asset(
            &self,
            asset_id: &str,
        ) -> Result<(crate::asset::Asset, std::path::PathBuf), CoreError> {
            if asset_id == self.asset.id {
                Ok((self.asset.clone(), self.path.clone()))
            } else {
                Err(CoreError::storage(format!("Asset not found: {asset_id}")))
            }
        }
    }

    #[test]
    fn user_multimodal_vision_request_preserves_order_and_base64_data_url() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("test.png");
        let png_bytes = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]; // PNG magic
        std::fs::write(&file_path, png_bytes).unwrap();

        let asset = crate::asset::Asset {
            id: "test-asset-1".to_owned(),
            mime_type: "image/png".to_owned(),
            byte_size: png_bytes.len() as u64,
            width: 100,
            height: 100,
            sha256: "dummy".to_owned(),
            relative_path: "assets/test.png".to_owned(),
            original_file_name: None,
            created_at_ms: 0,
            origin: crate::asset::AssetOrigin::Upload,
        };
        let resolver = std::sync::Arc::new(TestAssetResolver {
            asset,
            path: file_path,
        });

        let mut req = request(
            CanonicalMessageRole::User,
            vec![
                CanonicalMessagePart::Text("Describe this:".to_owned()),
                CanonicalMessagePart::Image {
                    asset_id: "test-asset-1".to_owned(),
                    mime_type: "image/png".to_owned(),
                    width: Some(100),
                    height: Some(100),
                },
                CanonicalMessagePart::Text("And focus on details.".to_owned()),
            ],
            vec![],
        );
        req.asset_resolver = Some(resolver);

        let body = build_request("gpt-4o", None, false, false, req).unwrap();
        let json = serde_json::to_value(body).unwrap();
        let messages = json["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        let user_msg = &messages[0];
        assert_eq!(user_msg["role"], "user");

        let content_parts = user_msg["content"].as_array().unwrap();
        assert_eq!(content_parts.len(), 3);
        assert_eq!(content_parts[0]["type"], "text");
        assert_eq!(content_parts[0]["text"], "Describe this:");

        assert_eq!(content_parts[1]["type"], "image_url");
        let url = content_parts[1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        let base64_str = url.strip_prefix("data:image/png;base64,").unwrap();
        use base64::prelude::{BASE64_STANDARD, Engine};
        let decoded = BASE64_STANDARD.decode(base64_str).unwrap();
        assert_eq!(decoded, png_bytes);

        assert_eq!(content_parts[2]["type"], "text");
        assert_eq!(content_parts[2]["text"], "And focus on details.");
    }

    #[test]
    fn gif_format_is_explicitly_rejected() {
        let req = request(
            CanonicalMessageRole::User,
            vec![CanonicalMessagePart::Image {
                asset_id: "gif-asset".to_owned(),
                mime_type: "image/gif".to_owned(),
                width: None,
                height: None,
            }],
            vec![],
        );
        let err = build_request("gpt-4o", None, false, false, req).unwrap_err();
        assert!(err.debug_context.contains("GIF format is not supported"));
    }

    #[test]
    fn missing_asset_fails_explicitly() {
        let req = request(
            CanonicalMessageRole::User,
            vec![CanonicalMessagePart::Image {
                asset_id: "missing-asset".to_owned(),
                mime_type: "image/jpeg".to_owned(),
                width: None,
                height: None,
            }],
            vec![],
        );
        let err = build_request("gpt-4o", None, false, false, req).unwrap_err();
        assert!(
            err.debug_context
                .contains("Asset resolver is not available")
        );
    }

    #[test]
    fn cancellation_stops_before_network_dispatch() {
        let token = tokio_util::sync::CancellationToken::new();
        token.cancel();
        let mut req = request(
            CanonicalMessageRole::User,
            vec![CanonicalMessagePart::Text("hi".to_owned())],
            vec![],
        );
        req.cancellation = Some(token);
        let err = build_request("gpt-4o", None, false, false, req).unwrap_err();
        assert_eq!(err.kind, CoreErrorKind::Cancelled);
    }

    #[test]
    fn sampling_adapts_token_key_and_reasoning_gated_parameters() {
        let sampling = SamplingParameters {
            temperature: Some(0.7),
            top_p: Some(0.9),
            frequency_penalty: Some(0.1),
            presence_penalty: None,
            max_output_tokens: Some(512),
        };
        let apply = |model: &str, effort: Option<&str>, key: &'static str| {
            let mut body = serde_json::json!({"model": model});
            if let Some(effort) = effort {
                body["reasoning_effort"] = serde_json::json!(effort);
            }
            apply_sampling(&mut body, &sampling, model, key);
            body
        };

        let body = apply("deepseek-chat", None, "max_tokens");
        assert_eq!(body["temperature"], 0.7);
        assert_eq!(body["top_p"], 0.9);
        assert_eq!(body["frequency_penalty"], 0.1);
        assert_eq!(body["max_tokens"], 512);
        assert!(body.get("presence_penalty").is_none());

        let body = apply("gpt-5.5", Some("high"), "max_completion_tokens");
        assert!(body.get("temperature").is_none());
        assert!(body.get("top_p").is_none());
        assert_eq!(body["frequency_penalty"], 0.1);
        assert_eq!(body["max_completion_tokens"], 512);
        assert!(body.get("max_tokens").is_none());

        assert_eq!(
            apply("gpt-5.5", Some("none"), "max_tokens")["temperature"],
            0.7
        );
        assert_eq!(apply("gpt-5.2", None, "max_tokens")["temperature"], 0.7);
        assert!(
            apply("gpt-5.6", None, "max_tokens")
                .get("temperature")
                .is_none()
        );
    }

    #[test]
    fn completion_tokens_key_follows_endpoint_requirements() {
        for (host, model, key) in [
            ("api.openai.com", "gpt-4o", "max_completion_tokens"),
            ("res.openai.azure.com", "gpt-4o", "max_completion_tokens"),
            ("api.xiaomimimo.com", "any", "max_completion_tokens"),
            (
                "openrouter.ai",
                "xiaomi/mimo-v2-pro",
                "max_completion_tokens",
            ),
            ("openrouter.ai", "openai/gpt-4o", "max_tokens"),
            ("api.deepseek.com", "deepseek-chat", "max_tokens"),
        ] {
            assert_eq!(
                completion_tokens_key(Some(host), model),
                key,
                "{host} {model}"
            );
        }
    }

    #[test]
    fn reasoning_effort_wire_serialization() {
        let make_req = || {
            request(
                CanonicalMessageRole::User,
                vec![CanonicalMessagePart::Text("hi".to_owned())],
                vec![],
            )
        };

        // effort=Some(high) + gpt-5.1 -> "high"
        let req1 = build_request(
            "gpt-5.1",
            Some(ReasoningEffort::High),
            false,
            false,
            make_req(),
        )
        .unwrap();
        let json1 = serde_json::to_value(req1).unwrap();
        assert_eq!(json1["reasoning_effort"], "high");

        // effort=Some(off) + gpt-5.1 -> "none"
        let req2 = build_request(
            "gpt-5.1",
            Some(ReasoningEffort::Off),
            false,
            false,
            make_req(),
        )
        .unwrap();
        let json2 = serde_json::to_value(req2).unwrap();
        assert_eq!(json2["reasoning_effort"], "none");

        // effort=Some(off) + kimi-k3 -> "low"
        let req3 = build_request(
            "kimi-k3",
            Some(ReasoningEffort::Off),
            false,
            false,
            make_req(),
        )
        .unwrap();
        let json3 = serde_json::to_value(req3).unwrap();
        assert_eq!(json3["reasoning_effort"], "low");

        // effort=Some(off) + deepseek-chat -> None (field omitted)
        let req4 = build_request(
            "deepseek-chat",
            Some(ReasoningEffort::Off),
            false,
            false,
            make_req(),
        )
        .unwrap();
        let json4 = serde_json::to_value(req4).unwrap();
        assert!(json4.get("reasoning_effort").is_none());

        // effort=None -> None (field omitted)
        let req5 = build_request("gpt-5.1", None, false, false, make_req()).unwrap();
        let json5 = serde_json::to_value(req5).unwrap();
        assert!(json5.get("reasoning_effort").is_none());

        // xhigh + unknown model -> "high"
        let req6 = build_request(
            "custom-llm",
            Some(ReasoningEffort::XHigh),
            false,
            false,
            make_req(),
        )
        .unwrap();
        let json6 = serde_json::to_value(req6).unwrap();
        assert_eq!(json6["reasoning_effort"], "high");
    }
}
