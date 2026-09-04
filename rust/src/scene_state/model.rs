use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub situation: Option<String>,
}

impl EnvironmentState {
    pub fn is_empty(&self) -> bool {
        self.location.as_deref().unwrap_or("").trim().is_empty()
            && self.time.as_deref().unwrap_or("").trim().is_empty()
            && self.weather.as_deref().unwrap_or("").trim().is_empty()
            && self.situation.as_deref().unwrap_or("").trim().is_empty()
    }
}

/// Lightweight numeric affect model.
/// valence: -100..=100 (negative <-> positive)
/// arousal: 0..=100 (calm <-> excited)
/// stress: 0..=100 (relaxed <-> tense)
/// control: 0..=100 (uninhibited <-> controlled)
/// openness: 0..=100 (guarded <-> open)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectState {
    pub valence: i32,
    pub arousal: i32,
    pub stress: i32,
    pub control: i32,
    pub openness: i32,
}

impl Default for AffectState {
    fn default() -> Self {
        Self {
            valence: 0,
            arousal: 50,
            stress: 0,
            control: 50,
            openness: 50,
        }
    }
}

impl AffectState {
    pub fn clamp(&mut self) {
        self.valence = self.valence.clamp(-100, 100);
        self.arousal = self.arousal.clamp(0, 100);
        self.stress = self.stress.clamp(0, 100);
        self.control = self.control.clamp(0, 100);
        self.openness = self.openness.clamp(0, 100);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectDelta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valence: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arousal: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stress: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openness: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterRuntimeState {
    #[serde(default = "default_present")]
    pub present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outfit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mental_context: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held_items: Vec<String>,
    #[serde(default)]
    pub affect: AffectState,
}

fn default_present() -> bool {
    true
}

impl Default for CharacterRuntimeState {
    fn default() -> Self {
        Self {
            present: true,
            location: None,
            outfit: None,
            pose: None,
            action: None,
            expression: None,
            physical_state: None,
            mental_context: None,
            held_items: Vec::new(),
            affect: AffectState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CustomVariableValue {
    String(String),
    Bool(bool),
    Integer(i64),
    Number(f64),
}

impl CustomVariableValue {
    pub fn to_display_string(&self) -> String {
        match self {
            Self::String(s) => s.clone(),
            Self::Bool(b) => b.to_string(),
            Self::Integer(i) => i.to_string(),
            Self::Number(n) => n.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneState {
    #[serde(default)]
    pub scene: EnvironmentState,
    #[serde(default)]
    pub characters: HashMap<String, CharacterRuntimeState>,
    #[serde(default)]
    pub variables: HashMap<String, CustomVariableValue>,
    #[serde(default)]
    pub locked_fields: HashSet<String>,
}

impl SceneState {
    pub fn is_empty(&self) -> bool {
        self.scene.is_empty() && self.characters.is_empty() && self.variables.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneStateSnapshot {
    pub id: String,
    pub conversation_id: String,
    pub parent_snapshot_id: Option<String>,
    pub anchor_message_id: Option<String>,
    pub revision: i64,
    pub state: SceneState,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneStateChange {
    pub path: String,
    pub label: String,
    pub old_value: String,
    pub new_value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneStateSettings {
    pub enabled: bool,
    pub allow_model_updates: bool,
    pub inject_into_prompt: bool,
    pub show_state_changes: bool,
}

impl Default for SceneStateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_model_updates: true,
            inject_into_prompt: true,
            show_state_changes: true,
        }
    }
}
