use serde::{Deserialize, Serialize};

use crate::tool::{ToolCall, ToolResult};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub is_pinned: bool,
    pub is_archived: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_activity_at_ms: i64,
    pub character_id: Option<String>,
    pub persona_id: Option<String>,
    pub prompt_preset_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub is_pinned: bool,
    pub is_archived: bool,
    pub created_at_ms: i64,
    pub last_activity_at_ms: i64,
    pub character_id: Option<String>,
    pub character_name: Option<String>,
    pub character_card_image_asset_id: Option<String>,
    pub persona_id: Option<String>,
    pub persona_name: Option<String>,
    pub prompt_preset_id: String,
    pub prompt_preset_name: String,
    /// User/model-authored text only. Static placeholders use the structured fields below.
    pub last_message_preview: Option<String>,
    pub last_message_preview_code: Option<String>,
    pub last_message_preview_image_count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
    System,
    Tool,
}

impl MessageRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::System => "system",
            Self::Tool => "tool",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            "system" => Some(Self::System),
            "tool" => Some(Self::Tool),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageStatus {
    Complete,
    Generating,
    Cancelled,
    Failed,
    Interrupted,
}

impl MessageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Generating => "generating",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "complete" => Some(Self::Complete),
            "generating" => Some(Self::Generating),
            "cancelled" => Some(Self::Cancelled),
            "failed" => Some(Self::Failed),
            "interrupted" => Some(Self::Interrupted),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessagePart {
    Text {
        text: String,
    },
    NativeReasoning {
        text: String,
    },
    TaggedDraft {
        text: String,
    },
    Image {
        attachment_id: String,
        reference: String,
        mime_type: String,
        width: Option<u32>,
        height: Option<u32>,
    },
    File {
        attachment_id: String,
        reference: String,
        name: String,
        mime_type: String,
        size_bytes: u64,
    },
    ToolCall {
        call: ToolCall,
    },
    ToolResult {
        call_id: String,
        name: String,
        result: ToolResult,
    },
    Reference {
        label: String,
        uri: String,
    },
    Error {
        kind: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub generation_id: Option<String>,
    pub role: MessageRole,
    pub status: MessageStatus,
    pub parts: Vec<MessagePart>,
    pub created_at_ms: i64,
}

/// Phase 17: one member of a swipe group (visible or archived variant).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeVariantSummary {
    pub id: String,
    pub is_active: bool,
    pub status: MessageStatus,
    pub created_at_ms: i64,
}

/// Phase 17: all swipe variants sharing one group, ordered by position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeGroupSummary {
    pub group_id: String,
    pub variants: Vec<SwipeVariantSummary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationStatus {
    Created,
    Generating,
    Completed,
    Cancelled,
    Failed,
    Interrupted,
}

impl GenerationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Generating => "generating",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchResultSource {
    ConversationTitle,
    Character,
    UserMessage,
    AssistantMessage,
}

impl SearchResultSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConversationTitle => "conversation_title",
            Self::Character => "character",
            Self::UserMessage => "user_message",
            Self::AssistantMessage => "assistant_message",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "conversation_title" => Some(Self::ConversationTitle),
            "character" => Some(Self::Character),
            "user_message" => Some(Self::UserMessage),
            "assistant_message" => Some(Self::AssistantMessage),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub conversation_id: String,
    pub message_id: Option<String>,
    pub conversation_title: String,
    pub character_name: Option<String>,
    pub source: SearchResultSource,
    pub snippet: String,
    pub timestamp_ms: i64,
    pub is_archived: bool,
}
