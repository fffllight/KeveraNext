use serde::{Deserialize, Serialize};

pub(crate) mod budget;
pub(crate) mod estimator;
pub(crate) mod interop_runtime;
pub(crate) mod tavern_input;
pub(crate) mod tavern_raw;

use crate::{
    context_projection::ProjectedConversation,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};

pub(crate) const DEFAULT_SYSTEM_PROMPT: &str = "You are a helpful assistant.";

/// Upper bound for in-chat injection depth (parse and UI clamp).
/// Matches the Chat Completion editor; assembly iterates entries, not depths.
pub(crate) const MAX_INJECTION_DEPTH: u32 = 9999;

/// Validates an in-chat injection depth on the write path so corrupted or
/// oversized values never reach the assembler.
pub(crate) fn validate_injection_depth(depth: u32) -> Result<(), crate::error::CoreError> {
    if depth > MAX_INJECTION_DEPTH {
        return Err(crate::error::CoreError::invalid_input(format!(
            "Injection depth must not exceed {MAX_INJECTION_DEPTH}."
        )));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExampleDialogueRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleDialogueTurn {
    pub role: ExampleDialogueRole,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterPrompt {
    pub name: String,
    pub definition: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonaPrompt {
    pub name: String,
    pub content: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptModuleRole {
    #[default]
    System,
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptModulePlacement {
    #[default]
    Relative,
    InChat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutEntryKind {
    Anchor,
    Module,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptLayoutEntry {
    pub entry_kind: LayoutEntryKind,
    pub entry_id: String,
    pub position: i64,
    pub enabled: bool,
}

fn default_injection_depth() -> u32 {
    4
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPromptModule {
    #[serde(default)]
    pub interop: Option<crate::preset::ModuleInterop>,
    pub id: String,
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub order: u32,
    #[serde(default)]
    pub role: PromptModuleRole,
    #[serde(default)]
    pub placement: PromptModulePlacement,
    #[serde(default = "default_injection_depth")]
    pub injection_depth: u32,
    #[serde(default)]
    pub triggers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    pub name: String,
    pub definition: String,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    pub card_image_asset_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Persona {
    pub id: String,
    pub name: String,
    pub content: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptPreset {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    pub scenario: String,
    pub example_dialogue: Vec<ExampleDialogueTurn>,
    pub custom_modules: Vec<CustomPromptModule>,
    pub layout: Vec<PromptLayoutEntry>,
    pub is_default: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptPresetSummary {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TavernWorldbook {
    pub before: String,
    pub after: String,
    pub depth: Vec<CustomPromptModule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptConfiguration {
    pub(crate) tavern_worldbook: Option<TavernWorldbook>,
    pub interop: Option<crate::preset::PresetRuntime>,
    pub card: Option<crate::preset::CardPromptFields>,
    pub generation_type: String,
    pub system_prompt: String,
    pub character: Option<CharacterPrompt>,
    pub persona: Option<PersonaPrompt>,
    pub scenario: String,
    pub scene_state: Option<String>,
    pub(crate) context_summary: Option<crate::storage::context_summary::ContextSummary>,
    pub scene_state_snapshot_id: Option<String>,
    pub scene_state_anchor_id: Option<String>,
    pub example_dialogue: Vec<ExampleDialogueTurn>,
    pub custom_modules: Vec<CustomPromptModule>,
    pub layout: Vec<PromptLayoutEntry>,
}

impl Default for PromptConfiguration {
    fn default() -> Self {
        Self {
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_owned(),
            character: None,
            persona: None,
            scenario: String::new(),
            tavern_worldbook: None,
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: Vec::new(),
            custom_modules: Vec::new(),
            layout: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PromptSource {
    System,
    Character,
    Persona,
    Scenario,
    SceneState {
        snapshot_id: Option<String>,
        anchor_message_id: Option<String>,
    },
    Custom {
        name: String,
    },
    ExampleDialogue,
    Conversation {
        message_id: String,
    },
    CurrentUser,
    ContextSummaryPending,
    ContextSummary {
        through_message_id: String,
        covered_message_count: usize,
        fingerprint: String,
    },
    HistoryTruncation {
        dropped_message_count: u32,
        dropped_estimated_tokens: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptInspectionEntry {
    pub role: CanonicalMessageRole,
    pub source: PromptSource,
    pub content: String,
}

#[derive(Clone, Debug)]
pub(crate) struct PromptAssembly {
    pub sampling: Option<crate::provider::SamplingParameters>,
    pub messages: Vec<CanonicalMessage>,
    pub inspection: Vec<PromptInspectionEntry>,
}

pub(crate) struct PromptAssembler;

pub(crate) fn sampling_parameters(
    configuration: &PromptConfiguration,
) -> Option<crate::provider::SamplingParameters> {
    configuration
        .interop
        .as_ref()
        .filter(|runtime| {
            runtime.apply_sampling
                && [
                    "temperature",
                    "top_p",
                    "frequency_penalty",
                    "presence_penalty",
                    "openai_max_tokens",
                ]
                .iter()
                .any(|key| runtime.settings.get(key).is_some())
        })
        .map(|runtime| crate::preset::sampling_parameters(&runtime.settings))
}

impl PromptAssembler {
    pub(crate) fn assemble(
        configuration: &PromptConfiguration,
        projected: ProjectedConversation,
        current_user_input: &str,
        trigger_context: Option<&str>,
        control_instruction: Option<&str>,
    ) -> Result<PromptAssembly, crate::error::CoreError> {
        let resolved = interop_runtime::resolve(configuration)?;
        let configuration = &resolved;
        let mut messages = Vec::new();
        let mut inspection = Vec::new();
        // An imported preset carries its own worldInfoBefore/After slots, so the
        // resolved modules already hold this text; the standalone blocks belong
        // to the native layout only.
        let native_worldbook = configuration
            .tavern_worldbook
            .as_ref()
            .filter(|_| configuration.interop.is_none());
        if let Some(worldbook) = native_worldbook {
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::Custom {
                    name: "world_info_before".into(),
                },
                &worldbook.before,
            );
        }
        let mut worldbook_after = native_worldbook.map(|worldbook| worldbook.after.as_str());

        let trigger_context = trigger_context
            .map(str::to_owned)
            .unwrap_or_else(|| trigger_text(&projected, current_user_input))
            .to_lowercase();

        let is_triggered = |m: &CustomPromptModule| -> bool {
            if let Some(meta) = &m.interop
                && !meta.generation_triggers.is_empty()
                && !meta
                    .generation_triggers
                    .contains(&configuration.generation_type)
            {
                return false;
            }
            // The scan's depth entries are not preset entries: the worldbook
            // decides whether they apply, so an imported preset cannot disable
            // them by not listing them.
            let scan_depth = configuration
                .tavern_worldbook
                .as_ref()
                .is_some_and(|worldbook| worldbook.depth.iter().any(|depth| depth.id == m.id));
            if configuration.interop.is_some()
                && !scan_depth
                && !configuration.layout.iter().any(|e| {
                    e.entry_kind == LayoutEntryKind::Module && e.entry_id == m.id && e.enabled
                })
            {
                return false;
            }
            if m.triggers.is_empty() {
                true
            } else {
                m.triggers.iter().any(|t| {
                    let needle = t.trim().to_lowercase();
                    !needle.is_empty() && trigger_context.contains(&needle)
                })
            }
        };

        let mut in_chat_modules: Vec<&CustomPromptModule> = configuration
            .custom_modules
            .iter()
            .filter(|m| {
                m.enabled
                    && !m.content.trim().is_empty()
                    && m.placement == PromptModulePlacement::InChat
                    && !configuration.layout.iter().any(|entry| {
                        entry.entry_kind == LayoutEntryKind::Module
                            && entry.entry_id == m.id
                            && !entry.enabled
                    })
                    && is_triggered(m)
            })
            .collect();
        // Prepared extension text has already run its macro passes. Keep it out
        // of interop_runtime::resolve, which expands ordinary preset modules.
        if let Some(worldbook) = &configuration.tavern_worldbook {
            in_chat_modules.extend(worldbook.depth.iter());
        }
        // Layout is the single ordering authority: rank in-chat modules by their
        // position in the sorted layout list, falling back to the legacy
        // (order, id) key for modules missing from the layout table.
        let layout_module_rank: std::collections::HashMap<&str, usize> = {
            let mut module_entries: Vec<&PromptLayoutEntry> = configuration
                .layout
                .iter()
                .filter(|entry| entry.entry_kind == LayoutEntryKind::Module)
                .collect();
            module_entries.sort_by_key(|entry| entry.position);
            module_entries
                .iter()
                .enumerate()
                .map(|(rank, entry)| (entry.entry_id.as_str(), rank))
                .collect()
        };
        let mut chat_messages: Vec<(CanonicalMessage, PromptSource)> = projected
            .messages
            .into_iter()
            .map(|m| {
                let source = match &m.source_message_id {
                    Some(id) => PromptSource::Conversation {
                        message_id: id.clone(),
                    },
                    None => PromptSource::Custom {
                        name: "chat_history_override".into(),
                    },
                };
                (m, source)
            })
            .collect();
        if !current_user_input.trim().is_empty() {
            chat_messages.push((
                CanonicalMessage {
                    name: None,
                    source_message_id: None,
                    role: CanonicalMessageRole::User,
                    parts: vec![CanonicalMessagePart::Text(current_user_input.to_owned())],
                },
                PromptSource::CurrentUser,
            ));
        }
        // Depth counts only original chat messages, including the current user turn.
        // Process insertion slots from oldest to newest; layout breaks ties.
        let chat_len = chat_messages.len();
        in_chat_modules.sort_by_key(|m| {
            let rank = layout_module_rank
                .get(m.id.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            let role_rank = match m.role {
                PromptModuleRole::Assistant => 0,
                PromptModuleRole::User => 1,
                PromptModuleRole::System => 2,
            };
            (
                chat_len.saturating_sub(m.injection_depth as usize),
                std::cmp::Reverse(m.injection_depth),
                m.interop
                    .as_ref()
                    .map_or(rank as i64, |i| i.injection_order),
                if m.interop.is_some() { role_rank } else { 0 },
                rank,
            )
        });
        let mut groups: Vec<(u32, Option<i64>, PromptModuleRole, String, String)> = Vec::new();
        for module in in_chat_modules {
            let order = module.interop.as_ref().map(|i| i.injection_order);
            if let Some(last) = groups.last_mut()
                && order.is_some()
                && (last.0, last.1, last.2) == (module.injection_depth, order, module.role)
            {
                last.3.push('\n');
                last.3.push_str(&module.content);
            } else {
                groups.push((
                    module.injection_depth,
                    order,
                    module.role,
                    module.content.clone(),
                    module.name.clone(),
                ));
            }
        }
        for (inserted, (depth, order, role, content, name)) in groups.into_iter().enumerate() {
            let content = if order.is_some() {
                content.trim().to_owned()
            } else {
                content
            };
            let role = match role {
                PromptModuleRole::System => CanonicalMessageRole::System,
                PromptModuleRole::User => CanonicalMessageRole::User,
                PromptModuleRole::Assistant => CanonicalMessageRole::Assistant,
            };
            let msg = CanonicalMessage {
                name: None,
                source_message_id: None,
                role,
                parts: vec![CanonicalMessagePart::Text(content)],
            };
            chat_messages.insert(
                chat_len.saturating_sub(depth as usize) + inserted,
                (msg, PromptSource::Custom { name }),
            );
        }

        if let Some(summary) = &configuration.context_summary {
            chat_messages.insert(
                0,
                (
                    CanonicalMessage {
                        name: None,
                        source_message_id: None,
                        role: CanonicalMessageRole::System,
                        parts: vec![CanonicalMessagePart::Text(summary.text.clone())],
                    },
                    PromptSource::ContextSummary {
                        through_message_id: summary.through_message_id.clone(),
                        covered_message_count: summary.covered_message_count,
                        fingerprint: summary.fingerprint.clone(),
                    },
                ),
            );
        }
        if configuration.layout.is_empty() && configuration.interop.is_none() {
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::System,
                &configuration.system_prompt,
            );
            if let Some(character) = &configuration.character {
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::Character,
                    &character.definition,
                );
            }
            if let Some(persona) = &configuration.persona {
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::Persona,
                    &persona.content,
                );
            }
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::Scenario,
                &configuration.scenario,
            );
            if let Some(scene_state) = &configuration.scene_state {
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::SceneState {
                        snapshot_id: configuration.scene_state_snapshot_id.clone(),
                        anchor_message_id: configuration.scene_state_anchor_id.clone(),
                    },
                    scene_state,
                );
            }

            let mut custom_modules = configuration.custom_modules.iter().collect::<Vec<_>>();
            custom_modules.sort_by_key(|module| (module.order, module.id.as_str()));
            for module in custom_modules {
                if !module.enabled
                    || module.placement != PromptModulePlacement::Relative
                    || !is_triggered(module)
                {
                    continue;
                }
                let source = PromptSource::Custom {
                    name: module.name.clone(),
                };
                let role = match module.role {
                    PromptModuleRole::System => CanonicalMessageRole::System,
                    PromptModuleRole::User => CanonicalMessageRole::User,
                    PromptModuleRole::Assistant => CanonicalMessageRole::Assistant,
                };
                if module.content.trim().is_empty() {
                    continue;
                }
                push_text_message(
                    &mut messages,
                    &mut inspection,
                    role,
                    source,
                    None,
                    module.content.clone(),
                );
            }

            if let Some(after) = worldbook_after.take() {
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::Custom {
                        name: "world_info_after".into(),
                    },
                    after,
                );
            }
            for turn in &configuration.example_dialogue {
                if turn.content.trim().is_empty() {
                    continue;
                }
                let role = match turn.role {
                    ExampleDialogueRole::User => CanonicalMessageRole::User,
                    ExampleDialogueRole::Assistant => CanonicalMessageRole::Assistant,
                };
                push_text_message(
                    &mut messages,
                    &mut inspection,
                    role,
                    PromptSource::ExampleDialogue,
                    None,
                    turn.content.clone(),
                );
            }

            for (msg, source) in chat_messages.drain(..) {
                inspection.push(PromptInspectionEntry {
                    role: msg.role,
                    source,
                    content: render_parts(&msg.parts),
                });
                messages.push(msg);
            }
        } else {
            let mut sorted_layout = configuration.layout.clone();
            sorted_layout.sort_by_key(|entry| entry.position);
            let has_explicit_scene_anchor = configuration.layout.iter().any(|entry| {
                entry.entry_kind == LayoutEntryKind::Anchor && entry.entry_id == "scene_state"
            });

            for entry in sorted_layout {
                if entry.entry_kind == LayoutEntryKind::Anchor && entry.entry_id == "scenario" {
                    if entry.enabled {
                        push_system_block(
                            &mut messages,
                            &mut inspection,
                            PromptSource::Scenario,
                            &configuration.scenario,
                        );
                    }
                    if !has_explicit_scene_anchor
                        && let Some(scene_state) = &configuration.scene_state
                    {
                        push_system_block(
                            &mut messages,
                            &mut inspection,
                            PromptSource::SceneState {
                                snapshot_id: configuration.scene_state_snapshot_id.clone(),
                                anchor_message_id: configuration.scene_state_anchor_id.clone(),
                            },
                            scene_state,
                        );
                    }
                    continue;
                }
                if !entry.enabled {
                    continue;
                }
                match entry.entry_kind {
                    LayoutEntryKind::Anchor => match entry.entry_id.as_str() {
                        "system" => {
                            push_system_block(
                                &mut messages,
                                &mut inspection,
                                PromptSource::System,
                                &configuration.system_prompt,
                            );
                        }
                        "character" => {
                            if let Some(character) = &configuration.character {
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::Character,
                                    &character.definition,
                                );
                            }
                        }
                        "persona" => {
                            if let Some(persona) = &configuration.persona {
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::Persona,
                                    &persona.content,
                                );
                            }
                        }
                        "scene_state" => {
                            if let Some(scene_state) = &configuration.scene_state {
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::SceneState {
                                        snapshot_id: configuration.scene_state_snapshot_id.clone(),
                                        anchor_message_id: configuration
                                            .scene_state_anchor_id
                                            .clone(),
                                    },
                                    scene_state,
                                );
                            }
                        }
                        "example_dialogue" => {
                            for turn in &configuration.example_dialogue {
                                if turn.content.trim().is_empty() {
                                    continue;
                                }
                                let role = match turn.role {
                                    ExampleDialogueRole::User => CanonicalMessageRole::User,
                                    ExampleDialogueRole::Assistant => {
                                        CanonicalMessageRole::Assistant
                                    }
                                };
                                push_text_message(
                                    &mut messages,
                                    &mut inspection,
                                    role,
                                    PromptSource::ExampleDialogue,
                                    None,
                                    turn.content.clone(),
                                );
                            }
                        }
                        "chat_history" => {
                            if let Some(after) = worldbook_after.take() {
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::Custom {
                                        name: "world_info_after".into(),
                                    },
                                    after,
                                );
                            }
                            for (msg, source) in chat_messages.drain(..) {
                                inspection.push(PromptInspectionEntry {
                                    role: msg.role,
                                    source,
                                    content: render_parts(&msg.parts),
                                });
                                messages.push(msg);
                            }
                        }
                        _ => {}
                    },
                    LayoutEntryKind::Module => {
                        if let Some(module) = configuration
                            .custom_modules
                            .iter()
                            .find(|m| m.id == entry.entry_id)
                        {
                            if !module.enabled
                                || module.placement != PromptModulePlacement::Relative
                                || !is_triggered(module)
                                || module.content.trim().is_empty()
                            {
                                continue;
                            }
                            let source = PromptSource::Custom {
                                name: module.name.clone(),
                            };
                            let role = match module.role {
                                PromptModuleRole::System => CanonicalMessageRole::System,
                                PromptModuleRole::User => CanonicalMessageRole::User,
                                PromptModuleRole::Assistant => CanonicalMessageRole::Assistant,
                            };
                            push_text_message(
                                &mut messages,
                                &mut inspection,
                                role,
                                source,
                                None,
                                module.content.clone(),
                            );
                        }
                    }
                }
            }
        }

        if configuration.interop.is_some() {
            chat_messages.clear();
        }
        if let Some(after) = worldbook_after.take() {
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::Custom {
                    name: "world_info_after".into(),
                },
                after,
            );
        }
        for (msg, source) in chat_messages {
            inspection.push(PromptInspectionEntry {
                role: msg.role,
                source,
                content: render_parts(&msg.parts),
            });
            messages.push(msg);
        }

        if let Some(instruction) = control_instruction {
            push_text_message(
                &mut messages,
                &mut inspection,
                CanonicalMessageRole::User,
                PromptSource::CurrentUser,
                None,
                instruction.to_owned(),
            );
        }

        Ok(PromptAssembly {
            sampling: sampling_parameters(configuration),
            messages,
            inspection,
        })
    }
}

pub(crate) fn trigger_text(projected: &ProjectedConversation, draft: &str) -> String {
    if !draft.trim().is_empty() {
        return draft.to_owned();
    }
    projected
        .messages
        .iter()
        .rev()
        .find(|m| m.role == CanonicalMessageRole::User)
        .map(|m| {
            m.parts
                .iter()
                .filter_map(|part| match part {
                    CanonicalMessagePart::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn push_system_block(
    messages: &mut Vec<CanonicalMessage>,
    inspection: &mut Vec<PromptInspectionEntry>,
    source: PromptSource,
    content: &str,
) {
    if content.trim().is_empty() {
        return;
    }
    push_text_message(
        messages,
        inspection,
        CanonicalMessageRole::System,
        source,
        None,
        content.to_owned(),
    );
}

fn push_text_message(
    messages: &mut Vec<CanonicalMessage>,
    inspection: &mut Vec<PromptInspectionEntry>,
    role: CanonicalMessageRole,
    source: PromptSource,
    source_message_id: Option<String>,
    content: String,
) {
    inspection.push(PromptInspectionEntry {
        role,
        source,
        content: content.clone(),
    });
    messages.push(CanonicalMessage {
        name: None,
        source_message_id,
        role,
        parts: vec![CanonicalMessagePart::Text(content)],
    });
}

fn render_parts(parts: &[CanonicalMessagePart]) -> String {
    let mut rendered = Vec::new();
    for part in parts {
        match part {
            CanonicalMessagePart::Text(text) => rendered.push(text.clone()),
            // Assembly never produces reasoning; it only exists inside a tool loop.
            CanonicalMessagePart::Reasoning(_) => {}
            CanonicalMessagePart::Image {
                asset_id,
                mime_type,
                width,
                height,
            } => {
                let dim_str = match (width, height) {
                    (Some(w), Some(h)) => format!("\ndimensions: {w}×{h}"),
                    _ => String::new(),
                };
                rendered.push(format!(
                    "[Image]\nasset_id: {asset_id}\nmime: {mime_type}{dim_str}"
                ));
            }
            CanonicalMessagePart::ToolCall(call) => rendered.push(format!(
                "Tool call {}: {}",
                call.name,
                serde_json::to_string(&call.arguments).unwrap_or_else(|_| "null".to_owned())
            )),
            CanonicalMessagePart::ToolResult { name, result, .. } => rendered.push(format!(
                "Tool result {name}: {}",
                serde_json::to_string(result).unwrap_or_else(|_| "null".to_owned())
            )),
        }
    }
    rendered.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(role: CanonicalMessageRole, value: &str) -> CanonicalMessage {
        CanonicalMessage {
            name: None,
            source_message_id: Some(format!("history-{value}")),
            role,
            parts: vec![CanonicalMessagePart::Text(value.to_owned())],
        }
    }

    #[test]
    fn assembly_order_is_deterministic_and_provider_neutral() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: "S".to_owned(),
            character: Some(CharacterPrompt {
                name: "Character title".to_owned(),
                definition: "C".to_owned(),
            }),
            persona: Some(PersonaPrompt {
                name: "Persona title".to_owned(),
                content: "P".to_owned(),
            }),
            scenario: "X".to_owned(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![
                ExampleDialogueTurn {
                    role: ExampleDialogueRole::User,
                    content: "Example user".to_owned(),
                },
                ExampleDialogueTurn {
                    role: ExampleDialogueRole::Assistant,
                    content: "Example assistant".to_owned(),
                },
            ],
            custom_modules: vec![
                CustomPromptModule {
                    interop: None,
                    id: "b".to_owned(),
                    name: "B".to_owned(),
                    content: "Custom B".to_owned(),
                    enabled: true,
                    order: 1,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec![],
                },
                CustomPromptModule {
                    interop: None,
                    id: "a".to_owned(),
                    name: "A".to_owned(),
                    content: "Custom A".to_owned(),
                    enabled: true,
                    order: 0,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec![],
                },
            ],
            layout: vec![],
        };
        let projected = ProjectedConversation {
            messages: vec![
                text(CanonicalMessageRole::User, "History user"),
                text(CanonicalMessageRole::Assistant, "History assistant"),
            ],
        };

        let assembly =
            PromptAssembler::assemble(&configuration, projected, "Current user", None, None)
                .unwrap();
        let contents = assembly
            .messages
            .iter()
            .map(|message| render_parts(&message.parts))
            .collect::<Vec<_>>();
        assert_eq!(
            contents,
            vec![
                "S",
                "C",
                "P",
                "X",
                "Custom A",
                "Custom B",
                "Example user",
                "Example assistant",
                "History user",
                "History assistant",
                "Current user",
            ]
        );
    }

    #[test]
    fn empty_and_disabled_blocks_do_not_create_messages() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: "  ".to_owned(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![ExampleDialogueTurn {
                role: ExampleDialogueRole::User,
                content: String::new(),
            }],
            custom_modules: vec![CustomPromptModule {
                interop: None,
                id: "off".to_owned(),
                name: "Off".to_owned(),
                content: "hidden".to_owned(),
                enabled: false,
                order: 0,
                role: PromptModuleRole::System,
                placement: PromptModulePlacement::Relative,
                injection_depth: 4,
                triggers: vec![],
            }],
            layout: vec![],
        };

        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "你好 👋\n日本語",
            None,
            None,
        )
        .unwrap();
        assert_eq!(assembly.messages.len(), 1);
        assert_eq!(
            assembly.messages[0].parts,
            vec![CanonicalMessagePart::Text("你好 👋\n日本語".to_owned())]
        );
    }

    #[test]
    fn image_parts_render_metadata_only_without_base64() {
        let configuration = PromptConfiguration::default();
        let projected = ProjectedConversation {
            messages: vec![CanonicalMessage {
                name: None,
                source_message_id: Some("msg-img-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![
                    CanonicalMessagePart::Text("Look at this:".to_owned()),
                    CanonicalMessagePart::Image {
                        asset_id: "asset-uuid-123".to_owned(),
                        mime_type: "image/jpeg".to_owned(),
                        width: Some(1920),
                        height: Some(1080),
                    },
                ],
            }],
        };
        let assembly =
            PromptAssembler::assemble(&configuration, projected, "", None, None).unwrap();
        let user_entry = assembly
            .inspection
            .iter()
            .find(|e| matches!(e.source, PromptSource::Conversation { ref message_id } if message_id == "msg-img-1"))
            .expect("conversation entry exists");

        assert!(user_entry.content.contains("Look at this:"));
        assert!(user_entry.content.contains("[Image]"));
        assert!(user_entry.content.contains("asset_id: asset-uuid-123"));
        assert!(user_entry.content.contains("mime: image/jpeg"));
        assert!(user_entry.content.contains("dimensions: 1920×1080"));
        // Absolute check: NO base64 or data URL
        assert!(!user_entry.content.contains("data:image/"));
        assert!(!user_entry.content.contains("base64"));
    }

    #[test]
    fn custom_layout_reorders_anchors_and_modules() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: "Sys".to_owned(),
            character: None,
            persona: None,
            scenario: "Scen".to_owned(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
                interop: None,
                id: "mod1".to_owned(),
                name: "Note".to_owned(),
                content: "Important note".to_owned(),
                enabled: true,
                order: 0,
                role: PromptModuleRole::System,
                placement: PromptModulePlacement::Relative,
                injection_depth: 4,
                triggers: vec![],
            }],
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "scenario".to_owned(),
                    position: 0,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "mod1".to_owned(),
                    position: 1,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "system".to_owned(),
                    position: 2,
                    enabled: true,
                },
            ],
        };

        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "input",
            None,
            None,
        )
        .unwrap();
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();

        assert_eq!(contents, vec!["Scen", "Important note", "Sys", "input",]);
    }

    #[test]
    fn custom_layout_injects_scene_state_when_scenario_is_disabled() {
        let configuration = PromptConfiguration {
            scenario: "Hidden scenario".to_owned(),
            scene_state: Some("Location: Library".to_owned()),
            scene_state_snapshot_id: Some("snapshot-1".to_owned()),
            scene_state_anchor_id: Some("assistant-1".to_owned()),
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "scenario".to_owned(),
                    position: 0,
                    enabled: false,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "chat_history".to_owned(),
                    position: 1,
                    enabled: true,
                },
            ],
            ..PromptConfiguration::default()
        };

        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation {
                messages: vec![text(CanonicalMessageRole::User, "History")],
            },
            "",
            None,
            None,
        )
        .unwrap();

        assert!(
            assembly
                .inspection
                .iter()
                .any(|entry| matches!(entry.source, PromptSource::SceneState { .. }))
        );
        assert!(
            !assembly
                .inspection
                .iter()
                .any(|entry| matches!(entry.source, PromptSource::Scenario))
        );
        assert_eq!(
            assembly
                .messages
                .iter()
                .map(|message| render_parts(&message.parts))
                .collect::<Vec<_>>(),
            vec!["Location: Library", "History"]
        );
    }

    #[test]
    fn module_roles_render_as_correct_canonical_roles() {
        let mut configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
                    interop: None,
                    id: "u".to_owned(),
                    name: "UserMod".to_owned(),
                    content: "user text".to_owned(),
                    enabled: true,
                    order: 0,
                    role: PromptModuleRole::User,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec![],
                },
                CustomPromptModule {
                    interop: None,
                    id: "a".to_owned(),
                    name: "AsstMod".to_owned(),
                    content: "assistant text".to_owned(),
                    enabled: true,
                    order: 1,
                    role: PromptModuleRole::Assistant,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec![],
                },
            ],
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "u".to_owned(),
                    position: 0,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "a".to_owned(),
                    position: 1,
                    enabled: true,
                },
            ],
        };

        for _ in 0..2 {
            let assembly = PromptAssembler::assemble(
                &configuration,
                ProjectedConversation { messages: vec![] },
                "",
                None,
                None,
            )
            .unwrap();
            assert_eq!(assembly.messages.len(), 2);
            assert_eq!(assembly.messages[0].role, CanonicalMessageRole::User);
            assert_eq!(assembly.messages[1].role, CanonicalMessageRole::Assistant);
            for (index, module) in configuration.custom_modules.iter().enumerate() {
                assert_eq!(
                    render_parts(&assembly.messages[index].parts),
                    module.content
                );
                assert_eq!(assembly.inspection[index].content, module.content);
                assert_eq!(
                    assembly.inspection[index].source,
                    PromptSource::Custom {
                        name: module.name.clone(),
                    }
                );
            }
            configuration.layout.clear();
        }
    }

    #[test]
    fn module_trigger_filtering() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
                    interop: None,
                    id: "t1".to_owned(),
                    name: "Sword Lore".to_owned(),
                    content: "Legendary blade".to_owned(),
                    enabled: true,
                    order: 0,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec!["sword".to_owned(), "blade".to_owned()],
                },
                CustomPromptModule {
                    interop: None,
                    id: "t2".to_owned(),
                    name: "Magic Lore".to_owned(),
                    content: "Spells and mana".to_owned(),
                    enabled: true,
                    order: 1,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::Relative,
                    injection_depth: 4,
                    triggers: vec!["magic".to_owned()],
                },
            ],
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "t1".to_owned(),
                    position: 0,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "t2".to_owned(),
                    position: 1,
                    enabled: true,
                },
            ],
        };

        let a1 = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "Draw your sword!",
            None,
            None,
        )
        .unwrap();
        let contents1 = a1
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();
        assert!(contents1.iter().any(|c| c.contains("Legendary blade")));
        assert!(!contents1.iter().any(|c| c.contains("Spells and mana")));

        let a2 = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "Hello there",
            None,
            None,
        )
        .unwrap();
        let contents2 = a2
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();
        assert!(!contents2.iter().any(|c| c.contains("Legendary blade")));
        assert!(!contents2.iter().any(|c| c.contains("Spells and mana")));
    }

    #[test]
    fn in_chat_injection_depth() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
                interop: None,
                id: "in_chat_1".to_owned(),
                name: "Reminder".to_owned(),
                content: "Stay in character".to_owned(),
                enabled: true,
                order: 0,
                role: PromptModuleRole::System,
                placement: PromptModulePlacement::InChat,
                injection_depth: 1,
                triggers: vec![],
            }],
            layout: vec![PromptLayoutEntry {
                entry_kind: LayoutEntryKind::Anchor,
                entry_id: "chat_history".to_owned(),
                position: 0,
                enabled: true,
            }],
        };

        let projected = ProjectedConversation {
            messages: vec![
                text(CanonicalMessageRole::User, "msg1"),
                text(CanonicalMessageRole::Assistant, "msg2"),
                text(CanonicalMessageRole::User, "msg3"),
            ],
        };

        let assembly =
            PromptAssembler::assemble(&configuration, projected, "msg4", None, None).unwrap();
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();

        assert_eq!(
            contents,
            vec!["msg1", "msg2", "msg3", "Stay in character", "msg4"]
        );
    }

    #[test]
    fn in_chat_injection_follows_layout_order_over_legacy_order() {
        // Legacy `order` puts module "z_first" after "a_second"; the layout
        // table is the single ordering authority and must win.
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
                    interop: None,
                    id: "z_first".to_owned(),
                    name: "ZFirst".to_owned(),
                    content: "Injected from ZFirst".to_owned(),
                    enabled: true,
                    order: 9,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::InChat,
                    injection_depth: 1,
                    triggers: vec![],
                },
                CustomPromptModule {
                    interop: None,
                    id: "a_second".to_owned(),
                    name: "ASecond".to_owned(),
                    content: "Injected from ASecond".to_owned(),
                    enabled: true,
                    order: 0,
                    role: PromptModuleRole::System,
                    placement: PromptModulePlacement::InChat,
                    injection_depth: 1,
                    triggers: vec![],
                },
            ],
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "system".to_owned(),
                    position: 0,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "z_first".to_owned(),
                    position: 1,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "a_second".to_owned(),
                    position: 2,
                    enabled: true,
                },
            ],
        };

        let projected = ProjectedConversation {
            messages: vec![
                text(CanonicalMessageRole::User, "msg1"),
                text(CanonicalMessageRole::Assistant, "msg2"),
            ],
        };

        let assembly =
            PromptAssembler::assemble(&configuration, projected, "", None, None).unwrap();
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();

        let z_index = contents
            .iter()
            .position(|c| c.contains("Injected from ZFirst"))
            .expect("ZFirst injected");
        let a_index = contents
            .iter()
            .position(|c| c.contains("Injected from ASecond"))
            .expect("ASecond injected");
        assert!(
            z_index < a_index,
            "layout position must beat legacy order: {contents:?}"
        );
    }

    #[test]
    fn trigger_matching_is_case_insensitive() {
        let configuration = PromptConfiguration {
            tavern_worldbook: None,
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
                interop: None,
                id: "trig".to_owned(),
                name: "Sword Lore".to_owned(),
                content: "Legendary blade".to_owned(),
                enabled: true,
                order: 0,
                role: PromptModuleRole::System,
                placement: PromptModulePlacement::Relative,
                injection_depth: 4,
                triggers: vec!["SWORD".to_owned()],
            }],
            layout: vec![],
        };

        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "Draw your sWoRd!",
            None,
            None,
        )
        .unwrap();
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();
        assert!(
            contents.iter().any(|c| c.contains("Legendary blade")),
            "uppercase trigger must match mixed-case input"
        );
    }

    fn injection(id: &str, depth: u32, order: u32) -> CustomPromptModule {
        CustomPromptModule {
            interop: None,
            id: id.into(),
            name: format!("Title {id}"),
            content: id.into(),
            enabled: true,
            order,
            role: PromptModuleRole::System,
            placement: PromptModulePlacement::InChat,
            injection_depth: depth,
            triggers: vec![],
        }
    }

    #[test]
    fn injection_depth_is_independent_of_other_modules_and_layout_order() {
        let mut configuration = PromptConfiguration {
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            custom_modules: vec![injection("A", 0, 0), injection("B", 2, 1)],
            ..Default::default()
        };
        for _ in 0..2 {
            let assembly = PromptAssembler::assemble(
                &configuration,
                ProjectedConversation {
                    messages: vec![
                        text(CanonicalMessageRole::User, "u1"),
                        text(CanonicalMessageRole::Assistant, "a1"),
                        text(CanonicalMessageRole::User, "u2"),
                        text(CanonicalMessageRole::Assistant, "a2"),
                    ],
                },
                "",
                None,
                None,
            )
            .unwrap();
            assert_eq!(
                assembly
                    .messages
                    .iter()
                    .map(|m| render_parts(&m.parts))
                    .collect::<Vec<_>>(),
                vec!["u1", "a1", "B", "u2", "a2", "A"]
            );
            configuration.custom_modules[0].order = 2;
        }
    }

    #[test]
    fn draft_and_persisted_input_have_identical_layout_and_injection_positions() {
        let mut post = injection("POST", 0, 0);
        post.placement = PromptModulePlacement::Relative;
        let configuration = PromptConfiguration {
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            custom_modules: vec![post, injection("DEPTH0", 0, 1)],
            layout: vec![
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "chat_history".into(),
                    position: 0,
                    enabled: true,
                },
                PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: "POST".into(),
                    position: 1,
                    enabled: true,
                },
            ],
            ..Default::default()
        };
        let preview = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation {
                messages: vec![text(CanonicalMessageRole::User, "old")],
            },
            "new",
            None,
            None,
        )
        .unwrap();
        let sent = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation {
                messages: vec![
                    text(CanonicalMessageRole::User, "old"),
                    text(CanonicalMessageRole::User, "new"),
                ],
            },
            "",
            None,
            None,
        )
        .unwrap();
        let actual = |a: &PromptAssembly| {
            a.messages
                .iter()
                .map(|m| (m.role, render_parts(&m.parts)))
                .collect::<Vec<_>>()
        };
        assert_eq!(actual(&preview), actual(&sent));
        assert_eq!(
            preview
                .messages
                .iter()
                .map(|m| render_parts(&m.parts))
                .collect::<Vec<_>>(),
            vec!["old", "new", "DEPTH0", "POST"]
        );
    }

    #[test]
    fn keyword_context_ignores_control_instructions_and_image_metadata_after_truncation() {
        let mut user_module = injection("USER_RULE", 0, 0);
        user_module.triggers = vec!["sword".into()];
        let mut control_module = injection("CONTROL_RULE", 0, 1);
        control_module.triggers = vec!["commentary".into(), "image".into()];
        let configuration = PromptConfiguration {
            interop: None,
            card: None,
            generation_type: "normal".into(),
            system_prompt: String::new(),
            custom_modules: vec![user_module, control_module],
            ..Default::default()
        };
        let mut user = text(CanonicalMessageRole::User, "Sword");
        user.parts.push(CanonicalMessagePart::Image {
            asset_id: "image".into(),
            mime_type: "image/png".into(),
            width: None,
            height: None,
        });
        let projected = ProjectedConversation {
            messages: vec![user, text(CanonicalMessageRole::Assistant, "Reply")],
        };
        let trigger = trigger_text(&projected, "");
        assert_eq!(trigger, "Sword");
        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "",
            Some(&trigger),
            Some("Do not add commentary."),
        )
        .unwrap();
        assert_eq!(
            assembly
                .messages
                .iter()
                .map(|m| render_parts(&m.parts))
                .collect::<Vec<_>>(),
            vec!["USER_RULE", "Do not add commentary."]
        );
    }
}
