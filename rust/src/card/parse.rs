use crate::{
    card::model::{CardData, ExampleBlock, ExampleRole},
    error::CoreError,
};

fn get_str(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> String {
    obj.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// A flat V1 card may itself contain a `data` field; only `spec` selects an envelope.
pub(crate) fn card_fields(raw: &serde_json::Value) -> &serde_json::Value {
    if raw.get("spec").is_some() {
        raw.get("data")
            .filter(|value| value.is_object())
            .unwrap_or(raw)
    } else {
        raw
    }
}

fn parse_turn_prefix<'a>(line: &'a str, char_name: &str) -> Option<(ExampleRole, &'a str)> {
    let trimmed = line.trim_start();
    let lower = trimmed.to_ascii_lowercase();

    let prefixes: &[(&str, ExampleRole)] = &[
        ("{{user}}:", ExampleRole::User),
        ("<user>:", ExampleRole::User),
        ("user:", ExampleRole::User),
        ("{{char}}:", ExampleRole::Character),
        ("{{bot}}:", ExampleRole::Character),
        ("<char>:", ExampleRole::Character),
        ("<bot>:", ExampleRole::Character),
        ("<assistant>:", ExampleRole::Character),
        ("character:", ExampleRole::Character),
        ("assistant:", ExampleRole::Character),
    ];

    for &(prefix, role) in prefixes {
        if lower.starts_with(prefix) {
            let rest = &trimmed[prefix.len()..];
            return Some((role, rest.trim_start()));
        }
    }

    if !char_name.is_empty() {
        let name_prefix = format!("{}:", char_name.to_ascii_lowercase());
        if lower.starts_with(&name_prefix) {
            let rest = &trimmed[name_prefix.len()..];
            return Some((ExampleRole::Character, rest.trim_start()));
        }
    }

    None
}

pub fn parse_mes_example(raw: &str, char_name: &str) -> Vec<ExampleBlock> {
    if raw.trim().is_empty() {
        return Vec::new();
    }

    // Split by case-insensitive <START>
    let lower = raw.to_ascii_lowercase();
    let start_tag = "<start>";
    let mut block_strings = Vec::new();

    if lower.contains(start_tag) {
        let mut last_idx = 0;
        let mut is_first = true;
        for (idx, _) in lower.match_indices(start_tag) {
            if !is_first {
                let block = &raw[last_idx..idx];
                if !block.trim().is_empty() {
                    block_strings.push(block);
                }
            }
            last_idx = idx + start_tag.len();
            is_first = false;
        }
        if last_idx < raw.len() {
            let block = &raw[last_idx..];
            if !block.trim().is_empty() {
                block_strings.push(block);
            }
        }
    } else {
        block_strings.push(raw);
    }

    let mut blocks = Vec::new();
    for block_str in block_strings {
        let mut turns = Vec::new();
        let mut current_turn: Option<(ExampleRole, String)> = None;

        for line in block_str.lines() {
            if let Some((role, content)) = parse_turn_prefix(line, char_name) {
                if let Some((prev_role, prev_content)) = current_turn.take() {
                    turns.push((prev_role, prev_content.trim().to_string()));
                }
                current_turn = Some((role, content.to_string()));
            } else if let Some((_, ref mut current_content)) = current_turn {
                if !current_content.is_empty() {
                    current_content.push('\n');
                }
                current_content.push_str(line);
            } else {
                let trimmed_line = line.trim();
                if !trimmed_line.is_empty() {
                    current_turn = Some((ExampleRole::Character, trimmed_line.to_string()));
                }
            }
        }

        if let Some((prev_role, prev_content)) = current_turn.take() {
            let trimmed = prev_content.trim().to_string();
            if !trimmed.is_empty() {
                turns.push((prev_role, trimmed));
            }
        }

        if !turns.is_empty() {
            blocks.push(ExampleBlock { turns });
        }
    }

    blocks
}

/// Parses character card JSON bytes into normalized `CardData`.
/// Handles CCv3, CCv2 envelopes as well as flat V1 cards.
/// Preserves the raw Value unmodified for Strategy B round-tripping.
pub fn parse_card(bytes: &[u8]) -> Result<CardData, CoreError> {
    let root_value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| CoreError::card_parse(format!("Malformed JSON: {err}"), "parse_card"))?;

    let root_obj = root_value
        .as_object()
        .ok_or_else(|| CoreError::card_parse("Card JSON root must be an object", "parse_card"))?;

    let fields = if root_obj.contains_key("spec") {
        let data_val = root_obj.get("data").ok_or_else(|| {
            CoreError::card_parse(
                "Card envelope declared 'spec' but is missing 'data'",
                "parse_card",
            )
        })?;
        data_val.as_object().ok_or_else(|| {
            CoreError::card_parse("Card envelope 'data' field must be an object", "parse_card")
        })?
    } else {
        root_obj
    };

    let name = fields
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::card_parse(
                "Character name is required and must not be empty",
                "parse_card",
            )
        })?
        .to_string();

    let description = get_str(fields, "description");
    let personality = get_str(fields, "personality");
    let scenario = get_str(fields, "scenario");
    let creator = get_str(fields, "creator");
    let mut creator_notes = get_str(fields, "creator_notes");
    if creator_notes.is_empty() {
        creator_notes = get_str(fields, "creatorcomment");
    }
    let character_version = get_str(fields, "character_version");

    let first_message = fields
        .get("first_mes")
        .or_else(|| fields.get("first_message"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let alternate_greetings = fields
        .get("alternate_greetings")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let tags = fields
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mes_example = get_str(fields, "mes_example");
    let example_blocks = parse_mes_example(&mes_example, &name);

    Ok(CardData {
        name,
        description,
        personality,
        scenario,
        first_message,
        alternate_greetings,
        example_blocks,
        tags,
        creator,
        creator_notes,
        character_version,
        raw: root_value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const V3: &str = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"Sera","description":"A guard","personality":"brave","scenario":"night",
        "first_mes":"Halt!","alternate_greetings":["Who goes?"],
        "mes_example":"<START>\n{{user}}: hi\n{{char}}: hello",
        "system_prompt":"","post_history_instructions":"",
        "creator_notes":"by X","tags":["a"],"creator":"X","character_version":"1",
        "creator_notes_multilingual":{"en":"by X"},"group_only_greetings":[],
        "source":["https://example.com"],"creation_date":1700000000,
        "unknown_future_field":{"any":1}}}"#;

    #[test]
    fn parses_v3_with_unknown_fields() {
        let card = parse_card(V3.as_bytes()).unwrap();
        assert_eq!(card.name, "Sera");
        assert_eq!(card.description, "A guard");
        assert_eq!(card.personality, "brave");
        assert_eq!(card.scenario, "night");
        assert_eq!(card.first_message.as_deref(), Some("Halt!"));
        assert_eq!(card.alternate_greetings, vec!["Who goes?".to_string()]);
        assert_eq!(card.creator, "X");
        assert_eq!(card.creator_notes, "by X");
        assert_eq!(card.character_version, "1");
        assert_eq!(card.tags, vec!["a".to_string()]);
        assert_eq!(card.example_blocks.len(), 1);
        assert_eq!(
            card.example_blocks[0].turns,
            vec![
                (ExampleRole::User, "hi".to_string()),
                (ExampleRole::Character, "hello".to_string()),
            ]
        );
        assert!(
            card.raw
                .get("data")
                .and_then(|d| d.get("unknown_future_field"))
                .is_some()
        );
    }

    #[test]
    fn parses_v2_envelope() {
        let v2 = r#"{"spec":"chara_card_v2","spec_version":"2.0","data":{
            "name":"Bob","description":"Builder","first_mes":"Can we fix it?",
            "alternate_greetings":[]
        }}"#;
        let card = parse_card(v2.as_bytes()).unwrap();
        assert_eq!(card.name, "Bob");
        assert_eq!(card.description, "Builder");
        assert_eq!(card.first_message.as_deref(), Some("Can we fix it?"));
    }

    #[test]
    fn parses_v1_flat() {
        let v1 = r#"{"name":"Alice","description":"Adventurer","first_mes":"Hello world"}"#;
        let card = parse_card(v1.as_bytes()).unwrap();
        assert_eq!(card.name, "Alice");
        assert_eq!(card.description, "Adventurer");
        assert_eq!(card.first_message.as_deref(), Some("Hello world"));
    }

    #[test]
    fn rejects_missing_name() {
        let bad =
            r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"description":"no name"}}"#;
        assert!(parse_card(bad.as_bytes()).is_err());
    }

    #[test]
    fn rejects_missing_data_for_v3() {
        let bad = r#"{"spec":"chara_card_v3","spec_version":"3.0"}"#;
        assert!(parse_card(bad.as_bytes()).is_err());
    }

    #[test]
    fn tolerates_null_and_empty_strings() {
        let json = r#"{"name":"NullGuy","description":null,"personality":null,"scenario":"","first_mes":null,"alternate_greetings":null,"tags":null}"#;
        let card = parse_card(json.as_bytes()).unwrap();
        assert_eq!(card.name, "NullGuy");
        assert_eq!(card.description, "");
        assert_eq!(card.personality, "");
        assert_eq!(card.scenario, "");
        assert_eq!(card.first_message, None);
        assert!(card.alternate_greetings.is_empty());
        assert!(card.tags.is_empty());
    }

    #[test]
    fn example_dialogue_parses_start_blocks() {
        let json = r#"{"name":"Hero","mes_example":"<START>\n{{user}}: hello\n{{char}}: hi there!\n<START>\n{{user}}: bye\n{{char}}: farewell"}"#;
        let card = parse_card(json.as_bytes()).unwrap();
        assert_eq!(card.example_blocks.len(), 2);
        assert_eq!(
            card.example_blocks[0].turns,
            vec![
                (ExampleRole::User, "hello".to_string()),
                (ExampleRole::Character, "hi there!".to_string()),
            ]
        );
        assert_eq!(
            card.example_blocks[1].turns,
            vec![
                (ExampleRole::User, "bye".to_string()),
                (ExampleRole::Character, "farewell".to_string()),
            ]
        );
    }
}
