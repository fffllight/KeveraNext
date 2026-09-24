//! Assistant generations use the canonical provider pipeline but never send a chat turn.
use std::sync::Arc;

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{BackgroundOperationReservation, CoreInner, terminal_persistence_degraded_error};
use crate::{
    domain::GenerationStatus,
    error::CoreError,
    provider::{CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart, ProviderEvent},
};

mod output_hook;
mod prompt_hook;

pub(crate) use prompt_hook::{PromptSettings, TavernPromptHook, TavernPromptHooks};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernGenerateOptions {
    pub generation_id: String,
    pub run_id: String,
    #[serde(default)]
    pub user_input: String,
    pub ordered_prompts: Option<Vec<crate::prompt::tavern_raw::RawPrompt>>,
    #[serde(default)]
    pub input_prepared: bool,
    #[serde(default)]
    pub preparation: crate::prompt::tavern_raw::PreparationOptions,
    #[serde(default)]
    pub prompt_hook: bool,
    #[serde(default)]
    pub output_hook: bool,
    pub history_plan: Option<crate::prompt::tavern_raw::HistoryPlan>,
}

pub(crate) trait TavernGenerationSink: Send + Sync {
    fn add(&self, event: Value);
}

pub(super) struct TavernSessionControl {
    conversation_id: String,
    run_id: String,
    cancellation: CancellationToken,
    pending_output: Option<output_hook::PendingOutput>,
    output_failure: Option<CoreError>,
}

struct TavernGenerationSession {
    core: Arc<CoreInner>,
    external_id: String,
    stored_id: Option<String>,
    terminal: bool,
    _lease: BackgroundOperationReservation,
}

impl TavernGenerationSession {
    fn finish(
        &mut self,
        status: GenerationStatus,
        error: Option<&CoreError>,
    ) -> Result<(), CoreError> {
        if let Some(id) = &self.stored_id
            && let Err(error) = self
                .core
                .storage
                .finish_generation(id, "", status, &[], error)
        {
            if let Ok(mut state) = self.core.generation_state.lock() {
                state.storage_degraded = Some(terminal_persistence_degraded_error(&error));
            }
            self.terminal = true;
            return Err(error);
        }
        self.terminal = true;
        Ok(())
    }
}

impl Drop for TavernGenerationSession {
    fn drop(&mut self) {
        if !self.terminal {
            // A dropped bridge future must not leave a live persisted generation.
            let _ = self.finish(GenerationStatus::Cancelled, None);
        }
        if let Ok(mut sessions) = self.core.tavern_sessions.lock() {
            sessions.remove(&self.external_id);
        }
    }
}

/// A configuration field that native assembly renders or eagerly evaluates for
/// macro effects. The scan's own card-field pass is turned off on this path.
#[derive(Clone, Copy)]
enum NativeMacroField {
    SystemPrompt,
    Scenario,
    CharacterDefinition,
    Persona,
    Module(usize),
    Example(usize),
    CardDescription,
    CardPersonality,
    CardScenario,
    CardExamples,
    CardSystemPrompt,
    CardInstructions,
    /// ST's eager card pass evaluates these fields even though the request does
    /// not render them.
    CardCreatorNotes,
    CardFirstGreeting,
    CardAlternateGreeting,
}

/// The card fields win over the character record when a card is present, exactly
/// like the assembler reads them, so no text is expanded twice.
fn native_macro_fields(
    configuration: &crate::prompt::PromptConfiguration,
) -> Vec<(NativeMacroField, String)> {
    let mut fields = vec![
        (
            NativeMacroField::SystemPrompt,
            configuration.system_prompt.clone(),
        ),
        (NativeMacroField::Scenario, configuration.scenario.clone()),
    ];
    if let Some(character) = &configuration.character
        && configuration.card.is_none()
    {
        fields.push((
            NativeMacroField::CharacterDefinition,
            character.definition.clone(),
        ));
    }
    if let Some(persona) = &configuration.persona {
        fields.push((NativeMacroField::Persona, persona.content.clone()));
    }
    if let Some(card) = &configuration.card {
        for (field, text) in [
            (NativeMacroField::CardDescription, &card.description),
            (NativeMacroField::CardPersonality, &card.personality),
            (NativeMacroField::CardScenario, &card.scenario),
            (NativeMacroField::CardExamples, &card.mes_example),
            (NativeMacroField::CardSystemPrompt, &card.system_prompt),
            (
                NativeMacroField::CardInstructions,
                &card.post_history_instructions,
            ),
        ] {
            fields.push((field, text.clone()));
        }
    }
    for (index, module) in configuration.custom_modules.iter().enumerate() {
        if module.enabled {
            fields.push((NativeMacroField::Module(index), module.content.clone()));
        }
    }
    for (index, turn) in configuration.example_dialogue.iter().enumerate() {
        fields.push((NativeMacroField::Example(index), turn.content.clone()));
    }
    fields
}

fn apply_native_macro_fields(
    configuration: &mut crate::prompt::PromptConfiguration,
    pending: Vec<(NativeMacroField, String)>,
    texts: Vec<String>,
) {
    for ((field, _), text) in pending.into_iter().zip(texts) {
        match field {
            NativeMacroField::SystemPrompt => configuration.system_prompt = text,
            NativeMacroField::Scenario => configuration.scenario = text,
            NativeMacroField::CharacterDefinition => {
                if let Some(character) = configuration.character.as_mut() {
                    character.definition = text;
                }
            }
            NativeMacroField::Persona => {
                if let Some(persona) = configuration.persona.as_mut() {
                    persona.content = text;
                }
            }
            NativeMacroField::Module(index) => {
                if let Some(module) = configuration.custom_modules.get_mut(index) {
                    module.content = text;
                }
            }
            NativeMacroField::Example(index) => {
                if let Some(turn) = configuration.example_dialogue.get_mut(index) {
                    turn.content = text;
                }
            }
            NativeMacroField::CardDescription
            | NativeMacroField::CardPersonality
            | NativeMacroField::CardScenario
            | NativeMacroField::CardExamples
            | NativeMacroField::CardSystemPrompt
            | NativeMacroField::CardInstructions => {
                if let Some(card) = configuration.card.as_mut() {
                    match field {
                        NativeMacroField::CardDescription => card.description = text,
                        NativeMacroField::CardPersonality => card.personality = text,
                        NativeMacroField::CardScenario => card.scenario = text,
                        NativeMacroField::CardExamples => card.mes_example = text,
                        NativeMacroField::CardSystemPrompt => card.system_prompt = text,
                        _ => card.post_history_instructions = text,
                    }
                }
            }
            // Effects only: these card fields are not rendered into the request.
            NativeMacroField::CardCreatorNotes
            | NativeMacroField::CardFirstGreeting
            | NativeMacroField::CardAlternateGreeting => {}
        }
    }
}

impl CoreInner {
    pub(crate) fn load_tavern_macro_snapshot(
        &self,
        conversation_id: &str,
        epoch: &str,
    ) -> Result<Value, CoreError> {
        let mut snapshot = self.storage.load_tavern_snapshot(conversation_id, epoch)?;
        snapshot["host_budget"] = match self.get_prompt_budget()? {
            Some(spec) => json!({
                "max_prompt": spec
                    .context_window_tokens
                    .saturating_sub(spec.response_reserve_tokens),
                "max_context": spec.context_window_tokens,
                "max_response": spec.response_reserve_tokens,
            }),
            None => Value::Null,
        };
        Ok(snapshot)
    }

    /// Native chat has no Web hook, so Core evaluates the same shared scan the
    /// helper raw path uses and hands its `before`/`after`/depth blocks to the
    /// existing assembly path: bound worldbook entries and the card's extension
    /// depth note both arrive that way. Entry macro effects commit under the usual
    /// scope version check; a rejected scan leaves the chat untouched.
    /// `commit_effects` is false for prompt inspection, which must not write.
    pub(super) fn apply_native_worldbook(
        &self,
        conversation_id: &str,
        configuration: &mut crate::prompt::PromptConfiguration,
        current_user_input: &str,
        commit_effects: bool,
        macro_stamp: &crate::prompt::tavern_raw::MacroStamp,
    ) -> Result<serde_json::Map<String, Value>, CoreError> {
        // A card depth note is injected by the same scan, but it needs no
        // context budget, so it alone never demands a model context window.
        let scan_worldbook = self
            .storage
            .tavern_worldbook_scan_required(conversation_id)?;
        if !scan_worldbook && !self.storage.has_tavern_depth_note(conversation_id)? {
            return Ok(serde_json::Map::new());
        }
        // Activated entries are measured against the model's context window, the
        // same input ST takes from its context-size setting. Without one there is
        // no honest budget, so say which setting is missing instead of reporting a
        // generic unsupported dependency.
        if scan_worldbook && self.get_prompt_budget()?.is_none() {
            return Err(CoreError::worldbook_context_unknown(
                "Worldbook activation requires the model's context window",
            ));
        }
        // The user turn is already persisted when a native send assembles, so an
        // empty current input scans the projected history the way trigger
        // matching does instead of pretending there is no input at all.
        let input = if current_user_input.trim().is_empty() {
            crate::prompt::trigger_text(
                &crate::context_projection::ContextProjection::project_tavern(
                    self.storage.load_messages(conversation_id)?,
                )?,
                "",
            )
        } else {
            current_user_input.to_owned()
        };
        let epoch = self.tavern_epoch()?;
        let preparation = crate::prompt::tavern_raw::PreparationOptions::default();
        let (history, _) = self.prepare_tavern_history(
            conversation_id,
            &epoch,
            configuration,
            None,
            &input,
            &preparation,
            None,
            commit_effects,
            // Core's assembly renders the card fields itself right after this.
            false,
            macro_stamp,
        )?;
        history.ensure_valid()?;
        history.apply_preset_worldbook(configuration)?;
        Ok(history.outlets)
    }

    /// Classic macros over the fields native assembly renders. Without this the
    /// provider receives template text such as a literal `{{getvar::x}}`, and the
    /// variable the preset expects never applies. Only fields that contain `{{`
    /// are evaluated, so the common path stays free of a JS evaluation.
    /// `commit_effects` is false for prompt inspection, which must not write, and
    /// a failed evaluation submits nothing.
    pub(super) fn expand_native_prompt_macros(
        &self,
        conversation_id: &str,
        configuration: &mut crate::prompt::PromptConfiguration,
        commit_effects: bool,
        macro_stamp: &crate::prompt::tavern_raw::MacroStamp,
        outlets: &serde_json::Map<String, Value>,
        // The helper `generate` and `/trigger` paths run the JS card-field pass.
        // Native assembly turns that pass off because it renders the card fields
        // itself, so it asks for unrendered card effects here exactly once.
        eager_card_fields: bool,
    ) -> Result<(), CoreError> {
        let mut fields = native_macro_fields(configuration);
        if eager_card_fields && let Some(card) = &configuration.card {
            fields.push((
                NativeMacroField::CardCreatorNotes,
                card.creator_notes.clone(),
            ));
            fields.push((NativeMacroField::CardFirstGreeting, card.first_mes.clone()));
            fields.extend(
                card.alternate_greetings
                    .iter()
                    .map(|greeting| (NativeMacroField::CardAlternateGreeting, greeting.clone())),
            );
        }
        let pending = fields
            .iter()
            .filter(|(_, text)| text.contains("{{"))
            .cloned()
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return Ok(());
        }
        let texts = pending
            .iter()
            .map(|(_, text)| text.clone())
            .collect::<Vec<_>>();
        let epoch = self.tavern_epoch()?;
        let mut snapshot = self.storage.load_tavern_snapshot(conversation_id, &epoch)?;
        // The scan already collected the outlets, so {{outlet::key}} can render
        // in this request's fields exactly as ST's prompt assembly does.
        snapshot["outlets"] = Value::Object(outlets.clone());
        // The budget macros read the same values the history projection carries.
        snapshot["host_budget"] = match self.get_prompt_budget()? {
            Some(spec) => json!({
                "max_prompt": spec
                    .context_window_tokens
                    .saturating_sub(spec.response_reserve_tokens),
                "max_context": spec.context_window_tokens,
                "max_response": spec.response_reserve_tokens,
            }),
            None => Value::Null,
        };
        let expected = ["global", "chat"]
            .map(|scope| {
                serde_json::from_value::<crate::tavern::TavernVariableVersion>(
                    snapshot["variables"][scope]["version"].clone(),
                )
                .map_err(|_| CoreError::internal("Invalid prompt macro snapshot"))
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        let expanded = crate::prompt::tavern_input::evaluate_prompt_texts(
            &snapshot,
            &texts,
            &macro_stamp.seed,
            &macro_stamp.time,
            &CancellationToken::new(),
        )?;
        if commit_effects {
            self.storage.commit_tavern_macro_effects(
                conversation_id,
                &expected,
                &expanded.variables,
            )?;
        }
        apply_native_macro_fields(configuration, pending, expanded.texts);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_tavern_history(
        &self,
        conversation_id: &str,
        epoch: &str,
        configuration: &crate::prompt::PromptConfiguration,
        order: Option<&[crate::prompt::tavern_raw::RawPrompt]>,
        input: &str,
        preparation: &crate::prompt::tavern_raw::PreparationOptions,
        plan: Option<&crate::prompt::tavern_raw::HistoryPlan>,
        commit_effects: bool,
        expand_fields: bool,
        macro_stamp: &crate::prompt::tavern_raw::MacroStamp,
    ) -> Result<(crate::prompt::tavern_raw::RawHistory, Value), CoreError> {
        let budget = self.get_prompt_budget()?;
        let mut snapshot = self.storage.load_tavern_snapshot(conversation_id, epoch)?;
        if order.is_some() {
            preparation.validate()?;
        }
        snapshot["generation_options"] = serde_json::to_value(preparation)
            .map_err(|_| CoreError::invalid_input("Invalid preparation options"))?;
        let projected = crate::context_projection::ContextProjection::project_tavern(
            self.storage.load_messages(conversation_id)?,
        )?;
        let expected = ["global", "chat"]
            .map(|scope| {
                serde_json::from_value::<crate::tavern::TavernVariableVersion>(
                    snapshot["variables"][scope]["version"].clone(),
                )
                .map_err(|_| CoreError::internal("Invalid history macro snapshot"))
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        if plan.is_some_and(|plan| {
            plan.expected != expected
                || crate::prompt::tavern_raw::history_identity(&snapshot) != plan.transcript
        }) {
            return Err(CoreError::tavern_conflict("History macro snapshot changed"));
        }
        if let Some(plan) = plan {
            // The Web listener decided which real entries stay; Core still owns
            // the entry set, so an unknown key is a stale binding, not a filter.
            let entries = snapshot["worldbooks"]["entries"].as_array();
            let known = plan.worldbook_removed.iter().all(|key| {
                entries.is_some_and(|entries| {
                    entries.iter().any(|entry| {
                        entry["world"].as_str() == Some(key.world.as_str())
                            && entry["uid"].as_u64() == Some(key.uid)
                    })
                })
            });
            if !known {
                return Err(CoreError::tavern_conflict(
                    "Worldbook entry filter references an unknown entry",
                ));
            }
            snapshot["worldbook_removed"] = serde_json::to_value(&plan.worldbook_removed)
                .map_err(|_| CoreError::internal("Invalid worldbook entry filter"))?;
        }
        let history = crate::prompt::tavern_raw::prepare_history(
            configuration,
            order,
            input,
            &snapshot,
            projected.messages,
            budget,
            // The Web preview already applied these effects. A stop
            // still commits them before cancelling the awaited hook.
            &CancellationToken::new(),
            expand_fields,
            macro_stamp,
        )?;
        if plan.is_some_and(|plan| plan.result != history) {
            return Err(CoreError::tavern_conflict(
                "History macro projection differs from Core",
            ));
        }
        let variables = if commit_effects {
            self.storage.commit_tavern_macro_effects(
                conversation_id,
                &expected,
                &history.variables,
            )?
        } else {
            Value::Object(serde_json::Map::new())
        };
        Ok((history, variables))
    }

    pub(crate) fn tavern_history_context(
        &self,
        conversation_id: &str,
        epoch: &str,
        input: &str,
        order: Option<&[crate::prompt::tavern_raw::RawPrompt]>,
        preparation: &crate::prompt::tavern_raw::PreparationOptions,
    ) -> Result<Value, CoreError> {
        let mut configuration = self.storage.resolve_prompt_configuration(conversation_id)?;
        if order.is_some() {
            preparation.validate()?;
        } else {
            preparation.apply_preset_fields(&mut configuration)?;
        }
        let mut snapshot = self.storage.load_tavern_snapshot(conversation_id, epoch)?;
        snapshot["generation_options"] = serde_json::to_value(preparation)
            .map_err(|_| CoreError::invalid_input("Invalid preparation options"))?;
        let projected = crate::context_projection::ContextProjection::project_tavern(
            self.storage.load_messages(conversation_id)?,
        )?;
        crate::prompt::tavern_raw::history_context(
            &configuration,
            order.unwrap_or(&[]),
            input,
            &snapshot,
            projected.messages,
            self.get_prompt_budget()?,
            order.is_none(),
            true,
            &self.fresh_macro_stamp()?,
        )
    }

    pub(crate) fn prepare_tavern_input(
        &self,
        conversation_id: &str,
        epoch: &str,
        user_input: &str,
        plan: Option<&crate::prompt::tavern_input::InputPlan>,
    ) -> Result<Value, CoreError> {
        let snapshot = self.load_tavern_macro_snapshot(conversation_id, epoch)?;
        let expected = ["global", "chat"]
            .map(|scope| {
                serde_json::from_value::<crate::tavern::TavernVariableVersion>(
                    snapshot["variables"][scope]["version"].clone(),
                )
                .map_err(|_| CoreError::internal("Invalid input macro snapshot"))
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        if plan.is_some_and(|plan| plan.expected != expected) {
            return Err(CoreError::tavern_conflict("Input macro snapshot changed"));
        }
        let result = crate::prompt::tavern_input::prepare(
            &snapshot,
            user_input,
            snapshot["send_if_empty"].as_str().unwrap_or(""),
            // Input macros already ran synchronously in the caller. Stopping
            // generation does not undo them; text computation has its own limit.
            &CancellationToken::new(),
        )?;
        if plan.is_some_and(|plan| plan.result != result) {
            return Err(CoreError::tavern_conflict(
                "Input macro projection differs from Core",
            ));
        }
        let saved = self.storage.commit_tavern_macro_effects(
            conversation_id,
            &expected,
            &result.variables,
        )?;
        Ok(json!({"user_input": result.text, "variables": saved}))
    }

    pub(super) fn ensure_no_tavern_generation(
        &self,
        conversation_id: &str,
    ) -> Result<(), CoreError> {
        let sessions = self
            .tavern_sessions
            .lock()
            .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
        if sessions
            .values()
            .any(|session| session.conversation_id == conversation_id)
        {
            return Err(CoreError::conversation_busy());
        }
        Ok(())
    }

    /// One seed and one UTC timestamp for a request Core evaluates on its own.
    pub(super) fn fresh_macro_stamp(
        &self,
    ) -> Result<crate::prompt::tavern_raw::MacroStamp, CoreError> {
        Ok(crate::prompt::tavern_raw::MacroStamp {
            seed: uuid::Uuid::new_v4().to_string(),
            time: self.storage.now_rfc3339()?,
        })
    }

    pub(crate) fn stop_tavern_generation(
        &self,
        conversation_id: &str,
        external_id: &str,
        run_id: &str,
    ) -> Result<bool, CoreError> {
        let sessions = self
            .tavern_sessions
            .lock()
            .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
        let Some(session) = sessions.get(external_id) else {
            return Ok(false);
        };
        if session.conversation_id != conversation_id {
            return Err(CoreError::tavern_conflict(
                "Generation belongs to another conversation",
            ));
        }
        if session.run_id != run_id {
            return Ok(false);
        }
        session.cancellation.cancel();
        Ok(true)
    }

    pub(crate) async fn run_tavern_generation(
        self: &Arc<Self>,
        conversation_id: String,
        epoch: String,
        options: TavernGenerateOptions,
        sink: Arc<dyn TavernGenerationSink>,
    ) -> Result<(), CoreError> {
        if options.generation_id.is_empty() || options.generation_id.len() > 256 {
            return Err(CoreError::invalid_input("Invalid assistant generation ID"));
        }
        if options.run_id.is_empty() || options.run_id.len() > 256 {
            return Err(CoreError::invalid_input("Invalid assistant run ID"));
        }
        let lease = self
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        // The Web preview fixes the stamps this request evaluates with; without a
        // plan Core picks them, so every evaluation of this request still agrees.
        let macro_stamp = crate::prompt::tavern_raw::MacroStamp::from_plan(
            options.history_plan.as_ref(),
            || self.fresh_macro_stamp(),
        )?;
        let cancellation = CancellationToken::new();
        {
            let mut sessions = self
                .tavern_sessions
                .lock()
                .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
            if sessions.contains_key(&options.generation_id) {
                return Err(CoreError::invalid_input(
                    "Assistant generation ID already active",
                ));
            }
            if sessions.len() >= 8 {
                return Err(CoreError::runtime_busy(
                    "Eight assistant generations are already active",
                ));
            }
            sessions.insert(
                options.generation_id.clone(),
                TavernSessionControl {
                    conversation_id: conversation_id.clone(),
                    run_id: options.run_id.clone(),
                    cancellation: cancellation.clone(),
                    pending_output: None,
                    output_failure: None,
                },
            );
        }
        let mut session = TavernGenerationSession {
            core: self.clone(),
            external_id: options.generation_id.clone(),
            stored_id: None,
            terminal: false,
            _lease: lease,
        };
        let (provider, mut request, budget, summary_model) = {
            let _reservation = self.reserve_conversation(&conversation_id)?;
            let mut configuration = self
                .storage
                .resolve_prompt_configuration(&conversation_id)?;
            if options.ordered_prompts.is_none() {
                options
                    .preparation
                    .apply_preset_fields(&mut configuration)?;
            }
            let prepared_input = if !options.input_prepared {
                Some(
                    self.prepare_tavern_input(&conversation_id, &epoch, &options.user_input, None)?
                        ["user_input"]
                        .as_str()
                        .ok_or_else(|| CoreError::internal("Missing prepared input"))?
                        .to_owned(),
                )
            } else {
                None
            };
            let budget = self.get_prompt_budget()?;
            let input = prepared_input.as_deref().unwrap_or(&options.user_input);
            let (history, variables) = self.prepare_tavern_history(
                &conversation_id,
                &epoch,
                &configuration,
                options.ordered_prompts.as_deref(),
                input,
                &options.preparation,
                options.history_plan.as_ref(),
                true,
                true,
                &macro_stamp,
            )?;
            sink.add(json!({"type":"history_prepared", "generation_id":options.generation_id,"variables":variables}));
            history.ensure_valid()?;
            let prompt = if let Some(order) = &options.ordered_prompts {
                crate::prompt::tavern_raw::assemble(
                    &configuration,
                    order,
                    input,
                    budget,
                    Some(&history),
                )?
            } else {
                history.apply_preset_worldbook(&mut configuration)?;
                history.apply_expanded_fields(&mut configuration);
                // This branch renders the preset, so its macro pass runs here.
                self.expand_native_prompt_macros(
                    &conversation_id,
                    &mut configuration,
                    true,
                    &macro_stamp,
                    &history.outlets,
                    // The JS field pass above already evaluated the creator notes.
                    false,
                )?;
                self.assemble_prompt_with_summary(
                    &conversation_id,
                    prepared_input.as_deref().unwrap_or(&options.user_input),
                    None,
                    None,
                    None,
                    &[],
                    None,
                    "normal",
                    Some((configuration, &options.preparation, &history)),
                    options.prompt_hook,
                    false,
                )?
            };
            let (provider, summary) = self.snapshot_active_provider()?;
            let summary_model = summary.model.clone();
            let id = self
                .storage
                .prepare_tavern_generation(&conversation_id, summary.kind.as_str())?;
            session.stored_id = Some(id.clone());
            (
                provider,
                CanonicalGenerationRequest {
                    sampling: prompt.sampling,
                    messages: prompt.messages,
                    continuations: Vec::new(),
                    tool_definitions: Vec::new(),
                    response_message_id: id,
                    asset_resolver: Some(self.storage.clone()),
                    cancellation: Some(cancellation.clone()),
                },
                budget,
                summary_model,
            )
        };
        let emit = |kind: &str, text: &str| {
            sink.add(json!({
                "type": kind, "generation_id": options.generation_id, "text": text,
            }))
        };
        let output = async {
            if options.prompt_hook {
                let settings = PromptSettings {
                    model: summary_model.clone(),
                    sampling: request.sampling.clone().unwrap_or_default(),
                    tools: request.tool_definitions.clone(),
                };
                let (messages, sampling, tools) = self
                    .tavern_prompt_hooks
                    .request(
                        &conversation_id,
                        &options.generation_id,
                        request.messages,
                        &settings,
                        &cancellation,
                        sink.as_ref(),
                    )
                    .await?;
                request.messages = messages;
                request.sampling = sampling.apply(request.sampling.clone())?;
                request.tool_definitions = tools.apply(request.tool_definitions);
                if let Some(budget) = budget {
                    budget.check_request(&request)?;
                }
            } else if requires_macro_like(&request.messages) {
                return Err(CoreError::tavern_unsupported(
                    "Prompt macro-like expansion requires the Web hook",
                ));
            }
            if cancellation.is_cancelled() {
                return Err(CoreError::cancelled());
            }
            emit("started", "");
            let mut stream = tokio::select! {
                biased;
                _ = cancellation.cancelled() => return Err(CoreError::cancelled()),
                result = provider.generate(request) => result?,
            };
            let mut text = String::new();
            loop {
                let event = tokio::select! {
                    biased;
                    _ = cancellation.cancelled() => return Err(CoreError::cancelled()),
                    event = stream.next() => event,
                };
                match event {
                    Some(ProviderEvent::TextDelta(delta)) => {
                        text.push_str(&delta);
                        emit("delta", &delta);
                    }
                    // The logged provider owns request usage; helper text excludes native reasoning.
                    Some(ProviderEvent::ReasoningDelta(_) | ProviderEvent::UsageUpdated(_)) => {}
                    Some(ProviderEvent::Completed { .. }) => {
                        if options.output_hook {
                            self.finish_tavern_output(
                                &options.generation_id,
                                &text,
                                &cancellation,
                                sink.as_ref(),
                            )
                            .await?;
                        }
                        return Ok(text);
                    }
                    Some(ProviderEvent::ToolCallsRequested { .. }) => {
                        return Err(CoreError::tavern_unsupported(
                            "Assistant tool calls require the explicit tools contract",
                        ));
                    }
                    Some(ProviderEvent::Failed(error)) => return Err(error),
                    None => {
                        return Err(CoreError::protocol(
                            "Assistant provider stream ended without a terminal event",
                        ));
                    }
                }
            }
        }
        .await;
        match output {
            Ok(text) => {
                session.finish(GenerationStatus::Completed, None)?;
                emit("completed", &text);
                Ok(())
            }
            Err(error) => {
                let error = self
                    .tavern_sessions
                    .lock()
                    .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?
                    .get(&options.generation_id)
                    .and_then(|control| control.output_failure.clone())
                    .unwrap_or(error);
                let status = if error.kind == crate::error::CoreErrorKind::Cancelled {
                    GenerationStatus::Cancelled
                } else {
                    GenerationStatus::Failed
                };
                session.finish(status, Some(&error))?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests;

pub(super) fn requires_macro_like(messages: &[CanonicalMessage]) -> bool {
    static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\{\{(?:get|format)_(?:message|chat|character|preset|global)_variable::",
        )
        .expect("static macro-like pattern")
    });
    messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, CanonicalMessagePart::Text(text) if PATTERN.is_match(text)))
}
