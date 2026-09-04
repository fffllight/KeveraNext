pub mod model;
pub mod projection;
pub mod reducer;
pub mod tool;
pub mod validation;

pub use self::{
    model::{
        AffectDelta, AffectState, CharacterRuntimeState, CustomVariableValue, EnvironmentState,
        SceneState, SceneStateChange, SceneStateSettings, SceneStateSnapshot,
    },
    projection::{project_affect_to_natural_language, project_to_prompt},
    reducer::{PatchResult, RejectedOp, SceneStateOp, apply_patch, compute_scene_state_diff},
    tool::{ActiveSceneSession, SceneSessionGuard, UpdateSceneStateTool},
    validation::{is_path_locked, normalize_path, parse_path},
};

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn affect_delta_clamping_and_limits() {
        let mut affect = AffectState {
            valence: 0,
            arousal: 50,
            stress: 60,
            control: 50,
            openness: 50,
        };

        // Delta within limits: +15 stress -> 75
        let delta_normal = AffectDelta {
            stress: Some(15),
            valence: Some(-10),
            ..Default::default()
        };
        reducer::apply_affect_delta(&mut affect, &delta_normal);
        assert_eq!(affect.stress, 75);
        assert_eq!(affect.valence, -10);

        // Delta exceeding limits: model tries +100 stress, max delta is 15 -> 75 + 15 = 90
        let delta_oversized = AffectDelta {
            stress: Some(100),
            ..Default::default()
        };
        reducer::apply_affect_delta(&mut affect, &delta_oversized);
        assert_eq!(affect.stress, 90);

        // Upper clamp boundary: 90 + 15 clamped to 100
        reducer::apply_affect_delta(&mut affect, &delta_oversized);
        assert_eq!(affect.stress, 100);

        // Lower clamp boundary: valence -10 + (-100 clamped to -15) -> -25 ...
        let delta_negative = AffectDelta {
            valence: Some(-100),
            ..Default::default()
        };
        for _ in 0..10 {
            reducer::apply_affect_delta(&mut affect, &delta_negative);
        }
        assert_eq!(affect.valence, -100);
    }

    #[test]
    fn reducer_applies_set_remove_and_affect_delta() {
        let mut state = SceneState::default();
        let ops = vec![
            SceneStateOp::Set {
                path: "scene.location".to_owned(),
                value: json!("Kitchen"),
            },
            SceneStateOp::Set {
                path: "characters/alice/action".to_owned(),
                value: json!("pouring water"),
            },
            SceneStateOp::Set {
                path: "characters.alice.outfit".to_owned(),
                value: json!("white shirt"),
            },
            SceneStateOp::AffectDelta {
                character_id: "alice".to_owned(),
                delta: AffectDelta {
                    stress: Some(12),
                    valence: Some(-8),
                    ..Default::default()
                },
            },
            SceneStateOp::Set {
                path: "variables.lights_on".to_owned(),
                value: json!(false),
            },
        ];

        let result = apply_patch(&mut state, &ops, Some(&["alice".to_owned()]));
        assert_eq!(result.applied_count, 5);
        assert!(result.rejected.is_empty());

        assert_eq!(state.scene.location.as_deref(), Some("Kitchen"));
        let alice = state.characters.get("alice").unwrap();
        assert_eq!(alice.action.as_deref(), Some("pouring water"));
        assert_eq!(alice.outfit.as_deref(), Some("white shirt"));
        assert_eq!(alice.affect.stress, 12);
        assert_eq!(alice.affect.valence, -8);
        assert_eq!(
            state.variables.get("lights_on"),
            Some(&CustomVariableValue::Bool(false))
        );

        // Remove operation
        let remove_ops = vec![
            SceneStateOp::Remove {
                path: "scene.location".to_owned(),
            },
            SceneStateOp::Remove {
                path: "characters.alice.outfit".to_owned(),
            },
        ];
        let rem_result = apply_patch(&mut state, &remove_ops, Some(&["alice".to_owned()]));
        assert_eq!(rem_result.applied_count, 2);
        assert_eq!(state.scene.location, None);
        assert_eq!(state.characters.get("alice").unwrap().outfit, None);
    }

    #[test]
    fn locked_fields_are_rejected() {
        let mut state = SceneState::default();
        state
            .locked_fields
            .insert("characters.alice.outfit".to_owned());
        state.locked_fields.insert("scene.location".to_owned());

        let ops = vec![
            SceneStateOp::Set {
                path: "characters/alice/outfit".to_owned(),
                value: json!("evening dress"),
            },
            SceneStateOp::Set {
                path: "characters/alice/action".to_owned(),
                value: json!("smiling"),
            },
            SceneStateOp::Set {
                path: "scene.location".to_owned(),
                value: json!("Balcony"),
            },
        ];

        let result = apply_patch(&mut state, &ops, Some(&["alice".to_owned()]));
        assert_eq!(result.applied_count, 1);
        assert_eq!(result.rejected.len(), 2);

        let alice = state.characters.get("alice").unwrap();
        assert_eq!(alice.outfit, None); // Locked: not modified!
        assert_eq!(alice.action.as_deref(), Some("smiling")); // Unlocked: applied!
        assert_eq!(state.scene.location, None); // Locked: not modified!
    }

    #[test]
    fn unknown_character_is_rejected_when_whitelist_provided() {
        let mut state = SceneState::default();
        let ops = vec![SceneStateOp::Set {
            path: "characters.stranger.action".to_owned(),
            value: json!("knocking"),
        }];

        let result = apply_patch(&mut state, &ops, Some(&["alice".to_owned()]));
        assert_eq!(result.applied_count, 0);
        assert_eq!(result.rejected.len(), 1);
        assert!(result.rejected[0].reason.contains("stranger"));
    }

    #[test]
    fn reducer_rejects_invalid_types_limits_locks_and_character_removal() {
        let mut state = SceneState::default();
        state.characters.insert(
            "alice".to_owned(),
            CharacterRuntimeState {
                action: Some("waiting".to_owned()),
                ..Default::default()
            },
        );
        state
            .locked_fields
            .insert("characters.alice.affect.stress".to_owned());
        let oversized = "x".repeat(validation::MAX_FIELD_STRING_LENGTH + 1);
        let ops = vec![
            SceneStateOp::Set {
                path: "scene.location".to_owned(),
                value: json!(42),
            },
            SceneStateOp::Set {
                path: "characters.alice.present".to_owned(),
                value: json!("true"),
            },
            SceneStateOp::Set {
                path: "variables.invalid".to_owned(),
                value: json!({"nested": true}),
            },
            SceneStateOp::Set {
                path: "scene.situation".to_owned(),
                value: json!(oversized),
            },
            SceneStateOp::Set {
                path: "conversation.title".to_owned(),
                value: json!("not allowed"),
            },
            SceneStateOp::Remove {
                path: "characters.stranger.action".to_owned(),
            },
            SceneStateOp::AffectDelta {
                character_id: "alice".to_owned(),
                delta: AffectDelta {
                    stress: Some(5),
                    ..Default::default()
                },
            },
            SceneStateOp::AffectDelta {
                character_id: "alice".to_owned(),
                delta: AffectDelta::default(),
            },
        ];

        let result = apply_patch(&mut state, &ops, Some(&["alice".to_owned()]));

        assert_eq!(result.applied_count, 0);
        assert_eq!(result.rejected.len(), ops.len());
        assert_eq!(state.scene, EnvironmentState::default());
        assert_eq!(state.characters["alice"].action.as_deref(), Some("waiting"));
        assert_eq!(state.characters["alice"].affect.stress, 0);
        assert!(state.variables.is_empty());
    }

    #[test]
    fn reducer_limits_patch_size_and_custom_variable_count() {
        let mut state = SceneState::default();
        let ops = (0..validation::MAX_PATCH_OPS + 2)
            .map(|index| SceneStateOp::Set {
                path: format!("variables.v{index}"),
                value: json!(index),
            })
            .collect::<Vec<_>>();
        let result = apply_patch(&mut state, &ops, None);
        assert_eq!(result.applied_count, validation::MAX_PATCH_OPS);
        assert_eq!(result.rejected.len(), 2);

        state.variables = (0..validation::MAX_VARIABLES)
            .map(|index| {
                (
                    format!("existing{index}"),
                    CustomVariableValue::Integer(index as i64),
                )
            })
            .collect();
        let result = apply_patch(
            &mut state,
            &[SceneStateOp::Set {
                path: "variables.extra".to_owned(),
                value: json!(1),
            }],
            None,
        );
        assert_eq!(result.applied_count, 0);
        assert_eq!(result.rejected.len(), 1);
    }

    #[tokio::test]
    async fn malformed_tool_call_does_not_apply_earlier_ops() {
        use std::sync::{Arc, Mutex};

        use tokio_util::sync::CancellationToken;

        use crate::tool::{Tool, ToolExecution, ToolResult};

        let tool = Arc::new(UpdateSceneStateTool::new());
        let pending = Arc::new(Mutex::new(SceneState::default()));
        let _guard = tool.bind_session(
            "generation".to_owned(),
            "conversation".to_owned(),
            Vec::new(),
            Arc::clone(&pending),
        );

        let execution = tool
            .execute(
                json!({
                    "ops": [
                        {"op": "set", "path": "scene.location", "value": "Library"},
                        {"op": "unknown", "path": "scene.weather", "value": "Rain"}
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        assert!(matches!(
            execution,
            ToolExecution::Result(ToolResult::Failure { .. })
        ));
        assert!(pending.lock().unwrap().is_empty());
    }

    #[test]
    fn nlp_mood_projection_is_deterministic() {
        let affect = AffectState {
            valence: -35,
            arousal: 72,
            stress: 68,
            control: 81,
            openness: 24,
        };
        let mood = project_affect_to_natural_language(&affect);
        assert_eq!(mood, "negative, tense, highly aroused, controlled, guarded");

        let calm_positive = AffectState {
            valence: 40,
            arousal: 20,
            stress: 10,
            control: 50,
            openness: 70,
        };
        let mood2 = project_affect_to_natural_language(&calm_positive);
        assert_eq!(mood2, "positive, relaxed, calm, open");
    }

    #[test]
    fn prompt_projection_formats_cleanly() {
        let mut state = SceneState::default();
        state.scene.location = Some("Kitchen".to_owned());
        state.scene.time = Some("02:14".to_owned());
        state.scene.weather = Some("Heavy rain".to_owned());

        let alice = CharacterRuntimeState {
            location: Some("beside the counter".to_owned()),
            outfit: Some("white shirt".to_owned()),
            action: Some("pouring water".to_owned()),
            physical_state: Some("tired".to_owned()),
            affect: AffectState {
                valence: -20,
                arousal: 50,
                stress: 70,
                control: 80,
                openness: 30,
            },
            ..Default::default()
        };
        state.characters.insert("alice".to_owned(), alice);

        state.variables.insert(
            "front_door_locked".to_owned(),
            CustomVariableValue::Bool(true),
        );

        let mut char_names = HashMap::new();
        char_names.insert("alice".to_owned(), "Alice".to_owned());

        let prompt = project_to_prompt(&state, &char_names);
        assert!(prompt.contains("Scene\nLocation: Kitchen\nTime: 02:14\nWeather: Heavy rain"));
        assert!(prompt.contains("Alice\nPresent: yes\nLocation: beside the counter\nOutfit: white shirt\nAction: pouring water\nPhysical: tired"));
        assert!(prompt.contains("Variables\nfront_door_locked: true"));
    }

    #[test]
    fn scene_state_tool_definition_exposes_the_bound_character_id() {
        let definition = UpdateSceneStateTool::new().definition_for_characters(&[(
            "8b75fbf1-0568-43b8-a262-f90e38f89362".to_owned(),
            "Alice".to_owned(),
        )]);

        let character_schema =
            &definition.input_schema["properties"]["ops"]["items"]["properties"]["character_id"];
        assert_eq!(
            character_schema["enum"],
            json!(["8b75fbf1-0568-43b8-a262-f90e38f89362"])
        );
        assert!(
            definition.input_schema["properties"]["ops"]["items"]["properties"]["path"]
                ["description"]
                .as_str()
                .unwrap()
                .contains("Alice=8b75fbf1-0568-43b8-a262-f90e38f89362")
        );
    }

    #[test]
    fn diff_calculation_accurately_detects_changes() {
        let mut before = SceneState::default();
        before.scene.location = Some("Living Room".to_owned());
        let char_b = CharacterRuntimeState {
            action: Some("sitting".to_owned()),
            affect: AffectState {
                stress: 72,
                ..Default::default()
            },
            ..Default::default()
        };
        before.characters.insert("alice".to_owned(), char_b);

        let mut after = before.clone();
        after.scene.location = Some("Balcony".to_owned());
        after.characters.get_mut("alice").unwrap().action =
            Some("leaning against railing".to_owned());
        after.characters.get_mut("alice").unwrap().affect.stress = 58;

        let diff = compute_scene_state_diff(&before, &after);
        assert_eq!(diff.len(), 3);

        let loc_diff = diff.iter().find(|d| d.path == "scene.location").unwrap();
        assert_eq!(loc_diff.old_value, "Living Room");
        assert_eq!(loc_diff.new_value, "Balcony");

        let act_diff = diff
            .iter()
            .find(|d| d.path == "characters.alice.action")
            .unwrap();
        assert_eq!(act_diff.old_value, "sitting");
        assert_eq!(act_diff.new_value, "leaning against railing");

        let stress_diff = diff
            .iter()
            .find(|d| d.path == "characters.alice.affect.stress")
            .unwrap();
        assert_eq!(stress_diff.old_value, "72");
        assert_eq!(stress_diff.new_value, "58");
    }
}
