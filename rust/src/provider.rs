mod gemini_interactions;
mod http;
mod openai_compatible;
mod sse;

use std::{future::Future, pin::Pin, time::Duration};

use futures_util::{Stream, stream};

use crate::error::CoreError;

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
    pub content: String,
}

pub(crate) struct CanonicalGenerationRequest {
    pub messages: Vec<CanonicalMessage>,
    pub continuations: Vec<ProviderContinuation>,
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
            .last()
            .map(|message| message.content.as_str())
            .unwrap_or_default();
        #[cfg(test)]
        if user_text == "/eof" {
            return Box::pin(async { Ok(Box::pin(stream::empty()) as ProviderStream) });
        }
        if user_text.trim_start().starts_with("/fail") {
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
