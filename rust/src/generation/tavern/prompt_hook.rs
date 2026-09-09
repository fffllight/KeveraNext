use super::{CoreInner, TavernGenerationSink};
use crate::{
    error::CoreError,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub(super) struct PendingPrompt {
    request_id: String,
    reply: oneshot::Sender<PromptData>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptData {
    prompt: Vec<PromptMessage>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptMessage {
    role: PromptRole,
    content: PromptContent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum PromptRole {
    System,
    User,
    Assistant,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PromptContent {
    Text(String),
    Parts(Vec<PromptPart>),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum PromptPart {
    Text { text: String },
}

impl CoreInner {
    pub(crate) fn complete_tavern_prompt(
        &self,
        conversation_id: &str,
        epoch: &str,
        generation_id: &str,
        request_id: &str,
        data_json: &str,
    ) -> Result<(), CoreError> {
        if epoch != self.tavern_epoch()? {
            return Err(CoreError::tavern_conflict(
                "Assistant runtime epoch changed",
            ));
        }
        if data_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let data: PromptData = serde_json::from_str(data_json).map_err(|_| {
            CoreError::tavern_unsupported("Prompt hooks currently require plain text messages")
        })?;
        if data.prompt.is_empty() {
            return Err(CoreError::invalid_input("Prompt hook removed all messages"));
        }
        let mut sessions = self
            .tavern_sessions
            .lock()
            .map_err(|_| CoreError::internal("Tavern generation lock poisoned"))?;
        let control = sessions
            .get_mut(generation_id)
            .ok_or_else(|| CoreError::tavern_conflict("Prompt generation is no longer active"))?;
        if control.conversation_id != conversation_id
            || control.cancellation.is_cancelled()
            || control
                .pending_prompt
                .as_ref()
                .is_none_or(|pending| pending.request_id != request_id)
        {
            return Err(CoreError::tavern_conflict(
                "Prompt request identity changed",
            ));
        }
        control
            .pending_prompt
            .take()
            .unwrap()
            .reply
            .send(data)
            .map_err(|_| CoreError::tavern_conflict("Prompt generation stopped waiting"))
    }

    pub(super) async fn run_tavern_prompt_hook(
        &self,
        generation_id: &str,
        messages: Vec<CanonicalMessage>,
        cancellation: &CancellationToken,
        sink: &dyn TavernGenerationSink,
    ) -> Result<Vec<CanonicalMessage>, CoreError> {
        let data = PromptData {
            prompt: messages
                .into_iter()
                .map(|message| {
                    let parts = message
                        .parts
                        .into_iter()
                        .map(|part| match part {
                            CanonicalMessagePart::Text(text) => Ok(PromptPart::Text { text }),
                            _ => Err(CoreError::tavern_unsupported(
                                "Multimodal/tool prompt hooks are not yet implemented",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let content = if parts.len() == 1 {
                        let PromptPart::Text { text } = parts.into_iter().next().unwrap();
                        PromptContent::Text(text)
                    } else {
                        PromptContent::Parts(parts)
                    };
                    Ok(PromptMessage {
                        name: message.name,
                        role: match message.role {
                            CanonicalMessageRole::System => PromptRole::System,
                            CanonicalMessageRole::User => PromptRole::User,
                            CanonicalMessageRole::Assistant => PromptRole::Assistant,
                        },
                        content,
                    })
                })
                .collect::<Result<Vec<_>, CoreError>>()?,
        };
        let data = serde_json::to_value(data)
            .map_err(|_| CoreError::internal("Invalid prompt projection"))?;
        if data.to_string().len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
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
            control.pending_prompt = Some(PendingPrompt {
                request_id: request_id.clone(),
                reply,
            });
        }
        sink.add(serde_json::json!({
            "type":"prompt", "generation_id":generation_id, "request_id":request_id, "data":data,
        }));
        let data = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(CoreError::cancelled()),
            result = receiver => result.map_err(|_| CoreError::cancelled())?,
        };
        Ok(data
            .prompt
            .into_iter()
            .map(|message| CanonicalMessage {
                // A callback may reorder, replace or insert messages. These are request
                // DTOs; no canonical chat row is updated by a prompt hook.
                name: message.name.filter(|name| !name.is_empty()),
                source_message_id: None,
                role: match message.role {
                    PromptRole::System => CanonicalMessageRole::System,
                    PromptRole::User => CanonicalMessageRole::User,
                    PromptRole::Assistant => CanonicalMessageRole::Assistant,
                },
                parts: match message.content {
                    PromptContent::Text(text) => vec![CanonicalMessagePart::Text(text)],
                    PromptContent::Parts(parts) => parts
                        .into_iter()
                        .map(|PromptPart::Text { text }| CanonicalMessagePart::Text(text))
                        .collect(),
                },
            })
            .collect())
    }
}
