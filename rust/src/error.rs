use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub user_message: String,
    pub debug_context: String,
}

impl CoreError {
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::InvalidInput,
            user_message: message.into(),
            debug_context: "input validation failed".to_owned(),
        }
    }

    pub fn card_parse(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::InvalidInput,
            user_message: message.into(),
            debug_context: context.into(),
        }
    }

    pub fn prompt_budget_exceeded(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::InvalidInput,
            user_message:
                "Prompt 配置超出上下文预算：请提高上下文窗口、降低响应预留或精简 prompt 模块。"
                    .to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn storage(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Storage,
            user_message: "Could not access local conversations.".to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn storage_with_message(
        user_message: impl Into<String>,
        context: impl Into<String>,
    ) -> Self {
        Self {
            kind: CoreErrorKind::Storage,
            user_message: user_message.into(),
            debug_context: context.into(),
        }
    }

    pub fn internal(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Internal,
            user_message: "Kevera could not complete that operation.".to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn provider(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Provider,
            user_message: "The model provider could not complete the response.".to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn tool(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Tool,
            user_message: message.into(),
            debug_context: context.into(),
        }
    }

    pub fn network(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Network,
            user_message: "Could not reach the model provider.".to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn authentication(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Authentication,
            user_message: message.into(),
            debug_context: context.into(),
        }
    }

    pub fn rate_limit(message: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::RateLimit,
            user_message: message.into(),
            debug_context: context.into(),
        }
    }

    pub fn protocol(context: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::Protocol,
            user_message: "The model provider returned an incomplete response.".to_owned(),
            debug_context: context.into(),
        }
    }

    pub fn cancelled() -> Self {
        Self {
            kind: CoreErrorKind::Cancelled,
            user_message: "Generation was cancelled.".to_owned(),
            debug_context: "cancelled by user or system".to_owned(),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.kind == CoreErrorKind::Cancelled
    }

    pub fn conversation_busy() -> Self {
        Self {
            kind: CoreErrorKind::ConversationBusy,
            user_message: "A generation is already running. Please stop it first.".to_owned(),
            debug_context: "active generation is running".to_owned(),
        }
    }

    pub fn runtime_busy(message: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::RuntimeBusy,
            user_message: message.into(),
            debug_context: "runtime operation is busy".to_owned(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            kind: CoreErrorKind::NotFound,
            user_message: message.into(),
            debug_context: "entity not found".to_owned(),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.user_message)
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
