//! Resolves external slots/macros into the existing assembly inputs at generation time.
use super::*;
use crate::error::CoreError;
use crate::preset::{CardPromptFields, string};

pub(super) fn resolve(input: &PromptConfiguration) -> Result<PromptConfiguration, CoreError> {
    let mut config = input.clone();
    let card = config.card.clone().unwrap_or_else(|| CardPromptFields {
        description: config
            .character
            .as_ref()
            .map(|c| c.definition.clone())
            .unwrap_or_default(),
        ..Default::default()
    });
    let expanded_bytes = std::cell::Cell::new(0usize);
    let expand = |text: &str, original: &str| {
        let value = expand(text, input, &card, original)?;
        let total = expanded_bytes.get().saturating_add(value.len());
        if total > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        expanded_bytes.set(total);
        Ok(value)
    };
    if let Some(runtime) = &input.interop {
        let settings = &runtime.settings;
        let mut examples = Vec::new();
        let examples_active = config.custom_modules.iter().any(|m| {
            m.interop.as_ref().is_some_and(|i| {
                i.identifier == "dialogueExamples"
                    && (i.generation_triggers.is_empty()
                        || i.generation_triggers.contains(&config.generation_type))
            }) && m.enabled
                && config
                    .layout
                    .iter()
                    .any(|e| e.entry_id == m.id && e.enabled)
        });
        for block in crate::card::parse::parse_mes_example(
            if examples_active {
                &card.mes_example
            } else {
                ""
            },
            config
                .character
                .as_ref()
                .map(|c| c.name.as_str())
                .unwrap_or(""),
        ) {
            let separator = string(settings, "new_example_chat_prompt");
            if !separator.is_empty() {
                // Example separators are explicit preset text, not generated labels.
                examples.push((CanonicalMessageRole::System, expand(&separator, "")?));
            }
            for (role, content) in block.turns {
                examples.push((
                    match role {
                        crate::card::model::ExampleRole::User => CanonicalMessageRole::User,
                        crate::card::model::ExampleRole::Character => {
                            CanonicalMessageRole::Assistant
                        }
                    },
                    expand(&content, "")?,
                ));
            }
        }
        // Dialogue examples may contain explicit system separators. Represent them as
        // ordinary modules in the same layout, preserving the existing assembler.
        let mut extra_modules = Vec::new();
        // The worldbook scan runs before the layout resolves, so these two slots
        // receive text the shared ST scan already expanded. Expanding it again
        // would repeat non-idempotent entry macros.
        let worldbook = config.tavern_worldbook.clone().unwrap_or(TavernWorldbook {
            before: String::new(),
            after: String::new(),
            depth: Vec::new(),
        });
        let mut new_layout = Vec::new();
        let mut deferred_slots = Vec::new();
        let mut ordered = config.layout.clone();
        ordered.sort_by_key(|e| e.position);
        for entry in &ordered {
            let Some(m) = config
                .custom_modules
                .iter_mut()
                .find(|m| m.id == entry.entry_id)
            else {
                new_layout.push(entry.clone());
                continue;
            };
            let Some(meta) = m.interop.clone() else {
                if entry.enabled && m.enabled {
                    m.content = expand(&m.content, "")?;
                }
                new_layout.push(entry.clone());
                continue;
            };
            let active = entry.enabled && m.enabled;
            let triggered = meta.generation_triggers.is_empty()
                || meta.generation_triggers.contains(&config.generation_type);
            if !active {
                m.enabled = false;
                new_layout.push(entry.clone());
                continue;
            }
            let source_rank = [
                "worldInfoBefore",
                "worldInfoAfter",
                "charDescription",
                "charPersonality",
                "scenario",
                "personaDescription",
            ]
            .iter()
            .position(|id| *id == meta.identifier);
            let deferred = source_rank.filter(|_| !triggered);
            if !triggered {
                if deferred.is_some() {
                    // Release recreates these source slots after filtering the collection,
                    // using default role/placement and appending them in source order.
                    m.role = PromptModuleRole::System;
                    m.placement = PromptModulePlacement::Relative;
                } else if meta.identifier != "main"
                    || meta.forbid_overrides
                    || card.system_prompt.is_empty()
                {
                    m.enabled = false;
                    new_layout.push(entry.clone());
                    continue;
                }
                m.interop.as_mut().unwrap().generation_triggers.clear();
            }
            let slot = meta.marker || crate::preset::is_runtime_slot(&meta.identifier);
            if slot && meta.identifier == "chatHistory" {
                let separator = expand(&string(settings, "new_chat_prompt"), "")?;
                if active && !separator.is_empty() {
                    let mut separator_module = m.clone();
                    separator_module.id = format!("{}:separator", m.id);
                    separator_module.content = separator;
                    separator_module.placement = PromptModulePlacement::Relative;
                    separator_module.interop = None;
                    new_layout.push(PromptLayoutEntry {
                        entry_kind: LayoutEntryKind::Module,
                        entry_id: separator_module.id.clone(),
                        position: 0,
                        enabled: true,
                    });
                    extra_modules.push(separator_module);
                }
                new_layout.push(PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Anchor,
                    entry_id: "chat_history".into(),
                    position: 0,
                    enabled: active,
                });
                m.enabled = false;
            } else if slot && meta.identifier == "dialogueExamples" {
                for (i, (role, content)) in examples.iter().enumerate() {
                    let mut example = m.clone();
                    example.id = format!("{}:example:{i}", m.id);
                    example.content = content.clone();
                    example.placement = PromptModulePlacement::Relative;
                    example.interop = None;
                    example.role = match role {
                        CanonicalMessageRole::User => PromptModuleRole::User,
                        CanonicalMessageRole::Assistant => PromptModuleRole::Assistant,
                        _ => PromptModuleRole::System,
                    };
                    new_layout.push(PromptLayoutEntry {
                        entry_kind: LayoutEntryKind::Module,
                        entry_id: example.id.clone(),
                        position: 0,
                        enabled: active,
                    });
                    extra_modules.push(example);
                }
                m.enabled = false;
            } else {
                if meta.extension {
                    m.content.clear();
                } else if slot {
                    m.content = match meta.identifier.as_str() {
                        "charDescription" => expand(&card.description, "")?,
                        "charPersonality" => {
                            formatted(settings, "personality_format", &card.personality, &expand)?
                        }
                        "scenario" => {
                            formatted(settings, "scenario_format", &card.scenario, &expand)?
                        }
                        "personaDescription" => expand(
                            config
                                .persona
                                .as_ref()
                                .map(|p| p.content.as_str())
                                .unwrap_or(""),
                            "",
                        )?,
                        // ST substitutes the scan's blocks into these preset
                        // slots; an imported preset that dropped them keeps the
                        // worldbook out of the request, exactly as it does there.
                        "worldInfoBefore" => worldbook.before.clone(),
                        "worldInfoAfter" => worldbook.after.clone(),
                        _ => String::new(),
                    };
                } else {
                    let original = if triggered {
                        expand(&m.content, "")?
                    } else {
                        String::new()
                    };
                    let override_text = match meta.identifier.as_str() {
                        "main" => card.system_prompt.as_str(),
                        "jailbreak" => card.post_history_instructions.as_str(),
                        _ => "",
                    };
                    m.content = if !meta.forbid_overrides && !override_text.is_empty() {
                        expand(override_text, &original)?
                    } else {
                        original
                    };
                }
                if let Some(rank) = deferred {
                    deferred_slots.push((rank, entry.clone()));
                } else {
                    new_layout.push(entry.clone());
                }
            }
        }
        deferred_slots.sort_by_key(|(rank, _)| *rank);
        new_layout.extend(deferred_slots.into_iter().map(|(_, entry)| entry));
        for (i, entry) in new_layout.iter_mut().enumerate() {
            entry.position = i as i64;
        }
        config.layout = new_layout;
        config.custom_modules.extend(extra_modules);
    } else {
        let original = expand(&config.system_prompt, "")?;
        config.system_prompt = if card.system_prompt.is_empty() {
            original
        } else {
            expand(&card.system_prompt, &original)?
        };
        if let Some(character) = config.character.as_mut() {
            character.definition = expand(
                &[
                    card.description.as_str(),
                    card.personality.as_str(),
                    card.scenario.as_str(),
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
                "",
            )?;
        }
        if let Some(persona) = config.persona.as_mut() {
            persona.content = expand(&persona.content, "")?;
        }
        config.scenario = expand(&config.scenario, "")?;
        for m in &mut config.custom_modules {
            if m.enabled {
                m.content = expand(&m.content, "")?;
            }
        }
        for e in &mut config.example_dialogue {
            e.content = expand(&e.content, "")?;
        }
        if !card.post_history_instructions.is_empty() {
            let id = "card_post_history".to_owned();
            config.custom_modules.push(CustomPromptModule {
                id: id.clone(),
                name: id.clone(),
                content: expand(&card.post_history_instructions, "")?,
                enabled: true,
                order: u32::MAX,
                role: PromptModuleRole::System,
                placement: PromptModulePlacement::InChat,
                injection_depth: 0,
                triggers: vec![],
                interop: None,
            });
            if !config.layout.is_empty() {
                config.layout.push(PromptLayoutEntry {
                    entry_kind: LayoutEntryKind::Module,
                    entry_id: id,
                    position: config.layout.len() as i64,
                    enabled: true,
                });
            }
        }
    }
    Ok(config)
}

fn formatted(
    settings: &serde_json::Value,
    key: &str,
    value: &str,
    expand: &impl Fn(&str, &str) -> Result<String, CoreError>,
) -> Result<String, CoreError> {
    if value.is_empty() {
        return Ok(String::new());
    }
    let format = string(settings, key);
    expand(if format.is_empty() { value } else { &format }, "")
}

pub(crate) fn expand(
    text: &str,
    config: &PromptConfiguration,
    card: &CardPromptFields,
    original: &str,
) -> Result<String, CoreError> {
    if text.len() > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    let character = config
        .character
        .as_ref()
        .map(|c| c.name.as_str())
        .unwrap_or("Assistant");
    let user = config
        .persona
        .as_ref()
        .map(|p| p.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("User");
    let mut out = String::new();
    let mut tail = text;
    while let Some((prefix, after)) = tail.split_once("{{") {
        append(&mut out, prefix)?;
        let Some((token, rest)) = after.split_once("}}") else {
            append(&mut out, "{{")?;
            append(&mut out, after)?;
            return Ok(out);
        };
        let lower = token.to_ascii_lowercase();
        let value = match lower.as_str() {
            "char" | "bot" | "charifnotgroup" => Some(character),
            "user" => Some(user),
            "description" => Some(card.description.as_str()),
            "personality" => Some(card.personality.as_str()),
            "scenario" => Some(card.scenario.as_str()),
            "persona" => Some(
                config
                    .persona
                    .as_ref()
                    .map(|p| p.content.as_str())
                    .unwrap_or(""),
            ),
            "mesexamplesraw" => Some(card.mes_example.as_str()),
            "original" => Some(original),
            "newline" => Some("\n"),
            "noop" => Some(""),
            "trim" => {
                let len = out.trim_end_matches(['\r', '\n']).len();
                out.truncate(len);
                tail = rest.trim_start_matches(['\r', '\n']);
                continue;
            }
            _ => None,
        };
        if let Some(value) = value {
            append(&mut out, value)?;
        } else {
            append(&mut out, "{{")?;
            append(&mut out, token)?;
            append(&mut out, "}}")?;
        }
        tail = rest;
    }
    append(&mut out, tail)?;
    Ok(out)
}

fn append(out: &mut String, text: &str) -> Result<(), CoreError> {
    if out.len().saturating_add(text.len()) > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    out.push_str(text);
    Ok(())
}
