use std::{path::PathBuf, sync::Arc};

use crate::{
    domain::{Conversation, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    frb_generated::StreamSink,
    generation::{CoreInner, EventSink, ProviderKind, ProviderSummary},
    mcp::{McpConnectionState, McpStatus},
    storage::Storage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageRoleView {
    User,
    Assistant,
    System,
    Tool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageStatusView {
    Complete,
    Generating,
    Cancelled,
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagePartKindView {
    Text,
    NativeReasoning,
    TaggedDraft,
    Image,
    File,
    ToolCall,
    ToolResult,
    Reference,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationView {
    pub id: String,
    pub title: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePartView {
    pub kind: MessagePartKindView,
    pub text: Option<String>,
    pub reference: Option<String>,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageView {
    pub id: String,
    pub conversation_id: String,
    pub generation_id: Option<String>,
    pub role: MessageRoleView,
    pub status: MessageStatusView,
    pub parts: Vec<MessagePartView>,
    pub created_at_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStateView {
    Running,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationEvent {
    Started {
        generation_id: String,
        assistant_message_id: String,
    },
    TextDelta {
        generation_id: String,
        assistant_message_id: String,
        delta: String,
    },
    ReasoningDelta {
        generation_id: String,
        assistant_message_id: String,
        delta: String,
    },
    UsageUpdated {
        generation_id: String,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        total_tokens: Option<u64>,
    },
    ToolStateUpdated {
        generation_id: String,
        tool_run_id: String,
        tool_name: String,
        status: ToolStateView,
    },
    Completed {
        generation_id: String,
        assistant_message_id: String,
    },
    Cancelled {
        generation_id: String,
        assistant_message_id: String,
    },
    Failed {
        generation_id: String,
        assistant_message_id: String,
        error: CoreError,
    },
}

struct FrbEventSink(StreamSink<GenerationEvent>);

#[flutter_rust_bridge::frb(ignore)]
impl EventSink for FrbEventSink {
    fn add(&self, event: GenerationEvent) {
        let _ = self.0.add(event);
    }

    fn add_error(&self, error: CoreError) {
        let _ = self.0.add_error(error);
    }
}

#[flutter_rust_bridge::frb(opaque)]
pub struct KeveraCore {
    inner: Arc<CoreInner>,
}

impl KeveraCore {
    pub fn open(data_directory: String, enable_debug_tools: bool) -> Result<Self, CoreError> {
        let path = PathBuf::from(data_directory);
        if path.as_os_str().is_empty() {
            return Err(CoreError::invalid_input("Data directory cannot be empty."));
        }
        Ok(Self {
            inner: Arc::new(CoreInner::new_with_debug_tools(
                Storage::open(path)?,
                enable_debug_tools,
            )?),
        })
    }

    pub fn create_conversation(&self, title: String) -> Result<ConversationView, CoreError> {
        self.inner
            .storage
            .create_conversation(&title)
            .map(Into::into)
    }

    pub fn list_conversations(&self) -> Result<Vec<ConversationView>, CoreError> {
        self.inner
            .storage
            .list_conversations()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn load_messages(&self, conversation_id: String) -> Result<Vec<MessageView>, CoreError> {
        self.inner
            .storage
            .load_messages(&conversation_id)
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn provider_summary(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.provider_summary().map(Into::into)
    }

    pub fn use_mock_provider(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.use_mock_provider().map(Into::into)
    }

    pub fn configure_open_ai_compatible(
        &self,
        base_url: String,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummaryView, CoreError> {
        self.inner
            .configure_open_ai_compatible(base_url, api_key, model)
            .map(Into::into)
    }

    pub fn configure_gemini(
        &self,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummaryView, CoreError> {
        self.inner.configure_gemini(api_key, model).map(Into::into)
    }

    pub async fn mcp_status(&self) -> McpStatusView {
        self.inner.mcp_status().await.into()
    }

    pub async fn configure_mcp(
        &self,
        enabled: bool,
        server_url: String,
    ) -> Result<McpStatusView, CoreError> {
        self.inner
            .configure_mcp(enabled, server_url)
            .await
            .map(Into::into)
    }

    pub async fn connect_mcp(&self) -> Result<McpStatusView, CoreError> {
        self.inner.connect_mcp().await.map(Into::into)
    }

    pub async fn disconnect_mcp(&self) -> Result<McpStatusView, CoreError> {
        self.inner.disconnect_mcp().await.map(Into::into)
    }

    pub fn send_message(
        &self,
        conversation_id: String,
        text: String,
        sink: StreamSink<GenerationEvent>,
    ) -> Result<(), CoreError> {
        self.inner
            .start_generation(conversation_id, text, Arc::new(FrbEventSink(sink)))?;
        Ok(())
    }

    pub fn cancel_generation(&self, generation_id: String) -> Result<bool, CoreError> {
        self.inner.cancel_generation(&generation_id)
    }

    pub fn cancel_conversation_generation(
        &self,
        conversation_id: String,
    ) -> Result<bool, CoreError> {
        self.inner.cancel_conversation_generation(&conversation_id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKindView {
    Mock,
    OpenAiCompatible,
    Gemini,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummaryView {
    pub kind: ProviderKindView,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpConnectionStateView {
    Disabled,
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpStatusView {
    pub enabled: bool,
    pub server_url: String,
    pub state: McpConnectionStateView,
    pub tool_count: u32,
    pub protocol_version: Option<String>,
    pub error: Option<String>,
}

impl From<McpStatus> for McpStatusView {
    fn from(value: McpStatus) -> Self {
        Self {
            enabled: value.config.enabled,
            server_url: value.config.server_url,
            state: match value.state {
                McpConnectionState::Disabled => McpConnectionStateView::Disabled,
                McpConnectionState::Disconnected => McpConnectionStateView::Disconnected,
                McpConnectionState::Connecting => McpConnectionStateView::Connecting,
                McpConnectionState::Connected => McpConnectionStateView::Connected,
                McpConnectionState::Error => McpConnectionStateView::Error,
            },
            tool_count: value.tool_count.try_into().unwrap_or(u32::MAX),
            protocol_version: value.protocol_version,
            error: value.error,
        }
    }
}

impl From<ProviderSummary> for ProviderSummaryView {
    fn from(value: ProviderSummary) -> Self {
        Self {
            kind: match value.kind {
                ProviderKind::Mock => ProviderKindView::Mock,
                ProviderKind::OpenAiCompatible => ProviderKindView::OpenAiCompatible,
                ProviderKind::Gemini => ProviderKindView::Gemini,
            },
            base_url: value.base_url,
            model: value.model,
        }
    }
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

impl From<Conversation> for ConversationView {
    fn from(value: Conversation) -> Self {
        Self {
            id: value.id,
            title: value.title,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<Message> for MessageView {
    fn from(value: Message) -> Self {
        Self {
            id: value.id,
            conversation_id: value.conversation_id,
            generation_id: value.generation_id,
            role: value.role.into(),
            status: value.status.into(),
            parts: value.parts.into_iter().map(Into::into).collect(),
            created_at_ms: value.created_at_ms,
        }
    }
}

impl From<MessageRole> for MessageRoleView {
    fn from(value: MessageRole) -> Self {
        match value {
            MessageRole::User => Self::User,
            MessageRole::Assistant => Self::Assistant,
            MessageRole::System => Self::System,
            MessageRole::Tool => Self::Tool,
        }
    }
}

impl From<MessageStatus> for MessageStatusView {
    fn from(value: MessageStatus) -> Self {
        match value {
            MessageStatus::Complete => Self::Complete,
            MessageStatus::Generating => Self::Generating,
            MessageStatus::Cancelled => Self::Cancelled,
            MessageStatus::Failed => Self::Failed,
            MessageStatus::Interrupted => Self::Interrupted,
        }
    }
}

impl From<MessagePart> for MessagePartView {
    fn from(value: MessagePart) -> Self {
        match value {
            MessagePart::Text { text } => Self::text(MessagePartKindView::Text, text),
            MessagePart::NativeReasoning { text } => {
                Self::text(MessagePartKindView::NativeReasoning, text)
            }
            MessagePart::TaggedDraft { text } => Self::text(MessagePartKindView::TaggedDraft, text),
            MessagePart::Image { reference, .. } => Self {
                kind: MessagePartKindView::Image,
                text: None,
                reference: Some(reference),
                name: None,
            },
            MessagePart::File {
                reference, name, ..
            } => Self {
                kind: MessagePartKindView::File,
                text: None,
                reference: Some(reference),
                name: Some(name),
            },
            MessagePart::ToolCall { call } => Self {
                kind: MessagePartKindView::ToolCall,
                text: None,
                reference: None,
                name: Some(call.name),
            },
            MessagePart::ToolResult { name, .. } => Self {
                kind: MessagePartKindView::ToolResult,
                text: None,
                reference: None,
                name: Some(name),
            },
            MessagePart::Reference { label, uri } => Self {
                kind: MessagePartKindView::Reference,
                text: Some(label),
                reference: Some(uri),
                name: None,
            },
            MessagePart::Error { message, .. } => Self::text(MessagePartKindView::Error, message),
        }
    }
}

impl MessagePartView {
    fn text(kind: MessagePartKindView, text: String) -> Self {
        Self {
            kind,
            text: Some(text),
            reference: None,
            name: None,
        }
    }
}
