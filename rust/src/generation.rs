use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use crate::{
    api::GenerationEvent,
    context_projection::ContextProjection,
    domain::{ConversationSummary, GenerationStatus, MessagePart},
    error::CoreError,
    logging::{BUSINESS_KEY_LOGGING, LogStore, LoggingSettings},
    mcp::{McpManager, McpServerStatus},
    prompt::{PromptAssembler, PromptAssembly, PromptInspectionEntry},
    provider::{AssetResolver, CanonicalGenerationRequest, Provider},
    storage::{EditUserMessageParams, Storage, StorageExclusiveGuard},
    tool::{ToolError, ToolRuntime},
};

pub(crate) use self::provider_config::ActiveProvider;
pub use self::provider_config::{ProviderKind, ProviderSummary};
use self::session::{SessionContext, SessionExit, run_session};

mod context_summary;
pub(crate) mod model_tasks;
pub(crate) mod observation;
mod provider_config;
mod session;
pub(crate) mod tavern;

pub trait EventSink: Send + Sync {
    fn add(&self, event: GenerationEvent);
    fn add_error(&self, error: CoreError);
}

struct SessionControl {
    conversation_id: String,
    cancellation: CancellationToken,
    abort: Option<AbortHandle>,
}

/// Synthetic continuation instruction; budgeted separately from user text and never used for triggers.
const CONTINUE_INSTRUCTION: &str = "Continue your last reply exactly where it stopped. Output only the continuation text; do not repeat earlier text and do not add commentary.";

/// Phase 17 impersonate prompt: asks the model to draft the user's next
/// message; the persona block (if bound) is already part of the assembled
/// prompt.
const IMPERSONATE_INSTRUCTION: &str = "Draft the next message the user would send in this conversation, written in their voice. Output only the message text.";

// Files belong to this batch until the message transaction commits.
struct ImportedImages<'a> {
    store: &'a crate::asset::AssetStore,
    assets: Vec<crate::asset::Asset>,
}

impl<'a> ImportedImages<'a> {
    fn new(store: &'a crate::asset::AssetStore, paths: &[String]) -> Result<Self, CoreError> {
        let mut batch = Self {
            store,
            assets: Vec::new(),
        };
        for path in paths {
            batch
                .assets
                .push(store.import_file(path, None, crate::asset::AssetOrigin::Upload)?);
        }
        Ok(batch)
    }

    fn persisted(&mut self) {
        self.assets.clear();
    }
}

impl Drop for ImportedImages<'_> {
    fn drop(&mut self) {
        for asset in &self.assets {
            let _ = self.store.delete_file(&asset.relative_path);
        }
    }
}

#[derive(Clone)]
pub(crate) struct MomentsModelCredentials {
    pub model_id: String,
    pub kind: String,
    pub base_url: String,
    pub api_key: String,
    pub headers: Vec<crate::api::providers::RequestHeader>,
}

pub struct CoreInner {
    pub storage: Arc<Storage>,
    executor: GenerationExecutor,
    pub(crate) tool_runtime: Arc<ToolRuntime>,
    pub(crate) scene_state_tool: Arc<crate::scene_state::UpdateSceneStateTool>,
    pub(crate) mcp_manager: McpManager,
    pub(crate) provider: Mutex<ActiveProvider>,
    generation_state: Mutex<GenerationState>,
    pub(crate) observations: Arc<observation::GenerationObservations>,
    pub(crate) prompt_budget: Mutex<Option<crate::prompt::budget::PromptBudgetSpec>>,
    moments_preset_api_key: Mutex<Option<String>>,
    pub(crate) provider_tests:
        Mutex<std::collections::HashMap<String, tokio_util::sync::CancellationToken>>,
    pub(crate) model_tasks: Mutex<HashMap<String, CancellationToken>>,
    summary_model: Mutex<Option<context_summary::BoundSummaryModel>>,
    pub(crate) moments_model_credentials: Mutex<Option<MomentsModelCredentials>>,
    pub(crate) logs: Arc<LogStore>,
    tavern_epoch: Mutex<String>,
    tavern_sessions: Mutex<HashMap<String, tavern::TavernSessionControl>>,
    pub(crate) tavern_prompt_hooks: std::sync::Arc<tavern::TavernPromptHooks>,
}

struct GenerationState {
    sessions: HashMap<String, SessionControl>,
    active_conversation_id: Option<String>,
    tool_runtime_mutation_active: bool,
    provider_mutation_active: bool,
    system_mutation_active: bool,
    active_background_operations: usize,
    storage_degraded: Option<CoreError>,
}

fn terminal_persistence_degraded_error(error: &CoreError) -> CoreError {
    CoreError::storage_with_message(
        "Local storage could not finalize the previous generation. Restart Kevera after resolving the storage problem.",
        format!(
            "terminal generation persistence failed: {}",
            error.debug_context
        ),
    )
}

pub(crate) struct SystemMutationReservation<'a> {
    core: &'a CoreInner,
    storage: Option<StorageExclusiveGuard<'a>>,
}

pub(crate) struct ProviderMutationReservation<'a> {
    core: &'a CoreInner,
}

impl Drop for ProviderMutationReservation<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.core.generation_state.lock() {
            state.provider_mutation_active = false;
        }
    }
}

impl Drop for SystemMutationReservation<'_> {
    fn drop(&mut self) {
        self.storage.take();
        if let Ok(mut state) = self.core.generation_state.lock() {
            state.system_mutation_active = false;
        }
    }
}

impl<'a> SystemMutationReservation<'a> {
    fn storage(&self) -> Result<&StorageExclusiveGuard<'a>, CoreError> {
        self.storage
            .as_ref()
            .ok_or_else(|| CoreError::internal("system mutation storage gate was released"))
    }
}

pub(crate) struct BackgroundOperationReservation {
    core: Arc<CoreInner>,
}

impl Drop for BackgroundOperationReservation {
    fn drop(&mut self) {
        if let Ok(mut state) = self.core.generation_state.lock() {
            state.active_background_operations =
                state.active_background_operations.saturating_sub(1);
        }
    }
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

impl CoreInner {
    #[cfg(test)]
    pub fn new(storage: Storage) -> Result<Self, CoreError> {
        Self::new_with_debug_tools(storage, cfg!(test))
    }

    pub fn new_with_debug_tools(
        storage: Storage,
        enable_debug_tools: bool,
    ) -> Result<Self, CoreError> {
        let logging_settings = {
            let connection = storage.lock()?;
            crate::moments::storage::load_business_setting(&connection, BUSINESS_KEY_LOGGING)?
                .and_then(|raw| serde_json::from_str::<LoggingSettings>(&raw).ok())
                .unwrap_or_default()
        };
        let logs = Arc::new(LogStore::new(storage.root_dir(), logging_settings));
        let mcp_manager = McpManager::new();
        mcp_manager.sync_from_storage(&storage)?;
        let tool_runtime = if enable_debug_tools {
            ToolRuntime::with_echo()
        } else {
            ToolRuntime::empty()
        };
        let scene_state_tool = Arc::new(crate::scene_state::UpdateSceneStateTool::new());
        tool_runtime
            .register_fixed(Arc::clone(&scene_state_tool) as Arc<dyn crate::tool::Tool>)
            .map_err(|e| CoreError::internal(e.message))?;
        let executor = GenerationExecutor::new()?;
        logs.append_application_best_effort("info", "Rust Core", "Core opened");
        Ok(Self {
            storage: Arc::new(storage),
            executor,
            tool_runtime: Arc::new(tool_runtime),
            scene_state_tool,
            mcp_manager,
            provider: Mutex::new(ActiveProvider::unconfigured(Arc::clone(&logs))),
            observations: Arc::new(observation::GenerationObservations::default()),
            generation_state: Mutex::new(GenerationState {
                sessions: HashMap::new(),
                active_conversation_id: None,
                tool_runtime_mutation_active: false,
                provider_mutation_active: false,
                system_mutation_active: false,
                active_background_operations: 0,
                storage_degraded: None,
            }),
            prompt_budget: Mutex::new(None),
            moments_preset_api_key: Mutex::new(None),
            provider_tests: Mutex::new(Default::default()),
            model_tasks: Mutex::new(HashMap::new()),
            summary_model: Mutex::new(None),
            moments_model_credentials: Mutex::new(None),
            logs,
            tavern_epoch: Mutex::new(uuid::Uuid::new_v4().to_string()),
            tavern_sessions: Mutex::new(HashMap::new()),
            tavern_prompt_hooks: std::sync::Arc::new(tavern::TavernPromptHooks::default()),
        })
    }

    pub(crate) fn tavern_epoch(&self) -> Result<String, CoreError> {
        self.tavern_epoch
            .lock()
            .map(|epoch| epoch.clone())
            .map_err(|_| CoreError::internal("Tavern epoch lock poisoned"))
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
        let _reservation = self.reserve_provider_mutation()?;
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
        if state.active_conversation_id.is_some()
            || !state.sessions.is_empty()
            || state.active_background_operations > 0
        {
            return Err(CoreError::conversation_busy());
        }
        if state.tool_runtime_mutation_active {
            return Err(CoreError::runtime_busy(
                "MCP tools are currently being updated. Try again after the operation finishes.",
            ));
        }
        if state.provider_mutation_active || state.system_mutation_active {
            return Err(CoreError::runtime_busy(
                "Core configuration is currently being updated. Try again after the operation finishes.",
            ));
        }
        state.tool_runtime_mutation_active = true;
        Ok(ToolRuntimeMutationReservation {
            core: Arc::clone(self),
            active: true,
        })
    }

    pub(crate) fn reserve_system_mutation(
        &self,
    ) -> Result<SystemMutationReservation<'_>, CoreError> {
        let mut state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.active_conversation_id.is_some()
            || !state.sessions.is_empty()
            || state.tool_runtime_mutation_active
            || state.provider_mutation_active
            || state.system_mutation_active
            || state.active_background_operations > 0
        {
            return Err(CoreError::conversation_busy());
        }
        state.system_mutation_active = true;
        drop(state);

        match self.storage.reserve_exclusive() {
            Ok(storage) => Ok(SystemMutationReservation {
                core: self,
                storage: Some(storage),
            }),
            Err(error) => {
                if let Ok(mut state) = self.generation_state.lock() {
                    state.system_mutation_active = false;
                }
                Err(error)
            }
        }
    }

    pub(crate) fn reserve_provider_mutation(
        &self,
    ) -> Result<ProviderMutationReservation<'_>, CoreError> {
        let mut state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.active_conversation_id.is_some()
            || !state.sessions.is_empty()
            || state.active_background_operations > 0
        {
            return Err(CoreError::conversation_busy());
        }
        if state.tool_runtime_mutation_active {
            return Err(CoreError::runtime_busy(
                "MCP tools are currently being updated. Try again after the operation finishes.",
            ));
        }
        if state.provider_mutation_active || state.system_mutation_active {
            return Err(CoreError::runtime_busy(
                "Core configuration is currently being updated. Try again after the operation finishes.",
            ));
        }
        state.provider_mutation_active = true;
        Ok(ProviderMutationReservation { core: self })
    }

    pub(crate) fn reserve_background_operation(
        self: &Arc<Self>,
    ) -> Result<Option<BackgroundOperationReservation>, CoreError> {
        let mut state = self
            .generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock was poisoned"))?;
        if let Some(error) = &state.storage_degraded {
            return Err(error.clone());
        }
        if state.tool_runtime_mutation_active
            || state.provider_mutation_active
            || state.system_mutation_active
        {
            return Ok(None);
        }
        state.active_background_operations = state.active_background_operations.saturating_add(1);
        Ok(Some(BackgroundOperationReservation {
            core: Arc::clone(self),
        }))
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
        if state.provider_mutation_active || state.system_mutation_active {
            return Err(CoreError::runtime_busy(
                "Core configuration is currently being updated. Try again after the operation finishes.",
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

    pub(crate) async fn start_tavern_trigger(
        self: &Arc<Self>,
        conversation_id: String,
        epoch: String,
        sink: Arc<dyn EventSink>,
        hook_sink: Arc<dyn tavern::TavernGenerationSink>,
        plan: Option<crate::prompt::tavern_raw::HistoryPlan>,
        prepared: impl FnOnce(serde_json::Value),
    ) -> Result<String, CoreError> {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let reservation = loop {
            let reservation = match self.reserve_conversation(&conversation_id) {
                Ok(value) => value,
                Err(error)
                    if error.code == "conversation_busy"
                        && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                }
                Err(error) => return Err(error),
            };
            if epoch != self.tavern_epoch()? {
                return Err(CoreError::tavern_conflict(
                    "Assistant runtime epoch changed",
                ));
            }
            break reservation;
        };
        let mut configuration = self
            .storage
            .resolve_prompt_configuration(&conversation_id)?;
        let preparation = crate::prompt::tavern_raw::PreparationOptions::default();
        let macro_stamp = crate::prompt::tavern_raw::MacroStamp::from_plan(plan.as_ref(), || {
            self.fresh_macro_stamp()
        })?;
        let (history, variables) = self.prepare_tavern_history(
            &conversation_id,
            &epoch,
            &configuration,
            None,
            "",
            &preparation,
            plan.as_ref(),
            true,
            true,
            &macro_stamp,
        )?;
        prepared(serde_json::json!({"type":"history_prepared", "variables":variables}));
        history.ensure_valid()?;
        history.apply_preset_worldbook(&mut configuration)?;
        history.apply_expanded_fields(&mut configuration);
        self.expand_native_prompt_macros(
            &conversation_id,
            &mut configuration,
            true,
            &macro_stamp,
            &history.outlets,
            // The JS field pass above already evaluated the creator notes.
            false,
        )?;
        let (provider, summary) = self.snapshot_active_provider()?;
        let provider_name = summary.kind.as_str();
        let started = self
            .storage
            .start_triggered_generation(&conversation_id, provider_name)?;
        let prompt_hook = tavern::TavernPromptHook {
            hooks: Arc::clone(&self.tavern_prompt_hooks),
            sink: hook_sink,
        };
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            summary.model,
            sink,
            reservation,
            "trigger",
            None,
            Some((configuration, &preparation, &history)),
            Some(prompt_hook),
        )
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

        let mut imported = ImportedImages::new(self.storage.asset_store(), &image_paths)?;

        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
        let started = self.storage.start_generation(
            &conversation_id,
            &user_text,
            &imported.assets,
            provider_name,
        )?;
        imported.persisted();
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "send",
            None,
            None,
            None,
        )
    }

    pub fn edit_user_message(
        self: &Arc<Self>,
        conversation_id: String,
        user_message_id: String,
        new_text: String,
        retained_asset_ids: Vec<String>,
        new_image_paths: Vec<String>,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(&conversation_id)?;
        let mut imported = ImportedImages::new(self.storage.asset_store(), &new_image_paths)?;
        self.storage
            .edit_user_message_stage_a(EditUserMessageParams {
                conversation_id: &conversation_id,
                user_message_id: &user_message_id,
                new_text: &new_text,
                retained_asset_ids: &retained_asset_ids,
                new_assets: &imported.assets,
                regenerate: false,
                provider: "",
            })?;
        imported.persisted();
        Ok(())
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
        let mut imported = ImportedImages::new(self.storage.asset_store(), &new_image_paths)?;
        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
        let started = self
            .storage
            .edit_user_message_stage_a(EditUserMessageParams {
                conversation_id: &conversation_id,
                user_message_id: &user_message_id,
                new_text: &new_text,
                retained_asset_ids: &retained_asset_ids,
                new_assets: &imported.assets,
                regenerate: true,
                provider: provider_name,
            })?;
        imported.persisted();
        let started = started.ok_or_else(|| {
            CoreError::internal("edit_user_message_stage_a did not start generation")
        })?;
        self.launch_generation_session(
            conversation_id,
            started,
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "edit",
            None,
            None,
            None,
        )
    }

    pub fn edit_assistant_message(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        new_text: String,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(&conversation_id)?;
        self.storage
            .edit_assistant_message(&conversation_id, &assistant_message_id, &new_text)
    }

    pub fn regenerate_assistant(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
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
            "regenerate",
            None,
            None,
            None,
        )
    }

    pub fn retry_generation(
        self: &Arc<Self>,
        conversation_id: String,
        assistant_message_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, CoreError> {
        let reservation = self.reserve_conversation(&conversation_id)?;
        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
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
            "retry",
            None,
            None,
            None,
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
        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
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
            "continue",
            Some(CONTINUE_INSTRUCTION),
            None,
            None,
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
        let (provider, provider_summary) = self.snapshot_active_provider()?;
        let provider_name = provider_summary.kind.as_str();
        let started = self
            .storage
            .prepare_impersonate_stage_a(&conversation_id, provider_name)?;
        self.launch_generation_session(
            conversation_id,
            crate::storage::StartedGeneration {
                generation_id: started.generation_id,
                assistant_message_id: String::new(),
                user_message_id: None,
                preserved_prior_variant: false,
            },
            provider,
            provider_name,
            provider_summary.model,
            sink,
            reservation,
            "impersonate",
            Some(IMPERSONATE_INSTRUCTION),
            None,
            None,
        )
    }

    /// Phase 17 swipe browsing: switches the visible variant of a swipe group
    /// without touching any other message.
    pub fn select_variant(
        self: &Arc<Self>,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
        self.storage.select_variant(conversation_id, message_id)
    }

    pub fn delete_message_and_subsequent(
        self: &Arc<Self>,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
        self.storage
            .delete_message_and_subsequent(conversation_id, message_id)
    }

    pub fn truncate_conversation_after(
        self: &Arc<Self>,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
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
        operation: &str,
        control_instruction: Option<&str>,
        tavern_request: Option<(
            crate::prompt::PromptConfiguration,
            &crate::prompt::tavern_raw::PreparationOptions,
            &crate::prompt::tavern_raw::RawHistory,
        )>,
        prompt_hook: Option<tavern::TavernPromptHook>,
    ) -> Result<String, CoreError> {
        let generation_id = started.generation_id.clone();
        let assistant_message_id = started.assistant_message_id.clone();
        let user_message_id = started.user_message_id.clone();
        let prompt_generation_type =
            if operation == "regenerate" && !started.preserved_prior_variant {
                "retry"
            } else {
                operation
            };
        let cancellation = CancellationToken::new();
        self.generation_state
            .lock()
            .map_err(|_| CoreError::internal("generation state lock poisoned"))?
            .sessions
            .insert(
                generation_id.clone(),
                SessionControl {
                    conversation_id: conversation_id.clone(),
                    cancellation: cancellation.clone(),
                    abort: None,
                },
            );
        let sink = Arc::new(observation::ObservedSink::new(
            Arc::clone(&self.observations),
            sink,
            &generation_id,
            &conversation_id,
            &assistant_message_id,
            operation,
            Arc::clone(&self.logs),
        ));
        let prepared = (|| {
            let continuations = self
                .storage
                .load_provider_continuations(&conversation_id, provider_name)?;
            let mandatory_history_message_id = (control_instruction == Some(CONTINUE_INSTRUCTION))
                .then_some(assistant_message_id.as_str());
            let tool_definitions = self.chat_tool_definitions(&conversation_id)?;
            let prompt = self.assemble_prompt_with_summary(
                &conversation_id,
                "",
                user_message_id.as_deref(),
                mandatory_history_message_id,
                control_instruction,
                &tool_definitions,
                None,
                prompt_generation_type,
                tavern_request,
                prompt_hook.is_some(),
                true,
            )?;
            if operation == "trigger"
                && prompt_hook.is_none()
                && tavern::requires_macro_like(&prompt.messages)
            {
                return Err(CoreError::tavern_unsupported(
                    "Triggered prompt macro-like expansion requires the Web hook",
                ));
            }
            let scene_settings = self.storage.get_scene_state_settings()?;
            let (base_scene_state, parent_snapshot_id) =
                self.storage.get_base_scene_state_for_generation(
                    &conversation_id,
                    &generation_id,
                    &assistant_message_id,
                )?;
            let allowed_character_ids = self
                .storage
                .get_conversation(&conversation_id)?
                .and_then(|conv| conv.character_id)
                .into_iter()
                .collect();
            Ok::<_, CoreError>((
                continuations,
                prompt,
                scene_settings,
                base_scene_state,
                parent_snapshot_id,
                allowed_character_ids,
                tool_definitions,
                self.get_prompt_budget()?,
            ))
        })();
        let (
            continuations,
            prompt,
            scene_settings,
            base_scene_state,
            parent_snapshot_id,
            allowed_character_ids,
            tool_definitions,
            prompt_budget,
        ) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                let parts = [MessagePart::Error {
                    kind: format!("{:?}", error.kind).to_lowercase(),
                    message: error.code.clone(),
                }];
                if let Err(persistence_error) = self.storage.finish_generation(
                    &generation_id,
                    &assistant_message_id,
                    GenerationStatus::Failed,
                    &parts,
                    Some(&error),
                ) {
                    reservation.disarm();
                    if let Ok(mut state) = self.generation_state.lock() {
                        state.storage_degraded =
                            Some(terminal_persistence_degraded_error(&persistence_error));
                        state.sessions.remove(&generation_id);
                        state.active_conversation_id = None;
                        sink.fail_start(persistence_error.clone());
                    }
                    return Err(persistence_error);
                }
                sink.add(GenerationEvent::Started {
                    generation_id: generation_id.clone(),
                    assistant_message_id: assistant_message_id.clone(),
                });
                sink.add(GenerationEvent::Failed {
                    generation_id: generation_id.clone(),
                    assistant_message_id,
                    error,
                    terminal_persisted: true,
                });
                reservation.disarm();
                if let Ok(mut state) = self.generation_state.lock() {
                    state.sessions.remove(&generation_id);
                    state.active_conversation_id = None;
                    sink.finish();
                }
                return Ok(generation_id);
            }
        };
        let task_cancellation = cancellation.clone();
        let mut request = CanonicalGenerationRequest {
            sampling: prompt.sampling,
            messages: prompt.messages,
            continuations,
            tool_definitions,
            response_message_id: assistant_message_id.clone(),
            asset_resolver: Some(Arc::clone(&self.storage) as Arc<dyn AssetResolver>),
            cancellation: Some(task_cancellation.clone()),
        };
        let task_provider_model = provider_model.clone();
        let (start_sender, start_receiver) = tokio::sync::oneshot::channel();
        let storage = Arc::clone(&self.storage);
        let tool_runtime = Arc::clone(&self.tool_runtime);
        let scene_state_tool = Arc::clone(&self.scene_state_tool);
        let weak_inner = Arc::downgrade(self);
        let task_generation_id = generation_id.clone();
        let task_conversation_id = conversation_id.clone();
        let task_control_instruction = control_instruction.map(str::to_owned);
        let task_generation_type = prompt_generation_type.to_owned();
        let summary_needed = operation != "trigger"
            && prompt.inspection.iter().any(|e| {
                matches!(
                    e.source,
                    crate::prompt::PromptSource::HistoryTruncation { .. }
                )
            });
        let task = self.executor.handle().spawn(
            async move {
                if start_receiver.await.is_err() {
                    return;
                }
                if summary_needed && let Some(inner) = weak_inner.upgrade() {
                    let mandatory_id = (task_control_instruction.as_deref()
                        == Some(CONTINUE_INSTRUCTION))
                    .then_some(assistant_message_id.as_str());
                    match inner
                        .prepare_context_summary(
                            &task_conversation_id,
                            user_message_id.as_deref(),
                            mandatory_id,
                            task_control_instruction.as_deref(),
                            &request.tool_definitions,
                            &task_cancellation,
                            &task_generation_type,
                        )
                        .await
                    {
                        Ok(Some(prompt)) => request.messages = prompt.messages,
                        Ok(None) => {}
                        Err(error) if !task_cancellation.is_cancelled() => {
                            sink.add(GenerationEvent::ContextSummaryFailed {
                                generation_id: task_generation_id.clone(),
                                error: CoreError::context_summary_failed(&error),
                            });
                        }
                        Err(_) => {}
                    }
                }
                let exit = run_session(
                    storage,
                    request,
                    provider,
                    tool_runtime,
                    SessionContext {
                        generation_id: task_generation_id.clone(),
                        conversation_id: task_conversation_id.clone(),
                        assistant_message_id,
                        provider_name: provider_name.to_owned(),
                        provider_model: task_provider_model,
                        base_scene_state,
                        parent_snapshot_id,
                        allowed_character_ids,
                        scene_state_tool: if scene_settings.enabled
                            && scene_settings.allow_model_updates
                        {
                            Some(scene_state_tool)
                        } else {
                            None
                        },
                        scene_state_enabled: scene_settings.enabled,
                        prompt_budget,
                        prompt_hook,
                    },
                    task_cancellation,
                    Arc::clone(&sink) as Arc<dyn EventSink>,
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
                        state.storage_degraded = Some(terminal_persistence_degraded_error(&error));
                    }
                    sink.finish();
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
                    abort: Some(task.abort_handle()),
                },
            );
        reservation.disarm();
        let _ = start_sender.send(());
        Ok(generation_id)
    }

    fn chat_tool_definitions(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<crate::tool::ToolDefinition>, CoreError> {
        let scene_settings = self.storage.get_scene_state_settings()?;
        let mut scene_characters = Vec::new();
        if let Some(conv) = self.storage.get_conversation(conversation_id)?
            && let Some(character_id) = conv.character_id
        {
            let character_name = self
                .storage
                .get_character(&character_id)?
                .map(|character| character.name)
                .unwrap_or_else(|| character_id.clone());
            scene_characters.push((character_id, character_name));
        }
        let mut tool_definitions = self.tool_runtime.definitions();
        let task_settings = model_tasks::load(
            &*self.storage.lock()?,
            crate::api::model_tasks::ModelTask::SceneState,
        )?;
        if !scene_settings.enabled
            || !scene_settings.allow_model_updates
            || task_settings.model_id.is_some()
        {
            tool_definitions.retain(|t| t.name != "update_scene_state");
        } else if let Some(definition) = tool_definitions
            .iter_mut()
            .find(|definition| definition.name == "update_scene_state")
        {
            *definition = self
                .scene_state_tool
                .definition_for_characters(&scene_characters);
            definition.description =
                format!("{}\n{}", task_settings.prompt, definition.description);
        }
        Ok(tool_definitions)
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
        let tools = self.chat_tool_definitions(conversation_id)?;
        self.assemble_prompt_with_mandatory_history(
            conversation_id,
            current_user_input,
            current_user_message_id,
            None,
            None,
            &tools,
            "normal",
        )
    }

    // Keep the generation type explicit across budget/summary retries without a second request model.
    #[allow(clippy::too_many_arguments)]
    fn assemble_prompt_with_mandatory_history(
        &self,
        conversation_id: &str,
        current_user_input: &str,
        current_user_message_id: Option<&str>,
        mandatory_history_message_id: Option<&str>,
        control_instruction: Option<&str>,
        tools: &[crate::tool::ToolDefinition],
        generation_type: &str,
    ) -> Result<PromptAssembly, CoreError> {
        self.assemble_prompt_with_summary(
            conversation_id,
            current_user_input,
            current_user_message_id,
            mandatory_history_message_id,
            control_instruction,
            tools,
            None,
            generation_type,
            None,
            false,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble_prompt_with_summary(
        &self,
        conversation_id: &str,
        current_user_input: &str,
        current_user_message_id: Option<&str>,
        mandatory_history_message_id: Option<&str>,
        control_instruction: Option<&str>,
        tools: &[crate::tool::ToolDefinition],
        summary_override: Option<&crate::storage::context_summary::ContextSummary>,
        generation_type: &str,
        tavern_request: Option<(
            crate::prompt::PromptConfiguration,
            &crate::prompt::tavern_raw::PreparationOptions,
            &crate::prompt::tavern_raw::RawHistory,
        )>,
        allow_history_macro_like: bool,
        commit_tavern_effects: bool,
    ) -> Result<PromptAssembly, CoreError> {
        let (mut configuration, preparation, prepared_history) = match tavern_request {
            Some((configuration, preparation, history)) => {
                (configuration, Some(preparation), Some(history))
            }
            None => {
                let mut configuration =
                    self.storage.resolve_prompt_configuration(conversation_id)?;
                // One stamp for both passes, so a card description and a preset
                // module render the same clock and the same seeded draw.
                let macro_stamp = self.fresh_macro_stamp()?;
                // Native chat has no Web prompt hook, so Core evaluates the shared
                // worldbook scan itself. Prompt inspection passes `false` and must
                // not write the scan's entry macro effects.
                let outlets = self.apply_native_worldbook(
                    conversation_id,
                    &mut configuration,
                    current_user_input,
                    commit_tavern_effects,
                    &macro_stamp,
                )?;
                // Preset fields reach the provider as assembled text, so the
                // classic macro pass runs here too: without it the request would
                // carry template text such as a literal `{{getvar::x}}`.
                self.expand_native_prompt_macros(
                    conversation_id,
                    &mut configuration,
                    commit_tavern_effects,
                    &macro_stamp,
                    &outlets,
                    // The scan turned the JS card-field pass off for this path, so
                    // the unrendered card fields are evaluated here instead.
                    true,
                )?;
                (configuration, None, None)
            }
        };
        let replaces_history = preparation.is_some_and(|options| options.replaces_history());
        configuration.generation_type = match generation_type {
            "retry" | "send" | "edit" | "trigger" => "normal",
            "regenerate" => "swipe",
            other => other,
        }
        .to_owned();
        let global = model_tasks::load(
            &*self.storage.lock()?,
            crate::api::model_tasks::ModelTask::Chat,
        )?
        .prompt;
        if configuration.interop.is_none()
            && configuration.system_prompt == crate::prompt::DEFAULT_SYSTEM_PROMPT
        {
            configuration.system_prompt = global;
        } else if configuration.interop.is_none()
            && global != crate::prompt::DEFAULT_SYSTEM_PROMPT
            && configuration.system_prompt != global
        {
            configuration.system_prompt = format!("{global}\n\n{}", configuration.system_prompt);
        }
        let scene_settings = self.storage.get_scene_state_settings()?;
        if scene_settings.enabled
            && scene_settings.inject_into_prompt
            && !replaces_history
            && let Some(snapshot) = self.storage.get_active_scene_snapshot(conversation_id)?
        {
            let mut character_names = std::collections::HashMap::new();
            if let Some(ref char_prompt) = configuration.character
                && let Some(conv) = self.storage.get_conversation(conversation_id)?
                && let Some(cid) = conv.character_id
            {
                character_names.insert(cid, char_prompt.name.clone());
            }
            let projected_text =
                crate::scene_state::project_to_prompt(&snapshot.state, &character_names);
            if !projected_text.is_empty() {
                configuration.scene_state = Some(projected_text);
                configuration.scene_state_snapshot_id = Some(snapshot.id);
                configuration.scene_state_anchor_id = snapshot.anchor_message_id;
            }
        }
        // Helper history limits refer to canonical messages. A saved native-chat
        // summary must not replace that public API input, including the "all" case.
        let summary_enabled = preparation.is_none()
            && generation_type != "trigger"
            && self.storage.context_summary_enabled()?;
        let (messages, stored_summary) = if summary_enabled {
            match self.storage.summary_transcript(conversation_id) {
                Ok(transcript) => transcript,
                // Metadata errors must not break the original chat path. If the
                // budget needs compaction, preparation reports the error explicitly.
                Err(_) => (self.storage.load_messages(conversation_id)?, None),
            }
        } else {
            (self.storage.load_messages(conversation_id)?, None)
        };
        let summary_projection = if summary_enabled
            && let Some(summary) = summary_override.or(stored_summary.as_ref())
            && summary.validates(&messages)?
            && summary.covered_message_count
                <= context_summary::coverage_end(
                    &messages,
                    current_user_message_id,
                    mandatory_history_message_id,
                ) {
            Some((
                summary,
                ContextProjection::project(
                    messages[summary.covered_message_count..].to_vec(),
                    None,
                )?,
            ))
        } else {
            None
        };
        let mut projected = if generation_type == "trigger" {
            ContextProjection::project_tavern(messages)?
        } else {
            ContextProjection::project(messages, None)?
        };
        if let Some(history) = prepared_history {
            projected.messages = history.preset_messages()?;
        }
        if let Some(preparation) = preparation {
            projected.messages = preparation.preset_history(
                projected.messages,
                &configuration,
                allow_history_macro_like,
            )?;
        }
        if mandatory_history_message_id.is_some_and(|target_id| {
            !projected
                .messages
                .iter()
                .any(|message| message.source_message_id.as_deref() == Some(target_id))
        }) {
            return Err(CoreError::internal(
                "mandatory continuation message was absent from projected context",
            ));
        }
        let trigger_text = crate::prompt::trigger_text(&projected, current_user_input);
        let tool_tokens = crate::prompt::estimator::estimate_tool_definitions_tokens(tools);
        let budget = self.get_prompt_budget()?.map(|mut spec| {
            if let Some(runtime) = configuration.interop.as_ref().filter(|r| r.apply_sampling) {
                spec.response_reserve_tokens = spec
                    .response_reserve_tokens
                    .max(runtime.settings["openai_max_tokens"].as_u64().unwrap_or(0));
            }
            spec
        });
        if let Some((summary, live)) = summary_projection {
            configuration.context_summary = Some(summary.clone());
            let candidate = PromptAssembler::assemble(
                &configuration,
                live,
                current_user_input,
                Some(&trigger_text),
                control_instruction,
            )?;
            let tokens = candidate
                .messages
                .iter()
                .map(crate::prompt::estimator::estimate_canonical_message_tokens)
                .sum::<u64>()
                .saturating_add(tool_tokens);
            if budget.is_none_or(|spec| {
                tokens.saturating_add(spec.response_reserve_tokens) <= spec.context_window_tokens
            }) {
                return Ok(candidate);
            }
            // A summary is used only with the entire uncovered suffix. Otherwise
            // compaction gets a chance before falling back to the original budget policy.
            configuration.context_summary = None;
        }

        match budget {
            None => Ok(PromptAssembler::assemble(
                &configuration,
                projected,
                current_user_input,
                Some(&trigger_text),
                control_instruction,
            )?),
            Some(spec) => {
                let (mandatory_tokens, history_messages, current_turn_msg) =
                    calculate_mandatory_and_split_history(
                        &configuration,
                        projected.messages,
                        current_user_input,
                        current_user_message_id,
                        mandatory_history_message_id,
                        &trigger_text,
                        control_instruction,
                    )?;
                let total_needed = spec
                    .response_reserve_tokens
                    .saturating_add(mandatory_tokens)
                    .saturating_add(tool_tokens);
                if spec.context_window_tokens < total_needed {
                    return Err(CoreError::prompt_budget_exceeded(format!(
                        "Context window {} < mandatory {} + tools {} + reserve {}",
                        spec.context_window_tokens,
                        mandatory_tokens,
                        tool_tokens,
                        spec.response_reserve_tokens
                    )));
                }
                let remaining = spec.context_window_tokens - total_needed;
                let budgeted = crate::prompt::budget::select_history_within_budget(
                    &history_messages,
                    remaining,
                );
                let crate::prompt::budget::BudgetedHistory {
                    mut kept,
                    mut dropped_message_count,
                    mut dropped_estimated_tokens,
                } = budgeted;
                let mut assembly = loop {
                    let mut final_messages = kept.clone();
                    if let Some(current_msg) = &current_turn_msg {
                        final_messages.push(current_msg.clone());
                    }
                    let candidate = PromptAssembler::assemble(
                        &configuration,
                        crate::context_projection::ProjectedConversation {
                            messages: final_messages,
                        },
                        current_user_input,
                        Some(&trigger_text),
                        control_instruction,
                    )?;
                    let candidate_tokens = candidate
                        .messages
                        .iter()
                        .map(crate::prompt::estimator::estimate_canonical_message_tokens)
                        .sum::<u64>()
                        .saturating_add(tool_tokens);
                    if candidate_tokens.saturating_add(spec.response_reserve_tokens)
                        <= spec.context_window_tokens
                    {
                        break candidate;
                    }
                    if kept.is_empty() {
                        return Err(CoreError::prompt_budget_exceeded(format!(
                            "Assembled prompt {candidate_tokens} + reserve {} exceeds context window {}",
                            spec.response_reserve_tokens, spec.context_window_tokens
                        )));
                    }
                    let removed = kept.remove(0);
                    dropped_message_count += 1;
                    dropped_estimated_tokens = dropped_estimated_tokens.saturating_add(
                        crate::prompt::estimator::estimate_canonical_message_tokens(&removed),
                    );
                };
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
                        content: String::new(),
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
                    if summary_enabled {
                        assembly.inspection.insert(
                            insert_at,
                            PromptInspectionEntry {
                                role: crate::provider::CanonicalMessageRole::System,
                                source: crate::prompt::PromptSource::ContextSummaryPending,
                                content: String::new(),
                            },
                        );
                    }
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
    mandatory_history_message_id: Option<&str>,
    trigger_text: &str,
    control_instruction: Option<&str>,
) -> Result<
    (
        u64,
        Vec<crate::provider::CanonicalMessage>,
        Option<crate::provider::CanonicalMessage>,
    ),
    CoreError,
> {
    let (history, current_msg) = if let Some(target_id) = mandatory_history_message_id {
        let mut history = messages;
        let current_msg = history
            .iter()
            .position(|message| message.source_message_id.as_deref() == Some(target_id))
            .map(|position| history.remove(position));
        (history, current_msg)
    } else if !current_user_input.trim().is_empty() {
        (messages, None)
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
        (history, current_msg)
    };

    // Assemble the exact mandatory prompt instead of maintaining a second,
    // approximate copy of layout, trigger, label, and placement semantics.
    let mandatory_projection = crate::context_projection::ProjectedConversation {
        messages: current_msg.iter().cloned().collect(),
    };
    let mandatory_assembly = PromptAssembler::assemble(
        configuration,
        mandatory_projection,
        current_user_input,
        Some(trigger_text),
        control_instruction,
    )?;
    let mandatory = mandatory_assembly
        .messages
        .iter()
        .map(crate::prompt::estimator::estimate_canonical_message_tokens)
        .sum();

    Ok((mandatory, history, current_msg))
}

impl CoreInner {
    pub fn update_conversation_profile(
        self: &Arc<Self>,
        conversation_id: &str,
        character_id: Option<&str>,
        persona_id: Option<&str>,
        prompt_preset_id: &str,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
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
        self: &Arc<Self>,
        conversation_id: &str,
        archived: bool,
    ) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
        self.storage
            .set_conversation_archived(conversation_id, archived)
    }

    pub fn list_conversation_summaries(
        &self,
        archived: bool,
    ) -> Result<Vec<ConversationSummary>, CoreError> {
        self.storage.list_conversation_summaries(archived)
    }

    pub fn delete_conversation(self: &Arc<Self>, conversation_id: &str) -> Result<(), CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
        self.ensure_no_tavern_generation(conversation_id)?;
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

    pub(crate) async fn connect_enabled_mcp_servers(self: &Arc<Self>) {
        let servers = self.list_mcp_servers().await;
        futures_util::future::join_all(servers.into_iter().filter(|server| server.enabled).map(
            |server| async move {
                if let Err(error) = self.connect_mcp_server(&server.server_id).await {
                    self.logs.append_application_best_effort(
                        "warn",
                        "MCP",
                        &format!("Startup connection failed: {}", error.code),
                    );
                }
            },
        ))
        .await;
    }

    pub(crate) async fn connect_mcp_server(
        self: &Arc<Self>,
        id: &str,
    ) -> Result<McpServerStatus, CoreError> {
        // Adding a connection can coexist with generation, but restore and
        // destructive MCP edits must not race its network work.
        let _reservation = self.reserve_background_operation()?.ok_or_else(|| {
            CoreError::runtime_busy("Core configuration is currently being updated.")
        })?;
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

    pub fn inspect_mutation_impact(
        &self,
        conversation_id: &str,
        from_message_id: Option<&str>,
    ) -> Result<crate::storage::MutationImpact, CoreError> {
        self.storage
            .inspect_mutation_impact(conversation_id, from_message_id)
    }

    pub fn prepare_conversation_export(
        self: &Arc<Self>,
        conversation_id: &str,
        format: crate::export::ExportFormat,
    ) -> Result<crate::export::PreparedExport, CoreError> {
        let _reservation = self.reserve_conversation(conversation_id)?;
        let export = self
            .storage
            .get_conversation_export_projection(conversation_id)?;
        crate::export::prepare_export_file(self.storage.root_dir(), &export, format)
    }

    pub fn prepare_full_backup(&self) -> Result<crate::backup::PreparedBackup, CoreError> {
        self.prepare_full_backup_with_api_keys(None)
    }

    pub fn prepare_full_backup_with_api_keys(
        &self,
        api_keys_json: Option<&str>,
    ) -> Result<crate::backup::PreparedBackup, CoreError> {
        let reservation = self.reserve_system_mutation()?;

        let created_at_ms = crate::storage::now_ms()?;
        let tmp_dir = self.storage.root_dir().join("tmp").join("backups");
        std::fs::create_dir_all(&tmp_dir)?;

        let backup_id = uuid::Uuid::new_v4().to_string();
        let snapshot_db_path = tmp_dir.join(format!("{backup_id}_snapshot.sqlite"));
        let zip_filename = format!("Kevera-{created_at_ms}.kevera-backup");
        let dest_zip_path = tmp_dir.join(format!("{backup_id}_{zip_filename}"));

        self.storage
            .create_database_snapshot_exclusive(reservation.storage()?, &snapshot_db_path)?;
        let assets = self
            .storage
            .list_all_canonical_assets_exclusive(reservation.storage()?)?;

        let manifest_res = crate::backup::create_backup_archive(
            &snapshot_db_path,
            &assets,
            self.storage.root_dir(),
            &dest_zip_path,
            created_at_ms,
            1,
            api_keys_json,
        );

        let _ = std::fs::remove_file(&snapshot_db_path);

        if let Err(error) = manifest_res {
            let _ = std::fs::remove_file(&dest_zip_path);
            return Err(error);
        }

        Ok(crate::backup::PreparedBackup {
            local_path: dest_zip_path.to_string_lossy().to_string(),
            suggested_filename: zip_filename,
            mime_type: "application/octet-stream".to_owned(),
        })
    }

    pub fn apply_restore(&self, backup_archive_path: &str) -> Result<(), CoreError> {
        let restored = self.restore_backup(backup_archive_path)?;
        restored.reinitialize_error.map_or(Ok(()), Err)
    }

    pub fn restore_backup(
        &self,
        backup_archive_path: &str,
    ) -> Result<crate::backup::RestoredBackup, CoreError> {
        let reservation = self.reserve_system_mutation()?;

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

        let api_keys_json = manifest
            .api_keys
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| CoreError::invalid_input("Invalid backup API key records"))?;
        let staged_db_path = staging_dir.join(&manifest.database.path);
        crate::backup::validate_staged_database(&staged_db_path, &manifest.assets)?;

        let staged = rusqlite::Connection::open(&staged_db_path)?;
        let logging_settings = crate::backup::load_staged_logging_settings(&staged)?;
        let mcp_rows = crate::storage::mcp_servers::list_mcp_servers(&staged)?;
        drop(staged);

        // Invalidate credentials before any restored configuration becomes live,
        // including when a later restore finalization step fails.
        self.reset_provider_after_restore()?;
        self.mcp_manager
            .sync_from_rows_and_runtime(Vec::new(), &self.tool_runtime)?;
        *self
            .summary_model
            .lock()
            .map_err(|_| CoreError::internal("Summary model lock poisoned."))? = None;
        self.set_moments_preset_api_key(None);
        // Reject projections from the pre-restore database even if its revision
        // happens to match the restored backup. The system reservation excludes writers.
        *self
            .tavern_epoch
            .lock()
            .map_err(|_| CoreError::internal("Tavern epoch lock poisoned"))? =
            uuid::Uuid::new_v4().to_string();
        *self
            .moments_model_credentials
            .lock()
            .map_err(|_| CoreError::internal("Moments credential lock poisoned."))? = None;
        self.storage
            .apply_restore_exclusive(reservation.storage()?, &staging_dir, &manifest)?;
        self.observations.clear();
        let maintenance = (|| {
            self.logs.apply_settings(logging_settings)?;
            self.mcp_manager
                .sync_from_rows_and_runtime(mcp_rows, &self.tool_runtime)
        })();
        if let Err(error) = maintenance {
            let error = CoreError::restore_committed(&error);
            self.generation_state
                .lock()
                .map_err(|_| CoreError::internal("generation state lock poisoned"))?
                .storage_degraded = Some(error.clone());
            return Ok(crate::backup::RestoredBackup {
                api_keys_json,
                reinitialize_error: Some(error),
            });
        }

        Ok(crate::backup::RestoredBackup {
            api_keys_json,
            reinitialize_error: None,
        })
    }

    pub fn cleanup_prepared_file(&self, local_path: &str) -> Result<(), CoreError> {
        let path = std::path::Path::new(local_path);
        let root = self.storage.root_dir().join("tmp");
        let Ok(canonical_root) = std::fs::canonicalize(root) else {
            return Ok(());
        };
        let Ok(canonical_path) = std::fs::canonicalize(path) else {
            return Ok(());
        };
        if canonical_path.starts_with(canonical_root) && canonical_path.is_file() {
            let _ = std::fs::remove_file(canonical_path);
        }
        Ok(())
    }
}

fn core_tool_error(error: ToolError) -> CoreError {
    CoreError::tool(error.message, error.debug_context)
}

struct GenerationExecutor {
    handle: tokio::runtime::Handle,
    owned_runtime: Option<tokio::runtime::Runtime>,
}

impl GenerationExecutor {
    fn new() -> Result<Self, CoreError> {
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => Ok(Self {
                handle,
                owned_runtime: None,
            }),
            Err(_) => {
                let runtime = tokio::runtime::Runtime::new().map_err(|error| {
                    CoreError::internal(format!("could not start async runtime: {error}"))
                })?;
                Ok(Self {
                    handle: runtime.handle().clone(),
                    owned_runtime: Some(runtime),
                })
            }
        }
    }

    fn handle(&self) -> &tokio::runtime::Handle {
        &self.handle
    }
}

impl Drop for GenerationExecutor {
    fn drop(&mut self) {
        // The final Core reference can be released by one of its own tasks.
        // Tokio cannot wait for runtime shutdown from an async context.
        if tokio::runtime::Handle::try_current().is_ok()
            && let Some(runtime) = self.owned_runtime.take()
        {
            runtime.shutdown_background();
        }
    }
}

impl Drop for CoreInner {
    fn drop(&mut self) {
        if let Ok(state) = self.generation_state.get_mut() {
            for control in state.sessions.values() {
                control.cancellation.cancel();
                if let Some(abort) = &control.abort {
                    abort.abort();
                }
            }
            state.sessions.clear();
            state.active_conversation_id = None;
            state.tool_runtime_mutation_active = false;
            state.provider_mutation_active = false;
            state.system_mutation_active = false;
            state.active_background_operations = 0;
            state.storage_degraded = None;
        }
    }
}
#[cfg(test)]
mod tests;
