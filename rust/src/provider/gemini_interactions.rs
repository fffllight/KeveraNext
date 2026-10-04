use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use futures_util::{StreamExt, stream};
use reqwest::{Client, Url, header};
use serde::{Deserialize, Serialize};

use crate::{
    error::CoreError,
    tool::{ToolCall, ToolResult},
};

use super::effort::{ReasoningEffort, gemini_thinking_level};
use super::{
    CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole,
    NewProviderContinuation, Provider, ProviderEvent, ProviderFinishReason, ProviderFuture,
    ProviderStream, TokenUsage, http::decode_http_error, sse::SseDecoder,
};

pub(crate) const OFFICIAL_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const CONTINUATION_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug)]
pub(crate) struct GeminiInteractionsConfig {
    pub api_key: String,
    pub model: String,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub allow_insecure_http: bool,
}

#[derive(Debug)]
pub(crate) struct GeminiInteractionsProvider {
    options: super::request_options::RequestOptions,
    client: Client,
    endpoint: Url,
    api_key: String,
    model: String,
    reasoning_effort: Option<ReasoningEffort>,
}

impl GeminiInteractionsProvider {
    pub(crate) fn with_options(mut self, options: super::request_options::RequestOptions) -> Self {
        self.options = options;
        self
    }

    pub(crate) fn new(config: GeminiInteractionsConfig, client: Client) -> Result<Self, CoreError> {
        Self::new_with_base_url(config, OFFICIAL_BASE_URL, client)
    }

    pub(crate) fn new_with_base_url(
        config: GeminiInteractionsConfig,
        base_url: &str,
        client: Client,
    ) -> Result<Self, CoreError> {
        let api_key = config.api_key.trim();
        let model = config.model.trim();
        if api_key.is_empty() || model.is_empty() {
            return Err(CoreError::invalid_input(
                "Gemini API key and model are required.",
            ));
        }
        let base_url = base_url.trim().trim_end_matches('/');
        let parsed_base = Url::parse(base_url).map_err(|error| {
            CoreError::invalid_input(format!("Gemini API base URL is invalid: {error}"))
        })?;
        if !matches!(parsed_base.scheme(), "http" | "https")
            || parsed_base.host_str().is_none()
            || parsed_base.query().is_some()
            || parsed_base.fragment().is_some()
        {
            return Err(CoreError::invalid_input(
                "Gemini API base URL must be an HTTP(S) root without a query or fragment.",
            ));
        }
        if !parsed_base.username().is_empty() || parsed_base.password().is_some() {
            return Err(CoreError::invalid_input(
                "Gemini API base URL cannot contain credentials.",
            ));
        }
        if parsed_base.scheme() == "http" && !config.allow_insecure_http {
            return Err(CoreError::invalid_input(
                "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
            ));
        }
        let endpoint = Url::parse(&format!("{base_url}/v1beta/interactions")).map_err(|error| {
            CoreError::invalid_input(format!("Could not build Gemini endpoint: {error}"))
        })?;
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

pub const GEMINI_MAX_INLINE_REQUEST_BYTES: usize = 20 * 1024 * 1024; // 20 MB

pub fn base64_encoded_len(raw_bytes: usize) -> usize {
    raw_bytes.div_ceil(3) * 4
}

impl Provider for GeminiInteractionsProvider {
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
        let prepared = match build_request(&self.model, self.reasoning_effort, request) {
            Ok(prepared) => prepared,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let PreparedInteractionRequest {
            body,
            response_prefix,
        } = prepared;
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
                .header("x-goog-api-key", api_key)
                .header(header::ACCEPT, "text/event-stream")
                .json(&body)
                .send()
                .await
                .map_err(|error| CoreError::network(format!("request failed: {error}")))?;
            let status = response.status();
            tracing::debug!(provider = "gemini_interactions", %endpoint_host, %status, "provider response");
            if !status.is_success() {
                return Err(super::request_options::redact_error(
                    &headers,
                    decode_http_error(response).await,
                ));
            }
            Ok(Box::pin(
                decode_stream(response.bytes_stream(), response_prefix)
                    .map(move |event| super::request_options::redact_event(&headers, event)),
            ) as ProviderStream)
        })
    }
}

#[derive(Serialize, Debug)]
struct InteractionRequest {
    model: String,
    input: Vec<InteractionStep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<String>,
    stream: bool,
    store: bool,
    generation_config: GenerationConfig,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<FunctionTool>,
}

#[derive(Debug)]
struct PreparedInteractionRequest {
    body: InteractionRequest,
    response_prefix: Vec<InteractionStep>,
}

#[derive(Serialize, Debug)]
struct FunctionTool {
    #[serde(rename = "type")]
    kind: &'static str,
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Serialize, Debug)]
struct GenerationConfig {
    thinking_summaries: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    thinking_level: Option<&'static str>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum InteractionStep {
    UserInput {
        content: Vec<InteractionContent>,
    },
    ModelOutput {
        content: Vec<TextContent>,
    },
    Thought {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        signature: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        summary: Vec<TextContent>,
    },
    FunctionCall {
        id: String,
        name: String,
        arguments: serde_json::Value,
    },
    FunctionResult {
        call_id: String,
        name: String,
        result: Vec<TextContent>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum InteractionContent {
    Text { text: String },
    Image { data: String, mime_type: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct TextContent {
    #[serde(rename = "type")]
    kind: TextContentKind,
    text: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum TextContentKind {
    Text,
}

#[derive(Deserialize, Serialize)]
struct ContinuationPayload {
    steps: Vec<InteractionStep>,
}

fn build_request(
    model: &str,
    effort: Option<ReasoningEffort>,
    request: CanonicalGenerationRequest,
) -> Result<PreparedInteractionRequest, CoreError> {
    if let Some(c) = &request.cancellation
        && c.is_cancelled()
    {
        return Err(CoreError::cancelled());
    }
    // Pre-flight check on estimated payload size
    if request
        .messages
        .iter()
        .any(|message| message.name.is_some())
    {
        return Err(CoreError::named_messages_unsupported());
    }
    let mut estimated_size: usize = 4096;
    for message in &request.messages {
        for part in &message.parts {
            match part {
                CanonicalMessagePart::Text(t) => estimated_size += t.len(),
                CanonicalMessagePart::Image { asset_id, .. } => {
                    if let Some(resolver) = &request.asset_resolver
                        && let Ok((asset, _)) = resolver.resolve_asset(asset_id)
                    {
                        estimated_size += base64_encoded_len(asset.byte_size as usize);
                    }
                }
                _ => {}
            }
        }
    }
    if estimated_size > GEMINI_MAX_INLINE_REQUEST_BYTES {
        return Err(CoreError::provider(format!(
            "Gemini inline request size (estimated ~{estimated_size} bytes) exceeds limit of {GEMINI_MAX_INLINE_REQUEST_BYTES} bytes"
        )));
    }

    let response_message_id = request.response_message_id.clone();
    let asset_resolver = request.asset_resolver.as_deref();
    let cancellation = request.cancellation.as_ref();
    let tools = request
        .tool_definitions
        .into_iter()
        .map(|definition| FunctionTool {
            kind: "function",
            name: definition.name,
            description: definition.description,
            parameters: definition.input_schema,
        })
        .collect();
    let continuations = request
        .continuations
        .into_iter()
        .filter(|continuation| {
            continuation.provider == "gemini_interactions" && continuation.model == model
        })
        .map(|continuation| (continuation.owner_message_id.clone(), continuation))
        .collect::<HashMap<_, _>>();
    let mut input = Vec::new();
    let mut system_parts = Vec::new();
    let mut response_prefix = Vec::new();
    for message in request.messages {
        match message.role {
            CanonicalMessageRole::System => system_parts.push(message_text(&message)?),
            CanonicalMessageRole::User => {
                input.push(user_step(&message, asset_resolver, cancellation)?)
            }
            CanonicalMessageRole::Assistant => {
                let continued = if let Some(continuation) = message
                    .source_message_id
                    .as_ref()
                    .and_then(|id| continuations.get(id))
                {
                    if continuation.schema_version != CONTINUATION_SCHEMA_VERSION {
                        return Err(CoreError::storage(format!(
                            "unsupported Gemini continuation schema version {}",
                            continuation.schema_version
                        )));
                    }
                    Some(
                        serde_json::from_str::<ContinuationPayload>(&continuation.payload)
                            .map_err(|error| {
                                CoreError::storage(format!(
                                    "invalid Gemini continuation payload: {error}"
                                ))
                            })?,
                    )
                } else {
                    None
                };
                let replayed = replay_assistant(
                    &message,
                    continued
                        .map(|continuation| continuation.steps)
                        .unwrap_or_default(),
                )?;
                if message.source_message_id.as_deref() == Some(&response_message_id) {
                    response_prefix = replayed.clone();
                }
                input.extend(replayed);
            }
        }
    }
    let thinking_level = gemini_thinking_level(model, effort);
    let body = InteractionRequest {
        model: model.to_owned(),
        input,
        system_instruction: (!system_parts.is_empty()).then(|| system_parts.join("\n\n")),
        stream: true,
        store: false,
        generation_config: GenerationConfig {
            thinking_summaries: "auto",
            thinking_level,
        },
        tools,
    };
    let serialized_size = serde_json::to_vec(&body)
        .map_err(|e| CoreError::internal(format!("could not check Gemini request size: {e}")))?
        .len();
    if serialized_size > GEMINI_MAX_INLINE_REQUEST_BYTES {
        return Err(CoreError::provider(format!(
            "Gemini inline request size ({serialized_size} bytes) exceeds limit of {GEMINI_MAX_INLINE_REQUEST_BYTES} bytes"
        )));
    }
    Ok(PreparedInteractionRequest {
        body,
        response_prefix,
    })
}

fn user_step(
    message: &CanonicalMessage,
    asset_resolver: Option<&dyn crate::provider::AssetResolver>,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<InteractionStep, CoreError> {
    let mut content = Vec::new();
    for part in &message.parts {
        match part {
            CanonicalMessagePart::Reasoning(_) => {}
            CanonicalMessagePart::Text(text) => {
                if !text.is_empty() {
                    content.push(InteractionContent::Text { text: text.clone() });
                }
            }
            CanonicalMessagePart::Image {
                asset_id,
                mime_type,
                ..
            } => {
                if let Some(c) = cancellation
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
                let resolver = asset_resolver.ok_or_else(|| {
                    CoreError::storage("Asset resolver is not available for vision request.")
                })?;
                let (_asset, path) = resolver.resolve_asset(asset_id)?;
                let bytes = std::fs::read(&path)
                    .map_err(|e| CoreError::storage(format!("Could not read asset file: {e}")))?;
                use base64::prelude::{BASE64_STANDARD, Engine};
                let data = BASE64_STANDARD.encode(&bytes);
                content.push(InteractionContent::Image {
                    data,
                    mime_type: mime_type.clone(),
                });
            }
            CanonicalMessagePart::ToolCall(_) | CanonicalMessagePart::ToolResult { .. } => {
                return Err(CoreError::protocol(
                    "Gemini user messages cannot contain tool parts",
                ));
            }
        }
    }
    Ok(InteractionStep::UserInput { content })
}

fn message_text(message: &CanonicalMessage) -> Result<String, CoreError> {
    let mut text = String::new();
    for part in &message.parts {
        match part {
            CanonicalMessagePart::Text(value) => text.push_str(value),
            CanonicalMessagePart::Reasoning(_) => {}
            CanonicalMessagePart::Image { .. } => {
                return Err(CoreError::invalid_input(
                    "Images are not supported in system messages.",
                ));
            }
            CanonicalMessagePart::ToolCall(_) | CanonicalMessagePart::ToolResult { .. } => {
                return Err(CoreError::invalid_input(
                    "Tool content is only valid in assistant messages.",
                ));
            }
        }
    }
    Ok(text)
}

fn replay_assistant(
    message: &CanonicalMessage,
    provider_steps: Vec<InteractionStep>,
) -> Result<Vec<InteractionStep>, CoreError> {
    let results = message
        .parts
        .iter()
        .filter_map(|part| match part {
            CanonicalMessagePart::ToolResult {
                call_id,
                name,
                result,
            } => Some((
                call_id.clone(),
                (name.clone(), canonical_tool_result_value(result)),
            )),
            CanonicalMessagePart::Text(_)
            | CanonicalMessagePart::Reasoning(_)
            | CanonicalMessagePart::Image { .. }
            | CanonicalMessagePart::ToolCall(_) => None,
        })
        .collect::<HashMap<_, _>>();
    if !provider_steps.is_empty() {
        let existing_result_ids = provider_steps
            .iter()
            .filter_map(|step| match step {
                InteractionStep::FunctionResult { call_id, .. } => Some(call_id.clone()),
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>();
        let mut replayed = Vec::new();
        for step in provider_steps {
            let result = match &step {
                InteractionStep::FunctionCall { id, name, .. }
                    if !existing_result_ids.contains(id) =>
                {
                    results
                        .get(id)
                        .map(|(_, output)| function_result(id, name, output))
                }
                _ => None,
            };
            replayed.push(step);
            if let Some(result) = result {
                replayed.push(result?);
            }
        }
        return Ok(replayed);
    }

    let mut replayed = Vec::new();
    for part in &message.parts {
        match part {
            // Thought steps replay with their signatures from the continuation.
            CanonicalMessagePart::Reasoning(_) => {}
            CanonicalMessagePart::Text(text) => {
                replayed.push(text_step(false, text.clone()));
            }
            CanonicalMessagePart::Image { .. } => {
                return Err(CoreError::invalid_input(
                    "Assistant image parts are not supported by Gemini provider.",
                ));
            }
            CanonicalMessagePart::ToolCall(call) => {
                let id = call.id.clone();
                let name = call.name.clone();
                replayed.push(InteractionStep::FunctionCall {
                    id: id.clone(),
                    name: name.clone(),
                    arguments: call.arguments.clone(),
                });
                if let Some((_, output)) = results.get(&id) {
                    replayed.push(function_result(&id, &name, output)?);
                }
            }
            CanonicalMessagePart::ToolResult { .. } => {}
        }
    }
    Ok(replayed)
}

fn canonical_tool_result_value(result: &ToolResult) -> serde_json::Value {
    match result {
        ToolResult::Success { output, .. } => output.clone(),
        ToolResult::Failure { error } => serde_json::json!({
            "error": error.message,
        }),
    }
}

fn function_result(
    call_id: &str,
    name: &str,
    output: &serde_json::Value,
) -> Result<InteractionStep, CoreError> {
    let text = serde_json::to_string(output).map_err(|error| {
        CoreError::internal(format!("could not serialize Gemini tool result: {error}"))
    })?;
    Ok(InteractionStep::FunctionResult {
        call_id: call_id.to_owned(),
        name: name.to_owned(),
        result: vec![TextContent {
            kind: TextContentKind::Text,
            text,
        }],
    })
}

fn text_step(user: bool, text: String) -> InteractionStep {
    if user {
        InteractionStep::UserInput {
            content: vec![InteractionContent::Text { text }],
        }
    } else {
        InteractionStep::ModelOutput {
            content: vec![TextContent {
                kind: TextContentKind::Text,
                text,
            }],
        }
    }
}

struct DecodeState<S> {
    body: S,
    sse: SseDecoder,
    pending: VecDeque<ProviderEvent>,
    response_prefix: Vec<InteractionStep>,
    steps: BTreeMap<usize, StreamingStep>,
    open_step: Option<usize>,
    completion: Option<(NewProviderContinuation, ProviderFinishReason)>,
    terminal: bool,
}

enum StreamingStep {
    Complete(InteractionStep),
    FunctionCall {
        id: String,
        name: String,
        initial_arguments: Option<serde_json::Value>,
        arguments_json: String,
    },
}

fn decode_stream<S, B>(body: S, response_prefix: Vec<InteractionStep>) -> ProviderStream
where
    S: futures_util::Stream<Item = Result<B, reqwest::Error>> + Send + Unpin + 'static,
    B: AsRef<[u8]> + Send + 'static,
{
    let state = DecodeState {
        body,
        sse: SseDecoder::default(),
        pending: VecDeque::new(),
        response_prefix,
        steps: BTreeMap::new(),
        open_step: None,
        completion: None,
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
                        if state.completion.is_some() {
                            if let Err(error) = finish_completed(&mut state) {
                                state.pending.push_back(ProviderEvent::Failed(error));
                                state.terminal = true;
                            }
                        } else {
                            state
                                .pending
                                .push_back(ProviderEvent::Failed(CoreError::protocol(
                                    "Gemini interaction stream ended before interaction.completed",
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
        return finish_completed(state);
    }
    if state.completion.is_some() {
        return Err(CoreError::protocol(
            "Gemini emitted data after interaction.completed",
        ));
    }
    let event: serde_json::Value = serde_json::from_str(data)
        .map_err(|error| CoreError::protocol(format!("malformed Gemini stream event: {error}")))?;
    let event_type = required_str(&event, "event_type")?;
    match event_type {
        "interaction.created" => validate_interaction_status(&event, "in_progress"),
        "interaction.in_progress" => validate_interaction_status(&event, "in_progress"),
        "interaction.status_update" => decode_status_update(&event, state),
        "interaction.requires_action" => finish_requires_action(&event, state),
        "step.start" => decode_step_start(&event, state),
        "step.delta" => decode_step_delta(&event, state),
        "step.stop" => decode_step_stop(&event, state),
        "interaction.completed" => decode_completed(&event, state),
        "error" => {
            let message = event
                .pointer("/error/message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Gemini returned an error event");
            Err(CoreError::provider(format!(
                "Gemini interaction error event: {message}"
            )))
        }
        other => Err(CoreError::protocol(format!(
            "unsupported Gemini interaction event: {other}"
        ))),
    }
}

fn validate_interaction_status(event: &serde_json::Value, expected: &str) -> Result<(), CoreError> {
    let status = event
        .pointer("/interaction/status")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CoreError::protocol("Gemini lifecycle event omitted interaction status"))?;
    if status == expected {
        Ok(())
    } else {
        Err(CoreError::protocol(format!(
            "Gemini lifecycle event had unexpected status: {status}"
        )))
    }
}

fn decode_status_update<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    match required_str(event, "status")? {
        "in_progress" => Ok(()),
        "requires_action" => finish_requires_action(event, state),
        "failed" => Err(CoreError::provider("Gemini interaction failed remotely")),
        "cancelled" => Err(CoreError::provider(
            "Gemini interaction was cancelled remotely",
        )),
        "incomplete" | "budget_exceeded" => finish_incomplete(event, state),
        "completed" => Err(CoreError::protocol(
            "Gemini reported completed status without interaction.completed",
        )),
        other => Err(CoreError::protocol(format!(
            "unsupported Gemini interaction status: {other}"
        ))),
    }
}

fn decode_step_start<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    if state.open_step.is_some() {
        return Err(CoreError::protocol(
            "Gemini started a step before stopping the previous step",
        ));
    }
    let index = required_index(event)?;
    if state.steps.contains_key(&index) {
        return Err(CoreError::protocol("Gemini repeated a step index"));
    }
    let step = event
        .get("step")
        .ok_or_else(|| CoreError::protocol("Gemini step.start omitted step"))?;
    let step_type = required_str(step, "type")?;
    let parsed = match step_type {
        "thought" => {
            let signature = step
                .get("signature")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let summary = parse_content_array(step.get("summary"), "thought summary")?;
            for content in &summary {
                if !content.text.is_empty() {
                    state
                        .pending
                        .push_back(ProviderEvent::ReasoningDelta(content.text.clone()));
                }
            }
            StreamingStep::Complete(InteractionStep::Thought { signature, summary })
        }
        "model_output" => {
            let content = parse_content_array(step.get("content"), "model output")?;
            for item in &content {
                if !item.text.is_empty() {
                    state
                        .pending
                        .push_back(ProviderEvent::TextDelta(item.text.clone()));
                }
            }
            StreamingStep::Complete(InteractionStep::ModelOutput { content })
        }
        "function_call" => StreamingStep::FunctionCall {
            id: required_str(step, "id")?.to_owned(),
            name: required_str(step, "name")?.to_owned(),
            initial_arguments: step.get("arguments").cloned(),
            arguments_json: String::new(),
        },
        "google_search_call"
        | "google_search_result"
        | "google_maps_call"
        | "google_maps_result"
        | "url_context_call"
        | "url_context_result"
        | "code_execution_call"
        | "code_execution_result"
        | "file_search_call"
        | "file_search_result" => {
            return Err(CoreError::provider(format!(
                "Gemini step {step_type} requires tools, which are not supported yet"
            )));
        }
        other => {
            return Err(CoreError::protocol(format!(
                "unsupported Gemini step type: {other}"
            )));
        }
    };
    state.steps.insert(index, parsed);
    state.open_step = Some(index);
    Ok(())
}

fn decode_step_delta<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    let index = required_index(event)?;
    if state.open_step != Some(index) {
        return Err(CoreError::protocol(
            "Gemini step.delta did not match the active step",
        ));
    }
    let delta = event
        .get("delta")
        .ok_or_else(|| CoreError::protocol("Gemini step.delta omitted delta"))?;
    let delta_type = required_str(delta, "type")?;
    let step = state
        .steps
        .get_mut(&index)
        .ok_or_else(|| CoreError::protocol("Gemini delta referenced an unknown step"))?;
    match (step, delta_type) {
        (StreamingStep::Complete(InteractionStep::ModelOutput { content }), "text") => {
            let text = required_str(delta, "text")?.to_owned();
            if !text.is_empty() {
                if let Some(last) = content.last_mut() {
                    last.text.push_str(&text);
                } else {
                    content.push(TextContent {
                        kind: TextContentKind::Text,
                        text: text.clone(),
                    });
                }
                state.pending.push_back(ProviderEvent::TextDelta(text));
            }
            Ok(())
        }
        (StreamingStep::Complete(InteractionStep::Thought { summary, .. }), "thought_summary") => {
            let content_value = delta
                .get("content")
                .ok_or_else(|| CoreError::protocol("Gemini thought summary omitted content"))?;
            let content = parse_text_content(content_value, "thought summary")?;
            if !content.text.is_empty() {
                state
                    .pending
                    .push_back(ProviderEvent::ReasoningDelta(content.text.clone()));
                summary.push(content);
            }
            Ok(())
        }
        (
            StreamingStep::Complete(InteractionStep::Thought { signature, .. }),
            "thought_signature",
        ) => {
            let value = required_str(delta, "signature")?;
            if value.is_empty() {
                return Err(CoreError::protocol(
                    "Gemini emitted an empty thought signature delta",
                ));
            }
            *signature = Some(value.to_owned());
            Ok(())
        }
        (StreamingStep::FunctionCall { arguments_json, .. }, "arguments_delta" | "arguments") => {
            let value = delta
                .get("arguments")
                .or_else(|| delta.get("partial_arguments"))
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    CoreError::protocol("Gemini function argument delta omitted JSON fragment")
                })?;
            arguments_json.push_str(value);
            Ok(())
        }
        (_, "google_search_call" | "google_search_result") => Err(CoreError::provider(
            "Gemini requested a provider-native tool, which is not supported in this phase",
        )),
        _ => Err(CoreError::protocol(format!(
            "Gemini delta {delta_type} did not match its step"
        ))),
    }
}

fn decode_step_stop<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    let index = required_index(event)?;
    if state.open_step != Some(index) {
        return Err(CoreError::protocol(
            "Gemini step.stop did not match the active step",
        ));
    }
    state.open_step = None;
    let step = state
        .steps
        .get_mut(&index)
        .ok_or_else(|| CoreError::protocol("Gemini stopped an unknown step"))?;
    if let StreamingStep::FunctionCall {
        id,
        name,
        initial_arguments,
        arguments_json,
    } = step
    {
        let arguments = if arguments_json.trim().is_empty() {
            initial_arguments
                .take()
                .unwrap_or_else(|| serde_json::json!({}))
        } else {
            serde_json::from_str(arguments_json).map_err(|error| {
                CoreError::protocol(format!("invalid Gemini function arguments: {error}"))
            })?
        };
        if !arguments.is_object() {
            return Err(CoreError::protocol(
                "Gemini function arguments were not a JSON object",
            ));
        }
        *step = StreamingStep::Complete(InteractionStep::FunctionCall {
            id: id.clone(),
            name: name.clone(),
            arguments,
        });
    }
    Ok(())
}

fn decode_completed<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    if state.open_step.is_some() {
        return Err(CoreError::protocol(
            "Gemini completed while a step was still active",
        ));
    }
    let status = event
        .pointer("/interaction/status")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CoreError::protocol("Gemini completion omitted interaction status"))?;
    if status == "requires_action" {
        return finish_requires_action(event, state);
    }
    if matches!(status, "incomplete" | "budget_exceeded") {
        return finish_incomplete(event, state);
    }
    if status != "completed" {
        return Err(match status {
            "failed" => CoreError::provider("Gemini interaction failed remotely"),
            "cancelled" => CoreError::provider("Gemini interaction was cancelled remotely"),
            _ => CoreError::protocol(format!("Gemini completion had unexpected status: {status}")),
        });
    }
    push_interaction_usage(event, state)?;
    state.completion = Some((build_continuation(state)?, ProviderFinishReason::Stop));
    Ok(())
}

fn finish_incomplete<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    if state.open_step.is_some() {
        return Err(CoreError::protocol(
            "Gemini became incomplete while a step was still active",
        ));
    }
    push_interaction_usage(event, state)?;
    state.completion = Some((build_continuation(state)?, ProviderFinishReason::Length));
    Ok(())
}

fn push_interaction_usage<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    if let Some(usage) = event
        .pointer("/interaction/usage")
        .or_else(|| event.get("usage"))
    {
        state
            .pending
            .push_back(ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: optional_u64(usage, "total_input_tokens")?,
                output_tokens: optional_u64(usage, "total_output_tokens")?,
                total_tokens: optional_u64(usage, "total_tokens")?,
            }));
    }
    Ok(())
}

fn finish_requires_action<S>(
    event: &serde_json::Value,
    state: &mut DecodeState<S>,
) -> Result<(), CoreError> {
    if state.open_step.is_some() {
        return Err(CoreError::protocol(
            "Gemini required action while a step was still active",
        ));
    }
    if let Some(usage) = event
        .pointer("/interaction/usage")
        .or_else(|| event.get("usage"))
    {
        state
            .pending
            .push_back(ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: optional_u64(usage, "total_input_tokens")?,
                output_tokens: optional_u64(usage, "total_output_tokens")?,
                total_tokens: optional_u64(usage, "total_tokens")?,
            }));
    }
    let calls = state
        .steps
        .values()
        .filter_map(|step| match step {
            StreamingStep::Complete(InteractionStep::FunctionCall {
                id,
                name,
                arguments,
            }) => Some(ToolCall {
                id: id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    if calls.is_empty() {
        return Err(CoreError::protocol(
            "Gemini required action without a function call",
        ));
    }
    let mut call_ids = HashSet::new();
    if calls.iter().any(|call| !call_ids.insert(call.id.as_str())) {
        return Err(CoreError::protocol("Gemini repeated a function call id"));
    }
    let continuation = build_continuation(state)?;
    state.pending.push_back(ProviderEvent::ToolCallsRequested {
        calls,
        continuation: Some(continuation),
    });
    state.terminal = true;
    Ok(())
}

fn build_continuation<S>(state: &DecodeState<S>) -> Result<NewProviderContinuation, CoreError> {
    let mut steps = state.response_prefix.clone();
    for step in state.steps.values() {
        match step {
            StreamingStep::Complete(step) => steps.push(step.clone()),
            StreamingStep::FunctionCall { .. } => {
                return Err(CoreError::protocol(
                    "Gemini continuation contained an incomplete function call",
                ));
            }
        }
    }
    let payload = serde_json::to_string(&ContinuationPayload { steps }).map_err(|error| {
        CoreError::internal(format!("could not serialize Gemini continuation: {error}"))
    })?;
    Ok(NewProviderContinuation {
        schema_version: CONTINUATION_SCHEMA_VERSION,
        payload,
    })
}

fn finish_completed<S>(state: &mut DecodeState<S>) -> Result<(), CoreError> {
    let (continuation, finish_reason) = state
        .completion
        .take()
        .ok_or_else(|| CoreError::protocol("Gemini stream ended before interaction.completed"))?;
    state.pending.push_back(ProviderEvent::Completed {
        finish_reason,
        continuation: Some(continuation),
    });
    state.terminal = true;
    Ok(())
}

fn parse_content_array(
    value: Option<&serde_json::Value>,
    context: &str,
) -> Result<Vec<TextContent>, CoreError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| CoreError::protocol(format!("Gemini {context} was not an array")))?;
    items
        .iter()
        .map(|value| parse_text_content(value, context))
        .collect()
}

fn parse_text_content(value: &serde_json::Value, context: &str) -> Result<TextContent, CoreError> {
    let content_type = required_str(value, "type")?;
    if content_type != "text" {
        return Err(CoreError::provider(format!(
            "Gemini {context} content type {content_type} is not supported in this phase"
        )));
    }
    Ok(TextContent {
        kind: TextContentKind::Text,
        text: required_str(value, "text")?.to_owned(),
    })
}

fn required_str<'a>(value: &'a serde_json::Value, field: &str) -> Result<&'a str, CoreError> {
    value
        .get(field)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CoreError::protocol(format!("Gemini event omitted string field {field}")))
}

fn required_index(value: &serde_json::Value) -> Result<usize, CoreError> {
    let index = value
        .get("index")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| CoreError::protocol("Gemini step event omitted index"))?;
    usize::try_from(index)
        .map_err(|error| CoreError::protocol(format!("invalid step index: {error}")))
}

fn optional_u64(value: &serde_json::Value, field: &str) -> Result<Option<u64>, CoreError> {
    match value.get(field) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| {
            CoreError::protocol(format!("Gemini usage field {field} was not an integer"))
        }),
    }
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use crate::provider::build_http_client;

    use super::*;
    use crate::{
        provider::{CanonicalMessage, ProviderContinuation},
        tool::{ToolCall, ToolDefinition, ToolResult},
    };

    fn text_message(
        source_message_id: Option<&str>,
        role: CanonicalMessageRole,
        text: &str,
    ) -> CanonicalMessage {
        CanonicalMessage {
            name: None,
            source_message_id: source_message_id.map(str::to_owned),
            role,
            parts: vec![CanonicalMessagePart::Text(text.to_owned())],
        }
    }

    #[test]
    fn named_messages_are_rejected_before_serialization() {
        let mut req = request_with(vec![]);
        req.messages[0].name = Some("example_user".into());
        assert_eq!(
            build_request("model", None, req).unwrap_err().code,
            "named_messages_unsupported"
        );
    }

    fn request_with(continuations: Vec<ProviderContinuation>) -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            sampling: None,
            messages: vec![
                text_message(Some("user-1"), CanonicalMessageRole::User, "first"),
                text_message(
                    Some("assistant-1"),
                    CanonicalMessageRole::Assistant,
                    "answer",
                ),
                text_message(None, CanonicalMessageRole::User, "second"),
            ],
            continuations,
            tool_definitions: Vec::new(),
            response_message_id: "assistant-2".to_owned(),
            asset_resolver: None,
            cancellation: None,
        }
    }

    #[test]
    fn system_messages_use_system_instruction_instead_of_user_input() {
        let body = build_request(
            "gemini-3.7-flash",
            None,
            CanonicalGenerationRequest {
                sampling: None,
                messages: vec![
                    text_message(
                        Some("system-1"),
                        CanonicalMessageRole::System,
                        "system rule",
                    ),
                    text_message(None, CanonicalMessageRole::User, "hello"),
                ],
                continuations: Vec::new(),
                tool_definitions: Vec::new(),
                response_message_id: "assistant-1".to_owned(),
                asset_resolver: None,
                cancellation: None,
            },
        )
        .unwrap();
        let json = serde_json::to_value(body.body).unwrap();
        assert_eq!(json["system_instruction"], "system rule");
        assert_eq!(json["input"].as_array().unwrap().len(), 1);
        assert_eq!(json["input"][0]["type"], "user_input");
    }

    #[test]
    fn request_is_stateless_and_round_trips_matching_output_steps() {
        let payload = serde_json::to_string(&ContinuationPayload {
            steps: vec![
                InteractionStep::Thought {
                    signature: Some("sig-1".to_owned()),
                    summary: Vec::new(),
                },
                text_step(false, "answer".to_owned()),
            ],
        })
        .unwrap();
        let body = build_request(
            "gemini-3.7-flash",
            None,
            request_with(vec![ProviderContinuation {
                owner_message_id: "assistant-1".to_owned(),
                provider: "gemini_interactions".to_owned(),
                model: "gemini-3.7-flash".to_owned(),
                schema_version: CONTINUATION_SCHEMA_VERSION,
                payload,
            }]),
        )
        .unwrap();
        let json = serde_json::to_value(body.body).unwrap();
        assert_eq!(json["stream"], true);
        assert_eq!(json["store"], false);
        assert_eq!(json["input"][1]["type"], "thought");
        assert_eq!(json["input"][1]["signature"], "sig-1");
        assert_eq!(json["input"][2]["type"], "model_output");
        assert_eq!(json["input"][3]["type"], "user_input");
    }

    #[tokio::test]
    async fn continue_without_matching_provider_state_preserves_original_on_replay() {
        let mut request = request_with(Vec::new());
        request.response_message_id = "assistant-1".to_owned();
        let prepared = build_request("gemini-3.7-flash", None, request).unwrap();
        let body = concat!(
            "data: {\"index\":0,\"step\":{\"type\":\"model_output\",\"content\":[{\"type\":\"text\",\"text\":\" continued\"}]},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"interaction\":{\"status\":\"completed\"},\"event_type\":\"interaction.completed\"}\n\n",
            "data: [DONE]\n\n"
        );
        let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
        let events = decode_stream(input, prepared.response_prefix)
            .collect::<Vec<_>>()
            .await;
        let continuation = events
            .into_iter()
            .find_map(|event| match event {
                ProviderEvent::Completed { continuation, .. } => continuation,
                _ => None,
            })
            .unwrap();
        let mut next = request_with(vec![ProviderContinuation {
            owner_message_id: "assistant-1".to_owned(),
            provider: "gemini_interactions".to_owned(),
            model: "gemini-3.7-flash".to_owned(),
            schema_version: continuation.schema_version,
            payload: continuation.payload,
        }]);
        next.messages[1].parts = vec![CanonicalMessagePart::Text("answer continued".to_owned())];
        let replay = build_request("gemini-3.7-flash", None, next).unwrap();
        let texts: Vec<_> = replay
            .body
            .input
            .iter()
            .filter_map(|step| match step {
                InteractionStep::ModelOutput { content } => Some(
                    content
                        .iter()
                        .map(|part| part.text.as_str())
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(texts.concat(), "answer continued");
    }

    #[tokio::test]
    async fn fragmented_stream_maps_reasoning_text_usage_and_continuation() {
        let body = concat!(
            "event: interaction.created\n",
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "event: step.start\n",
            "data: {\"index\":0,\"step\":{\"type\":\"thought\"},\"event_type\":\"step.start\"}\n\n",
            "event: step.delta\n",
            "data: {\"index\":0,\"delta\":{\"content\":{\"text\":\"思考🙂\",\"type\":\"text\"},\"type\":\"thought_summary\"},\"event_type\":\"step.delta\"}\n\n",
            "event: step.delta\n",
            "data: {\"index\":0,\"delta\":{\"signature\":\"sig\",\"type\":\"thought_signature\"},\"event_type\":\"step.delta\"}\n\n",
            "event: step.stop\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "event: step.start\n",
            "data: {\"index\":1,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
            "event: step.delta\n",
            "data: {\"index\":1,\"delta\":{\"text\":\"答案\",\"type\":\"text\"},\"event_type\":\"step.delta\"}\n\n",
            "event: step.stop\n",
            "data: {\"index\":1,\"event_type\":\"step.stop\"}\n\n",
            "event: interaction.completed\n",
            "data: {\"interaction\":{\"status\":\"completed\",\"usage\":{\"total_input_tokens\":3,\"total_output_tokens\":4,\"total_tokens\":9}},\"event_type\":\"interaction.completed\"}\n\n",
            "event: done\n",
            "data: [DONE]\n\n"
        )
        .as_bytes();
        let split = body.iter().position(|byte| *byte >= 0x80).unwrap() + 1;
        let chunks = vec![
            body[..7].to_vec(),
            body[7..split].to_vec(),
            body[split..].to_vec(),
        ];
        let input = stream::iter(chunks.into_iter().map(Ok::<_, reqwest::Error>));
        let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
        assert!(matches!(&events[0], ProviderEvent::ReasoningDelta(value) if value == "思考🙂"));
        assert!(matches!(&events[1], ProviderEvent::TextDelta(value) if value == "答案"));
        assert!(matches!(
            &events[2],
            ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: Some(3),
                output_tokens: Some(4),
                total_tokens: Some(9)
            })
        ));
        let ProviderEvent::Completed {
            continuation: Some(continuation),
            ..
        } = &events[3]
        else {
            panic!("missing terminal continuation");
        };
        let stored: ContinuationPayload = serde_json::from_str(&continuation.payload).unwrap();
        assert!(matches!(
            &stored.steps[0],
            InteractionStep::Thought {
                signature: Some(signature),
                ..
            } if signature == "sig"
        ));
    }

    #[tokio::test]
    async fn signature_only_thought_is_not_a_reasoning_delta() {
        let body = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"thought\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"signature\":\"sig\",\"type\":\"thought_signature\"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"interaction\":{\"status\":\"completed\"},\"event_type\":\"interaction.completed\"}\n\n"
        );
        let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
        let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ProviderEvent::Completed { .. }));
    }

    #[tokio::test]
    async fn incomplete_interaction_preserves_partial_output_as_length_completion() {
        let body = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"text\":\"partial answer\",\"type\":\"text\"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"interaction\":{\"status\":\"incomplete\",\"usage\":{\"total_input_tokens\":3,\"total_output_tokens\":7,\"total_tokens\":10}},\"event_type\":\"interaction.completed\"}\n\n",
            "data: [DONE]\n\n"
        );
        let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
        let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
        assert!(matches!(&events[0], ProviderEvent::TextDelta(text) if text == "partial answer"));
        assert!(matches!(events[1], ProviderEvent::UsageUpdated(_)));
        assert!(matches!(
            events[2],
            ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Length,
                continuation: Some(_),
            }
        ));
    }

    #[test]
    fn tool_definition_and_result_replay_use_gemini_function_steps() {
        let call = ToolCall {
            id: "fc-1".to_owned(),
            name: "echo".to_owned(),
            arguments: serde_json::json!({"text": "hello"}),
        };
        let payload = serde_json::to_string(&ContinuationPayload {
            steps: vec![
                InteractionStep::Thought {
                    signature: Some("sig-tool".to_owned()),
                    summary: Vec::new(),
                },
                InteractionStep::FunctionCall {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                },
            ],
        })
        .unwrap();
        let prepared = build_request(
            "gemini-test",
            None,
            CanonicalGenerationRequest {
                sampling: None,
                messages: vec![
                    text_message(None, CanonicalMessageRole::User, "use echo"),
                    CanonicalMessage {
                        name: None,
                        source_message_id: Some("assistant-tool".to_owned()),
                        role: CanonicalMessageRole::Assistant,
                        parts: vec![
                            CanonicalMessagePart::ToolCall(call),
                            CanonicalMessagePart::ToolResult {
                                call_id: "fc-1".to_owned(),
                                name: "echo".to_owned(),
                                result: ToolResult::Success {
                                    output: serde_json::json!({"text": "hello"}),
                                    attachments: Vec::new(),
                                },
                            },
                        ],
                    },
                ],
                continuations: vec![ProviderContinuation {
                    owner_message_id: "assistant-tool".to_owned(),
                    provider: "gemini_interactions".to_owned(),
                    model: "gemini-test".to_owned(),
                    schema_version: CONTINUATION_SCHEMA_VERSION,
                    payload,
                }],
                tool_definitions: vec![ToolDefinition {
                    name: "echo".to_owned(),
                    description: "Echo text".to_owned(),
                    input_schema: serde_json::json!({"type": "object"}),
                }],
                response_message_id: "assistant-tool".to_owned(),
                asset_resolver: None,
                cancellation: None,
            },
        )
        .unwrap();
        assert_eq!(prepared.response_prefix.len(), 3);
        assert!(matches!(
            &prepared.response_prefix[2],
            InteractionStep::FunctionResult { call_id, .. } if call_id == "fc-1"
        ));
        let json = serde_json::to_value(prepared.body).unwrap();
        assert_eq!(json["tools"][0]["type"], "function");
        assert_eq!(json["tools"][0]["name"], "echo");
        assert_eq!(json["input"][1]["type"], "thought");
        assert_eq!(json["input"][1]["signature"], "sig-tool");
        assert_eq!(json["input"][2]["type"], "function_call");
        assert_eq!(json["input"][3]["type"], "function_result");
        assert_eq!(json["input"][3]["call_id"], "fc-1");
    }

    #[test]
    fn replay_does_not_duplicate_a_persisted_function_result() {
        let message = CanonicalMessage {
            name: None,
            source_message_id: Some("assistant-tool".to_owned()),
            role: CanonicalMessageRole::Assistant,
            parts: vec![CanonicalMessagePart::ToolResult {
                call_id: "fc-1".to_owned(),
                name: "echo".to_owned(),
                result: ToolResult::Success {
                    output: serde_json::json!({"text": "hello"}),
                    attachments: Vec::new(),
                },
            }],
        };
        let replayed = replay_assistant(
            &message,
            vec![
                InteractionStep::FunctionCall {
                    id: "fc-1".to_owned(),
                    name: "echo".to_owned(),
                    arguments: serde_json::json!({"text": "hello"}),
                },
                function_result("fc-1", "echo", &serde_json::json!({"text": "hello"})).unwrap(),
            ],
        )
        .unwrap();
        assert_eq!(
            replayed
                .iter()
                .filter(|step| matches!(step, InteractionStep::FunctionResult { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn continuation_from_another_model_is_not_replayed() {
        let body = build_request(
            "gemini-new",
            None,
            request_with(vec![ProviderContinuation {
                owner_message_id: "assistant-1".to_owned(),
                provider: "gemini_interactions".to_owned(),
                model: "gemini-old".to_owned(),
                schema_version: CONTINUATION_SCHEMA_VERSION,
                payload: serde_json::to_string(&ContinuationPayload {
                    steps: vec![InteractionStep::Thought {
                        signature: Some("old-signature".to_owned()),
                        summary: Vec::new(),
                    }],
                })
                .unwrap(),
            }]),
        )
        .unwrap();
        let json = serde_json::to_value(body.body).unwrap();
        assert!(!json.to_string().contains("old-signature"));
        assert_eq!(json["input"][1]["type"], "model_output");
        assert_eq!(json["input"][1]["content"][0]["text"], "answer");
    }

    #[tokio::test]
    async fn function_arguments_are_accumulated_until_requires_action() {
        let body = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"thought\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"signature\":\"sig-fc\",\"type\":\"thought_signature\"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"index\":1,\"step\":{\"id\":\"fc-1\",\"name\":\"echo\",\"type\":\"function_call\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":1,\"delta\":{\"arguments\":\"{\\\"text\\\":\",\"type\":\"arguments_delta\"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":1,\"delta\":{\"arguments\":\"\\\"hello\\\"}\",\"type\":\"arguments_delta\"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":1,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"interaction\":{\"status\":\"requires_action\",\"usage\":{\"total_input_tokens\":2,\"total_output_tokens\":1,\"total_tokens\":3}},\"event_type\":\"interaction.requires_action\"}\n\n"
        );
        let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
        let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
        assert!(matches!(events[0], ProviderEvent::UsageUpdated(_)));
        let ProviderEvent::ToolCallsRequested {
            calls,
            continuation: Some(continuation),
        } = &events[1]
        else {
            panic!("missing Gemini tool request");
        };
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "echo");
        assert_eq!(calls[0].arguments, serde_json::json!({"text": "hello"}));
        let stored: ContinuationPayload = serde_json::from_str(&continuation.payload).unwrap();
        assert!(matches!(
            &stored.steps[0],
            InteractionStep::Thought {
                signature: Some(signature),
                ..
            } if signature == "sig-fc"
        ));
        assert!(matches!(
            stored.steps[1],
            InteractionStep::FunctionCall { .. }
        ));
    }

    #[tokio::test]
    async fn whitespace_only_argument_delta_uses_initial_empty_object() {
        let body = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"function_call\",\"id\":\"call\",\"name\":\"clock\",\"arguments\":{}},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"type\":\"arguments_delta\",\"arguments\":\"  \"},\"event_type\":\"step.delta\"}\n\n",
            "data: {\"index\":0,\"event_type\":\"step.stop\"}\n\n",
            "data: {\"interaction\":{\"status\":\"requires_action\"},\"event_type\":\"interaction.requires_action\"}\n\n",
        );
        let events: Vec<_> = decode_stream(
            stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes())]),
            Vec::new(),
        )
        .collect()
        .await;
        assert!(events.iter().any(|event| matches!(event, ProviderEvent::ToolCallsRequested { calls, .. } if calls[0].arguments == serde_json::json!({}))));
    }

    #[tokio::test]
    async fn duplicate_function_call_ids_are_rejected() {
        let mut body = String::new();
        for index in 0..2 {
            let start = serde_json::json!({
                "event_type": "step.start", "index": index,
                "step": {"type": "function_call", "id": "duplicate", "name": "echo", "arguments": {}}
            });
            let stop = serde_json::json!({"event_type": "step.stop", "index": index});
            body.push_str(&format!("data: {start}\n\ndata: {stop}\n\n"));
        }
        body.push_str("data: {\"event_type\":\"interaction.requires_action\",\"interaction\":{\"status\":\"requires_action\"}}\n\n");
        let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.into_bytes())]);
        let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
        assert!(matches!(events.last(), Some(ProviderEvent::Failed(_))));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProviderEvent::ToolCallsRequested { .. }))
        );
    }

    #[tokio::test]
    async fn malformed_and_unfulfillable_requires_action_fail() {
        for body in [
            "data: {broken}\n\n",
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"status\":\"requires_action\",\"event_type\":\"interaction.status_update\"}\n\n",
            "data: {\"status\":\"failed\",\"event_type\":\"interaction.status_update\"}\n\n",
            "data: {\"status\":\"cancelled\",\"event_type\":\"interaction.status_update\"}\n\n",
        ] {
            let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
            let events = decode_stream(input, Vec::new()).collect::<Vec<_>>().await;
            assert!(matches!(events.last(), Some(ProviderEvent::Failed(_))));
        }
    }

    #[tokio::test]
    #[ignore = "requires an explicitly configured external Gemini Interactions endpoint"]
    async fn live_interactions_stream() {
        let base_url = std::env::var("KEVERA_GEMINI_TEST_BASE_URL").unwrap();
        let api_key = std::env::var("KEVERA_GEMINI_TEST_API_KEY").unwrap();
        let model = std::env::var("KEVERA_GEMINI_TEST_MODEL").unwrap();
        let provider = GeminiInteractionsProvider::new_with_base_url(
            GeminiInteractionsConfig {
                api_key,
                model,
                reasoning_effort: None,
                allow_insecure_http: true,
            },
            &base_url,
            build_http_client().unwrap(),
        )
        .unwrap();
        let mut stream = provider
            .generate(CanonicalGenerationRequest {
                sampling: None,
                messages: vec![text_message(
                    None,
                    CanonicalMessageRole::User,
                    "Alice is not in the red house. Bob is not in the green house. Carol is neither red nor green. They occupy red, green, and blue houses. Explain the assignment briefly.",
                )],
                continuations: Vec::new(),
                tool_definitions: Vec::new(),
                response_message_id: "live-assistant".to_owned(),
                asset_resolver: None,
                cancellation: None,
            })
            .await
            .unwrap();
        let mut text = String::new();
        let mut completed = false;
        while let Some(event) = stream.next().await {
            match event {
                ProviderEvent::TextDelta(delta) => text.push_str(&delta),
                ProviderEvent::ReasoningDelta(_) => {}
                ProviderEvent::Completed { .. } => completed = true,
                ProviderEvent::Failed(error) => panic!("live Gemini request failed: {error:?}"),
                ProviderEvent::UsageUpdated(_) => {}
                ProviderEvent::ToolCallsRequested { .. } => {
                    panic!("live text fixture unexpectedly requested a tool")
                }
            }
        }
        assert!(!text.is_empty());
        assert!(completed);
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
    fn gemini_vision_maps_image_step_with_base64() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("test.jpg");
        let jpeg_bytes = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46]; // JPEG magic
        std::fs::write(&file_path, jpeg_bytes).unwrap();

        let asset = crate::asset::Asset {
            id: "gemini-asset-1".to_owned(),
            mime_type: "image/jpeg".to_owned(),
            byte_size: jpeg_bytes.len() as u64,
            width: 200,
            height: 200,
            sha256: "dummy".to_owned(),
            relative_path: "assets/test.jpg".to_owned(),
            original_file_name: None,
            created_at_ms: 0,
            origin: crate::asset::AssetOrigin::Upload,
        };
        let resolver = std::sync::Arc::new(TestAssetResolver {
            asset,
            path: file_path,
        });

        let req = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: Some("user-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![
                    CanonicalMessagePart::Text("Look at image:".to_owned()),
                    CanonicalMessagePart::Image {
                        asset_id: "gemini-asset-1".to_owned(),
                        mime_type: "image/jpeg".to_owned(),
                        width: Some(200),
                        height: Some(200),
                    },
                ],
            }],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "resp-1".to_owned(),
            asset_resolver: Some(resolver),
            cancellation: None,
        };

        let prepared = build_request("gemini-2.5-flash", None, req).unwrap();
        let json = serde_json::to_value(prepared.body).unwrap();
        assert_eq!(json["input"].as_array().unwrap().len(), 1);

        let user_step = &json["input"][0];
        assert_eq!(user_step["type"], "user_input");
        let content = user_step["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);

        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[0]["text"], "Look at image:");

        assert_eq!(content[1]["type"], "image");
        assert_eq!(content[1]["mime_type"], "image/jpeg");
        let base64_str = content[1]["data"].as_str().unwrap();
        use base64::prelude::{BASE64_STANDARD, Engine};
        let decoded = BASE64_STANDARD.decode(base64_str).unwrap();
        assert_eq!(decoded, jpeg_bytes);
    }

    #[test]
    fn gemini_size_estimator_and_guard_tests() {
        assert_eq!(base64_encoded_len(0), 0);
        assert_eq!(base64_encoded_len(1), 4);
        assert_eq!(base64_encoded_len(2), 4);
        assert_eq!(base64_encoded_len(3), 4);
        assert_eq!(base64_encoded_len(4), 8);
        assert_eq!(base64_encoded_len(15 * 1024 * 1024), 20971520);

        // Pre-flight check rejection: asset metadata says 16 MiB raw (> 20 MB base64)
        let asset = crate::asset::Asset {
            id: "big-asset".to_owned(),
            mime_type: "image/jpeg".to_owned(),
            byte_size: 16 * 1024 * 1024,
            width: 4000,
            height: 4000,
            sha256: "dummy".to_owned(),
            relative_path: "assets/big.jpg".to_owned(),
            original_file_name: None,
            created_at_ms: 0,
            origin: crate::asset::AssetOrigin::Upload,
        };
        let resolver = std::sync::Arc::new(TestAssetResolver {
            asset,
            path: std::path::PathBuf::from("/nonexistent"),
        });

        let req = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: Some("user-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![CanonicalMessagePart::Image {
                    asset_id: "big-asset".to_owned(),
                    mime_type: "image/jpeg".to_owned(),
                    width: Some(4000),
                    height: Some(4000),
                }],
            }],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "resp-1".to_owned(),
            asset_resolver: Some(resolver),
            cancellation: None,
        };

        let err = build_request("gemini-2.5-flash", None, req).unwrap_err();
        assert_eq!(err.code, "provider_failed");
        assert!(err.debug_context.contains("exceeds limit"));
    }

    #[test]
    fn gemini_gif_format_is_explicitly_rejected() {
        let req = CanonicalGenerationRequest {
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: Some("user-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![CanonicalMessagePart::Image {
                    asset_id: "gif-asset".to_owned(),
                    mime_type: "image/gif".to_owned(),
                    width: None,
                    height: None,
                }],
            }],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "resp-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };
        let err = build_request("gemini-2.5-flash", None, req).unwrap_err();
        assert!(err.debug_context.contains("GIF format is not supported"));
    }

    #[test]
    fn thinking_level_wire_serialization() {
        let make_req = || CanonicalGenerationRequest {
            sampling: None,
            messages: vec![text_message(None, CanonicalMessageRole::User, "hi")],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "resp-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };

        // gemini-3-flash + High -> "high"
        let req1 =
            build_request("gemini-3.0-flash", Some(ReasoningEffort::High), make_req()).unwrap();
        let json1 = serde_json::to_value(req1.body).unwrap();
        assert_eq!(
            json1["generation_config"]["thinking_level"].as_str(),
            Some("high")
        );
        assert_eq!(
            json1["generation_config"]["thinking_summaries"].as_str(),
            Some("auto")
        );

        // gemini-3-flash + Off -> "minimal"
        let req2 =
            build_request("gemini-3.0-flash", Some(ReasoningEffort::Off), make_req()).unwrap();
        let json2 = serde_json::to_value(req2.body).unwrap();
        assert_eq!(
            json2["generation_config"]["thinking_level"].as_str(),
            Some("minimal")
        );

        // gemini-3-flash-lite + High -> clamped to "low"
        let req3 = build_request(
            "gemini-3-flash-lite",
            Some(ReasoningEffort::High),
            make_req(),
        )
        .unwrap();
        let json3 = serde_json::to_value(req3.body).unwrap();
        assert_eq!(
            json3["generation_config"]["thinking_level"].as_str(),
            Some("low")
        );

        // None -> thinking_level omitted
        let req4 = build_request("gemini-3.0-flash", None, make_req()).unwrap();
        let json4 = serde_json::to_value(req4.body).unwrap();
        assert!(json4["generation_config"].get("thinking_level").is_none());

        // gemini-2.0-flash (unsupported) -> thinking_level omitted
        let req5 =
            build_request("gemini-2.0-flash", Some(ReasoningEffort::High), make_req()).unwrap();
        let json5 = serde_json::to_value(req5.body).unwrap();
        assert!(json5["generation_config"].get("thinking_level").is_none());
    }

    #[test]
    fn custom_base_url_and_insecure_http_validation() {
        let config_insecure_blocked = GeminiInteractionsConfig {
            api_key: "key".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            reasoning_effort: None,
            allow_insecure_http: false,
        };
        let err = GeminiInteractionsProvider::new_with_base_url(
            config_insecure_blocked,
            "http://192.168.1.100:8080",
            build_http_client().unwrap(),
        )
        .unwrap_err();
        assert!(err.debug_context.contains("uses unencrypted HTTP"));

        let config_insecure_allowed = GeminiInteractionsConfig {
            api_key: "key".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            reasoning_effort: None,
            allow_insecure_http: true,
        };
        let p = GeminiInteractionsProvider::new_with_base_url(
            config_insecure_allowed,
            "http://192.168.1.100:8080",
            build_http_client().unwrap(),
        )
        .unwrap();
        assert_eq!(
            p.endpoint.as_str(),
            "http://192.168.1.100:8080/v1beta/interactions"
        );
    }
}
