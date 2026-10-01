#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasoningEffort {
    Off,
    Auto,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ReasoningEffort {
    pub fn parse(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("none") {
            Some(Self::Off)
        } else if trimmed.eq_ignore_ascii_case("auto") {
            Some(Self::Auto)
        } else if trimmed.eq_ignore_ascii_case("minimal") {
            Some(Self::Minimal)
        } else if trimmed.eq_ignore_ascii_case("low") {
            Some(Self::Low)
        } else if trimmed.eq_ignore_ascii_case("medium") {
            Some(Self::Medium)
        } else if trimmed.eq_ignore_ascii_case("high") {
            Some(Self::High)
        } else if trimmed.eq_ignore_ascii_case("xhigh")
            || trimmed.eq_ignore_ascii_case("x-high")
            || trimmed.eq_ignore_ascii_case("x_high")
        {
            Some(Self::XHigh)
        } else if trimmed.eq_ignore_ascii_case("max") {
            Some(Self::Max)
        } else {
            None
        }
    }

    pub fn wire_name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn ladder_rank(self) -> Option<u8> {
        match self {
            Self::Minimal => Some(1),
            Self::Low => Some(2),
            Self::Medium => Some(3),
            Self::High => Some(4),
            Self::XHigh => Some(5),
            Self::Max => Some(6),
            Self::Off | Self::Auto => None,
        }
    }
}

/// Clamp a ladder effort level to a supported list using round-up-first rule.
/// If target is in supported, return it.
/// Otherwise search upward for the lowest rank supported item.
/// If no higher rank supported item exists, search downward for the highest rank supported item.
pub fn clamp_ladder(
    target: ReasoningEffort,
    supported: &[ReasoningEffort],
) -> Option<ReasoningEffort> {
    if supported.contains(&target) {
        return Some(target);
    }
    let target_rank = target.ladder_rank()?;

    // Search upward: smallest rank > target_rank
    let upward = supported
        .iter()
        .copied()
        .filter_map(|e| e.ladder_rank().map(|r| (r, e)))
        .filter(|&(r, _)| r > target_rank)
        .min_by_key(|&(r, _)| r)
        .map(|(_, e)| e);

    if let Some(up) = upward {
        return Some(up);
    }

    // Search downward: largest rank < target_rank
    supported
        .iter()
        .copied()
        .filter_map(|e| e.ladder_rank().map(|r| (r, e)))
        .filter(|&(r, _)| r < target_rank)
        .max_by_key(|&(r, _)| r)
        .map(|(_, e)| e)
}

fn has_delimited_segment(model: &str, token: &str, prefixes: &[char], suffixes: &[char]) -> bool {
    let mut start = 0;
    while let Some(pos) = model[start..].find(token) {
        let idx = start + pos;
        let prefix_ok = idx == 0
            || model[..idx]
                .chars()
                .last()
                .is_some_and(|c| prefixes.contains(&c));
        let end_idx = idx + token.len();
        let suffix_ok = end_idx == model.len()
            || model[end_idx..]
                .chars()
                .next()
                .is_some_and(|c| suffixes.contains(&c));
        if prefix_ok && suffix_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

const STD_PREFIXES: &[char] = &['/', '_', ':', '@'];
const STD_SUFFIXES: &[char] = &['-', '.'];

fn match_gpt5_6(model: &str) -> bool {
    // Plan R2 row: `(^|[/_:@])gpt-5.6(-(sol|terra|luna))?($|[.@])`
    // Reuse has_delimited_segment so the prefix delimiter is honored for
    // mid-string occurrences (e.g. "openai/gpt-5.6") and undelimited
    // occurrences (e.g. "fake-gpt-5.6.mini") are rejected.
    ["gpt-5.6", "gpt-5.6-sol", "gpt-5.6-terra", "gpt-5.6-luna"]
        .iter()
        .any(|token| has_delimited_segment(model, token, STD_PREFIXES, &['.', '@']))
}

fn match_model_prefix(model: &str, prefix: &str, suffixes: &[char]) -> bool {
    if let Some(rest) = model.strip_prefix(prefix)
        && (rest.is_empty() || rest.chars().next().is_some_and(|c| suffixes.contains(&c)))
    {
        return true;
    }
    false
}

enum OpenAiFamily {
    DeepSeek,
    MimoV2,
    KimiK3,
    Grok46,
    Grok45,
    MuseSpark11,
    Gpt56,
    Gpt55Pro,
    Gpt55,
    Gpt54Pro,
    Gpt54,
    Gpt53ChatLatest,
    Gpt53Codex,
    Gpt53Null,
    Gpt52Pro,
    Gpt52Codex,
    Gpt52ChatLatest,
    Gpt52,
    Gpt51ChatLatest,
    Gpt51,
    Gpt5Pro,
    Gpt5Null,
    Gpt5Base,
    Unknown,
}

fn classify_openai_model(m: &str) -> OpenAiFamily {
    if m.contains("deepseek") {
        return OpenAiFamily::DeepSeek;
    }
    if has_delimited_segment(m, "mimo-v2", STD_PREFIXES, STD_SUFFIXES) {
        return OpenAiFamily::MimoV2;
    }
    if has_delimited_segment(m, "kimi-k3", STD_PREFIXES, STD_SUFFIXES) {
        return OpenAiFamily::KimiK3;
    }
    if has_delimited_segment(m, "grok-4.6", STD_PREFIXES, STD_SUFFIXES) {
        return OpenAiFamily::Grok46;
    }
    if has_delimited_segment(m, "grok-4.5", STD_PREFIXES, STD_SUFFIXES) {
        return OpenAiFamily::Grok45;
    }
    if has_delimited_segment(m, "muse-spark-1.1", STD_PREFIXES, STD_SUFFIXES) {
        return OpenAiFamily::MuseSpark11;
    }
    if match_gpt5_6(m) {
        return OpenAiFamily::Gpt56;
    }
    if match_model_prefix(m, "gpt-5.5-pro", STD_SUFFIXES) {
        return OpenAiFamily::Gpt55Pro;
    }
    if match_model_prefix(m, "gpt-5.5", STD_SUFFIXES) {
        return OpenAiFamily::Gpt55;
    }
    if match_model_prefix(m, "gpt-5.4-pro", STD_SUFFIXES) {
        return OpenAiFamily::Gpt54Pro;
    }
    if match_model_prefix(m, "gpt-5.4", STD_SUFFIXES) {
        return OpenAiFamily::Gpt54;
    }
    if match_model_prefix(m, "gpt-5.3-chat-latest", STD_SUFFIXES) {
        return OpenAiFamily::Gpt53ChatLatest;
    }
    if match_model_prefix(m, "gpt-5.3-codex", STD_SUFFIXES) {
        return OpenAiFamily::Gpt53Codex;
    }
    if match_model_prefix(m, "gpt-5.3-pro", STD_SUFFIXES)
        || match_model_prefix(m, "gpt-5.3", STD_SUFFIXES)
    {
        return OpenAiFamily::Gpt53Null;
    }
    if match_model_prefix(m, "gpt-5.2-pro", STD_SUFFIXES) {
        return OpenAiFamily::Gpt52Pro;
    }
    if match_model_prefix(m, "gpt-5.2-codex", STD_SUFFIXES) {
        return OpenAiFamily::Gpt52Codex;
    }
    if match_model_prefix(m, "gpt-5.2-chat-latest", STD_SUFFIXES) {
        return OpenAiFamily::Gpt52ChatLatest;
    }
    if match_model_prefix(m, "gpt-5.2", STD_SUFFIXES) {
        return OpenAiFamily::Gpt52;
    }
    if match_model_prefix(m, "gpt-5.1-chat-latest", STD_SUFFIXES) {
        return OpenAiFamily::Gpt51ChatLatest;
    }
    if match_model_prefix(m, "gpt-5.1", STD_SUFFIXES) {
        return OpenAiFamily::Gpt51;
    }
    if match_model_prefix(m, "gpt-5-pro", STD_SUFFIXES) {
        return OpenAiFamily::Gpt5Pro;
    }
    if match_model_prefix(m, "gpt-5-codex", STD_SUFFIXES)
        || match_model_prefix(m, "gpt-5-chat-latest", STD_SUFFIXES)
    {
        return OpenAiFamily::Gpt5Null;
    }
    if m == "gpt-5" || m.starts_with("gpt-5-") {
        return OpenAiFamily::Gpt5Base;
    }
    OpenAiFamily::Unknown
}

/// GPT-5.2 and later reject `temperature`/`top_p` unless reasoning is `none`;
/// GPT-5.6 also rejects them when the effort is left to the server default.
/// `wire_effort` is the `reasoning_effort` actually sent, if any.
pub fn openai_allows_sampling(model: &str, wire_effort: Option<&str>) -> bool {
    let allows_default = match classify_openai_model(&model.trim().to_lowercase()) {
        OpenAiFamily::Gpt52 | OpenAiFamily::Gpt54 | OpenAiFamily::Gpt55 => true,
        OpenAiFamily::Gpt56 => false,
        _ => return true,
    };
    match wire_effort {
        Some(effort) => effort.eq_ignore_ascii_case("none"),
        None => allows_default,
    }
}

/// Normalize reasoning effort for OpenAI wire protocol (chat/completions and Responses API).
/// Returns Some(wire_val) or None (do not send parameter).
pub fn openai_normalize_effort(
    model: &str,
    effort: Option<ReasoningEffort>,
) -> Option<&'static str> {
    let effort = match effort {
        None | Some(ReasoningEffort::Auto) => return None,
        Some(e) => e,
    };

    let model_lower = model.trim().to_lowercase();
    let family = classify_openai_model(&model_lower);

    match family {
        OpenAiFamily::DeepSeek => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::High,
                    ReasoningEffort::Max,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::MimoV2 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::KimiK3 => match effort {
            ReasoningEffort::Off => Some("low"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::High,
                    ReasoningEffort::Max,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Grok46 => match effort {
            ReasoningEffort::Off => Some("low"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Grok45 => match effort {
            ReasoningEffort::Off => Some("low"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::MuseSpark11 => None,
        OpenAiFamily::Gpt56 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                    ReasoningEffort::Max,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt55Pro => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt55 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt54Pro => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt54 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt53ChatLatest => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt53Codex => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt52Pro => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt52Codex => match effort {
            ReasoningEffort::Off => None,
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt52ChatLatest => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt52 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                    ReasoningEffort::XHigh,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt51ChatLatest => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt51 => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Gpt5Pro => match effort {
            ReasoningEffort::Off => None,
            _ => Some("high"),
        },
        OpenAiFamily::Gpt53Null | OpenAiFamily::Gpt5Null => match effort {
            ReasoningEffort::Off => None,
            ReasoningEffort::XHigh | ReasoningEffort::Max => Some("high"),
            ladder => Some(ladder.wire_name()),
        },
        OpenAiFamily::Gpt5Base => match effort {
            ReasoningEffort::Off => Some("none"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        },
        OpenAiFamily::Unknown => match effort {
            ReasoningEffort::Off => None,
            ReasoningEffort::XHigh | ReasoningEffort::Max => Some("high"),
            ladder => Some(ladder.wire_name()),
        },
    }
}

fn match_gemini_3_flash_lite(m: &str) -> bool {
    if let Some(rest) = m.strip_prefix("gemini-3") {
        if rest.starts_with("-flash-lite") {
            return true;
        }
        if let Some(ver_rest) = rest.strip_prefix('.')
            && let Some(pos) = ver_rest.find("-flash-lite")
            && ver_rest[..pos].chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn match_gemini_3_flash(m: &str) -> bool {
    if match_gemini_3_flash_lite(m) {
        return false;
    }
    if let Some(rest) = m.strip_prefix("gemini-3") {
        if rest.starts_with("-flash") {
            return true;
        }
        if let Some(ver_rest) = rest.strip_prefix('.')
            && let Some(pos) = ver_rest.find("-flash")
            && ver_rest[..pos].chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn match_gemini_3_pro(m: &str) -> bool {
    if m.contains("pro-image") {
        return false;
    }
    if let Some(rest) = m.strip_prefix("gemini-3") {
        if rest.starts_with("-pro") {
            return true;
        }
        if let Some(ver_rest) = rest.strip_prefix('.')
            && let Some(pos) = ver_rest.find("-pro")
            && ver_rest[..pos].chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

/// Normalize reasoning effort to Gemini Interactions thinking_level (`minimal|low|medium|high`).
/// Returns Some(thinking_level) or None (no thinking_level sent).
pub fn gemini_thinking_level(model: &str, effort: Option<ReasoningEffort>) -> Option<&'static str> {
    let effort = match effort {
        None | Some(ReasoningEffort::Auto) => return None,
        Some(e) => e,
    };

    let m = model.trim().to_lowercase();

    // Map xhigh and max to high for Gemini
    let effort = match effort {
        ReasoningEffort::XHigh | ReasoningEffort::Max => ReasoningEffort::High,
        other => other,
    };

    if match_gemini_3_flash_lite(&m) {
        match effort {
            ReasoningEffort::Off => Some("minimal"),
            ladder => clamp_ladder(ladder, &[ReasoningEffort::Minimal, ReasoningEffort::Low])
                .map(|e| e.wire_name()),
        }
    } else if match_gemini_3_flash(&m) {
        match effort {
            ReasoningEffort::Off => Some("minimal"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Minimal,
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        }
    } else if match_gemini_3_pro(&m) {
        match effort {
            ReasoningEffort::Off => Some("low"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Low,
                    ReasoningEffort::Medium,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        }
    } else if m.starts_with("gemini-2.5-pro") {
        match effort {
            ReasoningEffort::Off => Some("low"),
            ladder => clamp_ladder(ladder, &[ReasoningEffort::Low, ReasoningEffort::High])
                .map(|e| e.wire_name()),
        }
    } else if m.starts_with("gemini-2.5-flash") {
        match effort {
            ReasoningEffort::Off => Some("minimal"),
            ladder => clamp_ladder(
                ladder,
                &[
                    ReasoningEffort::Minimal,
                    ReasoningEffort::Low,
                    ReasoningEffort::High,
                ],
            )
            .map(|e| e.wire_name()),
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_wire_names() {
        assert_eq!(ReasoningEffort::parse("off"), Some(ReasoningEffort::Off));
        assert_eq!(ReasoningEffort::parse("none"), Some(ReasoningEffort::Off));
        assert_eq!(ReasoningEffort::parse("NONE"), Some(ReasoningEffort::Off));
        assert_eq!(ReasoningEffort::parse("auto"), Some(ReasoningEffort::Auto));
        assert_eq!(ReasoningEffort::parse("Auto"), Some(ReasoningEffort::Auto));
        assert_eq!(
            ReasoningEffort::parse("minimal"),
            Some(ReasoningEffort::Minimal)
        );
        assert_eq!(ReasoningEffort::parse("low"), Some(ReasoningEffort::Low));
        assert_eq!(
            ReasoningEffort::parse("medium"),
            Some(ReasoningEffort::Medium)
        );
        assert_eq!(ReasoningEffort::parse("high"), Some(ReasoningEffort::High));
        assert_eq!(
            ReasoningEffort::parse("xhigh"),
            Some(ReasoningEffort::XHigh)
        );
        assert_eq!(
            ReasoningEffort::parse("x-high"),
            Some(ReasoningEffort::XHigh)
        );
        assert_eq!(
            ReasoningEffort::parse("x_high"),
            Some(ReasoningEffort::XHigh)
        );
        assert_eq!(ReasoningEffort::parse("max"), Some(ReasoningEffort::Max));
        assert_eq!(ReasoningEffort::parse("unknown_value"), None);

        assert_eq!(ReasoningEffort::Off.wire_name(), "off");
        assert_eq!(ReasoningEffort::Auto.wire_name(), "auto");
        assert_eq!(ReasoningEffort::Minimal.wire_name(), "minimal");
        assert_eq!(ReasoningEffort::Low.wire_name(), "low");
        assert_eq!(ReasoningEffort::Medium.wire_name(), "medium");
        assert_eq!(ReasoningEffort::High.wire_name(), "high");
        assert_eq!(ReasoningEffort::XHigh.wire_name(), "xhigh");
        assert_eq!(ReasoningEffort::Max.wire_name(), "max");
    }

    #[test]
    fn clamp_ladder_round_up_first() {
        let set = [ReasoningEffort::Low, ReasoningEffort::High];

        // Exact match
        assert_eq!(
            clamp_ladder(ReasoningEffort::Low, &set),
            Some(ReasoningEffort::Low)
        );
        assert_eq!(
            clamp_ladder(ReasoningEffort::High, &set),
            Some(ReasoningEffort::High)
        );

        // Round up
        assert_eq!(
            clamp_ladder(ReasoningEffort::Minimal, &set),
            Some(ReasoningEffort::Low)
        );
        assert_eq!(
            clamp_ladder(ReasoningEffort::Medium, &set),
            Some(ReasoningEffort::High)
        );

        // No upward, round down
        assert_eq!(
            clamp_ladder(ReasoningEffort::XHigh, &set),
            Some(ReasoningEffort::High)
        );
        assert_eq!(
            clamp_ladder(ReasoningEffort::Max, &set),
            Some(ReasoningEffort::High)
        );
    }

    #[test]
    fn gpt5_6_delimiter_matching_matches_plan_regex() {
        // Plan regex: (^|[/_:@])gpt-5.6(-(sol|terra|luna))?($|[.@])
        // Slash-routed gateway model IDs carry a delimited prefix and must
        // classify as Gpt56.
        assert_eq!(
            openai_normalize_effort("openai/gpt-5.6", Some(ReasoningEffort::Off)),
            Some("none")
        );
        assert_eq!(
            openai_normalize_effort("openai/gpt-5.6-sol", Some(ReasoningEffort::XHigh)),
            Some("xhigh")
        );
        // Undelimited prefixes (e.g. '-') must NOT classify as Gpt56; the
        // model falls through to the unknown rules instead.
        assert_eq!(
            openai_normalize_effort("fake-gpt-5.6.mini", Some(ReasoningEffort::Max)),
            Some("high")
        );
        assert_eq!(
            openai_normalize_effort("fake-gpt-5.6.mini", Some(ReasoningEffort::Off)),
            None
        );
    }

    #[test]
    fn openai_r2_table_mappings() {
        // 1. DeepSeek: low, high, max; off -> None
        assert_eq!(
            openai_normalize_effort("deepseek-chat", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("deepseek-reasoner", Some(ReasoningEffort::Low)),
            Some("low")
        );
        assert_eq!(
            openai_normalize_effort("deepseek-reasoner", Some(ReasoningEffort::Medium)),
            Some("high")
        );
        assert_eq!(
            openai_normalize_effort("deepseek-reasoner", Some(ReasoningEffort::Max)),
            Some("max")
        );
        assert_eq!(
            openai_normalize_effort("deepseek-reasoner", Some(ReasoningEffort::XHigh)),
            Some("max")
        );

        // 2. Mimo-v2: none, low, medium, high; off -> none
        assert_eq!(
            openai_normalize_effort("mimo-v2", Some(ReasoningEffort::Off)),
            Some("none")
        );
        assert_eq!(
            openai_normalize_effort("vendor/mimo-v2-chat", Some(ReasoningEffort::Minimal)),
            Some("low")
        );
        assert_eq!(
            openai_normalize_effort("mimo-v2.1", Some(ReasoningEffort::High)),
            Some("high")
        );

        // 3. Kimi-k3: low, high, max; off -> low
        assert_eq!(
            openai_normalize_effort("kimi-k3", Some(ReasoningEffort::Off)),
            Some("low")
        );
        assert_eq!(
            openai_normalize_effort("kimi-k3", Some(ReasoningEffort::Medium)),
            Some("high")
        );

        // 4. Grok-4.6: low, medium, high, xhigh; off -> low
        assert_eq!(
            openai_normalize_effort("grok-4.6", Some(ReasoningEffort::Off)),
            Some("low")
        );
        assert_eq!(
            openai_normalize_effort("grok-4.6", Some(ReasoningEffort::Max)),
            Some("xhigh")
        );

        // 5. Grok-4.5: low, medium, high; off -> low
        assert_eq!(
            openai_normalize_effort("grok-4.5", Some(ReasoningEffort::Off)),
            Some("low")
        );
        assert_eq!(
            openai_normalize_effort("grok-4.5", Some(ReasoningEffort::XHigh)),
            Some("high")
        );

        // 6. Muse-spark-1.1: empty; never send
        assert_eq!(
            openai_normalize_effort("muse-spark-1.1", Some(ReasoningEffort::High)),
            None
        );
        assert_eq!(
            openai_normalize_effort("muse-spark-1.1", Some(ReasoningEffort::Off)),
            None
        );

        // 7. GPT-5.6: none, low, medium, high, xhigh, max; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.6", Some(ReasoningEffort::Off)),
            Some("none")
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.6-sol", Some(ReasoningEffort::Max)),
            Some("max")
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.6-terra.chat", Some(ReasoningEffort::Minimal)),
            Some("low")
        );

        // 8. GPT-5.5-pro: medium, high, xhigh; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5.5-pro", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.5-pro", Some(ReasoningEffort::Low)),
            Some("medium")
        );

        // 9. GPT-5.5: none, low, medium, high, xhigh; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.5", Some(ReasoningEffort::Off)),
            Some("none")
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.5", Some(ReasoningEffort::Max)),
            Some("xhigh")
        );

        // 10. GPT-5.4-pro: medium, high, xhigh; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5.4-pro", Some(ReasoningEffort::Off)),
            None
        );

        // 11. GPT-5.4: none, low, medium, high, xhigh; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.4", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 12. GPT-5.3-chat-latest: none, low, medium, high, xhigh; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.3-chat-latest", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 13. GPT-5.3-codex: low, medium, high, xhigh; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5.3-codex", Some(ReasoningEffort::Off)),
            None
        );

        // 14. GPT-5.3 (unknown variant): off -> None, xhigh/max -> high
        assert_eq!(
            openai_normalize_effort("gpt-5.3", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.3", Some(ReasoningEffort::Max)),
            Some("high")
        );
        assert_eq!(
            openai_normalize_effort("gpt-5.3", Some(ReasoningEffort::Medium)),
            Some("medium")
        );

        // 15. GPT-5.2-pro: medium, high, xhigh; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5.2-pro", Some(ReasoningEffort::Off)),
            None
        );

        // 16. GPT-5.2-codex: low, medium, high, xhigh; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5.2-codex", Some(ReasoningEffort::Off)),
            None
        );

        // 17. GPT-5.2-chat-latest: none, low, medium, high, xhigh; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.2-chat-latest", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 18. GPT-5.2: none, low, medium, high, xhigh; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.2", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 19. GPT-5.1-chat-latest: none, low, medium, high; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.1-chat-latest", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 20. GPT-5.1: none, low, medium, high; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5.1", Some(ReasoningEffort::Off)),
            Some("none")
        );

        // 21. GPT-5-pro: high; off -> None
        assert_eq!(
            openai_normalize_effort("gpt-5-pro", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("gpt-5-pro", Some(ReasoningEffort::Low)),
            Some("high")
        );

        // 22. GPT-5-codex (unknown): off -> None, xhigh/max -> high
        assert_eq!(
            openai_normalize_effort("gpt-5-codex", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("gpt-5-codex", Some(ReasoningEffort::XHigh)),
            Some("high")
        );

        // 23. GPT-5 base: none, low, medium, high; off -> none
        assert_eq!(
            openai_normalize_effort("gpt-5", Some(ReasoningEffort::Off)),
            Some("none")
        );
        assert_eq!(
            openai_normalize_effort("gpt-5", Some(ReasoningEffort::XHigh)),
            Some("high")
        );

        // 24. Unknown models: off -> None, xhigh/max -> high, others as-is
        assert_eq!(
            openai_normalize_effort("claude-3-7-sonnet", Some(ReasoningEffort::Off)),
            None
        );
        assert_eq!(
            openai_normalize_effort("claude-3-7-sonnet", Some(ReasoningEffort::Max)),
            Some("high")
        );
        assert_eq!(
            openai_normalize_effort("claude-3-7-sonnet", Some(ReasoningEffort::XHigh)),
            Some("high")
        );
        assert_eq!(
            openai_normalize_effort("claude-3-7-sonnet", Some(ReasoningEffort::Medium)),
            Some("medium")
        );
        assert_eq!(
            openai_normalize_effort("claude-3-7-sonnet", Some(ReasoningEffort::Auto)),
            None
        );
        assert_eq!(openai_normalize_effort("claude-3-7-sonnet", None), None);
    }

    #[test]
    fn gemini_r4_table_mappings() {
        // 1. gemini-3-flash-lite: minimal, low; off -> minimal
        assert_eq!(
            gemini_thinking_level("gemini-3-flash-lite", Some(ReasoningEffort::Off)),
            Some("minimal")
        );
        assert_eq!(
            gemini_thinking_level("gemini-3.1-flash-lite", Some(ReasoningEffort::Medium)),
            Some("low")
        );

        // 2. gemini-3-flash: minimal, low, medium, high; off -> minimal
        assert_eq!(
            gemini_thinking_level("gemini-3-flash", Some(ReasoningEffort::Off)),
            Some("minimal")
        );
        assert_eq!(
            gemini_thinking_level("gemini-3.0-flash", Some(ReasoningEffort::Medium)),
            Some("medium")
        );
        assert_eq!(
            gemini_thinking_level("gemini-3.0-flash", Some(ReasoningEffort::Max)),
            Some("high")
        );

        // 3. gemini-3-pro: low, medium, high; off -> low
        assert_eq!(
            gemini_thinking_level("gemini-3-pro", Some(ReasoningEffort::Off)),
            Some("low")
        );
        assert_eq!(
            gemini_thinking_level("gemini-3.5-pro", Some(ReasoningEffort::Minimal)),
            Some("low")
        );
        assert_eq!(
            gemini_thinking_level("gemini-3-pro-image", Some(ReasoningEffort::High)),
            None
        );

        // 4. gemini-2.5-pro: low, high; off -> low
        assert_eq!(
            gemini_thinking_level("gemini-2.5-pro", Some(ReasoningEffort::Off)),
            Some("low")
        );
        assert_eq!(
            gemini_thinking_level("gemini-2.5-pro", Some(ReasoningEffort::Medium)),
            Some("high")
        );

        // 5. gemini-2.5-flash: minimal, low, high; off -> minimal
        assert_eq!(
            gemini_thinking_level("gemini-2.5-flash", Some(ReasoningEffort::Off)),
            Some("minimal")
        );
        assert_eq!(
            gemini_thinking_level("gemini-2.5-flash", Some(ReasoningEffort::Medium)),
            Some("high")
        );

        // 6. Others: None
        assert_eq!(
            gemini_thinking_level("gemini-2.0-flash", Some(ReasoningEffort::High)),
            None
        );
        assert_eq!(
            gemini_thinking_level("gemma-2-9b", Some(ReasoningEffort::High)),
            None
        );
        assert_eq!(
            gemini_thinking_level("gemini-3-flash", Some(ReasoningEffort::Auto)),
            None
        );
        assert_eq!(gemini_thinking_level("gemini-3-flash", None), None);
    }
}
