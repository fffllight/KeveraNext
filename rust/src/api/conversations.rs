use super::core::KeveraCore;
use crate::{
    domain::{Conversation, ConversationSummary, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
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
pub struct ConversationSummaryView {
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
    pub last_message_preview: Option<String>,
    pub last_message_preview_code: Option<String>,
    pub last_message_preview_image_count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchResultSourceView {
    ConversationTitle,
    Character,
    UserMessage,
    AssistantMessage,
}

impl From<crate::domain::SearchResultSource> for SearchResultSourceView {
    fn from(source: crate::domain::SearchResultSource) -> Self {
        match source {
            crate::domain::SearchResultSource::ConversationTitle => Self::ConversationTitle,
            crate::domain::SearchResultSource::Character => Self::Character,
            crate::domain::SearchResultSource::UserMessage => Self::UserMessage,
            crate::domain::SearchResultSource::AssistantMessage => Self::AssistantMessage,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResultView {
    pub conversation_id: String,
    pub message_id: Option<String>,
    pub conversation_title: String,
    pub character_name: Option<String>,
    pub source: SearchResultSourceView,
    pub snippet: String,
    pub timestamp_ms: i64,
    pub is_archived: bool,
}

impl From<crate::domain::SearchResult> for SearchResultView {
    fn from(r: crate::domain::SearchResult) -> Self {
        Self {
            conversation_id: r.conversation_id,
            message_id: r.message_id,
            conversation_title: r.conversation_title,
            character_name: r.character_name,
            source: r.source.into(),
            snippet: r.snippet,
            timestamp_ms: r.timestamp_ms,
            is_archived: r.is_archived,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetView {
    pub id: String,
    pub mime_type: String,
    pub byte_size: u64,
    pub width: u32,
    pub height: u32,
    pub display_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePartView {
    pub kind: MessagePartKindView,
    pub text: Option<String>,
    pub reference: Option<String>,
    pub name: Option<String>,
    pub asset_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageView {
    pub id: String,
    pub conversation_id: String,
    pub generation_id: Option<String>,
    /// Latest terminal generation read atomically with parts, including continuation rollback.
    pub terminal_generation_id: Option<String>,
    pub role: MessageRoleView,
    pub status: MessageStatusView,
    pub parts: Vec<MessagePartView>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutationImpactView {
    pub has_tool_activity: bool,
}

impl From<crate::storage::MutationImpact> for MutationImpactView {
    fn from(value: crate::storage::MutationImpact) -> Self {
        Self {
            has_tool_activity: value.has_tool_activity,
        }
    }
}

impl From<Conversation> for ConversationView {
    fn from(value: Conversation) -> Self {
        Self {
            id: value.id,
            title: value.title,
            is_pinned: value.is_pinned,
            is_archived: value.is_archived,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
            last_activity_at_ms: value.last_activity_at_ms,
            character_id: value.character_id,
            persona_id: value.persona_id,
            prompt_preset_id: value.prompt_preset_id,
        }
    }
}

impl From<ConversationSummary> for ConversationSummaryView {
    fn from(value: ConversationSummary) -> Self {
        Self {
            id: value.id,
            title: value.title,
            is_pinned: value.is_pinned,
            is_archived: value.is_archived,
            created_at_ms: value.created_at_ms,
            last_activity_at_ms: value.last_activity_at_ms,
            character_id: value.character_id,
            character_name: value.character_name,
            character_card_image_asset_id: value.character_card_image_asset_id,
            persona_id: value.persona_id,
            persona_name: value.persona_name,
            prompt_preset_id: value.prompt_preset_id,
            prompt_preset_name: value.prompt_preset_name,
            last_message_preview: value.last_message_preview,
            last_message_preview_code: value.last_message_preview_code,
            last_message_preview_image_count: value.last_message_preview_image_count,
        }
    }
}

impl From<Message> for MessageView {
    fn from(value: Message) -> Self {
        Self {
            id: value.id,
            conversation_id: value.conversation_id,
            generation_id: value.generation_id,
            terminal_generation_id: None,
            role: value.role.into(),
            status: value.status.into(),
            parts: value.parts.into_iter().map(Into::into).collect(),
            created_at_ms: value.created_at_ms,
        }
    }
}

fn message_to_view(message: Message, root_dir: &std::path::Path) -> MessageView {
    MessageView {
        id: message.id,
        conversation_id: message.conversation_id,
        generation_id: message.generation_id,
        terminal_generation_id: None,
        role: message.role.into(),
        status: message.status.into(),
        parts: message
            .parts
            .into_iter()
            .flat_map(|part| match part {
                MessagePart::Image {
                    reference,
                    mime_type: _,
                    width: _,
                    height: _,
                    attachment_id,
                } => vec![MessagePartView {
                    kind: MessagePartKindView::Image,
                    text: None,
                    reference: Some(root_dir.join(reference).to_string_lossy().into_owned()),
                    name: None,
                    asset_id: Some(attachment_id),
                }],
                MessagePart::ToolResult {
                    name,
                    result: crate::tool::ToolResult::Success { attachments, .. },
                    ..
                } => {
                    let mut views = vec![MessagePartView {
                        kind: MessagePartKindView::ToolResult,
                        text: None,
                        reference: None,
                        name: Some(name),
                        asset_id: None,
                    }];
                    views.extend(
                        attachments
                            .into_iter()
                            .filter(|attachment| attachment.mime_type.starts_with("image/"))
                            .map(|attachment| MessagePartView {
                                kind: MessagePartKindView::Image,
                                text: None,
                                reference: Some(
                                    root_dir
                                        .join(crate::asset::tool_attachment_relative_path(
                                            &attachment,
                                        ))
                                        .to_string_lossy()
                                        .into_owned(),
                                ),
                                name: None,
                                asset_id: Some(attachment.attachment_id),
                            }),
                    );
                    views
                }
                other => vec![other.into()],
            })
            .collect(),
        created_at_ms: message.created_at_ms,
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
            MessagePart::Image {
                reference,
                attachment_id,
                ..
            } => Self {
                kind: MessagePartKindView::Image,
                text: None,
                reference: Some(reference),
                name: None,
                asset_id: Some(attachment_id),
            },
            MessagePart::File {
                reference, name, ..
            } => Self {
                kind: MessagePartKindView::File,
                text: None,
                reference: Some(reference),
                name: Some(name),
                asset_id: None,
            },
            MessagePart::ToolCall { call } => Self {
                kind: MessagePartKindView::ToolCall,
                text: None,
                reference: None,
                name: Some(call.name),
                asset_id: None,
            },
            MessagePart::ToolResult { name, .. } => Self {
                kind: MessagePartKindView::ToolResult,
                text: None,
                reference: None,
                name: Some(name),
                asset_id: None,
            },
            MessagePart::Reference { label, uri } => Self {
                kind: MessagePartKindView::Reference,
                text: Some(label),
                reference: Some(uri),
                name: None,
                asset_id: None,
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
            asset_id: None,
        }
    }
}

impl KeveraCore {
    pub fn create_conversation(
        &self,
        title: String,
        auto_title: Option<bool>,
    ) -> Result<ConversationView, CoreError> {
        self.inner
            .storage
            .create_conversation_with_profile(&title, None, None, None, auto_title.unwrap_or(false))
            .map(Into::into)
    }

    /// Starts a new conversation from the visible transcript up to `message_id`.
    pub fn branch_conversation(
        &self,
        conversation_id: String,
        message_id: String,
        title: String,
    ) -> Result<ConversationView, CoreError> {
        self.inner
            .branch_conversation(&conversation_id, &message_id, &title)
            .map(Into::into)
    }

    pub fn update_conversation_profile(
        &self,
        conversation_id: String,
        character_id: Option<String>,
        persona_id: Option<String>,
        prompt_preset_id: String,
    ) -> Result<(), CoreError> {
        self.inner.update_conversation_profile(
            &conversation_id,
            character_id.as_deref(),
            persona_id.as_deref(),
            &prompt_preset_id,
        )
    }

    pub fn rename_conversation(
        &self,
        conversation_id: String,
        title: String,
    ) -> Result<(), CoreError> {
        self.inner.rename_conversation(&conversation_id, &title)
    }

    pub fn set_conversation_pinned(
        &self,
        conversation_id: String,
        pinned: bool,
    ) -> Result<(), CoreError> {
        self.inner.set_conversation_pinned(&conversation_id, pinned)
    }

    pub fn set_conversation_archived(
        &self,
        conversation_id: String,
        archived: bool,
    ) -> Result<(), CoreError> {
        self.inner
            .set_conversation_archived(&conversation_id, archived)
    }

    pub fn delete_conversation(&self, conversation_id: String) -> Result<(), CoreError> {
        self.inner.delete_conversation(&conversation_id)
    }

    pub fn list_conversations(&self) -> Result<Vec<ConversationView>, CoreError> {
        self.inner
            .storage
            .list_conversations()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn list_conversation_summaries(
        &self,
        archived: bool,
    ) -> Result<Vec<ConversationSummaryView>, CoreError> {
        self.inner
            .list_conversation_summaries(archived)
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn search(
        &self,
        query: String,
        limit: Option<u32>,
    ) -> Result<Vec<SearchResultView>, CoreError> {
        self.inner
            .storage
            .search(&query, limit)
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn load_messages(&self, conversation_id: String) -> Result<Vec<MessageView>, CoreError> {
        let root_dir = self.inner.storage.root_dir();
        self.inner
            .storage
            .load_messages_with_terminal_generations(&conversation_id)
            .map(|items| {
                items
                    .into_iter()
                    .map(|(msg, terminal_generation_id)| {
                        let mut view = message_to_view(msg, root_dir);
                        view.terminal_generation_id = terminal_generation_id;
                        view
                    })
                    .collect()
            })
    }

    pub fn get_asset(&self, id: String) -> Result<Option<AssetView>, CoreError> {
        match self.inner.storage.get_asset(&id)? {
            Some(asset) => {
                let display_path = self.inner.storage.resolve_asset_file(&asset.id)?;
                Ok(Some(AssetView {
                    id: asset.id,
                    mime_type: asset.mime_type,
                    byte_size: asset.byte_size,
                    width: asset.width,
                    height: asset.height,
                    display_path: display_path.to_string_lossy().into_owned(),
                }))
            }
            None => Ok(None),
        }
    }

    pub fn inspect_mutation_impact(
        &self,
        conversation_id: String,
        from_message_id: Option<String>,
    ) -> Result<MutationImpactView, CoreError> {
        self.inner
            .inspect_mutation_impact(&conversation_id, from_message_id.as_deref())
            .map(Into::into)
    }
}
