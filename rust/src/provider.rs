mod gemini_interactions;
mod http;
mod openai_compatible;
mod sse;

use std::{future::Future, pin::Pin, time::Duration};

use futures_util::{Stream, stream};

use crate::{
    error::CoreError,
    tool::{ToolCall, ToolDefinition, ToolResult},
};

pub(crate) use gemini_interactions::{GeminiInteractionsConfig, GeminiInteractionsProvider};
pub(crate) use openai_compatible::{OpenAiCompatibleConfig, OpenAiCompatibleProvider};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalMessageRole {
    System,
    User,
    Assistant,
}

impl CanonicalMessageRole {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalMessage {
    pub source_message_id: Option<String>,
    pub role: CanonicalMessageRole,
    pub parts: Vec<CanonicalMessagePart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalMessagePart {
    Text(String),
    ToolCall(ToolCall),
    ToolResult {
        call_id: String,
        name: String,
        result: ToolResult,
    },
}

#[derive(Clone)]
pub(crate) struct CanonicalGenerationRequest {
    pub messages: Vec<CanonicalMessage>,
    pub continuations: Vec<ProviderContinuation>,
    pub tool_definitions: Vec<ToolDefinition>,
    pub response_message_id: String,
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

#[derive(Default)]
pub(crate) struct MockProvider {}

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
                    CanonicalMessagePart::ToolCall(_) | CanonicalMessagePart::ToolResult { .. } => {
                        None
                    }
                })
            })
            .unwrap_or_default();
        let tool_result = request
            .messages
            .iter()
            .find(|message| {
                message.source_message_id.as_deref() == Some(request.response_message_id.as_str())
            })
            .and_then(|message| {
                message.parts.iter().rev().find_map(|part| match part {
                    CanonicalMessagePart::ToolResult { result, .. } => Some(result.clone()),
                    CanonicalMessagePart::Text(_) | CanonicalMessagePart::ToolCall(_) => None,
                })
            });
        #[cfg(test)]
        if user_text == "/eof" {
            return Box::pin(async { Ok(Box::pin(stream::empty()) as ProviderStream) });
        }
        if let Some(result) = tool_result {
            let text = match result {
                ToolResult::Success { output } => output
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
            let response_input = user_text
                .strip_prefix("/reason")
                .map(str::trim)
                .unwrap_or(user_text);
            if user_text.starts_with("/reason") {
                events.push(ProviderEvent::ReasoningDelta(
                    "Mock native reasoning. ".to_owned(),
                ));
            }
            let response = format!("Mock response: {response_input}");
            for delta in response.split_inclusive(' ') {
                events.push(ProviderEvent::TextDelta(delta.to_owned()));
            }
            events.push(ProviderEvent::Completed {
                finish_reason: ProviderFinishReason::Stop,
                continuation: None,
            });
        }

        Box::pin(async move {
            Ok(Box::pin(stream::unfold(
                events.into_iter(),
                |mut events| async move {
                    let event = events.next()?;
                    tokio::time::sleep(Duration::from_millis(18)).await;
                    Some((event, events))
                },
            )) as ProviderStream)
        })
    }
}
