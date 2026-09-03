use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use futures_util::StreamExt;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use crate::{
    api::{GenerationEvent, ToolStateView},
    context_projection::ContextProjection,
    domain::{ConversationSummary, GenerationStatus, MessagePart},
    error::CoreError,
    mcp::{McpManager, McpServerStatus},
    prompt::{PromptAssembler, PromptAssembly, PromptInspectionEntry},
    provider::{
        AssetResolver, CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart,
        CanonicalMessageRole, GeminiInteractionsConfig, GeminiInteractionsProvider, MockProvider,
        NewProviderContinuation, OpenAiCompatibleConfig, OpenAiCompatibleProvider,
        OpenAiResponsesProvider, Provider, ProviderContinuation, ProviderEvent, ReasoningEffort,
        TokenUsage,
    },
    storage::{EditUserMessageParams, Storage},
    tool::{ToolError, ToolExecution, ToolResult, ToolRunStatus, ToolRuntime},
};

const MAX_TOOL_ITERATIONS: usize = 8;

pub trait EventSink: Send + Sync {
    fn add(&self, event: GenerationEvent);
    fn add_error(&self, error: CoreError);
}

struct SessionControl {
    conversation_id: String,
    cancellation: CancellationToken,
    abort: AbortHandle,
}

struct SessionContext {
    generation_id: String,
    assistant_message_id: String,
    provider_name: String,
    provider_model: String,
}

/// Phase 17 continue prompt: delivered as the synthetic current user turn so
/// layout ordering, trigger matching, and budget accounting all apply.
const CONTINUE_INSTRUCTION: &str = "Continue your last reply exactly where it stopped. Output only the continuation text; do not repeat earlier text and do not add commentary.";

/// Phase 17 impersonate prompt: asks the model to draft the user's next
/// message; the persona block (if bound) is already part of the assembled
/// prompt.
const IMPERSONATE_INSTRUCTION: &str = "Draft the next message the user would send in this conversation, written in their voice. Output only the message text.";

pub struct CoreInner {
    pub storage: Arc<Storage>,
    executor: GenerationExecutor,
    pub(crate) tool_runtime: Arc<ToolRuntime>,
    pub(crate) mcp_manager: McpManager,
    provider: Mutex<ActiveProvider>,
    generation_state: Mutex<GenerationState>,
    prompt_budget: Mutex<Option<crate::prompt::budget::PromptBudgetSpec>>,
    moments_preset_api_key: Mutex<Option<String>>,
}

struct GenerationState {
    sessions: HashMap<String, SessionControl>,
    active_conversation_id: Option<String>,
    tool_runtime_mutation_active: bool,
    storage_degraded: Option<CoreError>,
}

pub(crate) struct ToolRuntimeMutationReservation {
    core: Arc<CoreInner>,
    active: bool,
}

impl Drop for ToolRuntimeMutationReservation {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if let Ok(mut state) = self.core.generation_state.lock() {
            state.tool_runtime_mutation_active = false;
        }
    }
}

pub(crate) struct ConversationReservation {
    core: Arc<CoreInner>,
    conversation_id: String,
    active: bool,
}

impl ConversationReservation {
    pub(crate) fn disarm(mut self) {
        self.active = false;
    }
}

impl Drop for ConversationReservation {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if let Ok(mut state) = self.core.generation_state.lock()
            && state.active_conversation_id.as_deref() == Some(&self.conversation_id)
        {
            state.active_conversation_id = None;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Mock,
    OpenAiCompatible,
    Gemini,
}

struct ActiveProvider {
    instance: Arc<dyn Provider>,
    summary: ProviderSummary,
}

impl CoreInner {
    #[cfg(test)]
    pub fn new(storage: Storage) -> Result<Self, CoreError> {
        Self::new_with_debug_tools(storage, cfg!(test))
    }

    pub fn new_with_debug_tools(
        storage: Storage,
        enable_debug_tools: bool,
    ) -> Result<Self, CoreError> {
        let mcp_manager = McpManager::new();
        mcp_manager.sync_from_storage(&storage)?;
        Ok(Self {
            storage: Arc::new(storage),
            executor: GenerationExecutor::new()?,
            tool_runtime: Arc::new(if enable_debug_tools {
                ToolRuntime::with_echo()
            } else {
                ToolRuntime::empty()
            }),
            mcp_manager,
            provider: Mutex::new(ActiveProvider {
                instance: Arc::new(MockProvider::default()),
                summary: ProviderSummary {
                    kind: ProviderKind::Mock,
                    base_url: None,
                    model: "deterministic".to_owned(),
                },
            }),
            generation_state: Mutex::new(GenerationState {
                sessions: HashMap::new(),
                active_conversation_id: None,
                tool_runtime_mutation_active: false,
                storage_degraded: None,
            }),
            prompt_budget: Mutex::new(None),
            moments_preset_api_key: Mutex::new(None),
        })
    }

    pub fn async_handle(&self) -> &tokio::runtime::Handle {
        self.executor.handle()
    }

    pub fn set_moments_preset_api_key(&self, key: Option<String>) {
        if let Ok(mut lock) = self.moments_preset_api_key.lock() {
            *lock = key;
        }
    }

    pub fn moments_preset_api_key(&self) -> Option<String> {
        self.moments_preset_api_key
            .lock()
            .ok()
            .and_then(|k| k.clone())
    }

    pub fn configure_prompt_budget(
        &self,
        context_window_tokens: Option<u64>,
        response_reserve_tokens: Option<u64>,
    ) -> Result<(), CoreError> {
        let spec = match (context_window_tokens, response_reserve_tokens) {
            (Some(window), Some(reserve)) => {
                let spec = crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: window,
                    response_reserve_tokens: reserve,
                };
                spec.validate()?;
                Some(spec)
            }
            (None, None) => None,
            _ => {
                return Err(CoreError::invalid_input(
                    "Both context window and response reserve must be set together, or both unset.",
                ));
            }
        };
        let mut guard = self
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))?;
        *guard = spec;
        Ok(())
    }

    pub(crate) fn get_prompt_budget(
        &self,
    ) -> Result<Option<crate::prompt::budget::PromptBudgetSpec>, CoreError> {
        self.prompt_budget
            .lock()
            .map(|guard| *guard)
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))
    }

    pub fn provider_summary(&self) -> Result<ProviderSummary, CoreError> {
        self.provider
            .lock()
            .map(|provider| provider.summary.clone())
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))
    }

    pub(crate) fn snapshot_active_provider(
        &self,
    ) -> Result<(Arc<dyn Provider>, ProviderSummary), CoreError> {
        let guard = self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
        Ok((guard.instance.clone(), guard.summary.clone()))
    }

    pub fn use_mock_provider(&self) -> Result<ProviderSummary, CoreError> {
        let active = ActiveProvider {
            instance: Arc::new(MockProvider::default()),
            summary: ProviderSummary {
                kind: ProviderKind::Mock,
                base_url: None,
                model: "deterministic".to_owned(),
            },
        };
        let summary = active.summary.clone();
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? = active;
        *self
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))? = None;
        self.storage.clear_active_provider_profile_id()?;
        Ok(summary)
    }

    pub fn activate_provider_profile(
        &self,
        id: &str,
        api_key: &str,
    ) -> Result<ProviderSummary, CoreError> {
        {
            let state = self
                .generation_state
                .lock()
                .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
            if state.active_conversation_id.is_some() || !state.sessions.is_empty() {
                return Err(CoreError::invalid_input(
                    "Cannot switch providers while a generation is active.",
                ));
            }
        }

        let profile = self
            .storage
            .get_provider_profile(id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;

        let (instance, summary): (Arc<dyn Provider>, ProviderSummary) = match profile.kind.as_str()
        {
            "openai_compatible" => {
                let config = OpenAiCompatibleConfig {
                    base_url: profile.base_url.clone(),
                    api_key: api_key.to_owned(),
                    model: profile.model.clone(),
                    allow_insecure_http: profile.allow_insecure_http,
                    reasoning_effort: profile
                        .reasoning_effort
                        .as_deref()
                        .and_then(ReasoningEffort::parse),
                };
                let instance: Arc<dyn Provider> = if profile.use_responses_api {
                    Arc::new(OpenAiResponsesProvider::new(config.clone())?)
                } else {
                    Arc::new(OpenAiCompatibleProvider::new(config.clone())?)
                };
                let s = ProviderSummary {
                    kind: ProviderKind::OpenAiCompatible,
                    base_url: Some(config.base_url.trim().trim_end_matches('/').to_owned()),
                    model: config.model.trim().to_owned(),
                };
                (instance, s)
            }
            "gemini" => {
                let config = GeminiInteractionsConfig {
                    api_key: api_key.to_owned(),
                    model: profile.model.clone(),
                    reasoning_effort: profile
                        .reasoning_effort
                        .as_deref()
                        .and_then(ReasoningEffort::parse),
                    allow_insecure_http: profile.allow_insecure_http,
                };
                let p = if profile.base_url.trim().is_empty() {
                    GeminiInteractionsProvider::new(config.clone())?
                } else {
                    GeminiInteractionsProvider::new_with_base_url(
                        config.clone(),
                        &profile.base_url,
                    )?
                };
                let s = ProviderSummary {
                    kind: ProviderKind::Gemini,
                    base_url: (!profile.base_url.trim().is_empty())
                        .then(|| profile.base_url.trim().trim_end_matches('/').to_owned()),
                    model: config.model.trim().to_owned(),
                };
                (Arc::new(p), s)
            }
            other => {
                return Err(CoreError::invalid_input(format!(
                    "Unknown provider kind: {other}"
                )));
            }
        };

        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance,
                summary: summary.clone(),
            };

        match (
            profile.context_window_tokens,
            profile.response_reserve_tokens,
        ) {
            (Some(window), Some(reserve)) => {
                let spec = crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: window,
                    response_reserve_tokens: reserve,
                };
                spec.validate()?;
                *self
                    .prompt_budget
                    .lock()
                    .map_err(|_| CoreError::internal("prompt budget lock poisoned"))? = Some(spec);
            }
            _ => {
                *self
                    .prompt_budget
                    .lock()
                    .map_err(|_| CoreError::internal("prompt budget lock poisoned"))? = None;
            }
        }

        self.storage.set_active_provider_profile_id(id)?;

        Ok(summary)
    }

    pub fn delete_provider_profile(&self, id: &str) -> Result<(), CoreError> {
        let active_id = self.storage.get_active_provider_profile_id()?;
        if active_id.as_deref() == Some(id) {
            return Err(CoreError::invalid_input(
                "Activate another provider before deleting this one.",
            ));
        }
        self.storage.delete_provider_profile(id)?;
        Ok(())
    }

    pub fn configure_open_ai_compatible(
        &self,
        base_url: String,
        api_key: String,
        model: String,
        allow_insecure_http: bool,
    ) -> Result<ProviderSummary, CoreError> {
        let config = OpenAiCompatibleConfig {
            base_url,
            api_key,
            model,
            allow_insecure_http,
            reasoning_effort: None,
        };
        let instance = OpenAiCompatibleProvider::new(config.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::OpenAiCompatible,
            base_url: Some(config.base_url.trim().trim_end_matches('/').to_owned()),
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: Arc::new(instance),
                summary: summary.clone(),
            };
        Ok(summary)
    }

    pub fn configure_gemini(
        &self,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummary, CoreError> {
        let config = GeminiInteractionsConfig {
            api_key,
            model,
            reasoning_effort: None,
            allow_insecure_http: false,
        };
        let instance = GeminiInteractionsProvider::new(config.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::Gemini,
            base_url: None,
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: Arc::new(instance),
                summary: summary.clone(),
            };
        Ok(summary)
    }

    pub(crate) fn reserve_tool_runtime_mutation(
        self: &Arc<Self>,
    ) -> Result<ToolRuntimeMutationReservation, CoreError> {
        let mut state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.active_conversation_id.is_some() || !state.sessions.is_empty() {
            return Err(CoreError::invalid_input(
                "MCP settings cannot change during generation.",
            ));
        }
        if state.tool_runtime_mutation_active {
            return Err(CoreError::runtime_busy(
                "MCP tools are currently being updated. Try again after the operation finishes.",
            ));
        }
        state.tool_runtime_mutation_active = true;
        Ok(ToolRuntimeMutationReservation {
            core: Arc::clone(self),
            active: true,
        })
    }

    pub(crate) fn reserve_conversation(
        self: &Arc<Self>,
        conversation_id: &str,
    ) -> Result<ConversationReservation, CoreError> {
        let mut state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.tool_runtime_mutation_active {
            return Err(CoreError::runtime_busy(
                "MCP tools are currently being updated. Try again after the operation finishes.",
            ));
        }
        if state.active_conversation_id.is_some() || !state.sessions.is_empty() {
            return Err(CoreError::conversation_busy());
        }
        state.active_conversation_id = Some(conversation_id.to_owned());
        Ok(ConversationReservation {
            core: Arc::clone(self),
            conversation_id: conversation_id.to_owned(),
            active: true,
        })
    }

    pub fn start_generation(
        self: &Arc<Self>,
        conversation_id: String,
        user_text: String,
        image_paths: Vec<String>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let user_text = user_text.trim().to_owned();
        if user_text.is_empty() && image_paths.is_empty() {
            return Err(CoreError::invalid_input("Message cannot be empty."));
        }

        let mut imported_assets = Vec::new();
        for path in &image_paths {
            match self.storage.asset_store().import_file(
                path,
                None,
                crate::asset::AssetOrigin::Upload,
            ) {
                Ok(asset) => imported_assets.push(asset),
                Err(error) => {
                    for imported in imported_assets {
                        let _ = self
                            .storage
                            .asset_store()
                            .delete_file(&imported.relative_path);
                    }
                    return Err(error);
                }
            }
        }

        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = match self.storage.start_generation(
            &conversation_id,
            &user_text,
            &imported_assets,
            provider_name,
        ) {
            Ok(started) => started,
            Err(error) => {
                for imported in imported_assets {
                    let _ = self
                        .storage
                        .asset_store()
                        .delete_file(&imported.relative_path);
                }
                return Err(error);
            }
        };
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "",
        )
    }

    pub fn edit_user_message(
        &self,
        conversation_id: String,
        user_message_id: String,
        new_text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(&conversation_id)?;
        let mut imported_assets = Vec::new();
        for path in &new_image_paths {
            match self.storage.asset_store().import_file(
                path,
                None,
                crate::asset::AssetOrigin::Upload,
            ) {
                Ok(asset) => imported_assets.push(asset),
                Err(error) => {
                    for imported in imported_assets {
                        let _ = self
                            .storage
                            .asset_store()
                            .delete_file(&imported.relative_path);
                    }
                    return Err(error);
                }
            }
        }
        let result = self
            .storage
            .edit_user_message_stage_a(EditUserMessageParams {
                conversation_id: &conversation_id,
                user_message_id: &user_message_id,
                new_text: &new_text,
                retained_asset_ids: &retained_asset_ids,
                new_assets: &imported_assets,
                regenerate: false,
                provider: "",
            });
        if result.is_err() {
            for imported in imported_assets {
                let _ = self
                    .storage
                    .asset_store()
                    .delete_file(&imported.relative_path);
            }
        }
        result.map(|_| ())
    }

    pub fn edit_user_message_and_regenerate(
        self: &Arc<Self>,
        conversation_id: String,
        user_message_id: String,
        new_text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let mut imported_assets = Vec::new();
        for path in &new_image_paths {
            match self.storage.asset_store().import_file(
                path,
                None,
                crate::asset::AssetOrigin::Upload,
            ) {
                Ok(asset) => imported_assets.push(asset),
                Err(error) => {
                    for imported in imported_assets {
                        let _ = self
                            .storage
                            .asset_store()
                            .delete_file(&imported.relative_path);
                    }
                    return Err(error);
                }
            }
        }
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = match self
            .storage
            .edit_user_message_stage_a(EditUserMessageParams {
                conversation_id: &conversation_id,
                user_message_id: &user_message_id,
                new_text: &new_text,
                retained_asset_ids: &retained_asset_ids,
                new_assets: &imported_assets,
                regenerate: true,
                provider: provider_name,
            }) {
            Ok(Some(started)) => started,
            Ok(None) => {
                return Err(CoreError::internal(
                    "edit_user_message_stage_a did not start generation",
                ));
            }
            Err(error) => {
                for imported in imported_assets {
                    let _ = self
                        .storage
                        .asset_store()
                        .delete_file(&imported.relative_path);
                }
                return Err(error);
            }
        };
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "",
        )
    }

    pub fn regenerate_assistant(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = self.storage.prepare_regenerate_assistant_stage_a(
            &conversation_id,
            &assistant_message_id,
            provider_name,
        )?;
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "",
        )
    }

    pub fn retry_generation(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = self.storage.prepare_retry_generation_stage_a(
            &conversation_id,
            &assistant_message_id,
            provider_name,
        )?;
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "",
        )
    }

    /// Phase 17 continue: extends the visible tail assistant message with a
    /// new generation whose output is appended to the original text on
    /// completion; failures leave the original untouched.
    pub fn continue_generation(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = self.storage.prepare_continue_assistant_stage_a(
            &conversation_id,
            &assistant_message_id,
            provider_name,
        )?;
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            CONTINUE_INSTRUCTION,
        )
    }

    /// Phase 17 impersonate: drafts the user's next message into the event
    /// stream (composer draft on the Flutter side). Nothing is persisted as a
    /// message; events reference the conversation only.
    pub fn impersonate_next_user_message(
        self: &Arc<Self>,
        conversation_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = {
            let active = self
                .provider
                .lock()
                .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
            (Arc::clone(&active.instance), active.summary.clone())
        };
        let provider_name = match provider_summary.kind {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Gemini => "gemini_interactions",
        };
        let started = self
            .storage
            .prepare_impersonate_stage_a(&conversation_id, provider_name)?;
        self.launch_generation_session(
            conversation_id,
            crate::storage::StartedGeneration {
                generation_id: started.generation_id,
                assistant_message_id: String::new(),
                user_message_id: None,
            },
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            IMPERSONATE_INSTRUCTION,
        )
    }

    /// Phase 17 swipe browsing: switches the visible variant of a swipe group
    /// without touching any other message.
    pub fn select_variant(&self, conversation_id: &str, message_id: &str) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage.select_variant(conversation_id, message_id)
    }

    pub fn delete_message_and_subsequent(
        &self,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage
            .delete_message_and_subsequent(conversation_id, message_id)
    }

    pub fn truncate_conversation_after(
        &self,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage
            .truncate_conversation_after(conversation_id, message_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn launch_generation_session(
        self: &Arc<Self>,
        conversation_id: String,
        started: crate::storage::StartedGeneration,
        provider: Arc<dyn Provider>,
        provider_name: &'static str,
        provider_model: String,
        sink: Arc<dyn EventSink>,
        reservation: ConversationReservation,
        current_user_input: &str,
    ) -> Result<String, CoreError> {
        let generation_id = started.generation_id.clone();
        let assistant_message_id = started.assistant_message_id.clone();
        let user_message_id = started.user_message_id.clone();
        let prepared = (|| {
            let continuations = self
                .storage
                .load_provider_continuations(&conversation_id, provider_name)?;
            let prompt = self.assemble_prompt(
                &conversation_id,
                current_user_input,
                user_message_id.as_deref(),
            )?;
            Ok::<_, CoreError>((continuations, prompt))
        })();
        let (continuations, prompt) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                let parts = [MessagePart::Error {
                    kind: format!("{:?}", error.kind).to_lowercase(),
                    message: error.user_message.clone(),
                }];
                self.storage.finish_generation(
                    &generation_id,
                    &assistant_message_id,
                    GenerationStatus::Failed,
                    &parts,
                    Some(&error),
                )?;
                sink.add(GenerationEvent::Started {
                    generation_id: generation_id.clone(),
                    assistant_message_id: assistant_message_id.clone(),
                });
                sink.add(GenerationEvent::Failed {
                    generation_id: generation_id.clone(),
                    assistant_message_id,
                    error,
                });
                return Ok(generation_id);
            }
        };
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let request = CanonicalGenerationRequest {
            messages: prompt.messages,
            continuations,
            tool_definitions: self.tool_runtime.definitions(),
            response_message_id: assistant_message_id.clone(),
            asset_resolver: Some(Arc::clone(&self.storage) as Arc<dyn AssetResolver>),
            cancellation: Some(task_cancellation.clone()),
        };
        let task_provider_model = provider_model.clone();
        let (start_sender, start_receiver) = tokio::sync::oneshot::channel();
        let storage = Arc::clone(&self.storage);
        let tool_runtime = Arc::clone(&self.tool_runtime);
        let weak_inner = Arc::downgrade(self);
        let task_generation_id = generation_id.clone();
        let task_conversation_id = conversation_id.clone();
        let task = self.executor.handle().spawn(
            async move {
                if start_receiver.await.is_err() {
                    return;
                }
                let exit = run_session(
                    storage,
                    request,
                    provider,
                    tool_runtime,
                    SessionContext {
                        generation_id: task_generation_id.clone(),
                        assistant_message_id,
                        provider_name: provider_name.to_owned(),
                        provider_model: task_provider_model,
                    },
                    task_cancellation,
                    sink,
                )
                .await;
                if let Some(inner) = weak_inner.upgrade()
                    && let Ok(mut state) = inner.generation_state.lock()
                {
                    state.sessions.remove(&task_generation_id);
                    if state.active_conversation_id.as_deref() == Some(&task_conversation_id) {
                        state.active_conversation_id = None;
                    }
                    if let SessionExit::TerminalPersistenceFailed(error) = exit {
                        state.storage_degraded = Some(CoreError::storage_with_message(
                            "Local storage could not finalize the previous generation. Restart Kevera after resolving the storage problem.",
                            format!("terminal generation persistence failed: {}", error.debug_context),
                        ));
                    }
                }
            }
            .instrument(tracing::info_span!(
                "generation",
                generation_id = %generation_id,
                conversation_id = %conversation_id,
                provider = provider_name,
                model = %provider_model
            )),
        );
        self.generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?
            .sessions
            .insert(
                generation_id.clone(),
                SessionControl {
                    conversation_id,
                    cancellation,
                    abort: task.abort_handle(),
                },
            );
        reservation.disarm();
        let _ = start_sender.send(());
        Ok(generation_id)
    }

    pub(crate) fn inspect_prompt(
        &self,
        conversation_id: &str,
        current_user_input: &str,
    ) -> Result<Vec<PromptInspectionEntry>, CoreError> {
        self.assemble_prompt(conversation_id, current_user_input.trim(), None)
            .map(|assembly| assembly.inspection)
    }

    #[cfg(test)]
    pub fn start_text_generation(
        self: &Arc<Self>,
        conversation_id: String,
        user_text: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        self.start_generation(conversation_id, user_text, Vec::new(), sink)
    }

    fn assemble_prompt(
        &self,
        conversation_id: &str,
        current_user_input: &str,
        current_user_message_id: Option<&str>,
    ) -> Result<PromptAssembly, CoreError> {
        let configuration = self.storage.resolve_prompt_configuration(conversation_id)?;
        let messages = self.storage.load_messages(conversation_id)?;
        let projected = ContextProjection::project(messages, None)?;
        let budget = self.get_prompt_budget()?;

        match budget {
            None => Ok(PromptAssembler::assemble(
                &configuration,
                projected,
                current_user_input,
            )),
            Some(spec) => {
                let (mandatory_tokens, history_messages, current_turn_msg) =
                    calculate_mandatory_and_split_history(
                        &configuration,
                        projected.messages,
                        current_user_input,
                        current_user_message_id,
                    );
                let total_needed = spec
                    .response_reserve_tokens
                    .saturating_add(mandatory_tokens);
                if spec.context_window_tokens < total_needed {
                    return Err(CoreError::prompt_budget_exceeded(format!(
                        "Context window {} < mandatory {} + reserve {}",
                        spec.context_window_tokens, mandatory_tokens, spec.response_reserve_tokens
                    )));
                }
                let remaining = spec.context_window_tokens - total_needed;
                let budgeted = crate::prompt::budget::select_history_within_budget(
                    &history_messages,
                    remaining,
                );
                let crate::prompt::budget::BudgetedHistory {
                    kept,
                    dropped_message_count,
                    dropped_estimated_tokens,
                } = budgeted;
                let mut final_messages = kept;
                if let Some(current_msg) = current_turn_msg {
                    final_messages.push(current_msg);
                }
                let mut assembly = PromptAssembler::assemble(
                    &configuration,
                    crate::context_projection::ProjectedConversation {
                        messages: final_messages,
                    },
                    current_user_input,
                );
                if dropped_message_count > 0 {
                    // Surface the truncation boundary in the inspection list:
                    // right before the oldest kept history entry (or, when all
                    // history was dropped, before the current user input).
                    let entry = PromptInspectionEntry {
                        role: crate::provider::CanonicalMessageRole::System,
                        source: crate::prompt::PromptSource::HistoryTruncation {
                            dropped_message_count: dropped_message_count as u32,
                            dropped_estimated_tokens,
                        },
                        content: format!(
                            "已截断 {dropped_message_count} 条最旧历史消息（估算 {dropped_estimated_tokens} tokens）"
                        ),
                    };
                    let insert_at = assembly
                        .inspection
                        .iter()
                        .position(|candidate| {
                            matches!(
                                candidate.source,
                                crate::prompt::PromptSource::Conversation { .. }
                            )
                        })
                        .or_else(|| {
                            assembly.inspection.iter().position(|candidate| {
                                matches!(candidate.source, crate::prompt::PromptSource::CurrentUser)
                            })
                        })
                        .unwrap_or(assembly.inspection.len());
                    assembly.inspection.insert(insert_at, entry);
                }
                Ok(assembly)
            }
        }
    }
}

fn calculate_mandatory_and_split_history(
    configuration: &crate::prompt::PromptConfiguration,
    messages: Vec<crate::provider::CanonicalMessage>,
    current_user_input: &str,
    current_user_message_id: Option<&str>,
) -> (
    u64,
    Vec<crate::provider::CanonicalMessage>,
    Option<crate::provider::CanonicalMessage>,
) {
    use crate::prompt::estimator::{
        estimate_canonical_message_tokens, estimate_plain_block_tokens, estimate_text_tokens,
    };

    let mut mandatory = 0u64;

    mandatory += estimate_plain_block_tokens(&configuration.system_prompt);

    if let Some(character) = &configuration.character {
        mandatory += estimate_plain_block_tokens(&character.definition);
    }

    if let Some(persona) = &configuration.persona {
        mandatory += estimate_plain_block_tokens(&persona.content);
    }

    mandatory += estimate_plain_block_tokens(&configuration.scenario);

    for module in &configuration.custom_modules {
        if module.enabled {
            mandatory += estimate_plain_block_tokens(&module.content);
        }
    }

    for turn in &configuration.example_dialogue {
        if !turn.content.trim().is_empty() {
            mandatory += estimate_text_tokens(&turn.content)
                + crate::prompt::estimator::MESSAGE_OVERHEAD_TOKENS;
        }
    }

    if !current_user_input.trim().is_empty() {
        mandatory += estimate_text_tokens(current_user_input.trim())
            + crate::prompt::estimator::MESSAGE_OVERHEAD_TOKENS;
        (mandatory, messages, None)
    } else {
        let mut history = messages;
        let current_msg = if let Some(target_id) = current_user_message_id {
            if let Some(pos) = history
                .iter()
                .position(|m| m.source_message_id.as_deref() == Some(target_id))
            {
                Some(history.remove(pos))
            } else if history.last().map(|m| m.role)
                == Some(crate::provider::CanonicalMessageRole::User)
            {
                history.pop()
            } else {
                None
            }
        } else if history.last().map(|m| m.role)
            == Some(crate::provider::CanonicalMessageRole::User)
        {
            history.pop()
        } else {
            None
        };

        if let Some(ref msg) = current_msg {
            mandatory += estimate_canonical_message_tokens(msg);
        }

        (mandatory, history, current_msg)
    }
}

impl CoreInner {
    pub fn update_conversation_profile(
        &self,
        conversation_id: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: &str,
    ) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage.update_conversation_profile(
            conversation_id,
            character_id,
            persona_id,
            prompt_preset_id,
        )
    }

    pub fn rename_conversation(&self, conversation_id: &str, title: &str) -> Result<(), CoreError> {
        self.storage.rename_conversation(conversation_id, title)
    }

    pub fn set_conversation_pinned(
        &self,
        conversation_id: &str,
        pinned: bool,
    ) -> Result<(), CoreError> {
        self.storage
            .set_conversation_pinned(conversation_id, pinned)
    }

    pub fn set_conversation_archived(
        &self,
        conversation_id: &str,
        archived: bool,
    ) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage
            .set_conversation_archived(conversation_id, archived)
    }

    pub fn list_conversation_summaries(
        &self,
        archived: bool,
    ) -> Result<Vec<ConversationSummary>, CoreError> {
        self.storage.list_conversation_summaries(archived)
    }

    pub fn delete_conversation(&self, conversation_id: &str) -> Result<(), CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        self.storage.delete_conversation(conversation_id)
    }

    pub fn cancel_generation(&self, generation_id: &str) -> Result<bool, CoreError> {
        let state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        let Some(control) = state.sessions.get(generation_id) else {
            return Ok(false);
        };
        control.cancellation.cancel();
        Ok(true)
    }

    pub fn cancel_conversation_generation(&self, conversation_id: &str) -> Result<bool, CoreError> {
        let state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        let mut cancelled = false;
        for control in state.sessions.values() {
            if control.conversation_id == conversation_id {
                control.cancellation.cancel();
                cancelled = true;
            }
        }
        Ok(cancelled)
    }

    pub(crate) async fn list_mcp_servers(&self) -> Vec<McpServerStatus> {
        self.mcp_manager.list_status().await
    }

    pub(crate) async fn connect_mcp_server(
        self: &Arc<Self>,
        id: &str,
    ) -> Result<McpServerStatus, CoreError> {
        let _reservation = self.reserve_tool_runtime_mutation()?;
        self.mcp_manager
            .connect_server(id, &self.tool_runtime, self.storage.asset_store())
            .await
            .map_err(core_tool_error)
    }

    pub(crate) async fn disconnect_mcp_server(
        self: &Arc<Self>,
        id: &str,
    ) -> Result<McpServerStatus, CoreError> {
        let _reservation = self.reserve_tool_runtime_mutation()?;
        self.mcp_manager
            .disconnect_server(id, &self.tool_runtime)
            .await
            .map_err(core_tool_error)
    }

    pub fn ensure_conversation_not_busy(&self, conversation_id: &str) -> Result<(), CoreError> {
        let state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.active_conversation_id.as_deref() == Some(conversation_id) {
            return Err(CoreError::conversation_busy());
        }
        Ok(())
    }

    pub fn inspect_mutation_impact(
        &self,
        conversation_id: &str,
        from_message_id: Option<&str>,
    ) -> Result<crate::storage::MutationImpact, CoreError> {
        self.storage
            .inspect_mutation_impact(conversation_id, from_message_id)
    }

    pub fn prepare_conversation_export(
        &self,
        conversation_id: &str,
        format: crate::export::ExportFormat,
    ) -> Result<crate::export::PreparedExport, CoreError> {
        self.ensure_conversation_not_busy(conversation_id)?;
        let export = self
            .storage
            .get_conversation_export_projection(conversation_id)?;
        crate::export::prepare_export_file(self.storage.root_dir(), &export, format)
    }

    pub fn ensure_system_not_busy(&self) -> Result<(), CoreError> {
        let state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.active_conversation_id.is_some()
            || !state.sessions.is_empty()
            || state.tool_runtime_mutation_active
        {
            return Err(CoreError::conversation_busy());
        }
        Ok(())
    }

    pub fn prepare_full_backup(&self) -> Result<crate::backup::PreparedBackup, CoreError> {
        self.ensure_system_not_busy()?;

        let created_at_ms = crate::storage::now_ms()?;
        let tmp_dir = self.storage.root_dir().join("tmp").join("backups");
        std::fs::create_dir_all(&tmp_dir)?;

        let backup_id = uuid::Uuid::new_v4().to_string();
        let snapshot_db_path = tmp_dir.join(format!("{backup_id}_snapshot.sqlite"));
        let zip_filename = format!("Kevera-{created_at_ms}.kevera-backup");
        let dest_zip_path = tmp_dir.join(format!("{backup_id}_{zip_filename}"));

        self.storage.create_database_snapshot(&snapshot_db_path)?;
        let assets = self.storage.list_all_canonical_assets()?;

        let manifest_res = crate::backup::create_backup_archive(
            &snapshot_db_path,
            &assets,
            self.storage.root_dir(),
            &dest_zip_path,
            created_at_ms,
            1,
        );

        let _ = std::fs::remove_file(&snapshot_db_path);

        manifest_res?;

        Ok(crate::backup::PreparedBackup {
            local_path: dest_zip_path.to_string_lossy().to_string(),
            suggested_filename: zip_filename,
            mime_type: "application/octet-stream".to_owned(),
        })
    }

    pub fn apply_restore(&self, backup_archive_path: &str) -> Result<(), CoreError> {
        self.ensure_system_not_busy()?;

        let archive_path = std::path::Path::new(backup_archive_path);
        if !archive_path.exists() {
            return Err(CoreError::invalid_input(format!(
                "Backup archive not found: {backup_archive_path}"
            )));
        }

        let staging_base = self.storage.root_dir().join("tmp").join("restore_staging");
        let staging_id = uuid::Uuid::new_v4().to_string();
        let staging_dir = staging_base.join(&staging_id);
        std::fs::create_dir_all(&staging_dir)?;

        struct StagingGuard<'a>(&'a std::path::Path);
        impl Drop for StagingGuard<'_> {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(self.0);
            }
        }
        let _guard = StagingGuard(&staging_dir);

        let manifest = crate::backup::extract_and_validate_staging(archive_path, &staging_dir)?;

        let staged_db_path = staging_dir.join(&manifest.database.path);
        crate::backup::validate_staged_database(&staged_db_path, &manifest.assets)?;

        self.ensure_system_not_busy()?;

        self.storage.apply_restore(&staging_dir, &manifest)?;

        Ok(())
    }

    pub fn cleanup_prepared_file(&self, local_path: &str) -> Result<(), CoreError> {
        let path = std::path::Path::new(local_path);
        let root = self.storage.root_dir().join("tmp");
        if path.starts_with(&root) && path.is_file() {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }
}

fn core_tool_error(error: ToolError) -> CoreError {
    CoreError::tool(error.message, error.debug_context)
}

enum GenerationExecutor {
    Borrowed(tokio::runtime::Handle),
    Owned(tokio::runtime::Runtime),
}

impl GenerationExecutor {
    fn new() -> Result<Self, CoreError> {
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => Ok(Self::Borrowed(handle)),
            Err(_) => tokio::runtime::Runtime::new()
                .map(Self::Owned)
                .map_err(|error| {
                    CoreError::internal(format!("could not start async runtime: {error}"))
                }),
        }
    }

    fn handle(&self) -> &tokio::runtime::Handle {
        match self {
            Self::Borrowed(handle) => handle,
            Self::Owned(runtime) => runtime.handle(),
        }
    }
}

impl Drop for CoreInner {
    fn drop(&mut self) {
        if let Ok(state) = self.generation_state.get_mut() {
            for control in state.sessions.values() {
                control.cancellation.cancel();
                control.abort.abort();
            }
            state.sessions.clear();
            state.active_conversation_id = None;
            state.tool_runtime_mutation_active = false;
            state.storage_degraded = None;
        }
    }
}

#[derive(Debug)]
enum SessionExit {
    TerminalPersisted,
    TerminalPersistenceFailed(CoreError),
}

async fn run_session(
    storage: Arc<Storage>,
    mut request: CanonicalGenerationRequest,
    provider: Arc<dyn Provider>,
    tool_runtime: Arc<ToolRuntime>,
    context: SessionContext,
    cancellation: CancellationToken,
    sink: Arc<dyn EventSink>,
) -> SessionExit {
    let SessionContext {
        generation_id,
        assistant_message_id,
        provider_name,
        provider_model,
    } = context;
    sink.add(GenerationEvent::Started {
        generation_id: generation_id.clone(),
        assistant_message_id: assistant_message_id.clone(),
    });
    let mut parts = Vec::new();
    let mut usage = TokenUsage {
        input_tokens: None,
        output_tokens: None,
        total_tokens: None,
    };
    let mut tool_iterations = 0_usize;

    'provider_turn: loop {
        let mut stream = tokio::select! {
            biased;
            () = cancellation.cancelled() => {
                return finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
            }
            result = provider.generate(request.clone()) => match result {
                Ok(stream) => stream,
                Err(error) => {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        error,
                        &sink,
                    );
                }
            },
        };

        loop {
            let event = tokio::select! {
                biased;
                () = cancellation.cancelled() => {
                    return finish_cancelled(&storage, &generation_id, &assistant_message_id, &parts, &sink);
                }
                event = stream.next() => event,
            };
            let Some(event) = event else {
                if cancellation.is_cancelled() {
                    return finish_cancelled(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &parts,
                        &sink,
                    );
                } else {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        CoreError::protocol("provider stream ended without a terminal event"),
                        &sink,
                    );
                }
            };

            match event {
                ProviderEvent::TextDelta(delta) => {
                    append_text_part(&mut parts, &delta, false);
                    sink.add(GenerationEvent::TextDelta {
                        generation_id: generation_id.clone(),
                        assistant_message_id: assistant_message_id.clone(),
                        delta,
                    });
                }
                ProviderEvent::ReasoningDelta(delta) => {
                    append_text_part(&mut parts, &delta, true);
                    sink.add(GenerationEvent::ReasoningDelta {
                        generation_id: generation_id.clone(),
                        assistant_message_id: assistant_message_id.clone(),
                        delta,
                    });
                }
                ProviderEvent::UsageUpdated(update) => {
                    accumulate_usage(&mut usage, update);
                    sink.add(GenerationEvent::UsageUpdated {
                        generation_id: generation_id.clone(),
                        input_tokens: usage.input_tokens,
                        output_tokens: usage.output_tokens,
                        total_tokens: usage.total_tokens,
                    });
                }
                ProviderEvent::ToolCallsRequested {
                    calls,
                    continuation,
                } => {
                    if calls.is_empty() {
                        return finish_failed(
                            &storage,
                            &generation_id,
                            &assistant_message_id,
                            &mut parts,
                            CoreError::protocol("provider requested an empty tool-call turn"),
                            &sink,
                        );
                    }
                    if tool_iterations >= MAX_TOOL_ITERATIONS {
                        return finish_failed(
                            &storage,
                            &generation_id,
                            &assistant_message_id,
                            &mut parts,
                            CoreError::tool(
                                "The model requested too many tool rounds.",
                                "ToolLoopLimitExceeded",
                            ),
                            &sink,
                        );
                    }
                    tool_iterations += 1;
                    if let Some(continuation) = continuation {
                        upsert_current_continuation(
                            &mut request,
                            &assistant_message_id,
                            &provider_name,
                            &provider_model,
                            continuation,
                        );
                    }
                    parts.extend(
                        calls
                            .iter()
                            .cloned()
                            .map(|call| MessagePart::ToolCall { call }),
                    );
                    sync_current_response_message(&mut request, &parts);
                    for call in calls {
                        let tool_run = match storage.create_tool_run(&generation_id, &call) {
                            Ok(tool_run) => tool_run,
                            Err(error) => {
                                return finish_failed(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &mut parts,
                                    error,
                                    &sink,
                                );
                            }
                        };
                        if let Err(error) = storage.mark_tool_run_running(&tool_run.id) {
                            return finish_failed(
                                &storage,
                                &generation_id,
                                &assistant_message_id,
                                &mut parts,
                                error,
                                &sink,
                            );
                        }
                        sink.add(GenerationEvent::ToolStateUpdated {
                            generation_id: generation_id.clone(),
                            tool_run_id: tool_run.id.clone(),
                            tool_name: call.name.clone(),
                            status: ToolStateView::Running,
                        });

                        match tool_runtime.execute(&call, cancellation.clone()).await {
                            Ok(ToolExecution::Cancelled) => {
                                if let Err(error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Cancelled,
                                    None,
                                ) {
                                    sink.add_error(error.clone());
                                    return SessionExit::TerminalPersistenceFailed(error);
                                }
                                return finish_cancelled(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &parts,
                                    &sink,
                                );
                            }
                            Ok(ToolExecution::Result(result @ ToolResult::Success { .. })) => {
                                if let Err(error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Completed,
                                    Some(&result),
                                ) {
                                    return finish_failed(
                                        &storage,
                                        &generation_id,
                                        &assistant_message_id,
                                        &mut parts,
                                        error,
                                        &sink,
                                    );
                                }
                                parts.push(MessagePart::ToolResult {
                                    call_id: call.id,
                                    name: call.name.clone(),
                                    result,
                                });
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Completed,
                                });
                            }
                            Ok(ToolExecution::Result(result @ ToolResult::Failure { .. })) => {
                                if let Err(storage_error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Failed,
                                    Some(&result),
                                ) {
                                    sink.add_error(storage_error.clone());
                                    return SessionExit::TerminalPersistenceFailed(storage_error);
                                }
                                parts.push(MessagePart::ToolResult {
                                    call_id: call.id,
                                    name: call.name.clone(),
                                    result: result.clone(),
                                });
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Failed,
                                });
                            }
                            Err(tool_error) => {
                                if let Err(storage_error) = storage.finish_tool_run(
                                    &tool_run.id,
                                    ToolRunStatus::Failed,
                                    None,
                                ) {
                                    sink.add_error(storage_error.clone());
                                    return SessionExit::TerminalPersistenceFailed(storage_error);
                                }
                                sink.add(GenerationEvent::ToolStateUpdated {
                                    generation_id: generation_id.clone(),
                                    tool_run_id: tool_run.id,
                                    tool_name: call.name,
                                    status: ToolStateView::Failed,
                                });
                                return finish_failed(
                                    &storage,
                                    &generation_id,
                                    &assistant_message_id,
                                    &mut parts,
                                    core_tool_error(tool_error),
                                    &sink,
                                );
                            }
                        }
                        if cancellation.is_cancelled() {
                            return finish_cancelled(
                                &storage,
                                &generation_id,
                                &assistant_message_id,
                                &parts,
                                &sink,
                            );
                        }
                    }
                    sync_current_response_message(&mut request, &parts);
                    continue 'provider_turn;
                }
                ProviderEvent::Completed {
                    finish_reason,
                    continuation,
                } => {
                    tracing::debug!(?finish_reason, "provider stream completed");
                    let continuation = continuation.map(|continuation| ProviderContinuation {
                        owner_message_id: assistant_message_id.clone(),
                        provider: provider_name,
                        model: provider_model,
                        schema_version: continuation.schema_version,
                        payload: continuation.payload,
                    });
                    match storage.finish_generation_with_continuation(
                        &generation_id,
                        &assistant_message_id,
                        GenerationStatus::Completed,
                        &parts,
                        None,
                        continuation.as_ref(),
                    ) {
                        Ok(()) => {
                            sink.add(GenerationEvent::Completed {
                                generation_id,
                                assistant_message_id,
                            });
                            return SessionExit::TerminalPersisted;
                        }
                        Err(error) => {
                            sink.add_error(error.clone());
                            return SessionExit::TerminalPersistenceFailed(error);
                        }
                    }
                }
                ProviderEvent::Failed(error) => {
                    return finish_failed(
                        &storage,
                        &generation_id,
                        &assistant_message_id,
                        &mut parts,
                        error,
                        &sink,
                    );
                }
            }
        }
    }
}

fn sync_current_response_message(request: &mut CanonicalGenerationRequest, parts: &[MessagePart]) {
    let canonical_parts = parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text } => Some(CanonicalMessagePart::Text(text.clone())),
            MessagePart::ToolCall { call } => Some(CanonicalMessagePart::ToolCall(call.clone())),
            MessagePart::ToolResult {
                call_id,
                name,
                result,
            } => Some(CanonicalMessagePart::ToolResult {
                call_id: call_id.clone(),
                name: name.clone(),
                result: result.clone(),
            }),
            MessagePart::NativeReasoning { .. }
            | MessagePart::TaggedDraft { .. }
            | MessagePart::Image { .. }
            | MessagePart::File { .. }
            | MessagePart::Reference { .. }
            | MessagePart::Error { .. } => None,
        })
        .collect();
    if let Some(message) = request
        .messages
        .iter_mut()
        .find(|message| message.source_message_id.as_deref() == Some(&request.response_message_id))
    {
        message.parts = canonical_parts;
    } else {
        request.messages.push(CanonicalMessage {
            source_message_id: Some(request.response_message_id.clone()),
            role: CanonicalMessageRole::Assistant,
            parts: canonical_parts,
        });
    }
}

fn upsert_current_continuation(
    request: &mut CanonicalGenerationRequest,
    assistant_message_id: &str,
    provider_name: &str,
    provider_model: &str,
    continuation: NewProviderContinuation,
) {
    request.continuations.retain(|item| {
        item.owner_message_id != assistant_message_id || item.provider != provider_name
    });
    request.continuations.push(ProviderContinuation {
        owner_message_id: assistant_message_id.to_owned(),
        provider: provider_name.to_owned(),
        model: provider_model.to_owned(),
        schema_version: continuation.schema_version,
        payload: continuation.payload,
    });
}

fn accumulate_usage(total: &mut TokenUsage, update: TokenUsage) {
    total.input_tokens = add_optional(total.input_tokens, update.input_tokens);
    total.output_tokens = add_optional(total.output_tokens, update.output_tokens);
    total.total_tokens = add_optional(total.total_tokens, update.total_tokens);
}

fn add_optional(current: Option<u64>, update: Option<u64>) -> Option<u64> {
    match (current, update) {
        (Some(current), Some(update)) => Some(current.saturating_add(update)),
        (Some(current), None) => Some(current),
        (None, Some(update)) => Some(update),
        (None, None) => None,
    }
}

fn finish_cancelled(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &[MessagePart],
    sink: &Arc<dyn EventSink>,
) -> SessionExit {
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Cancelled,
        parts,
        None,
    ) {
        Ok(()) => {
            sink.add(GenerationEvent::Cancelled {
                generation_id: generation_id.to_owned(),
                assistant_message_id: assistant_message_id.to_owned(),
            });
            SessionExit::TerminalPersisted
        }
        Err(error) => {
            sink.add_error(error.clone());
            SessionExit::TerminalPersistenceFailed(error)
        }
    }
}

fn finish_failed(
    storage: &Storage,
    generation_id: &str,
    assistant_message_id: &str,
    parts: &mut Vec<MessagePart>,
    error: CoreError,
    sink: &Arc<dyn EventSink>,
) -> SessionExit {
    parts.push(MessagePart::Error {
        kind: format!("{:?}", error.kind).to_lowercase(),
        message: error.user_message.clone(),
    });
    match storage.finish_generation(
        generation_id,
        assistant_message_id,
        GenerationStatus::Failed,
        parts,
        Some(&error),
    ) {
        Ok(()) => {
            sink.add(GenerationEvent::Failed {
                generation_id: generation_id.to_owned(),
                assistant_message_id: assistant_message_id.to_owned(),
                error,
            });
            SessionExit::TerminalPersisted
        }
        Err(storage_error) => {
            sink.add_error(storage_error.clone());
            SessionExit::TerminalPersistenceFailed(storage_error)
        }
    }
}

fn append_text_part(parts: &mut Vec<MessagePart>, delta: &str, reasoning: bool) {
    let last = parts.last_mut();
    match (last, reasoning) {
        (Some(MessagePart::Text { text }), false)
        | (Some(MessagePart::NativeReasoning { text }), true) => text.push_str(delta),
        (_, false) => parts.push(MessagePart::Text {
            text: delta.to_owned(),
        }),
        (_, true) => parts.push(MessagePart::NativeReasoning {
            text: delta.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashSet,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use super::*;
    use crate::{
        domain::{MessageRole, MessageStatus},
        error::CoreErrorKind,
        provider::{ProviderFuture, ProviderStream},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::{mpsc, oneshot},
    };

    struct ChannelSink(mpsc::UnboundedSender<GenerationEvent>);

    impl EventSink for ChannelSink {
        fn add(&self, event: GenerationEvent) {
            let _ = self.0.send(event);
        }

        fn add_error(&self, error: CoreError) {
            panic!("unexpected event stream error: {error:?}");
        }
    }

    struct SafeChannelSink {
        events: mpsc::UnboundedSender<GenerationEvent>,
        errors: Arc<Mutex<Vec<CoreError>>>,
    }

    impl EventSink for SafeChannelSink {
        fn add(&self, event: GenerationEvent) {
            let _ = self.events.send(event);
        }

        fn add_error(&self, error: CoreError) {
            if let Ok(mut lock) = self.errors.lock() {
                lock.push(error);
            }
        }
    }

    fn test_core() -> (tempfile::TempDir, Arc<CoreInner>, String) {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        (
            directory,
            Arc::new(CoreInner::new(storage).unwrap()),
            conversation_id,
        )
    }

    async fn run_to_completion(receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>) -> String {
        let mut text = String::new();
        loop {
            match next_event(receiver).await {
                GenerationEvent::TextDelta { delta, .. } => text.push_str(&delta),
                GenerationEvent::Completed { .. } => return text,
                _ => {}
            }
        }
    }

    #[tokio::test]
    async fn phase17_core_continue_appends_mock_text_to_tail() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Hello".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        let first_text = run_to_completion(&mut r1).await;
        assert_eq!(first_text, "Mock response: Hello");

        let messages = core.storage.load_messages(&conv_id).unwrap();
        let a_id = messages[1].id.clone();

        let (s2, mut r2) = mpsc::unbounded_channel();
        core.continue_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s2)))
            .unwrap();
        let mut referenced_ids = HashSet::new();
        let mut continuation_text = String::new();
        loop {
            match next_event(&mut r2).await {
                GenerationEvent::Started {
                    assistant_message_id,
                    ..
                } => {
                    referenced_ids.insert(assistant_message_id);
                }
                GenerationEvent::TextDelta {
                    assistant_message_id,
                    delta,
                    ..
                } => {
                    referenced_ids.insert(assistant_message_id);
                    continuation_text.push_str(&delta);
                }
                GenerationEvent::Completed {
                    assistant_message_id,
                    ..
                } => {
                    referenced_ids.insert(assistant_message_id);
                    break;
                }
                _ => {}
            }
        }
        assert_eq!(
            referenced_ids,
            HashSet::from([a_id.clone()]),
            "continue events target the existing tail message"
        );
        assert!(
            continuation_text.starts_with("Mock response: Continue your last reply"),
            "mock echoes the synthetic instruction, got: {continuation_text}"
        );

        let messages_after = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(messages_after.len(), 2, "no new message rows");
        let parts = &messages_after[1].parts;
        let texts: Vec<&str> = parts
            .iter()
            .filter_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec!["Mock response: Hello", continuation_text.as_str()],
            "continuation is appended after the original text"
        );
    }

    #[tokio::test]
    async fn phase17_core_impersonate_streams_draft_without_persisting() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Hello".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        run_to_completion(&mut r1).await;
        let before = core.storage.load_messages(&conv_id).unwrap().len();

        let (s2, mut r2) = mpsc::unbounded_channel();
        core.impersonate_next_user_message(conv_id.clone(), Arc::new(ChannelSink(s2)))
            .unwrap();
        let mut draft_text = String::new();
        loop {
            match next_event(&mut r2).await {
                GenerationEvent::TextDelta {
                    assistant_message_id,
                    delta,
                    ..
                } => {
                    assert!(
                        assistant_message_id.is_empty(),
                        "impersonate events carry no message id"
                    );
                    draft_text.push_str(&delta);
                }
                GenerationEvent::Completed {
                    assistant_message_id,
                    ..
                } => {
                    assert!(assistant_message_id.is_empty());
                    break;
                }
                _ => {}
            }
        }
        assert!(
            draft_text.starts_with("Mock response: Draft the next message"),
            "mock echoes the impersonate instruction, got: {draft_text}"
        );

        let after = core.storage.load_messages(&conv_id).unwrap().len();
        assert_eq!(after, before, "impersonate persists no message rows");
    }

    #[tokio::test]
    async fn phase17_core_select_variant_and_busy_guard() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Hello".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        run_to_completion(&mut r1).await;

        let (s2, mut r2) = mpsc::unbounded_channel();
        core.regenerate_assistant(
            conv_id.clone(),
            core.storage.load_messages(&conv_id).unwrap()[1].id.clone(),
            Arc::new(ChannelSink(s2)),
        )
        .unwrap();
        run_to_completion(&mut r2).await;

        let messages = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(messages.len(), 2, "visible transcript stays one reply");

        // Browse back to the first variant via the Core entry.
        let first_variant_id = {
            let connection = core.storage.lock().unwrap();
            connection
                .query_row(
                    "SELECT id FROM messages
                     WHERE conversation_id = ?1 AND variant_group_id IS NOT NULL
                     ORDER BY position ASC LIMIT 1",
                    [&conv_id],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        core.select_variant(&conv_id, &first_variant_id).unwrap();
        let visible = core.storage.load_messages(&conv_id).unwrap();
        let texts: Vec<&str> = visible[1]
            .parts
            .iter()
            .filter_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec!["Mock response: Hello"],
            "switching restores the archived variant"
        );

        // Browsing is blocked while a generation is active.
        let (s3, _r3) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "/delay busy".into(),
            vec![],
            Arc::new(ChannelSink(s3)),
        )
        .unwrap();
        let error = core
            .select_variant(&conv_id, &first_variant_id)
            .unwrap_err();
        assert!(
            error.user_message.contains("already running"),
            "expected busy rejection, got: {}",
            error.user_message
        );
    }

    async fn next_event(
        receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>,
    ) -> GenerationEvent {
        tokio::time::timeout(std::time::Duration::from_secs(2), receiver.recv())
            .await
            .expect("generation timed out")
            .expect("event stream ended before terminal event")
    }

    struct TestResponse {
        status: u16,
        reason: &'static str,
        content_type: &'static str,
        chunks: Vec<(Duration, Vec<u8>)>,
    }

    struct TestServer {
        base_url: String,
        request: oneshot::Receiver<String>,
        client_closed: oneshot::Receiver<bool>,
    }

    struct SequenceTestServer {
        base_url: String,
        requests: mpsc::UnboundedReceiver<String>,
    }

    async fn test_server(response: TestResponse) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (request_sender, request) = oneshot::channel();
        let (closed_sender, client_closed) = oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let raw_request = read_http_request(&mut socket).await;
            let _ = request_sender.send(raw_request);
            let body_length = response
                .chunks
                .iter()
                .map(|(_, chunk)| chunk.len())
                .sum::<usize>();
            let headers = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.status, response.reason, response.content_type, body_length
            );
            if socket.write_all(headers.as_bytes()).await.is_err() {
                let _ = closed_sender.send(true);
                return;
            }
            let (mut reader, mut writer) = tokio::io::split(socket);
            let mut probe = [0_u8; 1];
            for (delay, chunk) in response.chunks {
                tokio::select! {
                    result = reader.read(&mut probe) => {
                        let _ = closed_sender.send(matches!(result, Ok(0) | Err(_)));
                        return;
                    }
                    () = tokio::time::sleep(delay) => {}
                }
                if writer.write_all(&chunk).await.is_err() {
                    let _ = closed_sender.send(true);
                    return;
                }
                let _ = writer.flush().await;
            }
            let _ = writer.shutdown().await;
            let _ = closed_sender.send(false);
        });
        TestServer {
            base_url: format!("http://{address}/v1"),
            request,
            client_closed,
        }
    }

    async fn sequence_test_server(responses: Vec<TestResponse>) -> SequenceTestServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (request_sender, requests) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            for response in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let raw_request = read_http_request(&mut socket).await;
                request_sender.send(raw_request).unwrap();
                let body_length = response
                    .chunks
                    .iter()
                    .map(|(_, chunk)| chunk.len())
                    .sum::<usize>();
                let headers = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    response.status, response.reason, response.content_type, body_length
                );
                socket.write_all(headers.as_bytes()).await.unwrap();
                for (delay, chunk) in response.chunks {
                    tokio::time::sleep(delay).await;
                    socket.write_all(&chunk).await.unwrap();
                    socket.flush().await.unwrap();
                }
                socket.shutdown().await.unwrap();
            }
        });
        SequenceTestServer {
            base_url: format!("http://{address}/v1"),
            requests,
        }
    }

    fn request_json(raw_request: &str) -> serde_json::Value {
        let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap()
    }

    async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 2048];
        loop {
            let read = socket.read(&mut buffer).await.unwrap();
            assert!(read > 0, "client closed before request completed");
            bytes.extend_from_slice(&buffer[..read]);
            let Some(header_end) = bytes.windows(4).position(|item| item == b"\r\n\r\n") else {
                assert!(
                    bytes.len() < 64 * 1024,
                    "test request headers were too large"
                );
                continue;
            };
            let body_start = header_end + 4;
            let headers = String::from_utf8_lossy(&bytes[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if bytes.len() >= body_start + content_length {
                bytes.truncate(body_start + content_length);
                return String::from_utf8(bytes).unwrap();
            }
        }
    }

    fn configure_network(core: &CoreInner, base_url: String) {
        core.configure_open_ai_compatible(
            base_url,
            "test-secret".to_owned(),
            "test-model".to_owned(),
            true,
        )
        .unwrap();
    }

    fn configure_gemini_test(core: &CoreInner, base_url: String) {
        let base_url = base_url.strip_suffix("/v1").unwrap_or(&base_url);
        let instance = GeminiInteractionsProvider::new_with_base_url(
            GeminiInteractionsConfig {
                api_key: "test-gemini-secret".to_owned(),
                model: "test-gemini".to_owned(),
                reasoning_effort: None,
                allow_insecure_http: true,
            },
            base_url,
        )
        .unwrap();
        *core.provider.lock().unwrap() = ActiveProvider {
            instance: Arc::new(instance),
            summary: ProviderSummary {
                kind: ProviderKind::Gemini,
                base_url: None,
                model: "test-gemini".to_owned(),
            },
        };
    }

    fn gemini_success(answer: &str, signature: Option<&str>) -> Vec<u8> {
        let thought = signature.map_or_else(String::new, |signature| {
            format!(
                concat!(
                    "event: step.start\n",
                    "data: {{\"index\":0,\"step\":{{\"type\":\"thought\"}},\"event_type\":\"step.start\"}}\n\n",
                    "event: step.delta\n",
                    "data: {{\"index\":0,\"delta\":{{\"signature\":\"{signature}\",\"type\":\"thought_signature\"}},\"event_type\":\"step.delta\"}}\n\n",
                    "event: step.stop\n",
                    "data: {{\"index\":0,\"event_type\":\"step.stop\"}}\n\n"
                ),
                signature = signature,
            )
        });
        let output_index = usize::from(signature.is_some());
        format!(
            concat!(
                "event: interaction.created\n",
                "data: {{\"interaction\":{{\"status\":\"in_progress\"}},\"event_type\":\"interaction.created\"}}\n\n",
                "{thought}",
                "event: step.start\n",
                "data: {{\"index\":{output_index},\"step\":{{\"type\":\"model_output\"}},\"event_type\":\"step.start\"}}\n\n",
                "event: step.delta\n",
                "data: {{\"index\":{output_index},\"delta\":{{\"text\":{answer_json},\"type\":\"text\"}},\"event_type\":\"step.delta\"}}\n\n",
                "event: step.stop\n",
                "data: {{\"index\":{output_index},\"event_type\":\"step.stop\"}}\n\n",
                "event: interaction.completed\n",
                "data: {{\"interaction\":{{\"status\":\"completed\",\"usage\":{{\"total_input_tokens\":2,\"total_output_tokens\":3,\"total_tokens\":5}}}},\"event_type\":\"interaction.completed\"}}\n\n"
            ),
            thought = thought,
            output_index = output_index,
            answer_json = serde_json::to_string(answer).unwrap(),
        )
        .into_bytes()
    }

    fn success_tail() -> Vec<u8> {
        concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"!\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}\n\n",
            "data: [DONE]\n\n"
        )
        .as_bytes()
        .to_vec()
    }

    fn openai_tool_turn(calls: &[(&str, &str, serde_json::Value)]) -> Vec<u8> {
        let tool_calls = calls
            .iter()
            .enumerate()
            .map(|(index, (id, name, arguments))| {
                serde_json::json!({
                    "index": index,
                    "id": id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": serde_json::to_string(arguments).unwrap(),
                    },
                })
            })
            .collect::<Vec<_>>();
        format!(
            concat!(
                "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":{tool_calls}}},\"finish_reason\":\"tool_calls\"}}]}}\n\n",
                "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}}}\n\n",
                "data: [DONE]\n\n"
            ),
            tool_calls = serde_json::to_string(&tool_calls).unwrap(),
        )
        .into_bytes()
    }

    fn openai_success(answer: &str) -> Vec<u8> {
        format!(
            concat!(
                "data: {{\"choices\":[{{\"delta\":{{\"content\":{answer}}},\"finish_reason\":null}}]}}\n\n",
                "data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n",
                "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}}}\n\n",
                "data: [DONE]\n\n"
            ),
            answer = serde_json::to_string(answer).unwrap(),
        )
        .into_bytes()
    }

    fn gemini_tool_turn(
        call_id: &str,
        name: &str,
        arguments: &serde_json::Value,
        signature: &str,
    ) -> Vec<u8> {
        let arguments = serde_json::to_string(arguments).unwrap();
        let split = arguments.len() / 2;
        let (first, second) = arguments.split_at(split);
        format!(
            concat!(
                "data: {{\"interaction\":{{\"status\":\"in_progress\"}},\"event_type\":\"interaction.created\"}}\n\n",
                "data: {{\"index\":0,\"step\":{{\"type\":\"thought\"}},\"event_type\":\"step.start\"}}\n\n",
                "data: {{\"index\":0,\"delta\":{{\"signature\":{signature},\"type\":\"thought_signature\"}},\"event_type\":\"step.delta\"}}\n\n",
                "data: {{\"index\":0,\"event_type\":\"step.stop\"}}\n\n",
                "data: {{\"index\":1,\"step\":{{\"id\":{call_id},\"name\":{name},\"type\":\"function_call\"}},\"event_type\":\"step.start\"}}\n\n",
                "data: {{\"index\":1,\"delta\":{{\"type\":\"arguments_delta\",\"arguments\":{first}}},\"event_type\":\"step.delta\"}}\n\n",
                "data: {{\"index\":1,\"delta\":{{\"type\":\"arguments_delta\",\"arguments\":{second}}},\"event_type\":\"step.delta\"}}\n\n",
                "data: {{\"index\":1,\"event_type\":\"step.stop\"}}\n\n",
                "data: {{\"interaction\":{{\"status\":\"requires_action\",\"usage\":{{\"total_input_tokens\":2,\"total_output_tokens\":1,\"total_tokens\":3}}}},\"event_type\":\"interaction.requires_action\"}}\n\n"
            ),
            signature = serde_json::to_string(signature).unwrap(),
            call_id = serde_json::to_string(call_id).unwrap(),
            name = serde_json::to_string(name).unwrap(),
            first = serde_json::to_string(first).unwrap(),
            second = serde_json::to_string(second).unwrap(),
        )
        .into_bytes()
    }

    struct EndlessToolProvider(AtomicUsize);

    impl Provider for EndlessToolProvider {
        fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
            let index = self.0.fetch_add(1, Ordering::SeqCst);
            let event = ProviderEvent::ToolCallsRequested {
                calls: vec![crate::tool::ToolCall {
                    id: format!("loop-{index}"),
                    name: "echo".to_owned(),
                    arguments: serde_json::json!({"text": index.to_string()}),
                }],
                continuation: None,
            };
            Box::pin(
                async move { Ok(Box::pin(futures_util::stream::iter([event])) as ProviderStream) },
            )
        }
    }

    #[tokio::test]
    async fn success_is_persisted_before_completed_event() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert_eq!(
            messages[1].parts,
            vec![MessagePart::Text {
                text: "Mock response: hello".to_owned()
            }]
        );
    }

    #[test]
    fn real_prompt_preparation_excludes_private_parts_and_keeps_current_user_once() {
        let (_directory, core, conversation_id) = test_core();
        let started = core
            .storage
            .start_generation(&conversation_id, "earlier user", &[], "mock")
            .unwrap();
        core.storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[
                    MessagePart::NativeReasoning {
                        text: "SECRET_CHAIN".to_owned(),
                    },
                    MessagePart::TaggedDraft {
                        text: "PRIVATE_DRAFT".to_owned(),
                    },
                    MessagePart::ToolCall {
                        call: crate::tool::ToolCall {
                            id: "call-1".to_owned(),
                            name: "echo".to_owned(),
                            arguments: serde_json::json!({"schema_marker": "TOOL_INPUT"}),
                        },
                    },
                    MessagePart::ToolResult {
                        call_id: "call-1".to_owned(),
                        name: "echo".to_owned(),
                        result: ToolResult::Success {
                            output: serde_json::json!({"schema_marker": "TOOL_OUTPUT"}),
                            attachments: Vec::new(),
                        },
                    },
                    MessagePart::Text {
                        text: "FINAL".to_owned(),
                    },
                ],
                None,
            )
            .unwrap();

        let assembly = core
            .assemble_prompt(&conversation_id, "current user", None)
            .unwrap();
        let rendered = assembly
            .inspection
            .iter()
            .map(|entry| entry.content.as_str())
            .collect::<Vec<_>>();
        assert!(rendered.contains(&"earlier user"));
        assert!(rendered.contains(&"FINAL"));
        assert_eq!(
            rendered
                .iter()
                .filter(|content| **content == "current user")
                .count(),
            1
        );
        assert!(rendered.iter().all(|content| {
            !content.contains("SECRET_CHAIN")
                && !content.contains("PRIVATE_DRAFT")
                && !content.contains("TOOL_INPUT")
                && !content.contains("TOOL_OUTPUT")
        }));
    }

    #[test]
    fn provider_switch_does_not_change_prompt_assembly() {
        let (_directory, core, conversation_id) = test_core();
        let mock = core
            .assemble_prompt(&conversation_id, "same input", None)
            .unwrap()
            .messages;
        core.configure_open_ai_compatible(
            "https://example.com/v1".to_owned(),
            "test-secret".to_owned(),
            "openai-model".to_owned(),
            false,
        )
        .unwrap();
        let openai = core
            .assemble_prompt(&conversation_id, "same input", None)
            .unwrap()
            .messages;
        core.configure_gemini("test-secret".to_owned(), "gemini-model".to_owned())
            .unwrap();
        let gemini = core
            .assemble_prompt(&conversation_id, "same input", None)
            .unwrap()
            .messages;

        assert_eq!(mock, openai);
        assert_eq!(openai, gemini);
    }

    #[test]
    fn prompt_inspection_matches_generation_input_normalization() {
        let (_directory, core, conversation_id) = test_core();
        let inspection = core
            .inspect_prompt(&conversation_id, "  current user  ")
            .unwrap();

        assert_eq!(inspection.last().unwrap().content, "current user");
    }

    #[test]
    fn production_core_has_no_debug_tools() {
        let directory = tempfile::tempdir().unwrap();
        let core = CoreInner::new_with_debug_tools(Storage::open(directory.path()).unwrap(), false)
            .unwrap();
        assert!(core.tool_runtime.definitions().is_empty());
    }

    #[tokio::test]
    async fn cancellation_stops_and_persists_partial_response() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "a response with several chunks".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::TextDelta { .. }
            ) {
                break;
            }
        }
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert!(!messages[1].parts.is_empty());
    }

    #[tokio::test]
    async fn provider_failure_is_structured_and_persisted() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "/fail".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, crate::error::CoreErrorKind::Provider);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
        assert!(matches!(messages[1].parts[0], MessagePart::Error { .. }));
    }

    #[tokio::test]
    async fn provider_eof_is_protocol_failure_not_cancellation() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "/eof".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, crate::error::CoreErrorKind::Protocol);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
    }

    #[tokio::test]
    async fn conversation_cancel_works_before_started_is_consumed() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "one two three".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        assert!(
            core.cancel_conversation_generation(&conversation_id)
                .unwrap()
        );

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
    }

    #[tokio::test]
    async fn native_reasoning_stays_separate_from_final_text() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "/reason demo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert!(matches!(
            messages[1].parts.as_slice(),
            [
                MessagePart::NativeReasoning { .. },
                MessagePart::Text { .. }
            ]
        ));
    }

    #[tokio::test]
    async fn dropping_core_releases_ownership_and_recovery_marks_interrupted() {
        let (directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "one two three four five six seven eight nine ten".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        assert!(matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Started { .. }
        ));

        let weak_core = Arc::downgrade(&core);
        drop(core);
        assert!(weak_core.upgrade().is_none());

        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Interrupted);
    }

    #[tokio::test]
    async fn openai_request_and_streaming_protocol_reach_canonical_events() {
        let reasoning =
            b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think \"},\"finish_reason\":null}]}\r\n\r\n"
                .to_vec();
        let text_event =
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好🙂\"},\"finish_reason\":null}]}\n\n"
                .as_bytes()
                .to_vec();
        let utf8_start = text_event.iter().position(|byte| *byte >= 0x80).unwrap();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, reasoning),
                (
                    Duration::from_millis(5),
                    text_event[..utf8_start + 1].to_vec(),
                ),
                (
                    Duration::from_millis(5),
                    text_event[utf8_start + 1..].to_vec(),
                ),
                (Duration::from_millis(5), success_tail()),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let mut saw_usage = false;
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::UsageUpdated {
                    input_tokens,
                    output_tokens,
                    total_tokens,
                    ..
                } => {
                    assert_eq!(
                        (input_tokens, output_tokens, total_tokens),
                        (Some(3), Some(4), Some(7))
                    );
                    saw_usage = true;
                }
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
                _ => {}
            }
        }
        assert!(saw_usage);
        let raw_request = request.await.unwrap();
        assert!(raw_request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-secret\r\n")
        );
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("content-type: application/json\r\n")
        );
        assert!(
            raw_request
                .to_ascii_lowercase()
                .contains("accept: text/event-stream\r\n")
        );
        let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
        let json: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(json["model"], "test-model");
        assert_eq!(json["stream"], true);
        assert_eq!(json["messages"][0]["role"], "system");
        assert_eq!(
            json["messages"][0]["content"],
            "[System]\nYou are a helpful assistant."
        );
        assert_eq!(json["messages"][1]["role"], "user");
        assert_eq!(json["messages"][1]["content"], "hello");
        assert!(!client_closed.await.unwrap());

        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert_eq!(
            messages[1].parts,
            [
                MessagePart::NativeReasoning {
                    text: "think ".to_owned()
                },
                MessagePart::Text {
                    text: "你好🙂!".to_owned()
                }
            ]
        );
    }

    #[tokio::test]
    async fn openai_tool_loop_uses_one_runtime_and_accumulates_usage() {
        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    openai_tool_turn(&[(
                        "call-openai-1",
                        "echo",
                        serde_json::json!({"text": "hello"}),
                    )]),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, openai_success("phase6-openai-ok"))],
            },
        ])
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "use echo".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let mut events = Vec::new();
        loop {
            let event = next_event(&mut receiver).await;
            let terminal = matches!(event, GenerationEvent::Completed { .. });
            events.push(event);
            if terminal {
                break;
            }
        }

        assert!(matches!(
            events
                .iter()
                .rev()
                .find(|event| matches!(event, GenerationEvent::UsageUpdated { .. })),
            Some(GenerationEvent::UsageUpdated {
                input_tokens: Some(5),
                output_tokens: Some(5),
                total_tokens: Some(10),
                ..
            })
        ));
        let first = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(first["tools"][0]["function"]["name"], "echo");
        assert!(first["messages"].as_array().unwrap().iter().all(|message| {
            !message["content"]
                .as_str()
                .unwrap_or_default()
                .contains("Echo text for deterministic tool-runtime tests")
        }));
        let second = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(second["messages"][2]["role"], "assistant");
        assert_eq!(
            second["messages"][2]["tool_calls"][0]["id"],
            "call-openai-1"
        );
        assert_eq!(second["messages"][3]["role"], "tool");
        assert_eq!(second["messages"][3]["tool_call_id"], "call-openai-1");

        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Completed);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert!(matches!(
            messages[1].parts.last(),
            Some(MessagePart::Text { text }) if text == "phase6-openai-ok"
        ));
    }

    #[tokio::test]
    async fn gemini_tool_loop_replays_function_result_and_survives_restart() {
        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    gemini_tool_turn(
                        "call-gemini-1",
                        "echo",
                        &serde_json::json!({"text": "hello"}),
                        "sig-tool-1",
                    ),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, gemini_success("phase6-gemini-ok", None))],
            },
        ])
        .await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        let core = Arc::new(CoreInner::new(storage).unwrap());
        configure_gemini_test(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "use echo".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let mut last_usage = None;
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::UsageUpdated {
                    input_tokens,
                    output_tokens,
                    total_tokens,
                    ..
                } => last_usage = Some((input_tokens, output_tokens, total_tokens)),
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
                _ => {}
            }
        }
        assert_eq!(last_usage, Some((Some(4), Some(4), Some(8))));
        let first = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(first["tools"][0]["name"], "echo");
        assert_eq!(first["store"], false);
        let second = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(second["store"], false);
        let function_call = second["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|step| step["type"] == "function_call")
            .unwrap();
        assert_eq!(function_call["id"], "call-gemini-1");
        let function_result = second["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|step| step["type"] == "function_result")
            .unwrap();
        assert_eq!(function_result["call_id"], "call-gemini-1");
        assert_eq!(function_result["name"], "echo");
        assert!(second.to_string().contains("sig-tool-1"));

        drop(core);
        let reopened = Storage::open(directory.path()).unwrap();
        let runs = reopened.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Completed);
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Complete);
        assert!(matches!(
            messages[1].parts.last(),
            Some(MessagePart::Text { text }) if text == "phase6-gemini-ok"
        ));
        let continuations = reopened
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap();
        assert_eq!(continuations.len(), 1);
        assert!(continuations[0].payload.contains("sig-tool-1"));
    }

    #[tokio::test]
    async fn cancellation_during_tool_marks_run_cancelled_without_late_completion() {
        let (_directory, core, conversation_id) = test_core();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "/tool delay".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::ToolStateUpdated {
                    status: ToolStateView::Running,
                    ..
                }
            ) {
                break;
            }
        }
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::Completed { .. }
                | GenerationEvent::ToolStateUpdated {
                    status: ToolStateView::Completed,
                    ..
                } => panic!("cancelled tool emitted completion"),
                _ => {}
            }
        }
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Cancelled);
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Cancelled
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        while let Ok(event) = receiver.try_recv() {
            assert!(!matches!(
                event,
                GenerationEvent::Completed { .. }
                    | GenerationEvent::ToolStateUpdated {
                        status: ToolStateView::Completed,
                        ..
                    }
            ));
        }
    }

    #[tokio::test]
    async fn openai_and_gemini_share_one_connected_mcp_tool_registration() {
        let mcp_server = crate::mcp::tests::spawn_server(false).await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let openai_conversation = storage.create_conversation("OpenAI MCP").unwrap().id;
        let gemini_conversation = storage.create_conversation("Gemini MCP").unwrap().id;
        let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
        let mcp_srv = crate::storage::mcp_servers::McpServerRow {
            id: "test-mcp".to_owned(),
            display_name: "Test MCP".to_owned(),
            server_url: mcp_server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        core.storage.insert_mcp_server(&mcp_srv).unwrap();
        core.mcp_manager
            .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
            .await;
        core.connect_mcp_server("test-mcp").await.unwrap();
        assert_eq!(
            core.tool_runtime
                .definitions()
                .iter()
                .filter(|definition| definition.name == "echo")
                .count(),
            1
        );

        let mut openai = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    openai_tool_turn(&[(
                        "call-phase6b-openai",
                        "echo",
                        serde_json::json!({"text": "shared"}),
                    )]),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, openai_success("phase6b-openai-ok"))],
            },
        ])
        .await;
        configure_network(&core, openai.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            openai_conversation,
            "use remote echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => {
                    panic!("unexpected OpenAI MCP failure: {error:?}")
                }
                _ => {}
            }
        }
        let _ = openai.requests.recv().await.unwrap();
        let openai_continuation = request_json(&openai.requests.recv().await.unwrap());
        assert!(openai_continuation.to_string().contains("shared"));

        let mut gemini = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    gemini_tool_turn(
                        "call-phase6b-gemini",
                        "echo",
                        &serde_json::json!({"text": "shared"}),
                        "sig-phase6b",
                    ),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, gemini_success("phase6b-gemini-ok", None))],
            },
        ])
        .await;
        configure_gemini_test(&core, gemini.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            gemini_conversation,
            "use remote echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => {
                    panic!("unexpected Gemini MCP failure: {error:?}")
                }
                _ => {}
            }
        }
        let _ = gemini.requests.recv().await.unwrap();
        let gemini_continuation = request_json(&gemini.requests.recv().await.unwrap());
        assert!(gemini_continuation.to_string().contains("shared"));
        assert_eq!(core.mcp_manager.list_status().await[0].tool_count, 5);
    }

    #[tokio::test]
    async fn mcp_tool_error_continues_but_protocol_error_is_fatal() {
        let mcp_server = crate::mcp::tests::spawn_server(false).await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let tool_error_conversation = storage.create_conversation("Tool error").unwrap().id;
        let protocol_error_conversation = storage.create_conversation("Protocol error").unwrap().id;
        let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
        let mcp_srv = crate::storage::mcp_servers::McpServerRow {
            id: "test-mcp".to_owned(),
            display_name: "Test MCP".to_owned(),
            server_url: mcp_server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        core.storage.insert_mcp_server(&mcp_srv).unwrap();
        core.mcp_manager
            .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
            .await;
        core.connect_mcp_server("test-mcp").await.unwrap();

        let mut tool_error_provider = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    openai_tool_turn(&[("call-tool-error", "tool_error", serde_json::json!({}))]),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, openai_success("recovered-from-tool-error"))],
            },
        ])
        .await;
        configure_network(&core, tool_error_provider.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                tool_error_conversation,
                "call a failing tool".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => {
                    panic!("tool-level MCP failure ended generation: {error:?}")
                }
                _ => {}
            }
        }
        let _ = tool_error_provider.requests.recv().await.unwrap();
        let continuation = request_json(&tool_error_provider.requests.recv().await.unwrap());
        assert!(continuation.to_string().contains("invalid query"));
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs[0].status, ToolRunStatus::Failed);
        assert!(matches!(runs[0].result, Some(ToolResult::Failure { .. })));

        let protocol_error_provider = sequence_test_server(vec![TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[(
                    "call-protocol-error",
                    "protocol_error",
                    serde_json::json!({}),
                )]),
            )],
        }])
        .await;
        configure_network(&core, protocol_error_provider.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                protocol_error_conversation,
                "call a broken tool".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, crate::error::CoreErrorKind::Tool);
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs[0].status, ToolRunStatus::Failed);
        assert!(runs[0].result.is_none());
    }

    #[tokio::test]
    async fn cancelling_an_mcp_call_never_sends_a_late_provider_continuation() {
        let mcp_server = crate::mcp::tests::spawn_server(false).await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Cancel MCP").unwrap().id;
        let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
        let mcp_srv = crate::storage::mcp_servers::McpServerRow {
            id: "test-mcp".to_owned(),
            display_name: "Test MCP".to_owned(),
            server_url: mcp_server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        core.storage.insert_mcp_server(&mcp_srv).unwrap();
        core.mcp_manager
            .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
            .await;
        core.connect_mcp_server("test-mcp").await.unwrap();
        let mut provider = sequence_test_server(vec![TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[("call-delay", "delay", serde_json::json!({}))]),
            )],
        }])
        .await;
        configure_network(&core, provider.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "wait remotely".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::ToolStateUpdated {
                    status: ToolStateView::Running,
                    ..
                }
            ) {
                break;
            }
        }
        mcp_server.delay_started.notified().await;
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::Completed { .. } => {
                    panic!("cancelled MCP generation completed")
                }
                _ => {}
            }
        }
        assert_eq!(
            core.storage.load_tool_runs(&generation_id).unwrap()[0].status,
            ToolRunStatus::Cancelled
        );
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Cancelled
        );
        let _ = provider.requests.recv().await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(provider.requests.try_recv().is_err());
        while let Ok(event) = receiver.try_recv() {
            assert!(!matches!(event, GenerationEvent::Completed { .. }));
        }
    }

    #[tokio::test]
    async fn mock_tool_result_is_scoped_to_the_current_generation() {
        let (_directory, core, conversation_id) = test_core();
        for expected in ["first", "second"] {
            let (sender, mut receiver) = mpsc::unbounded_channel();
            core.start_text_generation(
                conversation_id.clone(),
                format!("/tool echo {expected}"),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
            loop {
                if matches!(
                    next_event(&mut receiver).await,
                    GenerationEvent::Completed { .. }
                ) {
                    break;
                }
            }
            let messages = core.storage.load_messages(&conversation_id).unwrap();
            assert!(matches!(
                messages.last().unwrap().parts.last(),
                Some(MessagePart::Text { text }) if text == &format!("Mock tool response: {expected}")
            ));
        }
    }

    #[tokio::test]
    async fn unknown_and_failing_tools_fail_for_both_provider_adapters() {
        for (gemini, tool_name, arguments) in [
            (false, "missing", serde_json::json!({"text": "hello"})),
            (
                false,
                "echo",
                serde_json::json!({"text": "hello", "fail": true}),
            ),
            (true, "missing", serde_json::json!({"text": "hello"})),
            (
                true,
                "echo",
                serde_json::json!({"text": "hello", "fail": true}),
            ),
        ] {
            let body = if gemini {
                gemini_tool_turn("call-fail", tool_name, &arguments, "sig-fail")
            } else {
                openai_tool_turn(&[("call-fail", tool_name, arguments)])
            };
            let server = test_server(TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, body)],
            })
            .await;
            let (_directory, core, conversation_id) = test_core();
            if gemini {
                configure_gemini_test(&core, server.base_url);
            } else {
                configure_network(&core, server.base_url);
            }
            let (sender, mut receiver) = mpsc::unbounded_channel();
            let generation_id = core
                .start_text_generation(
                    conversation_id.clone(),
                    "use tool".to_owned(),
                    Arc::new(ChannelSink(sender)),
                )
                .unwrap();
            let error = loop {
                match next_event(&mut receiver).await {
                    GenerationEvent::Failed { error, .. } => break error,
                    GenerationEvent::Completed { .. } => panic!("failing tool completed"),
                    _ => {}
                }
            };
            assert_eq!(error.kind, CoreErrorKind::Tool);
            let runs = core.storage.load_tool_runs(&generation_id).unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].status, ToolRunStatus::Failed);
            assert_eq!(
                core.storage.load_messages(&conversation_id).unwrap()[1].status,
                MessageStatus::Failed
            );
        }
    }

    #[tokio::test]
    async fn multiple_calls_execute_serially_and_persist_independent_runs() {
        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    openai_tool_turn(&[
                        ("call-a", "echo", serde_json::json!({"text": "A"})),
                        ("call-b", "echo", serde_json::json!({"text": "B"})),
                    ]),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, openai_success("both-done"))],
            },
        ])
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id,
                "use two tools".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let mut states = Vec::new();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::ToolStateUpdated {
                    tool_name, status, ..
                } => states.push((tool_name, status)),
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
                _ => {}
            }
        }
        assert_eq!(
            states,
            [
                ("echo".to_owned(), ToolStateView::Running),
                ("echo".to_owned(), ToolStateView::Completed),
                ("echo".to_owned(), ToolStateView::Running),
                ("echo".to_owned(), ToolStateView::Completed),
            ]
        );
        assert_eq!(
            core.storage.load_tool_runs(&generation_id).unwrap().len(),
            2
        );
        let _first = server.requests.recv().await.unwrap();
        let second = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(second["messages"][0]["role"], "system");
        assert_eq!(second["messages"][1]["role"], "user");
        assert_eq!(
            second["messages"][2]["tool_calls"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn tool_loop_limit_is_structured_and_stops_before_ninth_execution() {
        let (_directory, core, conversation_id) = test_core();
        *core.provider.lock().unwrap() = ActiveProvider {
            instance: Arc::new(EndlessToolProvider(AtomicUsize::new(0))),
            summary: ProviderSummary {
                kind: ProviderKind::Mock,
                base_url: None,
                model: "endless-tools".to_owned(),
            },
        };
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id,
                "loop".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, CoreErrorKind::Tool);
        assert!(error.debug_context.contains("ToolLoopLimitExceeded"));
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), MAX_TOOL_ITERATIONS);
        assert!(
            runs.iter()
                .all(|run| run.status == ToolRunStatus::Completed)
        );
    }

    #[tokio::test]
    async fn provider_failure_after_tool_success_keeps_completed_tool_run() {
        let server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    openai_tool_turn(&[(
                        "call-before-failure",
                        "echo",
                        serde_json::json!({"text": "done"}),
                    )]),
                )],
            },
            TestResponse {
                status: 500,
                reason: "Internal Server Error",
                content_type: "application/json",
                chunks: vec![(
                    Duration::ZERO,
                    br#"{"error":{"message":"continuation failed"}}"#.to_vec(),
                )],
            },
        ])
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id,
                "use echo".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, CoreErrorKind::Provider);
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Completed);
    }

    #[tokio::test]
    async fn openai_http_statuses_are_structured_and_persisted() {
        for (status, reason, expected) in [
            (401, "Unauthorized", CoreErrorKind::Authentication),
            (429, "Too Many Requests", CoreErrorKind::RateLimit),
            (500, "Internal Server Error", CoreErrorKind::Provider),
            (502, "Bad Gateway", CoreErrorKind::Provider),
            (503, "Service Unavailable", CoreErrorKind::Provider),
        ] {
            let body = if status == 502 {
                b"<html>proxy failure</html>".to_vec()
            } else {
                format!("{{\"error\":{{\"message\":\"status {status}\"}}}}").into_bytes()
            };
            let server = test_server(TestResponse {
                status,
                reason,
                content_type: if status == 502 {
                    "text/html"
                } else {
                    "application/json"
                },
                chunks: vec![(Duration::ZERO, body)],
            })
            .await;
            let (_directory, core, conversation_id) = test_core();
            configure_network(&core, server.base_url);
            let (sender, mut receiver) = mpsc::unbounded_channel();
            core.start_text_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
            let error = loop {
                if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                    break error;
                }
            };
            assert_eq!(
                error.kind, expected,
                "unexpected category for HTTP {status}"
            );
            assert!(error.debug_context.len() < 9 * 1024);
            let messages = core.storage.load_messages(&conversation_id).unwrap();
            assert_eq!(messages[1].status, MessageStatus::Failed);
        }
    }

    #[tokio::test]
    async fn malformed_json_eof_and_invalid_tool_calls_fail_explicitly() {
        for (body, expected) in [
            (
                b"data: {\"choices\":\n\n".to_vec(),
                CoreErrorKind::Protocol,
            ),
            (
                b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"},\"finish_reason\":null}]}\n\n"
                    .to_vec(),
                CoreErrorKind::Protocol,
            ),
            (
                b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"call-1\"}]},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n"
                    .to_vec(),
                CoreErrorKind::Protocol,
            ),
            (b"data: [DONE]\n\n".to_vec(), CoreErrorKind::Protocol),
        ] {
            let server = test_server(TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, body)],
            })
            .await;
            let (_directory, core, conversation_id) = test_core();
            configure_network(&core, server.base_url);
            let (sender, mut receiver) = mpsc::unbounded_channel();
            core.start_text_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
            let error = loop {
                if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                    break error;
                }
            };
            assert_eq!(error.kind, expected);
            assert_eq!(
                core.storage.load_messages(&conversation_id).unwrap()[1].status,
                MessageStatus::Failed
            );
        }
    }

    #[tokio::test]
    async fn network_cancel_before_first_event_aborts_http_and_persists_terminal_state() {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::from_secs(5), success_tail())],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        request.await.unwrap();
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                    panic!("cancelled generation emitted content or completion")
                }
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert!(messages[1].parts.is_empty());
    }

    #[tokio::test]
    async fn network_mid_stream_cancel_keeps_partial_content_without_completion() {
        let first =
            b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"},\"finish_reason\":null}]}\n\n"
                .to_vec();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, first),
                (Duration::from_secs(5), success_tail()),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request: _,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "hello".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::TextDelta { .. }
            ) {
                break;
            }
        }
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::Completed { .. } => panic!("cancelled stream completed"),
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert_eq!(
            messages[1].parts,
            [MessagePart::Text {
                text: "hello".to_owned()
            }]
        );
    }

    #[tokio::test]
    async fn gemini_request_continuation_survives_restart_and_is_resubmitted() {
        let first_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("first answer", Some("sig-1")),
            )],
        })
        .await;
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        let core = Arc::new(CoreInner::new(storage).unwrap());
        configure_gemini_test(&core, first_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "first question".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let first_request = first_server.request.await.unwrap();
        assert!(first_request.starts_with("POST /v1beta/interactions HTTP/1.1\r\n"));
        assert!(
            first_request
                .to_ascii_lowercase()
                .contains("x-goog-api-key: test-gemini-secret\r\n")
        );
        let (_, first_body) = first_request.split_once("\r\n\r\n").unwrap();
        let first_json: serde_json::Value = serde_json::from_str(first_body).unwrap();
        assert_eq!(first_json["stream"], true);
        assert_eq!(first_json["store"], false);
        assert_eq!(first_json["input"][0]["type"], "user_input");
        assert_eq!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .len(),
            1
        );
        drop(core);

        let second_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, gemini_success("second answer", None))],
        })
        .await;
        let reopened = Arc::new(CoreInner::new(Storage::open(directory.path()).unwrap()).unwrap());
        configure_gemini_test(&reopened, second_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        reopened
            .start_text_generation(
                conversation_id.clone(),
                "second question".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let second_request = second_server.request.await.unwrap();
        let (_, second_body) = second_request.split_once("\r\n\r\n").unwrap();
        let second_json: serde_json::Value = serde_json::from_str(second_body).unwrap();
        assert_eq!(second_json["input"][0]["type"], "user_input");
        assert_eq!(second_json["input"][1]["type"], "thought");
        assert_eq!(second_json["input"][1]["signature"], "sig-1");
        assert_eq!(second_json["input"][2]["type"], "model_output");
        assert_eq!(second_json["input"][3]["type"], "user_input");
    }

    #[tokio::test]
    async fn gemini_continuation_never_reaches_openai_request() {
        let gemini_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("answer", Some("private-sig")),
            )],
        })
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, gemini_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "first".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }

        let openai_server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, success_tail())],
        })
        .await;
        configure_network(&core, openai_server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id,
            "second".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let request = openai_server.request.await.unwrap();
        assert!(!request.contains("private-sig"));
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let json: serde_json::Value = serde_json::from_str(body).unwrap();
        let messages = json["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[3]["role"], "user");
    }

    #[tokio::test]
    async fn gemini_mid_stream_cancel_drops_http_without_persisting_continuation() {
        let partial = concat!(
            "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
            "data: {\"index\":0,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
            "data: {\"index\":0,\"delta\":{\"text\":\"partial\",\"type\":\"text\"},\"event_type\":\"step.delta\"}\n\n"
        )
        .as_bytes()
        .to_vec();
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, partial),
                (Duration::from_secs(5), gemini_success("late", None)),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request: _,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "question".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::TextDelta { .. }
            ) {
                break;
            }
        }
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {
                break;
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .is_empty()
        );
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Cancelled);
        assert_eq!(
            messages[1].parts,
            [MessagePart::Text {
                text: "partial".to_owned()
            }]
        );
    }

    #[tokio::test]
    async fn gemini_cancel_before_first_event_drops_http_cleanly() {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::from_secs(5), gemini_success("late", None))],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed,
        } = server;
        let (_directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "question".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        request.await.unwrap();
        assert!(core.cancel_generation(&generation_id).unwrap());
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Cancelled { .. } => break,
                GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                    panic!("cancelled Gemini request emitted content or completion")
                }
                _ => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(2), client_closed)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(
            core.storage
                .load_provider_continuations(&conversation_id, "gemini_interactions")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Cancelled
        );
    }

    #[tokio::test]
    async fn mock_provider_deterministic_image_counting_and_followup() {
        let (directory, core, conversation_id) = test_core();
        let src_png = directory.path().join("fixture.png");
        std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "first look".to_owned(),
            vec![src_png.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let mut turn1_text = String::new();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::TextDelta { delta, .. } => turn1_text.push_str(&delta),
                GenerationEvent::Completed { .. } => break,
                _ => {}
            }
        }
        assert_eq!(turn1_text, "Mock received 1 image: first look");

        // Turn 2 follow up without re-attaching image
        let (sender2, mut receiver2) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "follow up question".to_owned(),
            Arc::new(ChannelSink(sender2)),
        )
        .unwrap();

        let mut turn2_text = String::new();
        loop {
            match next_event(&mut receiver2).await {
                GenerationEvent::TextDelta { delta, .. } => turn2_text.push_str(&delta),
                GenerationEvent::Completed { .. } => break,
                _ => {}
            }
        }
        // Historical image from Turn 1 must still be counted in canonical context!
        assert_eq!(turn2_text, "Mock received 1 image: follow up question");
    }

    #[tokio::test]
    async fn openai_vision_roundtrip_with_fake_server() {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![
                (Duration::ZERO, b"data: {\"choices\":[{\"delta\":{\"content\":\"saw photo\"},\"finish_reason\":null}]}\n\n".to_vec()),
                (Duration::from_millis(5), success_tail()),
            ],
        })
        .await;
        let TestServer {
            base_url,
            request,
            client_closed: _,
        } = server;

        let (directory, core, conversation_id) = test_core();
        configure_network(&core, base_url);

        let src_png = directory.path().join("photo.png");
        std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "What is this?".to_owned(),
            vec![src_png.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let req_body = request.await.unwrap();
        let body_json = request_json(&req_body);
        assert_eq!(body_json["stream"], true);

        let messages = body_json["messages"].as_array().unwrap();
        // System message + User message
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[1]["role"], "user");

        let content_parts = messages[1]["content"].as_array().unwrap();
        assert_eq!(content_parts[0]["type"], "text");
        assert_eq!(content_parts[0]["text"], "What is this?");
        assert_eq!(content_parts[1]["type"], "image_url");

        let url = content_parts[1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        let base64_payload = url.strip_prefix("data:image/png;base64,").unwrap();
        use base64::prelude::{BASE64_STANDARD, Engine};
        let decoded = BASE64_STANDARD.decode(base64_payload).unwrap();
        assert_eq!(decoded, crate::asset::tests::MIN_PNG);

        // Await generation complete
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }

        // Safety check 1: Prompt preview does NOT contain data:image/ or base64
        let preview = core.inspect_prompt(&conversation_id, "").unwrap();
        for entry in &preview {
            assert!(!entry.content.contains("data:image/"));
            assert!(!entry.content.contains(base64_payload));
            if entry.content.contains("[Image]") {
                assert!(entry.content.contains("mime: image/png"));
            }
        }

        // Safety check 2: SQLite verification
        let db_messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(db_messages.len(), 2);
        let user_msg = &db_messages[0];
        assert_eq!(user_msg.parts.len(), 2);
        assert!(
            matches!(user_msg.parts[0], MessagePart::Text { ref text } if text == "What is this?")
        );
        assert!(
            matches!(user_msg.parts[1], MessagePart::Image { ref mime_type, .. } if mime_type == "image/png")
        );

        let continuations = core
            .storage
            .load_provider_continuations(&conversation_id, "openai_compatible")
            .unwrap();
        assert!(continuations.is_empty());
    }

    #[tokio::test]
    async fn gemini_vision_and_restart_continuity_with_fake_server() {
        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    gemini_success("turn 1 answer", Some("sig-turn1")),
                )],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    gemini_success("turn 2 answer", Some("sig-turn2")),
                )],
            },
        ])
        .await;

        let (directory, core, conversation_id) = test_core();
        configure_gemini_test(&core, server.base_url.clone());

        let src_jpg = directory.path().join("photo.jpg");
        std::fs::write(&src_jpg, crate::asset::tests::MIN_JPEG).unwrap();

        // Round 1: user text + image
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "Describe the scene".to_owned(),
            vec![src_jpg.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let raw1 = server.requests.recv().await.unwrap();
        let json1 = request_json(&raw1);
        assert_eq!(json1["stream"], true);
        assert_eq!(json1["store"], false);
        let user_content1 = json1["input"][0]["content"].as_array().unwrap();
        assert_eq!(user_content1[0]["type"], "text");
        assert_eq!(user_content1[0]["text"], "Describe the scene");
        assert_eq!(user_content1[1]["type"], "image");
        assert_eq!(user_content1[1]["mime_type"], "image/jpeg");
        let base64_data = user_content1[1]["data"].as_str().unwrap();
        use base64::prelude::{BASE64_STANDARD, Engine};
        let decoded = BASE64_STANDARD.decode(base64_data).unwrap();
        assert_eq!(decoded, crate::asset::tests::MIN_JPEG);

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }

        // Verify continuation saved, but has NO image
        let continuations = core
            .storage
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap();
        assert_eq!(continuations.len(), 1);
        assert!(!continuations[0].payload.contains(base64_data));
        assert!(!continuations[0].payload.contains("image"));

        // Close Core, reopen storage
        drop(core);
        let reopened_storage = Storage::open(directory.path()).unwrap();
        let core2 = Arc::new(CoreInner::new(reopened_storage).unwrap());
        configure_gemini_test(&core2, server.base_url);

        // Round 2: follow-up text only
        let (sender2, mut receiver2) = mpsc::unbounded_channel();
        core2
            .start_text_generation(
                conversation_id.clone(),
                "what about the tree on the left?".to_owned(),
                Arc::new(ChannelSink(sender2)),
            )
            .unwrap();

        let raw2 = server.requests.recv().await.unwrap();
        let json2 = request_json(&raw2);
        let input2 = json2["input"].as_array().unwrap();

        // Must have:
        // 1. Historical UserInput (Round 1 text + image)
        // 2. Continued Assistant steps (Thought + ModelOutput)
        // 3. New UserInput (Round 2 text)
        assert_eq!(input2[0]["type"], "user_input");
        assert_eq!(input2[0]["content"][1]["type"], "image");
        assert_eq!(input2[0]["content"][1]["data"], base64_data);

        assert_eq!(input2[1]["type"], "thought");
        assert_eq!(input2[1]["signature"], "sig-turn1");
        assert_eq!(input2[2]["type"], "model_output");

        assert_eq!(input2[3]["type"], "user_input");
        assert_eq!(
            input2[3]["content"][0]["text"],
            "what about the tree on the left?"
        );

        loop {
            if matches!(
                next_event(&mut receiver2).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
    }

    #[tokio::test]
    async fn vision_tool_loop_preserves_images_across_turns() {
        let calls = [("call-vision-1", "echo", serde_json::json!({"text": "done"}))];
        let tool_turn = openai_tool_turn(&calls);
        let final_turn = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Final answer after echo.\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        )
        .as_bytes()
        .to_vec();

        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, tool_turn)],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, final_turn)],
            },
        ])
        .await;

        let (directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);

        let src_png = directory.path().join("photo.png");
        std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_generation(
            conversation_id.clone(),
            "/tool echo".to_owned(),
            vec![src_png.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

        let req1_raw = server.requests.recv().await.unwrap();
        let req1_json = request_json(&req1_raw);
        let user_content1 = req1_json["messages"][1]["content"].as_array().unwrap();
        assert_eq!(user_content1[1]["type"], "image_url");

        let req2_raw = server.requests.recv().await.unwrap();
        let req2_json = request_json(&req2_raw);
        let user_content2 = req2_json["messages"][1]["content"].as_array().unwrap();
        // Request #2 in the tool loop MUST still contain the image!
        assert_eq!(user_content2[1]["type"], "image_url");

        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
    }

    #[tokio::test]
    async fn edit_user_middle_and_regenerate_truncates_downstream_causal_chain() {
        let (_dir, core, conv_id) = test_core();

        // Turn 1: U1, A1
        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U1".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // Turn 2: U2, A2
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U2".into(),
            vec![],
            Arc::new(ChannelSink(s2)),
        )
        .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

        // Turn 3: U3, A3
        let (s3, mut r3) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U3".into(),
            vec![],
            Arc::new(ChannelSink(s3)),
        )
        .unwrap();
        while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}

        let messages = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(messages.len(), 6);
        let u2_id = messages[2].id.clone();
        let old_a2_id = messages[3].id.clone();

        // Edit U2 and regenerate
        let (s_edit, mut r_edit) = mpsc::unbounded_channel();
        core.edit_user_message_and_regenerate(
            conv_id.clone(),
            u2_id.clone(),
            "U2_edited".into(),
            vec![],
            vec![],
            Arc::new(ChannelSink(s_edit)),
        )
        .unwrap();
        while !matches!(
            next_event(&mut r_edit).await,
            GenerationEvent::Completed { .. }
        ) {}

        let new_messages = core.storage.load_messages(&conv_id).unwrap();
        // Should have U1 (0), A1 (1), U2_edited (2), A2_new (3)
        assert_eq!(new_messages.len(), 4);
        assert_eq!(new_messages[0].role, MessageRole::User);
        assert_eq!(new_messages[1].role, MessageRole::Assistant);
        assert_eq!(new_messages[2].role, MessageRole::User);
        assert_eq!(new_messages[2].id, u2_id);
        match &new_messages[2].parts[0] {
            MessagePart::Text { text } => assert_eq!(text, "U2_edited"),
            other => panic!("expected text part, got {:?}", other),
        }
        assert_eq!(new_messages[3].role, MessageRole::Assistant);
        assert_ne!(
            new_messages[3].id, old_a2_id,
            "must have a new assistant message id"
        );
        assert_eq!(new_messages[3].status, MessageStatus::Complete);
    }

    #[tokio::test]
    async fn edit_user_without_regenerate_truncates_and_updates_content() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U1".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        let messages = core.storage.load_messages(&conv_id).unwrap();
        let u1_id = messages[0].id.clone();

        core.edit_user_message(
            conv_id.clone(),
            u1_id.clone(),
            "U1_updated".into(),
            vec![],
            vec![],
        )
        .unwrap();

        let remaining = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, u1_id);
        match &remaining[0].parts[0] {
            MessagePart::Text { text } => assert_eq!(text, "U1_updated"),
            other => panic!("expected text part, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn regenerate_assistant_replaces_response_and_uses_latest_prompt_config() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Hello".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        let messages = core.storage.load_messages(&conv_id).unwrap();
        let old_a_id = messages[1].id.clone();

        // Bind character (Captain) to the conversation
        let character = core
            .storage
            .create_character("Captain", "You are a pirate captain.")
            .unwrap();
        let preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();
        core.update_conversation_profile(&conv_id, Some(&character.id), None, &preset_id)
            .unwrap();

        // Regenerate assistant
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.regenerate_assistant(conv_id.clone(), old_a_id.clone(), Arc::new(ChannelSink(s2)))
            .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

        let new_messages = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(new_messages.len(), 2);
        assert_eq!(new_messages[0].role, MessageRole::User);
        assert_eq!(new_messages[1].role, MessageRole::Assistant);
        assert_ne!(new_messages[1].id, old_a_id);

        // Verify that Prompt Inspection uses the latest Character Captain
        let inspection = core.inspect_prompt(&conv_id, "").unwrap();
        assert!(
            inspection
                .iter()
                .any(|entry| entry.content.contains("Captain"))
        );
    }

    #[tokio::test]
    async fn retry_failed_and_interrupted_generation() {
        let (_dir, core, conv_id) = test_core();

        // Start generation and simulate failure
        let (s1, mut r1) = mpsc::unbounded_channel();
        let gen_id = core
            .start_generation(
                conv_id.clone(),
                "Fail turn".into(),
                vec![],
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        let messages = core.storage.load_messages(&conv_id).unwrap();
        let a_id = messages[1].id.clone();

        // Mark as failed in storage
        let error = CoreError::provider("Simulated failure");
        core.storage
            .finish_generation(
                &gen_id,
                &a_id,
                GenerationStatus::Failed,
                &[MessagePart::Error {
                    kind: "provider".into(),
                    message: "Simulated failure".into(),
                }],
                Some(&error),
            )
            .unwrap();

        // Retry failed generation
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.retry_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s2)))
            .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

        let retried_messages = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(retried_messages.len(), 2);
        assert_eq!(retried_messages[1].status, MessageStatus::Complete);
        assert_ne!(retried_messages[1].id, a_id);

        // Now test retry on an interrupted generation (e.g. after restart)
        let interrupted_a_id = retried_messages[1].id.clone();
        core.storage
            .finish_generation(
                "interrupted-gen",
                &interrupted_a_id,
                GenerationStatus::Interrupted,
                &[MessagePart::Error {
                    kind: "interrupted".into(),
                    message: "interrupted".into(),
                }],
                None,
            )
            .unwrap();

        // Retry interrupted generation
        let (s3, mut r3) = mpsc::unbounded_channel();
        core.retry_generation(
            conv_id.clone(),
            interrupted_a_id.clone(),
            Arc::new(ChannelSink(s3)),
        )
        .unwrap();
        while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}

        let post_retry_messages = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(post_retry_messages.len(), 2);
        assert_eq!(post_retry_messages[1].status, MessageStatus::Complete);
    }

    #[tokio::test]
    async fn active_generation_busy_guard_blocks_all_mutations() {
        let server = sequence_test_server(vec![TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::from_millis(500),
                b"data: {\"choices\":[{\"delta\":{\"content\":\"slow\"}}]}\n\n".to_vec(),
            )],
        }])
        .await;

        let (_dir, core, conv_id) = test_core();
        configure_network(&core, server.base_url);

        let (s1, _r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Active prompt".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

        let messages = core.storage.load_messages(&conv_id).unwrap();
        let u_id = messages[0].id.clone();
        let a_id = messages[1].id.clone();

        // All mutations on this active conversation MUST return ConversationBusy!
        let err_edit = core.edit_user_message(
            conv_id.clone(),
            u_id.clone(),
            "new text".into(),
            vec![],
            vec![],
        );
        assert_eq!(err_edit.unwrap_err().kind, CoreErrorKind::ConversationBusy);

        let (s_err, _) = mpsc::unbounded_channel();
        let err_regen =
            core.regenerate_assistant(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s_err)));
        assert_eq!(err_regen.unwrap_err().kind, CoreErrorKind::ConversationBusy);

        let (s_err2, _) = mpsc::unbounded_channel();
        let err_retry =
            core.retry_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s_err2)));
        assert_eq!(err_retry.unwrap_err().kind, CoreErrorKind::ConversationBusy);

        let err_del = core.delete_message_and_subsequent(&conv_id, &u_id);
        assert_eq!(err_del.unwrap_err().kind, CoreErrorKind::ConversationBusy);

        // Cancel the generation so clean up happens
        core.cancel_conversation_generation(&conv_id).unwrap();
    }

    #[tokio::test]
    async fn gemini_continuation_invalidation_on_regenerate_and_edit() {
        let (_dir, core, conv_id) = test_core();

        // Turn 1
        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U1".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}
        let msgs1 = core.storage.load_messages(&conv_id).unwrap();
        let a1_id = msgs1[1].id.clone();

        // Commit fake Gemini continuation for A1
        let cont1 = ProviderContinuation {
            owner_message_id: a1_id.clone(),
            provider: "gemini_interactions".into(),
            model: "gemini-2.5-flash".into(),
            schema_version: 1,
            payload: "sig1".into(),
        };
        core.storage
            .finish_generation_with_continuation(
                "gen-1",
                &a1_id,
                GenerationStatus::Completed,
                &[MessagePart::Text { text: "A1".into() }],
                None,
                Some(&cont1),
            )
            .unwrap();

        // Turn 2
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U2".into(),
            vec![],
            Arc::new(ChannelSink(s2)),
        )
        .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
        let msgs2 = core.storage.load_messages(&conv_id).unwrap();
        let a2_id = msgs2[3].id.clone();

        // Commit fake Gemini continuation for A2
        let cont2 = ProviderContinuation {
            owner_message_id: a2_id.clone(),
            provider: "gemini_interactions".into(),
            model: "gemini-2.5-flash".into(),
            schema_version: 1,
            payload: "sig2".into(),
        };
        core.storage
            .finish_generation_with_continuation(
                "gen-2",
                &a2_id,
                GenerationStatus::Completed,
                &[MessagePart::Text { text: "A2".into() }],
                None,
                Some(&cont2),
            )
            .unwrap();

        // Verify both continuations exist
        let continuations = core
            .storage
            .load_provider_continuations(&conv_id, "gemini_interactions")
            .unwrap();
        assert_eq!(continuations.len(), 2);
        assert_eq!(continuations[0].payload, "sig1");
        assert_eq!(continuations[1].payload, "sig2");

        // Regenerate A2:
        // sig1 must remain, sig2 must be deleted!
        let (s_regen, mut r_regen) = mpsc::unbounded_channel();
        core.regenerate_assistant(
            conv_id.clone(),
            a2_id.clone(),
            Arc::new(ChannelSink(s_regen)),
        )
        .unwrap();
        while !matches!(
            next_event(&mut r_regen).await,
            GenerationEvent::Completed { .. }
        ) {}

        let continuations_after_regen = core
            .storage
            .load_provider_continuations(&conv_id, "gemini_interactions")
            .unwrap();
        assert_eq!(continuations_after_regen.len(), 1);
        assert_eq!(continuations_after_regen[0].payload, "sig1");

        // Now edit U1:
        // All continuations must be deleted!
        let u1_id = msgs1[0].id.clone();
        let (s_edit, mut r_edit) = mpsc::unbounded_channel();
        core.edit_user_message_and_regenerate(
            conv_id.clone(),
            u1_id,
            "U1_new".into(),
            vec![],
            vec![],
            Arc::new(ChannelSink(s_edit)),
        )
        .unwrap();
        while !matches!(
            next_event(&mut r_edit).await,
            GenerationEvent::Completed { .. }
        ) {}

        let continuations_after_edit = core
            .storage
            .load_provider_continuations(&conv_id, "gemini_interactions")
            .unwrap();
        assert!(
            continuations_after_edit.is_empty(),
            "all signatures must be gone after editing early turn"
        );
    }

    #[tokio::test]
    async fn provider_switch_after_mutation() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U1".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}
        let msgs = core.storage.load_messages(&conv_id).unwrap();
        let a1_id = msgs[1].id.clone();

        // Add Gemini continuation
        let cont = ProviderContinuation {
            owner_message_id: a1_id.clone(),
            provider: "gemini_interactions".into(),
            model: "gemini-2.5-flash".into(),
            schema_version: 1,
            payload: "sig1".into(),
        };
        core.storage
            .finish_generation_with_continuation(
                "gen-1",
                &a1_id,
                GenerationStatus::Completed,
                &[MessagePart::Text { text: "A1".into() }],
                None,
                Some(&cont),
            )
            .unwrap();

        // Switch to Mock provider and regenerate
        core.use_mock_provider().unwrap();
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.regenerate_assistant(conv_id.clone(), a1_id, Arc::new(ChannelSink(s2)))
            .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

        // Active provider Mock uses empty continuations
        let mock_conts = core
            .storage
            .load_provider_continuations(&conv_id, "mock")
            .unwrap();
        assert!(mock_conts.is_empty());
    }

    #[tokio::test]
    async fn vision_mutation_retains_and_updates_images() {
        let (_dir, core, conv_id) = test_core();
        let src_dir = tempfile::tempdir().unwrap();
        let png = crate::asset::tests::MIN_PNG;
        let img1 = src_dir.path().join("img1.png");
        let img2 = src_dir.path().join("img2.png");
        std::fs::write(&img1, png).unwrap();
        std::fs::write(&img2, png).unwrap();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Look at this image".into(),
            vec![img1.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        let msgs = core.storage.load_messages(&conv_id).unwrap();
        let u_id = msgs[0].id.clone();
        let old_asset_id = match &msgs[0].parts[1] {
            MessagePart::Image { attachment_id, .. } => attachment_id.clone(),
            other => panic!("expected image part, got {:?}", other),
        };

        // Edit user message: drop old image, add img2
        let (s2, mut r2) = mpsc::unbounded_channel();
        core.edit_user_message_and_regenerate(
            conv_id.clone(),
            u_id.clone(),
            "Look at new image".into(),
            vec![],
            vec![img2.to_str().unwrap().to_owned()],
            Arc::new(ChannelSink(s2)),
        )
        .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

        let msgs_after = core.storage.load_messages(&conv_id).unwrap();
        assert_eq!(msgs_after.len(), 2);
        let new_asset_id = match &msgs_after[0].parts[1] {
            MessagePart::Image { attachment_id, .. } => attachment_id.clone(),
            other => panic!("expected image part, got {:?}", other),
        };
        assert_ne!(new_asset_id, old_asset_id);

        // Old asset was dropped and had no other references -> cleaned up!
        assert!(core.storage.get_asset(&old_asset_id).unwrap().is_none());
        assert!(core.storage.get_asset(&new_asset_id).unwrap().is_some());
    }

    #[tokio::test]
    async fn conversation_updated_timestamp_updates_on_mutation() {
        let (_dir, core, conv1_id) = test_core();
        let _conv2 = core.storage.create_conversation("Second").unwrap();

        // Mutate conv1
        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv1_id.clone(),
            "Hello".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // conv1 should be at the top of list_conversations
        let list = core.storage.list_conversations().unwrap();
        assert_eq!(list[0].id, conv1_id);
    }

    #[tokio::test]
    async fn restart_after_mutation_persists_new_state() {
        let directory = tempfile::tempdir().unwrap();
        let conv_id;
        {
            let storage = Storage::open(directory.path()).unwrap();
            let core = Arc::new(CoreInner::new(storage).unwrap());
            let conv = core.storage.create_conversation("Restart").unwrap();
            conv_id = conv.id;

            let (s1, mut r1) = mpsc::unbounded_channel();
            core.start_generation(
                conv_id.clone(),
                "U1".into(),
                vec![],
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();
            while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

            let msgs = core.storage.load_messages(&conv_id).unwrap();
            let u1_id = msgs[0].id.clone();

            let (s2, mut r2) = mpsc::unbounded_channel();
            core.edit_user_message_and_regenerate(
                conv_id.clone(),
                u1_id,
                "U1_mutated".into(),
                vec![],
                vec![],
                Arc::new(ChannelSink(s2)),
            )
            .unwrap();
            while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
        }

        // Reopen core
        let reopened_storage = Storage::open(directory.path()).unwrap();
        let msgs = reopened_storage.load_messages(&conv_id).unwrap();
        assert_eq!(msgs.len(), 2);
        match &msgs[0].parts[0] {
            MessagePart::Text { text } => assert_eq!(text, "U1_mutated"),
            other => panic!("expected text part, got {:?}", other),
        }
        assert_eq!(msgs[1].status, MessageStatus::Complete);
    }

    #[tokio::test]
    async fn update_conversation_profile_busy_guard_test() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "Start".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

        let default_preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();

        // While active, updating profile on this conversation must return ConversationBusy
        let err = core.update_conversation_profile(&conv_id, None, None, &default_preset_id);
        assert!(err.is_err());
        assert_eq!(
            err.unwrap_err().kind,
            crate::error::CoreErrorKind::ConversationBusy
        );

        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // Once completed, updating profile succeeds
        let char = core
            .storage
            .create_character("Sensei", "Wise teacher")
            .unwrap();
        assert!(
            core.update_conversation_profile(&conv_id, Some(&char.id), None, &default_preset_id)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn conversation_profile_switch_changes_prompt_assembly() {
        let (_dir, core, conv_id) = test_core();

        let default_preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();
        let char_a = core
            .storage
            .create_character("Hero", "Hero definition")
            .unwrap();
        let char_b = core
            .storage
            .create_character("Villain", "Villain definition")
            .unwrap();

        core.update_conversation_profile(&conv_id, Some(&char_a.id), None, &default_preset_id)
            .unwrap();
        let insp_a = core.inspect_prompt(&conv_id, "hello").unwrap();
        assert!(insp_a.iter().any(|e| e.content.contains("Hero definition")));
        assert!(
            !insp_a
                .iter()
                .any(|e| e.content.contains("Villain definition"))
        );

        // Switch to char_b
        core.update_conversation_profile(&conv_id, Some(&char_b.id), None, &default_preset_id)
            .unwrap();
        let insp_b = core.inspect_prompt(&conv_id, "hello").unwrap();
        assert!(
            insp_b
                .iter()
                .any(|e| e.content.contains("Villain definition"))
        );
        assert!(!insp_b.iter().any(|e| e.content.contains("Hero definition")));
    }

    #[tokio::test]
    async fn concurrent_start_generation_race_on_same_conversation_enforces_exclusivity() {
        let (_dir, core, conv_id) = test_core();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));

        let (s1, mut r1) = mpsc::unbounded_channel();
        let (s2, r2) = mpsc::unbounded_channel();
        let sink1: Arc<dyn EventSink> = Arc::new(ChannelSink(s1));
        let sink2: Arc<dyn EventSink> = Arc::new(ChannelSink(s2));

        let core1 = Arc::clone(&core);
        let conv_id1 = conv_id.clone();
        let b1 = Arc::clone(&barrier);
        let handle1 = tokio::spawn(async move {
            b1.wait().await;
            core1.start_text_generation(conv_id1, "Prompt 1".to_string(), sink1)
        });

        let core2 = Arc::clone(&core);
        let conv_id2 = conv_id.clone();
        let b2 = Arc::clone(&barrier);
        let handle2 = tokio::spawn(async move {
            b2.wait().await;
            core2.start_text_generation(conv_id2, "Prompt 2".to_string(), sink2)
        });

        let (res1, res2) = tokio::join!(handle1, handle2);
        let res1 = res1.unwrap();
        let res2 = res2.unwrap();

        let (winner_res, loser_res) = match (&res1, &res2) {
            (Ok(_), Err(_)) => (res1, res2),
            (Err(_), Ok(_)) => (res2, res1),
            _ => panic!("Expected exactly one winner and one loser, got: ({res1:?}, {res2:?})"),
        };

        assert!(winner_res.is_ok());
        let loser_err = loser_res.unwrap_err();
        assert_eq!(loser_err.kind, CoreErrorKind::ConversationBusy);

        // Verify that the winner can complete normally
        let mut completed = false;
        let mut active_receiver = if r1.recv().await.is_some() { r1 } else { r2 };
        while let Some(event) = active_receiver.recv().await {
            if matches!(event, GenerationEvent::Completed { .. }) {
                completed = true;
                break;
            }
        }
        assert!(completed);

        // Verify exactly one active/completed generation session was persisted in SQLite
        let messages = core.storage.load_messages(&conv_id).unwrap();
        let user_messages: Vec<_> = messages
            .iter()
            .filter(|m| m.role == MessageRole::User)
            .collect();
        assert_eq!(
            user_messages.len(),
            1,
            "only the winning turn should be inserted into SQLite"
        );
    }

    #[tokio::test]
    async fn global_concurrent_race_between_different_conversations_allows_exactly_one_winner() {
        let (_dir, core, conv1) = test_core();
        let conv2 = core.storage.create_conversation("Second").unwrap().id;

        let (s1, r1) = mpsc::unbounded_channel();
        let (s2, r2) = mpsc::unbounded_channel();

        let core1 = Arc::clone(&core);
        let c1 = conv1.clone();
        let handle1 = tokio::spawn(async move {
            core1.start_text_generation(c1, "Prompt 1".to_string(), Arc::new(ChannelSink(s1)))
        });

        let core2 = Arc::clone(&core);
        let c2 = conv2.clone();
        let handle2 = tokio::spawn(async move {
            core2.start_text_generation(c2, "Prompt 2".to_string(), Arc::new(ChannelSink(s2)))
        });

        let (res1, res2) = tokio::join!(handle1, handle2);
        let res1 = res1.unwrap();
        let res2 = res2.unwrap();

        let (winner_conv, loser_conv, loser_err) = match (&res1, &res2) {
            (Ok(_), Err(err)) => (conv1.clone(), conv2.clone(), err),
            (Err(err), Ok(_)) => (conv2.clone(), conv1.clone(), err),
            _ => panic!("Expected exactly one winner and one loser, got: ({res1:?}, {res2:?})"),
        };

        assert_eq!(loser_err.kind, CoreErrorKind::ConversationBusy);

        // Loser conversation must have ZERO messages in SQLite (Stage A rejected)
        let loser_messages = core.storage.load_messages(&loser_conv).unwrap();
        assert!(
            loser_messages.is_empty(),
            "loser turn must leave no user message or assistant placeholder"
        );

        // Winner completes normally
        let mut active_receiver = if res1.is_ok() { r1 } else { r2 };
        while !matches!(
            next_event(&mut active_receiver).await,
            GenerationEvent::Completed { .. }
        ) {}

        let winner_messages = core.storage.load_messages(&winner_conv).unwrap();
        assert_eq!(winner_messages.len(), 2);
    }

    #[tokio::test]
    async fn active_generation_blocks_send_on_different_conversation_until_completed() {
        let (_dir, core, conv1) = test_core();
        let conv2 = core.storage.create_conversation("Second").unwrap().id;

        let (s1, mut r1) = mpsc::unbounded_channel();
        let res1 = core.start_text_generation(
            conv1.clone(),
            "Prompt 1".to_string(),
            Arc::new(ChannelSink(s1)),
        );
        assert!(res1.is_ok(), "conv1 generation should start");

        // While conv1 is active, sending on conv2 must fail with ConversationBusy
        let (s2, _) = mpsc::unbounded_channel();
        let res2 = core.start_text_generation(
            conv2.clone(),
            "Prompt 2".to_string(),
            Arc::new(ChannelSink(s2)),
        );
        assert!(res2.is_err());
        assert_eq!(
            res2.unwrap_err().kind,
            CoreErrorKind::ConversationBusy,
            "must reject cross-conversation generation while another is active"
        );

        // Wait for conv1 to complete
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // After completion, sending on conv2 must succeed
        let (s3, mut r3) = mpsc::unbounded_channel();
        let res3 = core.start_text_generation(
            conv2.clone(),
            "Prompt 2".to_string(),
            Arc::new(ChannelSink(s3)),
        );
        assert!(
            res3.is_ok(),
            "conv2 generation must succeed after conv1 completes"
        );
        while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}
    }

    #[tokio::test]
    async fn active_generation_blocks_send_on_different_conversation_until_cancelled() {
        let (_dir, core, conv1) = test_core();
        let conv2 = core.storage.create_conversation("Second").unwrap().id;

        let (s1, mut r1) = mpsc::unbounded_channel();
        let gen_id = core
            .start_text_generation(
                conv1.clone(),
                "/delay 50".to_string(),
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();

        // While conv1 is generating, sending on conv2 is blocked
        let (s2, _) = mpsc::unbounded_channel();
        let res2 = core.start_text_generation(
            conv2.clone(),
            "Prompt 2".to_string(),
            Arc::new(ChannelSink(s2)),
        );
        assert!(res2.is_err());
        assert_eq!(res2.unwrap_err().kind, CoreErrorKind::ConversationBusy);

        // Cancel generation on conv1
        assert!(core.cancel_generation(&gen_id).unwrap());
        while !matches!(next_event(&mut r1).await, GenerationEvent::Cancelled { .. }) {}

        // After cancel, sending on conv2 must succeed
        let (s3, mut r3) = mpsc::unbounded_channel();
        let res3 = core.start_text_generation(
            conv2.clone(),
            "Prompt 2".to_string(),
            Arc::new(ChannelSink(s3)),
        );
        assert!(
            res3.is_ok(),
            "conv2 generation must succeed after conv1 is cancelled"
        );
        while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}
    }

    #[tokio::test]
    async fn reservation_cleans_up_on_failure_and_does_not_leak_busy_state() {
        let (_dir, core, conv_id) = test_core();

        let (s1, _r1) = mpsc::unbounded_channel();
        // Empty message fails validation before session spawn
        let err = core.start_generation(
            conv_id.clone(),
            "".to_string(),
            vec![],
            Arc::new(ChannelSink(s1)),
        );
        assert!(err.is_err());
        assert_eq!(err.unwrap_err().kind, CoreErrorKind::InvalidInput);

        // Conversation must NOT be left in reserved/busy state
        let (s2, mut r2) = mpsc::unbounded_channel();
        let ok = core.start_text_generation(
            conv_id,
            "Valid message".to_string(),
            Arc::new(ChannelSink(s2)),
        );
        assert!(
            ok.is_ok(),
            "subsequent send must succeed if reservation cleaned up properly"
        );

        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
    }

    #[tokio::test]
    async fn delete_active_conversation_is_blocked_by_busy_guard() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        let _gen_id = core
            .start_text_generation(
                conv_id.clone(),
                "Hello".to_string(),
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();

        // While active, deleting the conversation must fail with ConversationBusy
        let delete_err = core.delete_conversation(&conv_id);
        assert!(delete_err.is_err());
        assert_eq!(
            delete_err.unwrap_err().kind,
            CoreErrorKind::ConversationBusy
        );

        // Conversation still exists in storage
        assert!(
            core.storage
                .list_conversations()
                .unwrap()
                .iter()
                .any(|c| c.id == conv_id)
        );

        // Wait for generation to complete
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // Now deletion must succeed
        assert!(core.delete_conversation(&conv_id).is_ok());
        assert!(
            !core
                .storage
                .list_conversations()
                .unwrap()
                .iter()
                .any(|c| c.id == conv_id)
        );
    }

    #[tokio::test]
    async fn phase12a_archive_blocked_while_busy_rename_and_pin_allowed() {
        let (_dir, core, conv_id) = test_core();

        let (s1, mut r1) = mpsc::unbounded_channel();
        let _gen_id = core
            .start_text_generation(
                conv_id.clone(),
                "Hello".to_string(),
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();

        // Archive is blocked by busy guard
        let archive_err = core.set_conversation_archived(&conv_id, true);
        assert!(archive_err.is_err());
        assert_eq!(
            archive_err.unwrap_err().kind,
            CoreErrorKind::ConversationBusy
        );

        // Rename and Pin are allowed while active
        assert!(
            core.rename_conversation(&conv_id, "Renamed Mid Flight")
                .is_ok()
        );
        assert!(core.set_conversation_pinned(&conv_id, true).is_ok());

        // Wait for generation to complete
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // Now archive succeeds
        assert!(core.set_conversation_archived(&conv_id, true).is_ok());
        let archived_list = core.list_conversation_summaries(true).unwrap();
        assert!(archived_list.iter().any(|c| c.id == conv_id));
    }

    #[tokio::test]
    async fn phase11_3_tool_runtime_mutation_and_generation_mutual_exclusion() {
        let (_dir, core, conv_id) = test_core();

        // 1. When tool runtime mutation reservation is held, start_text_generation is rejected with RuntimeBusy.
        let reservation = core.reserve_tool_runtime_mutation().unwrap();
        let (s0, _r0) = mpsc::unbounded_channel();
        let busy_err = core
            .start_text_generation(
                conv_id.clone(),
                "Hello".to_string(),
                Arc::new(ChannelSink(s0)),
            )
            .unwrap_err();
        assert_eq!(busy_err.kind, CoreErrorKind::RuntimeBusy);
        assert!(
            busy_err
                .user_message
                .contains("MCP tools are currently being updated")
        );

        // Dropping reservation allows generation to proceed.
        drop(reservation);

        let (s1, mut r1) = mpsc::unbounded_channel();
        let _gen_id = core
            .start_text_generation(
                conv_id.clone(),
                "Hello".to_string(),
                Arc::new(ChannelSink(s1)),
            )
            .unwrap();

        // 2. While generation is active, MCP mutations are rejected with InvalidInput.
        let connect_err = core.connect_mcp_server("test-srv").await.unwrap_err();
        assert_eq!(connect_err.kind, CoreErrorKind::InvalidInput);
        assert!(
            connect_err
                .user_message
                .contains("MCP settings cannot change during generation")
        );

        let disconnect_err = core.disconnect_mcp_server("test-srv").await.unwrap_err();
        assert_eq!(disconnect_err.kind, CoreErrorKind::InvalidInput);

        // Wait for generation to finish
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // 3. Once generation finishes, mutating reservation succeeds.
        let reservation = core.reserve_tool_runtime_mutation();
        assert!(reservation.is_ok());
    }

    #[tokio::test]
    async fn phase11_3_terminal_persistence_failure_degrades_core_and_blocks_new_generation() {
        let (_dir, core, conv_id) = test_core();

        // Inject terminal write failure
        core.storage.fail_next_terminal_write();

        let (s1, mut r1) = mpsc::unbounded_channel();
        let errors = Arc::new(Mutex::new(Vec::new()));
        let _gen_id = core
            .start_text_generation(
                conv_id.clone(),
                "Hello".to_string(),
                Arc::new(SafeChannelSink {
                    events: s1,
                    errors: Arc::clone(&errors),
                }),
            )
            .unwrap();

        // Drain events: should receive Started and TextDelta, but NOT Completed
        let mut saw_started = false;
        let mut saw_completed = false;
        while let Some(event) = r1.recv().await {
            match event {
                GenerationEvent::Started { .. } => saw_started = true,
                GenerationEvent::Completed { .. } => saw_completed = true,
                _ => {}
            }
        }
        assert!(saw_started);
        assert!(!saw_completed);
        assert_eq!(errors.lock().unwrap().len(), 1);

        // Core must now be degraded: next generation fails with Storage error
        let (s2, _r2) = mpsc::unbounded_channel();
        let degraded_err = core
            .start_text_generation(
                conv_id.clone(),
                "Second".to_string(),
                Arc::new(ChannelSink(s2)),
            )
            .unwrap_err();
        assert_eq!(degraded_err.kind, CoreErrorKind::Storage);
        assert!(
            degraded_err
                .user_message
                .contains("Restart Kevera after resolving the storage problem")
        );

        // Busy guard also reports the degraded state
        let busy_check = core.ensure_conversation_not_busy(&conv_id).unwrap_err();
        assert_eq!(busy_check.kind, CoreErrorKind::Storage);
    }

    #[tokio::test]
    async fn phase11_3_inspect_mutation_impact_detects_tool_activity() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conv_id = storage.create_conversation("Impact Test").unwrap().id;

        // No tool activity initially
        let impact_empty = storage.inspect_mutation_impact(&conv_id, None).unwrap();
        assert!(!impact_empty.has_tool_activity);

        // Start generation 1
        let started = storage
            .start_generation(&conv_id, "run a tool", &[], "test-provider")
            .unwrap();
        let messages = storage.load_messages(&conv_id).unwrap();
        let user_msg_1_id = messages[0].id.clone();

        let call = crate::tool::ToolCall {
            id: "call-1".to_owned(),
            name: "echo".to_owned(),
            arguments: serde_json::json!({"text": "hi"}),
        };
        storage
            .create_tool_run(&started.generation_id, &call)
            .unwrap();

        // Finish generation 1
        storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[],
                None,
            )
            .unwrap();

        // Whole conversation impact check
        let impact_all = storage.inspect_mutation_impact(&conv_id, None).unwrap();
        assert!(impact_all.has_tool_activity);

        // From user_msg_1 onwards (covers gen_id and tool run)
        let impact_from_user1 = storage
            .inspect_mutation_impact(&conv_id, Some(&user_msg_1_id))
            .unwrap();
        assert!(impact_from_user1.has_tool_activity);

        // Start generation 2 after generation 1
        let _started2 = storage
            .start_generation(&conv_id, "after tool run", &[], "test-provider")
            .unwrap();
        let messages2 = storage.load_messages(&conv_id).unwrap();
        let user_msg_2_id = messages2[2].id.clone();

        // From user_msg_2 onwards (does NOT cover the earlier tool run in generation 1)
        let impact_from_later = storage
            .inspect_mutation_impact(&conv_id, Some(&user_msg_2_id))
            .unwrap();
        assert!(!impact_from_later.has_tool_activity);
    }

    #[tokio::test]
    async fn phase11_3_insecure_http_validation_open_ai_and_mcp() {
        let (_dir, core, _conv_id) = test_core();

        // OpenAI: plain HTTP rejected without allow_insecure_http
        let err_openai = core.configure_open_ai_compatible(
            "http://example.com/v1".to_owned(),
            "secret".to_owned(),
            "model".to_owned(),
            false,
        );
        assert!(err_openai.is_err());
        assert_eq!(err_openai.unwrap_err().kind, CoreErrorKind::InvalidInput);

        // OpenAI: plain HTTP accepted with allow_insecure_http
        let ok_openai = core.configure_open_ai_compatible(
            "http://example.com/v1".to_owned(),
            "secret".to_owned(),
            "model".to_owned(),
            true,
        );
        assert!(ok_openai.is_ok());

        // MCP: plain HTTP rejected without allow_insecure_http
        assert!(crate::mcp::validate_server_url("http://example.com/mcp", false).is_err());

        // MCP: plain HTTP accepted with allow_insecure_http
        assert!(crate::mcp::validate_server_url("http://example.com/mcp", true).is_ok());
    }

    #[tokio::test]
    async fn prompt_budget_configuration_and_truncation_in_generation() {
        let (_directory, core, conversation_id) = test_core();

        // 1. Validation tests
        assert!(core.configure_prompt_budget(Some(0), Some(10)).is_err());
        assert!(core.configure_prompt_budget(Some(100), Some(100)).is_err());
        assert!(core.configure_prompt_budget(Some(100), Some(200)).is_err());
        assert!(core.configure_prompt_budget(Some(100), None).is_err());

        // 2. Generation without budget sends all history
        let s1 = core
            .storage
            .start_generation(&conversation_id, "msg1", &[], "mock")
            .unwrap();
        core.storage
            .finish_generation(
                &s1.generation_id,
                &s1.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "reply1".to_owned(),
                }],
                None,
            )
            .unwrap();

        let _s2 = core
            .storage
            .start_generation(&conversation_id, "msg2", &[], "mock")
            .unwrap();

        let full_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
        let full_count = full_assembly.messages.len();

        // 3. Configure a tight budget that truncates oldest message
        let sys_tokens =
            crate::prompt::estimator::estimate_plain_block_tokens("You are a helpful assistant.");
        let cur_tokens = crate::prompt::estimator::estimate_text_tokens("msg2") + 4;
        let mandatory = sys_tokens + cur_tokens;

        core.configure_prompt_budget(Some(mandatory + 10 + 2), Some(10))
            .unwrap();
        let truncated_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
        assert!(truncated_assembly.messages.len() < full_count);

        // The inspection list surfaces the truncation boundary exactly once,
        // positioned before the oldest kept conversation entry.
        let truncation_entries: Vec<&PromptInspectionEntry> = truncated_assembly
            .inspection
            .iter()
            .filter(|entry| {
                matches!(
                    entry.source,
                    crate::prompt::PromptSource::HistoryTruncation { .. }
                )
            })
            .collect();
        assert_eq!(truncation_entries.len(), 1, "one truncation marker");
        match &truncation_entries[0].source {
            crate::prompt::PromptSource::HistoryTruncation {
                dropped_message_count,
                dropped_estimated_tokens,
            } => {
                assert!(*dropped_message_count >= 1);
                assert!(*dropped_estimated_tokens > 0);
                assert!(truncation_entries[0].content.contains("已截断"));
            }
            other => panic!("unexpected source: {other:?}"),
        }
        let first_truncation_index = truncated_assembly
            .inspection
            .iter()
            .position(|entry| {
                matches!(
                    entry.source,
                    crate::prompt::PromptSource::HistoryTruncation { .. }
                )
            })
            .unwrap();
        let first_conversation_index = truncated_assembly
            .inspection
            .iter()
            .position(|entry| {
                matches!(
                    entry.source,
                    crate::prompt::PromptSource::Conversation { .. }
                )
            })
            .expect("kept history present");
        assert!(first_truncation_index < first_conversation_index);

        // 4. Over-budget mandatory fails generation
        core.configure_prompt_budget(Some(mandatory + 10 - 1), Some(10))
            .unwrap();
        let err = core.assemble_prompt(&conversation_id, "", None);
        assert!(err.is_err());
        let err = err.unwrap_err();
        assert_eq!(err.kind, CoreErrorKind::InvalidInput);
        assert!(err.user_message.contains("超出上下文预算"));

        // 5. Unset budget restores full history and drops the truncation marker
        core.configure_prompt_budget(None, None).unwrap();
        let restored_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
        assert_eq!(restored_assembly.messages.len(), full_count);
        assert!(restored_assembly.inspection.iter().all(|entry| {
            !matches!(
                entry.source,
                crate::prompt::PromptSource::HistoryTruncation { .. }
            )
        }));
    }

    #[tokio::test]
    async fn provider_profile_lifecycle_activation_budget_and_busy_guard() {
        let (_dir, core, conv_id) = test_core();

        // 1. Initial state is mock provider, no active profile pointer
        assert_eq!(core.storage.get_active_provider_profile_id().unwrap(), None);
        assert_eq!(core.provider_summary().unwrap().kind, ProviderKind::Mock);

        // 2. Create profile 1 (openai_compatible with budget)
        let row1 = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p1".to_owned(),
            display_name: "OpenAI Profile".to_owned(),
            kind: "openai_compatible".to_owned(),
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: Some(64000),
            response_reserve_tokens: Some(2048),
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
            reasoning_effort: None,
            use_responses_api: false,
        };
        core.storage.insert_provider_profile(&row1).unwrap();

        // 3. Create profile 2 (gemini without budget)
        let row2 = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p2".to_owned(),
            display_name: "Gemini Profile".to_owned(),
            kind: "gemini".to_owned(),
            base_url: "".to_owned(),
            model: "gemini-2.0-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
            reasoning_effort: None,
            use_responses_api: false,
        };
        core.storage.insert_provider_profile(&row2).unwrap();

        // 4. Busy guard: while generation is active, activating provider is blocked
        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "/delay 600".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

        let busy_err = core.activate_provider_profile("p1", "test-openai-key");
        assert!(busy_err.is_err());
        assert_eq!(
            busy_err.unwrap_err().user_message,
            "Cannot switch providers while a generation is active."
        );

        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        // 5. After generation completes, activating profile 1 succeeds
        let summary1 = core
            .activate_provider_profile("p1", "test-openai-key")
            .unwrap();
        assert_eq!(summary1.kind, ProviderKind::OpenAiCompatible);
        assert_eq!(summary1.model, "gpt-4o");
        assert_eq!(
            core.storage.get_active_provider_profile_id().unwrap(),
            Some("p1".to_owned())
        );

        // Check that budget was applied to prompt_budget
        let budget1 = core.get_prompt_budget().unwrap().unwrap();
        assert_eq!(budget1.context_window_tokens, 64000);
        assert_eq!(budget1.response_reserve_tokens, 2048);

        // 6. Delete active profile p1 is rejected
        let del_err = core.delete_provider_profile("p1");
        assert!(del_err.is_err());
        assert_eq!(del_err.unwrap_err().kind, CoreErrorKind::InvalidInput);

        // 7. Activating profile 2 succeeds
        let summary2 = core
            .activate_provider_profile("p2", "test-gemini-key")
            .unwrap();
        assert_eq!(summary2.kind, ProviderKind::Gemini);
        assert_eq!(summary2.model, "gemini-2.0-flash");
        assert_eq!(
            core.storage.get_active_provider_profile_id().unwrap(),
            Some("p2".to_owned())
        );

        // Profile 2 has no budget, so budget is reset to None
        assert_eq!(core.get_prompt_budget().unwrap(), None);

        // 8. Now p1 is no longer active, deleting p1 succeeds
        core.delete_provider_profile("p1").unwrap();
        assert!(core.storage.get_provider_profile("p1").unwrap().is_none());

        // 9. Switch back to mock provider clears active pointer and budget
        core.use_mock_provider().unwrap();
        assert_eq!(core.provider_summary().unwrap().kind, ProviderKind::Mock);
        assert_eq!(core.storage.get_active_provider_profile_id().unwrap(), None);
        assert_eq!(core.get_prompt_budget().unwrap(), None);
    }

    #[tokio::test]
    async fn gemini_provider_profile_custom_base_url_and_insecure_http() {
        let (_dir, core, _conv_id) = test_core();

        // 1. Insecure http without allow_insecure_http is rejected on activation
        let row_insecure = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p-insecure".to_owned(),
            display_name: "Insecure Gemini".to_owned(),
            kind: "gemini".to_owned(),
            base_url: "http://192.168.1.50:8080".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
            reasoning_effort: None,
            use_responses_api: false,
        };
        core.storage.insert_provider_profile(&row_insecure).unwrap();

        let err = core.activate_provider_profile("p-insecure", "secret");
        assert!(err.is_err());
        assert!(
            err.unwrap_err()
                .user_message
                .contains("uses unencrypted HTTP")
        );

        // 2. Custom https base_url succeeds and populates summary base_url
        let row_custom = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p-custom".to_owned(),
            display_name: "Custom Gemini".to_owned(),
            kind: "gemini".to_owned(),
            base_url: "https://my-gemini-proxy.com/api".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
            reasoning_effort: Some("high".to_owned()),
            use_responses_api: false,
        };
        core.storage.insert_provider_profile(&row_custom).unwrap();

        let summary = core
            .activate_provider_profile("p-custom", "secret")
            .unwrap();
        assert_eq!(summary.kind, ProviderKind::Gemini);
        assert_eq!(summary.model, "gemini-2.5-flash");
        assert_eq!(
            summary.base_url,
            Some("https://my-gemini-proxy.com/api".to_owned())
        );
    }

    #[tokio::test]
    async fn openai_provider_profile_with_responses_api_activation() {
        let (_dir, core, _conv_id) = test_core();

        // 1. Base URL ending with /responses is rejected
        let row_invalid = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p-resp-invalid".to_owned(),
            display_name: "Invalid Responses Profile".to_owned(),
            kind: "openai_compatible".to_owned(),
            base_url: "https://api.openai.com/v1/responses".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
            reasoning_effort: None,
            use_responses_api: true,
        };
        core.storage.insert_provider_profile(&row_invalid).unwrap();

        let err = core.activate_provider_profile("p-resp-invalid", "secret");
        assert!(err.is_err());
        assert!(
            err.unwrap_err()
                .user_message
                .contains("not the responses endpoint")
        );

        // 2. Normal root URL with use_responses_api activates OpenAiResponsesProvider
        let row_valid = crate::storage::provider_profiles::ProviderProfileRow {
            id: "p-resp-valid".to_owned(),
            display_name: "Valid Responses Profile".to_owned(),
            kind: "openai_compatible".to_owned(),
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
            reasoning_effort: Some("high".to_owned()),
            use_responses_api: true,
        };
        core.storage.insert_provider_profile(&row_valid).unwrap();

        let summary = core
            .activate_provider_profile("p-resp-valid", "secret")
            .unwrap();
        assert_eq!(summary.kind, ProviderKind::OpenAiCompatible);
        assert_eq!(summary.model, "gpt-5.1");
        assert_eq!(
            summary.base_url,
            Some("https://api.openai.com/v1".to_owned())
        );
    }

    #[tokio::test]
    async fn core_open_with_mcp_servers_loads_disconnected_status() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::open(temp.path()).unwrap();

        let s1 = crate::storage::mcp_servers::McpServerRow {
            id: "mcp1".to_owned(),
            display_name: "MCP Server 1".to_owned(),
            server_url: "https://mcp1.example.com/mcp".to_owned(),
            allow_insecure_http: false,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        let s2 = crate::storage::mcp_servers::McpServerRow {
            id: "mcp2".to_owned(),
            display_name: "MCP Server 2".to_owned(),
            server_url: "https://mcp2.example.com/mcp".to_owned(),
            allow_insecure_http: false,
            enabled: true,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
        };
        storage.insert_mcp_server(&s1).unwrap();
        storage.insert_mcp_server(&s2).unwrap();

        let core = CoreInner::new_with_debug_tools(storage, false).unwrap();
        let statuses = core.list_mcp_servers().await;
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].server_id, "mcp1");
        assert_eq!(
            statuses[0].state,
            crate::mcp::McpConnectionState::Disconnected
        );
        assert_eq!(statuses[1].server_id, "mcp2");
        assert_eq!(
            statuses[1].state,
            crate::mcp::McpConnectionState::Disconnected
        );
    }
}
