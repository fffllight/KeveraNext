use super::core::KeveraCore;
use crate::error::CoreError;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentStateView {
    pub location: Option<String>,
    pub time: Option<String>,
    pub weather: Option<String>,
    pub situation: Option<String>,
}

impl From<crate::scene_state::EnvironmentState> for EnvironmentStateView {
    fn from(e: crate::scene_state::EnvironmentState) -> Self {
        Self {
            location: e.location,
            time: e.time,
            weather: e.weather,
            situation: e.situation,
        }
    }
}

impl From<EnvironmentStateView> for crate::scene_state::EnvironmentState {
    fn from(v: EnvironmentStateView) -> Self {
        Self {
            location: v.location,
            time: v.time,
            weather: v.weather,
            situation: v.situation,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AffectStateView {
    pub valence: i32,
    pub arousal: i32,
    pub stress: i32,
    pub control: i32,
    pub openness: i32,
}

impl From<crate::scene_state::AffectState> for AffectStateView {
    fn from(a: crate::scene_state::AffectState) -> Self {
        Self {
            valence: a.valence,
            arousal: a.arousal,
            stress: a.stress,
            control: a.control,
            openness: a.openness,
        }
    }
}

impl From<AffectStateView> for crate::scene_state::AffectState {
    fn from(v: AffectStateView) -> Self {
        Self {
            valence: v.valence,
            arousal: v.arousal,
            stress: v.stress,
            control: v.control,
            openness: v.openness,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CharacterRuntimeStateView {
    pub character_id: String,
    pub present: bool,
    pub location: Option<String>,
    pub outfit: Option<String>,
    pub pose: Option<String>,
    pub action: Option<String>,
    pub expression: Option<String>,
    pub physical_state: Option<String>,
    pub mental_context: Option<String>,
    pub held_items: Vec<String>,
    pub affect: AffectStateView,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomVariableView {
    pub key: String,
    pub type_name: String,
    pub string_value: Option<String>,
    pub number_value: Option<f64>,
    pub integer_value: Option<i64>,
    pub bool_value: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateView {
    pub scene: EnvironmentStateView,
    pub characters: Vec<CharacterRuntimeStateView>,
    pub variables: Vec<CustomVariableView>,
    pub locked_fields: Vec<String>,
}

impl From<crate::scene_state::SceneState> for SceneStateView {
    fn from(s: crate::scene_state::SceneState) -> Self {
        let mut characters: Vec<CharacterRuntimeStateView> = s
            .characters
            .into_iter()
            .map(|(cid, c)| CharacterRuntimeStateView {
                character_id: cid,
                present: c.present,
                location: c.location,
                outfit: c.outfit,
                pose: c.pose,
                action: c.action,
                expression: c.expression,
                physical_state: c.physical_state,
                mental_context: c.mental_context,
                held_items: c.held_items,
                affect: c.affect.into(),
            })
            .collect();
        characters.sort_by(|a, b| a.character_id.cmp(&b.character_id));

        let mut variables: Vec<CustomVariableView> = s
            .variables
            .into_iter()
            .map(|(key, val)| match val {
                crate::scene_state::CustomVariableValue::String(s) => CustomVariableView {
                    key,
                    type_name: "string".to_owned(),
                    string_value: Some(s),
                    number_value: None,
                    integer_value: None,
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Number(n) => CustomVariableView {
                    key,
                    type_name: "number".to_owned(),
                    string_value: None,
                    number_value: Some(n),
                    integer_value: None,
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Integer(i) => CustomVariableView {
                    key,
                    type_name: "integer".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: Some(i),
                    bool_value: None,
                },
                crate::scene_state::CustomVariableValue::Bool(b) => CustomVariableView {
                    key,
                    type_name: "bool".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: None,
                    bool_value: Some(b),
                },
            })
            .collect();
        variables.sort_by(|a, b| a.key.cmp(&b.key));

        let mut locked_fields: Vec<String> = s.locked_fields.into_iter().collect();
        locked_fields.sort();

        Self {
            scene: s.scene.into(),
            characters,
            variables,
            locked_fields,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateInput {
    pub scene: EnvironmentStateView,
    pub characters: Vec<CharacterRuntimeStateView>,
    pub variables: Vec<CustomVariableView>,
    pub locked_fields: Vec<String>,
}

impl TryFrom<SceneStateInput> for crate::scene_state::SceneState {
    type Error = CoreError;

    fn try_from(input: SceneStateInput) -> Result<Self, Self::Error> {
        let mut characters = std::collections::HashMap::new();
        for c in input.characters {
            let character_id = c.character_id;
            if characters.contains_key(&character_id) {
                return Err(CoreError::invalid_input(format!(
                    "Duplicate Scene State character ID '{character_id}'."
                )));
            }
            characters.insert(
                character_id,
                crate::scene_state::CharacterRuntimeState {
                    present: c.present,
                    location: c.location,
                    outfit: c.outfit,
                    pose: c.pose,
                    action: c.action,
                    expression: c.expression,
                    physical_state: c.physical_state,
                    mental_context: c.mental_context,
                    held_items: c.held_items,
                    affect: c.affect.into(),
                },
            );
        }
        let mut variables = std::collections::HashMap::new();
        for v in input.variables {
            let val = match v.type_name.as_str() {
                "string" => crate::scene_state::CustomVariableValue::String(
                    v.string_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its string value.",
                            v.key
                        ))
                    })?,
                ),
                "number" => crate::scene_state::CustomVariableValue::Number(
                    v.number_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its number value.",
                            v.key
                        ))
                    })?,
                ),
                "integer" => crate::scene_state::CustomVariableValue::Integer(
                    v.integer_value.ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its integer value.",
                            v.key
                        ))
                    })?,
                ),
                "bool" => crate::scene_state::CustomVariableValue::Bool(v.bool_value.ok_or_else(
                    || {
                        CoreError::invalid_input(format!(
                            "Custom variable '{}' is missing its boolean value.",
                            v.key
                        ))
                    },
                )?),
                type_name => {
                    return Err(CoreError::invalid_input(format!(
                        "Custom variable '{}' has unsupported type '{type_name}'.",
                        v.key
                    )));
                }
            };
            if variables.insert(v.key.clone(), val).is_some() {
                return Err(CoreError::invalid_input(format!(
                    "Duplicate custom variable key '{}'.",
                    v.key
                )));
            }
        }
        let locked_fields = input
            .locked_fields
            .into_iter()
            .map(|path| crate::scene_state::normalize_path(&path))
            .collect();

        Ok(Self {
            scene: input.scene.into(),
            characters,
            variables,
            locked_fields,
        })
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateSnapshotView {
    pub id: String,
    pub conversation_id: String,
    pub parent_snapshot_id: Option<String>,
    pub anchor_message_id: Option<String>,
    pub revision: i64,
    pub state: SceneStateView,
    pub created_at_ms: i64,
}

impl From<crate::scene_state::SceneStateSnapshot> for SceneStateSnapshotView {
    fn from(s: crate::scene_state::SceneStateSnapshot) -> Self {
        Self {
            id: s.id,
            conversation_id: s.conversation_id,
            parent_snapshot_id: s.parent_snapshot_id,
            anchor_message_id: s.anchor_message_id,
            revision: s.revision,
            state: s.state.into(),
            created_at_ms: s.created_at_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateChangeView {
    pub path: String,
    pub label: String,
    pub old_value: String,
    pub new_value: String,
}

impl From<crate::scene_state::SceneStateChange> for SceneStateChangeView {
    fn from(c: crate::scene_state::SceneStateChange) -> Self {
        Self {
            path: c.path,
            label: c.label,
            old_value: c.old_value,
            new_value: c.new_value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SceneStateSettingsView {
    pub enabled: bool,
    pub allow_model_updates: bool,
    pub inject_into_prompt: bool,
    pub show_state_changes: bool,
}

impl From<crate::scene_state::SceneStateSettings> for SceneStateSettingsView {
    fn from(s: crate::scene_state::SceneStateSettings) -> Self {
        Self {
            enabled: s.enabled,
            allow_model_updates: s.allow_model_updates,
            inject_into_prompt: s.inject_into_prompt,
            show_state_changes: s.show_state_changes,
        }
    }
}

impl From<SceneStateSettingsView> for crate::scene_state::SceneStateSettings {
    fn from(v: SceneStateSettingsView) -> Self {
        Self {
            enabled: v.enabled,
            allow_model_updates: v.allow_model_updates,
            inject_into_prompt: v.inject_into_prompt,
            show_state_changes: v.show_state_changes,
        }
    }
}

impl KeveraCore {
    pub fn get_active_scene_snapshot(
        &self,
        conversation_id: String,
    ) -> Result<Option<SceneStateSnapshotView>, CoreError> {
        let snapshot = self
            .inner
            .storage
            .get_active_scene_snapshot(&conversation_id)?;
        Ok(snapshot.map(Into::into))
    }

    pub fn update_scene_state_manually(
        &self,
        conversation_id: String,
        input: SceneStateInput,
        expected_snapshot_id: Option<String>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshotView, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        let state = crate::scene_state::SceneState::try_from(input)?;
        let updated = self.inner.storage.update_scene_state_manually(
            &conversation_id,
            &state,
            expected_snapshot_id.as_deref(),
            expected_revision,
        )?;
        Ok(updated.into())
    }

    pub fn set_scene_state_field_lock(
        &self,
        conversation_id: String,
        path: String,
        locked: bool,
        expected_snapshot_id: Option<String>,
        expected_revision: Option<i64>,
    ) -> Result<SceneStateSnapshotView, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        let snapshot = self.inner.storage.set_scene_state_field_lock(
            &conversation_id,
            &path,
            locked,
            expected_snapshot_id.as_deref(),
            expected_revision,
        )?;
        Ok(snapshot.into())
    }

    pub fn list_scene_state_changes(
        &self,
        conversation_id: String,
        message_id: String,
    ) -> Result<Vec<SceneStateChangeView>, CoreError> {
        let changes = self
            .inner
            .storage
            .list_scene_state_changes(&conversation_id, &message_id)?;
        Ok(changes.into_iter().map(Into::into).collect())
    }

    pub fn get_scene_state_settings(&self) -> Result<SceneStateSettingsView, CoreError> {
        let settings = self.inner.storage.get_scene_state_settings()?;
        Ok(settings.into())
    }

    pub fn set_scene_state_settings(
        &self,
        settings: SceneStateSettingsView,
    ) -> Result<(), CoreError> {
        let model_settings: crate::scene_state::SceneStateSettings = settings.into();
        self.inner.storage.set_scene_state_settings(&model_settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_state_variable_bridge_preserves_all_supported_types() {
        let state = crate::scene_state::SceneState::try_from(SceneStateInput {
            scene: EnvironmentStateView::default(),
            characters: Vec::new(),
            variables: vec![
                CustomVariableView {
                    key: "text".to_owned(),
                    type_name: "string".to_owned(),
                    string_value: Some("value".to_owned()),
                    number_value: None,
                    integer_value: None,
                    bool_value: None,
                },
                CustomVariableView {
                    key: "flag".to_owned(),
                    type_name: "bool".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: None,
                    bool_value: Some(true),
                },
                CustomVariableView {
                    key: "count".to_owned(),
                    type_name: "integer".to_owned(),
                    string_value: None,
                    number_value: None,
                    integer_value: Some(9_007_199_254_740_993),
                    bool_value: None,
                },
                CustomVariableView {
                    key: "ratio".to_owned(),
                    type_name: "number".to_owned(),
                    string_value: None,
                    number_value: Some(1.25),
                    integer_value: None,
                    bool_value: None,
                },
            ],
            locked_fields: vec!["/scene/location".to_owned()],
        })
        .unwrap();

        assert_eq!(
            state.variables["count"],
            crate::scene_state::CustomVariableValue::Integer(9_007_199_254_740_993)
        );
        assert_eq!(
            state.variables["flag"],
            crate::scene_state::CustomVariableValue::Bool(true)
        );
        assert!(state.locked_fields.contains("scene.location"));

        let view = SceneStateView::from(state);
        let count = view
            .variables
            .iter()
            .find(|variable| variable.key == "count")
            .unwrap();
        assert_eq!(count.type_name, "integer");
        assert_eq!(count.integer_value, Some(9_007_199_254_740_993));
        assert_eq!(count.number_value, None);
        let flag = view
            .variables
            .iter()
            .find(|variable| variable.key == "flag")
            .unwrap();
        assert_eq!(flag.type_name, "bool");
        assert_eq!(flag.bool_value, Some(true));
    }

    #[test]
    fn scene_state_variable_bridge_rejects_unknown_or_missing_typed_values() {
        for variable in [
            CustomVariableView {
                key: "bad".to_owned(),
                type_name: "boolean".to_owned(),
                string_value: None,
                number_value: None,
                integer_value: None,
                bool_value: Some(true),
            },
            CustomVariableView {
                key: "missing".to_owned(),
                type_name: "integer".to_owned(),
                string_value: None,
                number_value: None,
                integer_value: None,
                bool_value: None,
            },
        ] {
            let result = crate::scene_state::SceneState::try_from(SceneStateInput {
                scene: EnvironmentStateView::default(),
                characters: Vec::new(),
                variables: vec![variable],
                locked_fields: Vec::new(),
            });
            assert!(result.is_err());
        }
    }
}
