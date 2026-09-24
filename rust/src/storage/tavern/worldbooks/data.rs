use crate::error::CoreError;
use serde_json::{Value, json};

const EXTENSION_FIELDS: &[(&str, &str)] = &[
    ("position", "position"),
    ("exclude_recursion", "excludeRecursion"),
    ("prevent_recursion", "preventRecursion"),
    ("delay_until_recursion", "delayUntilRecursion"),
    ("display_index", "displayIndex"),
    ("probability", "probability"),
    ("useProbability", "useProbability"),
    ("depth", "depth"),
    ("selectiveLogic", "selectiveLogic"),
    ("outlet_name", "outletName"),
    ("group", "group"),
    ("group_override", "groupOverride"),
    ("group_weight", "groupWeight"),
    ("scan_depth", "scanDepth"),
    ("case_sensitive", "caseSensitive"),
    ("match_whole_words", "matchWholeWords"),
    ("use_group_scoring", "useGroupScoring"),
    ("automation_id", "automationId"),
    ("role", "role"),
    ("vectorized", "vectorized"),
    ("sticky", "sticky"),
    ("cooldown", "cooldown"),
    ("delay", "delay"),
    ("match_persona_description", "matchPersonaDescription"),
    ("match_character_description", "matchCharacterDescription"),
    ("match_character_personality", "matchCharacterPersonality"),
    ("match_character_depth_prompt", "matchCharacterDepthPrompt"),
    ("match_scenario", "matchScenario"),
    ("match_creator_notes", "matchCreatorNotes"),
    ("triggers", "triggers"),
    ("ignore_budget", "ignoreBudget"),
];

fn template() -> Value {
    let mut value = json!({
        "uid":0,"displayIndex":0,"comment":"","disable":false,"constant":false,"selective":false,
        "key":[],"keysecondary":[],"selectiveLogic":0,"scanDepth":null,"vectorized":false,
        "position":0,"role":0,"depth":4,"order":100,"content":"","useProbability":true,"probability":100,
        "excludeRecursion":false,"preventRecursion":false,"delayUntilRecursion":false,"sticky":null,"cooldown":null,"delay":null,
    });
    value.as_object_mut().unwrap().extend(json!({
        "addMemo":true,"matchPersonaDescription":false,"matchCharacterDescription":false,"matchCharacterPersonality":false,
        "matchCharacterDepthPrompt":false,"matchScenario":false,"matchCreatorNotes":false,"group":"","groupOverride":false,
        "groupWeight":100,"caseSensitive":null,"matchWholeWords":null,"useGroupScoring":null,"automationId":"",
        "ignoreBudget":false,"outletName":"","triggers":[],"characterFilter":{"isExclude":false,"names":[],"tags":[]}
    }).as_object().unwrap().clone());
    value
}

pub(super) fn normalize(data: &mut Value) -> Result<(), CoreError> {
    let mut size = data.to_string().len();
    if size > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    let active = data
        .get("entries")
        .and_then(Value::as_object)
        .ok_or_else(|| CoreError::invalid_input("Worldbook entries must be an object"))?
        .keys()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    if let Some(original) = data
        .get_mut("originalData")
        .and_then(|value| value.get_mut("entries"))
        .and_then(Value::as_array_mut)
    {
        let previous = std::mem::take(original);
        for (index, mut entry) in previous.into_iter().enumerate() {
            let uid = entry.get("id").cloned().unwrap_or_else(|| json!(index));
            if uid
                .as_u64()
                .is_some_and(|uid| active.contains(&uid.to_string()))
            {
                if entry.get("id").is_none() {
                    entry["id"] = uid;
                }
                original.push(entry);
            }
        }
    }
    size = data.to_string().len();
    let entries = data
        .get_mut("entries")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| CoreError::invalid_input("Worldbook entries must be an object"))?;
    let defaults = template();
    for (key, entry) in entries {
        let entry = entry
            .as_object_mut()
            .ok_or_else(|| CoreError::invalid_input("Worldbook entry must be an object"))?;
        let previous_size = serde_json::to_string(&*entry)
            .map_err(|_| CoreError::internal("Invalid worldbook entry JSON"))?
            .len();
        for (key, value) in defaults.as_object().unwrap() {
            entry.entry(key).or_insert_with(|| value.clone());
        }
        // Sparse input can expand past the limit as defaults are filled in.
        size += serde_json::to_string(&*entry)
            .map_err(|_| CoreError::internal("Invalid worldbook entry JSON"))?
            .len()
            - previous_size;
        if size > crate::preset::MAX_PRESET_BYTES {
            return Err(CoreError::prompt_expansion_limit());
        }
        // JS enumerates these object keys numerically; larger property keys
        // require insertion-order storage that this library does not implement.
        if entry["uid"]
            .as_u64()
            .is_none_or(|uid| uid >= u64::from(u32::MAX) || uid.to_string() != *key)
        {
            return Err(CoreError::invalid_input(
                "Worldbook entry identity is invalid",
            ));
        }
        for key in ["comment", "content", "group", "automationId", "outletName"] {
            if !entry[key].is_string() {
                return Err(CoreError::invalid_input("Worldbook text must be a string"));
            }
        }
        for key in ["key", "keysecondary", "triggers"] {
            if entry[key]
                .as_array()
                .is_none_or(|items| items.iter().any(|item| !item.is_string()))
            {
                return Err(CoreError::invalid_input(
                    "Worldbook keywords must be strings",
                ));
            }
        }
        for (key, default) in defaults.as_object().unwrap() {
            if default.is_boolean() && key != "delayUntilRecursion" && !entry[key].is_boolean() {
                return Err(CoreError::invalid_input("Worldbook flags must be boolean"));
            }
        }
        for key in [
            "displayIndex",
            "depth",
            "order",
            "probability",
            "groupWeight",
            "position",
            "selectiveLogic",
        ] {
            if !entry[key].is_number() {
                return Err(CoreError::invalid_input(
                    "Worldbook numeric field is invalid",
                ));
            }
        }
        for key in ["scanDepth", "sticky", "cooldown", "delay", "role"] {
            if !entry[key].is_null() && !entry[key].is_number() {
                return Err(CoreError::invalid_input(
                    "Worldbook optional numeric field is invalid",
                ));
            }
        }
        for key in ["caseSensitive", "matchWholeWords", "useGroupScoring"] {
            if !entry[key].is_null() && !entry[key].is_boolean() {
                return Err(CoreError::invalid_input(
                    "Worldbook optional flag is invalid",
                ));
            }
        }
    }
    Ok(())
}

// ST convertCharacterBook, pinned in docs/tavern_helper.md. Card fields that ST
// does not consume remain in originalData for the existing raw-preserving export.
pub(super) fn from_character_book(book: &Value) -> Result<Value, CoreError> {
    let entries = book
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::tavern_unsupported("Invalid embedded character worldbook"))?;
    let mut output = serde_json::Map::new();
    for (index, entry) in entries.iter().enumerate() {
        if !entry.is_object() {
            return Err(CoreError::tavern_unsupported(
                "Invalid embedded worldbook entry",
            ));
        }
        let mut value = template();
        let uid = entry.get("id").cloned().unwrap_or_else(|| json!(index));
        let id = uid
            .as_u64()
            .ok_or_else(|| CoreError::tavern_unsupported("Invalid embedded worldbook identity"))?;
        value["uid"] = uid;
        value["displayIndex"] = json!(index);
        for (source, target) in [
            ("keys", "key"),
            ("secondary_keys", "keysecondary"),
            ("comment", "comment"),
            ("content", "content"),
            ("constant", "constant"),
            ("selective", "selective"),
            ("insertion_order", "order"),
        ] {
            if let Some(field) = entry.get(source) {
                value[target] = field.clone();
            }
        }
        value["disable"] = json!(entry["enabled"] != true);
        value["addMemo"] = json!(
            entry["comment"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
        value["position"] = json!(if entry["position"] == "before_char" {
            0
        } else {
            1
        });
        let extension = &entry["extensions"];
        for &(source, target) in EXTENSION_FIELDS {
            if let Some(field) = extension.get(source).filter(|field| !field.is_null()) {
                value[target] = field.clone();
            }
        }
        value["extensions"] = extension
            .as_object()
            .map_or_else(|| json!({}), |value| json!(value));
        if output.insert(id.to_string(), value).is_some() {
            return Err(CoreError::tavern_unsupported(
                "Duplicate embedded worldbook identity",
            ));
        }
    }
    let mut result = json!({"entries":output,"originalData":book});
    normalize(&mut result)?;
    Ok(result)
}

pub(super) fn binding_names(scope: &str, data: &Value) -> Result<Vec<String>, CoreError> {
    let fields = data
        .as_object()
        .ok_or_else(|| CoreError::invalid_input("Invalid worldbook binding"))?;
    let allowed: &[&str] = match scope {
        "global" => &["names"],
        "character" => &["primary", "additional"],
        "chat" => &["name"],
        _ => return Err(CoreError::invalid_input("Invalid worldbook binding scope")),
    };
    if fields.len() != allowed.len() || fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(CoreError::invalid_input("Invalid worldbook binding fields"));
    }
    let mut names = Vec::new();
    for key in allowed {
        if *key == "primary" || *key == "name" {
            if data[key].is_null() {
                continue;
            }
            names.push(
                data[key]
                    .as_str()
                    .ok_or_else(|| CoreError::invalid_input("Invalid bound worldbook name"))?
                    .to_owned(),
            );
        } else {
            for name in data[key]
                .as_array()
                .ok_or_else(|| CoreError::invalid_input("Invalid worldbook binding list"))?
            {
                names.push(
                    name.as_str()
                        .ok_or_else(|| CoreError::invalid_input("Invalid bound worldbook name"))?
                        .to_owned(),
                );
            }
        }
    }
    let mut unique = std::collections::HashSet::new();
    if names.iter().any(|name| !unique.insert(name)) {
        return Err(CoreError::invalid_input("Duplicate bound worldbook name"));
    }
    Ok(names)
}

// Export the canonical primary book while preserving unknown imported CC fields.
pub(super) fn to_character_book(name: &str, data: &Value) -> Value {
    let mut book = data
        .get("originalData")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let original = book["entries"].as_array().cloned().unwrap_or_default();
    let mut entries = data["entries"]
        .as_object()
        .unwrap()
        .values()
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| {
        a["displayIndex"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["displayIndex"].as_f64().unwrap_or(0.0))
    });
    let entries: Vec<_> = entries
        .into_iter()
        .map(|raw| {
            let mut entry = original
                .iter()
                .enumerate()
                .find(|(index, entry)| {
                    entry.get("id").cloned().unwrap_or_else(|| json!(index)) == raw["uid"]
                })
                .map(|(_, value)| value.clone())
                .unwrap_or_else(|| json!({}));
            for (source, target) in [
                ("uid", "id"),
                ("key", "keys"),
                ("keysecondary", "secondary_keys"),
                ("comment", "comment"),
                ("content", "content"),
                ("constant", "constant"),
                ("selective", "selective"),
                ("order", "insertion_order"),
            ] {
                entry[target] = raw[source].clone();
            }
            entry["enabled"] = json!(raw["disable"] == false);
            entry["position"] = json!(if raw["position"] == 0 {
                "before_char"
            } else {
                "after_char"
            });
            let mut extensions = entry["extensions"].as_object().cloned().unwrap_or_default();
            if let Some(extra) = raw["extensions"].as_object() {
                extensions.extend(extra.clone());
            }
            for &(target, source) in EXTENSION_FIELDS {
                extensions.insert(target.into(), raw[source].clone());
            }
            entry["extensions"] = json!(extensions);
            entry
        })
        .collect();
    book["name"] = json!(name);
    book["entries"] = json!(entries);
    book
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_rejects_expansion_beyond_worldbook_limit() {
        let entries = (0..15_000)
            .map(|id| (id.to_string(), json!({"uid":id})))
            .collect::<serde_json::Map<_, _>>();
        let mut book = json!({"entries":entries});
        assert!(book.to_string().len() < crate::preset::MAX_PRESET_BYTES);
        assert_eq!(
            normalize(&mut book).unwrap_err().code,
            "prompt_expansion_limit"
        );
    }

    #[test]
    fn embedded_book_rejects_an_explicit_id_colliding_with_an_implicit_index() {
        let book = json!({"entries":[
            {"id":1,"content":"first"},
            {"content":"second"}
        ]});
        assert_eq!(
            from_character_book(&book).unwrap_err().code,
            "tavern_unsupported"
        );
    }

    #[test]
    fn deleted_embedded_entry_does_not_give_its_unknown_fields_to_a_reused_uid() {
        let imported = json!({"name":"Book","entries":[
            {"id":7,"content":"old","future_field":"belongs to old entry"}
        ]});
        let mut data = from_character_book(&imported).unwrap();
        data["entries"].as_object_mut().unwrap().remove("7");
        normalize(&mut data).unwrap();

        let mut replacement = template();
        replacement["uid"] = json!(7);
        replacement["content"] = json!("new");
        data["entries"]["7"] = replacement;
        normalize(&mut data).unwrap();

        let exported = to_character_book("Book", &data);
        assert_eq!(exported["entries"][0]["content"], "new");
        assert!(exported["entries"][0].get("future_field").is_none());
    }

    #[test]
    fn deleting_an_implicit_id_keeps_the_remaining_entry_identity_and_unknown_fields() {
        let imported = json!({"name":"Book","entries":[
            {"content":"removed","future_field":"removed"},
            {"content":"kept","future_field":"kept"}
        ]});
        let mut data = from_character_book(&imported).unwrap();
        data["entries"].as_object_mut().unwrap().remove("0");
        normalize(&mut data).unwrap();

        let exported = to_character_book("Book", &data);
        assert_eq!(exported["entries"][0]["id"], 1);
        assert_eq!(exported["entries"][0]["future_field"], "kept");
    }
}
