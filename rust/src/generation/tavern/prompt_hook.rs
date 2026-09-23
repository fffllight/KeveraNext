use super::{CoreInner, TavernGenerationSink};
use crate::{
    error::CoreError,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

struct PendingPrompt {
    conversation_id: String,
    request_id: String,
    cancellation: CancellationToken,
    reply: oneshot::Sender<PromptData>,
}

/// Outbound prompt requests waiting for the Web `generate_after_data`/prompt
/// listeners. Helper generation and native `/trigger` share this one registry;
/// a generation id identifies at most one pending request at a time.
#[derive(Default)]
pub(crate) struct TavernPromptHooks {
    pending: Mutex<HashMap<String, PendingPrompt>>,
}

/// Everything a native session needs to hand its assembled prompt to the Web.
#[derive(Clone)]
pub(crate) struct TavernPromptHook {
    pub(crate) hooks: std::sync::Arc<TavernPromptHooks>,
    pub(crate) sink: std::sync::Arc<dyn TavernGenerationSink>,
}

/// The real request data behind the ST `generate_data` projection. Only values
/// Core owns are exposed: the model it selected, the sampling it resolved,
/// whether the provider request streams and the tools its runtime resolved.
/// `tool_choice` and provider-specific wire fields are deliberately absent
/// instead of being faked.
#[derive(Clone)]
pub(crate) struct PromptSettings {
    pub(crate) model: String,
    pub(crate) sampling: crate::provider::SamplingParameters,
    pub(crate) tools: Vec<crate::tool::ToolDefinition>,
}

/// The ST/OpenAI `tools` shape. It is the same projection the OpenAI adapter
/// serializes, so a listener reads what the provider would actually receive.
fn project_tool(definition: &crate::tool::ToolDefinition) -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": definition.name,
            "description": definition.description,
            "parameters": definition.input_schema,
        },
    })
}

/// The tool set a listener allowed. Kevera executes tools through its own
/// runtime, so a listener may drop a definition but never advertise one the
/// runtime cannot run; the accepted entries are rebuilt from Core's definitions
/// rather than from the listener payload.
#[derive(Default)]
pub(crate) struct ToolOverrides {
    kept: Option<Vec<String>>,
}

impl ToolOverrides {
    /// A missing or `null` `tools` value leaves the resolved set untouched; an
    /// explicit array is the listener's decision, including an empty one.
    fn parse(
        tools: Option<Vec<serde_json::Value>>,
        resolved: &[crate::tool::ToolDefinition],
    ) -> Result<Self, CoreError> {
        let Some(tools) = tools else {
            return Ok(Self { kept: None });
        };
        let mut kept: Vec<String> = Vec::with_capacity(tools.len());
        for tool in tools {
            let name = tool
                .get("function")
                .and_then(|function| function.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let Some(definition) = resolved.iter().find(|definition| definition.name == name)
            else {
                return Err(CoreError::tavern_unsupported(format!(
                    "Chat completion tool {name} is not owned by Kevera"
                )));
            };
            if project_tool(definition) != tool {
                return Err(CoreError::tavern_unsupported(format!(
                    "Chat completion tool {name} cannot be redefined"
                )));
            }
            if kept.iter().any(|existing| existing == name) {
                return Err(CoreError::invalid_input(
                    "Duplicate chat completion tool definition",
                ));
            }
            kept.push(definition.name.clone());
        }
        Ok(Self { kept: Some(kept) })
    }

    pub(crate) fn apply(
        self,
        resolved: Vec<crate::tool::ToolDefinition>,
    ) -> Vec<crate::tool::ToolDefinition> {
        let Some(kept) = self.kept else {
            return resolved;
        };
        kept.iter()
            .filter_map(|name| {
                resolved
                    .iter()
                    .find(|definition| &definition.name == name)
                    .cloned()
            })
            .collect()
    }
}

/// Sampling values a listener changed, keyed like ST `generate_data`. `None`
/// leaves the resolved value untouched; `Some(None)` clears it.
#[derive(Default)]
pub(crate) struct SamplingOverrides {
    values: std::collections::HashMap<String, Option<f64>>,
}

impl SamplingOverrides {
    fn parse(
        sampling: Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Result<Self, CoreError> {
        let mut values = std::collections::HashMap::new();
        for (key, value) in sampling.into_iter().flatten() {
            if ![
                "temperature",
                "top_p",
                "frequency_penalty",
                "presence_penalty",
                "max_tokens",
            ]
            .contains(&key.as_str())
            {
                return Err(CoreError::tavern_unsupported(format!(
                    "Chat completion setting {key} is not supported"
                )));
            }
            let parsed = match value {
                serde_json::Value::Null => None,
                serde_json::Value::Number(number) => Some(
                    number
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| {
                            CoreError::invalid_input("Invalid chat completion sampling value")
                        })?,
                ),
                _ => {
                    return Err(CoreError::invalid_input(
                        "Invalid chat completion sampling value",
                    ));
                }
            };
            values.insert(key, parsed);
        }
        Ok(Self { values })
    }

    pub(crate) fn apply(
        self,
        base: Option<crate::provider::SamplingParameters>,
    ) -> Result<Option<crate::provider::SamplingParameters>, CoreError> {
        let mut sampling = base.unwrap_or_default();
        for (key, value) in self.values {
            let target = match key.as_str() {
                "temperature" => &mut sampling.temperature,
                "top_p" => &mut sampling.top_p,
                "frequency_penalty" => &mut sampling.frequency_penalty,
                "presence_penalty" => &mut sampling.presence_penalty,
                _ => {
                    sampling.max_output_tokens = match value {
                        None => None,
                        Some(value)
                            if value.fract() == 0.0 && value >= 1.0 && value <= u32::MAX as f64 =>
                        {
                            Some(value as u64)
                        }
                        Some(_) => {
                            return Err(CoreError::invalid_input(
                                "Invalid chat completion max_tokens",
                            ));
                        }
                    };
                    continue;
                }
            };
            *target = value;
        }
        let empty = sampling.temperature.is_none()
            && sampling.top_p.is_none()
            && sampling.frequency_penalty.is_none()
            && sampling.presence_penalty.is_none()
            && sampling.max_output_tokens.is_none();
        Ok(if empty { None } else { Some(sampling) })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptData {
    prompt: Vec<PromptMessage>,
    /// Indices of the original message objects still present after Web listeners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_indices: Option<Vec<Option<usize>>>,
    /// Sampling values the Web listeners changed, keyed like ST `generate_data`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sampling: Option<serde_json::Map<String, serde_json::Value>>,
    /// Tools the Web listeners kept, in the ST/OpenAI wire shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<serde_json::Value>>,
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

fn project_prompt(messages: &[CanonicalMessage]) -> Result<PromptData, CoreError> {
    Ok(PromptData {
        source_indices: None,
        sampling: None,
        tools: None,
        prompt: messages
            .iter()
            .map(|message| {
                let parts = message
                    .parts
                    .iter()
                    .map(|part| match part {
                        CanonicalMessagePart::Text(text) => {
                            Ok(PromptPart::Text { text: text.clone() })
                        }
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
                    name: message.name.clone(),
                    role: match message.role {
                        CanonicalMessageRole::System => PromptRole::System,
                        CanonicalMessageRole::User => PromptRole::User,
                        CanonicalMessageRole::Assistant => PromptRole::Assistant,
                    },
                    content,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?,
    })
}

fn into_messages(
    data: PromptData,
    originals: &[CanonicalMessage],
) -> Result<Vec<CanonicalMessage>, CoreError> {
    let indices = data
        .source_indices
        .unwrap_or_else(|| vec![None; data.prompt.len()]);
    if indices.len() != data.prompt.len() {
        return Err(CoreError::invalid_input(
            "Prompt source identity count changed",
        ));
    }
    let mut seen = HashSet::new();
    for index in indices.iter().flatten() {
        if *index >= originals.len() || !seen.insert(*index) {
            return Err(CoreError::invalid_input("Invalid prompt source identity"));
        }
    }
    let mut messages: Vec<CanonicalMessage> = data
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
        .collect();
    for (message, index) in messages.iter_mut().zip(indices) {
        if let Some(original) = index.and_then(|index| originals.get(index))
            && message.role == original.role
            && message.name == original.name
        {
            message.source_message_id = original.source_message_id.clone();
        }
    }
    Ok(messages)
}

impl TavernPromptHooks {
    pub(crate) async fn request(
        &self,
        conversation_id: &str,
        generation_id: &str,
        messages: Vec<CanonicalMessage>,
        settings: &PromptSettings,
        cancellation: &CancellationToken,
        sink: &dyn TavernGenerationSink,
    ) -> Result<(Vec<CanonicalMessage>, SamplingOverrides, ToolOverrides), CoreError> {
        let data = project_prompt(&messages)?;
        let data = serde_json::to_value(data)
            .map_err(|_| CoreError::internal("Invalid prompt projection"))?;
        if data.to_string().len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let projected_tools = settings.tools.clone();
        let projection = serde_json::json!({
            "model": settings.model,
            // Kevera always consumes the provider stream; the value is reported
            // for listeners that branch on it, not as a request option.
            "stream": true,
            "sampling": {
                "temperature": settings.sampling.temperature,
                "top_p": settings.sampling.top_p,
                "frequency_penalty": settings.sampling.frequency_penalty,
                "presence_penalty": settings.sampling.presence_penalty,
                "max_tokens": settings.sampling.max_output_tokens,
            },
            "tools": projected_tools.iter().map(project_tool).collect::<Vec<_>>(),
        });
        let request_id = uuid::Uuid::new_v4().to_string();
        let (reply, receiver) = oneshot::channel();
        {
            let mut pending = self
                .pending
                .lock()
                .map_err(|_| CoreError::internal("Tavern prompt hook lock poisoned"))?;
            if pending.contains_key(generation_id) {
                return Err(CoreError::tavern_conflict(
                    "Prompt hook is already waiting for this generation",
                ));
            }
            pending.insert(
                generation_id.to_owned(),
                PendingPrompt {
                    conversation_id: conversation_id.to_owned(),
                    request_id: request_id.clone(),
                    cancellation: cancellation.clone(),
                    reply,
                },
            );
        }
        sink.add(serde_json::json!({
            "type":"prompt", "generation_id":generation_id, "request_id":request_id,
            "data":data, "settings":projection,
        }));
        let result = tokio::select! {
            biased;
            _ = cancellation.cancelled() => Err(CoreError::cancelled()),
            result = receiver => result.map_err(|_| CoreError::cancelled()),
        };
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(generation_id);
        }
        let mut data = result?;
        let sampling = SamplingOverrides::parse(data.sampling.take())?;
        let tools = ToolOverrides::parse(data.tools.take(), &projected_tools)?;
        Ok((into_messages(data, &messages)?, sampling, tools))
    }

    pub(crate) fn complete(
        &self,
        conversation_id: &str,
        generation_id: &str,
        request_id: &str,
        data_json: &str,
    ) -> Result<(), CoreError> {
        if data_json.len() > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        let data: PromptData = serde_json::from_str(data_json).map_err(|_| {
            CoreError::tavern_unsupported("Prompt hooks currently require plain text messages")
        })?;
        if data.prompt.is_empty() {
            return Err(CoreError::invalid_input("Prompt hook removed all messages"));
        }
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| CoreError::internal("Tavern prompt hook lock poisoned"))?;
        let entry = pending
            .get(generation_id)
            .ok_or_else(|| CoreError::tavern_conflict("Prompt generation is no longer active"))?;
        if entry.conversation_id != conversation_id
            || entry.cancellation.is_cancelled()
            || entry.request_id != request_id
        {
            return Err(CoreError::tavern_conflict(
                "Prompt request identity changed",
            ));
        }
        let entry = pending
            .remove(generation_id)
            .expect("pending prompt checked above");
        drop(pending);
        entry
            .reply
            .send(data)
            .map_err(|_| CoreError::tavern_conflict("Prompt generation stopped waiting"))
    }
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
        self.tavern_prompt_hooks
            .complete(conversation_id, generation_id, request_id, data_json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_role_prompt_reorder_keeps_each_message_source_identity() {
        let originals = [
            CanonicalMessage {
                role: CanonicalMessageRole::User,
                name: None,
                source_message_id: Some("first".into()),
                parts: vec![CanonicalMessagePart::Text("A".into())],
            },
            CanonicalMessage {
                role: CanonicalMessageRole::User,
                name: None,
                source_message_id: Some("second".into()),
                parts: vec![CanonicalMessagePart::Text("B".into())],
            },
        ];
        let reordered = PromptData {
            prompt: vec![
                PromptMessage {
                    role: PromptRole::User,
                    name: None,
                    content: PromptContent::Text("B".into()),
                },
                PromptMessage {
                    role: PromptRole::User,
                    name: None,
                    content: PromptContent::Text("A".into()),
                },
            ],
            sampling: None,
            tools: None,
            source_indices: Some(vec![Some(1), Some(0)]),
        };
        let messages = into_messages(reordered, &originals).unwrap();
        assert_eq!(messages[0].source_message_id.as_deref(), Some("second"));
        assert_eq!(messages[1].source_message_id.as_deref(), Some("first"));

        let duplicate = PromptData {
            prompt: vec![
                PromptMessage {
                    role: PromptRole::User,
                    name: None,
                    content: PromptContent::Text("A".into()),
                },
                PromptMessage {
                    role: PromptRole::User,
                    name: None,
                    content: PromptContent::Text("B".into()),
                },
            ],
            sampling: None,
            tools: None,
            source_indices: Some(vec![Some(0), Some(0)]),
        };
        assert_eq!(
            into_messages(duplicate, &originals).unwrap_err().code,
            "invalid_input"
        );
    }
}
