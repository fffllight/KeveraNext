use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicUsize, Ordering},
};

use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{
    model::SceneState,
    reducer::{SceneStateOp, apply_patch},
};
use crate::tool::{Tool, ToolDefinition, ToolError, ToolExecution, ToolFuture, ToolResult};

pub struct ActiveSceneSession {
    pub generation_id: String,
    pub conversation_id: String,
    pub allowed_character_ids: Vec<String>,
    pub pending_state: Arc<Mutex<SceneState>>,
    pub applied_ops_count: Arc<AtomicUsize>,
}

pub struct SceneSessionGuard {
    tool: Arc<UpdateSceneStateTool>,
    generation_id: String,
}

impl Drop for SceneSessionGuard {
    fn drop(&mut self) {
        self.tool.unbind_session(&self.generation_id);
    }
}

#[derive(Default)]
pub struct UpdateSceneStateTool {
    active_session: RwLock<Option<ActiveSceneSession>>,
}

impl UpdateSceneStateTool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bind_session(
        self: &Arc<Self>,
        generation_id: String,
        conversation_id: String,
        allowed_character_ids: Vec<String>,
        pending_state: Arc<Mutex<SceneState>>,
    ) -> SceneSessionGuard {
        let active = ActiveSceneSession {
            generation_id: generation_id.clone(),
            conversation_id,
            allowed_character_ids,
            pending_state,
            applied_ops_count: Arc::new(AtomicUsize::new(0)),
        };
        if let Ok(mut lock) = self.active_session.write() {
            *lock = Some(active);
        }
        SceneSessionGuard {
            tool: Arc::clone(self),
            generation_id,
        }
    }

    fn unbind_session(&self, generation_id: &str) {
        if let Ok(mut lock) = self.active_session.write()
            && lock
                .as_ref()
                .is_some_and(|a| a.generation_id == generation_id)
        {
            *lock = None;
        }
    }

    pub fn definition_for_characters(&self, characters: &[(String, String)]) -> ToolDefinition {
        let character_hint = if characters.is_empty() {
            "No character is bound to this conversation; character operations are unavailable."
                .to_owned()
        } else {
            let allowed = characters
                .iter()
                .map(|(id, name)| format!("{name}={id}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("Allowed character IDs (name=id): {allowed}.")
        };
        let mut character_id_schema = json!({
            "type": "string",
            "description": character_hint,
        });
        if !characters.is_empty() {
            character_id_schema["enum"] =
                json!(characters.iter().map(|(id, _)| id).collect::<Vec<_>>());
        }

        ToolDefinition {
            name: "update_scene_state".to_owned(),
            description: "Update the momentary RP scene state, character runtime states, affect deltas, and custom variables for the ongoing scene.".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "ops": {
                        "type": "array",
                        "description": "List of state mutation operations to apply.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": {
                                    "type": "string",
                                    "enum": ["set", "remove", "affect_delta"],
                                    "description": "Operation type: 'set', 'remove', or 'affect_delta'."
                                },
                                "path": {
                                    "type": "string",
                                    "description": format!("Target field path, e.g. 'scene.location', 'scene.time', 'characters.<id>.action', 'characters.<id>.present', 'variables.<name>'. {character_hint}")
                                },
                                "value": {
                                    "description": "New value for 'set' operations (string, boolean, number, or a string array for held_items)."
                                },
                                "character_id": character_id_schema,
                                "delta": {
                                    "type": "object",
                                    "description": "Affect delta with valence (-15..15), arousal (-20..20), stress (-15..15), control (-10..10), openness (-10..10).",
                                    "properties": {
                                        "valence": { "type": "integer" },
                                        "arousal": { "type": "integer" },
                                        "stress": { "type": "integer" },
                                        "control": { "type": "integer" },
                                        "openness": { "type": "integer" }
                                    },
                                    "additionalProperties": false
                                }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["ops"],
                "additionalProperties": false
            }),
        }
    }
}

impl Tool for UpdateSceneStateTool {
    fn definition(&self) -> ToolDefinition {
        self.definition_for_characters(&[])
    }

    fn execute(&self, input: serde_json::Value, cancellation: CancellationToken) -> ToolFuture {
        let session_opt = self.active_session.read().ok().and_then(|lock| {
            lock.as_ref().map(|s| {
                (
                    s.allowed_character_ids.clone(),
                    Arc::clone(&s.pending_state),
                    Arc::clone(&s.applied_ops_count),
                )
            })
        });

        Box::pin(async move {
            if cancellation.is_cancelled() {
                return Ok(ToolExecution::Cancelled);
            }

            let Some((allowed_characters, pending_state, applied_count)) = session_opt else {
                return Ok(ToolExecution::Result(ToolResult::Failure {
                    error: ToolError::execution(
                        "No active scene state session found for this generation.",
                        "no_active_scene_state_session",
                    ),
                }));
            };

            let ops_array = input.get("ops").and_then(|v| v.as_array()).ok_or_else(|| {
                ToolError::invalid_arguments(
                    "Input must contain an 'ops' array.",
                    "missing or invalid ops array",
                )
            })?;

            let mut ops = Vec::with_capacity(ops_array.len());
            for (idx, op_val) in ops_array.iter().enumerate() {
                match serde_json::from_value::<SceneStateOp>(op_val.clone()) {
                    Ok(op) => ops.push(op),
                    Err(err) => {
                        return Ok(ToolExecution::Result(ToolResult::Failure {
                            error: ToolError::invalid_arguments(
                                format!("Invalid operation at index {idx}: {err}"),
                                err.to_string(),
                            ),
                        }));
                    }
                }
            }

            let patch_result = {
                let mut state_guard = pending_state.lock().map_err(|_| {
                    ToolError::execution(
                        "Scene state lock was poisoned.",
                        "pending_scene_state_poisoned",
                    )
                })?;
                apply_patch(&mut state_guard, &ops, Some(&allowed_characters))
            };

            applied_count.fetch_add(patch_result.applied_count, Ordering::SeqCst);

            Ok(ToolExecution::Result(ToolResult::Success {
                output: json!({
                    "status": if patch_result.rejected.is_empty() { "success" } else { "partial_success" },
                    "applied_count": patch_result.applied_count,
                    "rejected_count": patch_result.rejected.len(),
                    "rejected": patch_result.rejected,
                }),
                attachments: Vec::new(),
            }))
        })
    }
}
