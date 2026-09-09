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
        Self::project_with_partial(messages, current_user_message_id, false)
    }

    pub(crate) fn project_tavern(
        messages: Vec<Message>,
    ) -> Result<ProjectedConversation, CoreError> {
        Self::project_with_partial(messages, None, true)
    }

    fn project_with_partial(
        messages: Vec<Message>,
        current_user_message_id: Option<&str>,
        include_partial: bool,
    ) -> Result<ProjectedConversation, CoreError> {
        let mut projected = Vec::new();
        for message in messages {
            if message.status != MessageStatus::Complete
                && (!include_partial || message.status == MessageStatus::Generating)
            {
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
                    MessagePart::Image {
                        attachment_id,
                        mime_type,
                        width,
                        height,
                        ..
                    } => {
                        if role != CanonicalMessageRole::User {
                            return Err(CoreError::invalid_input(
                                "Assistant image parts are not supported by context projection.",
                            ));
                        }
                        parts.push(CanonicalMessagePart::Image {
                            asset_id: attachment_id,
                            mime_type,
                            width,
                            height,
                        });
                    }
                    MessagePart::NativeReasoning { .. }
                    | MessagePart::TaggedDraft { .. }
                    | MessagePart::ToolCall { .. }
                    | MessagePart::ToolResult { .. }
                    | MessagePart::Error { .. } => {}
                    MessagePart::File { .. } | MessagePart::Reference { .. } => {
                        return Err(CoreError::invalid_input(
                            "The conversation contains content unsupported by context projection.",
                        ));
                    }
                }
            }
            if !parts.is_empty() {
                projected.push(CanonicalMessage {
                    name: None,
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
    fn tavern_history_keeps_only_public_parts_of_terminal_messages() {
        let messages = [
            MessageStatus::Complete,
            MessageStatus::Cancelled,
            MessageStatus::Failed,
            MessageStatus::Interrupted,
            MessageStatus::Generating,
        ]
        .into_iter()
        .map(|status| {
            let mut value = message(
                MessageRole::Assistant,
                vec![
                    MessagePart::Text {
                        text: status.as_str().into(),
                    },
                    MessagePart::NativeReasoning {
                        text: "PRIVATE".into(),
                    },
                    MessagePart::Error {
                        kind: "internal".into(),
                        message: "ERROR_ONLY".into(),
                    },
                ],
            );
            value.id = status.as_str().into();
            value.status = status;
            value
        })
        .collect::<Vec<_>>();
        let native = ContextProjection::project(messages.clone(), None).unwrap();
        assert_eq!(native.messages.len(), 1);
        let tavern = ContextProjection::project_tavern(messages).unwrap();
        assert_eq!(
            tavern
                .messages
                .iter()
                .map(|m| m.parts.clone())
                .collect::<Vec<_>>(),
            ["complete", "cancelled", "failed", "interrupted"]
                .map(|text| vec![CanonicalMessagePart::Text(text.into())])
        );
        let mut empty = message(
            MessageRole::Assistant,
            vec![MessagePart::Error {
                kind: "internal".into(),
                message: "ERROR_ONLY".into(),
            }],
        );
        empty.status = MessageStatus::Failed;
        assert!(
            ContextProjection::project_tavern(vec![empty])
                .unwrap()
                .messages
                .is_empty()
        );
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
                            attachments: Vec::new(),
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
                name: None,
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

    #[test]
    fn user_images_are_projected_and_order_is_preserved() {
        let msg = message(
            MessageRole::User,
            vec![
                MessagePart::Text {
                    text: "Text A".to_owned(),
                },
                MessagePart::Image {
                    attachment_id: "asset-1".to_owned(),
                    reference: "assets/asset-1.png".to_owned(),
                    mime_type: "image/png".to_owned(),
                    width: Some(800),
                    height: Some(600),
                },
                MessagePart::Text {
                    text: "Text B".to_owned(),
                },
                MessagePart::Image {
                    attachment_id: "asset-2".to_owned(),
                    reference: "assets/asset-2.jpg".to_owned(),
                    mime_type: "image/jpeg".to_owned(),
                    width: None,
                    height: None,
                },
            ],
        );
        let projected = ContextProjection::project(vec![msg], None).unwrap();
        assert_eq!(projected.messages.len(), 1);
        assert_eq!(
            projected.messages[0].parts,
            vec![
                CanonicalMessagePart::Text("Text A".to_owned()),
                CanonicalMessagePart::Image {
                    asset_id: "asset-1".to_owned(),
                    mime_type: "image/png".to_owned(),
                    width: Some(800),
                    height: Some(600),
                },
                CanonicalMessagePart::Text("Text B".to_owned()),
                CanonicalMessagePart::Image {
                    asset_id: "asset-2".to_owned(),
                    mime_type: "image/jpeg".to_owned(),
                    width: None,
                    height: None,
                },
            ]
        );
    }

    #[test]
    fn assistant_image_part_is_explicitly_rejected() {
        let msg = message(
            MessageRole::Assistant,
            vec![MessagePart::Image {
                attachment_id: "asset-1".to_owned(),
                reference: "assets/asset-1.png".to_owned(),
                mime_type: "image/png".to_owned(),
                width: Some(800),
                height: Some(600),
            }],
        );
        let result = ContextProjection::project(vec![msg], None);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .debug_context
                .contains("Assistant image parts are not supported")
        );
    }
}
