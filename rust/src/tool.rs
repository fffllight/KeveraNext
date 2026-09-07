use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, RwLock},
    time::Duration,
};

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolAttachment {
    pub attachment_id: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub byte_size: u64,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolResult {
    Success {
        output: Value,
        #[serde(default)]
        attachments: Vec<ToolAttachment>,
    },
    Failure {
        error: ToolError,
    },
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
    pub(crate) fn invalid_arguments(
        message: impl Into<String>,
        context: impl Into<String>,
    ) -> Self {
        Self {
            kind: ToolErrorKind::InvalidArguments,
            message: message.into(),
            debug_context: context.into(),
        }
    }

    pub(crate) fn execution(message: impl Into<String>, context: impl Into<String>) -> Self {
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
    Pin<Box<dyn Future<Output = Result<ToolExecution, ToolError>> + Send + 'static>>;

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
struct ToolRegistry {
    fixed: HashMap<String, Arc<dyn Tool>>,
    dynamic: HashMap<String, Arc<dyn Tool>>,
    dynamic_sources: HashMap<String, String>,
}

#[derive(Default)]
pub(crate) struct ToolRuntime {
    registry: RwLock<ToolRegistry>,
}

fn log_tool_result(
    call: &ToolCall,
    result: Result<ToolExecution, ToolError>,
) -> Result<ToolExecution, ToolError> {
    if let Err(error) | Ok(ToolExecution::Result(ToolResult::Failure { error })) = &result {
        tracing::warn!(tool_call_id = %call.id, tool_name = %call.name, ?error, "tool execution failed");
    }
    result
}

impl ToolRuntime {
    pub(crate) fn empty() -> Self {
        Self::default()
    }

    pub(crate) fn with_echo() -> Self {
        let runtime = Self::empty();
        runtime.register_fixed(Arc::new(EchoTool::new())).unwrap();
        runtime
    }

    pub(crate) fn register_fixed(&self, tool: Arc<dyn Tool>) -> Result<(), ToolError> {
        let definition = tool.definition();
        let mut registry = self.registry.write().map_err(|_| {
            ToolError::execution(
                "Tool registry is unavailable.",
                "tool registry write lock was poisoned",
            )
        })?;
        if registry.fixed.contains_key(&definition.name)
            || registry.dynamic.contains_key(&definition.name)
        {
            return Err(duplicate_tool_error(&definition.name));
        }
        registry.fixed.insert(definition.name, tool);
        Ok(())
    }

    pub(crate) fn replace_dynamic(&self, tools: Vec<Arc<dyn Tool>>) -> Result<(), ToolError> {
        self.replace_dynamic_from_sources(
            tools
                .into_iter()
                .map(|tool| (String::new(), tool))
                .collect(),
        )
    }

    pub(crate) fn replace_dynamic_from_sources(
        &self,
        tools: Vec<(String, Arc<dyn Tool>)>,
    ) -> Result<(), ToolError> {
        let mut replacement = HashMap::with_capacity(tools.len());
        let mut sources = HashMap::with_capacity(tools.len());
        for (source_id, tool) in tools {
            let name = tool.definition().name;
            if replacement.insert(name.clone(), tool).is_some() {
                return Err(duplicate_tool_error(&name));
            }
            sources.insert(name, source_id);
        }
        let mut registry = self.registry.write().map_err(|_| {
            ToolError::execution(
                "Tool registry is unavailable.",
                "tool registry write lock was poisoned",
            )
        })?;
        if let Some(name) = replacement
            .keys()
            .find(|name| registry.fixed.contains_key(*name))
        {
            return Err(duplicate_tool_error(name));
        }
        registry.dynamic = replacement;
        registry.dynamic_sources = sources;
        Ok(())
    }

    pub(crate) fn definitions(&self) -> Vec<ToolDefinition> {
        let Ok(registry) = self.registry.read() else {
            return Vec::new();
        };
        let mut definitions: Vec<_> = registry
            .fixed
            .values()
            .chain(registry.dynamic.values())
            .map(|tool| tool.definition())
            .collect();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    pub(crate) fn definitions_from(&self, source_id: &str) -> Vec<ToolDefinition> {
        let Ok(registry) = self.registry.read() else {
            return Vec::new();
        };
        let mut definitions: Vec<_> = registry
            .dynamic
            .iter()
            .filter(|(name, _)| {
                registry.dynamic_sources.get(*name).map(String::as_str) == Some(source_id)
            })
            .map(|(_, tool)| tool.definition())
            .collect();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    pub(crate) async fn execute(
        &self,
        call: &ToolCall,
        cancellation: CancellationToken,
    ) -> Result<ToolExecution, ToolError> {
        let tool = {
            let registry = self.registry.read().map_err(|_| {
                ToolError::execution(
                    "Tool registry is unavailable.",
                    "tool registry read lock was poisoned",
                )
            })?;
            registry
                .fixed
                .get(&call.name)
                .or_else(|| registry.dynamic.get(&call.name))
                .cloned()
        };
        let Some(tool) = tool else {
            return log_tool_result(call, Err(ToolError::not_found(&call.name)));
        };
        log_tool_result(
            call,
            tool.execute(call.arguments.clone(), cancellation).await,
        )
    }

    pub(crate) async fn execute_from(
        &self,
        source_id: &str,
        call: &ToolCall,
        cancellation: CancellationToken,
    ) -> Result<ToolExecution, ToolError> {
        let tool = {
            let registry = self.registry.read().map_err(|_| {
                ToolError::execution(
                    "Tool registry is unavailable.",
                    "tool registry read lock was poisoned",
                )
            })?;
            if registry
                .dynamic_sources
                .get(&call.name)
                .is_some_and(|source| source == source_id)
            {
                registry.dynamic.get(&call.name).cloned()
            } else {
                None
            }
        };
        let Some(tool) = tool else {
            return log_tool_result(call, Err(ToolError::not_found(&call.name)));
        };
        log_tool_result(
            call,
            tool.execute(call.arguments.clone(), cancellation).await,
        )
    }
}

fn duplicate_tool_error(name: &str) -> ToolError {
    ToolError::invalid_arguments(
        format!("Duplicate tool name: {name}"),
        format!("tool registry already contains {name}"),
    )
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
                    "return_failure": { "type": "boolean" },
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
            let return_failure = match object.get("return_failure") {
                None => false,
                Some(value) => value.as_bool().ok_or_else(|| {
                    ToolError::invalid_arguments(
                        "Echo input field 'return_failure' must be a boolean.",
                        "echo return_failure control had the wrong type",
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
                        return Ok(ToolExecution::Cancelled);
                    }
                    () = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                }
            }
            if cancellation.is_cancelled() {
                return Ok(ToolExecution::Cancelled);
            }
            if fail {
                return Err(ToolError::execution(
                    "Echo failure was requested.",
                    "echo fail control was true",
                ));
            }
            if return_failure {
                return Ok(ToolExecution::Result(ToolResult::Failure {
                    error: ToolError::execution(
                        "Echo returned a tool-level failure.",
                        "echo return_failure control was true",
                    ),
                }));
            }
            Ok(ToolExecution::Result(ToolResult::Success {
                output: json!({ "text": text }),
                attachments: Vec::new(),
            }))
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
            Ok(ToolExecution::Result(ToolResult::Success {
                output: json!({"text": "hello"}),
                attachments: Vec::new(),
            }))
        );
    }

    #[tokio::test]
    async fn dynamic_tools_are_resolved_by_server_identity() {
        let runtime = ToolRuntime::empty();
        runtime
            .replace_dynamic_from_sources(vec![(
                "image-server".to_owned(),
                Arc::new(EchoTool::new()),
            )])
            .unwrap();

        assert_eq!(runtime.definitions_from("image-server")[0].name, "echo");
        assert!(runtime.definitions_from("another-server").is_empty());
        assert!(
            runtime
                .execute_from(
                    "another-server",
                    &call(json!({"text": "wrong server"})),
                    CancellationToken::new(),
                )
                .await
                .is_err()
        );
        assert!(
            runtime
                .execute_from(
                    "image-server",
                    &call(json!({"text": "right server"})),
                    CancellationToken::new(),
                )
                .await
                .is_ok()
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
            Err(ToolError {
                kind: ToolErrorKind::InvalidArguments,
                ..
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
            Err(ToolError {
                kind: ToolErrorKind::Execution,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn echo_can_return_a_nonfatal_tool_failure() {
        let runtime = ToolRuntime::with_echo();
        let result = runtime
            .execute(
                &call(json!({"text": "hello", "return_failure": true})),
                CancellationToken::new(),
            )
            .await;
        assert!(matches!(
            result,
            Ok(ToolExecution::Result(ToolResult::Failure { .. }))
        ));
    }

    #[tokio::test]
    async fn cancellation_is_distinct_from_failure() {
        let runtime = ToolRuntime::empty();
        runtime
            .register_fixed(Arc::new(EchoTool::with_delay_ms(100)))
            .unwrap();
        let cancellation = CancellationToken::new();
        let call = call(json!({"text": "hello"}));
        let execution = runtime.execute(&call, cancellation.clone());
        tokio::pin!(execution);
        assert!(futures_util::poll!(execution.as_mut()).is_pending());
        cancellation.cancel();
        assert_eq!(execution.await, Ok(ToolExecution::Cancelled));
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
            Err(ToolError {
                kind: ToolErrorKind::NotFound,
                ..
            })
        ));
    }
}
