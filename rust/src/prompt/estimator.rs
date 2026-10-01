use crate::provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole};

/// Flat image heuristic; actual provider tokenization can exceed this estimate.
pub(crate) const IMAGE_TOKEN_ESTIMATE: u64 = 1024;

/// Conservative framing overhead per canonical message (role, delimiters, name wraps).
pub(crate) const MESSAGE_OVERHEAD_TOKENS: u64 = 4;

/// Determine whether a character belongs to CJK unified ideographs, extensions, or CJK scripts.
pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{4E00}'..='\u{9FFF}'   // CJK Unified Ideographs
        | '\u{3400}'..='\u{4DBF}' // CJK Extension A
        | '\u{20000}'..='\u{2A6DF}' // CJK Extension B
        | '\u{F900}'..='\u{FAFF}' // CJK Compatibility Ideographs
        | '\u{3000}'..='\u{303F}' // CJK Symbols and Punctuation
        | '\u{FF00}'..='\u{FFEF}' // Halfwidth and Fullwidth Forms
        | '\u{3040}'..='\u{309F}' // Hiragana
        | '\u{30A0}'..='\u{30FF}' // Katakana
        | '\u{AC00}'..='\u{D7AF}' // Hangul Syllables
    )
}

/// Provider-independent token heuristic, not an upper bound on provider usage:
/// - 1 token per CJK character
/// - 1 token per 4 ASCII characters, rounded up
/// - 1 token per UTF-8 byte for other Unicode characters
pub(crate) fn estimate_text_tokens(text: &str) -> u64 {
    let mut cjk_count = 0u64;
    let mut ascii_count = 0u64;
    let mut other_unicode_bytes = 0u64;

    for c in text.chars() {
        if is_cjk(c) {
            cjk_count += 1;
        } else if c.is_ascii() {
            ascii_count += 1;
        } else {
            other_unicode_bytes += c.len_utf8() as u64;
        }
    }

    let ascii_tokens = if ascii_count == 0 {
        0
    } else {
        ascii_count.div_ceil(4)
    };

    cjk_count + ascii_tokens + other_unicode_bytes
}

/// Estimate tokens consumed by a canonical message:
/// text parts + image parts + framing overhead.
pub(crate) fn estimate_message_tokens(
    _role: CanonicalMessageRole,
    parts: &[CanonicalMessagePart],
) -> u64 {
    let mut tokens = MESSAGE_OVERHEAD_TOKENS;
    for part in parts {
        match part {
            CanonicalMessagePart::Text(text) | CanonicalMessagePart::Reasoning(text) => {
                tokens += estimate_text_tokens(text);
            }
            CanonicalMessagePart::Image { .. } => {
                tokens += IMAGE_TOKEN_ESTIMATE;
            }
            CanonicalMessagePart::ToolCall(call) => {
                let args_str = call.arguments.to_string();
                tokens += estimate_text_tokens(&call.name)
                    + estimate_text_tokens(&args_str)
                    + MESSAGE_OVERHEAD_TOKENS;
            }
            CanonicalMessagePart::ToolResult { name, result, .. } => {
                let result_str = match result {
                    crate::tool::ToolResult::Success {
                        output,
                        attachments,
                    } => {
                        tokens += attachments.len() as u64 * IMAGE_TOKEN_ESTIMATE;
                        output.to_string()
                    }
                    crate::tool::ToolResult::Failure { error } => error.message.clone(),
                };
                tokens += estimate_text_tokens(name)
                    + estimate_text_tokens(&result_str)
                    + MESSAGE_OVERHEAD_TOKENS;
            }
        }
    }
    tokens
}

/// Helper to estimate tokens for a `CanonicalMessage`.
pub(crate) fn estimate_canonical_message_tokens(message: &CanonicalMessage) -> u64 {
    estimate_message_tokens(message.role, &message.parts)
        + message.name.as_deref().map_or(0, estimate_text_tokens)
}

pub(crate) fn estimate_tool_definitions_tokens(tools: &[crate::tool::ToolDefinition]) -> u64 {
    tools
        .iter()
        .map(|tool| {
            MESSAGE_OVERHEAD_TOKENS
                + estimate_text_tokens(&tool.name)
                + estimate_text_tokens(&tool.description)
                + estimate_text_tokens(&tool.input_schema.to_string())
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn participant_name_is_charged_even_for_empty_content() {
        let mut message = CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::System,
            parts: vec![CanonicalMessagePart::Text(String::new())],
        };
        let unnamed = estimate_canonical_message_tokens(&message);
        message.name = Some("example_assistant".into());
        assert_eq!(
            estimate_canonical_message_tokens(&message),
            unnamed + estimate_text_tokens("example_assistant")
        );
    }

    #[test]
    fn empty_text_is_message_overhead_only() {
        assert_eq!(estimate_text_tokens(""), 0);
        let msg = CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::System,
            parts: vec![CanonicalMessagePart::Text(String::new())],
        };
        assert_eq!(estimate_canonical_message_tokens(&msg), 4);
    }

    #[test]
    fn latin_text_quarter_ratio() {
        let text_100_a = "a".repeat(100);
        assert_eq!(estimate_text_tokens(&text_100_a), 25);
        let text_101_a = "a".repeat(101);
        assert_eq!(estimate_text_tokens(&text_101_a), 26);
    }

    #[test]
    fn cjk_text_one_per_char() {
        assert_eq!(estimate_text_tokens("你好世界"), 4);
        assert_eq!(estimate_text_tokens("こんにちは"), 5);
        assert_eq!(estimate_text_tokens("안녕하세요"), 5);
    }

    #[test]
    fn mixed_text_sums_components() {
        // "你好 abcd!" -> CJK: 2, ASCII: 6 -> 6/4 ceil = 2 -> total 4
        assert_eq!(estimate_text_tokens("你好 abcd!"), 4);
    }

    #[test]
    fn non_cjk_unicode_uses_utf8_byte_upper_bound() {
        assert_eq!(estimate_text_tokens("é"), 2);
        assert_eq!(estimate_text_tokens("🙂"), 4);
        assert_eq!(estimate_text_tokens("𝄞"), 4);
        assert_eq!(estimate_text_tokens("a🙂b"), 5);
    }

    #[test]
    fn long_conversation_estimate_is_monotonic() {
        let mut text = String::new();
        let mut prev = 0;
        for word in [
            "Hello", " ", "world", "，", "这是", "一段", "测试", "文本", "!",
        ] {
            text.push_str(word);
            let cur = estimate_text_tokens(&text);
            assert!(cur >= prev, "estimate must be monotonic: {cur} >= {prev}");
            prev = cur;
        }
    }

    #[test]
    fn image_part_charges_conservative_constant() {
        let msg = CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Image {
                asset_id: "img-1".to_owned(),
                mime_type: "image/png".to_owned(),
                width: None,
                height: None,
            }],
        };
        assert_eq!(estimate_canonical_message_tokens(&msg), 1024 + 4);
    }

    #[test]
    fn message_with_image_and_text_sums_both() {
        let msg = CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::User,
            parts: vec![
                CanonicalMessagePart::Text("你好世界".to_owned()),
                CanonicalMessagePart::Image {
                    asset_id: "img-1".to_owned(),
                    mime_type: "image/jpeg".to_owned(),
                    width: Some(1920),
                    height: Some(1080),
                },
            ],
        };
        // 4 (text) + 1024 (image) + 4 (overhead) = 1032
        assert_eq!(estimate_canonical_message_tokens(&msg), 1032);
    }
}
