use crate::{
    domain::{Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectedConversation {
    pub messages: Vec<CanonicalMessage>,
}

pub(crate) struct ContextProjection;

impl ContextProjection {
    pub(crate) fn project(
        messages: Vec<Message>,
        current_user_message_id: Option<&str>,
    ) -> Result<ProjectedConversation, CoreError> {
        let mut projected = Vec::new();
        for message in messages {
            if message.status != MessageStatus::Complete {
                continue;
            }
            if current_user_message_id == Some(message.id.as_str()) {
                continue;
            }
            let role = match message.role {
                MessageRole::System => CanonicalMessageRole::System,
                MessageRole::User => CanonicalMessageRole::User,
                MessageRole::Assistant => CanonicalMessageRole::Assistant,
                MessageRole::Tool => {
                    return Err(CoreError::invalid_input(
                        "Standalone tool messages are not supported by context projection.",
                    ));
                }
            };
            let mut parts = Vec::new();
            for part in message.parts {
                match part {
                    MessagePart::Text { text } => {
                        if !text.is_empty() {
                            parts.push(CanonicalMessagePart::Text(text));
                        }
                    }
                    MessagePart::NativeReasoning { .. }
                    | MessagePart::TaggedDraft { .. }
                    | MessagePart::ToolCall { .. }
                    | MessagePart::ToolResult { .. }
                    | MessagePart::Error { .. } => {}
                    MessagePart::Image { .. }
                    | MessagePart::File { .. }
                    | MessagePart::Reference { .. } => {
                        return Err(CoreError::invalid_input(
                            "The conversation contains content unsupported by context projection.",
                        ));
                    }
                }
            }
            if !parts.is_empty() {
                projected.push(CanonicalMessage {
                    source_message_id: Some(message.id),
                    role,
                    parts,
                });
            }
        }
        Ok(ProjectedConversation {
            messages: projected,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::{ToolCall, ToolResult};
    use serde_json::json;

    fn message(role: MessageRole, parts: Vec<MessagePart>) -> Message {
        Message {
            id: "message-1".to_owned(),
            conversation_id: "conversation-1".to_owned(),
            generation_id: None,
            role,
            status: MessageStatus::Complete,
            parts,
            created_at_ms: 0,
        }
    }

    #[test]
    fn future_context_keeps_final_text_and_excludes_private_or_ui_parts() {
        let projected = ContextProjection::project(
            vec![message(
                MessageRole::Assistant,
                vec![
                    MessagePart::NativeReasoning {
                        text: "SECRET_CHAIN".to_owned(),
                    },
                    MessagePart::TaggedDraft {
                        text: "PRIVATE_DRAFT".to_owned(),
                    },
                    MessagePart::ToolCall {
                        call: ToolCall {
                            id: "call-1".to_owned(),
                            name: "echo".to_owned(),
                            arguments: json!({"secret": "tool input"}),
                        },
                    },
                    MessagePart::ToolResult {
                        call_id: "call-1".to_owned(),
                        name: "echo".to_owned(),
                        result: ToolResult::Success {
                            output: json!({"secret": "tool output"}),
                        },
                    },
                    MessagePart::Error {
                        kind: "ui".to_owned(),
                        message: "UI_ONLY_ERROR".to_owned(),
                    },
                    MessagePart::Text {
                        text: "FINAL".to_owned(),
                    },
                ],
            )],
            None,
        )
        .unwrap();

        assert_eq!(
            projected.messages,
            vec![CanonicalMessage {
                source_message_id: Some("message-1".to_owned()),
                role: CanonicalMessageRole::Assistant,
                parts: vec![CanonicalMessagePart::Text("FINAL".to_owned())],
            }]
        );
    }

    #[test]
    fn incomplete_messages_are_not_projected() {
        let mut incomplete = message(
            MessageRole::Assistant,
            vec![MessagePart::Text {
                text: "partial".to_owned(),
            }],
        );
        incomplete.status = MessageStatus::Cancelled;

        assert!(
            ContextProjection::project(vec![incomplete], None)
                .unwrap()
                .messages
                .is_empty()
        );
    }

    #[test]
    fn current_user_message_is_removed_from_history_before_assembly() {
        let current = message(
            MessageRole::User,
            vec![MessagePart::Text {
                text: "current".to_owned(),
            }],
        );
        assert!(
            ContextProjection::project(vec![current], Some("message-1"))
                .unwrap()
                .messages
                .is_empty()
        );
    }
}
