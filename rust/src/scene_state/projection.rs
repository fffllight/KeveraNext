use std::collections::HashMap;

use super::model::{AffectState, CharacterRuntimeState, EnvironmentState, SceneState};

pub fn project_affect_to_natural_language(affect: &AffectState) -> String {
    let mut descriptors = Vec::new();

    // valence (-100..=100)
    if affect.valence <= -50 {
        descriptors.push("very negative");
    } else if affect.valence < -15 {
        descriptors.push("negative");
    } else if affect.valence > 50 {
        descriptors.push("very positive");
    } else if affect.valence > 15 {
        descriptors.push("positive");
    }

    // stress (0..=100)
    if affect.stress > 65 {
        descriptors.push("tense");
    } else if affect.stress < 25 {
        descriptors.push("relaxed");
    }

    // arousal (0..=100)
    if affect.arousal > 65 {
        descriptors.push("highly aroused");
    } else if affect.arousal < 25 {
        descriptors.push("calm");
    }

    // control (0..=100)
    if affect.control > 65 {
        descriptors.push("controlled");
    } else if affect.control < 35 {
        descriptors.push("uninhibited");
    }

    // openness (0..=100)
    if affect.openness > 65 {
        descriptors.push("open");
    } else if affect.openness < 35 {
        descriptors.push("guarded");
    }

    if descriptors.is_empty() {
        "neutral".to_owned()
    } else {
        descriptors.join(", ")
    }
}

pub fn project_to_prompt(state: &SceneState, character_names: &HashMap<String, String>) -> String {
    if state.is_empty() {
        return String::new();
    }

    let mut sections = Vec::new();

    // Scene section
    if !state.scene.is_empty() {
        let mut scene_lines = vec!["Scene".to_owned()];
        format_scene_section(&state.scene, &mut scene_lines);
        sections.push(scene_lines.join("\n"));
    }

    // Characters sections
    let mut sorted_char_ids: Vec<&String> = state.characters.keys().collect();
    sorted_char_ids.sort();

    for char_id in sorted_char_ids {
        if let Some(char_state) = state.characters.get(char_id) {
            let display_name = character_names
                .get(char_id)
                .map(|s| s.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(char_id);

            let mut char_lines = vec![display_name.to_owned()];
            format_character_section(char_state, &mut char_lines);
            sections.push(char_lines.join("\n"));
        }
    }

    // Variables section
    if !state.variables.is_empty() {
        let mut var_lines = vec!["Variables".to_owned()];
        let mut sorted_keys: Vec<&String> = state.variables.keys().collect();
        sorted_keys.sort();
        for key in sorted_keys {
            if let Some(val) = state.variables.get(key) {
                var_lines.push(format!("{key}: {}", val.to_display_string()));
            }
        }
        sections.push(var_lines.join("\n"));
    }

    sections.join("\n\n")
}

fn format_scene_section(scene: &EnvironmentState, lines: &mut Vec<String>) {
    if let Some(loc) = scene
        .location
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Location: {loc}"));
    }
    if let Some(time) = scene
        .time
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Time: {time}"));
    }
    if let Some(weather) = scene
        .weather
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Weather: {weather}"));
    }
    if let Some(sit) = scene
        .situation
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Situation: {sit}"));
    }
}

fn format_character_section(char_state: &CharacterRuntimeState, lines: &mut Vec<String>) {
    lines.push(format!(
        "Present: {}",
        if char_state.present { "yes" } else { "no" }
    ));
    if let Some(loc) = char_state
        .location
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Location: {loc}"));
    }
    if let Some(outfit) = char_state
        .outfit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Outfit: {outfit}"));
    }
    if let Some(pose) = char_state
        .pose
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Pose: {pose}"));
    }
    if let Some(action) = char_state
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Action: {action}"));
    }
    if let Some(expr) = char_state
        .expression
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Expression: {expr}"));
    }
    if let Some(phys) = char_state
        .physical_state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Physical: {phys}"));
    }
    if let Some(mental) = char_state
        .mental_context
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Mind: {mental}"));
    }
    let mood_desc = project_affect_to_natural_language(&char_state.affect);
    lines.push(format!(
        "Mood: {mood_desc} (valence: {}, arousal: {}, stress: {}, control: {}, openness: {})",
        char_state.affect.valence,
        char_state.affect.arousal,
        char_state.affect.stress,
        char_state.affect.control,
        char_state.affect.openness
    ));
    if !char_state.held_items.is_empty() {
        lines.push(format!("Held items: {}", char_state.held_items.join(", ")));
    }
}
