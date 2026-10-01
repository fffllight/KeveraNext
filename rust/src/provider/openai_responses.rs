use std::collections::{BTreeMap, VecDeque};

use futures_util::{StreamExt, stream};
use reqwest::{Client, Url, header};
use serde::Serialize;

use crate::{
    error::CoreError,
    provider::effort::{ReasoningEffort, openai_normalize_effort},
    tool::{ToolCall, ToolResult},
};

use super::{
    CanonicalGenerationRequest, CanonicalMessagePart, CanonicalMessageRole, OpenAiCompatibleConfig,
    Provider, ProviderEvent, ProviderFinishReason, ProviderFuture, ProviderStream, TokenUsage,
    http::{build_http_client, decode_http_error},
    sse::SseDecoder,
};

pub(crate) struct OpenAiResponsesProvider {
    options: super::request_options::RequestOptions,
    client: Client,
    endpoint: Url,
    api_key: String,
    model: String,
    reasoning_effort: Option<ReasoningEffort>,
}

pub(crate) fn resolve_responses_endpoint(base_url: &str) -> Result<Url, CoreError> {
    let parsed_base = Url::parse(base_url)
        .map_err(|e| CoreError::invalid_input(format!("Base URL is invalid: {e}")))?;
    let host_is_dashscope = parsed_base
        .host_str()
        .map(|h| h.contains("dashscope"))
        .unwrap_or(false);
    if host_is_dashscope
        && parsed_base.path().trim_end_matches('/') != "/api/v2/apps/protocols/compatible-mode/v1"
    {
        let mut u = parsed_base.clone();
        u.set_path("/api/v2/apps/protocols/compatible-mode/v1/responses");
        Ok(u)
    } else {
        Url::parse(&format!("{base_url}/responses")).map_err(|e| {
            CoreError::invalid_input(format!("Could not build provider endpoint: {e}"))
        })
    }
}

impl OpenAiResponsesProvider {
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
            .ends_with("/responses")
        {
            return Err(CoreError::invalid_input(
                "Base URL must be the API root, not the responses endpoint.",
            ));
        }

        let endpoint = resolve_responses_endpoint(base_url)?;
        let client = build_http_client()?;
        Ok(Self {
            options: Default::default(),
            client,
            endpoint,
            api_key: api_key.to_owned(),
            model: model.to_owned(),
            reasoning_effort: config.reasoning_effort,
        })
    }
}

impl Provider for OpenAiResponsesProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        if request.sampling.is_some() {
            return Box::pin(async { Err(CoreError::preset_sampling_unsupported()) });
        }
        if let Err(error) = self.options.validate_request(&request) {
            return Box::pin(async move { Err(error) });
        }
        let headers = self.options.headers.clone();
        let client = self.client.clone();
        let endpoint = self.endpoint.clone();
        let api_key = self.api_key.clone();
        let cancellation = request.cancellation.clone();
        let body = match build_request(&self.model, self.reasoning_effort, request) {
            Ok(body) => body,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let body = match self.options.apply(body) {
            Ok(body) => body,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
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
            tracing::debug!(provider = "openai_responses", %endpoint_host, %status, "provider response");
            if !status.is_success() {
                return Err(super::request_options::redact_error(
                    &headers,
                    decode_http_error(response).await,
                ));
            }
            Ok(Box::pin(
                decode_stream(response.bytes_stream())
                    .map(move |event| super::request_options::redact_event(&headers, event)),
            ) as ProviderStream)
        })
    }
}

#[derive(Serialize, Debug)]
struct ResponsesApiRequest {
    model: String,
    input: Vec<ResponsesInputItem>,
    stream: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<OpenAiTool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<ResponsesReasoning>,
}

#[derive(Serialize, Debug, PartialEq)]
struct ResponsesReasoning {
    summary: &'static str,
    effort: &'static str,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(untagged)]
enum ResponsesInputItem {
    User {
        role: &'static str,
        content: ResponsesUserContent,
    },
    AssistantMessage {
        #[serde(rename = "type")]
        item_type: &'static str,
        role: &'static str,
        status: &'static str,
        content: Vec<ResponsesOutputContentPart>,
    },
    FunctionCall {
        #[serde(rename = "type")]
        item_type: &'static str,
        call_id: String,
        name: String,
        arguments: String,
    },
    FunctionCallOutput {
        #[serde(rename = "type")]
        item_type: &'static str,
        call_id: String,
        output: String,
    },
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(untagged)]
enum ResponsesUserContent {
    Text(String),
    Parts(Vec<ResponsesUserContentPart>),
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ResponsesUserContentPart {
    InputText { text: String },
    InputImage { image_url: String },
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ResponsesOutputContentPart {
    OutputText { text: String },
}

#[derive(Serialize, Debug, PartialEq)]
struct OpenAiTool {
    #[serde(rename = "type")]
    tool_type: &'static str,
    name: String,
    description: String,
    parameters: serde_json::Value,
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

fn build_request(
    model: &str,
    effort: Option<ReasoningEffort>,
    request: CanonicalGenerationRequest,
) -> Result<ResponsesApiRequest, CoreError> {
    if let Some(c) = &request.cancellation
        && c.is_cancelled()
    {
        return Err(CoreError::cancelled());
    }

    let mut instructions = Vec::new();
    let mut input = Vec::new();

    for message in request.messages {
        if message.name.is_some() {
            return Err(CoreError::named_messages_unsupported());
        }
        match message.role {
            CanonicalMessageRole::System => {
                for part in message.parts {
                    match part {
                        CanonicalMessagePart::Reasoning(_) => {}
                        CanonicalMessagePart::Text(value) => {
                            if !value.is_empty() {
                                instructions.push(value);
                            }
                        }
                        CanonicalMessagePart::Image { .. }
                        | CanonicalMessagePart::ToolCall(_)
                        | CanonicalMessagePart::ToolResult { .. } => {
                            return Err(CoreError::protocol(
                                "OpenAI system messages cannot contain media or tool parts",
                            ));
                        }
                    }
                }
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
                            CanonicalMessagePart::Reasoning(_) => {}
                            CanonicalMessagePart::Text(value) => {
                                if !value.is_empty() {
                                    content_parts
                                        .push(ResponsesUserContentPart::InputText { text: value });
                                }
                            }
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
                                content_parts.push(ResponsesUserContentPart::InputImage {
                                    image_url: format!("data:{mime_type};base64,{encoded}"),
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
                    input.push(ResponsesInputItem::User {
                        role: "user",
                        content: ResponsesUserContent::Parts(content_parts),
                    });
                } else {
                    let mut text = String::new();
                    for part in message.parts {
                        match part {
                            CanonicalMessagePart::Reasoning(_) => {}
                            CanonicalMessagePart::Text(value) => text.push_str(&value),
                            CanonicalMessagePart::Image { .. } => unreachable!(),
                            CanonicalMessagePart::ToolCall(_)
                            | CanonicalMessagePart::ToolResult { .. } => {
                                return Err(CoreError::protocol(
                                    "OpenAI user messages cannot contain tool parts",
                                ));
                            }
                        }
                    }
                    input.push(ResponsesInputItem::User {
                        role: "user",
                        content: ResponsesUserContent::Text(text),
                    });
                }
            }
            CanonicalMessageRole::Assistant => {
                let mut text = String::new();
                for part in message.parts {
                    match part {
                        // Responses reasoning items are encrypted and cannot be rebuilt
                        // from streamed summary text.
                        CanonicalMessagePart::Reasoning(_) => {}
                        CanonicalMessagePart::Text(value) => text.push_str(&value),
                        CanonicalMessagePart::Image { .. } => {
                            return Err(CoreError::protocol(
                                "OpenAI assistant messages cannot contain image parts",
                            ));
                        }
                        CanonicalMessagePart::ToolCall(call) => {
                            if !text.is_empty() {
                                input.push(ResponsesInputItem::AssistantMessage {
                                    item_type: "message",
                                    role: "assistant",
                                    status: "completed",
                                    content: vec![ResponsesOutputContentPart::OutputText {
                                        text: std::mem::take(&mut text),
                                    }],
                                });
                            }
                            input.push(ResponsesInputItem::FunctionCall {
                                item_type: "function_call",
                                call_id: call.id,
                                name: call.name,
                                arguments: call.arguments.to_string(),
                            });
                        }
                        CanonicalMessagePart::ToolResult {
                            call_id,
                            name: _,
                            result,
                        } => {
                            if !text.is_empty() {
                                input.push(ResponsesInputItem::AssistantMessage {
                                    item_type: "message",
                                    role: "assistant",
                                    status: "completed",
                                    content: vec![ResponsesOutputContentPart::OutputText {
                                        text: std::mem::take(&mut text),
                                    }],
                                });
                            }
                            input.push(ResponsesInputItem::FunctionCallOutput {
                                item_type: "function_call_output",
                                call_id,
                                output: tool_result_content(result)?,
                            });
                        }
                    }
                }
                if !text.is_empty() {
                    input.push(ResponsesInputItem::AssistantMessage {
                        item_type: "message",
                        role: "assistant",
                        status: "completed",
                        content: vec![ResponsesOutputContentPart::OutputText { text }],
                    });
                }
            }
        }
    }

    let tools: Vec<OpenAiTool> = request
        .tool_definitions
        .into_iter()
        .map(|def| OpenAiTool {
            tool_type: "function",
            name: def.name,
            description: def.description,
            parameters: def.input_schema,
        })
        .collect();

    let has_tools = !tools.is_empty();
    let tool_choice = if has_tools { Some("auto") } else { None };

    let instructions = (!instructions.is_empty()).then(|| instructions.join("\n\n"));

    let reasoning = openai_normalize_effort(model, effort).map(|normalized| ResponsesReasoning {
        summary: "auto",
        effort: normalized,
    });

    Ok(ResponsesApiRequest {
        model: model.to_owned(),
        input,
        stream: true,
        tools,
        tool_choice,
        instructions,
        reasoning,
    })
}

struct PendingToolCall {
    call_id: String,
    name: String,
    arguments: String,
}

struct DecodeState<S> {
    body: S,
    sse: SseDecoder,
    pending_events: VecDeque<ProviderEvent>,
    pending_tool_calls: BTreeMap<u64, PendingToolCall>,
    finalized_tool_calls: BTreeMap<u64, ToolCall>,
    completed: bool,
    terminal: bool,
}

fn decode_data<S>(data: &str, state: &mut DecodeState<S>) -> Result<(), CoreError> {
    if data.trim() == "[DONE]" {
        if state.completed {
            state.terminal = true;
            return Ok(());
        } else {
            return Err(CoreError::protocol(
                "stream ended without response.completed",
            ));
        }
    }

    let json: serde_json::Value = serde_json::from_str(data)
        .map_err(|e| CoreError::protocol(format!("invalid JSON in responses stream: {e}")))?;

    let event_type = json["type"].as_str().unwrap_or_default();
    match event_type {
        "response.output_text.delta" | "response.refusal.delta" => {
            if let Some(delta) = json["delta"].as_str() {
                state
                    .pending_events
                    .push_back(ProviderEvent::TextDelta(delta.to_owned()));
            }
        }
        "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
            if let Some(delta) = json["delta"].as_str() {
                state
                    .pending_events
                    .push_back(ProviderEvent::ReasoningDelta(delta.to_owned()));
            }
        }
        "response.output_item.added" => {
            if json["item"]["type"].as_str() == Some("function_call") {
                let index = json["output_index"].as_u64().ok_or_else(|| {
                    CoreError::protocol("response.output_item.added omitted integer output_index")
                })?;
                let call_id = json["item"]["call_id"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        CoreError::protocol("response.output_item.added omitted function call_id")
                    })?
                    .to_owned();
                let name = json["item"]["name"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        CoreError::protocol("response.output_item.added omitted function name")
                    })?
                    .to_owned();
                let arguments = json["item"]["arguments"]
                    .as_str()
                    .ok_or_else(|| {
                        CoreError::protocol("response.output_item.added omitted function arguments")
                    })?
                    .to_owned();
                if state.pending_tool_calls.contains_key(&index)
                    || state.finalized_tool_calls.contains_key(&index)
                    || state
                        .pending_tool_calls
                        .values()
                        .any(|pending| pending.call_id == call_id)
                    || state
                        .finalized_tool_calls
                        .values()
                        .any(|call| call.id == call_id)
                {
                    return Err(CoreError::protocol(format!(
                        "duplicate OpenAI function call at output_index {index}"
                    )));
                }
                state.pending_tool_calls.insert(
                    index,
                    PendingToolCall {
                        call_id,
                        name,
                        arguments,
                    },
                );
            }
        }
        "response.function_call_arguments.delta" => {
            let index = json["output_index"].as_u64().ok_or_else(|| {
                CoreError::protocol(
                    "response.function_call_arguments.delta omitted integer output_index",
                )
            })?;
            let delta = json["delta"].as_str().ok_or_else(|| {
                CoreError::protocol("response.function_call_arguments.delta omitted delta")
            })?;
            let pending = state.pending_tool_calls.get_mut(&index).ok_or_else(|| {
                CoreError::protocol(format!(
                    "function argument delta referenced unknown output_index {index}"
                ))
            })?;
            pending.arguments.push_str(delta);
        }
        "response.function_call_arguments.done" => {
            let index = json["output_index"].as_u64().ok_or_else(|| {
                CoreError::protocol(
                    "response.function_call_arguments.done omitted integer output_index",
                )
            })?;
            let arguments = json["arguments"].as_str().ok_or_else(|| {
                CoreError::protocol("response.function_call_arguments.done omitted arguments")
            })?;
            let pending = state.pending_tool_calls.get(&index).ok_or_else(|| {
                CoreError::protocol(format!(
                    "function arguments done referenced unknown output_index {index}"
                ))
            })?;
            if pending.arguments != arguments {
                return Err(CoreError::protocol(format!(
                    "function arguments done did not match accumulated deltas at output_index {index}"
                )));
            }
        }
        "response.output_item.done" => {
            if json["item"]["type"].as_str() == Some("function_call") {
                let index = json["output_index"].as_u64().ok_or_else(|| {
                    CoreError::protocol("response.output_item.done omitted integer output_index")
                })?;
                let pending = state.pending_tool_calls.remove(&index).ok_or_else(|| {
                    CoreError::protocol(format!(
                        "function call completed without being added at output_index {index}"
                    ))
                })?;
                let call_id = json["item"]["call_id"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        CoreError::protocol("response.output_item.done omitted function call_id")
                    })?;
                let name = json["item"]["name"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        CoreError::protocol("response.output_item.done omitted function name")
                    })?;
                let arguments = json["item"]["arguments"].as_str().ok_or_else(|| {
                    CoreError::protocol("response.output_item.done omitted function arguments")
                })?;
                if pending.call_id != call_id || pending.name != name {
                    return Err(CoreError::protocol(format!(
                        "function call identity changed at output_index {index}"
                    )));
                }
                if pending.arguments != arguments {
                    return Err(CoreError::protocol(format!(
                        "function call arguments did not match accumulated deltas at output_index {index}"
                    )));
                }
                let parsed_arguments: serde_json::Value = if arguments.trim().is_empty() {
                    serde_json::json!({})
                } else {
                    serde_json::from_str(arguments).map_err(|error| {
                        CoreError::protocol(format!(
                            "OpenAI tool call '{call_id}' has malformed arguments: {error}"
                        ))
                    })?
                };
                if !parsed_arguments.is_object() {
                    return Err(CoreError::protocol(format!(
                        "OpenAI tool call '{call_id}' arguments were not a JSON object"
                    )));
                }
                state.finalized_tool_calls.insert(
                    index,
                    ToolCall {
                        id: call_id.to_owned(),
                        name: name.to_owned(),
                        arguments: parsed_arguments,
                    },
                );
            }
        }
        "response.completed" => {
            if !state.pending_tool_calls.is_empty() {
                return Err(CoreError::protocol(
                    "response.completed arrived before all function calls completed",
                ));
            }
            push_response_usage(&json, &mut state.pending_events);
            if !state.finalized_tool_calls.is_empty() {
                let calls = std::mem::take(&mut state.finalized_tool_calls)
                    .into_values()
                    .collect();
                state
                    .pending_events
                    .push_back(ProviderEvent::ToolCallsRequested {
                        calls,
                        continuation: None,
                    });
            }
            state.pending_events.push_back(ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Stop,
                continuation: None,
            });
            state.completed = true;
        }
        "response.incomplete" => {
            push_response_usage(&json, &mut state.pending_events);
            state.pending_events.push_back(ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Length,
                continuation: None,
            });
            state.completed = true;
        }
        "response.failed" => {
            push_response_usage(&json, &mut state.pending_events);
            let msg = json["response"]["error"]["message"]
                .as_str()
                .unwrap_or("response.failed without message");
            state
                .pending_events
                .push_back(ProviderEvent::Failed(CoreError::provider(format!(
                    "OpenAI Responses response.failed: {msg}"
                ))));
            state.completed = true;
        }
        "error" => {
            let code = json["code"].as_str().unwrap_or("unknown_error");
            let message = json["message"]
                .as_str()
                .unwrap_or("OpenAI Responses API returned an error event");
            state
                .pending_events
                .push_back(ProviderEvent::Failed(CoreError::provider(format!(
                    "OpenAI Responses error {code}: {message}"
                ))));
            state.terminal = true;
        }
        unknown => {
            tracing::debug!(event_type = %unknown, "ignoring unknown responses api event");
        }
    }
    Ok(())
}

fn push_response_usage(json: &serde_json::Value, pending: &mut VecDeque<ProviderEvent>) {
    let Some(usage) = json
        .pointer("/response/usage")
        .and_then(serde_json::Value::as_object)
    else {
        return;
    };
    pending.push_back(ProviderEvent::UsageUpdated(TokenUsage {
        input_tokens: usage
            .get("input_tokens")
            .and_then(serde_json::Value::as_u64),
        output_tokens: usage
            .get("output_tokens")
            .and_then(serde_json::Value::as_u64),
        total_tokens: usage
            .get("total_tokens")
            .and_then(serde_json::Value::as_u64),
    }));
}

fn decode_stream<S, B>(body: S) -> ProviderStream
where
    S: futures_util::Stream<Item = Result<B, reqwest::Error>> + Send + Unpin + 'static,
    B: AsRef<[u8]> + Send + 'static,
{
    let state = DecodeState {
        body,
        sse: SseDecoder::default(),
        pending_events: VecDeque::new(),
        pending_tool_calls: BTreeMap::new(),
        finalized_tool_calls: BTreeMap::new(),
        completed: false,
        terminal: false,
    };
    Box::pin(stream::unfold(state, |mut state| async move {
        loop {
            if let Some(event) = state.pending_events.pop_front() {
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
                                state.pending_events.push_back(ProviderEvent::Failed(error));
                                state.terminal = true;
                                break;
                            }
                            if state.terminal {
                                break;
                            }
                        }
                    }
                    Err(error) => {
                        state.pending_events.push_back(ProviderEvent::Failed(error));
                        state.terminal = true;
                    }
                },
                Some(Err(error)) => {
                    state
                        .pending_events
                        .push_back(ProviderEvent::Failed(CoreError::network(format!(
                            "stream read error: {error}"
                        ))));
                    state.terminal = true;
                }
                None => {
                    match state.sse.finish() {
                        Ok(events) => {
                            for data in events {
                                if let Err(error) = decode_data(&data, &mut state) {
                                    state.pending_events.push_back(ProviderEvent::Failed(error));
                                    state.terminal = true;
                                    break;
                                }
                            }
                        }
                        Err(error) => {
                            state.pending_events.push_back(ProviderEvent::Failed(error));
                            state.terminal = true;
                        }
                    }
                    if !state.completed && !state.terminal {
                        state
                            .pending_events
                            .push_back(ProviderEvent::Failed(CoreError::protocol(
                                "stream ended without response.completed",
                            )));
                    }
                    state.terminal = true;
                }
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{error::CoreErrorKind, provider::CanonicalMessage, tool::ToolDefinition};

    #[test]
    fn tool_failure_sends_only_the_message_to_the_model() {
        let content = tool_result_content(ToolResult::Failure {
            error: crate::tool::ToolError::invalid_arguments("bad path", "secret=/data/x"),
        })
        .unwrap();
        assert_eq!(content, r#"{"error":"bad path"}"#);
    }

    #[test]
    fn named_messages_are_rejected_before_serialization() {
        let mut req = request(
            CanonicalMessageRole::System,
            vec![CanonicalMessagePart::Text("example".into())],
            vec![],
        );
        req.messages[0].name = Some("example_user".into());
        assert_eq!(
            build_request("model", None, req).unwrap_err().code,
            "named_messages_unsupported"
        );
    }

    fn request(
        role: CanonicalMessageRole,
        parts: Vec<CanonicalMessagePart>,
        tools: Vec<ToolDefinition>,
    ) -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: None,
                role,
                parts,
            }],
            continuations: Vec::new(),
            tool_definitions: tools,
            response_message_id: "resp-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        }
    }

    #[test]
    fn dashscope_url_handling() {
        let u1 = resolve_responses_endpoint("https://dashscope.aliyuncs.com/compatible-mode/v1")
            .unwrap();
        assert_eq!(
            u1.as_str(),
            "https://dashscope.aliyuncs.com/api/v2/apps/protocols/compatible-mode/v1/responses"
        );

        let u2 = resolve_responses_endpoint(
            "https://dashscope.aliyuncs.com/api/v2/apps/protocols/compatible-mode/v1",
        )
        .unwrap();
        assert_eq!(
            u2.as_str(),
            "https://dashscope.aliyuncs.com/api/v2/apps/protocols/compatible-mode/v1/responses"
        );

        let u3 = resolve_responses_endpoint("https://api.openai.com/v1").unwrap();
        assert_eq!(u3.as_str(), "https://api.openai.com/v1/responses");
    }

    #[test]
    fn input_conversion_system_user_assistant_tools() {
        let req = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![
                CanonicalMessage {
                    name: None,
                    source_message_id: None,
                    role: CanonicalMessageRole::System,
                    parts: vec![CanonicalMessagePart::Text("Be helpful.".to_owned())],
                },
                CanonicalMessage {
                    name: None,
                    source_message_id: None,
                    role: CanonicalMessageRole::User,
                    parts: vec![CanonicalMessagePart::Text("hello".to_owned())],
                },
                CanonicalMessage {
                    name: None,
                    source_message_id: None,
                    role: CanonicalMessageRole::Assistant,
                    parts: vec![
                        CanonicalMessagePart::Text("Running tool".to_owned()),
                        CanonicalMessagePart::ToolCall(ToolCall {
                            id: "call_1".to_owned(),
                            name: "get_weather".to_owned(),
                            arguments: serde_json::json!({"location": "SF"}),
                        }),
                        CanonicalMessagePart::ToolResult {
                            call_id: "call_1".to_owned(),
                            name: "get_weather".to_owned(),
                            result: ToolResult::Success {
                                output: serde_json::json!({"temp": 72}),
                                attachments: Vec::new(),
                            },
                        },
                    ],
                },
            ],
            continuations: Vec::new(),
            tool_definitions: vec![ToolDefinition {
                name: "get_weather".to_owned(),
                description: "Get weather".to_owned(),
                input_schema: serde_json::json!({"type": "object"}),
            }],
            response_message_id: "resp-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };

        let body = build_request("gpt-5.1", Some(ReasoningEffort::High), req).unwrap();
        let json = serde_json::to_value(body).unwrap();

        assert_eq!(json["instructions"], "Be helpful.");
        assert_eq!(json["tool_choice"], "auto");
        assert_eq!(json["tools"][0]["type"], "function");
        assert_eq!(json["tools"][0]["name"], "get_weather");
        assert!(json["tools"][0].get("function").is_none());
        assert_eq!(json["reasoning"]["effort"], "high");

        let input = json["input"].as_array().unwrap();
        assert_eq!(input.len(), 4);

        // User
        assert_eq!(input[0]["role"], "user");
        assert_eq!(input[0]["content"], "hello");

        // Assistant text
        assert_eq!(input[1]["type"], "message");
        assert_eq!(input[1]["role"], "assistant");
        assert_eq!(input[1]["content"][0]["text"], "Running tool");

        // Function call
        assert_eq!(input[2]["type"], "function_call");
        assert_eq!(input[2]["call_id"], "call_1");
        assert_eq!(input[2]["name"], "get_weather");

        // Function call output
        assert_eq!(input[3]["type"], "function_call_output");
        assert_eq!(input[3]["call_id"], "call_1");
        assert_eq!(input[3]["output"], "{\"temp\":72}");
    }

    #[test]
    fn vision_request_creates_input_image() {
        struct TestResolver;
        impl super::super::AssetResolver for TestResolver {
            fn resolve_asset(
                &self,
                _asset_id: &str,
            ) -> Result<(crate::asset::Asset, std::path::PathBuf), CoreError> {
                let temp = tempfile::NamedTempFile::new().unwrap();
                std::fs::write(temp.path(), b"fake_png").unwrap();
                // Keep file alive by leaking tempfile path in test
                let (_file, path) = temp.keep().unwrap();
                let asset = crate::asset::Asset {
                    id: "test".to_owned(),
                    mime_type: "image/png".to_owned(),
                    byte_size: 8,
                    width: 100,
                    height: 100,
                    sha256: "dummy".to_owned(),
                    relative_path: "dummy".to_owned(),
                    original_file_name: None,
                    created_at_ms: 0,
                    origin: crate::asset::AssetOrigin::Upload,
                };
                Ok((asset, path))
            }
        }

        let mut req = request(
            CanonicalMessageRole::User,
            vec![
                CanonicalMessagePart::Text("Look:".to_owned()),
                CanonicalMessagePart::Image {
                    asset_id: "img1".to_owned(),
                    mime_type: "image/png".to_owned(),
                    width: None,
                    height: None,
                },
            ],
            Vec::new(),
        );
        req.asset_resolver = Some(std::sync::Arc::new(TestResolver));

        let body = build_request("gpt-5.1", None, req).unwrap();
        let json = serde_json::to_value(body).unwrap();
        let parts = json["input"][0]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], "input_text");
        assert_eq!(parts[0]["text"], "Look:");
        assert_eq!(parts[1]["type"], "input_image");
        assert!(
            parts[1]["image_url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }

    #[tokio::test]
    async fn sse_playback_text_reasoning_and_completion() {
        let chunks = [
            "data: {\"type\": \"response.output_text.delta\", \"delta\": \"Hello \"}\n\n",
            "data: {\"type\": \"response.output_text.delta\", \"delta\": \"world!\"}\n\n",
            "data: {\"type\": \"response.reasoning_text.delta\", \"delta\": \"Thinking step\"}\n\n",
            "data: {\"type\": \"response.completed\", \"response\": {\"usage\": {\"input_tokens\": 10, \"output_tokens\": 20, \"total_tokens\": 30}}}\n\n",
            "data: [DONE]\n\n",
        ];
        let bytes: Vec<u8> = chunks.concat().into_bytes();
        let stream = decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(bytes)]));
        let events: Vec<ProviderEvent> = stream.collect().await;

        assert_eq!(events.len(), 5);
        match &events[0] {
            ProviderEvent::TextDelta(t) => assert_eq!(t, "Hello "),
            _ => panic!("unexpected event 0"),
        }
        match &events[1] {
            ProviderEvent::TextDelta(t) => assert_eq!(t, "world!"),
            _ => panic!("unexpected event 1"),
        }
        match &events[2] {
            ProviderEvent::ReasoningDelta(r) => assert_eq!(r, "Thinking step"),
            _ => panic!("unexpected event 2"),
        }
        match &events[3] {
            ProviderEvent::UsageUpdated(u) => {
                assert_eq!(u.input_tokens, Some(10));
                assert_eq!(u.output_tokens, Some(20));
                assert_eq!(u.total_tokens, Some(30));
            }
            _ => panic!("unexpected event 3"),
        }
        match &events[4] {
            ProviderEvent::Completed { finish_reason, .. } => {
                assert_eq!(*finish_reason, ProviderFinishReason::Stop);
            }
            _ => panic!("unexpected event 4"),
        }
    }

    #[tokio::test]
    async fn sse_playback_surfaces_refusal_text_and_error_details() {
        let refusal = concat!(
            "data: {\"type\":\"response.refusal.delta\",\"delta\":\"I cannot help with that.\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{}}\n\n",
            "data: [DONE]\n\n",
        );
        let events = decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(
            refusal.as_bytes(),
        )]))
        .collect::<Vec<_>>()
        .await;
        assert!(matches!(
            events.as_slice(),
            [ProviderEvent::TextDelta(text), ProviderEvent::Completed { .. }]
                if text == "I cannot help with that."
        ));

        let error = "data: {\"type\":\"error\",\"code\":\"server_error\",\"message\":\"upstream unavailable\",\"param\":null}\n\n";
        let events = decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(
            error.as_bytes(),
        )]))
        .collect::<Vec<_>>()
        .await;
        assert!(matches!(
            events.as_slice(),
            [ProviderEvent::Failed(error)]
                if error.kind == CoreErrorKind::Provider
                    && error.debug_context.contains("upstream unavailable")
        ));
    }

    #[tokio::test]
    async fn sse_playback_tool_call_lifecycle() {
        let chunks = [
            "data: {\"type\": \"response.output_item.added\", \"output_index\": 0, \"item\": {\"type\": \"function_call\", \"id\": \"fc_abc\", \"call_id\": \"call_abc\", \"name\": \"calc\", \"arguments\": \"\"}}\n\n",
            "data: {\"type\": \"response.function_call_arguments.delta\", \"output_index\": 0, \"delta\": \"{\\\"x\\\":\"}\n\n",
            "data: {\"type\": \"response.function_call_arguments.delta\", \"output_index\": 0, \"delta\": \"1}\"}\n\n",
            "data: {\"type\": \"response.function_call_arguments.done\", \"output_index\": 0, \"arguments\": \"{\\\"x\\\":1}\"}\n\n",
            "data: {\"type\": \"response.output_item.done\", \"output_index\": 0, \"item\": {\"type\": \"function_call\", \"id\": \"fc_abc\", \"call_id\": \"call_abc\", \"name\": \"calc\", \"arguments\": \"{\\\"x\\\":1}\"}}\n\n",
            "data: {\"type\": \"response.completed\", \"response\": {}}\n\n",
            "data: [DONE]\n\n",
        ];
        let bytes: Vec<u8> = chunks.concat().into_bytes();
        let stream = decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(bytes)]));
        let events: Vec<ProviderEvent> = stream.collect().await;

        assert_eq!(events.len(), 2);
        match &events[0] {
            ProviderEvent::ToolCallsRequested { calls, .. } => {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].id, "call_abc");
                assert_eq!(calls[0].name, "calc");
                assert_eq!(calls[0].arguments, serde_json::json!({"x": 1}));
            }
            _ => panic!("expected ToolCallsRequested"),
        }
        assert!(matches!(events[1], ProviderEvent::Completed { .. }));
    }

    #[tokio::test]
    async fn empty_function_arguments_are_an_empty_object() {
        let body = concat!(
            "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call\",\"name\":\"clock\",\"arguments\":\"\"}}\n\n",
            "data: {\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call\",\"name\":\"clock\",\"arguments\":\"\"}}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{}}\n\n",
        );
        let events: Vec<_> =
            decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes())]))
                .collect()
                .await;
        assert!(
            matches!(&events[0], ProviderEvent::ToolCallsRequested { calls, .. } if calls[0].arguments == serde_json::json!({}))
        );
    }

    #[tokio::test]
    async fn sse_rejects_malformed_tool_call_lifecycle() {
        let cases = [
            "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":0,\"delta\":\"{}\"}\n\n",
            "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"name\":\"calc\",\"arguments\":\"\"}}\n\n",
            "data: {\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_abc\",\"name\":\"calc\",\"arguments\":\"{}\"}}\n\n",
            "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_abc\",\"name\":\"calc\",\"arguments\":\"\"}}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n",
            "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_abc\",\"name\":\"calc\",\"arguments\":\"\"}}\n\ndata: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":0,\"delta\":\"{\\\"x\\\":1}\"}\n\ndata: {\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_abc\",\"name\":\"calc\",\"arguments\":\"{\\\"x\\\":2}\"}}\n\n",
        ];

        for case in cases {
            let events: Vec<ProviderEvent> =
                decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(case.as_bytes())]))
                    .collect()
                    .await;
            assert!(matches!(events.last(), Some(ProviderEvent::Failed(_))));
        }
    }

    #[tokio::test]
    async fn sse_playback_incomplete_failed_and_premature_done() {
        // Incomplete
        let incomplete_bytes =
            "data: {\"type\": \"response.incomplete\", \"response\": {\"usage\": {\"input_tokens\": 7, \"output_tokens\": 8, \"total_tokens\": 15}}}\n\ndata: [DONE]\n\n".as_bytes();
        let events: Vec<ProviderEvent> =
            decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(
                incomplete_bytes,
            )]))
            .collect()
            .await;
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: Some(7),
                output_tokens: Some(8),
                total_tokens: Some(15),
            })
        ));
        match &events[1] {
            ProviderEvent::Completed { finish_reason, .. } => {
                assert_eq!(*finish_reason, ProviderFinishReason::Length);
            }
            _ => panic!("expected Completed Length"),
        }

        // Failed
        let failed_bytes =
            "data: {\"type\": \"response.failed\", \"response\": {\"error\": {\"message\": \"server overloaded\"}, \"usage\": {\"input_tokens\": 4, \"output_tokens\": 1, \"total_tokens\": 5}}}\n\n".as_bytes();
        let events: Vec<ProviderEvent> =
            decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(failed_bytes)]))
                .collect()
                .await;
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: Some(4),
                output_tokens: Some(1),
                total_tokens: Some(5),
            })
        ));
        match &events[1] {
            ProviderEvent::Failed(err) => {
                assert_eq!(err.kind, CoreErrorKind::Provider);
                assert!(err.debug_context.contains("server overloaded"));
            }
            _ => panic!("expected Failed"),
        }

        // Premature stream end without response.completed
        let premature_bytes =
            "data: {\"type\": \"response.output_text.delta\", \"delta\": \"incomplete text\"}\n\n"
                .as_bytes();
        let events: Vec<ProviderEvent> =
            decode_stream(stream::iter(vec![Ok::<_, reqwest::Error>(premature_bytes)]))
                .collect()
                .await;
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], ProviderEvent::TextDelta(_)));
        match &events[1] {
            ProviderEvent::Failed(err) => {
                assert!(
                    err.debug_context
                        .contains("stream ended without response.completed")
                        || err
                            .debug_context
                            .contains("stream ended without response.completed")
                );
            }
            _ => panic!("expected Failed"),
        }
    }
}

#[cfg(test)]
mod regression_reasoning {
    use super::*;
    #[test]
    fn regression_responses_preserves_normalized_off_effort() {
        let model = "gpt-5.4";
        let expected = openai_normalize_effort(model, Some(ReasoningEffort::Off));
        assert_eq!(expected, Some("none"));
        let request = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![],
            continuations: vec![],
            tool_definitions: vec![],
            response_message_id: "audit".into(),
            asset_resolver: None,
            cancellation: None,
        };
        let body = build_request(model, Some(ReasoningEffort::Off), request).unwrap();
        assert_eq!(
            body.reasoning.map(|r| r.effort),
            expected,
            "Responses dropped the explicit Off setting before normalization"
        );
    }
}
