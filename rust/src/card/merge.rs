use serde_json::{Value, json};

use crate::{
    card::import::{DEFINITION_SEPARATOR, assemble_definition},
    prompt::Character,
};

/// Merges character domain updates into the raw card JSON (Strategy B).
/// Domain fields overwrite known fields, while unknown fields and extensions are preserved.
pub fn merge_card(raw: &Value, domain: &Character) -> Value {
    let mut root = raw.clone();
    if !root.is_object() {
        root = json!({});
    }

    // Snapshot the pre-merge field layout before any mutation.
    // v1 cards keep their fields at the root level (even with a `data` field), so the
    // import-time segments must be read from the root and promoted into the
    // data envelope below.
    let (had_data_envelope, raw_description, raw_personality, raw_scenario, root_mes_example) = {
        let data_field = |key: &str| {
            root.pointer(&format!("/data/{key}"))
                .and_then(|v| v.as_str())
        };
        let root_field = |key: &str| root.get(key).and_then(|v| v.as_str());
        let had_envelope =
            root.get("spec").is_some() && root.get("data").is_some_and(|v| v.is_object());
        let (description, personality, scenario) = if had_envelope {
            (
                data_field("description").unwrap_or(""),
                data_field("personality").unwrap_or(""),
                data_field("scenario").unwrap_or(""),
            )
        } else {
            (
                root_field("description").unwrap_or(""),
                root_field("personality").unwrap_or(""),
                root_field("scenario").unwrap_or(""),
            )
        };
        (
            had_envelope,
            description.to_string(),
            personality.to_string(),
            scenario.to_string(),
            root_field("mes_example").map(str::to_owned),
        )
    };

    // Force spec and spec_version to CCv3
    root["spec"] = json!("chara_card_v3");
    root["spec_version"] = json!("3.0");

    // Ensure data object exists
    if !had_data_envelope {
        let mut fields = raw.clone();
        if let Some(obj) = fields.as_object_mut() {
            obj.remove("spec");
            obj.remove("spec_version");
        }
        root["data"] = if fields.is_object() {
            fields
        } else {
            json!({})
        };
    }

    // Remove private fields from root and data
    if let Some(root_obj) = root.as_object_mut() {
        root_obj.remove("chat");
        root_obj.remove("avatar");
        root_obj.remove("fav");
        if let Some(ext) = root_obj
            .get_mut("extensions")
            .and_then(Value::as_object_mut)
        {
            ext.remove("chat");
            ext.remove("avatar");
            ext.remove("fav");
        }
    }

    let data_obj = root["data"].as_object_mut().unwrap();
    data_obj.remove("chat");
    data_obj.remove("avatar");
    data_obj.remove("fav");
    if let Some(extensions) = data_obj
        .get_mut("extensions")
        .and_then(|v| v.as_object_mut())
    {
        extensions.remove("chat");
        extensions.remove("avatar");
        extensions.remove("fav");
    }

    // Sync domain fields into data
    data_obj.insert("name".to_string(), json!(domain.name));
    data_obj.insert(
        "first_mes".to_string(),
        json!(domain.first_message.as_deref().unwrap_or("")),
    );
    data_obj.insert(
        "alternate_greetings".to_string(),
        serde_json::to_value(&domain.alternate_greetings).unwrap_or_else(|_| json!([])),
    );

    // Promote a legacy root-level `mes_example` into `data` so the V1 mirror
    // pass below does not blank it out for cards that never had a data copy.
    if !data_obj.contains_key("mes_example")
        && let Some(mes_example) = root_mes_example
    {
        data_obj.insert("mes_example".to_string(), json!(mes_example));
    }

    // Definition ↔ (description, personality, scenario) segment sync.
    //
    // The domain definition stores the import-time concatenation of the three
    // text fields (see `assemble_definition`). Export semantics:
    // 1. Untouched envelope card (definition equals the raw assembly): keep
    //    the raw segments verbatim for a lossless round-trip.
    // 2. Untouched v1 card: promote the root segments into the new data
    //    envelope verbatim (the envelope is being created anyway).
    // 3. Edited with a matching segment count: map the edited segments back
    //    onto the non-empty raw fields in (description, personality, scenario)
    //    order, so per-field edits survive export.
    // 4. Edited with a mismatched structure: the user restructured the blob,
    //    so the original boundaries are unrecoverable — put the full
    //    definition into `description` and blank the other two fields.
    let raw_assembled = assemble_definition(&raw_description, &raw_personality, &raw_scenario);
    let slots: [(&str, bool); 3] = [
        ("description", !raw_description.trim().is_empty()),
        ("personality", !raw_personality.trim().is_empty()),
        ("scenario", !raw_scenario.trim().is_empty()),
    ];
    let non_empty_slots = slots.iter().filter(|(_, filled)| *filled).count();
    let segments: Vec<&str> = domain.definition.split(DEFINITION_SEPARATOR).collect();

    if domain.definition != raw_assembled {
        if non_empty_slots > 0 && segments.len() == non_empty_slots {
            let mut next = segments.iter();
            for (key, filled) in slots {
                if filled && let Some(segment) = next.next() {
                    data_obj.insert(key.to_string(), json!(segment));
                }
            }
        } else {
            data_obj.insert("description".to_string(), json!(domain.definition));
            data_obj.insert("personality".to_string(), json!(""));
            data_obj.insert("scenario".to_string(), json!(""));
        }
    } else if !had_data_envelope {
        data_obj.insert("description".to_string(), json!(raw_description));
        data_obj.insert("personality".to_string(), json!(raw_personality));
        data_obj.insert("scenario".to_string(), json!(raw_scenario));
    }

    for key in [
        "description",
        "personality",
        "scenario",
        "mes_example",
        "system_prompt",
        "post_history_instructions",
        "creator_notes",
        "creator",
        "character_version",
    ] {
        data_obj.entry(key.to_owned()).or_insert(json!(""));
    }
    for key in ["tags", "group_only_greetings"] {
        data_obj.entry(key.to_owned()).or_insert(json!([]));
    }
    data_obj.entry("extensions".to_owned()).or_insert(json!({}));

    // Top-level V1 mirrors
    let data_desc = data_obj.get("description").cloned().unwrap_or(json!(""));
    let data_personality = data_obj.get("personality").cloned().unwrap_or(json!(""));
    let data_scenario = data_obj.get("scenario").cloned().unwrap_or(json!(""));
    let data_first_mes = data_obj.get("first_mes").cloned().unwrap_or(json!(""));
    let data_mes_example = data_obj.get("mes_example").cloned().unwrap_or(json!(""));

    let root_obj = root.as_object_mut().unwrap();
    root_obj.insert("name".to_string(), json!(domain.name));
    root_obj.insert("description".to_string(), data_desc);
    root_obj.insert("personality".to_string(), data_personality);
    root_obj.insert("scenario".to_string(), data_scenario);
    root_obj.insert("first_mes".to_string(), data_first_mes);
    root_obj.insert("mes_example".to_string(), data_mes_example);

    root
}

/// Synthesizes a CCv3 card JSON for characters that have no raw payload.
pub fn synthesize_card(domain: &Character) -> Value {
    let name = &domain.name;
    let desc = &domain.definition;
    let first_mes = domain.first_message.as_deref().unwrap_or("");
    let alt_greetings =
        serde_json::to_value(&domain.alternate_greetings).unwrap_or_else(|_| json!([]));

    json!({
        "spec": "chara_card_v3",
        "spec_version": "3.0",
        "data": {
            "name": name,
            "description": desc,
            "personality": "",
            "scenario": "",
            "first_mes": first_mes,
            "alternate_greetings": alt_greetings,
            "mes_example": "",
            "system_prompt": "",
            "post_history_instructions": "",
            "creator_notes": "",
            "tags": [],
            "creator": "",
            "character_version": "",
            "group_only_greetings": [],
            "extensions": {}
        },
        // V1 top-level mirror
        "name": name,
        "description": desc,
        "personality": "",
        "scenario": "",
        "first_mes": first_mes,
        "mes_example": ""
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain(name: &str, definition: &str) -> Character {
        Character {
            id: "char-1".to_string(),
            name: name.to_string(),
            definition: definition.to_string(),
            first_message: Some("fm".to_string()),
            alternate_greetings: vec!["alt".to_string()],
            card_image_asset_id: None,
            created_at_ms: 0,
            updated_at_ms: 0,
        }
    }

    const V3_RAW: &str = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"Sera","description":"Desc","personality":"Pers","scenario":"Scen",
        "first_mes":"fm","alternate_greetings":["alt"],"mes_example":"ex",
        "unknown_future_field":{"preserved":true}}}"#;

    #[test]
    fn merge_keeps_raw_segments_when_definition_untouched() {
        let raw: Value = serde_json::from_str(V3_RAW).unwrap();
        let definition = assemble_definition("Desc", "Pers", "Scen");
        let merged = merge_card(&raw, &domain("Sera", &definition));
        assert_eq!(merged["data"]["description"], json!("Desc"));
        assert_eq!(merged["data"]["personality"], json!("Pers"));
        assert_eq!(merged["data"]["scenario"], json!("Scen"));
        // Root mirrors stay in sync with data.
        assert_eq!(merged["description"], json!("Desc"));
        assert_eq!(merged["personality"], json!("Pers"));
        assert_eq!(merged["scenario"], json!("Scen"));
    }

    #[test]
    fn merge_maps_edited_definition_segments_back() {
        let raw: Value = serde_json::from_str(V3_RAW).unwrap();
        let definition = "New Desc\n\n---\n\nPers\n\n---\n\nNew Scen";
        let merged = merge_card(&raw, &domain("Sera", definition));
        assert_eq!(merged["data"]["description"], json!("New Desc"));
        assert_eq!(merged["data"]["personality"], json!("Pers"));
        assert_eq!(merged["data"]["scenario"], json!("New Scen"));
        assert_eq!(merged["personality"], json!("Pers"));
    }

    #[test]
    fn merge_flattens_restructured_definition() {
        let raw: Value = serde_json::from_str(V3_RAW).unwrap();
        let merged = merge_card(&raw, &domain("Sera", "A single rewritten blob"));
        assert_eq!(
            merged["data"]["description"],
            json!("A single rewritten blob")
        );
        assert_eq!(merged["data"]["personality"], json!(""));
        assert_eq!(merged["data"]["scenario"], json!(""));
        assert_eq!(merged["personality"], json!(""));
        assert_eq!(merged["scenario"], json!(""));
    }

    #[test]
    fn merge_promotes_untouched_v1_fields_into_data() {
        let raw: Value = serde_json::from_str(
            r#"{"name":"Old","description":"od","personality":"op","scenario":"os",
                "first_mes":"of","mes_example":"<START>\n{{user}}: hi"}"#,
        )
        .unwrap();
        let definition = assemble_definition("od", "op", "os");
        let merged = merge_card(&raw, &domain("Old", &definition));
        assert_eq!(merged["spec"], json!("chara_card_v3"));
        assert_eq!(merged["data"]["description"], json!("od"));
        assert_eq!(merged["data"]["personality"], json!("op"));
        assert_eq!(merged["data"]["scenario"], json!("os"));
        // The legacy root-level mes_example is promoted instead of being
        // blanked by the V1 mirror pass.
        assert_eq!(
            merged["data"]["mes_example"],
            json!("<START>\n{{user}}: hi")
        );
        assert_eq!(merged["mes_example"], json!("<START>\n{{user}}: hi"));
    }

    #[test]
    fn merge_maps_edited_definition_with_partial_raw_segments() {
        // Raw only fills description; personality and scenario stay empty.
        let raw: Value = serde_json::from_str(
            r#"{"spec":"chara_card_v3","spec_version":"3.0",
                "data":{"name":"N","description":"D","personality":"","scenario":""}}"#,
        )
        .unwrap();
        let merged = merge_card(&raw, &domain("N", "Rewritten D"));
        assert_eq!(merged["data"]["description"], json!("Rewritten D"));
        assert_eq!(merged["data"]["personality"], json!(""));
        assert_eq!(merged["data"]["scenario"], json!(""));
    }
}
