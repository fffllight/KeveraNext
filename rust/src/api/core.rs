use std::{path::PathBuf, sync::Arc};

pub use crate::moments::domain::{
    MomentAuthorView, MomentJobStepView, MomentJobView, MomentPostView, MomentReactionView,
    MomentWatchEvent,
};
use crate::{
    domain::{Conversation, ConversationSummary, Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    frb_generated::StreamSink,
    generation::{CoreInner, ProviderKind, ProviderSummary},
    moments::{
        domain::MomentPost,
        queue::MomentRunner,
        settings::{BanterLevel, ImageToolPreset, MomentSettings, ProviderPreset},
        storage::{load_business_setting, save_business_setting},
    },
    prompt::{
        Character, CustomPromptModule, ExampleDialogueRole, ExampleDialogueTurn, LayoutEntryKind,
        Persona, PromptInspectionEntry, PromptLayoutEntry, PromptModulePlacement, PromptModuleRole,
        PromptPreset, PromptPresetSummary, PromptSource,
    },
    provider::CanonicalMessageRole,
    storage::Storage,
};
use rusqlite::OptionalExtension;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProviderPresetView {
    pub kind: String,
    pub base_url: Option<String>,
    pub api_key: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub profile_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImageToolPresetView {
    pub server_id: String,
    pub tool_name: String,
    pub arguments_json: String,
}

impl TryFrom<ImageToolPresetView> for ImageToolPreset {
    type Error = CoreError;

    fn try_from(view: ImageToolPresetView) -> Result<Self, Self::Error> {
        let preset = Self {
            server_id: view.server_id,
            tool_name: view.tool_name,
            arguments: serde_json::from_str(&view.arguments_json).map_err(|error| {
                CoreError::invalid_input(format!("Image tool arguments are invalid JSON: {error}"))
            })?,
        };
        preset.validate()?;
        Ok(preset)
    }
}

impl From<ImageToolPreset> for ImageToolPresetView {
    fn from(preset: ImageToolPreset) -> Self {
        Self {
            server_id: preset.server_id,
            tool_name: preset.tool_name,
            arguments_json: preset.arguments.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpToolView {
    pub name: String,
    pub description: String,
    pub input_schema_json: String,
    pub suggested_arguments_json: String,
}

fn suggest_image_arguments(schema: &serde_json::Value) -> serde_json::Value {
    const PROMPT_KEYS: &[&str] = &[
        "prompt",
        "positive_prompt",
        "description",
        "text",
        "query",
        "input",
    ];
    let properties = schema
        .get("properties")
        .and_then(serde_json::Value::as_object);
    let prompt_key = properties
        .and_then(|properties| {
            PROMPT_KEYS
                .iter()
                .find(|key| properties.contains_key(**key))
                .copied()
                .or_else(|| {
                    schema
                        .get("required")
                        .and_then(serde_json::Value::as_array)
                        .and_then(|required| {
                            required
                                .iter()
                                .filter_map(serde_json::Value::as_str)
                                .find(|key| {
                                    properties
                                        .get(*key)
                                        .and_then(|value| value.get("type"))
                                        .and_then(serde_json::Value::as_str)
                                        == Some("string")
                                })
                        })
                })
        })
        .unwrap_or("prompt");
    serde_json::json!({prompt_key: crate::moments::settings::IMAGE_PROMPT_PLACEHOLDER})
}

impl From<ProviderPreset> for ProviderPresetView {
    fn from(p: ProviderPreset) -> Self {
        Self {
            kind: p.kind,
            base_url: p.base_url,
            api_key: p.api_key,
            model: p.model,
            allow_insecure_http: p.allow_insecure_http,
            profile_id: p.profile_id,
        }
    }
}

impl From<ProviderPresetView> for ProviderPreset {
    fn from(p: ProviderPresetView) -> Self {
        Self {
            kind: p.kind,
            base_url: p.base_url,
            api_key: p.api_key,
            model: p.model,
            allow_insecure_http: p.allow_insecure_http,
            profile_id: p.profile_id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScanReportView {
    pub scanned_messages: usize,
    pub materialized_images: usize,
    pub failed_images: usize,
}

impl From<crate::storage::album::ScanReport> for ScanReportView {
    fn from(r: crate::storage::album::ScanReport) -> Self {
        Self {
            scanned_messages: r.scanned_messages,
            materialized_images: r.materialized_images,
            failed_images: r.failed_images,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MomentSettingsView {
    pub model_preset: Option<ProviderPresetView>,
    pub image_tool: Option<ImageToolPresetView>,
    pub post_prompt: String,
    pub comment_prompt: String,
    pub reply_prompt: String,
    pub outreach_prompt: String,
    pub auto_reply: bool,
    pub stagger_enabled: bool,
    pub pull_to_post: bool,
    pub banter_level: String,
    pub concurrency: u32,
    pub user_display_name: String,
}

impl From<MomentSettings> for MomentSettingsView {
    fn from(s: MomentSettings) -> Self {
        Self {
            model_preset: s.model_preset.map(Into::into),
            image_tool: s.image_tool.map(Into::into),
            post_prompt: s.post_prompt,
            comment_prompt: s.comment_prompt,
            reply_prompt: s.reply_prompt,
            outreach_prompt: s.outreach_prompt,
            auto_reply: s.auto_reply,
            stagger_enabled: s.stagger_enabled,
            pull_to_post: s.pull_to_post,
            banter_level: match s.banter_level {
                BanterLevel::Off => "off".to_owned(),
                BanterLevel::Normal => "normal".to_owned(),
                BanterLevel::Lively => "lively".to_owned(),
            },
            concurrency: s.concurrency,
            user_display_name: s.user_display_name,
        }
    }
}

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
pub struct CharacterView {
    pub id: String,
    pub name: String,
    pub definition: String,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    pub card_image_asset_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonaView {
    pub id: String,
    pub name: String,
    pub content: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetSummaryView {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetInput {
    pub name: String,
    pub system_prompt: String,
    pub scenario: String,
    pub example_dialogue: Vec<ExampleDialogueTurnInput>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetView {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    pub scenario: String,
    pub example_dialogue: Vec<ExampleDialogueTurnView>,
    pub custom_modules: Vec<CustomPromptModuleView>,
    pub layout: Vec<PromptLayoutEntryView>,
    pub is_default: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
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

/// Phase 17: one swipe variant (visible or archived) of a reply slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeVariantView {
    pub id: String,
    pub is_active: bool,
    pub status: MessageStatusView,
    pub created_at_ms: i64,
}

/// Phase 17: all swipe variants of one reply slot, ordered oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwipeGroupView {
    pub group_id: String,
    pub variants: Vec<SwipeVariantView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExampleDialogueRoleView {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExampleDialogueTurnInput {
    pub role: ExampleDialogueRoleView,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExampleDialogueTurnView {
    pub role: ExampleDialogueRoleView,
    pub content: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptModuleRoleView {
    System,
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptModulePlacementView {
    Relative,
    InChat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutEntryKindView {
    Anchor,
    Module,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptLayoutEntryView {
    pub entry_kind: LayoutEntryKindView,
    pub entry_id: String,
    pub position: i64,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomPromptModuleView {
    pub interop: Option<super::interop::PromptInteropView>,
    pub id: String,
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub order: u32,
    pub role: PromptModuleRoleView,
    pub placement: PromptModulePlacementView,
    pub injection_depth: u32,
    pub triggers: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptMessageRoleView {
    System,
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptInspectionEntryView {
    pub role: PromptMessageRoleView,
    pub source: String,
    pub source_name: Option<String>,
    pub scene_snapshot_id: Option<String>,
    pub scene_anchor_message_id: Option<String>,
    pub content: String,
    pub estimated_tokens: u64,
    pub dropped_message_count: Option<u32>,
    pub dropped_estimated_tokens: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptInspectionView {
    pub entries: Vec<PromptInspectionEntryView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumBucketView {
    pub character_id: Option<String>,
    pub character_name: String,
    pub cover_asset_id: String,
    pub photo_count: u32,
    pub latest_photo_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumPhotoView {
    pub asset_id: String,
    pub conversation_id: String,
    pub message_id: String,
    pub taken_at_ms: i64,
    pub display_title: String,
    pub prompt: Option<String>,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub is_favorite: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStateView {
    Running,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationEvent {
    ContextSummaryFailed {
        generation_id: String,
        error: CoreError,
    },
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
        /// Whether this generation reached a durably committed terminal state.
        terminal_persisted: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerationSnapshot {
    pub terminal_persisted: bool,
    pub revision: u64,
    pub generation_id: String,
    pub conversation_id: String,
    pub assistant_message_id: String,
    pub operation: String,
    pub status: String,
    pub phase: String,
    pub text: String,
    pub reasoning: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub tool_run_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_state: Option<ToolStateView>,
    pub error: Option<CoreError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationWatchUpdate {
    Snapshot {
        revision: u64,
        generations: Vec<GenerationSnapshot>,
    },
    Event {
        revision: u64,
        conversation_id: String,
        event: GenerationEvent,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// "adaptive" | "balanced"
    pub refresh_rate_mode: String,
    /// "system" | "light" | "dark"
    pub theme_mode: String,
    /// "system" | "zh_Hans" | "en"
    pub locale: String,
    pub markdown_user: bool,
    pub markdown_reasoning: bool,
    pub markdown_assistant: bool,
    pub auto_collapse_code_block: bool,
    pub auto_collapse_code_block_lines: i64,
    pub code_block_wrap: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            refresh_rate_mode: "adaptive".to_string(),
            theme_mode: "system".to_string(),
            locale: "system".to_string(),
            markdown_user: true,
            markdown_assistant: true,
            // KeveraNext 现状：reasoning 正文是纯文本，故默认 false 保持现状
            markdown_reasoning: false,
            auto_collapse_code_block: false,
            auto_collapse_code_block_lines: 2,
            code_block_wrap: false,
        }
    }
}

const BUSINESS_KEY_DISPLAY: &str = "ui.display";

fn validate_provider_profile_base_url(
    kind: ProviderKindView,
    base_url: &str,
    allow_insecure_http: bool,
) -> Result<(), CoreError> {
    let base_url = base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return if kind == ProviderKindView::Gemini {
            Ok(())
        } else {
            Err(CoreError::invalid_input("Base URL is required."))
        };
    }
    let parsed = reqwest::Url::parse(base_url)
        .map_err(|e| CoreError::invalid_input(format!("Provider base URL is invalid: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CoreError::invalid_input(
            "Provider base URL must be an HTTP(S) API root without a query or fragment.",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::invalid_input(
            "Provider base URL cannot contain credentials.",
        ));
    }
    if parsed.scheme() == "http" && !allow_insecure_http {
        return Err(CoreError::invalid_input(
            "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
        ));
    }
    Ok(())
}

fn validate_moment_provider_preset(preset: &ProviderPreset) -> Result<(), CoreError> {
    let kind = match preset.kind.as_str() {
        "openai_compatible" => ProviderKindView::OpenAiCompatible,
        "gemini" => ProviderKindView::Gemini,
        "claude" => ProviderKindView::Claude,
        other => {
            return Err(CoreError::invalid_input(format!(
                "Unknown provider preset kind: {other}"
            )));
        }
    };
    if let Some(base_url) = &preset.base_url {
        validate_provider_profile_base_url(kind, base_url, preset.allow_insecure_http)?;
    }
    Ok(())
}

// --- Scene State DTOs ---

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentStateView {
    pub location: Option<String>,
    pub time: Option<String>,
    pub weather: Option<String>,
    pub situation: Option<String>,
}

impl From<crate::scene_state::EnvironmentState> for EnvironmentStateView {
    fn from(e: crate::scene_state::EnvironmentState) -> Self {
        Self {
            location: e.location,
            time: e.time,
            weather: e.weather,
            situation: e.situation,
        }
    }
}

impl From<EnvironmentStateView> for crate::scene_state::EnvironmentState {
    fn from(v: EnvironmentStateView) -> Self {
        Self {
            location: v.location,
            time: v.time,
            weather: v.weather,
            situation: v.situation,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AffectStateView {
    pub valence: i32,
    pub arousal: i32,
    pub stress: i32,
    pub control: i32,
    pub openness: i32,
}

impl From<crate::scene_state::AffectState> for AffectStateView {
    fn from(a: crate::scene_state::AffectState) -> Self {
        Self {
            valence: a.valence,
            arousal: a.arousal,
            stress: a.stress,
            control: a.control,
            openness: a.openness,
        }
    }
}

impl From<AffectStateView> for crate::scene_state::AffectState {
    fn from(v: AffectStateView) -> Self {
        Self {
            valence: v.valence,
            arousal: v.arousal,
            stress: v.stress,
            control: v.control,
            openness: v.openness,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CharacterRuntimeStateView {
    pub character_id: String,
    pub present: bool,
    pub location: Option<String>,
    pub outfit: Option<String>,
    pub pose: Option<String>,
    pub action: Option<String>,
    pub expression: Option<String>,
    pub physical_state: Option<String>,
    pub mental_context: Option<String>,
    pub held_items: Vec<String>,
    pub affect: AffectStateView,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomVariableView {
    pub key: String,
    pub type_name: String,
    pub string_value: Option<String>,
    pub number_value: Option<f64>,
    pub integer_value: Option<i64>,
    pub bool_value: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateView {
    pub scene: EnvironmentStateView,
    pub characters: Vec<CharacterRuntimeStateView>,
    pub variables: Vec<CustomVariableView>,
    pub locked_fields: Vec<String>,
}

impl From<crate::scene_state::SceneState> for SceneStateView {
    fn from(s: crate::scene_state::SceneState) -> Self {
        let mut characters: Vec<CharacterRuntimeStateView> = s
            .characters
            .into_iter()
            .map(|(cid, c)| CharacterRuntimeStateView {
                character_id: cid,
                present: c.present,
                location: c.location,
                outfit: c.outfit,
                pose: c.pose,
                action: c.action,
                expression: c.expression,
                physical_state: c.physical_state,
                mental_context: c.mental_context,
                held_items: c.held_items,
                affect: c.affect.into(),
            })
            .collect();
        characters.sort_by(|a, b| a.character_id.cmp(&b.character_id));

        let mut variables: Vec<CustomVariableView> = s
            .variables
            .into_iter()
            .map(|(key, val)| match val {
                crate::scene_state::CustomVariableValue::String(s) => CustomVariableView {
                    key,
                    type_name: "string".to_owned(),
                    string_value: Some(s),
                    number_value: None,
                    integer_value: None,
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Number(n) => CustomVariableView {
                    key,
                    type_name: "number".to_owned(),
                    string_value: None,
                    number_value: Some(n),
                    integer_value: None,
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Integer(i) => CustomVariableView {
                    key,
                    type_name: "integer".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: Some(i),
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Bool(b) => CustomVariableView {
                    key,
                    type_name: "bool".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: None,
                    bool_value: Some(b),
                },
            })
            .collect();
        variables.sort_by(|a, b| a.key.cmp(&b.key));

        let mut locked_fields: Vec<String> = s.locked_fields.into_iter().collect();
        locked_fields.sort();

        Self {
            scene: s.scene.into(),
            characters,
            variables,
            locked_fields,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateInput {
    pub scene: EnvironmentStateView,
    pub characters: Vec<CharacterRuntimeStateView>,
    pub variables: Vec<CustomVariableView>,
    pub locked_fields: Vec<String>,
}

impl TryFrom<SceneStateInput> for crate::scene_state::SceneState {
    type Error = CoreError;

    fn try_from(input: SceneStateInput) -> Result<Self, Self::Error> {
        let mut characters = std::collections::HashMap::new();
        for c in input.characters {
            let character_id = c.character_id;
            if characters.contains_key(&character_id) {
                return Err(CoreError::invalid_input(format!(
                    "Duplicate Scene State character ID '{character_id}'."
                )));
            }
            characters.insert(
                character_id,
                crate::scene_state::CharacterRuntimeState {
                    present: c.present,
                    location: c.location,
                    outfit: c.outfit,
                    pose: c.pose,
                    action: c.action,
                    expression: c.expression,
                    physical_state: c.physical_state,
                    mental_context: c.mental_context,
                    held_items: c.held_items,
                    affect: c.affect.into(),
                },
            );
        }
        let mut variables = std::collections::HashMap::new();
        for v in input.variables {
            let val = match v.type_name.as_str() {
                "string" => crate::scene_state::CustomVariableValue::String(
                    v.string_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its string value.",
                            v.key
                        ))
                    })?,
                ),
                "number" => crate::scene_state::CustomVariableValue::Number(
                    v.number_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its number value.",
                            v.key
                        ))
                    })?,
                ),
                "integer" => crate::scene_state::CustomVariableValue::Integer(
                    v.integer_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its integer value.",
                            v.key
                        ))
                    })?,
                ),
                "bool" => crate::scene_state::CustomVariableValue::Bool(v.bool_value.ok_or_else(
                    || {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its boolean value.",
                            v.key
                        ))
                    },
                )?),
                type_name => {
                    return Err(CoreError::invalid_input(format!(
                        "Custom variable '{}' has unsupported type '{type_name}'.",
                        v.key
                    )));
                }
            };
            if variables.insert(v.key.clone(), val).is_some() {
                return Err(CoreError::invalid_input(format!(
                    "Duplicate custom variable key '{}'.",
                    v.key
                )));
            }
        }
        let locked_fields = input
            .locked_fields
            .into_iter()
            .map(|path| crate::scene_state::normalize_path(&path))
            .collect();

        Ok(Self {
            scene: input.scene.into(),
            characters,
            variables,
            locked_fields,
        })
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateSnapshotView {
    pub id: String,
    pub conversation_id: String,
    pub parent_snapshot_id: Option<String>,
    pub anchor_message_id: Option<String>,
    pub revision: i64,
    pub state: SceneStateView,
    pub created_at_ms: i64,
}

impl From<crate::scene_state::SceneStateSnapshot> for SceneStateSnapshotView {
    fn from(s: crate::scene_state::SceneStateSnapshot) -> Self {
        Self {
            id: s.id,
            conversation_id: s.conversation_id,
            parent_snapshot_id: s.parent_snapshot_id,
            anchor_message_id: s.anchor_message_id,
            revision: s.revision,
            state: s.state.into(),
            created_at_ms: s.created_at_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateChangeView {
    pub path: String,
    pub label: String,
    pub old_value: String,
    pub new_value: String,
}

impl From<crate::scene_state::SceneStateChange> for SceneStateChangeView {
    fn from(c: crate::scene_state::SceneStateChange) -> Self {
        Self {
            path: c.path,
            label: c.label,
            old_value: c.old_value,
            new_value: c.new_value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateSettingsView {
    pub enabled: bool,
    pub allow_model_updates: bool,
    pub inject_into_prompt: bool,
    pub show_state_changes: bool,
}

impl From<crate::scene_state::SceneStateSettings> for SceneStateSettingsView {
    fn from(s: crate::scene_state::SceneStateSettings) -> Self {
        Self {
            enabled: s.enabled,
            allow_model_updates: s.allow_model_updates,
            inject_into_prompt: s.inject_into_prompt,
            show_state_changes: s.show_state_changes,
        }
    }
}

impl From<SceneStateSettingsView> for crate::scene_state::SceneStateSettings {
    fn from(v: SceneStateSettingsView) -> Self {
        Self {
            enabled: v.enabled,
            allow_model_updates: v.allow_model_updates,
            inject_into_prompt: v.inject_into_prompt,
            show_state_changes: v.show_state_changes,
        }
    }
}

#[flutter_rust_bridge::frb(opaque)]
pub struct KeveraCore {
    pub(crate) inner: Arc<CoreInner>,
    moment_runner: Arc<MomentRunner>,
}

impl KeveraCore {
    pub(crate) fn core_inner(&self) -> &CoreInner {
        &self.inner
    }

    fn moment_queue_context(&self) -> Result<(MomentSettings, String), CoreError> {
        let settings = {
            let conn = self.inner.storage.lock()?;
            crate::moments::storage::load_settings(&conn)?
        };
        let (_, model) =
            crate::moments::engine::resolve_provider(&self.inner, settings.model_preset.as_ref())?;
        Ok((settings, model))
    }

    pub fn open(data_directory: String, enable_debug_tools: bool) -> Result<Self, CoreError> {
        let path = PathBuf::from(data_directory);
        if path.as_os_str().is_empty() {
            return Err(CoreError::invalid_input("Data directory cannot be empty."));
        }
        let inner = Arc::new(CoreInner::new_with_debug_tools(
            Storage::open(path)?,
            enable_debug_tools,
        )?);
        let moment_runner = Arc::new(MomentRunner::new(Arc::clone(&inner)));
        Ok(Self {
            inner,
            moment_runner,
        })
    }

    pub fn start_moment_runner(&self) {
        self.moment_runner.start();
    }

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

    pub fn create_conversation_with_profile(
        &self,
        title: String,
        character_id: Option<String>,
        persona_id: Option<String>,
        prompt_preset_id: Option<String>,
        auto_title: Option<bool>,
    ) -> Result<ConversationView, CoreError> {
        self.inner
            .storage
            .create_conversation_with_profile(
                &title,
                character_id.as_deref(),
                persona_id.as_deref(),
                prompt_preset_id.as_deref(),
                auto_title.unwrap_or(false),
            )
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

    // --- Character CRUD ---
    pub fn create_character(
        &self,
        name: String,
        definition: String,
    ) -> Result<CharacterView, CoreError> {
        self.inner
            .storage
            .create_character(&name, &definition)
            .map(Into::into)
    }

    pub fn list_characters(&self) -> Result<Vec<CharacterView>, CoreError> {
        self.inner
            .storage
            .list_characters()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn get_character(&self, id: String) -> Result<Option<CharacterView>, CoreError> {
        self.inner
            .storage
            .get_character(&id)
            .map(|opt| opt.map(Into::into))
    }

    pub fn update_character(
        &self,
        id: String,
        name: String,
        definition: String,
    ) -> Result<CharacterView, CoreError> {
        self.inner
            .storage
            .update_character(&id, &name, &definition)
            .map(Into::into)
    }

    pub fn update_character_full(
        &self,
        id: String,
        name: String,
        definition: String,
        first_message: Option<String>,
        alternate_greetings: Vec<String>,
    ) -> Result<CharacterView, CoreError> {
        self.inner
            .storage
            .update_character_full(&id, &name, &definition, first_message, alternate_greetings)
            .map(Into::into)
    }

    pub fn set_character_image_asset_id(
        &self,
        id: String,
        asset_id: Option<String>,
    ) -> Result<(), CoreError> {
        self.inner
            .storage
            .set_character_image_asset_id(&id, asset_id.as_deref())
    }

    pub fn duplicate_character(&self, id: String) -> Result<CharacterView, CoreError> {
        self.inner.storage.duplicate_character(&id).map(Into::into)
    }

    pub fn delete_character(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_character(&id)
    }

    /// Imports a character card from raw JSON or PNG bytes. The container
    /// format is detected from the PNG magic bytes, so callers do not need to
    /// know (or guess from file extensions) which format they are holding.
    pub fn import_character_card(&self, bytes: Vec<u8>) -> Result<CharacterView, CoreError> {
        let card_format = if bytes.starts_with(&crate::card::png_text::PNG_SIGNATURE) {
            crate::card::import::CardFileFormat::Png
        } else {
            crate::card::import::CardFileFormat::Json
        };
        let result =
            crate::card::import::import_character_card(&self.inner.storage, &bytes, card_format)?;
        let character = self
            .inner
            .storage
            .get_character(&result.character_id)?
            .ok_or_else(|| CoreError::not_found("Imported character could not be found."))?;
        Ok(character.into())
    }

    pub fn export_character_card(
        &self,
        id: String,
        format: String,
        dest_path: String,
    ) -> Result<(), CoreError> {
        let card_format = match format.to_ascii_lowercase().trim() {
            "png" | ".png" | "image/png" => crate::card::import::CardFileFormat::Png,
            "json" | ".json" | "application/json" => crate::card::import::CardFileFormat::Json,
            other => {
                return Err(CoreError::invalid_input(format!(
                    "Unsupported card format '{other}', expected JSON or PNG"
                )));
            }
        };
        crate::card::export::export_character_card(
            &self.inner.storage,
            &id,
            card_format,
            std::path::Path::new(&dest_path),
        )
    }

    // --- Persona CRUD ---
    pub fn create_persona(&self, name: String, content: String) -> Result<PersonaView, CoreError> {
        self.inner
            .storage
            .create_persona(&name, &content)
            .map(Into::into)
    }

    pub fn list_personas(&self) -> Result<Vec<PersonaView>, CoreError> {
        self.inner
            .storage
            .list_personas()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn get_persona(&self, id: String) -> Result<Option<PersonaView>, CoreError> {
        self.inner
            .storage
            .get_persona(&id)
            .map(|opt| opt.map(Into::into))
    }

    pub fn update_persona(
        &self,
        id: String,
        name: String,
        content: String,
    ) -> Result<PersonaView, CoreError> {
        self.inner
            .storage
            .update_persona(&id, &name, &content)
            .map(Into::into)
    }

    pub fn duplicate_persona(&self, id: String) -> Result<PersonaView, CoreError> {
        self.inner.storage.duplicate_persona(&id).map(Into::into)
    }

    pub fn delete_persona(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_persona(&id)
    }

    // --- Prompt Preset CRUD ---
    pub fn create_prompt_preset(
        &self,
        input: PromptPresetInput,
    ) -> Result<PromptPresetView, CoreError> {
        let example_dialogue: Vec<ExampleDialogueTurn> = input
            .example_dialogue
            .into_iter()
            .map(|turn| ExampleDialogueTurn {
                role: turn.role.into(),
                content: turn.content,
            })
            .collect();
        self.inner
            .storage
            .create_prompt_preset(
                &input.name,
                &input.system_prompt,
                &input.scenario,
                &example_dialogue,
            )
            .map(Into::into)
    }

    pub fn list_prompt_presets(&self) -> Result<Vec<PromptPresetSummaryView>, CoreError> {
        self.inner
            .storage
            .list_prompt_presets()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn get_prompt_preset(&self, id: String) -> Result<Option<PromptPresetView>, CoreError> {
        self.inner
            .storage
            .get_prompt_preset(&id)
            .map(|opt| opt.map(Into::into))
    }

    pub fn update_prompt_preset(
        &self,
        id: String,
        input: PromptPresetInput,
    ) -> Result<PromptPresetView, CoreError> {
        let example_dialogue: Vec<ExampleDialogueTurn> = input
            .example_dialogue
            .into_iter()
            .map(|turn| ExampleDialogueTurn {
                role: turn.role.into(),
                content: turn.content,
            })
            .collect();
        self.inner
            .storage
            .update_prompt_preset_fields(
                &id,
                &input.name,
                &input.system_prompt,
                &input.scenario,
                &example_dialogue,
            )
            .map(Into::into)
    }

    pub fn duplicate_prompt_preset(&self, id: String) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .duplicate_prompt_preset(&id)
            .map(Into::into)
    }

    pub fn delete_prompt_preset(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_prompt_preset(&id)
    }

    pub fn add_custom_prompt_to_preset(
        &self,
        preset_id: String,
        name: String,
        content: String,
    ) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .add_custom_prompt_to_preset(&preset_id, &name, &content)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn update_custom_prompt_in_preset(
        &self,
        preset_id: String,
        module_id: String,
        name: String,
        content: String,
        enabled: bool,
    ) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .update_custom_prompt_in_preset(&preset_id, &module_id, &name, &content, enabled)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn delete_custom_prompt_from_preset(
        &self,
        preset_id: String,
        module_id: String,
    ) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .delete_custom_prompt_from_preset(&preset_id, &module_id)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn reorder_custom_prompts_in_preset(
        &self,
        preset_id: String,
        ordered_ids: Vec<String>,
    ) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .reorder_custom_prompts_in_preset(&preset_id, &ordered_ids)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_custom_prompt_to_preset_v2(
        &self,
        preset_id: String,
        name: String,
        content: String,
        role: PromptModuleRoleView,
        placement: PromptModulePlacementView,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_role = match role {
            PromptModuleRoleView::User => crate::prompt::PromptModuleRole::User,
            PromptModuleRoleView::Assistant => crate::prompt::PromptModuleRole::Assistant,
            PromptModuleRoleView::System => crate::prompt::PromptModuleRole::System,
        };
        let domain_placement = match placement {
            PromptModulePlacementView::InChat => crate::prompt::PromptModulePlacement::InChat,
            PromptModulePlacementView::Relative => crate::prompt::PromptModulePlacement::Relative,
        };
        self.inner.storage.add_custom_prompt_to_preset_v2(
            &preset_id,
            &name,
            &content,
            domain_role,
            domain_placement,
            injection_depth,
            triggers,
        )?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_custom_prompt_in_preset_v2(
        &self,
        preset_id: String,
        module_id: String,
        name: String,
        content: String,
        enabled: bool,
        role: PromptModuleRoleView,
        placement: PromptModulePlacementView,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_role = match role {
            PromptModuleRoleView::User => crate::prompt::PromptModuleRole::User,
            PromptModuleRoleView::Assistant => crate::prompt::PromptModuleRole::Assistant,
            PromptModuleRoleView::System => crate::prompt::PromptModuleRole::System,
        };
        let domain_placement = match placement {
            PromptModulePlacementView::InChat => crate::prompt::PromptModulePlacement::InChat,
            PromptModulePlacementView::Relative => crate::prompt::PromptModulePlacement::Relative,
        };
        self.inner.storage.update_custom_prompt_in_preset_v2(
            &preset_id,
            &module_id,
            &name,
            &content,
            enabled,
            domain_role,
            domain_placement,
            injection_depth,
            triggers,
        )?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn reorder_prompt_preset_layout(
        &self,
        preset_id: String,
        ordered_entries: Vec<PromptLayoutEntryView>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_entries = ordered_entries
            .into_iter()
            .map(|e| {
                let kind = match e.entry_kind {
                    LayoutEntryKindView::Anchor => crate::prompt::LayoutEntryKind::Anchor,
                    LayoutEntryKindView::Module => crate::prompt::LayoutEntryKind::Module,
                };
                (kind, e.entry_id)
            })
            .collect::<Vec<_>>();
        self.inner
            .storage
            .reorder_prompt_preset_layout(&preset_id, &domain_entries)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn toggle_layout_entry(
        &self,
        preset_id: String,
        entry_kind: LayoutEntryKindView,
        entry_id: String,
        enabled: bool,
    ) -> Result<PromptPresetView, CoreError> {
        let kind = match entry_kind {
            LayoutEntryKindView::Anchor => crate::prompt::LayoutEntryKind::Anchor,
            LayoutEntryKindView::Module => crate::prompt::LayoutEntryKind::Module,
        };
        self.inner
            .storage
            .toggle_layout_entry(&preset_id, kind, &entry_id, enabled)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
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

    // --- Album APIs ---
    pub fn album_buckets(&self) -> Result<Vec<AlbumBucketView>, CoreError> {
        let buckets = self.inner.storage.album_buckets()?;
        Ok(buckets.into_iter().map(Into::into).collect())
    }

    pub fn album_favorite_bucket(&self) -> Result<Option<AlbumBucketView>, CoreError> {
        let bucket = self.inner.storage.album_favorite_bucket()?;
        Ok(bucket.map(Into::into))
    }

    pub fn album_photos(
        &self,
        character_id: Option<String>,
    ) -> Result<Vec<AlbumPhotoView>, CoreError> {
        let photos = self.inner.storage.album_photos(character_id.as_deref())?;
        Ok(photos.into_iter().map(Into::into).collect())
    }

    pub fn album_favorite_photos(&self) -> Result<Vec<AlbumPhotoView>, CoreError> {
        let photos = self.inner.storage.album_favorite_photos()?;
        Ok(photos.into_iter().map(Into::into).collect())
    }

    pub fn set_album_asset_favorite(
        &self,
        asset_id: String,
        favorite: bool,
    ) -> Result<(), CoreError> {
        self.inner
            .storage
            .set_album_asset_favorite(&asset_id, favorite)
    }

    pub fn set_album_asset_hidden(&self, asset_id: String, hidden: bool) -> Result<(), CoreError> {
        self.inner.storage.set_album_asset_hidden(&asset_id, hidden)
    }

    pub fn open_album_asset(&self, asset_id: String) -> Result<Vec<u8>, CoreError> {
        let path = self.inner.storage.resolve_asset_file(&asset_id)?;
        std::fs::read(&path)
            .map_err(|e| CoreError::internal(format!("Failed to read asset {asset_id}: {e}")))
    }

    pub fn scan_unmaterialized_tool_images(&self) -> Result<ScanReportView, CoreError> {
        let report = self.inner.storage.scan_unmaterialized_tool_images()?;
        Ok(report.into())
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

    pub fn provider_summary(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.provider_summary().map(Into::into)
    }

    pub fn clear_active_provider(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.clear_active_provider().map(Into::into)
    }

    pub fn list_provider_profiles(&self) -> Result<Vec<ProviderProfileView>, CoreError> {
        let rows = self.inner.storage.list_provider_profiles()?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        rows.into_iter()
            .map(|row| {
                let is_active = active_id.as_deref() == Some(&row.id);
                let kind = match row.kind.as_str() {
                    "openai_compatible" => ProviderKindView::OpenAiCompatible,
                    "gemini" => ProviderKindView::Gemini,
                    "claude" => ProviderKindView::Claude,
                    _ => ProviderKindView::Unconfigured,
                };
                let conn = self.inner.storage.lock()?;
                let metadata = crate::api::providers::model(&conn, &row.id)?;
                let supplier = crate::api::providers::supplier(&conn, &metadata.provider_id)?;
                Ok(ProviderProfileView {
                    provider_id: Some(metadata.provider_id),
                    provider_name: Some(supplier.config.display_name),
                    favorite: Some(metadata.config.favorite),
                    id: row.id,
                    display_name: row.display_name,
                    kind,
                    base_url: row.base_url,
                    model: row.model,
                    allow_insecure_http: row.allow_insecure_http,
                    context_window_tokens: row.context_window_tokens,
                    response_reserve_tokens: row.response_reserve_tokens,
                    is_active,
                    position: row.position,
                    created_at_ms: row.created_at_ms,
                    updated_at_ms: row.updated_at_ms,
                    reasoning_effort: row.reasoning_effort,
                    use_responses_api: row.use_responses_api,
                })
            })
            .collect()
    }

    pub fn create_provider_profile(
        &self,
        input: ProviderProfileInput,
    ) -> Result<ProviderProfileView, CoreError> {
        let kind_str = match input.kind {
            ProviderKindView::OpenAiCompatible => "openai_compatible",
            ProviderKindView::Gemini => "gemini",
            ProviderKindView::Claude => "claude",
            ProviderKindView::Unconfigured => {
                return Err(CoreError::invalid_input(
                    "Select a provider type before saving a profile.",
                ));
            }
        };
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.model.trim().is_empty() {
            return Err(CoreError::invalid_input("Model is required."));
        }
        validate_provider_profile_base_url(input.kind, &input.base_url, input.allow_insecure_http)?;
        if input.use_responses_api && input.kind != ProviderKindView::OpenAiCompatible {
            return Err(CoreError::invalid_input(
                "Responses API is only supported for OpenAI Compatible provider.",
            ));
        }
        let reasoning_effort = match input.reasoning_effort.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                let parsed = crate::provider::ReasoningEffort::parse(s).ok_or_else(|| {
                    CoreError::invalid_input(format!(
                        "Invalid reasoning effort '{s}'. Valid options: off, auto, minimal, low, medium, high, xhigh, max."
                    ))
                })?;
                Some(parsed.wire_name().to_ascii_lowercase())
            }
            _ => None,
        };
        match (input.context_window_tokens, input.response_reserve_tokens) {
            (Some(w), Some(r)) => {
                crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: w,
                    response_reserve_tokens: r,
                }
                .validate()?;
            }
            (None, None) => {}
            _ => {
                return Err(CoreError::invalid_input(
                    "Both context window and response reserve must be set together, or both unset.",
                ));
            }
        }

        let now = crate::storage::now_ms()?;
        let position = self.inner.storage.next_provider_profile_position()?;
        let id = uuid::Uuid::new_v4().to_string();
        let row = crate::storage::provider_profiles::ProviderProfileRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            kind: kind_str.to_owned(),
            base_url: input.base_url.trim().to_owned(),
            model: input.model.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            context_window_tokens: input.context_window_tokens,
            response_reserve_tokens: input.response_reserve_tokens,
            position,
            created_at_ms: now,
            updated_at_ms: now,
            reasoning_effort: reasoning_effort.clone(),
            use_responses_api: if input.kind == ProviderKindView::OpenAiCompatible {
                input.use_responses_api
            } else {
                false
            },
        };
        self.inner.storage.insert_provider_profile(&row)?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        Ok(ProviderProfileView {
            provider_id: Some(id.clone()),
            provider_name: Some(row.display_name.clone()),
            favorite: Some(false),
            id,
            display_name: row.display_name,
            kind: input.kind,
            base_url: row.base_url,
            model: row.model,
            allow_insecure_http: row.allow_insecure_http,
            context_window_tokens: row.context_window_tokens,
            response_reserve_tokens: row.response_reserve_tokens,
            is_active: active_id.as_deref() == Some(&row.id),
            position: row.position,
            created_at_ms: row.created_at_ms,
            updated_at_ms: row.updated_at_ms,
            reasoning_effort: row.reasoning_effort,
            use_responses_api: row.use_responses_api,
        })
    }

    #[cfg(test)]
    pub fn update_provider_profile(
        &self,
        id: String,
        input: ProviderProfileInput,
    ) -> Result<ProviderProfileView, CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        {
            let conn = self.inner.storage.lock()?;
            let target = crate::api::providers::model(&conn, &id)?;
            if let Some(active) =
                crate::storage::provider_profiles::get_active_provider_profile_id(&conn)?
                && crate::api::providers::model(&conn, &active)?.provider_id == target.provider_id
            {
                return Err(CoreError::invalid_input(
                    "Use the model editor to update an active provider.",
                ));
            }
        }
        let kind_str = match input.kind {
            ProviderKindView::OpenAiCompatible => "openai_compatible",
            ProviderKindView::Gemini => "gemini",
            ProviderKindView::Claude => "claude",
            ProviderKindView::Unconfigured => {
                return Err(CoreError::invalid_input(
                    "Select a provider type before saving a profile.",
                ));
            }
        };
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.model.trim().is_empty() {
            return Err(CoreError::invalid_input("Model is required."));
        }
        validate_provider_profile_base_url(input.kind, &input.base_url, input.allow_insecure_http)?;
        if input.use_responses_api && input.kind != ProviderKindView::OpenAiCompatible {
            return Err(CoreError::invalid_input(
                "Responses API is only supported for OpenAI Compatible provider.",
            ));
        }
        let reasoning_effort = match input.reasoning_effort.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                let parsed = crate::provider::ReasoningEffort::parse(s).ok_or_else(|| {
                    CoreError::invalid_input(format!(
                        "Invalid reasoning effort '{s}'. Valid options: off, auto, minimal, low, medium, high, xhigh, max."
                    ))
                })?;
                Some(parsed.wire_name().to_ascii_lowercase())
            }
            _ => None,
        };
        match (input.context_window_tokens, input.response_reserve_tokens) {
            (Some(w), Some(r)) => {
                crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: w,
                    response_reserve_tokens: r,
                }
                .validate()?;
            }
            (None, None) => {}
            _ => {
                return Err(CoreError::invalid_input(
                    "Both context window and response reserve must be set together, or both unset.",
                ));
            }
        }

        let existing = self
            .inner
            .storage
            .get_provider_profile(&id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;

        let now = crate::storage::now_ms()?;
        let row = crate::storage::provider_profiles::ProviderProfileRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            kind: kind_str.to_owned(),
            base_url: input.base_url.trim().to_owned(),
            model: input.model.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            context_window_tokens: input.context_window_tokens,
            response_reserve_tokens: input.response_reserve_tokens,
            position: existing.position,
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now,
            reasoning_effort,
            use_responses_api: if input.kind == ProviderKindView::OpenAiCompatible {
                input.use_responses_api
            } else {
                false
            },
        };
        self.inner.storage.update_provider_profile(&row)?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        Ok(ProviderProfileView {
            provider_id: Some(id.clone()),
            provider_name: Some(row.display_name.clone()),
            favorite: Some(false),
            id,
            display_name: row.display_name,
            kind: input.kind,
            base_url: row.base_url,
            model: row.model,
            allow_insecure_http: row.allow_insecure_http,
            context_window_tokens: row.context_window_tokens,
            response_reserve_tokens: row.response_reserve_tokens,
            is_active: active_id.as_deref() == Some(&row.id),
            position: row.position,
            created_at_ms: row.created_at_ms,
            updated_at_ms: now,
            reasoning_effort: row.reasoning_effort,
            use_responses_api: row.use_responses_api,
        })
    }

    pub async fn list_mcp_servers(&self) -> Vec<McpServerView> {
        let statuses = self.inner.list_mcp_servers().await;
        statuses.into_iter().map(Into::into).collect()
    }

    pub async fn create_mcp_server(
        &self,
        input: McpServerInput,
    ) -> Result<McpServerView, CoreError> {
        let _guard = self.inner.reserve_background_operation()?.ok_or_else(|| {
            CoreError::runtime_busy("Core configuration is currently being updated.")
        })?;
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.server_url.trim().is_empty() {
            return Err(CoreError::invalid_input("Server URL is required."));
        }
        crate::mcp::validate_server_url(&input.server_url, input.allow_insecure_http)
            .map_err(|e| CoreError::invalid_input(e.message))?;

        let now = crate::storage::now_ms()?;
        let position = self.inner.storage.next_mcp_server_position()?;
        let id = uuid::Uuid::new_v4().to_string();
        let row = crate::storage::mcp_servers::McpServerRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            server_url: input.server_url.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            enabled: input.enabled,
            position,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.inner.storage.insert_mcp_server(&row)?;
        self.inner
            .mcp_manager
            .apply_config_change(&id, Some(&row), &self.inner.tool_runtime)
            .await;

        if input.enabled {
            let _ = self
                .inner
                .mcp_manager
                .connect_server(
                    &id,
                    &self.inner.tool_runtime,
                    self.inner.storage.asset_store(),
                )
                .await;
        }

        let status = self
            .inner
            .mcp_manager
            .get_status(&id)
            .await
            .ok_or_else(|| CoreError::internal("Failed to retrieve created MCP server status."))?;
        Ok(status.into())
    }

    pub async fn update_mcp_server(
        &self,
        id: String,
        input: McpServerInput,
    ) -> Result<McpServerView, CoreError> {
        let _guard = self.inner.reserve_tool_runtime_mutation()?;
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.server_url.trim().is_empty() {
            return Err(CoreError::invalid_input("Server URL is required."));
        }
        crate::mcp::validate_server_url(&input.server_url, input.allow_insecure_http)
            .map_err(|e| CoreError::invalid_input(e.message))?;

        let existing = self
            .inner
            .storage
            .get_mcp_server(&id)?
            .ok_or_else(|| CoreError::not_found("MCP server not found."))?;

        let now = crate::storage::now_ms()?;
        let row = crate::storage::mcp_servers::McpServerRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            server_url: input.server_url.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            enabled: input.enabled,
            position: existing.position,
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now,
        };
        self.inner.storage.update_mcp_server(&row)?;
        self.inner
            .mcp_manager
            .apply_config_change(&id, Some(&row), &self.inner.tool_runtime)
            .await;

        let status = self
            .inner
            .mcp_manager
            .get_status(&id)
            .await
            .ok_or_else(|| CoreError::internal("Failed to retrieve updated MCP server status."))?;
        Ok(status.into())
    }

    pub async fn delete_mcp_server(&self, id: String) -> Result<Vec<McpServerView>, CoreError> {
        let _guard = self.inner.reserve_tool_runtime_mutation()?;
        {
            let conn = self.inner.storage.lock()?;
            let moment_settings = crate::moments::storage::load_settings(&conn)?;
            if moment_settings
                .image_tool
                .as_ref()
                .is_some_and(|preset| preset.server_id == id)
            {
                return Err(CoreError::invalid_input(
                    "Change the Moments image tool before deleting this MCP server.",
                ));
            }
            crate::storage::mcp_servers::delete_mcp_server(&conn, &id)?;
        }
        self.inner
            .mcp_manager
            .apply_config_change(&id, None, &self.inner.tool_runtime)
            .await;
        Ok(self.list_mcp_servers().await)
    }

    pub async fn connect_enabled_mcp_servers(&self) {
        self.inner.connect_enabled_mcp_servers().await;
    }

    pub async fn connect_mcp_server(&self, id: String) -> Result<McpServerView, CoreError> {
        self.inner.connect_mcp_server(&id).await.map(Into::into)
    }

    pub async fn disconnect_mcp_server(&self, id: String) -> Result<McpServerView, CoreError> {
        self.inner.disconnect_mcp_server(&id).await.map(Into::into)
    }

    pub fn list_mcp_server_tools(&self, id: String) -> Vec<McpToolView> {
        self.inner
            .tool_runtime
            .definitions_from(&id)
            .into_iter()
            .map(|definition| McpToolView {
                name: definition.name,
                description: definition.description,
                input_schema_json: definition.input_schema.to_string(),
                suggested_arguments_json: suggest_image_arguments(&definition.input_schema)
                    .to_string(),
            })
            .collect()
    }

    pub fn preview_prompt(
        &self,
        conversation_id: String,
        current_user_input: String,
    ) -> Result<PromptInspectionView, CoreError> {
        self.inner
            .inspect_prompt(&conversation_id, &current_user_input)
            .map(|entries| PromptInspectionView {
                entries: entries.into_iter().map(Into::into).collect(),
            })
    }

    pub fn send_message(
        &self,
        conversation_id: String,
        text: String,
        image_paths: Vec<String>,
    ) -> Result<String, CoreError> {
        self.inner.start_generation(
            conversation_id,
            text,
            image_paths,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn edit_user_message(
        &self,
        conversation_id: String,
        user_message_id: String,
        text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<(), CoreError> {
        self.inner.edit_user_message(
            conversation_id,
            user_message_id,
            text,
            retained_asset_ids,
            new_image_paths,
        )
    }

    pub fn edit_user_message_and_regenerate(
        &self,
        conversation_id: String,
        user_message_id: String,
        text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<String, CoreError> {
        self.inner.edit_user_message_and_regenerate(
            conversation_id,
            user_message_id,
            text,
            retained_asset_ids,
            new_image_paths,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn edit_assistant_message(
        &self,
        conversation_id: String,
        assistant_message_id: String,
        text: String,
    ) -> Result<(), CoreError> {
        self.inner
            .edit_assistant_message(conversation_id, assistant_message_id, text)
    }

    pub fn regenerate_assistant(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.regenerate_assistant(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    pub fn retry_generation(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.retry_generation(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 continue: extends the visible tail assistant message; the
    /// continuation text is appended to the original on completion.
    pub fn continue_generation(
        &self,
        conversation_id: String,
        assistant_message_id: String,
    ) -> Result<String, CoreError> {
        self.inner.continue_generation(
            conversation_id,
            assistant_message_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 impersonate: streams a draft of the user's next message
    /// (events carry no message id; the draft is a composer-side artifact and
    /// is never persisted).
    pub fn impersonate_next_user_message(
        &self,
        conversation_id: String,
    ) -> Result<String, CoreError> {
        self.inner.impersonate_next_user_message(
            conversation_id,
            Arc::new(crate::generation::observation::DiscardSink),
        )
    }

    /// Phase 17 swipe browsing: switches the visible variant of a swipe group.
    pub fn select_variant(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<(), CoreError> {
        self.inner.select_variant(&conversation_id, &message_id)
    }

    /// Phase 17: lists every swipe group of the conversation (all variants,
    /// visible and archived) so the UI can render variant navigation.
    pub fn list_swipe_groups(
        &self,
        conversation_id: String,
    ) -> Result<Vec<SwipeGroupView>, CoreError> {
        Ok(self
            .inner
            .storage
            .list_swipe_groups(&conversation_id)?
            .into_iter()
            .map(|group| SwipeGroupView {
                group_id: group.group_id,
                variants: group
                    .variants
                    .into_iter()
                    .map(|variant| SwipeVariantView {
                        id: variant.id,
                        is_active: variant.is_active,
                        status: variant.status.into(),
                        created_at_ms: variant.created_at_ms,
                    })
                    .collect(),
            })
            .collect())
    }

    pub fn delete_message_and_subsequent(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<(), CoreError> {
        self.inner
            .delete_message_and_subsequent(&conversation_id, &message_id)
    }

    pub fn truncate_conversation_after(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<(), CoreError> {
        self.inner
            .truncate_conversation_after(&conversation_id, &message_id)
    }

    pub fn create_generation_subscription(&self) -> Result<String, CoreError> {
        self.inner.observations.create_subscription()
    }

    pub fn watch_generations(
        &self,
        subscription_id: String,
        sink: StreamSink<GenerationWatchUpdate>,
    ) -> Result<(), CoreError> {
        self.inner
            .observations
            .watch(subscription_id, sink, self.inner.async_handle())
    }

    pub fn unwatch_generations(&self, subscription_id: String) {
        self.inner.observations.unwatch(&subscription_id);
    }

    pub fn take_completed_generations(&self) -> Vec<GenerationSnapshot> {
        self.inner.observations.take_completed()
    }

    #[flutter_rust_bridge::frb(sync)]
    pub fn take_impersonate_draft(
        &self,
        conversation_id: String,
        generation_id: String,
    ) -> Option<String> {
        self.inner
            .observations
            .take_draft(&conversation_id, &generation_id)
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

    pub fn prepare_conversation_export(
        &self,
        conversation_id: String,
        format: ExportFormatView,
    ) -> Result<PreparedExportView, CoreError> {
        self.inner
            .prepare_conversation_export(&conversation_id, format.into())
            .map(Into::into)
    }

    pub fn prepare_full_backup(
        &self,
        api_keys_json: Option<String>,
    ) -> Result<PreparedBackupView, CoreError> {
        self.inner
            .prepare_full_backup_with_api_keys(api_keys_json.as_deref())
            .map(Into::into)
    }

    pub fn apply_restore(&self, backup_path: String) -> Result<RestoredBackupView, CoreError> {
        let restored = self.inner.restore_backup(&backup_path)?;
        Ok(RestoredBackupView {
            api_keys_json: restored.api_keys_json,
            needs_restart: restored.reinitialize_error.is_some(),
        })
    }

    pub fn cleanup_prepared_file(&self, local_path: String) -> Result<(), CoreError> {
        self.inner.cleanup_prepared_file(&local_path)
    }

    pub fn moment_feed(&self) -> Result<Vec<MomentPostView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        let settings = crate::moments::storage::load_settings(&conn)?;
        crate::moments::storage::get_feed(&conn, &settings.user_display_name)
    }

    pub fn watch_moments(&self, sink: StreamSink<MomentWatchEvent>) -> Result<(), CoreError> {
        let (initial_rev, mut rx) = crate::moments::storage::subscribe_watch();
        let _ = sink.add(MomentWatchEvent {
            revision: initial_rev,
        });
        self.inner.async_handle().spawn(async move {
            let mut last_revision = initial_rev;
            loop {
                let event = match rx.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => MomentWatchEvent {
                        revision: crate::moments::storage::current_revision(),
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                };
                if event.revision <= last_revision {
                    continue;
                }
                last_revision = event.revision;
                if sink.add(event).is_err() {
                    break;
                }
            }
        });
        Ok(())
    }

    pub fn compose_user_moment(
        &self,
        body: String,
        image_paths: Vec<String>,
    ) -> Result<MomentPostView, CoreError> {
        let _assets = self.inner.storage.reserve_asset_operation()?;
        let trimmed = body.trim();
        if trimmed.is_empty() && image_paths.is_empty() {
            return Err(CoreError::invalid_input(
                "A Moment needs text or at least one image.",
            ));
        }
        if image_paths.len() > 9 {
            return Err(CoreError::invalid_input(
                "A Moment can contain at most 9 images.",
            ));
        }
        let now = crate::storage::now_ms()?;
        let mut imported = Vec::with_capacity(image_paths.len());
        for path in image_paths {
            match self.inner.storage.asset_store().import_file(
                &path,
                std::path::Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
                crate::asset::AssetOrigin::Upload,
            ) {
                Ok(asset) => imported.push(asset),
                Err(error) => {
                    for asset in &imported {
                        let _ = self
                            .inner
                            .storage
                            .asset_store()
                            .delete_file(&asset.relative_path);
                    }
                    return Err(error);
                }
            }
        }
        let post = MomentPost {
            id: uuid::Uuid::new_v4().to_string(),
            author_character_id: None,
            created_at_ms: now,
            body: trimmed.to_owned(),
            image_prompt: None,
            model: None,
            prompt_version: "moment-v1".to_owned(),
        };
        let persist_result = (|| {
            let conn = self.inner.storage.lock()?;
            let tx = conn.unchecked_transaction()?;
            crate::moments::storage::insert_post_with_assets(&tx, &post, &imported)?;
            tx.commit()?;
            Ok::<(), CoreError>(())
        })();
        if let Err(error) = persist_result {
            for asset in &imported {
                let _ = self
                    .inner
                    .storage
                    .asset_store()
                    .delete_file(&asset.relative_path);
            }
            return Err(error);
        }
        crate::moments::storage::bump_revision();
        let conn = self.inner.storage.lock()?;
        let settings = crate::moments::storage::load_settings(&conn)?;
        crate::moments::storage::get_post_view(&conn, &post.id, &settings.user_display_name)?
            .ok_or_else(|| CoreError::internal("new Moment was not readable after commit"))
    }

    pub fn create_moment_post_job(
        &self,
        character_id: String,
        audience_ids: Vec<String>,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_post_job(
            &conn,
            &character_id,
            &audience_ids,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn invite_moment_reactions(
        &self,
        moment_id: String,
        audience_ids: Vec<String>,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_reactions_job(
            &conn,
            &moment_id,
            &audience_ids,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn add_user_moment_comment(
        &self,
        moment_id: String,
        body: String,
        reply_to_id: Option<String>,
    ) -> Result<MomentReactionView, CoreError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid_input("Comment body cannot be empty."));
        }
        let now = crate::storage::now_ms()?;
        let rx_id = uuid::Uuid::new_v4().to_string();
        let reaction = crate::moments::domain::MomentReaction {
            id: rx_id.clone(),
            moment_id: moment_id.clone(),
            author_character_id: None,
            kind: "comment".to_owned(),
            body: trimmed.to_owned(),
            reply_to_id: reply_to_id.clone(),
            created_at_ms: now,
        };

        let (settings, reply_to_author_name) = {
            let conn = self.inner.storage.lock()?;
            let settings = crate::moments::storage::load_settings(&conn)?;
            let reply_to_author_name = if let Some(target_id) = &reply_to_id {
                let author_char_id = conn
                    .query_row(
                        "SELECT author_character_id FROM moment_reactions
                         WHERE id = ?1 AND moment_id = ?2 AND kind = 'comment'",
                        rusqlite::params![target_id, moment_id],
                        |row| row.get::<_, Option<String>>(0),
                    )
                    .optional()?
                    .ok_or_else(|| {
                        CoreError::invalid_input(
                            "Reply target must be a comment on the same Moment.",
                        )
                    })?;
                match author_char_id {
                    Some(cid) => conn
                        .query_row("SELECT name FROM characters WHERE id = ?1", [cid], |r| {
                            r.get(0)
                        })
                        .optional()?
                        .or_else(|| Some(String::new())),
                    None => Some(settings.user_display_name.clone()),
                }
            } else {
                None
            };
            crate::moments::storage::insert_reaction(&conn, &reaction)?;
            (settings, reply_to_author_name)
        };

        if settings.auto_reply
            && let Ok((_, model)) = crate::moments::engine::resolve_provider(
                &self.inner,
                settings.model_preset.as_ref(),
            )
        {
            let conn = self.inner.storage.lock()?;
            let _ = crate::moments::queue::enqueue_replies_job(
                &conn,
                &moment_id,
                &rx_id,
                reply_to_id.as_deref(),
                &settings,
                &model,
            );
            self.moment_runner.notify();
        }

        Ok(MomentReactionView {
            id: rx_id,
            moment_id,
            author: MomentAuthorView::User {
                name: settings.user_display_name,
            },
            kind: "comment".to_owned(),
            body: trimmed.to_owned(),
            reply_to_id,
            reply_to_author_name,
            created_at_ms: now,
        })
    }

    pub fn toggle_user_moment_like(&self, moment_id: String) -> Result<bool, CoreError> {
        let conn = self.inner.storage.lock()?;
        crate::moments::storage::toggle_user_like(&conn, &moment_id)
    }

    pub fn regenerate_moment_reaction(&self, reaction_id: String) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id =
            crate::moments::queue::enqueue_regenerate_job(&conn, &reaction_id, &settings, &model)?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn start_moment_banter(&self, moment_id: String) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id =
            crate::moments::queue::enqueue_banter_job(&conn, &moment_id, &settings, &model)?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn start_moment_outreach(
        &self,
        moment_id: String,
        character_id: String,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_outreach_job(
            &conn,
            &moment_id,
            &character_id,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn cancel_moment_job(&self, job_id: String) -> Result<bool, CoreError> {
        self.moment_runner.cancel(&job_id)
    }

    pub fn retry_moment_job(&self, job_id: String) -> Result<bool, CoreError> {
        self.moment_runner.retry(&job_id)
    }

    pub fn list_moment_jobs(&self) -> Result<Vec<MomentJobView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        crate::moments::queue::list_jobs(&conn)
    }

    pub fn get_moment_settings(&self) -> Result<MomentSettingsView, CoreError> {
        let conn = self.inner.storage.lock()?;
        let mut settings = crate::moments::storage::load_settings(&conn)?;
        if let Some(preset) = &mut settings.model_preset
            && preset.profile_id.is_none()
            && preset.api_key.is_empty()
            && let Some(key) = self.inner.moments_preset_api_key()
        {
            preset.api_key = key;
        }
        Ok(settings.into())
    }

    pub fn set_moments_preset_api_key(&self, api_key: Option<String>) {
        self.inner.set_moments_preset_api_key(api_key);
    }

    pub fn update_moment_settings(
        &self,
        patch_json: String,
    ) -> Result<MomentSettingsView, CoreError> {
        let conn = self.inner.storage.lock()?;
        let mut settings = crate::moments::storage::load_settings(&conn)?;
        let mut next_preset_api_key = None;

        let value: serde_json::Value = serde_json::from_str(&patch_json).map_err(|error| {
            CoreError::invalid_input(format!("Moment settings patch is invalid JSON: {error}"))
        })?;
        let patch = value.as_object().ok_or_else(|| {
            CoreError::invalid_input("Moment settings patch must be a JSON object.")
        })?;
        let invalid_field = |name: &str| {
            CoreError::invalid_input(format!(
                "Moment setting `{name}` has an invalid type or value."
            ))
        };

        if let Some(value) = patch.get("user_display_name") {
            settings.user_display_name = value
                .as_str()
                .ok_or_else(|| invalid_field("user_display_name"))?
                .to_owned();
        }
        if let Some(value) = patch.get("concurrency") {
            let concurrency = value.as_u64().ok_or_else(|| invalid_field("concurrency"))?;
            settings.concurrency =
                u32::try_from(concurrency).map_err(|_| invalid_field("concurrency"))?;
        }
        if let Some(value) = patch.get("auto_reply") {
            settings.auto_reply = value.as_bool().ok_or_else(|| invalid_field("auto_reply"))?;
        }
        if let Some(value) = patch.get("stagger_enabled") {
            settings.stagger_enabled = value
                .as_bool()
                .ok_or_else(|| invalid_field("stagger_enabled"))?;
        }
        if let Some(value) = patch.get("pull_to_post") {
            settings.pull_to_post = value
                .as_bool()
                .ok_or_else(|| invalid_field("pull_to_post"))?;
        }
        if let Some(value) = patch.get("post_prompt") {
            settings.post_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("post_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("comment_prompt") {
            settings.comment_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("comment_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("reply_prompt") {
            settings.reply_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("reply_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("outreach_prompt") {
            settings.outreach_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("outreach_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("banter_level") {
            settings.banter_level = match value
                .as_str()
                .ok_or_else(|| invalid_field("banter_level"))?
            {
                "off" => BanterLevel::Off,
                "normal" => BanterLevel::Normal,
                "lively" => BanterLevel::Lively,
                _ => return Err(invalid_field("banter_level")),
            };
        }
        if let Some(preset_value) = patch.get("model_preset") {
            if preset_value.is_null() {
                settings.model_preset = None;
                next_preset_api_key = Some(None);
            } else {
                let preset = serde_json::from_value::<ProviderPreset>(preset_value.clone())
                    .map_err(|error| {
                        CoreError::invalid_input(format!("Moment model preset is invalid: {error}"))
                    })?;
                validate_moment_provider_preset(&preset)?;
                next_preset_api_key =
                    Some((!preset.api_key.trim().is_empty()).then(|| preset.api_key.clone()));
                settings.model_preset = Some(preset);
            }
        }
        if let Some(image_tool) = patch.get("image_tool") {
            if image_tool.is_null() {
                settings.image_tool = None;
            } else {
                let view: ImageToolPresetView = serde_json::from_value(image_tool.clone())
                    .map_err(|error| {
                        CoreError::invalid_input(format!(
                            "Image tool configuration is invalid: {error}"
                        ))
                    })?;
                settings.image_tool = Some(view.try_into()?);
            }
        }

        settings.sanitize();
        if let Some(profile_id) = settings
            .model_preset
            .as_ref()
            .and_then(|preset| preset.profile_id.as_deref())
        {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM provider_models WHERE id = ?1)",
                [profile_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::invalid_input(
                    "The selected Moments provider profile no longer exists.",
                ));
            }
        }
        if let Some(image_tool) = &settings.image_tool {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM mcp_servers WHERE id = ?1)",
                [&image_tool.server_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::invalid_input(
                    "The selected Moments MCP server no longer exists.",
                ));
            }
        }
        crate::moments::storage::save_settings(&conn, &settings)?;
        if let Some(api_key) = next_preset_api_key {
            let credentials = settings.model_preset.as_ref().and_then(|preset| {
                preset
                    .profile_id
                    .as_ref()
                    .map(|id| crate::generation::MomentsModelCredentials {
                        model_id: id.clone(),
                        kind: preset.kind.clone(),
                        base_url: preset.base_url.clone().unwrap_or_default(),
                        api_key: api_key.clone().unwrap_or_default(),
                        headers: Vec::new(),
                    })
            });
            self.inner
                .set_moments_preset_api_key(if credentials.is_none() { api_key } else { None });
            *self
                .inner
                .moments_model_credentials
                .lock()
                .map_err(|_| CoreError::internal("Moments credential lock poisoned."))? =
                credentials;
        }
        drop(conn);
        Ok(settings.into())
    }

    pub fn get_display_settings(&self) -> Result<DisplaySettings, CoreError> {
        let conn = self.inner.storage.lock()?;
        match load_business_setting(&conn, BUSINESS_KEY_DISPLAY)? {
            Some(raw) => serde_json::from_str(&raw)
                .map_err(|e| CoreError::internal(format!("failed to parse display settings: {e}"))),
            // 无记录 → 默认值（首次启动）
            None => Ok(DisplaySettings::default()),
        }
    }

    pub fn set_display_settings(&self, settings: DisplaySettings) -> Result<(), CoreError> {
        if !matches!(settings.refresh_rate_mode.as_str(), "adaptive" | "balanced") {
            return Err(CoreError::invalid_input("Invalid refresh rate mode."));
        }
        let conn = self.inner.storage.lock()?;
        let json = serde_json::to_string(&settings).map_err(|e| {
            CoreError::internal(format!("failed to serialize display settings: {e}"))
        })?;
        save_business_setting(&conn, BUSINESS_KEY_DISPLAY, &json)
    }

    // --- Scene State Methods ---

    pub fn get_scene_state(&self, conversation_id: String) -> Result<SceneStateView, CoreError> {
        let state = self
            .inner
            .storage
            .get_active_scene_state(&conversation_id)?;
        Ok(state.into())
    }

    pub fn get_active_scene_snapshot(
        &self,
        conversation_id: String,
    ) -> Result<Option<SceneStateSnapshotView>, CoreError> {
        let snapshot = self
            .inner
            .storage
            .get_active_scene_snapshot(&conversation_id)?;
        Ok(snapshot.map(Into::into))
    }

    pub fn update_scene_state_manually(
        &self,
        conversation_id: String,
        input: SceneStateInput,
        expected_snapshot_id: Option<String>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshotView, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        let state = crate::scene_state::SceneState::try_from(input)?;
        let updated = self.inner.storage.update_scene_state_manually(
            &conversation_id,
            &state,
            expected_snapshot_id.as_deref(),
            expected_revision,
        )?;
        Ok(updated.into())
    }

    pub fn set_scene_state_field_lock(
        &self,
        conversation_id: String,
        path: String,
        locked: bool,
        expected_snapshot_id: Option<String>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshotView, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        let snapshot = self.inner.storage.set_scene_state_field_lock(
            &conversation_id,
            &path,
            locked,
            expected_snapshot_id.as_deref(),
            expected_revision,
        )?;
        Ok(snapshot.into())
    }

    pub fn list_scene_state_changes(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<Vec<SceneStateChangeView>, CoreError> {
        let changes = self
            .inner
            .storage
            .list_scene_state_changes(&conversation_id, &message_id)?;
        Ok(changes.into_iter().map(Into::into).collect())
    }

    pub fn get_scene_state_settings(&self) -> Result<SceneStateSettingsView, CoreError> {
        let settings = self.inner.storage.get_scene_state_settings()?;
        Ok(settings.into())
    }

    pub fn set_scene_state_settings(
        &self,
        settings: SceneStateSettingsView,
    ) -> Result<(), CoreError> {
        let model_settings: crate::scene_state::SceneStateSettings = settings.into();
        self.inner.storage.set_scene_state_settings(&model_settings)
    }
}

impl Drop for KeveraCore {
    fn drop(&mut self) {
        self.moment_runner.stop();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormatView {
    Markdown,
    Json,
}

impl From<ExportFormatView> for crate::export::ExportFormat {
    fn from(view: ExportFormatView) -> Self {
        match view {
            ExportFormatView::Markdown => Self::Markdown,
            ExportFormatView::Json => Self::Json,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedExportView {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

impl From<crate::export::PreparedExport> for PreparedExportView {
    fn from(e: crate::export::PreparedExport) -> Self {
        Self {
            local_path: e.local_path,
            suggested_filename: e.suggested_filename,
            mime_type: e.mime_type,
        }
    }
}

pub struct RestoredBackupView {
    pub api_keys_json: Option<String>,
    pub needs_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedBackupView {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

impl From<crate::backup::PreparedBackup> for PreparedBackupView {
    fn from(b: crate::backup::PreparedBackup) -> Self {
        Self {
            local_path: b.local_path,
            suggested_filename: b.suggested_filename,
            mime_type: b.mime_type,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKindView {
    Unconfigured,
    OpenAiCompatible,
    Gemini,
    Claude,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummaryView {
    pub kind: ProviderKindView,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderProfileView {
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub favorite: Option<bool>,
    pub id: String,
    pub display_name: String,
    pub kind: ProviderKindView,
    pub base_url: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub is_active: bool,
    pub position: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub reasoning_effort: Option<String>,
    pub use_responses_api: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderProfileInput {
    pub display_name: String,
    pub kind: ProviderKindView,
    pub base_url: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub reasoning_effort: Option<String>,
    pub use_responses_api: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderTestResult {
    pub ok: bool,
    pub latency_ms: i64,
    pub code: String,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerView {
    pub id: String,
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
    pub position: i64,
    pub state: McpConnectionStateView,
    pub tool_count: u32,
    pub protocol_version: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerInput {
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
}

impl From<crate::mcp::McpServerStatus> for McpServerView {
    fn from(value: crate::mcp::McpServerStatus) -> Self {
        Self {
            id: value.server_id,
            display_name: value.display_name,
            server_url: value.server_url,
            allow_insecure_http: value.allow_insecure_http,
            enabled: value.enabled,
            position: value.position,
            state: match value.state {
                crate::mcp::McpConnectionState::Disabled => McpConnectionStateView::Disabled,
                crate::mcp::McpConnectionState::Disconnected => {
                    McpConnectionStateView::Disconnected
                }
                crate::mcp::McpConnectionState::Connecting => McpConnectionStateView::Connecting,
                crate::mcp::McpConnectionState::Connected => McpConnectionStateView::Connected,
                crate::mcp::McpConnectionState::Error => McpConnectionStateView::Error,
            },
            tool_count: value.tool_count.try_into().unwrap_or(u32::MAX),
            protocol_version: value.protocol_version,
            error: value.error,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<ProviderSummary> for ProviderSummaryView {
    fn from(value: ProviderSummary) -> Self {
        Self {
            kind: match value.kind {
                ProviderKind::Unconfigured => ProviderKindView::Unconfigured,
                ProviderKind::OpenAiCompatible => ProviderKindView::OpenAiCompatible,
                ProviderKind::Gemini | ProviderKind::GeminiGenerateContent => {
                    ProviderKindView::Gemini
                }
                ProviderKind::Claude => ProviderKindView::Claude,
            },
            base_url: value.base_url,
            model: value.model,
        }
    }
}

impl From<ExampleDialogueRoleView> for ExampleDialogueRole {
    fn from(value: ExampleDialogueRoleView) -> Self {
        match value {
            ExampleDialogueRoleView::User => Self::User,
            ExampleDialogueRoleView::Assistant => Self::Assistant,
        }
    }
}

impl From<ExampleDialogueRole> for ExampleDialogueRoleView {
    fn from(value: ExampleDialogueRole) -> Self {
        match value {
            ExampleDialogueRole::User => Self::User,
            ExampleDialogueRole::Assistant => Self::Assistant,
        }
    }
}

impl From<PromptModuleRole> for PromptModuleRoleView {
    fn from(value: PromptModuleRole) -> Self {
        match value {
            PromptModuleRole::System => Self::System,
            PromptModuleRole::User => Self::User,
            PromptModuleRole::Assistant => Self::Assistant,
        }
    }
}

impl From<PromptModulePlacement> for PromptModulePlacementView {
    fn from(value: PromptModulePlacement) -> Self {
        match value {
            PromptModulePlacement::Relative => Self::Relative,
            PromptModulePlacement::InChat => Self::InChat,
        }
    }
}

impl From<LayoutEntryKind> for LayoutEntryKindView {
    fn from(value: LayoutEntryKind) -> Self {
        match value {
            LayoutEntryKind::Anchor => Self::Anchor,
            LayoutEntryKind::Module => Self::Module,
        }
    }
}

impl From<PromptLayoutEntry> for PromptLayoutEntryView {
    fn from(value: PromptLayoutEntry) -> Self {
        Self {
            entry_kind: value.entry_kind.into(),
            entry_id: value.entry_id,
            position: value.position,
            enabled: value.enabled,
        }
    }
}

impl From<CustomPromptModule> for CustomPromptModuleView {
    fn from(value: CustomPromptModule) -> Self {
        Self {
            interop: value.interop.map(Into::into),
            id: value.id,
            name: value.name,
            content: value.content,
            enabled: value.enabled,
            order: value.order,
            role: value.role.into(),
            placement: value.placement.into(),
            injection_depth: value.injection_depth,
            triggers: value.triggers,
        }
    }
}

impl From<PromptInspectionEntry> for PromptInspectionEntryView {
    fn from(value: PromptInspectionEntry) -> Self {
        let estimated_tokens = crate::prompt::estimator::estimate_text_tokens(&value.content);
        let (
            source,
            source_name,
            scene_snapshot_id,
            scene_anchor_message_id,
            dropped_message_count,
            dropped_estimated_tokens,
        ) = match value.source {
            PromptSource::System => ("system", None, None, None, None, None),
            PromptSource::Character => ("character", None, None, None, None, None),
            PromptSource::Persona => ("persona", None, None, None, None, None),
            PromptSource::Scenario => ("scenario", None, None, None, None, None),
            PromptSource::SceneState {
                snapshot_id,
                anchor_message_id,
            } => (
                "scene_state",
                None,
                snapshot_id,
                anchor_message_id,
                None,
                None,
            ),
            PromptSource::Custom { name } => ("custom", Some(name), None, None, None, None),
            PromptSource::ExampleDialogue => ("example_dialogue", None, None, None, None, None),
            PromptSource::Conversation { message_id } => {
                ("conversation", Some(message_id), None, None, None, None)
            }
            PromptSource::ContextSummaryPending => {
                ("context_summary_pending", None, None, None, None, None)
            }
            PromptSource::ContextSummary {
                through_message_id,
                covered_message_count,
                fingerprint,
            } => (
                "context_summary",
                Some(format!(
                    "{covered_message_count} · {through_message_id} · {fingerprint}"
                )),
                None,
                None,
                None,
                None,
            ),
            PromptSource::CurrentUser => ("current_user", None, None, None, None, None),
            PromptSource::HistoryTruncation {
                dropped_message_count,
                dropped_estimated_tokens,
            } => (
                "history_truncation",
                None,
                None,
                None,
                Some(dropped_message_count),
                Some(dropped_estimated_tokens),
            ),
        };
        Self {
            role: match value.role {
                CanonicalMessageRole::System => PromptMessageRoleView::System,
                CanonicalMessageRole::User => PromptMessageRoleView::User,
                CanonicalMessageRole::Assistant => PromptMessageRoleView::Assistant,
            },
            source: source.to_owned(),
            source_name,
            scene_snapshot_id,
            scene_anchor_message_id,
            content: value.content,
            estimated_tokens,
            dropped_message_count,
            dropped_estimated_tokens,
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

impl From<crate::storage::album::AlbumBucket> for AlbumBucketView {
    fn from(bucket: crate::storage::album::AlbumBucket) -> Self {
        Self {
            character_id: bucket.character_id,
            character_name: bucket.character_name,
            cover_asset_id: bucket.cover_asset_id,
            photo_count: bucket.photo_count,
            latest_photo_at_ms: bucket.latest_photo_at_ms,
        }
    }
}

impl From<crate::storage::album::AlbumPhoto> for AlbumPhotoView {
    fn from(photo: crate::storage::album::AlbumPhoto) -> Self {
        Self {
            asset_id: photo.asset_id,
            conversation_id: photo.conversation_id,
            message_id: photo.message_id,
            taken_at_ms: photo.taken_at_ms,
            display_title: photo.display_title,
            prompt: photo.prompt,
            width: photo.width,
            height: photo.height,
            byte_size: photo.byte_size,
            is_favorite: photo.is_favorite,
        }
    }
}

impl From<Character> for CharacterView {
    fn from(value: Character) -> Self {
        Self {
            id: value.id,
            name: value.name,
            definition: value.definition,
            first_message: value.first_message,
            alternate_greetings: value.alternate_greetings,
            card_image_asset_id: value.card_image_asset_id,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<Persona> for PersonaView {
    fn from(value: Persona) -> Self {
        Self {
            id: value.id,
            name: value.name,
            content: value.content,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<PromptPresetSummary> for PromptPresetSummaryView {
    fn from(value: PromptPresetSummary) -> Self {
        Self {
            id: value.id,
            name: value.name,
            is_default: value.is_default,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<PromptPreset> for PromptPresetView {
    fn from(value: PromptPreset) -> Self {
        Self {
            id: value.id,
            name: value.name,
            system_prompt: value.system_prompt,
            scenario: value.scenario,
            example_dialogue: value
                .example_dialogue
                .into_iter()
                .map(|turn| ExampleDialogueTurnView {
                    role: turn.role.into(),
                    content: turn.content,
                })
                .collect(),
            custom_modules: value.custom_modules.into_iter().map(Into::into).collect(),
            layout: value.layout.into_iter().map(Into::into).collect(),
            is_default: value.is_default,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moment_settings_reject_invalid_patches_without_mutation() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let initial = core.get_moment_settings().unwrap();

        for patch in [
            "{".to_owned(),
            "[]".to_owned(),
            serde_json::json!({"auto_reply": "yes"}).to_string(),
            serde_json::json!({"banter_level": "unknown"}).to_string(),
            serde_json::json!({"concurrency": u64::from(u32::MAX) + 1}).to_string(),
            serde_json::json!({"model_preset": {"kind": 3}}).to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "openai_compatible",
                    "base_url": "https://user:secret@example.com/v1",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": null
                }
            })
            .to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "gemini",
                    "base_url": "https://example.com/api?token=secret",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": null
                }
            })
            .to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "openai_compatible",
                    "base_url": "https://api.openai.com/v1",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": "missing-profile"
                }
            })
            .to_string(),
            serde_json::json!({
                "image_tool": {
                    "server_id": "missing-server",
                    "tool_name": "generate_image",
                    "arguments_json": "{\"prompt\":\"{{prompt}}\"}"
                }
            })
            .to_string(),
        ] {
            let error = core.update_moment_settings(patch).unwrap_err();
            assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
            assert_eq!(core.get_moment_settings().unwrap(), initial);
        }

        let updated = core
            .update_moment_settings(
                serde_json::json!({
                    "auto_reply": false,
                    "banter_level": "lively",
                    "concurrency": 9
                })
                .to_string(),
            )
            .unwrap();
        assert!(!updated.auto_reply);
        assert_eq!(updated.banter_level, "lively");
        assert_eq!(
            updated.concurrency,
            crate::moments::settings::MAX_CONCURRENCY
        );
    }

    #[test]
    fn moment_job_with_saved_provider_profile_does_not_reenter_storage_lock() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let profile = core
            .create_provider_profile(ProviderProfileInput {
                display_name: "Moments".to_owned(),
                kind: ProviderKindView::OpenAiCompatible,
                base_url: "https://api.openai.com/v1".to_owned(),
                model: "gpt-5.1".to_owned(),
                allow_insecure_http: false,
                context_window_tokens: None,
                response_reserve_tokens: None,
                reasoning_effort: None,
                use_responses_api: true,
            })
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({
                "model_preset": {
                    "profile_id": profile.id,
                    "kind": "openai_compatible",
                    "base_url": profile.base_url,
                    "api_key": "test-key",
                    "model": profile.model,
                    "allow_insecure_http": false
                }
            })
            .to_string(),
        )
        .unwrap();
        let character = core
            .create_character("Alice".to_owned(), "system".to_owned())
            .unwrap();

        let job_id = core
            .create_moment_post_job(character.id, Vec::new())
            .unwrap();
        assert!(
            core.list_moment_jobs()
                .unwrap()
                .iter()
                .any(|job| job.id == job_id)
        );
    }

    #[test]
    fn provider_profile_bound_to_moments_cannot_be_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let profile = core
            .create_provider_profile(ProviderProfileInput {
                display_name: "Moments".to_owned(),
                kind: ProviderKindView::OpenAiCompatible,
                base_url: "https://api.openai.com/v1".to_owned(),
                model: "gpt-5.1".to_owned(),
                allow_insecure_http: false,
                context_window_tokens: None,
                response_reserve_tokens: None,
                reasoning_effort: None,
                use_responses_api: true,
            })
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({
                "model_preset": {
                    "profile_id": profile.id,
                    "kind": "openai_compatible",
                    "base_url": profile.base_url,
                    "api_key": "test-key",
                    "model": profile.model,
                    "allow_insecure_http": false
                }
            })
            .to_string(),
        )
        .unwrap();

        let error = core.delete_models(vec![profile.id.clone()]).unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        assert!(
            core.list_provider_profiles()
                .unwrap()
                .iter()
                .any(|candidate| candidate.id == profile.id)
        );
    }

    #[tokio::test]
    async fn mcp_server_bound_to_moments_cannot_be_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let server = core
            .create_mcp_server(McpServerInput {
                display_name: "Images".to_owned(),
                server_url: "https://example.com/mcp".to_owned(),
                allow_insecure_http: false,
                enabled: false,
            })
            .await
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({
                "image_tool": {
                    "server_id": server.id,
                    "tool_name": "generate_image",
                    "arguments_json": "{\"prompt\":\"{{prompt}}\"}"
                }
            })
            .to_string(),
        )
        .unwrap();

        let error = core.delete_mcp_server(server.id.clone()).await.unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        assert!(
            core.list_mcp_servers()
                .await
                .iter()
                .any(|candidate| candidate.id == server.id)
        );
    }

    #[test]
    fn album_api_roundtrip_and_photo_loader() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();

        let buckets = core.album_buckets().unwrap();
        assert!(buckets.is_empty());

        let photos = core.album_photos(None).unwrap();
        assert!(photos.is_empty());

        let report = core.scan_unmaterialized_tool_images().unwrap();
        assert_eq!(report.materialized_images, 0);
    }

    #[test]
    fn chat_tool_images_display_and_enter_album_after_continue_and_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_string_lossy().into_owned(), false).unwrap();
        let storage = &core.inner.storage;
        let conversation = storage.create_conversation("Images").unwrap();
        let first = storage
            .start_generation(&conversation.id, "image", &[], "mock")
            .unwrap();
        let mut ids = Vec::new();
        for round in 0..2 {
            let generation_id = if round == 0 {
                first.generation_id.clone()
            } else {
                storage
                    .prepare_continue_assistant_stage_a(
                        &conversation.id,
                        &first.assistant_message_id,
                        "mock",
                    )
                    .unwrap()
                    .generation_id
            };
            let attachment = crate::asset::materialize_image_bytes(
                storage.asset_store(),
                crate::asset::tests::MIN_PNG,
            )
            .unwrap();
            ids.push(attachment.attachment_id.clone());
            storage
                .finish_generation(
                    &generation_id,
                    &first.assistant_message_id,
                    crate::domain::GenerationStatus::Completed,
                    &[
                        MessagePart::Text {
                            text: format!("round {round}"),
                        },
                        MessagePart::ToolResult {
                            call_id: format!("call-{round}"),
                            name: "generate_image".into(),
                            result: crate::tool::ToolResult::Success {
                                output: serde_json::json!({}),
                                attachments: vec![attachment],
                            },
                        },
                    ],
                    None,
                )
                .unwrap();
            let messages = core.load_messages(conversation.id.clone()).unwrap();
            let assistant = messages
                .iter()
                .find(|message| message.id == first.assistant_message_id)
                .unwrap();
            let images: Vec<_> = assistant
                .parts
                .iter()
                .filter(|part| part.kind == MessagePartKindView::Image)
                .collect();
            assert_eq!(images.len(), ids.len());
            for (image, id) in images.iter().zip(&ids) {
                assert_eq!(image.asset_id.as_ref(), Some(id));
                assert!(std::path::Path::new(image.reference.as_ref().unwrap()).is_file());
            }
            assert_eq!(core.album_photos(None).unwrap().len(), ids.len());
        }
        drop(core);
        let reopened = KeveraCore::open(temp.path().to_string_lossy().into_owned(), false).unwrap();
        let messages = reopened.load_messages(conversation.id).unwrap();
        let assistant = messages
            .iter()
            .find(|message| message.id == first.assistant_message_id)
            .unwrap();
        assert_eq!(
            assistant
                .parts
                .iter()
                .filter(|part| part.kind == MessagePartKindView::Image)
                .count(),
            2
        );
        assert_eq!(reopened.album_photos(None).unwrap().len(), 2);
    }

    #[test]
    fn user_moment_imports_images_into_canonical_assets() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.png");
        std::fs::write(&source, crate::asset::tests::MIN_PNG).unwrap();
        let core = KeveraCore::open(
            temp.path().join("data").to_string_lossy().into_owned(),
            false,
        )
        .unwrap();

        let post = core
            .compose_user_moment(String::new(), vec![source.to_string_lossy().into_owned()])
            .unwrap();
        assert_eq!(post.images.len(), 1);

        let asset = core
            .get_asset(post.images[0].asset_id.clone())
            .unwrap()
            .expect("Moment image asset exists");
        assert_eq!(asset.mime_type, "image/png");
        assert!(std::path::Path::new(&asset.display_path).is_file());
        let conn = core.inner.storage.lock().unwrap();
        let origin: String = conn
            .query_row(
                "SELECT origin FROM assets WHERE id = ?1",
                [post.images[0].asset_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(origin, "upload");
    }

    #[test]
    fn user_moment_reply_rejects_a_target_from_another_post() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let first = core
            .compose_user_moment("first".to_owned(), Vec::new())
            .unwrap();
        let first_comment = core
            .add_user_moment_comment(first.id, "first comment".to_owned(), None)
            .unwrap();
        let second = core
            .compose_user_moment("second".to_owned(), Vec::new())
            .unwrap();

        let error = core
            .add_user_moment_comment(
                second.id.clone(),
                "cross-post reply".to_owned(),
                Some(first_comment.id),
            )
            .unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        let second_after = core
            .moment_feed()
            .unwrap()
            .into_iter()
            .find(|post| post.id == second.id)
            .unwrap();
        assert!(second_after.comments.is_empty());
    }

    #[test]
    fn provider_profile_api_validation_and_fields() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();

        // 1. Invalid reasoning effort is rejected
        let input_invalid_effort = ProviderProfileInput {
            display_name: "Test".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("hyperdrive".to_owned()),
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_invalid_effort)
            .unwrap_err();
        assert!(err.debug_context.contains("Invalid reasoning effort"));

        // 2. Responses API for non-OpenAI provider is rejected
        let input_gemini_responses = ProviderProfileInput {
            display_name: "Gemini".to_owned(),
            kind: ProviderKindView::Gemini,
            base_url: "".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: true,
        };
        let err = core
            .create_provider_profile(input_gemini_responses)
            .unwrap_err();
        assert!(
            err.debug_context
                .contains("Responses API is only supported for OpenAI")
        );

        // 3. Gemini insecure HTTP without allow_insecure_http is rejected
        let input_gemini_insecure = ProviderProfileInput {
            display_name: "Gemini Insecure".to_owned(),
            kind: ProviderKindView::Gemini,
            base_url: "http://192.168.1.10:8080".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_gemini_insecure)
            .unwrap_err();
        assert!(err.debug_context.contains("uses unencrypted HTTP"));

        // Credentials must never be accepted as part of a persisted base URL.
        let input_with_url_credentials = ProviderProfileInput {
            display_name: "Credential URL".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://user:secret@example.com/v1".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_with_url_credentials)
            .unwrap_err();
        assert!(err.debug_context.contains("credentials"));

        // 4. Valid OpenAI profile with effort and responses api succeeds
        let input_valid_openai = ProviderProfileInput {
            display_name: "OpenAI Responses".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("HIGH".to_owned()),
            use_responses_api: true,
        };
        let view = core.create_provider_profile(input_valid_openai).unwrap();
        assert_eq!(view.reasoning_effort, Some("high".to_owned()));
        assert!(view.use_responses_api);

        // 5. Update profile updates effort and responses api
        let update_input = ProviderProfileInput {
            display_name: "OpenAI Chat".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("off".to_owned()),
            use_responses_api: false,
        };
        let updated = core
            .update_provider_profile(view.id.clone(), update_input)
            .unwrap();
        assert_eq!(updated.reasoning_effort, Some("off".to_owned()));
        assert!(!updated.use_responses_api);
    }

    #[test]
    fn display_settings_default_on_fresh_open() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let s = core.get_display_settings().unwrap();
        assert_eq!(s, DisplaySettings::default());
        assert_eq!(s.theme_mode, "system");
        assert_eq!(s.locale, "system");
        assert_eq!(s.refresh_rate_mode, "adaptive");
    }

    #[test]
    fn display_settings_roundtrip_and_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().to_str().unwrap().to_owned();
        let core = KeveraCore::open(path.clone(), false).unwrap();
        let mut s = core.get_display_settings().unwrap();
        s.theme_mode = "dark".into();
        s.locale = "zh_Hans".into();
        s.refresh_rate_mode = "balanced".into();
        s.auto_collapse_code_block = true;
        core.set_display_settings(s.clone()).unwrap();
        assert_eq!(core.get_display_settings().unwrap(), s);
        drop(core);
        let core = KeveraCore::open(path, false).unwrap();
        assert_eq!(core.get_display_settings().unwrap().theme_mode, "dark");
        assert_eq!(core.get_display_settings().unwrap().locale, "zh_Hans");
        assert_eq!(
            core.get_display_settings().unwrap().refresh_rate_mode,
            "balanced"
        );
        assert!(
            core.get_display_settings()
                .unwrap()
                .auto_collapse_code_block
        );
    }

    #[test]
    fn display_settings_reject_invalid_refresh_mode() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let mut settings = core.get_display_settings().unwrap();
        settings.refresh_rate_mode = "maximum".into();
        assert!(core.set_display_settings(settings).is_err());
        assert_eq!(
            core.get_display_settings().unwrap().refresh_rate_mode,
            "adaptive"
        );
    }

    #[test]
    fn display_settings_partial_json_fills_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        {
            let conn = core.inner.storage.lock().unwrap();
            save_business_setting(&conn, BUSINESS_KEY_DISPLAY, r#"{"theme_mode":"dark"}"#).unwrap();
        }
        let s = core.get_display_settings().unwrap();
        assert_eq!(s.theme_mode, "dark");
        assert_eq!(s.locale, "system");
        assert_eq!(s.refresh_rate_mode, "adaptive");
        assert!(s.markdown_user);
        assert_eq!(s.auto_collapse_code_block_lines, 2);
    }

    #[test]
    fn scene_state_variable_bridge_preserves_all_supported_types() {
        let state = crate::scene_state::SceneState::try_from(SceneStateInput {
            scene: EnvironmentStateView::default(),
            characters: Vec::new(),
            variables: vec![
                CustomVariableView {
                    key: "text".to_owned(),
                    type_name: "string".to_owned(),
                    string_value: Some("value".to_owned()),
                    number_value: None,
                    integer_value: None,
                    bool_value: None,
                },
                CustomVariableView {
                    key: "flag".to_owned(),
                    type_name: "bool".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: None,
                    bool_value: Some(true),
                },
                CustomVariableView {
                    key: "count".to_owned(),
                    type_name: "integer".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: Some(9_007_199_254_740_993),
                    bool_value: None,
                },
                CustomVariableView {
                    key: "ratio".to_owned(),
                    type_name: "number".to_owned(),
                    string_value: None,
                    number_value: Some(1.25),
                    integer_value: None,
                    bool_value: None,
                },
            ],
            locked_fields: vec!["/scene/location".to_owned()],
        })
        .unwrap();

        assert_eq!(
            state.variables["count"],
            crate::scene_state::CustomVariableValue::Integer(9_007_199_254_740_993)
        );
        assert_eq!(
            state.variables["flag"],
            crate::scene_state::CustomVariableValue::Bool(true)
        );
        assert!(state.locked_fields.contains("scene.location"));

        let view = SceneStateView::from(state);
        let count = view
            .variables
            .iter()
            .find(|variable| variable.key == "count")
            .unwrap();
        assert_eq!(count.type_name, "integer");
        assert_eq!(count.integer_value, Some(9_007_199_254_740_993));
        assert_eq!(count.number_value, None);
        let flag = view
            .variables
            .iter()
            .find(|variable| variable.key == "flag")
            .unwrap();
        assert_eq!(flag.type_name, "bool");
        assert_eq!(flag.bool_value, Some(true));
    }

    #[test]
    fn scene_state_variable_bridge_rejects_unknown_or_missing_typed_values() {
        for variable in [
            CustomVariableView {
                key: "bad".to_owned(),
                type_name: "boolean".to_owned(),
                string_value: None,
                number_value: None,
                integer_value: None,
                bool_value: Some(true),
            },
            CustomVariableView {
                key: "missing".to_owned(),
                type_name: "integer".to_owned(),
                string_value: None,
                number_value: None,
                integer_value: None,
                bool_value: None,
            },
        ] {
            let result = crate::scene_state::SceneState::try_from(SceneStateInput {
                scene: EnvironmentStateView::default(),
                characters: Vec::new(),
                variables: vec![variable],
                locked_fields: Vec::new(),
            });
            assert!(result.is_err());
        }
    }

    #[test]
    fn prompt_inspection_entry_reports_estimated_tokens() {
        let view = PromptInspectionEntryView::from(crate::prompt::PromptInspectionEntry {
            role: CanonicalMessageRole::System,
            source: PromptSource::System,
            content: "你好abcd".to_owned(),
        });
        assert_eq!(view.estimated_tokens, 3);

        let scene_view = PromptInspectionEntryView::from(crate::prompt::PromptInspectionEntry {
            role: CanonicalMessageRole::System,
            source: PromptSource::SceneState {
                snapshot_id: Some("snapshot-1".to_owned()),
                anchor_message_id: Some("message-2".to_owned()),
            },
            content: "scene payload".to_owned(),
        });
        assert_eq!(scene_view.source, "scene_state");
        assert_eq!(scene_view.source_name, None);
        assert_eq!(scene_view.scene_snapshot_id.as_deref(), Some("snapshot-1"));
        assert_eq!(
            scene_view.scene_anchor_message_id.as_deref(),
            Some("message-2")
        );
    }
}

#[cfg(test)]
mod regression_restore_secret {
    use super::*;
    #[test]
    fn regression_restore_does_not_rebind_old_moments_credential() {
        let source_dir = tempfile::tempdir().unwrap();
        let source = KeveraCore::open(source_dir.path().to_str().unwrap().into(), false).unwrap();
        source.update_moment_settings(serde_json::json!({"model_preset": {
            "kind":"openai_compatible", "base_url":"https://restored.example/v1", "model":"test", "api_key":""
        }}).to_string()).unwrap();
        let archive = source.prepare_full_backup(None).unwrap();
        let live_dir = tempfile::tempdir().unwrap();
        let live = KeveraCore::open(live_dir.path().to_str().unwrap().into(), false).unwrap();
        live.set_moments_preset_api_key(Some("audit-placeholder-credential".into()));
        live.apply_restore(archive.local_path).unwrap();
        let restored = live.get_moment_settings().unwrap().model_preset.unwrap();
        assert_eq!(
            restored.base_url.as_deref(),
            Some("https://restored.example/v1")
        );
        assert!(
            restored.api_key.is_empty(),
            "restored provider inherited an unrelated pre-restore credential"
        );
    }
}
