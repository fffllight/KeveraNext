use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    domain::{Message, MessagePart, MessageRole, MessageStatus},
    error::CoreError,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    Markdown,
    Json,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Json => "json",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown",
            Self::Json => "application/json",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationExport {
    pub format: String,
    pub version: u32,
    pub exported_at_ms: i64,
    pub conversation: ExportConversationData,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportConversationData {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_preset_name: Option<String>,
    pub created_at_ms: i64,
    pub messages: Vec<ExportMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportMessage {
    pub role: String,
    pub timestamp_ms: i64,
    pub parts: Vec<ExportMessagePart>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExportMessagePart {
    Text {
        text: String,
    },
    Image {
        filename: String,
        mime_type: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportAssetMeta {
    pub display_name: String,
    pub mime_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct ExportConversationHeader {
    pub title: String,
    pub character_name: Option<String>,
    pub persona_name: Option<String>,
    pub prompt_preset_name: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedExport {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

pub fn sanitize_filename(name: &str) -> String {
    let mut cleaned = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(
            c,
            '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\r' | '\n'
        ) {
            cleaned.push('_');
        } else {
            cleaned.push(c);
        }
    }
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "conversation".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn build_export_projection(
    header: ExportConversationHeader,
    exported_at_ms: i64,
    messages: Vec<Message>,
    asset_metadata_map: &std::collections::HashMap<String, ExportAssetMeta>,
) -> ConversationExport {
    let mut export_messages = Vec::new();

    for message in messages {
        match message.role {
            MessageRole::User => {
                let parts = project_parts(&message.parts, asset_metadata_map);
                if !parts.is_empty() {
                    export_messages.push(ExportMessage {
                        role: "user".to_owned(),
                        timestamp_ms: message.created_at_ms,
                        parts,
                    });
                }
            }
            MessageRole::Assistant => {
                // Strict privacy: Only complete assistant messages are exported.
                // Partial, generating, cancelled, failed, and interrupted messages are skipped.
                if message.status == MessageStatus::Complete {
                    let parts = project_parts(&message.parts, asset_metadata_map);
                    if !parts.is_empty() {
                        export_messages.push(ExportMessage {
                            role: "assistant".to_owned(),
                            timestamp_ms: message.created_at_ms,
                            parts,
                        });
                    }
                }
            }
            // System and tool messages are internal protocol items; strictly omitted from user export.
            MessageRole::System | MessageRole::Tool => {}
        }
    }

    ConversationExport {
        format: "kevera-conversation".to_owned(),
        version: 1,
        exported_at_ms,
        conversation: ExportConversationData {
            title: header.title,
            character_name: header.character_name,
            persona_name: header.persona_name,
            prompt_preset_name: header.prompt_preset_name,
            created_at_ms: header.created_at_ms,
            messages: export_messages,
        },
    }
}

fn project_parts(
    parts: &[MessagePart],
    asset_metadata_map: &std::collections::HashMap<String, ExportAssetMeta>,
) -> Vec<ExportMessagePart> {
    let mut result = Vec::new();
    for part in parts {
        match part {
            MessagePart::Text { text } => {
                if !text.is_empty() {
                    result.push(ExportMessagePart::Text { text: text.clone() });
                }
            }
            MessagePart::Image {
                attachment_id,
                mime_type,
                width,
                height,
                ..
            } => {
                let (filename, resolved_mime, resolved_w, resolved_h) =
                    if let Some(meta) = asset_metadata_map.get(attachment_id) {
                        (
                            meta.display_name.clone(),
                            meta.mime_type.clone(),
                            meta.width,
                            meta.height,
                        )
                    } else {
                        ("image".to_owned(), mime_type.clone(), *width, *height)
                    };

                result.push(ExportMessagePart::Image {
                    filename,
                    mime_type: resolved_mime,
                    width: resolved_w,
                    height: resolved_h,
                });
            }
            // Strict privacy: reasoning, drafts, tool calls, tool results, errors, references
            // are explicitly omitted from export!
            MessagePart::NativeReasoning { .. }
            | MessagePart::TaggedDraft { .. }
            | MessagePart::ToolCall { .. }
            | MessagePart::ToolResult { .. }
            | MessagePart::Reference { .. }
            | MessagePart::Error { .. }
            | MessagePart::File { .. } => {}
        }
    }
    result
}

pub fn render_markdown(export: &ConversationExport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", export.conversation.title));

    let mut metadata_lines = Vec::new();
    if let Some(char_name) = &export.conversation.character_name {
        metadata_lines.push(format!("Character: {char_name}"));
    }
    if let Some(persona_name) = &export.conversation.persona_name {
        metadata_lines.push(format!("Persona: {persona_name}"));
    }
    if let Some(preset_name) = &export.conversation.prompt_preset_name {
        metadata_lines.push(format!("Preset: {preset_name}"));
    }

    if !metadata_lines.is_empty() {
        for line in metadata_lines {
            out.push_str(&format!("{line}\n"));
        }
        out.push('\n');
    }

    out.push_str("---\n\n");

    let assistant_label = export
        .conversation
        .character_name
        .as_deref()
        .unwrap_or("Assistant");

    for message in &export.conversation.messages {
        let role_label = if message.role == "user" {
            "You"
        } else {
            assistant_label
        };

        out.push_str(&format!("## {role_label}\n\n"));

        for part in &message.parts {
            match part {
                ExportMessagePart::Text { text } => {
                    out.push_str(text);
                    out.push_str("\n\n");
                }
                ExportMessagePart::Image { filename, .. } => {
                    out.push_str(&format!("[Image: {filename}]\n\n"));
                }
            }
        }
    }

    out
}

pub fn render_json(export: &ConversationExport) -> Result<String, CoreError> {
    serde_json::to_string_pretty(export)
        .map_err(|e| CoreError::storage(format!("failed to serialize export json: {e}")))
}

pub fn prepare_export_file(
    root_dir: &Path,
    export: &ConversationExport,
    format: ExportFormat,
) -> Result<PreparedExport, CoreError> {
    let exports_dir = root_dir.join("tmp").join("exports");
    fs::create_dir_all(&exports_dir)
        .map_err(|e| CoreError::storage(format!("could not create exports directory: {e}")))?;

    let base_name = sanitize_filename(&export.conversation.title);
    let ext = format.extension();
    let suggested_filename = format!("{base_name}.{ext}");
    let unique_name = format!("{}_{suggested_filename}", Uuid::new_v4());
    let target_path = exports_dir.join(unique_name);

    let content = match format {
        ExportFormat::Markdown => render_markdown(export),
        ExportFormat::Json => render_json(export)?,
    };

    let mut file = File::create(&target_path)
        .map_err(|e| CoreError::storage(format!("could not create export file: {e}")))?;
    file.write_all(content.as_bytes())
        .map_err(|e| CoreError::storage(format!("could not write export content: {e}")))?;
    file.flush()
        .map_err(|e| CoreError::storage(format!("could not flush export file: {e}")))?;

    let local_path = target_path
        .to_str()
        .ok_or_else(|| CoreError::internal("invalid target export path"))?
        .to_owned();

    Ok(PreparedExport {
        local_path,
        suggested_filename,
        mime_type: format.mime_type().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_sanitization_removes_forbidden_characters() {
        assert_eq!(
            sanitize_filename("Hello/World\\Test:Foo*Bar?Baz\"One<Two>Three|Pipe"),
            "Hello_World_Test_Foo_Bar_Baz_One_Two_Three_Pipe"
        );
        assert_eq!(sanitize_filename("..."), "conversation");
        assert_eq!(sanitize_filename("   "), "conversation");
        assert_eq!(
            sanitize_filename("正常的中文标题 2026"),
            "正常的中文标题 2026"
        );
    }

    #[test]
    fn markdown_formatting_and_unicode_preservation() {
        let export = ConversationExport {
            format: "kevera-conversation".to_owned(),
            version: 1,
            exported_at_ms: 1000,
            conversation: ExportConversationData {
                title: "测试对话 ☕".to_owned(),
                character_name: Some("爱丽丝".to_owned()),
                persona_name: Some("Default".to_owned()),
                prompt_preset_name: Some("RP".to_owned()),
                created_at_ms: 500,
                messages: vec![
                    ExportMessage {
                        role: "user".to_owned(),
                        timestamp_ms: 600,
                        parts: vec![
                            ExportMessagePart::Text {
                                text: "你好！这是一段多行文本。\n第二行带有符号: #, ---, *粗体*"
                                    .to_owned(),
                            },
                            ExportMessagePart::Image {
                                filename: "test_pic.jpg".to_owned(),
                                mime_type: "image/jpeg".to_owned(),
                                width: Some(800),
                                height: Some(600),
                            },
                        ],
                    },
                    ExportMessage {
                        role: "assistant".to_owned(),
                        timestamp_ms: 700,
                        parts: vec![ExportMessagePart::Text {
                            text: "你好呀！很高兴认识你 🌸".to_owned(),
                        }],
                    },
                ],
            },
        };

        let md = render_markdown(&export);
        assert!(md.contains("# 测试对话 ☕"));
        assert!(md.contains("Character: 爱丽丝"));
        assert!(md.contains("## You"));
        assert!(md.contains("[Image: test_pic.jpg]"));
        assert!(md.contains("## 爱丽丝"));
        assert!(md.contains("你好呀！很高兴认识你 🌸"));
    }

    #[test]
    fn json_export_v1_schema_structure() {
        let export = ConversationExport {
            format: "kevera-conversation".to_owned(),
            version: 1,
            exported_at_ms: 12345678,
            conversation: ExportConversationData {
                title: "JSON Test".to_owned(),
                character_name: None,
                persona_name: None,
                prompt_preset_name: None,
                created_at_ms: 12345000,
                messages: vec![ExportMessage {
                    role: "user".to_owned(),
                    timestamp_ms: 12345100,
                    parts: vec![ExportMessagePart::Text {
                        text: "hello".to_owned(),
                    }],
                }],
            },
        };

        let json_str = render_json(&export).expect("json render");
        let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("parse json");
        assert_eq!(parsed["format"], "kevera-conversation");
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["conversation"]["title"], "JSON Test");
        assert_eq!(parsed["conversation"]["messages"][0]["role"], "user");
        assert_eq!(
            parsed["conversation"]["messages"][0]["parts"][0]["type"],
            "text"
        );
        assert_eq!(
            parsed["conversation"]["messages"][0]["parts"][0]["text"],
            "hello"
        );
    }
}
