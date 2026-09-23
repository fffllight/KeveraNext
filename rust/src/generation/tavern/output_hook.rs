use super::{CoreInner, TavernGenerationSink};
use crate::{error::CoreError, tavern::TavernVariableVersion};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub(super) struct PendingOutput {
    request_id: String,
    reply: oneshot::Sender<()>,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct PreparedOutput {
    incremental: String,
    final_text: Option<String>,
    error: Option<String>,
    variables: serde_json::Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputPlan {
    text: String,
    delta: String,
    is_final: bool,
    expected: Vec<TavernVariableVersion>,
    result: PreparedOutput,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum OutputCommand {
    Prepare {
        plan: OutputPlan,
    },
    Finish {
        generation_id: String,
        request_id: String,
    },
    Fail {
        generation_id: String,
        run_id: String,
        unsupported: bool,
    },
}

impl CoreInner {
    pub(crate) fn tavern_output_command(
        self: &std::sync::Arc<Self>,
        conversation_id: &str,
        epoch: &str,
        command_json: &str,
    ) -> Result<Value, CoreError> {
        let _lease = self
            .reserve_background_operation()?
            .ok_or_else(CoreError::conversation_busy)?;
        if epoch != self.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if command_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let command: OutputCommand = serde_json::from_str(command_json)
            .map_err(|_| CoreError::invalid_input("Invalid assistant output command"))?;
        match command {
            OutputCommand::Prepare { plan } => {
                // Like input macros, already-observed output effects survive stopping
                // their generation. This transaction does not require an active session.
                let snapshot = self.storage.load_tavern_snapshot(conversation_id, epoch)?;
                let expected = ["global", "chat"]
                    .map(|scope| {
                        serde_json::from_value::<TavernVariableVersion>(
                            snapshot["variables"][scope]["version"].clone(),
                        )
                        .map_err(|_| CoreError::internal("Invalid output macro snapshot"))
                    })
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()?;
                if plan.expected != expected {
                    return Err(CoreError::tavern_conflict("Output macro snapshot changed"));
                }
                let result: PreparedOutput =
                    serde_json::from_value(crate::prompt::tavern_input::evaluate(
                        &snapshot,
                        json!({"text":plan.text,"delta":plan.delta,"is_final":plan.is_final}),
                        "prepareOutput",
                        &CancellationToken::new(),
                    )?)
                    .map_err(|_| CoreError::internal("Invalid prepared output"))?;
                if plan.result != result {
                    return Err(CoreError::tavern_conflict(
                        "Output projection differs from Core",
                    ));
                }
                let saved = self.storage.commit_tavern_macro_effects(
                    conversation_id,
                    &expected,
                    &result.variables,
                )?;
                Ok(json!({"variables":saved}))
            }
            OutputCommand::Finish {
                generation_id,
                request_id,
            } => {
                let mut sessions = self
                    .tavern_sessions
                    .lock()
                    .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
                let control = sessions.get_mut(&generation_id).ok_or_else(|| {
                    CoreError::tavern_conflict("Output generation is no longer active")
                })?;
                if control.conversation_id != conversation_id
                    || control.cancellation.is_cancelled()
                    || control
                        .pending_output
                        .as_ref()
                        .is_none_or(|pending| pending.request_id != request_id)
                {
                    return Err(CoreError::tavern_conflict(
                        "Output request identity changed",
                    ));
                }
                control
                    .pending_output
                    .take()
                    .unwrap()
                    .reply
                    .send(())
                    .map_err(|_| CoreError::tavern_conflict("Output generation stopped waiting"))?;
                Ok(json!({}))
            }
            OutputCommand::Fail {
                generation_id,
                run_id,
                unsupported,
            } => {
                let mut sessions = self
                    .tavern_sessions
                    .lock()
                    .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
                let control = sessions.get_mut(&generation_id).ok_or_else(|| {
                    CoreError::tavern_conflict("Output generation is no longer active")
                })?;
                if control.conversation_id != conversation_id || control.run_id != run_id {
                    return Err(CoreError::tavern_conflict(
                        "Output generation identity changed",
                    ));
                }
                if !control.cancellation.is_cancelled() {
                    control.output_failure = Some(if unsupported {
                        CoreError::tavern_unsupported("Assistant output cleanup dependency")
                    } else {
                        CoreError::invalid_input("Assistant output cleanup or persistence failed")
                    });
                    control.cancellation.cancel();
                }
                Ok(json!({}))
            }
        }
    }

    pub(super) async fn finish_tavern_output(
        &self,
        generation_id: &str,
        text: &str,
        cancellation: &CancellationToken,
        sink: &dyn TavernGenerationSink,
    ) -> Result<(), CoreError> {
        let request_id = uuid::Uuid::new_v4().to_string();
        let (reply, receiver) = oneshot::channel();
        {
            let mut sessions = self
                .tavern_sessions
                .lock()
                .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
            let control = sessions
                .get_mut(generation_id)
                .ok_or_else(CoreError::cancelled)?;
            control.pending_output = Some(PendingOutput {
                request_id: request_id.clone(),
                reply,
            });
        }
        sink.add(json!({"type":"output_finished","generation_id":generation_id,"request_id":request_id,"text":text}));
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => Err(CoreError::cancelled()),
            result = receiver => result.map_err(|_| CoreError::cancelled()),
        }
    }
}
