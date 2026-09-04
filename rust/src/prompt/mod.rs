use serde::{Deserialize, Serialize};

pub(crate) mod budget;
pub(crate) mod estimator;

use crate::{
    context_projection::ProjectedConversation,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};

pub(crate) const DEFAULT_SYSTEM_PROMPT: &str = "You are a helpful assistant.";

/// Upper bound for in-chat injection depth (parse and UI clamp).
/// Deliberately a small constant instead of SillyTavern's 10000
/// (audit `docs/sillytavern_prompt_manager_audit.md` §16.2.6).
pub(crate) const MAX_INJECTION_DEPTH: u32 = 64;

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
pub struct PromptConfiguration {
    pub system_prompt: String,
    pub character: Option<CharacterPrompt>,
    pub persona: Option<PersonaPrompt>,
    pub scenario: String,
    pub scene_state: Option<String>,
    pub scene_state_snapshot_id: Option<String>,
    pub scene_state_anchor_id: Option<String>,
    pub example_dialogue: Vec<ExampleDialogueTurn>,
    pub custom_modules: Vec<CustomPromptModule>,
    pub layout: Vec<PromptLayoutEntry>,
}

impl Default for PromptConfiguration {
    fn default() -> Self {
        Self {
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_owned(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptAssembly {
    pub messages: Vec<CanonicalMessage>,
    pub inspection: Vec<PromptInspectionEntry>,
}

pub(crate) struct PromptAssembler;

impl PromptAssembler {
    pub(crate) fn assemble(
        configuration: &PromptConfiguration,
        projected: ProjectedConversation,
        current_user_input: &str,
    ) -> PromptAssembly {
        let mut messages = Vec::new();
        let mut inspection = Vec::new();

        let trigger_context = if !current_user_input.trim().is_empty() {
            current_user_input.trim().to_lowercase()
        } else if let Some(last) = projected.messages.last()
            && last.role == CanonicalMessageRole::User
        {
            render_parts(&last.parts).to_lowercase()
        } else {
            String::new()
        };

        let is_triggered = |m: &CustomPromptModule| -> bool {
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
                    && m.placement == PromptModulePlacement::InChat
                    && !configuration.layout.iter().any(|entry| {
                        entry.entry_kind == LayoutEntryKind::Module
                            && entry.entry_id == m.id
                            && !entry.enabled
                    })
                    && is_triggered(m)
            })
            .collect();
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
        in_chat_modules.sort_by_key(|m| {
            (
                layout_module_rank
                    .get(m.id.as_str())
                    .copied()
                    .unwrap_or(usize::MAX),
                m.order,
                m.id.as_str(),
            )
        });

        let mut chat_messages: Vec<(CanonicalMessage, Option<String>)> =
            projected.messages.into_iter().map(|m| (m, None)).collect();

        for module in in_chat_modules {
            let role = match module.role {
                PromptModuleRole::System => CanonicalMessageRole::System,
                PromptModuleRole::User => CanonicalMessageRole::User,
                PromptModuleRole::Assistant => CanonicalMessageRole::Assistant,
            };
            let content = format!(
                "[Custom Prompt: {}]\n{}",
                module.name.trim(),
                module.content
            );
            let injected_msg = CanonicalMessage {
                source_message_id: None,
                role,
                parts: vec![CanonicalMessagePart::Text(content)],
            };
            let n = chat_messages.len();
            let d = module.injection_depth as usize;
            let insert_idx = n.saturating_sub(d);
            chat_messages.insert(insert_idx, (injected_msg, Some(module.name.clone())));
        }

        if configuration.layout.is_empty() {
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::System,
                "System",
                &configuration.system_prompt,
            );
            if let Some(character) = &configuration.character {
                let label = if character.name.trim().is_empty() {
                    "Character".to_owned()
                } else {
                    format!("Character: {}", character.name.trim())
                };
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::Character,
                    &label,
                    &character.definition,
                );
            }
            if let Some(persona) = &configuration.persona {
                let label = if persona.name.trim().is_empty() {
                    "Persona".to_owned()
                } else {
                    format!("Persona: {}", persona.name.trim())
                };
                push_system_block(
                    &mut messages,
                    &mut inspection,
                    PromptSource::Persona,
                    &label,
                    &persona.content,
                );
            }
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::Scenario,
                "Scenario",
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
                    "Current Scene State",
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
                let label = format!("Custom Prompt: {}", module.name.trim());
                match module.role {
                    PromptModuleRole::System => {
                        push_system_block(
                            &mut messages,
                            &mut inspection,
                            source,
                            &label,
                            &module.content,
                        );
                    }
                    PromptModuleRole::User => {
                        push_text_message(
                            &mut messages,
                            &mut inspection,
                            CanonicalMessageRole::User,
                            source,
                            None,
                            format!("[{label}]\n{}", module.content),
                        );
                    }
                    PromptModuleRole::Assistant => {
                        push_text_message(
                            &mut messages,
                            &mut inspection,
                            CanonicalMessageRole::Assistant,
                            source,
                            None,
                            format!("[{label}]\n{}", module.content),
                        );
                    }
                }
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

            for (msg, custom_name) in chat_messages.drain(..) {
                let source = if let Some(name) = custom_name {
                    PromptSource::Custom { name }
                } else {
                    PromptSource::Conversation {
                        message_id: msg.source_message_id.clone().unwrap_or_default(),
                    }
                };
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
                            "Scenario",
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
                            "Current Scene State",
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
                                "System",
                                &configuration.system_prompt,
                            );
                        }
                        "character" => {
                            if let Some(character) = &configuration.character {
                                let label = if character.name.trim().is_empty() {
                                    "Character".to_owned()
                                } else {
                                    format!("Character: {}", character.name.trim())
                                };
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::Character,
                                    &label,
                                    &character.definition,
                                );
                            }
                        }
                        "persona" => {
                            if let Some(persona) = &configuration.persona {
                                let label = if persona.name.trim().is_empty() {
                                    "Persona".to_owned()
                                } else {
                                    format!("Persona: {}", persona.name.trim())
                                };
                                push_system_block(
                                    &mut messages,
                                    &mut inspection,
                                    PromptSource::Persona,
                                    &label,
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
                                    "Current Scene State",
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
                            for (msg, custom_name) in chat_messages.drain(..) {
                                let source = if let Some(name) = custom_name {
                                    PromptSource::Custom { name }
                                } else {
                                    PromptSource::Conversation {
                                        message_id: msg
                                            .source_message_id
                                            .clone()
                                            .unwrap_or_default(),
                                    }
                                };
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
                            let label = format!("Custom Prompt: {}", module.name.trim());
                            match module.role {
                                PromptModuleRole::System => {
                                    push_system_block(
                                        &mut messages,
                                        &mut inspection,
                                        source,
                                        &label,
                                        &module.content,
                                    );
                                }
                                PromptModuleRole::User => {
                                    push_text_message(
                                        &mut messages,
                                        &mut inspection,
                                        CanonicalMessageRole::User,
                                        source,
                                        None,
                                        format!("[{label}]\n{}", module.content),
                                    );
                                }
                                PromptModuleRole::Assistant => {
                                    push_text_message(
                                        &mut messages,
                                        &mut inspection,
                                        CanonicalMessageRole::Assistant,
                                        source,
                                        None,
                                        format!("[{label}]\n{}", module.content),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        for (msg, custom_name) in chat_messages {
            let source = if let Some(name) = custom_name {
                PromptSource::Custom { name }
            } else {
                PromptSource::Conversation {
                    message_id: msg.source_message_id.clone().unwrap_or_default(),
                }
            };
            inspection.push(PromptInspectionEntry {
                role: msg.role,
                source,
                content: render_parts(&msg.parts),
            });
            messages.push(msg);
        }

        if !current_user_input.trim().is_empty() {
            push_text_message(
                &mut messages,
                &mut inspection,
                CanonicalMessageRole::User,
                PromptSource::CurrentUser,
                None,
                current_user_input.to_owned(),
            );
        }

        PromptAssembly {
            messages,
            inspection,
        }
    }
}

fn push_system_block(
    messages: &mut Vec<CanonicalMessage>,
    inspection: &mut Vec<PromptInspectionEntry>,
    source: PromptSource,
    label: &str,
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
        format!("[{label}]\n{content}"),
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
            source_message_id: Some(format!("history-{value}")),
            role,
            parts: vec![CanonicalMessagePart::Text(value.to_owned())],
        }
    }

    #[test]
    fn assembly_order_is_deterministic_and_provider_neutral() {
        let configuration = PromptConfiguration {
            system_prompt: "S".to_owned(),
            character: Some(CharacterPrompt {
                name: String::new(),
                definition: "C".to_owned(),
            }),
            persona: Some(PersonaPrompt {
                name: String::new(),
                content: "P".to_owned(),
            }),
            scenario: "X".to_owned(),
            scene_state: None,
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

        let assembly = PromptAssembler::assemble(&configuration, projected, "Current user");
        let contents = assembly
            .messages
            .iter()
            .map(|message| render_parts(&message.parts))
            .collect::<Vec<_>>();
        assert_eq!(
            contents,
            vec![
                "[System]\nS",
                "[Character]\nC",
                "[Persona]\nP",
                "[Scenario]\nX",
                "[Custom Prompt: A]\nCustom A",
                "[Custom Prompt: B]\nCustom B",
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
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: "  ".to_owned(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![ExampleDialogueTurn {
                role: ExampleDialogueRole::User,
                content: String::new(),
            }],
            custom_modules: vec![CustomPromptModule {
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
        );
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
        let assembly = PromptAssembler::assemble(&configuration, projected, "");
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
            system_prompt: "Sys".to_owned(),
            character: None,
            persona: None,
            scenario: "Scen".to_owned(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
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
        );
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();

        assert_eq!(
            contents,
            vec![
                "[Scenario]\nScen",
                "[Custom Prompt: Note]\nImportant note",
                "[System]\nSys",
                "input",
            ]
        );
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
        );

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
            vec!["[Current Scene State]\nLocation: Library", "History"]
        );
    }

    #[test]
    fn module_roles_render_as_correct_canonical_roles() {
        let configuration = PromptConfiguration {
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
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

        let assembly = PromptAssembler::assemble(
            &configuration,
            ProjectedConversation { messages: vec![] },
            "",
        );
        assert_eq!(assembly.messages.len(), 2);
        assert_eq!(assembly.messages[0].role, CanonicalMessageRole::User);
        assert_eq!(assembly.messages[1].role, CanonicalMessageRole::Assistant);
    }

    #[test]
    fn module_trigger_filtering() {
        let configuration = PromptConfiguration {
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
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
        );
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
        );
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
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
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

        let assembly = PromptAssembler::assemble(&configuration, projected, "msg4");
        let contents = assembly
            .messages
            .iter()
            .map(|m| render_parts(&m.parts))
            .collect::<Vec<_>>();

        assert_eq!(
            contents,
            vec![
                "msg1",
                "msg2",
                "[Custom Prompt: Reminder]\nStay in character",
                "msg3",
                "msg4",
            ]
        );
    }

    #[test]
    fn in_chat_injection_follows_layout_order_over_legacy_order() {
        // Legacy `order` puts module "z_first" after "a_second"; the layout
        // table is the single ordering authority and must win.
        let configuration = PromptConfiguration {
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![
                CustomPromptModule {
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

        let assembly = PromptAssembler::assemble(&configuration, projected, "");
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
            system_prompt: String::new(),
            character: None,
            persona: None,
            scenario: String::new(),
            scene_state: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue: vec![],
            custom_modules: vec![CustomPromptModule {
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
        );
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
}
