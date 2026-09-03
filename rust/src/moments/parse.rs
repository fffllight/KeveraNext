use serde_json::Value;

use crate::error::CoreError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentReactionDraft {
    pub like: bool,
    pub comment: Option<String>,
}

fn strip_markdown_fences(input: &str) -> &str {
    let trimmed = input.trim();
    if trimmed.starts_with("```") {
        let after_opening = if let Some(idx) = trimmed.find('\n') {
            &trimmed[idx + 1..]
        } else {
            &trimmed[3..]
        };
        if let Some(end_idx) = after_opening.rfind("```") {
            after_opening[..end_idx].trim()
        } else {
            after_opening.trim()
        }
    } else {
        trimmed
    }
}

pub fn strip_outer_quotes(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.len() >= 2 {
        let first = trimmed.chars().next().unwrap();
        let last = trimmed.chars().last().unwrap();
        let is_ascii_quote = first == '"' && last == '"';
        let is_single_quote = first == '\'' && last == '\'';
        let is_cjk_quote = (first == '“' && last == '”') || (first == '「' && last == '」');

        if is_ascii_quote || is_single_quote || is_cjk_quote {
            let inner = &trimmed[first.len_utf8()..trimmed.len() - last.len_utf8()];
            // Only strip if the inner string does not contain the same quote delimiters
            if !inner.contains(first) && !inner.contains(last) {
                return inner.trim().to_owned();
            }
        }
    }
    trimmed.to_owned()
}

pub fn parse_post_reply(text: &str) -> Result<(String, Option<String>), CoreError> {
    let stripped = strip_markdown_fences(text);
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        if start < end {
            let json_candidate = &stripped[start..=end];
            if let Ok(val) = serde_json::from_str::<Value>(json_candidate) {
                let body = val
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .unwrap_or_default();
                let prompt = val
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);

                if !body.is_empty() {
                    return Ok((body.to_owned(), prompt));
                } else {
                    return Err(CoreError::protocol("Post body is empty"));
                }
            }
        }
    }

    // Fallback if JSON was missing or invalid
    let fallback = stripped.trim();
    if !fallback.is_empty() {
        Ok((fallback.to_owned(), None))
    } else {
        Err(CoreError::protocol("Post body is empty"))
    }
}

pub fn parse_reaction_reply(text: &str) -> Result<MomentReactionDraft, CoreError> {
    let stripped = strip_markdown_fences(text);
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        if start < end {
            let json_candidate = &stripped[start..=end];
            if let Ok(val) = serde_json::from_str::<Value>(json_candidate) {
                let like = match val.get("like") {
                    Some(Value::Bool(b)) => *b,
                    Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
                    _ => false,
                };
                let comment = val
                    .get("comment")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| strip_outer_quotes(s));

                return Ok(MomentReactionDraft { like, comment });
            }
        }
    }

    // Fallback when not valid JSON
    let fallback = stripped.trim();
    if fallback.is_empty() {
        // Empty content means silence
        Ok(MomentReactionDraft {
            like: false,
            comment: None,
        })
    } else {
        // Non-empty string is treated as comment
        Ok(MomentReactionDraft {
            like: false,
            comment: Some(strip_outer_quotes(fallback)),
        })
    }
}
