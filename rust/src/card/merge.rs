use serde_json::{Value, json};

use crate::prompt::Character;

/// Merges character domain updates into the raw card JSON (Strategy B).
/// Domain fields overwrite known fields, while unknown fields and extensions are preserved.
pub fn merge_card(raw: &Value, domain: &Character) -> Value {
    let mut root = raw.clone();
    if !root.is_object() {
        root = json!({});
    }

    // Force spec and spec_version to CCv3
    root["spec"] = json!("chara_card_v3");
    root["spec_version"] = json!("3.0");

    // Ensure data object exists
    if !root.get("data").is_some_and(|v| v.is_object()) {
        root["data"] = json!({});
    }

    // Remove private fields from root and data
    if let Some(root_obj) = root.as_object_mut() {
        root_obj.remove("chat");
        root_obj.remove("avatar");
        root_obj.remove("fav");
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

    // If raw data does NOT have description, populate it with definition
    if !data_obj.contains_key("description") {
        data_obj.insert("description".to_string(), json!(domain.definition));
    }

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
