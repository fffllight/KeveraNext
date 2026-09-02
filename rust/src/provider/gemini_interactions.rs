use std::collections::{BTreeMap, HashMap, VecDeque};

use futures_util::{StreamExt, stream};
use reqwest::{Client, Url, header};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

use super::{
    CanonicalGenerationRequest, CanonicalMessageRole, NewProviderContinuation, Provider,
    ProviderEvent, ProviderFinishReason, ProviderFuture, ProviderStream, TokenUsage,
    http::{build_http_client, decode_http_error},
    sse::SseDecoder,
};

const OFFICIAL_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const CONTINUATION_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug)]
pub(crate) struct GeminiInteractionsConfig {
    pub api_key: String,
    pub model: String,
}

pub(crate) struct GeminiInteractionsProvider {
    client: Client,
    endpoint: Url,
    api_key: String,
    model: String,
}

impl GeminiInteractionsProvider {
    pub(crate) fn new(config: GeminiInteractionsConfig) -> Result<Self, CoreError> {
        Self::new_with_base_url(config, OFFICIAL_BASE_URL)
    }

    pub(crate) fn new_with_base_url(
        config: GeminiInteractionsConfig,
        base_url: &str,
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
        let endpoint = Url::parse(&format!("{base_url}/v1beta/interactions")).map_err(|error| {
            CoreError::invalid_input(format!("Could not build Gemini endpoint: {error}"))
        })?;
        Ok(Self {
            client: build_http_client()?,
            endpoint,
            api_key: api_key.to_owned(),
            model: model.to_owned(),
        })
    }
}

impl Provider for GeminiInteractionsProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        let client = self.client.clone();
        let endpoint = self.endpoint.clone();
        let api_key = self.api_key.clone();
        let body = match build_request(&self.model, request) {
            Ok(body) => body,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            let endpoint_host = endpoint.host_str().unwrap_or("unknown").to_owned();
            let response = client
                .post(endpoint)
                .header("x-goog-api-key", api_key)
                .header(header::ACCEPT, "text/event-stream")
                .json(&body)
                .send()
                .await
                .map_err(|error| CoreError::network(format!("request failed: {error}")))?;
            let status = response.status();
            tracing::debug!(provider = "gemini_interactions", %endpoint_host, %status, "provider response");
            if !status.is_success() {
                return Err(decode_http_error(response).await);
            }
            Ok(decode_stream(response.bytes_stream()) as ProviderStream)
        })
    }
}

#[derive(Serialize)]
struct InteractionRequest {
    model: String,
    input: Vec<InteractionStep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<String>,
    stream: bool,
    store: bool,
    generation_config: GenerationConfig,
}

#[derive(Serialize)]
struct GenerationConfig {
    thinking_summaries: &'static str,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum InteractionStep {
    UserInput {
        content: Vec<TextContent>,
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
    request: CanonicalGenerationRequest,
) -> Result<InteractionRequest, CoreError> {
    let continuations = request
        .continuations
        .into_iter()
        .filter(|continuation| continuation.provider == "gemini_interactions")
        .map(|continuation| (continuation.owner_message_id.clone(), continuation))
        .collect::<HashMap<_, _>>();
    let mut input = Vec::new();
    let mut system_parts = Vec::new();
    for message in request.messages {
        match message.role {
            CanonicalMessageRole::System => system_parts.push(message.content),
            CanonicalMessageRole::User => input.push(text_step(true, message.content)),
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
                if let Some(continuation) = continued {
                    input.extend(continuation.steps);
                } else {
                    input.push(text_step(false, message.content));
                }
            }
        }
    }
    Ok(InteractionRequest {
        model: model.to_owned(),
        input,
        system_instruction: (!system_parts.is_empty()).then(|| system_parts.join("\n\n")),
        stream: true,
        store: false,
        generation_config: GenerationConfig {
            thinking_summaries: "auto",
        },
    })
}

fn text_step(user: bool, text: String) -> InteractionStep {
    let content = vec![TextContent {
        kind: TextContentKind::Text,
        text,
    }];
    if user {
        InteractionStep::UserInput { content }
    } else {
        InteractionStep::ModelOutput { content }
    }
}

struct DecodeState<S> {
    body: S,
    sse: SseDecoder,
    pending: VecDeque<ProviderEvent>,
    steps: BTreeMap<usize, InteractionStep>,
    open_step: Option<usize>,
    completion: Option<NewProviderContinuation>,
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
        "interaction.status_update" => decode_status_update(&event),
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

fn decode_status_update(event: &serde_json::Value) -> Result<(), CoreError> {
    match required_str(event, "status")? {
        "in_progress" => Ok(()),
        "requires_action" => Err(CoreError::provider(
            "Gemini requested tool action, which is not supported yet",
        )),
        "failed" => Err(CoreError::provider("Gemini interaction failed remotely")),
        "cancelled" => Err(CoreError::provider(
            "Gemini interaction was cancelled remotely",
        )),
        "incomplete" => Err(CoreError::protocol("Gemini interaction was incomplete")),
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
            InteractionStep::Thought { signature, summary }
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
            InteractionStep::ModelOutput { content }
        }
        "function_call"
        | "google_search_call"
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
        (InteractionStep::ModelOutput { content }, "text") => {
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
        (InteractionStep::Thought { summary, .. }, "thought_summary") => {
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
        (InteractionStep::Thought { signature, .. }, "thought_signature") => {
            let value = required_str(delta, "signature")?;
            if value.is_empty() {
                return Err(CoreError::protocol(
                    "Gemini emitted an empty thought signature delta",
                ));
            }
            *signature = Some(value.to_owned());
            Ok(())
        }
        (_, "function_call" | "google_search_call" | "google_search_result") => Err(
            CoreError::provider("Gemini requested tools, which are not supported yet"),
        ),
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
    validate_interaction_status(event, "completed")?;
    if let Some(usage) = event.pointer("/interaction/usage") {
        state
            .pending
            .push_back(ProviderEvent::UsageUpdated(TokenUsage {
                input_tokens: optional_u64(usage, "total_input_tokens")?,
                output_tokens: optional_u64(usage, "total_output_tokens")?,
                total_tokens: optional_u64(usage, "total_tokens")?,
            }));
    }
    let payload = serde_json::to_string(&ContinuationPayload {
        steps: std::mem::take(&mut state.steps).into_values().collect(),
    })
    .map_err(|error| {
        CoreError::internal(format!("could not serialize Gemini continuation: {error}"))
    })?;
    state.completion = Some(NewProviderContinuation {
        schema_version: CONTINUATION_SCHEMA_VERSION,
        payload,
    });
    Ok(())
}

fn finish_completed<S>(state: &mut DecodeState<S>) -> Result<(), CoreError> {
    let continuation = state
        .completion
        .take()
        .ok_or_else(|| CoreError::protocol("Gemini stream ended before interaction.completed"))?;
    state.pending.push_back(ProviderEvent::Completed {
        finish_reason: ProviderFinishReason::Stop,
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

    use super::*;
    use crate::provider::{CanonicalMessage, ProviderContinuation};

    fn request_with(continuations: Vec<ProviderContinuation>) -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            messages: vec![
                CanonicalMessage {
                    source_message_id: Some("user-1".to_owned()),
                    role: CanonicalMessageRole::User,
                    content: "first".to_owned(),
                },
                CanonicalMessage {
                    source_message_id: Some("assistant-1".to_owned()),
                    role: CanonicalMessageRole::Assistant,
                    content: "answer".to_owned(),
                },
                CanonicalMessage {
                    source_message_id: None,
                    role: CanonicalMessageRole::User,
                    content: "second".to_owned(),
                },
            ],
            continuations,
        }
    }

    #[test]
    fn system_messages_use_system_instruction_instead_of_user_input() {
        let body = build_request(
            "gemini-3.7-flash",
            CanonicalGenerationRequest {
                messages: vec![
                    CanonicalMessage {
                        source_message_id: Some("system-1".to_owned()),
                        role: CanonicalMessageRole::System,
                        content: "system rule".to_owned(),
                    },
                    CanonicalMessage {
                        source_message_id: None,
                        role: CanonicalMessageRole::User,
                        content: "hello".to_owned(),
                    },
                ],
                continuations: Vec::new(),
            },
        )
        .unwrap();
        let json = serde_json::to_value(body).unwrap();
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
            request_with(vec![ProviderContinuation {
                owner_message_id: "assistant-1".to_owned(),
                provider: "gemini_interactions".to_owned(),
                model: "older-model".to_owned(),
                schema_version: CONTINUATION_SCHEMA_VERSION,
                payload,
            }]),
        )
        .unwrap();
        let json = serde_json::to_value(body).unwrap();
        assert_eq!(json["stream"], true);
        assert_eq!(json["store"], false);
        assert_eq!(json["input"][1]["type"], "thought");
        assert_eq!(json["input"][1]["signature"], "sig-1");
        assert_eq!(json["input"][2]["type"], "model_output");
        assert_eq!(json["input"][3]["type"], "user_input");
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
        let events = decode_stream(input).collect::<Vec<_>>().await;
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
        let events = decode_stream(input).collect::<Vec<_>>().await;
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], ProviderEvent::Completed { .. }));
    }

    #[tokio::test]
    async fn malformed_incomplete_and_requires_action_fail() {
        for body in [
            "data: {broken}\n\n",
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"status\":\"incomplete\",\"event_type\":\"interaction.status_update\"}\n\n",
            "data: {\"status\":\"requires_action\",\"event_type\":\"interaction.status_update\"}\n\n",
            "data: {\"status\":\"failed\",\"event_type\":\"interaction.status_update\"}\n\n",
            "data: {\"status\":\"cancelled\",\"event_type\":\"interaction.status_update\"}\n\n",
        ] {
            let input = stream::iter(vec![Ok::<_, reqwest::Error>(body.as_bytes().to_vec())]);
            let events = decode_stream(input).collect::<Vec<_>>().await;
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
            GeminiInteractionsConfig { api_key, model },
            &base_url,
        )
        .unwrap();
        let mut stream = provider
            .generate(CanonicalGenerationRequest {
                messages: vec![CanonicalMessage {
                    source_message_id: None,
                    role: CanonicalMessageRole::User,
                    content: "Alice is not in the red house. Bob is not in the green house. Carol is neither red nor green. They occupy red, green, and blue houses. Explain the assignment briefly."
                        .to_owned(),
                }],
                continuations: Vec::new(),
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
            }
        }
        assert!(!text.is_empty());
        assert!(completed);
    }
}
