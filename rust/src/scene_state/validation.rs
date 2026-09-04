use std::collections::HashSet;

use super::model::{CustomVariableValue, SceneState};

pub const MAX_FIELD_STRING_LENGTH: usize = 500;
pub const MAX_VARIABLE_KEY_LENGTH: usize = 64;
pub const MAX_PATCH_OPS: usize = 32;
pub const MAX_HELD_ITEMS: usize = 32;
pub const MAX_HELD_ITEM_LENGTH: usize = 100;
pub const MAX_VARIABLES: usize = 64;

pub const MAX_DELTA_VALENCE: i32 = 15;
pub const MAX_DELTA_AROUSAL: i32 = 20;
pub const MAX_DELTA_STRESS: i32 = 15;
pub const MAX_DELTA_CONTROL: i32 = 10;
pub const MAX_DELTA_OPENNESS: i32 = 10;

/// Normalizes path representations so "characters/<id>/action" and "characters.<id>.action"
/// both become "characters.<id>.action".
pub fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().trim_start_matches('/');
    trimmed.replace('/', ".")
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParsedPath<'a> {
    SceneField(&'a str),
    CharacterField {
        character_id: &'a str,
        field: &'a str,
    },
    Variable(&'a str),
}

pub fn parse_path(path: &str) -> Option<ParsedPath<'_>> {
    let parts: Vec<&str> = path.split('.').collect();
    match parts.as_slice() {
        ["scene", field] if is_valid_scene_field(field) => Some(ParsedPath::SceneField(field)),
        ["characters", char_id, field]
            if !char_id.is_empty() && is_valid_character_field(field) =>
        {
            Some(ParsedPath::CharacterField {
                character_id: char_id,
                field,
            })
        }
        ["variables", key] if is_valid_variable_key(key) => Some(ParsedPath::Variable(key)),
        _ => None,
    }
}

pub fn is_valid_scene_field(field: &str) -> bool {
    matches!(field, "location" | "time" | "weather" | "situation")
}

pub fn is_valid_character_field(field: &str) -> bool {
    matches!(
        field,
        "present"
            | "location"
            | "outfit"
            | "pose"
            | "action"
            | "expression"
            | "physical_state"
            | "mental_context"
            | "held_items"
    )
}

pub fn is_valid_variable_key(key: &str) -> bool {
    if key.is_empty() || key.len() > MAX_VARIABLE_KEY_LENGTH {
        return false;
    }
    key.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn is_path_locked(path: &str, locked_fields: &HashSet<String>) -> bool {
    let normalized = normalize_path(path);
    if locked_fields.contains(&normalized) {
        return true;
    }
    let parts = normalized.split('.').collect::<Vec<_>>();
    for prefix_len in 1..parts.len() {
        if locked_fields.contains(&parts[..prefix_len].join(".")) {
            return true;
        }
    }
    false
}

pub fn is_valid_affect_field(field: &str) -> bool {
    matches!(
        field,
        "valence" | "arousal" | "stress" | "control" | "openness"
    )
}

pub fn is_valid_lock_path(path: &str, allowed_character_ids: &[String]) -> bool {
    let normalized = normalize_path(path);
    let parts = normalized.split('.').collect::<Vec<_>>();
    match parts.as_slice() {
        ["scene", field] => is_valid_scene_field(field),
        ["variables", key] => is_valid_variable_key(key),
        ["characters", character_id] | ["characters", character_id, "affect"] => {
            allowed_character_ids.iter().any(|id| id == character_id)
        }
        ["characters", character_id, field] => {
            allowed_character_ids.iter().any(|id| id == character_id)
                && is_valid_character_field(field)
        }
        ["characters", character_id, "affect", field] => {
            allowed_character_ids.iter().any(|id| id == character_id)
                && is_valid_affect_field(field)
        }
        _ => false,
    }
}

pub fn validate_manual_state(
    state: &SceneState,
    allowed_character_ids: &[String],
) -> Result<(), String> {
    for (name, value) in [
        ("scene.location", state.scene.location.as_deref()),
        ("scene.time", state.scene.time.as_deref()),
        ("scene.weather", state.scene.weather.as_deref()),
        ("scene.situation", state.scene.situation.as_deref()),
    ] {
        validate_optional_string(name, value, MAX_FIELD_STRING_LENGTH)?;
    }

    for (character_id, character) in &state.characters {
        if !allowed_character_ids.iter().any(|id| id == character_id) {
            return Err(format!(
                "Character '{character_id}' is not part of the current scene."
            ));
        }
        for (name, value) in [
            ("location", character.location.as_deref()),
            ("outfit", character.outfit.as_deref()),
            ("pose", character.pose.as_deref()),
            ("action", character.action.as_deref()),
            ("expression", character.expression.as_deref()),
            ("physical_state", character.physical_state.as_deref()),
            ("mental_context", character.mental_context.as_deref()),
        ] {
            validate_optional_string(name, value, MAX_FIELD_STRING_LENGTH)?;
        }
        if character.held_items.len() > MAX_HELD_ITEMS {
            return Err(format!(
                "Character '{character_id}' exceeds the maximum of {MAX_HELD_ITEMS} held items."
            ));
        }
        for item in &character.held_items {
            validate_required_string("held item", item, MAX_HELD_ITEM_LENGTH)?;
        }
        if !(-100..=100).contains(&character.affect.valence)
            || !(0..=100).contains(&character.affect.arousal)
            || !(0..=100).contains(&character.affect.stress)
            || !(0..=100).contains(&character.affect.control)
            || !(0..=100).contains(&character.affect.openness)
        {
            return Err(format!(
                "Character '{character_id}' has affect values outside the supported range."
            ));
        }
    }

    if state.variables.len() > MAX_VARIABLES {
        return Err(format!(
            "Scene State exceeds the maximum of {MAX_VARIABLES} custom variables."
        ));
    }
    for (key, value) in &state.variables {
        if !is_valid_variable_key(key) {
            return Err(format!("Custom variable key '{key}' is invalid."));
        }
        match value {
            CustomVariableValue::String(value) => {
                validate_required_string(key, value, MAX_FIELD_STRING_LENGTH)?;
            }
            CustomVariableValue::Number(value) if !value.is_finite() => {
                return Err(format!("Custom variable '{key}' must be a finite number."));
            }
            CustomVariableValue::Bool(_)
            | CustomVariableValue::Integer(_)
            | CustomVariableValue::Number(_) => {}
        }
    }

    for path in &state.locked_fields {
        if !is_valid_lock_path(path, allowed_character_ids) {
            return Err(format!("Scene State lock path '{path}' is invalid."));
        }
    }

    Ok(())
}

fn validate_optional_string(name: &str, value: Option<&str>, max: usize) -> Result<(), String> {
    match value {
        Some(value) => validate_required_string(name, value, max),
        None => Ok(()),
    }
}

fn validate_required_string(name: &str, value: &str, max: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{name} cannot be empty."));
    }
    if value.chars().count() > max {
        return Err(format!("{name} exceeds the maximum length of {max}."));
    }
    Ok(())
}
