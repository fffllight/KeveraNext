use super::core::KeveraCore;
use crate::error::CoreError;
use crate::frb_generated::StreamSink;
use crate::generation::tavern::{TavernGenerateOptions, TavernGenerationSink};
pub use crate::tavern::{TavernVariableScope, TavernVariableSnapshot, TavernVariableVersion};

#[flutter_rust_bridge::frb(ignore)]
struct TriggerSink(StreamSink<String>);
#[flutter_rust_bridge::frb(ignore)]
impl TavernGenerationSink for TriggerSink {
    fn add(&self, event: serde_json::Value) {
        let _ = self.0.add(event.to_string());
    }
}
#[flutter_rust_bridge::frb(ignore)]
impl crate::generation::EventSink for TriggerSink {
    fn add(&self, event: super::generation::GenerationEvent) {
        use super::generation::GenerationEvent;
        let value = match event {
            GenerationEvent::Started {
                generation_id,
                assistant_message_id,
            } => {
                serde_json::json!({"type":"started", "generation_id":generation_id, "assistant_message_id":assistant_message_id})
            }
            GenerationEvent::Completed {
                generation_id,
                assistant_message_id,
            } => {
                serde_json::json!({"type":"completed", "generation_id":generation_id, "assistant_message_id":assistant_message_id})
            }
            GenerationEvent::Cancelled {
                generation_id,
                assistant_message_id,
            } => {
                let error = CoreError::cancelled();
                serde_json::json!({"type":"failed", "generation_id":generation_id,
                    "assistant_message_id":assistant_message_id, "code":error.code, "kind":error.kind})
            }
            GenerationEvent::Failed {
                generation_id,
                assistant_message_id,
                error,
                terminal_persisted,
            } => {
                if !terminal_persisted {
                    self.add_error(error);
                    return;
                }
                serde_json::json!({"type":"failed", "generation_id":generation_id,
                    "assistant_message_id":assistant_message_id, "code":error.code, "kind":error.kind})
            }
            _ => return,
        };
        let _ = self.0.add(value.to_string());
    }
    fn add_error(&self, error: CoreError) {
        let _ = self.0.add(
            serde_json::json!({"type":"failed", "code":error.code, "kind":error.kind}).to_string(),
        );
    }
}

impl KeveraCore {
    pub async fn run_tavern_trigger(
        &self,
        conversation_id: String,
        epoch: String,
        history_plan_json: String,
        sink: StreamSink<String>,
    ) {
        use crate::generation::EventSink;
        let sink = std::sync::Arc::new(TriggerSink(sink));
        if history_plan_json.len() > crate::preset::MAX_PRESET_BYTES {
            sink.add_error(CoreError::prompt_expansion_limit());
            return;
        }
        let plan = match serde_json::from_str(&history_plan_json) {
            Ok(plan) => plan,
            Err(_) => {
                sink.add_error(CoreError::invalid_input("Invalid trigger history plan"));
                return;
            }
        };
        if let Err(error) = self
            .inner
            .start_tavern_trigger(
                conversation_id,
                epoch,
                sink.clone(),
                sink.clone(),
                Some(plan),
                |event| {
                    let _ = sink.0.add(event.to_string());
                },
            )
            .await
        {
            sink.add_error(error);
        }
    }

    pub fn tavern_output_command(
        &self,
        conversation_id: String,
        epoch: String,
        command_json: String,
    ) -> Result<String, CoreError> {
        Ok(self
            .inner
            .tavern_output_command(&conversation_id, &epoch, &command_json)?
            .to_string())
    }

    pub fn tavern_worldbook_command(
        &self,
        conversation_id: String,
        epoch: String,
        command_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if command_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let command = serde_json::from_str::<crate::storage::WorldbookCommand>(&command_json)
            .map_err(|_| CoreError::invalid_input("Invalid worldbook command"))?;
        Ok(self
            .inner
            .storage
            .tavern_worldbook_command(&conversation_id, command)?
            .to_string())
    }

    pub fn load_tavern_history_context(
        &self,
        conversation_id: String,
        epoch: String,
        user_input: String,
        ordered_prompts_json: String,
        preparation_json: Option<String>,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if user_input
            .len()
            .saturating_add(ordered_prompts_json.len())
            .saturating_add(preparation_json.as_ref().map_or(0, String::len))
            > crate::preset::MAX_PRESET_BYTES
        {
            return Err(CoreError::prompt_expansion_limit());
        }
        let order = serde_json::from_str::<Option<Vec<crate::prompt::tavern_raw::RawPrompt>>>(
            &ordered_prompts_json,
        )
        .map_err(|_| CoreError::tavern_unsupported("Unsupported raw prompt order"))?;
        let preparation = serde_json::from_str::<crate::prompt::tavern_raw::PreparationOptions>(
            preparation_json.as_deref().unwrap_or("{}"),
        )
        .map_err(|_| CoreError::tavern_unsupported("Unsupported preparation options"))?;
        let context = self
            .inner
            .tavern_history_context(
                &conversation_id,
                &epoch,
                &user_input,
                order.as_deref(),
                &preparation,
            )?
            .to_string();
        if context.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        Ok(context)
    }

    pub fn complete_tavern_prompt(
        &self,
        conversation_id: String,
        epoch: String,
        generation_id: String,
        request_id: String,
        data_json: String,
    ) -> Result<(), CoreError> {
        self.inner.complete_tavern_prompt(
            &conversation_id,
            &epoch,
            &generation_id,
            &request_id,
            &data_json,
        )
    }

    pub fn prepare_tavern_input(
        &self,
        conversation_id: String,
        epoch: String,
        plan_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if plan_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let plan: crate::prompt::tavern_input::InputPlan = serde_json::from_str(&plan_json)
            .map_err(|_| CoreError::invalid_input("Invalid input macro plan"))?;
        Ok(self
            .inner
            .prepare_tavern_input(&conversation_id, &epoch, &plan.user_input, Some(&plan))?
            .to_string())
    }

    pub fn replace_tavern_regexes(
        &self,
        conversation_id: String,
        epoch: String,
        changes_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if changes_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let changes: Vec<crate::storage::TavernRegexChange> =
            serde_json::from_str(&changes_json)
                .map_err(|_| CoreError::invalid_input("Invalid regex changes"))?;
        Ok(self
            .inner
            .storage
            .replace_tavern_regexes(&conversation_id, changes, &epoch)?
            .to_string())
    }

    pub fn replace_tavern_scripts(
        &self,
        conversation_id: String,
        epoch: String,
        changes_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if changes_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let change: crate::storage::TavernScriptChange = serde_json::from_str(&changes_json)
            .map_err(|_| CoreError::invalid_input("Invalid script changes"))?;
        Ok(self
            .inner
            .storage
            .replace_tavern_scripts(&conversation_id, change, &epoch)?
            .to_string())
    }

    pub fn save_tavern_swipe_variables(
        &self,
        conversation_id: String,
        epoch: String,
        expected_transcript: String,
        changes_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if changes_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let changes: Vec<crate::storage::TavernSwipeVariableChange> =
            serde_json::from_str(&changes_json)
                .map_err(|_| CoreError::invalid_input("Invalid saveChat changes"))?;
        Ok(self
            .inner
            .storage
            .save_tavern_swipe_variables(&conversation_id, &epoch, &expected_transcript, changes)?
            .to_string())
    }

    pub fn replace_tavern_host_settings(
        &self,
        epoch: String,
        expected_revision: String,
        settings_json: String,
    ) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if settings_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        Ok(self
            .inner
            .storage
            .replace_tavern_host_settings(&expected_revision, &settings_json)?
            .to_string())
    }

    pub fn load_tavern_snapshot(&self, conversation_id: String) -> Result<String, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        Ok(self
            .inner
            .load_tavern_macro_snapshot(&conversation_id, &self.inner.tavern_epoch()?)?
            .to_string())
    }

    pub fn apply_tavern_messages(
        &self,
        conversation_id: String,
        epoch: String,
        expected_transcript: String,
        changes_json: String,
    ) -> Result<String, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if changes_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let changes: Vec<crate::storage::TavernMessageChange> = serde_json::from_str(&changes_json)
            .map_err(|_| CoreError::tavern_unsupported("Unsupported assistant message changes"))?;
        Ok(self
            .inner
            .storage
            .apply_tavern_messages(&conversation_id, &epoch, &expected_transcript, changes)?
            .to_string())
    }

    pub fn create_tavern_messages(
        &self,
        conversation_id: String,
        epoch: String,
        expected_transcript: String,
        messages_json: String,
    ) -> Result<String, CoreError> {
        let _reservation = self.inner.reserve_conversation(&conversation_id)?;
        if epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if messages_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let creating: Vec<crate::storage::TavernMessageCreating> =
            serde_json::from_str(&messages_json).map_err(|_| {
                CoreError::tavern_unsupported("Unsupported assistant message creation")
            })?;
        Ok(self
            .inner
            .storage
            .create_tavern_messages(&conversation_id, &epoch, &expected_transcript, creating)?
            .to_string())
    }

    pub async fn run_tavern_generation(
        &self,
        conversation_id: String,
        epoch: String,
        options_json: String,
        sink: StreamSink<String>,
    ) {
        let sink = std::sync::Arc::new(sink);
        let result = async {
            if options_json.len() > crate::preset::MAX_PRESET_BYTES {
                return Err(CoreError::prompt_expansion_limit());
            }
            let options: TavernGenerateOptions =
                serde_json::from_str(&options_json).map_err(|_| {
                    CoreError::tavern_unsupported("Unsupported assistant generation options")
                })?;
            self.inner
                .run_tavern_generation(conversation_id, epoch, options, sink.clone())
                .await
        }
        .await;
        if let Err(error) = result {
            // FRB's StreamSink<String> has no error decoder; the function Result
            // belongs to a separate Future. Keep failures in this ordered stream
            // and emit before the final sink drops and closes it.
            let _ = sink.add(
                serde_json::json!({
                    "type": "failed", "code": error.code, "kind": error.kind,
                })
                .to_string(),
            );
        }
    }

    pub fn stop_tavern_generation(
        &self,
        conversation_id: String,
        generation_id: String,
        run_id: String,
    ) -> Result<bool, CoreError> {
        self.inner
            .stop_tavern_generation(&conversation_id, &generation_id, &run_id)
    }

    #[cfg(test)]
    pub fn load_tavern_variables(
        &self,
        conversation_id: String,
        scope: TavernVariableScope,
    ) -> Result<TavernVariableSnapshot, CoreError> {
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        let epoch = self.inner.tavern_epoch()?;
        self.inner
            .storage
            .load_tavern_variables(&conversation_id, scope, &epoch)
    }

    pub fn replace_tavern_variables(
        &self,
        conversation_id: String,
        expected: TavernVariableVersion,
        variables_json: String,
    ) -> Result<TavernVariableSnapshot, CoreError> {
        // The lease excludes restore for the entire epoch check + database transaction,
        // while allowing variable updates from generation event callbacks.
        let _lease = self
            .inner
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if expected.epoch != self.inner.tavern_epoch()? {
            return Err(CoreError::tavern_conflict("runtime epoch changed"));
        }
        if variables_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        self.inner
            .storage
            .replace_tavern_variables(&conversation_id, &expected, &variables_json)
    }
}

impl TavernGenerationSink for StreamSink<String> {
    fn add(&self, event: serde_json::Value) {
        // Browser navigation detaches presentation, not the Core generation lifetime.
        let _ = self.add(event.to_string());
    }
}
