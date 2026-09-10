use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CoreErrorKind {
    Network,
    Authentication,
    RateLimit,
    Provider,
    Protocol,
    Tool,
    Storage,
    Cancelled,
    InvalidInput,
    Internal,
    ConversationBusy,
    RuntimeBusy,
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreError {
    pub kind: CoreErrorKind,
    /// Stable machine-readable code. Flutter owns the localized presentation.
    pub code: String,
    pub debug_context: String,
}

impl CoreError {
    pub(crate) fn tavern_unsupported(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::InvalidInput, "tavern_unsupported", context)
    }

    pub(crate) fn tavern_conflict(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::InvalidInput, "tavern_conflict", context)
    }

    /// A worldbook scan measures entries against the model's context window. The
    /// fix is a model setting, so this keeps its own code instead of reporting a
    /// generic unsupported dependency.
    pub(crate) fn worldbook_context_unknown(context: impl Into<String>) -> Self {
        Self::new(
            CoreErrorKind::InvalidInput,
            "worldbook_context_unknown",
            context,
        )
    }

    fn new(kind: CoreErrorKind, code: &'static str, debug_context: impl Into<String>) -> Self {
        Self {
            kind,
            code: code.to_owned(),
            debug_context: debug_context.into(),
        }
    }

    fn with_detail(
        kind: CoreErrorKind,
        code: &'static str,
        detail: impl Into<String>,
        debug_context: impl Into<String>,
    ) -> Self {
        let detail = detail.into();
        let debug_context = debug_context.into();
        Self::new(
            kind,
            code,
            if detail.is_empty() {
                debug_context
            } else {
                format!("{debug_context}; detail={detail}")
            },
        )
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::InvalidInput,
            "invalid_input",
            message,
            "input validation failed",
        )
    }

    pub fn card_parse(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::InvalidInput,
            "card_parse_failed",
            message,
            context,
        )
    }

    pub(crate) fn context_summary_failed(error: &CoreError) -> Self {
        Self::new(
            CoreErrorKind::Internal,
            "context_summary_failed",
            format!("{}: {}", error.code, error.debug_context),
        )
    }

    pub(crate) fn prompt_expansion_limit() -> Self {
        Self::new(
            CoreErrorKind::InvalidInput,
            "prompt_expansion_limit",
            "Expanded prompt exceeds the 10 MiB limit.",
        )
    }

    pub(crate) fn preset_sampling_unsupported() -> Self {
        Self::new(
            CoreErrorKind::InvalidInput,
            "preset_sampling_unsupported",
            "Preset sampling requires OpenAI Chat Completions.",
        )
    }

    pub(crate) fn named_messages_unsupported() -> Self {
        Self::new(
            CoreErrorKind::InvalidInput,
            "named_messages_unsupported",
            "This provider adapter does not support named messages.",
        )
    }

    pub fn prompt_budget_exceeded(context: impl Into<String>) -> Self {
        Self::new(
            CoreErrorKind::InvalidInput,
            "prompt_budget_exceeded",
            context,
        )
    }

    pub fn storage(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::Storage, "storage_unavailable", context)
    }

    pub fn storage_with_message(detail: impl Into<String>, context: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::Storage,
            "storage_operation_failed",
            detail,
            context,
        )
    }

    pub(crate) fn restore_committed(error: &CoreError) -> Self {
        Self::new(
            CoreErrorKind::Storage,
            "restore_committed_reinitialize",
            format!(
                "Restore committed; runtime reinitialization required: {}",
                error.debug_context
            ),
        )
    }

    pub fn internal(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::Internal, "internal_error", context)
    }

    pub fn provider(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::Provider, "provider_failed", context)
    }

    pub fn tool(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self::with_detail(CoreErrorKind::Tool, "tool_failed", message, context)
    }

    pub fn network(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::Network, "network_unavailable", context)
    }

    pub fn authentication(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::Authentication,
            "authentication_failed",
            message,
            context,
        )
    }

    pub fn rate_limit(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self::with_detail(CoreErrorKind::RateLimit, "rate_limited", message, context)
    }

    pub fn protocol(context: impl Into<String>) -> Self {
        Self::new(CoreErrorKind::Protocol, "protocol_error", context)
    }

    pub fn cancelled() -> Self {
        Self::new(
            CoreErrorKind::Cancelled,
            "generation_cancelled",
            "cancelled by user or system",
        )
    }

    pub fn is_cancelled(&self) -> bool {
        self.kind == CoreErrorKind::Cancelled
    }

    pub fn conversation_busy() -> Self {
        Self::new(
            CoreErrorKind::ConversationBusy,
            "conversation_busy",
            "active generation is running",
        )
    }

    pub fn runtime_busy(message: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::RuntimeBusy,
            "runtime_busy",
            message,
            "runtime operation is busy",
        )
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::with_detail(
            CoreErrorKind::NotFound,
            "not_found",
            message,
            "entity not found",
        )
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.code)
    }
}

impl std::error::Error for CoreError {}

impl From<rusqlite::Error> for CoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::storage(error.to_string())
    }
}

impl From<std::io::Error> for CoreError {
    fn from(error: std::io::Error) -> Self {
        Self::storage(error.to_string())
    }
}
