use serde::{Deserialize, Serialize};

use crate::{
    context_projection::ProjectedConversation,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};

pub(crate) const DEFAULT_SYSTEM_PROMPT: &str = "You are a helpful assistant.";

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPromptModule {
    pub id: String,
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub order: u32,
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
    pub example_dialogue: Vec<ExampleDialogueTurn>,
    pub custom_modules: Vec<CustomPromptModule>,
}

impl Default for PromptConfiguration {
    fn default() -> Self {
        Self {
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_owned(),
            character: None,
            persona: None,
            scenario: String::new(),
            example_dialogue: Vec::new(),
            custom_modules: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PromptSource {
    System,
    Character,
    Persona,
    Scenario,
    Custom { name: String },
    ExampleDialogue,
    Conversation { message_id: String },
    CurrentUser,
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

        let mut custom_modules = configuration.custom_modules.iter().collect::<Vec<_>>();
        custom_modules.sort_by_key(|module| (module.order, module.id.as_str()));
        for module in custom_modules {
            if !module.enabled {
                continue;
            }
            push_system_block(
                &mut messages,
                &mut inspection,
                PromptSource::Custom {
                    name: module.name.clone(),
                },
                &format!("Custom Prompt: {}", module.name.trim()),
                &module.content,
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

        for message in projected.messages {
            let source = PromptSource::Conversation {
                message_id: message.source_message_id.clone().unwrap_or_default(),
            };
            inspection.push(PromptInspectionEntry {
                role: message.role,
                source,
                content: render_parts(&message.parts),
            });
            messages.push(message);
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
                },
                CustomPromptModule {
                    id: "a".to_owned(),
                    name: "A".to_owned(),
                    content: "Custom A".to_owned(),
                    enabled: true,
                    order: 0,
                },
            ],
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
            }],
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
}
