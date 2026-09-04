pub(crate) mod effort;
mod gemini_interactions;
mod http;
mod openai_compatible;
pub(crate) mod openai_responses;
mod sse;

use std::{future::Future, pin::Pin, time::Duration};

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
    pub source_message_id: Option<String>,
    pub role: CanonicalMessageRole,
    pub parts: Vec<CanonicalMessagePart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalMessagePart {
    Text(String),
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

#[derive(Clone)]
pub(crate) struct CanonicalGenerationRequest {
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
                    CanonicalMessagePart::Image { .. }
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

pub(crate) async fn test_connection(
    kind: &str,
    base_url: &str,
    model: &str,
    allow_insecure_http: bool,
    api_key: Option<&str>,
    use_responses_api: bool,
) -> (bool, i64, String) {
    let key = api_key.unwrap_or_default().trim();
    let start = std::time::Instant::now();

    let timeout_duration = Duration::from_secs(15);
    let run = tokio::time::timeout(timeout_duration, async {
        match kind {
            "openai_compatible" => {
                let client = http::build_http_client()?;
                let base_url = base_url.trim().trim_end_matches('/');
                if base_url.is_empty() {
                    return Err(CoreError::invalid_input("Base URL is required."));
                }
                let parsed_base = reqwest::Url::parse(base_url)
                    .map_err(|e| CoreError::invalid_input(format!("Base URL is invalid: {e}")))?;
                if !matches!(parsed_base.scheme(), "http" | "https")
                    || parsed_base.host_str().is_none()
                    || parsed_base.query().is_some()
                    || parsed_base.fragment().is_some()
                {
                    return Err(CoreError::invalid_input(
                        "Base URL must be an HTTP(S) API root without a query or fragment.",
                    ));
                }
                if parsed_base.scheme() == "http" && !allow_insecure_http {
                    return Err(CoreError::invalid_input(
                        "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
                    ));
                }

                let (endpoint, body) = if use_responses_api {
                    if parsed_base
                        .path()
                        .trim_end_matches('/')
                        .ends_with("/responses")
                    {
                        return Err(CoreError::invalid_input(
                            "Base URL must be the API root, not the responses endpoint.",
                        ));
                    }
                    let ep = openai_responses::resolve_responses_endpoint(base_url)?;
                    let b = serde_json::json!({
                        "model": model.trim(),
                        "input": [{"role": "user", "content": "ping"}],
                        "stream": false
                    });
                    (ep, b)
                } else {
                    if parsed_base
                        .path()
                        .trim_end_matches('/')
                        .ends_with("/chat/completions")
                    {
                        return Err(CoreError::invalid_input(
                            "Base URL must be the API root, not the completions endpoint.",
                        ));
                    }
                    let ep = reqwest::Url::parse(&format!("{base_url}/chat/completions")).map_err(
                        |e| {
                            CoreError::invalid_input(format!(
                                "Could not build provider endpoint: {e}"
                            ))
                        },
                    )?;
                    let b = serde_json::json!({
                        "model": model.trim(),
                        "max_tokens": 1,
                        "messages": [{"role": "user", "content": "ping"}],
                        "stream": false
                    });
                    (ep, b)
                };

                let resp = client
                    .post(endpoint)
                    .bearer_auth(key)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| CoreError::network(format!("request failed: {e}")))?;

                if !resp.status().is_success() {
                    return Err(http::decode_http_error(resp).await);
                }
                Ok(())
            }
            "gemini" => {
                let client = http::build_http_client()?;
                let base_url = base_url.trim().trim_end_matches('/');
                let endpoint = if base_url.is_empty() {
                    reqwest::Url::parse(
                        "https://generativelanguage.googleapis.com/v1beta/interactions",
                    )
                    .map_err(|e| {
                        CoreError::invalid_input(format!("Could not build Gemini endpoint: {e}"))
                    })?
                } else {
                    let parsed_base = reqwest::Url::parse(base_url).map_err(|e| {
                        CoreError::invalid_input(format!("Base URL is invalid: {e}"))
                    })?;
                    if !matches!(parsed_base.scheme(), "http" | "https")
                        || parsed_base.host_str().is_none()
                        || parsed_base.query().is_some()
                        || parsed_base.fragment().is_some()
                    {
                        return Err(CoreError::invalid_input(
                            "Base URL must be an HTTP(S) API root without a query or fragment.",
                        ));
                    }
                    if parsed_base.scheme() == "http" && !allow_insecure_http {
                        return Err(CoreError::invalid_input(
                            "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
                        ));
                    }
                    reqwest::Url::parse(&format!("{base_url}/v1beta/interactions")).map_err(
                        |e| {
                            CoreError::invalid_input(format!(
                                "Could not build Gemini endpoint: {e}"
                            ))
                        },
                    )?
                };

                let body = serde_json::json!({
                    "model": model.trim(),
                    "input": [{
                        "type": "user_input",
                        "content": [{"type": "text", "text": "ping"}]
                    }],
                    "stream": false,
                    "store": false,
                    "generation_config": {
                        "thinking_summaries": "THINKING_SUMMARIES_AUTO"
                    }
                });

                let resp = client
                    .post(endpoint)
                    .header("x-goog-api-key", key)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| CoreError::network(format!("request failed: {e}")))?;

                if !resp.status().is_success() {
                    return Err(http::decode_http_error(resp).await);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    });

    let elapsed = start.elapsed().as_millis() as i64;
    match run.await {
        Ok(Ok(())) => (true, elapsed, String::new()),
        Ok(Err(err)) => (false, elapsed, err.user_message),
        Err(_) => (
            false,
            elapsed,
            "Connection test timed out after 15 seconds.".to_owned(),
        ),
    }
}

#[cfg(test)]
mod unconfigured_tests {
    use super::*;

    #[tokio::test]
    async fn unconfigured_provider_rejects_generation() {
        let result = UnconfiguredProvider
            .generate(CanonicalGenerationRequest {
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
