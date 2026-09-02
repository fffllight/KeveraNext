use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

impl Eq for ToolCall {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolResult {
    Success { output: Value },
    Failure { error: ToolError },
}

impl Eq for ToolResult {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolError {
    pub kind: ToolErrorKind,
    pub message: String,
    pub debug_context: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolErrorKind {
    NotFound,
    InvalidArguments,
    Execution,
}

impl ToolError {
    fn invalid_arguments(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: ToolErrorKind::InvalidArguments,
            message: message.into(),
            debug_context: context.into(),
        }
    }

    fn execution(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: ToolErrorKind::Execution,
            message: message.into(),
            debug_context: context.into(),
        }
    }

    fn not_found(name: &str) -> Self {
        Self {
            kind: ToolErrorKind::NotFound,
            message: format!("Tool '{name}' was not found."),
            debug_context: format!("no registered tool named {name}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolRunStatus {
    Requested,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl ToolRunStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }

    #[cfg(test)]
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "requested" => Some(Self::Requested),
            "running" => Some(Self::Running),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "interrupted" => Some(Self::Interrupted),
            _ => None,
        }
    }

    pub(crate) fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Interrupted
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolRun {
    pub id: String,
    pub generation_id: String,
    pub call_id: String,
    pub tool_name: String,
    pub arguments: Value,
    pub status: ToolRunStatus,
    pub result: Option<ToolResult>,
    pub created_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

pub(crate) type ToolFuture =
    Pin<Box<dyn Future<Output = Result<Value, ToolError>> + Send + 'static>>;

pub(crate) trait Tool: Send + Sync {
    fn definition(&self) -> ToolDefinition;
    fn execute(&self, input: Value, cancellation: CancellationToken) -> ToolFuture;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ToolExecution {
    Result(ToolResult),
    Cancelled,
}

#[derive(Default)]
pub(crate) struct ToolRuntime {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl ToolRuntime {
    pub(crate) fn empty() -> Self {
        Self::default()
    }

    pub(crate) fn with_echo() -> Self {
        let mut runtime = Self::empty();
        runtime.register(Arc::new(EchoTool::new()));
        runtime
    }

    pub(crate) fn register(&mut self, tool: Arc<dyn Tool>) {
        let definition = tool.definition();
        self.tools.insert(definition.name, tool);
    }

    pub(crate) fn definitions(&self) -> Vec<ToolDefinition> {
        let mut definitions: Vec<_> = self.tools.values().map(|tool| tool.definition()).collect();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    pub(crate) async fn execute(
        &self,
        call: &ToolCall,
        cancellation: CancellationToken,
    ) -> ToolExecution {
        let Some(tool) = self.tools.get(&call.name).cloned() else {
            return ToolExecution::Result(ToolResult::Failure {
                error: ToolError::not_found(&call.name),
            });
        };

        let future = tool.execute(call.arguments.clone(), cancellation.clone());
        tokio::select! {
            biased;
            () = cancellation.cancelled() => ToolExecution::Cancelled,
            result = future => ToolExecution::Result(match result {
                Ok(output) => ToolResult::Success { output },
                Err(error) => ToolResult::Failure { error },
            }),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct EchoTool {
    delay_ms: u64,
}

impl EchoTool {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn with_delay_ms(delay_ms: u64) -> Self {
        Self { delay_ms }
    }
}

impl Tool for EchoTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "echo".to_owned(),
            description: "Echo text for deterministic tool-runtime tests.".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string" },
                    "fail": { "type": "boolean" },
                    "delay_ms": { "type": "integer", "minimum": 0 }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        }
    }

    fn execute(&self, input: Value, cancellation: CancellationToken) -> ToolFuture {
        let configured_delay_ms = self.delay_ms;
        Box::pin(async move {
            let object = input.as_object().ok_or_else(|| {
                ToolError::invalid_arguments(
                    "Echo input must be a JSON object.",
                    "echo input was not an object",
                )
            })?;
            let text = object.get("text").and_then(Value::as_str).ok_or_else(|| {
                ToolError::invalid_arguments(
                    "Echo input requires a string 'text'.",
                    "echo text was missing or had the wrong type",
                )
            })?;
            let fail = match object.get("fail") {
                None => false,
                Some(value) => value.as_bool().ok_or_else(|| {
                    ToolError::invalid_arguments(
                        "Echo input field 'fail' must be a boolean.",
                        "echo fail control had the wrong type",
                    )
                })?,
            };
            let input_delay_ms = match object.get("delay_ms") {
                None => 0,
                Some(value) => value.as_u64().ok_or_else(|| {
                    ToolError::invalid_arguments(
                        "Echo input field 'delay_ms' must be a non-negative integer.",
                        "echo delay control had the wrong type",
                    )
                })?,
            };
            let delay_ms = configured_delay_ms.max(input_delay_ms);

            if delay_ms > 0 {
                tokio::select! {
                    biased;
                    () = cancellation.cancelled() => {
                        return Err(ToolError::execution(
                            "Echo execution was cancelled.",
                            "echo delay observed cancellation",
                        ));
                    }
                    () = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                }
            }
            if cancellation.is_cancelled() {
                return Err(ToolError::execution(
                    "Echo execution was cancelled.",
                    "echo observed cancellation before returning",
                ));
            }
            if fail {
                return Err(ToolError::execution(
                    "Echo failure was requested.",
                    "echo fail control was true",
                ));
            }
            Ok(json!({ "text": text }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(arguments: Value) -> ToolCall {
        ToolCall {
            id: "call-1".to_owned(),
            name: "echo".to_owned(),
            arguments,
        }
    }

    #[tokio::test]
    async fn echo_succeeds_and_definitions_are_deterministic() {
        let runtime = ToolRuntime::with_echo();
        assert_eq!(runtime.definitions()[0].name, "echo");
        assert_eq!(
            runtime
                .execute(&call(json!({"text": "hello"})), CancellationToken::new())
                .await,
            ToolExecution::Result(ToolResult::Success {
                output: json!({"text": "hello"})
            })
        );
    }

    #[tokio::test]
    async fn echo_rejects_invalid_input() {
        let runtime = ToolRuntime::with_echo();
        let result = runtime
            .execute(&call(json!({"text": 7})), CancellationToken::new())
            .await;
        assert!(matches!(
            result,
            ToolExecution::Result(ToolResult::Failure {
                error: ToolError {
                    kind: ToolErrorKind::InvalidArguments,
                    ..
                }
            })
        ));
    }

    #[tokio::test]
    async fn echo_can_fail_deterministically() {
        let runtime = ToolRuntime::with_echo();
        let result = runtime
            .execute(
                &call(json!({"text": "hello", "fail": true})),
                CancellationToken::new(),
            )
            .await;
        assert!(matches!(
            result,
            ToolExecution::Result(ToolResult::Failure {
                error: ToolError {
                    kind: ToolErrorKind::Execution,
                    ..
                }
            })
        ));
    }

    #[tokio::test]
    async fn cancellation_is_distinct_from_failure() {
        let mut runtime = ToolRuntime::empty();
        runtime.register(Arc::new(EchoTool::with_delay_ms(100)));
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let task = tokio::spawn(async move {
            runtime
                .execute(&call(json!({"text": "hello"})), task_cancellation.clone())
                .await
        });
        tokio::time::sleep(Duration::from_millis(5)).await;
        cancellation.cancel();
        assert_eq!(task.await.unwrap(), ToolExecution::Cancelled);
    }

    #[tokio::test]
    async fn unknown_tool_is_structured_failure() {
        let runtime = ToolRuntime::with_echo();
        let result = runtime
            .execute(
                &ToolCall {
                    id: "call-unknown".to_owned(),
                    name: "missing".to_owned(),
                    arguments: json!({}),
                },
                CancellationToken::new(),
            )
            .await;
        assert!(matches!(
            result,
            ToolExecution::Result(ToolResult::Failure {
                error: ToolError {
                    kind: ToolErrorKind::NotFound,
                    ..
                }
            })
        ));
    }
}
