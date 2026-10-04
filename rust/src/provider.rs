pub(crate) mod catalog;
pub(crate) mod effort;
mod gemini_interactions;
mod http;
mod native;
mod openai_compatible;
pub(crate) mod openai_responses;
pub(crate) mod request_options;
mod sse;

#[cfg(test)]
use std::time::Duration;
use std::{future::Future, pin::Pin};

use futures_util::Stream;
#[cfg(test)]
use futures_util::stream;

use crate::{
    error::CoreError,
    tool::{ToolCall, ToolDefinition, ToolResult},
};

pub(crate) use effort::ReasoningEffort;
pub(crate) use gemini_interactions::{
    GeminiInteractionsConfig, GeminiInteractionsProvider, OFFICIAL_BASE_URL as GEMINI_BASE_URL,
};
pub(crate) use http::build_http_client;
pub(crate) use openai_compatible::{OpenAiCompatibleConfig, OpenAiCompatibleProvider};
pub(crate) use openai_responses::OpenAiResponsesProvider;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalMessageRole {
    System,
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalMessage {
    pub name: Option<String>,
    pub source_message_id: Option<String>,
    pub role: CanonicalMessageRole,
    pub parts: Vec<CanonicalMessagePart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalMessagePart {
    Text(String),
    /// Native reasoning streamed earlier in the current tool loop. Context
    /// projection never emits it; adapters whose vendors require it echoed
    /// back on tool-call turns decide whether to send it.
    Reasoning(String),
    Image {
        asset_id: String,
        mime_type: String,
        width: Option<u32>,
        height: Option<u32>,
    },
    ToolCall(ToolCall),
    ToolResult {
        call_id: String,
        name: String,
        result: ToolResult,
    },
}

pub(crate) trait AssetResolver: Send + Sync {
    fn resolve_asset(
        &self,
        asset_id: &str,
    ) -> Result<(crate::asset::Asset, std::path::PathBuf), CoreError>;
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct SamplingParameters {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub frequency_penalty: Option<f64>,
    pub presence_penalty: Option<f64>,
    pub max_output_tokens: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct CanonicalGenerationRequest {
    pub sampling: Option<SamplingParameters>,
    pub messages: Vec<CanonicalMessage>,
    pub continuations: Vec<ProviderContinuation>,
    pub tool_definitions: Vec<ToolDefinition>,
    pub response_message_id: String,
    pub asset_resolver: Option<std::sync::Arc<dyn AssetResolver>>,
    pub cancellation: Option<tokio_util::sync::CancellationToken>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProviderContinuation {
    pub owner_message_id: String,
    pub provider: String,
    pub model: String,
    pub schema_version: u32,
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewProviderContinuation {
    pub schema_version: u32,
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TokenUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderFinishReason {
    Stop,
    Length,
}

pub(crate) enum ProviderEvent {
    TextDelta(String),
    ReasoningDelta(String),
    /// Cumulative usage for this provider request, not a delta or a session total.
    UsageUpdated(TokenUsage),
    ToolCallsRequested {
        calls: Vec<ToolCall>,
        continuation: Option<NewProviderContinuation>,
    },
    Completed {
        finish_reason: ProviderFinishReason,
        continuation: Option<NewProviderContinuation>,
    },
    Failed(CoreError),
}

pub(crate) type ProviderStream = Pin<Box<dyn Stream<Item = ProviderEvent> + Send>>;
pub(crate) type ProviderFuture =
    Pin<Box<dyn Future<Output = Result<ProviderStream, CoreError>> + Send>>;

pub(crate) trait Provider: Send + Sync {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture;
}

pub(crate) struct UnconfiguredProvider;

impl Provider for UnconfiguredProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        Box::pin(async {
            Err(CoreError::invalid_input(
                "Select and configure a provider before sending a message.",
            ))
        })
    }
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct MockProvider {}

#[cfg(test)]
impl Provider for MockProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        let mut events = Vec::new();
        let user_text = request
            .messages
            .iter()
            .rev()
            .find(|message| message.role == CanonicalMessageRole::User)
            .and_then(|message| {
                message.parts.iter().find_map(|part| match part {
                    CanonicalMessagePart::Text(text) => Some(text.as_str()),
                    CanonicalMessagePart::Reasoning(_)
                    | CanonicalMessagePart::Image { .. }
                    | CanonicalMessagePart::ToolCall(_)
                    | CanonicalMessagePart::ToolResult { .. } => None,
                })
            })
            .unwrap_or_default();
        let image_count = request
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter(|part| matches!(part, CanonicalMessagePart::Image { .. }))
            .count();
        let tool_result = request
            .messages
            .iter()
            .find(|message| {
                message.source_message_id.as_deref() == Some(request.response_message_id.as_str())
            })
            .and_then(|message| {
                message.parts.iter().rev().find_map(|part| match part {
                    CanonicalMessagePart::ToolResult { result, .. } => Some(result.clone()),
                    CanonicalMessagePart::Text(_)
                    | CanonicalMessagePart::Reasoning(_)
                    | CanonicalMessagePart::Image { .. }
                    | CanonicalMessagePart::ToolCall(_) => None,
                })
            });
        #[cfg(test)]
        if user_text == "/eof" {
            return Box::pin(async { Ok(Box::pin(stream::empty()) as ProviderStream) });
        }
        #[cfg(test)]
        if user_text == "/partial-eof" {
            return Box::pin(async {
                Ok(Box::pin(stream::iter([ProviderEvent::TextDelta(
                    "partial".to_owned(),
                )])) as ProviderStream)
            });
        }
        if let Some(result) = tool_result {
            let text = match result {
                ToolResult::Success { output, .. } => output
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("completed")
                    .to_owned(),
                ToolResult::Failure { error } => error.message,
            };
            events.push(ProviderEvent::TextDelta(format!(
                "Mock tool response: {text}"
            )));
            events.push(ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Stop,
                continuation: None,
            });
        } else if user_text.trim_start().starts_with("/tool") {
            let command = user_text.trim_start_matches("/tool").trim();
            let (text, delay_ms, fail) = if command == "delay" {
                ("delayed".to_owned(), Some(5_000_u64), false)
            } else if command == "fail" {
                ("failure".to_owned(), None, true)
            } else {
                (
                    command
                        .strip_prefix("echo")
                        .unwrap_or(command)
                        .trim()
                        .to_owned(),
                    None,
                    false,
                )
            };
            let mut arguments = serde_json::json!({ "text": text });
            if let Some(delay_ms) = delay_ms {
                arguments["delay_ms"] = serde_json::json!(delay_ms);
            }
            if fail {
                arguments["fail"] = serde_json::json!(true);
            }
            events.push(ProviderEvent::ToolCallsRequested {
                calls: vec![ToolCall {
                    id: "mock-echo-1".to_owned(),
                    name: "echo".to_owned(),
                    arguments,
                }],
                continuation: None,
            });
        } else if user_text.trim_start().starts_with("/fail") {
            events.push(ProviderEvent::Failed(CoreError::provider(
                "mock provider failure requested by test input",
            )));
        } else {
            let is_delay = user_text.trim_start().starts_with("/delay");
            let response_input = if is_delay {
                user_text
                    .trim_start()
                    .strip_prefix("/delay")
                    .map(str::trim)
                    .unwrap_or(user_text)
            } else {
                user_text
                    .strip_prefix("/reason")
                    .map(str::trim)
                    .unwrap_or(user_text)
            };
            if user_text.starts_with("/reason") || is_delay {
                events.push(ProviderEvent::ReasoningDelta(
                    "Mock native reasoning. ".to_owned(),
                ));
            }
            let response = if is_delay {
                "Mock slow response for verifying foreground service background continuation and cancelation lifecycle across Android 17."
                    .to_owned()
            } else if image_count > 0 {
                let noun = if image_count == 1 { "image" } else { "images" };
                if response_input.is_empty() {
                    format!("Mock received {image_count} {noun}")
                } else {
                    format!("Mock received {image_count} {noun}: {response_input}")
                }
            } else {
                format!("Mock response: {response_input}")
            };
            for delta in response.split_inclusive(' ') {
                events.push(ProviderEvent::TextDelta(delta.to_owned()));
            }
            events.push(ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Stop,
                continuation: None,
            });
        }

        let delay_ms = if user_text.trim_start().starts_with("/delay") {
            600
        } else {
            18
        };

        Box::pin(async move {
            Ok(Box::pin(stream::unfold(
                events.into_iter(),
                move |mut events| async move {
                    let event = events.next()?;
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    Some((event, events))
                },
            )) as ProviderStream)
        })
    }
}

#[cfg(test)]
mod unconfigured_tests {
    use super::*;

    #[tokio::test]
    async fn unconfigured_provider_rejects_generation() {
        let result = UnconfiguredProvider
            .generate(CanonicalGenerationRequest {
                sampling: None,
                messages: vec![],
                continuations: vec![],
                tool_definitions: vec![],
                response_message_id: String::new(),
                asset_resolver: None,
                cancellation: None,
            })
            .await;
        assert!(
            matches!(result, Err(error) if error.kind == crate::error::CoreErrorKind::InvalidInput)
        );
    }
}
