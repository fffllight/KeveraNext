//! SillyTavern is a serialization boundary. Runtime state remains in prompt models.
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    error::CoreError,
    prompt::{CustomPromptModule, PromptModulePlacement, PromptModuleRole},
};

pub(crate) mod storage;
#[cfg(test)]
mod tests;

pub(crate) const MAX_PRESET_BYTES: usize = 10 * 1024 * 1024;
pub(crate) const GLOBAL_ORDER_ID: i64 = 100001;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleInterop {
    pub identifier: String,
    pub marker: bool,
    pub extension: bool,
    pub injection_order: i64,
    pub generation_triggers: Vec<String>,
    pub forbid_overrides: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetRuntime {
    pub settings: Value,
    pub apply_sampling: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardPromptFields {
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub mes_example: String,
    pub system_prompt: String,
    pub post_history_instructions: String,
    /// Nothing in the request renders this, but ST's eager field pass evaluates
    /// it, so a write macro inside the notes still has to apply.
    pub creator_notes: String,
    pub first_mes: String,
    pub alternate_greetings: Vec<String>,
}

impl CardPromptFields {
    pub fn from_data(data: &Value) -> Self {
        Self {
            description: string(data, "description"),
            personality: string(data, "personality"),
            scenario: string(data, "scenario"),
            mes_example: string(data, "mes_example"),
            system_prompt: string(data, "system_prompt"),
            post_history_instructions: string(data, "post_history_instructions"),
            creator_notes: {
                let notes = string(data, "creator_notes");
                if notes.is_empty() {
                    string(data, "creatorcomment")
                } else {
                    notes
                }
            },
            first_mes: string(data, "first_mes"),
            alternate_greetings: data
                .get("alternate_greetings")
                .and_then(Value::as_array)
                .map(|greetings| {
                    greetings
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatibilityWarning {
    pub code: String,
    pub context: String,
}

pub(crate) fn warning(
    warnings: &mut Vec<CompatibilityWarning>,
    code: &str,
    context: impl Into<String>,
) {
    if warnings.len() >= 128 {
        if warnings.len() == 128 {
            warnings.push(CompatibilityWarning {
                code: "interop_more_warnings".into(),
                context: "128".into(),
            });
        }
        return;
    }
    let item = CompatibilityWarning {
        code: code.into(),
        context: context.into(),
    };
    if !warnings.contains(&item) {
        warnings.push(item);
    }
}

pub(crate) struct ParsedPreset {
    pub name: String,
    pub raw: Value,
    pub modules: Vec<CustomPromptModule>,
    pub order: Vec<(String, bool)>,
    pub warnings: Vec<CompatibilityWarning>,
    pub can_import: bool,
}

pub(crate) fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn invalid(field: &str) -> CoreError {
    CoreError::invalid_input(format!("Invalid SillyTavern preset field: {field}"))
}

fn number(value: &Value, key: &str, default: u32) -> Result<u32, CoreError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_u64()
            .filter(|n| *n <= 9999)
            .map(|n| n as u32)
            .ok_or_else(|| invalid(key)),
    }
}

fn injection_order(value: &Value) -> Result<i64, CoreError> {
    match value.get("injection_order") {
        None | Some(Value::Null) => Ok(100),
        Some(v) => v.as_i64().ok_or_else(|| invalid("injection_order")),
    }
}

pub(crate) fn parse(bytes: &[u8], file_name: &str) -> Result<ParsedPreset, CoreError> {
    if bytes.len() > MAX_PRESET_BYTES {
        return Err(invalid("size"));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let raw: Value = serde_json::from_slice(bytes).map_err(|_| invalid("JSON"))?;
    let prompts = raw
        .get("prompts")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("prompts"))?;
    if prompts.len() > 4096 {
        return Err(invalid("prompts.length"));
    }
    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(file_name);
    let name = crate::card::import::sanitize_name(name.trim_end_matches(".json"));
    let mut warnings = Vec::new();
    let mut can_import = true;
    let candidates: Vec<&Value> = raw
        .get("prompt_order")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v.get("character_id").and_then(Value::as_i64) == Some(GLOBAL_ORDER_ID))
        .collect();
    let mut order = Vec::new();
    if candidates.len() != 1 {
        warning(
            &mut warnings,
            "preset_order_unresolved",
            format!("character_id=100001; matches={}", candidates.len()),
        );
        can_import = false;
    } else if let Some(entries) = candidates[0].get("order").and_then(Value::as_array) {
        let mut ids = HashSet::new();
        for entry in entries {
            let id = entry
                .get("identifier")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| invalid("order.identifier"))?;
            if !ids.insert(id) {
                return Err(invalid("order.duplicate_identifier"));
            }
            let enabled = match entry.get("enabled") {
                Some(Value::Bool(v)) => *v,
                None => {
                    warning(&mut warnings, "preset_missing_enabled", id);
                    false
                }
                _ => return Err(invalid("order.enabled")),
            };
            order.push((id.to_owned(), enabled));
        }
    } else {
        return Err(invalid("prompt_order.order"));
    }
    let mut ids = HashSet::new();
    let mut modules = Vec::new();
    for (position, p) in prompts.iter().enumerate() {
        let identifier = p
            .get("identifier")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("identifier"))?;
        if !ids.insert(identifier) {
            return Err(invalid("prompts.duplicate_identifier"));
        }
        for key in ["name", "content", "role"] {
            if p.get(key).is_some_and(|v| !v.is_null() && !v.is_string()) {
                return Err(invalid(key));
            }
        }
        for key in ["marker", "extension", "forbid_overrides", "system_prompt"] {
            if p.get(key).is_some_and(|v| !v.is_null() && !v.is_boolean()) {
                return Err(invalid(key));
            }
        }
        let role = match p.get("role").and_then(Value::as_str).unwrap_or("system") {
            "system" => PromptModuleRole::System,
            "user" => PromptModuleRole::User,
            "assistant" => PromptModuleRole::Assistant,
            _ => return Err(invalid("role")),
        };
        let placement = match number(p, "injection_position", 0)? {
            0 => PromptModulePlacement::Relative,
            1 => PromptModulePlacement::InChat,
            _ => return Err(invalid("injection_position")),
        };
        let generation_triggers = match p.get("injection_trigger") {
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("injection_trigger"))
                })
                .collect::<Result<Vec<_>, _>>()?,
            None | Some(Value::Null) => Vec::new(),
            _ => return Err(invalid("injection_trigger")),
        };
        for trigger in &generation_triggers {
            if !["normal", "continue", "swipe", "impersonate"].contains(&trigger.as_str()) {
                warning(&mut warnings, "preset_unsupported_trigger", trigger);
            }
        }
        let marker = p.get("marker").and_then(Value::as_bool).unwrap_or(false);
        let extension = p.get("extension").and_then(Value::as_bool).unwrap_or(false);
        if (marker || is_runtime_slot(identifier))
            && ![
                "charDescription",
                "charPersonality",
                "scenario",
                "personaDescription",
                "dialogueExamples",
                "chatHistory",
                "worldInfoBefore",
                "worldInfoAfter",
            ]
            .contains(&identifier)
        {
            warning(&mut warnings, "preset_inert_marker", identifier);
        }
        if marker
            && ["chatHistory", "dialogueExamples"].contains(&identifier)
            && placement == PromptModulePlacement::InChat
        {
            warning(&mut warnings, "preset_marker_relative", identifier);
        }
        if extension {
            warning(&mut warnings, "interop_extensions_inert", identifier);
        }
        if identifier == "dialogueExamples" {
            warning(&mut warnings, "preset_example_roles", identifier);
        }
        let content = string(p, "content");
        macro_warnings(&content, &mut warnings);
        modules.push(CustomPromptModule {
            id: identifier.to_owned(),
            name: p
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(identifier)
                .to_owned(),
            content,
            enabled: true,
            order: position as u32,
            role,
            placement,
            injection_depth: number(p, "injection_depth", 4)?,
            triggers: Vec::new(),
            interop: Some(ModuleInterop {
                identifier: identifier.to_owned(),
                marker,
                extension,
                injection_order: injection_order(p)?,
                generation_triggers,
                forbid_overrides: p
                    .get("forbid_overrides")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }),
        });
    }
    for (id, _) in &order {
        if !ids.contains(id.as_str()) {
            warning(&mut warnings, "preset_missing_definition", id);
            can_import = false;
        }
    }
    // Kevera executes only explicitly assigned slots; release may recreate absent source slots.
    for identifier in [
        "charDescription",
        "charPersonality",
        "scenario",
        "personaDescription",
    ] {
        if !order.iter().any(|(id, _)| id == identifier) {
            warning(&mut warnings, "preset_implicit_slot_omitted", identifier);
        }
    }
    // An explicitly empty order is valid and produces no implicit default prompts/history.
    settings_warnings(&raw, &mut warnings);
    if sampling(&raw).is_err() {
        warning(&mut warnings, "preset_sampling_invalid", "sampling");
    }
    Ok(ParsedPreset {
        name,
        raw,
        modules,
        order,
        warnings,
        can_import,
    })
}

pub(crate) fn macro_warnings(text: &str, warnings: &mut Vec<CompatibilityWarning>) {
    let mut tail = text;
    while let Some((_, after)) = tail.split_once("{{") {
        let Some((token, rest)) = after.split_once("}}") else {
            break;
        };
        if ![
            "char",
            "bot",
            "charifnotgroup",
            "user",
            "description",
            "personality",
            "scenario",
            "persona",
            "mesexamplesraw",
            "original",
            "newline",
            "trim",
            "noop",
        ]
        .contains(&token.to_ascii_lowercase().as_str())
        {
            // Report macro names, never user/private macro bodies.
            warning(
                warnings,
                "interop_unsupported_macro",
                token
                    .split("::")
                    .next()
                    .unwrap_or(token)
                    .chars()
                    .take(80)
                    .collect::<String>(),
            );
        }
        tail = rest;
    }
}

pub(crate) fn settings_warnings(raw: &Value, warnings: &mut Vec<CompatibilityWarning>) {
    let supported = [
        "name",
        "prompts",
        "prompt_order",
        "temperature",
        "top_p",
        "frequency_penalty",
        "presence_penalty",
        "openai_max_tokens",
        "scenario_format",
        "personality_format",
        "new_chat_prompt",
        "new_example_chat_prompt",
        "continue_prefill",
    ];
    if let Some(obj) = raw.as_object() {
        for (key, value) in obj {
            if !supported.contains(&key.as_str()) {
                warning(
                    warnings,
                    if key == "extensions" {
                        "interop_extensions_inert"
                    } else {
                        "preset_parameter_preserved"
                    },
                    key,
                );
            }
            if matches!(
                key.as_str(),
                "scenario_format"
                    | "personality_format"
                    | "new_chat_prompt"
                    | "new_example_chat_prompt"
            ) {
                if !value.is_string() {
                    warning(warnings, "preset_parameter_preserved", key);
                }
                if let Some(text) = value.as_str() {
                    macro_warnings(text, warnings);
                }
            }
        }
    }
    if raw.get("continue_prefill").and_then(Value::as_bool) == Some(true) {
        warning(warnings, "preset_continue_prefill", "continue_prefill");
    }
}

/// Only explicit sampling keys can leave this boundary; no imported endpoint or secret is applied.
pub(crate) fn sampling(raw: &Value) -> Result<Value, CoreError> {
    let mut result = json!({});
    for (key, min, max) in [
        ("temperature", 0.0, 2.0),
        ("top_p", 0.0, 1.0),
        ("frequency_penalty", -2.0, 2.0),
        ("presence_penalty", -2.0, 2.0),
    ] {
        if let Some(value) = raw.get(key) {
            let n = value
                .as_f64()
                .filter(|v| v.is_finite() && *v >= min && *v <= max)
                .ok_or_else(|| invalid(key))?;
            result[key] = json!(n);
        }
    }
    if let Some(value) = raw.get("openai_max_tokens") {
        let n = value
            .as_u64()
            .filter(|v| *v > 0 && *v <= 2_000_000)
            .ok_or_else(|| invalid("openai_max_tokens"))?;
        result["max_tokens"] = json!(n);
    }
    Ok(result)
}

pub(crate) fn scrub_private(raw: &mut Value) {
    if let Some(obj) = raw.as_object_mut() {
        // ST connection settings are not preset prompt data. Unknown extension objects remain opaque.
        obj.retain(|key, _| {
            ![
                "api_key",
                "api_keys",
                "api_url",
                "api_server",
                "reverse_proxy",
                "proxy_password",
                "custom_url",
                "custom_headers",
                "authorization",
                "password",
                "token",
                "access_token",
                "api_key_openai",
            ]
            .contains(&key.to_ascii_lowercase().as_str())
        });
    }
}

pub(crate) fn sampling_parameters(raw: &Value) -> crate::provider::SamplingParameters {
    crate::provider::SamplingParameters {
        temperature: raw["temperature"].as_f64(),
        top_p: raw["top_p"].as_f64(),
        frequency_penalty: raw["frequency_penalty"].as_f64(),
        presence_penalty: raw["presence_penalty"].as_f64(),
        max_output_tokens: raw["openai_max_tokens"].as_u64(),
    }
}

pub(crate) fn is_runtime_slot(identifier: &str) -> bool {
    [
        "charDescription",
        "charPersonality",
        "scenario",
        "personaDescription",
        "dialogueExamples",
        "chatHistory",
        "worldInfoBefore",
        "worldInfoAfter",
    ]
    .contains(&identifier)
}
