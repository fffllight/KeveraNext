//! Tavern Helper raw slots and explicit messages. Web supplies the default order;
//! Core prepares selected fields/history and appends temporary input when needed.
use super::{
    CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole, PromptAssembly,
    PromptConfiguration, PromptInspectionEntry, PromptSource,
};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum RawPrompt {
    Message(RawMessage),
    Placeholder(String),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawMessage {
    role: String,
    content: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreparationOptions {
    pub max_chat_history: Option<f64>,
    pub overrides: Option<PreparationOverrides>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreparationOverrides {
    world_info_before: Option<String>,
    world_info_after: Option<String>,
    char_description: Option<String>,
    char_personality: Option<String>,
    persona_description: Option<String>,
    scenario: Option<String>,
    dialogue_examples: Option<String>,
    chat_history: Option<HistoryOverride>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct HistoryOverride {
    prompts: Option<Vec<RawMessage>>,
    with_depth_entries: Option<bool>,
    author_note: Option<String>,
}
impl PreparationOptions {
    pub(crate) fn validate(&self) -> Result<(), CoreError> {
        self.validate_history()
    }

    fn validate_history(&self) -> Result<(), CoreError> {
        if self
            .max_chat_history
            .is_some_and(|limit| !limit.is_finite())
        {
            return Err(CoreError::invalid_input("Invalid history limit"));
        }
        if let Some(history) = self
            .overrides
            .as_ref()
            .and_then(|value| value.chat_history.as_ref())
        {
            if history
                .author_note
                .as_ref()
                .is_some_and(|value| !value.is_empty())
            {
                return Err(CoreError::tavern_unsupported(
                    "Author note override is not yet implemented",
                ));
            }
            for message in history.prompts.iter().flatten() {
                role(&message.role)?;
            }
        }
        Ok(())
    }

    pub(crate) fn apply_preset_fields(
        &self,
        configuration: &mut PromptConfiguration,
    ) -> Result<(), CoreError> {
        self.validate_history()?;
        if configuration.interop.is_some()
            && self.overrides.as_ref().is_some_and(|value| {
                value.world_info_before.is_some() || value.world_info_after.is_some()
            })
        {
            return Err(CoreError::tavern_unsupported(
                "Preset worldbook overrides are not yet implemented",
            ));
        }
        if configuration.interop.is_some() && self.replaces_history() {
            return Err(CoreError::tavern_unsupported(
                "Imported preset history preparation is not yet implemented",
            ));
        }
        let Some(fields) = &self.overrides else {
            return Ok(());
        };
        if configuration.interop.is_some()
            && (fields.char_description.is_some()
                || fields.char_personality.is_some()
                || fields.scenario.is_some()
                || fields.dialogue_examples.is_some()
                || fields.persona_description.is_some())
        {
            return Err(CoreError::tavern_unsupported(
                "Imported preset field preparation order is not yet implemented",
            ));
        }
        if fields.char_description.is_some()
            || fields.char_personality.is_some()
            || fields.scenario.is_some()
            || fields.dialogue_examples.is_some()
        {
            let card = configuration
                .card
                .get_or_insert_with(|| crate::preset::CardPromptFields {
                    description: configuration
                        .character
                        .as_ref()
                        .map(|character| character.definition.clone())
                        .unwrap_or_default(),
                    ..Default::default()
                });
            if let Some(value) = &fields.char_description {
                card.description.clone_from(value);
            }
            if let Some(value) = &fields.char_personality {
                card.personality.clone_from(value);
            }
            if let Some(value) = &fields.scenario {
                card.scenario.clone_from(value);
                configuration.scenario.clear();
            }
            if let Some(value) = &fields.dialogue_examples {
                card.mes_example.clone_from(value);
                configuration.example_dialogue = crate::card::parse::parse_mes_example(
                    value,
                    configuration
                        .character
                        .as_ref()
                        .map(|character| character.name.as_str())
                        .unwrap_or(""),
                )
                .into_iter()
                .flat_map(|block| block.turns)
                .map(|(role, content)| super::ExampleDialogueTurn {
                    role: match role {
                        crate::card::model::ExampleRole::User => super::ExampleDialogueRole::User,
                        crate::card::model::ExampleRole::Character => {
                            super::ExampleDialogueRole::Assistant
                        }
                    },
                    content,
                })
                .collect();
            }
            if configuration.character.is_none()
                && (!card.description.is_empty()
                    || !card.personality.is_empty()
                    || !card.scenario.is_empty())
            {
                configuration.character = Some(super::CharacterPrompt {
                    name: String::new(),
                    definition: String::new(),
                });
            }
        }
        if let Some(value) = &fields.persona_description {
            configuration
                .persona
                .get_or_insert_with(|| super::PersonaPrompt {
                    name: String::new(),
                    content: String::new(),
                })
                .content
                .clone_from(value);
        }
        Ok(())
    }

    pub(crate) fn replaces_history(&self) -> bool {
        self.max_chat_history.is_some()
            || self
                .overrides
                .as_ref()
                .and_then(|fields| fields.chat_history.as_ref())
                .is_some_and(|history| history.prompts.is_some())
    }

    pub(crate) fn preset_history(
        &self,
        mut messages: Vec<CanonicalMessage>,
        configuration: &PromptConfiguration,
        allow_macro_like: bool,
    ) -> Result<Vec<CanonicalMessage>, CoreError> {
        let card = configuration
            .card
            .clone()
            .unwrap_or_else(|| crate::preset::CardPromptFields {
                description: configuration
                    .character
                    .as_ref()
                    .map(|character| character.definition.clone())
                    .unwrap_or_default(),
                ..Default::default()
            });
        for message in messages.iter_mut().rev() {
            for part in &mut message.parts {
                if let CanonicalMessagePart::Text(content) = part {
                    let mut warnings = Vec::new();
                    crate::preset::macro_warnings(content, &mut warnings);
                    if !warnings.is_empty() {
                        // With a Web prompt hook the macro-like expression is
                        // expanded later; otherwise no one would expand it.
                        let macro_like = warnings.iter().any(|warning| {
                            warning.context.starts_with("get_")
                                || warning.context.starts_with("format_")
                        });
                        if !macro_like || !allow_macro_like {
                            return Err(CoreError::tavern_unsupported(
                                "Preset history macro effects are not yet implemented",
                            ));
                        }
                        continue;
                    }
                    *content = super::interop_runtime::expand(content, configuration, &card, "")?;
                }
            }
        }
        Ok(messages)
    }
}

/// One seed and one UTC timestamp per request. Both Web and Core evaluations of
/// the same request use these values, so a seeded macro cannot diverge and the
/// host clock macros render one consistent time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroStamp {
    pub seed: String,
    pub time: String,
}

impl MacroStamp {
    pub(crate) fn from_plan(
        plan: Option<&HistoryPlan>,
        fresh: impl Fn() -> Result<MacroStamp, CoreError>,
    ) -> Result<MacroStamp, CoreError> {
        match plan.and_then(|plan| {
            Some(MacroStamp {
                seed: plan.macro_seed.clone()?,
                time: plan.macro_time.clone()?,
            })
        }) {
            Some(stamp) => Ok(stamp),
            None => fresh(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct PreparedDepthPrompt {
    depth: u32,
    role: super::PromptModuleRole,
    content: String,
    source: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct RawHistory {
    #[serde(default)]
    depth_prompts: Vec<PreparedDepthPrompt>,
    #[serde(default)]
    source_history: Option<Vec<HistoryMessage>>,
    #[serde(default)]
    separator: String,
    #[serde(default)]
    empty_input: String,
    #[serde(default)]
    messages: Vec<HistoryMessage>,
    #[serde(default)]
    worldbook: Value,
    /// Activated world book outlet content by name. ST exposes it only to the
    /// `{{outlet::key}}` macro, never as an injection of its own.
    #[serde(default)]
    pub outlets: serde_json::Map<String, Value>,
    #[serde(default)]
    fields: serde_json::Map<String, Value>,
    #[serde(default)]
    examples: Vec<HistoryMessage>,
    #[serde(default)]
    skip_history: bool,
    pub variables: serde_json::Map<String, Value>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct HistoryMessage {
    id: Option<String>,
    source: Option<String>,
    name: Option<String>,
    role: String,
    content: String,
}

/// A bound worldbook entry, identified the way the Web `worldinfo_entries_loaded`
/// listeners see it (`world` name plus the entry UID).
#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorldbookEntryKey {
    pub world: String,
    pub uid: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HistoryPlan {
    pub transcript: String,
    pub expected: Vec<crate::tavern::TavernVariableVersion>,
    pub result: RawHistory,
    /// The Web echoes the stamps it evaluated with so Core's recompute renders the
    /// same request; absent fields mean Core picks fresh ones.
    #[serde(default)]
    pub macro_seed: Option<String>,
    #[serde(default)]
    pub macro_time: Option<String>,
    /// Entries the Web listeners dropped before activation. Core repeats the
    /// same removal on its own scan; the decisions cannot be recomputed in Rust
    /// because they come from user scripts.
    #[serde(default)]
    pub worldbook_removed: Vec<WorldbookEntryKey>,
}

impl RawHistory {
    pub(crate) fn preset_messages(&self) -> Result<Vec<CanonicalMessage>, CoreError> {
        self.source_history
            .as_ref()
            .ok_or_else(|| CoreError::internal("Missing prepared preset history"))?
            .iter()
            .map(|message| {
                Ok(CanonicalMessage {
                    name: message.name.clone(),
                    source_message_id: message.id.clone(),
                    role: role(&message.role)?,
                    parts: vec![CanonicalMessagePart::Text(message.content.clone())],
                })
            })
            .collect()
    }
    /// The projection's base field pass already expanded these texts in ST
    /// order. Rendering the raw values again would execute every write macro in a
    /// description twice, so the assembler takes the expanded text from here.
    pub(crate) fn apply_expanded_fields(&self, configuration: &mut PromptConfiguration) {
        let read = |key: &str| self.fields.get(key).and_then(Value::as_str);
        if let Some(card) = configuration.card.as_mut() {
            for (key, target) in [
                ("char_description", &mut card.description),
                ("char_personality", &mut card.personality),
                ("scenario", &mut card.scenario),
                ("dialogue_examples", &mut card.mes_example),
            ] {
                if let Some(text) = read(key) {
                    target.clone_from(&text.to_owned());
                }
            }
        } else if let Some(character) = configuration.character.as_mut()
            && let Some(text) = read("char_description")
        {
            character.definition = text.to_owned();
        }
        if let Some(persona) = configuration.persona.as_mut()
            && let Some(text) = read("persona_description")
        {
            persona.content = text.to_owned();
        }
    }

    pub(crate) fn apply_preset_worldbook(
        &self,
        configuration: &mut PromptConfiguration,
    ) -> Result<(), CoreError> {
        let before = self.worldbook["before"]
            .as_str()
            .ok_or_else(|| CoreError::internal("Missing prepared worldbook"))?;
        let after = self.worldbook["after"]
            .as_str()
            .ok_or_else(|| CoreError::internal("Missing prepared worldbook"))?;
        let depth = self
            .depth_prompts
            .iter()
            .enumerate()
            .map(|(index, prompt)| {
                // ST extension depth includes 10000; native editable preset
                // modules have a separate 9999 limit.
                if prompt.depth > 10000 {
                    return Err(CoreError::invalid_input(
                        "Assistant injection depth exceeds 10000",
                    ));
                }
                let id = format!("tavern_depth_{index}");
                Ok(super::CustomPromptModule {
                    interop: Some(crate::preset::ModuleInterop {
                        identifier: id.clone(),
                        marker: false,
                        extension: true,
                        injection_order: 100,
                        generation_triggers: vec![],
                        forbid_overrides: false,
                    }),
                    id,
                    name: prompt.source.clone(),
                    content: prompt.content.clone(),
                    enabled: true,
                    order: index as u32,
                    role: prompt.role,
                    placement: super::PromptModulePlacement::InChat,
                    injection_depth: prompt.depth,
                    triggers: vec![],
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        configuration.tavern_worldbook = Some(super::TavernWorldbook {
            before: before.into(),
            after: after.into(),
            depth,
        });
        Ok(())
    }
    pub(crate) fn ensure_valid(&self) -> Result<(), CoreError> {
        match self.error.as_deref() {
            None => Ok(()),
            Some("prompt_budget_exceeded") => Err(CoreError::prompt_budget_exceeded(
                "Raw history collection exceeds the available prompt budget",
            )),
            Some("tavern_unsupported") => Err(CoreError::tavern_unsupported(
                "Raw history requires an unsupported dependency",
            )),
            Some("invalid_input") => Err(CoreError::invalid_input(
                "Invalid history preparation input",
            )),
            _ => Err(CoreError::internal("Invalid history preparation error")),
        }
    }
}

pub(crate) fn history_identity(snapshot: &Value) -> String {
    json!([
        snapshot["transcript"],
        snapshot["worldbooks"]["bindings"],
        snapshot["worldbooks"]["versions"],
        snapshot["worldbooks"]["settings"]
    ])
    .to_string()
}

fn has_slot(order: &[RawPrompt], slot: &str) -> bool {
    order
        .iter()
        .any(|item| matches!(item, RawPrompt::Placeholder(name) if name.eq_ignore_ascii_case(slot)))
}

pub(crate) fn wants_history(order: &[RawPrompt]) -> bool {
    has_slot(order, "chat_history")
}

fn text_tokens(text: &str) -> u64 {
    if text.is_empty() {
        0
    } else {
        super::estimator::estimate_text_tokens(text) + super::estimator::MESSAGE_OVERHEAD_TOKENS
    }
}

fn response_reserve(
    configuration: &PromptConfiguration,
    spec: super::budget::PromptBudgetSpec,
) -> u64 {
    configuration
        .interop
        .as_ref()
        .filter(|runtime| runtime.apply_sampling)
        .and_then(|runtime| runtime.settings["openai_max_tokens"].as_u64())
        .unwrap_or(0)
        .max(spec.response_reserve_tokens)
}

/// `expand_fields` runs ST's base field pass in this projection. Core's own
/// assembly expands those same fields after this call, so a caller that renders
/// them asks for `false` and no text is expanded twice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_history(
    configuration: &PromptConfiguration,
    order: Option<&[RawPrompt]>,
    user_input: &str,
    snapshot: &Value,
    history: Vec<CanonicalMessage>,
    budget: Option<super::budget::PromptBudgetSpec>,
    cancellation: &CancellationToken,
    expand_fields: bool,
    macro_stamp: &MacroStamp,
) -> Result<RawHistory, CoreError> {
    let context = history_context(
        configuration,
        order.unwrap_or(&[]),
        user_input,
        snapshot,
        history,
        budget,
        order.is_none(),
        expand_fields,
        macro_stamp,
    )?;
    serde_json::from_value(super::tavern_input::evaluate_serialized(
        &context.to_string(),
        "prepareHistory",
        cancellation,
    )?)
    .map_err(|_| CoreError::internal("Invalid prepared raw history"))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn history_context(
    configuration: &PromptConfiguration,
    order: &[RawPrompt],
    user_input: &str,
    snapshot: &Value,
    history: Vec<CanonicalMessage>,
    budget: Option<super::budget::PromptBudgetSpec>,
    preset: bool,
    expand_fields: bool,
    macro_stamp: &MacroStamp,
) -> Result<Value, CoreError> {
    let uses_canonical = !snapshot
        .pointer("/generation_options/overrides/chat_history/prompts")
        .is_some_and(Value::is_array)
        && snapshot
            .pointer("/generation_options/max_chat_history")
            .and_then(Value::as_f64)
            != Some(0.0);
    let history = history.into_iter().map(|message| {
        let id = message.source_message_id.ok_or_else(|| CoreError::internal("Raw history is missing its canonical identity"))?;
        let name = snapshot["messages"].as_array().and_then(|messages| messages.iter().find(|entry| entry["id"] == id))
            .and_then(|entry| entry["name"].as_str()).ok_or_else(|| CoreError::tavern_conflict("Raw history snapshot changed"))?;
        let text = message.parts.into_iter().filter_map(|part| match part {
            CanonicalMessagePart::Text(text) => Some(Ok(text)),
            _ if (wants_history(order) || preset) && uses_canonical => Some(Err(CoreError::tavern_unsupported("Helper multimodal history is not yet implemented"))),
            _ => None,
        }).collect::<Result<Vec<_>, _>>()?.join("\n");
        Ok(json!({"id":id,"name":name,"content":text,"role":match message.role {
            CanonicalMessageRole::System => "system", CanonicalMessageRole::User => "user", CanonicalMessageRole::Assistant => "assistant",
        }}))
    }).collect::<Result<Vec<_>, CoreError>>()?;
    let remaining = budget.map(|spec| {
        let explicit = order
            .iter()
            .filter_map(|item| match item {
                RawPrompt::Message(message) => Some(text_tokens(&message.content)),
                _ => None,
            })
            .sum::<u64>();
        // Upstream reserves reply priming and the input before building history.
        spec.context_window_tokens
            .checked_sub(response_reserve(configuration, spec))
            .and_then(|left| left.checked_sub(explicit))
            .and_then(|left| left.checked_sub(3))
            .and_then(|left| left.checked_sub(text_tokens(user_input)))
    });
    let budget_exceeded = remaining == Some(None);
    let remaining = remaining.flatten();
    let settings = configuration
        .interop
        .as_ref()
        .map(|runtime| &runtime.settings);
    // ST's {{maxPrompt}}/{{maxContext}}/{{maxResponse}} read the active model's
    // budget; both Web and Core evaluate this same projection.
    let mut snapshot = snapshot.clone();
    snapshot["host_budget"] = match budget {
        Some(spec) => json!({
            "max_prompt": spec
                .context_window_tokens
                .saturating_sub(spec.response_reserve_tokens),
            "max_context": spec.context_window_tokens,
            "max_response": spec.response_reserve_tokens,
        }),
        None => Value::Null,
    };
    let settings = json!({
        "names_behavior": settings.and_then(|value| value.get("names_behavior")),
        "new_chat_prompt": settings.and_then(|value| value.get("new_chat_prompt")),
        "send_if_empty": settings.and_then(|value| value.get("send_if_empty")),
    });
    Ok(json!({
        "snapshot":super::tavern_input::text_snapshot(&snapshot), "transcript":history_identity(&snapshot),
        "history":history,"settings":settings,"user_input":user_input,
        "worldbook_context":budget.map(|spec| spec.context_window_tokens.saturating_sub(response_reserve(configuration,spec))),
        "worldbook_slots":order.iter().filter_map(|item| match item {
            RawPrompt::Placeholder(name) if name == "world_info_before" => Some("before"),
            RawPrompt::Placeholder(name) if name == "world_info_after" => Some("after"), _ => None,
        }).collect::<Vec<_>>(),
        "field_slots":order.iter().filter_map(|item| match item {
            RawPrompt::Placeholder(name) if name.eq_ignore_ascii_case("dialogue_examples") => Some("dialogue_examples"),
            RawPrompt::Placeholder(name) if ["persona_description", "char_description", "char_personality", "scenario"].contains(&name.as_str()) => Some(name.as_str()),
            _ => None,
        }).collect::<Vec<_>>(),
        "options":snapshot["generation_options"],"preset":preset,
        "expand_fields":expand_fields,"macro_seed":macro_stamp.seed,"macro_time":macro_stamp.time,
        "include_history":wants_history(order), "budget_exceeded":budget_exceeded,
        "input_inside_history":!has_slot(order,"user_input"),"history_budget":remaining,
        "worldbook_removed":snapshot["worldbook_removed"],
    }))
}

fn role(value: &str) -> Result<CanonicalMessageRole, CoreError> {
    match value {
        "system" => Ok(CanonicalMessageRole::System),
        "user" => Ok(CanonicalMessageRole::User),
        "assistant" => Ok(CanonicalMessageRole::Assistant),
        _ => Err(CoreError::tavern_unsupported("Unsupported raw prompt role")),
    }
}

pub(crate) fn assemble(
    configuration: &PromptConfiguration,
    order: &[RawPrompt],
    user_input: &str,
    budget: Option<super::budget::PromptBudgetSpec>,
    history: Option<&RawHistory>,
) -> Result<PromptAssembly, CoreError> {
    let mut entries = Vec::new();
    let mut input_placed = false;
    let mut history_placed = false;
    let mut examples_placed = false;
    for (index, prompt) in order.iter().enumerate() {
        match prompt {
            RawPrompt::Message(message) => {
                entries.push((
                    role(&message.role)?,
                    message.content.clone(),
                    PromptSource::Custom {
                        name: format!("ordered_prompts.{index}"),
                    },
                    None,
                ));
            }
            RawPrompt::Placeholder(name) if name.eq_ignore_ascii_case("chat_history") => {
                if !history_placed {
                    let history = history.ok_or_else(|| {
                        CoreError::tavern_unsupported("Raw history requires the canonical snapshot")
                    })?;
                    history.ensure_valid()?;
                    if history.skip_history {
                        continue;
                    }
                    entries.push((
                        CanonicalMessageRole::System,
                        history.separator.clone(),
                        PromptSource::Custom {
                            name: "new_chat_prompt".into(),
                        },
                        None,
                    ));
                    entries.push((
                        CanonicalMessageRole::User,
                        history.empty_input.clone(),
                        PromptSource::Custom {
                            name: "send_if_empty".into(),
                        },
                        None,
                    ));
                    for message in &history.messages {
                        entries.push((
                            role(&message.role)?,
                            message.content.clone(),
                            match &message.id {
                                Some(id) => PromptSource::Conversation {
                                    message_id: id.clone(),
                                },
                                None => match &message.source {
                                    Some(name) => PromptSource::Custom { name: name.clone() },
                                    None => PromptSource::CurrentUser,
                                },
                            },
                            message.name.clone(),
                        ));
                    }
                    history_placed = true;
                }
            }
            RawPrompt::Placeholder(name) if name.eq_ignore_ascii_case("user_input") => {
                if !input_placed {
                    entries.push((
                        CanonicalMessageRole::User,
                        user_input.to_owned(),
                        PromptSource::CurrentUser,
                        None,
                    ));
                    input_placed = true;
                }
            }
            RawPrompt::Placeholder(name)
                if name == "world_info_before" || name == "world_info_after" =>
            {
                let history = history.ok_or_else(|| {
                    CoreError::tavern_unsupported("Worldbook scan requires the canonical snapshot")
                })?;
                history.ensure_valid()?;
                let key = if name == "world_info_before" {
                    "before"
                } else {
                    "after"
                };
                entries.push((
                    CanonicalMessageRole::System,
                    history.worldbook[key].as_str().unwrap_or("").to_owned(),
                    PromptSource::Custom { name: name.clone() },
                    None,
                ));
            }
            RawPrompt::Placeholder(name)
                if [
                    "persona_description",
                    "char_description",
                    "char_personality",
                    "scenario",
                ]
                .contains(&name.as_str()) =>
            {
                let history = history.ok_or_else(|| {
                    CoreError::tavern_unsupported("Character fields require the canonical snapshot")
                })?;
                history.ensure_valid()?;
                entries.push((
                    CanonicalMessageRole::System,
                    history.fields[name]
                        .as_str()
                        .ok_or_else(|| CoreError::internal("Missing prepared character field"))?
                        .into(),
                    PromptSource::Custom { name: name.clone() },
                    None,
                ));
            }
            RawPrompt::Placeholder(name) if name.eq_ignore_ascii_case("dialogue_examples") => {
                let history = history.ok_or_else(|| {
                    CoreError::tavern_unsupported("Examples require the canonical snapshot")
                })?;
                history.ensure_valid()?;
                if !examples_placed {
                    for example in &history.examples {
                        entries.push((
                            role(&example.role)?,
                            example.content.clone(),
                            PromptSource::Custom {
                                name: "dialogue_examples".into(),
                            },
                            example.name.clone(),
                        ));
                    }
                    examples_placed = true;
                }
            }
            RawPrompt::Placeholder(_) => {
                return Err(CoreError::tavern_unsupported(
                    "Raw builtin prompt slots are not yet implemented",
                ));
            }
        }
    }
    if !input_placed && !history_placed {
        entries.push((
            CanonicalMessageRole::User,
            user_input.to_owned(),
            PromptSource::CurrentUser,
            None,
        ));
    }
    // ST's MessageCollection omits empty strings, but preserves whitespace-only content.
    entries.retain(|(_, content, _, _)| !content.is_empty());
    let bytes = entries.iter().fold(0usize, |sum, (_, text, _, name)| {
        sum.saturating_add(text.len())
            .saturating_add(name.as_ref().map_or(0, String::len))
    });
    if bytes > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    let mut messages: Vec<CanonicalMessage> = Vec::new();
    let mut inspection = Vec::new();
    let squash = configuration
        .interop
        .as_ref()
        .is_some_and(|runtime| runtime.settings["squash_system_messages"].as_bool() == Some(true));
    let mut last_squashable = false;
    for (role, content, source, name) in entries {
        let squashable = role == CanonicalMessageRole::System
            && name.is_none()
            && !matches!(&source, PromptSource::Custom {name} if name == "new_chat_prompt");
        inspection.push(PromptInspectionEntry {
            role,
            source,
            content: content.clone(),
        });
        if squash
            && squashable
            && last_squashable
            && let Some(last) = messages.last_mut().filter(|last| last.role == role)
            && let Some(CanonicalMessagePart::Text(text)) = last.parts.first_mut()
        {
            text.push('\n');
            text.push_str(&content);
        } else {
            messages.push(CanonicalMessage {
                name,
                source_message_id: None,
                role,
                parts: vec![CanonicalMessagePart::Text(content)],
            });
        }
        last_squashable = squashable;
    }
    if messages.is_empty() {
        return Err(CoreError::invalid_input(
            "Raw generation requires nonempty prompt content",
        ));
    }
    if let Some(spec) = budget {
        let reserve = response_reserve(configuration, spec);
        let tokens = messages
            .iter()
            .map(super::estimator::estimate_canonical_message_tokens)
            .sum::<u64>();
        if tokens.saturating_add(reserve) > spec.context_window_tokens {
            return Err(CoreError::prompt_budget_exceeded(
                "Raw prompt and response reserve exceed the model context window",
            ));
        }
    }
    Ok(PromptAssembly {
        sampling: super::sampling_parameters(configuration),
        messages,
        inspection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_stamp() -> MacroStamp {
        MacroStamp {
            seed: "seed".into(),
            time: "2026-09-11T15:04:05Z".into(),
        }
    }

    #[test]
    fn named_examples_and_chat_separator_are_system_squash_barriers() {
        let config = PromptConfiguration {
            interop: Some(crate::preset::PresetRuntime {
                settings: json!({"squash_system_messages":true}),
                apply_sampling: false,
            }),
            ..Default::default()
        };
        let history: RawHistory = serde_json::from_value(json!({
            "variables":{}, "separator":"NEW CHAT",
            "examples":[
                {"role":"system","name":"example_user","content":"User example"},
                {"role":"system","name":"example_assistant","content":"Assistant example"}
            ]
        }))
        .unwrap();
        let order = serde_json::from_value::<Vec<RawPrompt>>(json!([
            {"role":"system","content":"A"}, "dialogue_examples", "DIALOGUE_EXAMPLES",
            {"role":"system","content":"B"}, "chat_history", {"role":"system","content":"C"}
        ]))
        .unwrap();
        let result = assemble(&config, &order, "", None, Some(&history)).unwrap();
        assert_eq!(
            result
                .messages
                .iter()
                .map(|m| m.parts.clone())
                .collect::<Vec<_>>(),
            [
                "A",
                "User example",
                "Assistant example",
                "B",
                "NEW CHAT",
                "C"
            ]
            .map(|s| vec![CanonicalMessagePart::Text(s.into())])
        );
        assert_eq!(result.messages[1].name.as_deref(), Some("example_user"));
        assert_eq!(
            result.messages[2].name.as_deref(),
            Some("example_assistant")
        );
    }

    #[test]
    fn history_collection_keeps_upstream_budget_and_separates_names_and_source_text() {
        let dir = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(dir.path()).unwrap();
        let conversation = storage.create_conversation("History").unwrap();
        let mut snapshot = storage.load_tavern_snapshot(&conversation.id, "e").unwrap();
        snapshot["messages"] = json!([
            {"id":"a","name":"A","role":"assistant","text":"a","swipe_id":0,"swipes":["a"]},
            {"id":"b","name":"U","role":"user","text":"b","swipe_id":0,"swipes":["b"]},
            {"id":"c","name":"A","role":"assistant","text":"c","swipe_id":0,"swipes":["c"]},
        ]);
        let history = |texts: [&str; 3]| {
            texts
                .into_iter()
                .zip(["a", "b", "c"])
                .map(|(text, id)| CanonicalMessage {
                    name: None,
                    source_message_id: Some(id.into()),
                    role: if id == "b" {
                        CanonicalMessageRole::User
                    } else {
                        CanonicalMessageRole::Assistant
                    },
                    parts: vec![CanonicalMessagePart::Text(text.into())],
                })
                .collect()
        };
        let order = serde_json::from_value::<Vec<RawPrompt>>(json!(["chat_history", "user_input"]))
            .unwrap();
        let cancellation = CancellationToken::new();
        let config = PromptConfiguration {
            interop: Some(crate::preset::PresetRuntime {
                settings: json!({"names_behavior":2,"new_chat_prompt":"NEW {{user}}","send_if_empty":"EMPTY"}),
                apply_sampling: true,
            }),
            ..Default::default()
        };
        let prepared = prepare_history(
            &config,
            Some(&order),
            "input",
            &snapshot,
            history(["a", "b", "c"]),
            None,
            &cancellation,
            true,
            &test_stamp(),
        )
        .unwrap();
        assert_eq!(prepared.separator, "NEW User");
        assert_eq!(prepared.empty_input, "EMPTY");
        assert_eq!(
            prepared
                .messages
                .iter()
                .map(|message| message.content.as_str())
                .collect::<Vec<_>>(),
            ["A: a", "U: b", "A: c"]
        );
        let config = PromptConfiguration::default();
        let budget = Some(super::super::budget::PromptBudgetSpec {
            context_window_tokens: 32,
            response_reserve_tokens: 8,
        });
        let oversized = "X".repeat(100);
        let prepared = prepare_history(
            &config,
            Some(&order),
            "",
            &snapshot,
            history(["old", &oversized, "{{incvar::skipped}}"]),
            budget,
            &cancellation,
            true,
            &test_stamp(),
        )
        .unwrap();
        assert_eq!(prepared.messages.len(), 1);
        assert_eq!(prepared.messages[0].content, "1");
        assert_eq!(prepared.variables["chat"]["skipped"], 1);
        let individually_affordable = "X".repeat(48);
        let prepared = prepare_history(
            &config,
            Some(&order),
            "",
            &snapshot,
            history(["old", "middle", &individually_affordable]),
            budget,
            &cancellation,
            true,
            &test_stamp(),
        )
        .unwrap();
        assert_eq!(prepared.messages.len(), 1);
        assert_eq!(prepared.messages[0].content, individually_affordable);
        assert_eq!(
            prepare_history(
                &config,
                Some(&order),
                "",
                &snapshot,
                history(["{{incvar::count}}", "b", "c"]),
                None,
                &cancellation,
                true,
                &test_stamp()
            )
            .unwrap()
            .variables["chat"]["count"],
            1
        );

        snapshot["depth_prompt"] = json!({"prompt":"LONG ".repeat(30),"depth":0,"role":"system"});
        let history_only =
            serde_json::from_value::<Vec<RawPrompt>>(json!(["chat_history"])).unwrap();
        let prepared = prepare_history(
            &config,
            Some(&history_only),
            "NOW",
            &snapshot,
            history(["a", "b", "c"]),
            budget,
            &cancellation,
            true,
            &test_stamp(),
        )
        .unwrap();
        assert_eq!(
            prepared.ensure_valid().unwrap_err().code,
            "prompt_budget_exceeded"
        );
    }

    #[test]
    fn raw_order_keeps_whitespace_and_uses_preset_sampling_without_preset_prompts() {
        let config = PromptConfiguration {
            system_prompt: "Must not appear".into(),
            interop: Some(crate::preset::PresetRuntime {
                settings: json!({"temperature":0.3,"squash_system_messages":true}),
                apply_sampling: true,
            }),
            ..Default::default()
        };
        let order = serde_json::from_value::<Vec<RawPrompt>>(json!([
            {"role":"system","content":"A"}, {"role":"system","content":" "},
            {"role":"user","content":""}, {"role":"assistant","content":"B"}
        ]))
        .unwrap();
        let result = assemble(&config, &order, "Temporary", None, None).unwrap();
        assert_eq!(
            result
                .messages
                .iter()
                .map(|message| message.parts.clone())
                .collect::<Vec<_>>(),
            vec![
                vec![CanonicalMessagePart::Text("A\n ".into())],
                vec![CanonicalMessagePart::Text("B".into())],
                vec![CanonicalMessagePart::Text("Temporary".into())]
            ]
        );
        assert_eq!(result.sampling.unwrap().temperature, Some(0.3));
        let unsupported =
            serde_json::from_value::<Vec<RawPrompt>>(json!(["chat_history"])).unwrap();
        assert_eq!(
            assemble(&config, &unsupported, "", None, None)
                .unwrap_err()
                .code,
            "tavern_unsupported"
        );
    }
}
