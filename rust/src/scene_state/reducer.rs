use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    model::{
        AffectDelta, AffectState, CharacterRuntimeState, CustomVariableValue, EnvironmentState,
        SceneState, SceneStateChange,
    },
    validation::{
        MAX_DELTA_AROUSAL, MAX_DELTA_CONTROL, MAX_DELTA_OPENNESS, MAX_DELTA_STRESS,
        MAX_DELTA_VALENCE, MAX_FIELD_STRING_LENGTH, MAX_HELD_ITEM_LENGTH, MAX_HELD_ITEMS,
        MAX_PATCH_OPS, MAX_VARIABLES, ParsedPath, is_path_locked, normalize_path, parse_path,
    },
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SceneStateOp {
    Set {
        path: String,
        value: Value,
    },
    Remove {
        path: String,
    },
    AffectDelta {
        character_id: String,
        delta: AffectDelta,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedOp {
    pub op_index: usize,
    pub path: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchResult {
    pub applied_count: usize,
    pub rejected: Vec<RejectedOp>,
}

pub fn apply_patch(
    state: &mut SceneState,
    ops: &[SceneStateOp],
    allowed_character_ids: Option<&[String]>,
) -> PatchResult {
    let mut result = PatchResult::default();

    for (index, op) in ops.iter().enumerate() {
        if index >= MAX_PATCH_OPS {
            result.rejected.push(RejectedOp {
                op_index: index,
                path: None,
                reason: format!("Exceeded maximum of {MAX_PATCH_OPS} ops per patch."),
            });
            continue;
        }

        match op {
            SceneStateOp::Set { path, value } => {
                let normalized = normalize_path(path);
                if is_path_locked(&normalized, &state.locked_fields) {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(normalized),
                        reason: "Field is locked against model edits.".to_owned(),
                    });
                    continue;
                }

                let Some(parsed) = parse_path(&normalized) else {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(normalized),
                        reason: "Unrecognized or disallowed field path.".to_owned(),
                    });
                    continue;
                };

                match parsed {
                    ParsedPath::SceneField(field) => {
                        match validated_string(value, MAX_FIELD_STRING_LENGTH) {
                            Ok(text) => {
                                apply_scene_field(&mut state.scene, field, Some(text));
                                result.applied_count += 1;
                            }
                            Err(reason) => result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized),
                                reason,
                            }),
                        }
                    }
                    ParsedPath::CharacterField {
                        character_id,
                        field,
                    } => {
                        if let Some(allowed) = allowed_character_ids
                            && !allowed.iter().any(|id| id == character_id)
                        {
                            result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized.clone()),
                                reason: format!(
                                    "Character '{character_id}' is not in this conversation."
                                ),
                            });
                            continue;
                        }
                        let mut next = state
                            .characters
                            .get(character_id)
                            .cloned()
                            .unwrap_or_default();
                        match apply_character_field(&mut next, field, value) {
                            Ok(()) => {
                                state.characters.insert(character_id.to_owned(), next);
                                result.applied_count += 1;
                            }
                            Err(reason) => result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized.clone()),
                                reason,
                            }),
                        }
                    }
                    ParsedPath::Variable(key) => {
                        if !state.variables.contains_key(key)
                            && state.variables.len() >= MAX_VARIABLES
                        {
                            result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized),
                                reason: format!(
                                    "Scene State already has the maximum of {MAX_VARIABLES} custom variables."
                                ),
                            });
                            continue;
                        }
                        match value_to_custom_variable(value) {
                            Ok(var_val) => {
                                state.variables.insert(key.to_owned(), var_val);
                                result.applied_count += 1;
                            }
                            Err(reason) => result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized),
                                reason,
                            }),
                        }
                    }
                }
            }
            SceneStateOp::Remove { path } => {
                let normalized = normalize_path(path);
                if is_path_locked(&normalized, &state.locked_fields) {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(normalized),
                        reason: "Field is locked against model edits.".to_owned(),
                    });
                    continue;
                }

                let Some(parsed) = parse_path(&normalized) else {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(normalized),
                        reason: "Unrecognized or disallowed field path.".to_owned(),
                    });
                    continue;
                };

                match parsed {
                    ParsedPath::SceneField(field) => {
                        apply_scene_field(&mut state.scene, field, None);
                        result.applied_count += 1;
                    }
                    ParsedPath::CharacterField {
                        character_id,
                        field,
                    } => {
                        if let Some(allowed) = allowed_character_ids
                            && !allowed.iter().any(|id| id == character_id)
                        {
                            result.rejected.push(RejectedOp {
                                op_index: index,
                                path: Some(normalized.clone()),
                                reason: format!(
                                    "Character '{character_id}' is not in this conversation."
                                ),
                            });
                            continue;
                        }
                        if let Some(char_state) = state.characters.get_mut(character_id) {
                            remove_character_field(char_state, field);
                            result.applied_count += 1;
                        }
                    }
                    ParsedPath::Variable(key) => {
                        state.variables.remove(key);
                        result.applied_count += 1;
                    }
                }
            }
            SceneStateOp::AffectDelta {
                character_id,
                delta,
            } => {
                let affect_lock_path = format!("characters.{character_id}.affect");
                let locked_dimension = [
                    ("valence", delta.valence.is_some()),
                    ("arousal", delta.arousal.is_some()),
                    ("stress", delta.stress.is_some()),
                    ("control", delta.control.is_some()),
                    ("openness", delta.openness.is_some()),
                ]
                .into_iter()
                .find(|(field, present)| {
                    *present
                        && is_path_locked(
                            &format!("{affect_lock_path}.{field}"),
                            &state.locked_fields,
                        )
                });
                if is_path_locked(&affect_lock_path, &state.locked_fields)
                    || locked_dimension.is_some()
                {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(
                            locked_dimension
                                .map(|(field, _)| format!("{affect_lock_path}.{field}"))
                                .unwrap_or(affect_lock_path),
                        ),
                        reason: "Affect field is locked against model edits.".to_owned(),
                    });
                    continue;
                }

                if let Some(allowed) = allowed_character_ids
                    && !allowed.iter().any(|id| id == character_id)
                {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(affect_lock_path),
                        reason: format!("Character '{character_id}' is not in this conversation."),
                    });
                    continue;
                }

                if delta.valence.is_none()
                    && delta.arousal.is_none()
                    && delta.stress.is_none()
                    && delta.control.is_none()
                    && delta.openness.is_none()
                {
                    result.rejected.push(RejectedOp {
                        op_index: index,
                        path: Some(affect_lock_path),
                        reason: "Affect delta must contain at least one dimension.".to_owned(),
                    });
                    continue;
                }

                let char_state = state.characters.entry(character_id.to_owned()).or_default();
                apply_affect_delta(&mut char_state.affect, delta);
                result.applied_count += 1;
            }
        }
    }

    result
}

fn apply_scene_field(scene: &mut EnvironmentState, field: &str, value: Option<String>) {
    match field {
        "location" => scene.location = value,
        "time" => scene.time = value,
        "weather" => scene.weather = value,
        "situation" => scene.situation = value,
        _ => {}
    }
}

fn apply_character_field(
    char_state: &mut CharacterRuntimeState,
    field: &str,
    value: &Value,
) -> Result<(), String> {
    match field {
        "present" => value
            .as_bool()
            .map(|present| char_state.present = present)
            .ok_or_else(|| "Field 'present' requires a boolean value.".to_owned()),
        "location" => {
            char_state.location = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "outfit" => {
            char_state.outfit = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "pose" => {
            char_state.pose = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "action" => {
            char_state.action = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "expression" => {
            char_state.expression = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "physical_state" => {
            char_state.physical_state = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "mental_context" => {
            char_state.mental_context = Some(validated_string(value, MAX_FIELD_STRING_LENGTH)?);
            Ok(())
        }
        "held_items" => {
            let items = if let Some(array) = value.as_array() {
                if array.len() > MAX_HELD_ITEMS {
                    return Err(format!(
                        "Field 'held_items' exceeds the maximum of {MAX_HELD_ITEMS} items."
                    ));
                }
                array
                    .iter()
                    .map(|item| validated_string(item, MAX_HELD_ITEM_LENGTH))
                    .collect::<Result<Vec<_>, _>>()?
            } else if let Some(s) = value.as_str() {
                let items = s
                    .split([',', ';', '、'])
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>();
                if items.len() > MAX_HELD_ITEMS {
                    return Err(format!(
                        "Field 'held_items' exceeds the maximum of {MAX_HELD_ITEMS} items."
                    ));
                }
                items
                    .into_iter()
                    .map(|item| validated_text(item, MAX_HELD_ITEM_LENGTH))
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                return Err("Field 'held_items' requires a string array.".to_owned());
            };
            char_state.held_items = items;
            Ok(())
        }
        _ => Err(format!("Field '{field}' is not editable.")),
    }
}

fn remove_character_field(char_state: &mut CharacterRuntimeState, field: &str) {
    match field {
        "present" => char_state.present = false,
        "location" => char_state.location = None,
        "outfit" => char_state.outfit = None,
        "pose" => char_state.pose = None,
        "action" => char_state.action = None,
        "expression" => char_state.expression = None,
        "physical_state" => char_state.physical_state = None,
        "mental_context" => char_state.mental_context = None,
        "held_items" => char_state.held_items.clear(),
        _ => {}
    }
}

pub fn apply_affect_delta(affect: &mut AffectState, delta: &AffectDelta) {
    if let Some(d) = delta.valence {
        let clamped = d.clamp(-MAX_DELTA_VALENCE, MAX_DELTA_VALENCE);
        affect.valence = (affect.valence + clamped).clamp(-100, 100);
    }
    if let Some(d) = delta.arousal {
        let clamped = d.clamp(-MAX_DELTA_AROUSAL, MAX_DELTA_AROUSAL);
        affect.arousal = (affect.arousal + clamped).clamp(0, 100);
    }
    if let Some(d) = delta.stress {
        let clamped = d.clamp(-MAX_DELTA_STRESS, MAX_DELTA_STRESS);
        affect.stress = (affect.stress + clamped).clamp(0, 100);
    }
    if let Some(d) = delta.control {
        let clamped = d.clamp(-MAX_DELTA_CONTROL, MAX_DELTA_CONTROL);
        affect.control = (affect.control + clamped).clamp(0, 100);
    }
    if let Some(d) = delta.openness {
        let clamped = d.clamp(-MAX_DELTA_OPENNESS, MAX_DELTA_OPENNESS);
        affect.openness = (affect.openness + clamped).clamp(0, 100);
    }
}

fn validated_string(value: &Value, max_len: usize) -> Result<String, String> {
    let text = value
        .as_str()
        .ok_or_else(|| "Value must be a string.".to_owned())?;
    validated_text(text, max_len)
}

fn validated_text(text: &str, max_len: usize) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("String value cannot be empty; use a remove operation instead.".to_owned());
    }
    if trimmed.chars().count() > max_len {
        return Err(format!(
            "String value exceeds the maximum length of {max_len}."
        ));
    }
    Ok(trimmed.to_owned())
}

fn value_to_custom_variable(value: &Value) -> Result<CustomVariableValue, String> {
    match value {
        Value::String(_) => {
            validated_string(value, MAX_FIELD_STRING_LENGTH).map(CustomVariableValue::String)
        }
        Value::Bool(b) => Ok(CustomVariableValue::Bool(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(CustomVariableValue::Integer(i))
            } else {
                n.as_f64()
                    .filter(|value| value.is_finite())
                    .map(CustomVariableValue::Number)
                    .ok_or_else(|| "Variable number must be finite.".to_owned())
            }
        }
        _ => Err(
            "Unsupported variable type; only string, bool, integer, and number are allowed."
                .to_owned(),
        ),
    }
}

pub fn compute_scene_state_diff(before: &SceneState, after: &SceneState) -> Vec<SceneStateChange> {
    let mut changes = Vec::new();

    // Scene diff
    diff_opt_str(
        &mut changes,
        "scene.location",
        "Location",
        before.scene.location.as_deref(),
        after.scene.location.as_deref(),
    );
    diff_opt_str(
        &mut changes,
        "scene.time",
        "Time",
        before.scene.time.as_deref(),
        after.scene.time.as_deref(),
    );
    diff_opt_str(
        &mut changes,
        "scene.weather",
        "Weather",
        before.scene.weather.as_deref(),
        after.scene.weather.as_deref(),
    );
    diff_opt_str(
        &mut changes,
        "scene.situation",
        "Situation",
        before.scene.situation.as_deref(),
        after.scene.situation.as_deref(),
    );

    // Characters diff
    let mut all_chars: Vec<&String> = before
        .characters
        .keys()
        .chain(after.characters.keys())
        .collect();
    all_chars.sort();
    all_chars.dedup();

    for char_id in all_chars {
        let b_char = before.characters.get(char_id);
        let a_char = after.characters.get(char_id);

        let b_pres = b_char.map(|c| c.present).unwrap_or(false);
        let a_pres = a_char.map(|c| c.present).unwrap_or(false);
        if b_pres != a_pres {
            changes.push(SceneStateChange {
                path: format!("characters.{char_id}.present"),
                label: format!("{char_id}.present"),
                old_value: b_pres.to_string(),
                new_value: a_pres.to_string(),
            });
        }

        let b_loc = b_char.and_then(|c| c.location.as_deref());
        let a_loc = a_char.and_then(|c| c.location.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.location"),
            &format!("{char_id}.location"),
            b_loc,
            a_loc,
        );

        let b_outfit = b_char.and_then(|c| c.outfit.as_deref());
        let a_outfit = a_char.and_then(|c| c.outfit.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.outfit"),
            &format!("{char_id}.outfit"),
            b_outfit,
            a_outfit,
        );

        let b_pose = b_char.and_then(|c| c.pose.as_deref());
        let a_pose = a_char.and_then(|c| c.pose.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.pose"),
            &format!("{char_id}.pose"),
            b_pose,
            a_pose,
        );

        let b_act = b_char.and_then(|c| c.action.as_deref());
        let a_act = a_char.and_then(|c| c.action.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.action"),
            &format!("{char_id}.action"),
            b_act,
            a_act,
        );

        let b_expr = b_char.and_then(|c| c.expression.as_deref());
        let a_expr = a_char.and_then(|c| c.expression.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.expression"),
            &format!("{char_id}.expression"),
            b_expr,
            a_expr,
        );

        let b_phys = b_char.and_then(|c| c.physical_state.as_deref());
        let a_phys = a_char.and_then(|c| c.physical_state.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.physical_state"),
            &format!("{char_id}.physical_state"),
            b_phys,
            a_phys,
        );

        let b_ment = b_char.and_then(|c| c.mental_context.as_deref());
        let a_ment = a_char.and_then(|c| c.mental_context.as_deref());
        diff_opt_str(
            &mut changes,
            &format!("characters.{char_id}.mental_context"),
            &format!("{char_id}.mental_context"),
            b_ment,
            a_ment,
        );

        let b_items = b_char.map(|c| c.held_items.join(", ")).unwrap_or_default();
        let a_items = a_char.map(|c| c.held_items.join(", ")).unwrap_or_default();
        if b_items != a_items {
            changes.push(SceneStateChange {
                path: format!("characters.{char_id}.held_items"),
                label: format!("{char_id}.held_items"),
                old_value: b_items,
                new_value: a_items,
            });
        }

        // Affect diff
        let b_affect = b_char.map(|c| c.affect).unwrap_or_default();
        let a_affect = a_char.map(|c| c.affect).unwrap_or_default();
        if b_affect != a_affect {
            if b_affect.valence != a_affect.valence {
                changes.push(SceneStateChange {
                    path: format!("characters.{char_id}.affect.valence"),
                    label: format!("{char_id}.valence"),
                    old_value: b_affect.valence.to_string(),
                    new_value: a_affect.valence.to_string(),
                });
            }
            if b_affect.stress != a_affect.stress {
                changes.push(SceneStateChange {
                    path: format!("characters.{char_id}.affect.stress"),
                    label: format!("{char_id}.stress"),
                    old_value: b_affect.stress.to_string(),
                    new_value: a_affect.stress.to_string(),
                });
            }
            if b_affect.arousal != a_affect.arousal {
                changes.push(SceneStateChange {
                    path: format!("characters.{char_id}.affect.arousal"),
                    label: format!("{char_id}.arousal"),
                    old_value: b_affect.arousal.to_string(),
                    new_value: a_affect.arousal.to_string(),
                });
            }
            if b_affect.control != a_affect.control {
                changes.push(SceneStateChange {
                    path: format!("characters.{char_id}.affect.control"),
                    label: format!("{char_id}.control"),
                    old_value: b_affect.control.to_string(),
                    new_value: a_affect.control.to_string(),
                });
            }
            if b_affect.openness != a_affect.openness {
                changes.push(SceneStateChange {
                    path: format!("characters.{char_id}.affect.openness"),
                    label: format!("{char_id}.openness"),
                    old_value: b_affect.openness.to_string(),
                    new_value: a_affect.openness.to_string(),
                });
            }
        }
    }

    // Variables diff
    let mut all_vars: Vec<&String> = before
        .variables
        .keys()
        .chain(after.variables.keys())
        .collect();
    all_vars.sort();
    all_vars.dedup();

    for var_key in all_vars {
        let b_val = before.variables.get(var_key);
        let a_val = after.variables.get(var_key);
        if b_val != a_val {
            changes.push(SceneStateChange {
                path: format!("variables.{var_key}"),
                label: var_key.clone(),
                old_value: b_val
                    .map(|v| v.to_display_string())
                    .unwrap_or_else(|| "(none)".to_owned()),
                new_value: a_val
                    .map(|v| v.to_display_string())
                    .unwrap_or_else(|| "(none)".to_owned()),
            });
        }
    }

    changes
}

fn diff_opt_str(
    changes: &mut Vec<SceneStateChange>,
    path: &str,
    label: &str,
    old: Option<&str>,
    new: Option<&str>,
) {
    let old_val = old.unwrap_or("").trim();
    let new_val = new.unwrap_or("").trim();
    if old_val != new_val {
        changes.push(SceneStateChange {
            path: path.to_owned(),
            label: label.to_owned(),
            old_value: if old_val.is_empty() {
                "(none)".to_owned()
            } else {
                old_val.to_owned()
            },
            new_value: if new_val.is_empty() {
                "(none)".to_owned()
            } else {
                new_val.to_owned()
            },
        });
    }
}
