use super::{Connection, CoreError, OptionalExtension, Uuid, Value, json, params};

const KEY: &str = "tavern_worldbook_settings";

pub(super) fn snapshot(connection: &Connection) -> Result<Value, CoreError> {
    let saved: Option<String> = connection
        .query_row(
            "SELECT value_json FROM business_settings WHERE key=?1",
            [KEY],
            |row| row.get(0),
        )
        .optional()?;
    match saved {
        Some(saved) => serde_json::from_str(&saved)
            .map_err(|_| CoreError::storage("Invalid worldbook settings")),
        None => Ok(
            json!({"revision":"", "data":serde_json::from_str::<Value>(include_str!("settings.json"))
            .map_err(|_| CoreError::internal("Invalid worldbook defaults"))?}),
        ),
    }
}

pub(super) fn save(connection: &Connection, revision: &str, data: Value) -> Result<(), CoreError> {
    let defaults: Value = serde_json::from_str(include_str!("settings.json"))
        .map_err(|_| CoreError::internal("Invalid worldbook defaults"))?;
    let object = data
        .as_object()
        .ok_or_else(|| CoreError::invalid_input("Worldbook settings must be an object"))?;
    let fields = defaults
        .as_object()
        .ok_or_else(|| CoreError::internal("Invalid worldbook defaults"))?;
    if object.len() != fields.len() || object.keys().any(|key| defaults.get(key).is_none()) {
        return Err(CoreError::invalid_input(
            "Invalid worldbook settings fields",
        ));
    }
    for (key, maximum) in [
        ("scan_depth", 1000),
        ("context_percentage", 100),
        ("budget_cap", u32::MAX as u64),
        ("min_activations", 0),
        ("max_depth", 0),
        ("max_recursion_steps", 10000),
    ] {
        if data[key].as_u64().is_none_or(|value| value > maximum) {
            return Err(CoreError::tavern_unsupported("Worldbook setting range"));
        }
    }
    for key in [
        "include_names",
        "recursive",
        "case_sensitive",
        "match_whole_words",
        "use_group_scoring",
        "overflow_alert",
    ] {
        if !data[key].is_boolean() {
            return Err(CoreError::invalid_input(
                "Invalid worldbook boolean setting",
            ));
        }
    }
    if ["include_names", "use_group_scoring", "overflow_alert"]
        .iter()
        .any(|key| data[key] == true)
    {
        return Err(CoreError::tavern_unsupported(
            "Worldbook activation setting",
        ));
    }
    if !matches!(
        data["insertion_strategy"].as_str(),
        Some("evenly" | "character_first" | "global_first")
    ) {
        return Err(CoreError::invalid_input(
            "Invalid worldbook insertion strategy",
        ));
    }
    if snapshot(connection)?["revision"].as_str() != Some(revision) {
        return Err(CoreError::tavern_conflict("Worldbook settings changed"));
    }
    let saved = json!({"revision":Uuid::new_v4().to_string(),"data":data});
    connection.execute("INSERT INTO business_settings(key,value_json,updated_at_ms) VALUES (?1,?2,?3)
        ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json,updated_at_ms=excluded.updated_at_ms",
        params![KEY,saved.to_string(),crate::storage::now_ms()?])?;
    Ok(())
}
