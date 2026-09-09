use super::{Connection, CoreError, OptionalExtension, Storage, Uuid, params};
use serde_json::{Value, json};

const KEY: &str = "tavern_host_settings";

pub(super) fn snapshot(connection: &Connection) -> Result<Value, CoreError> {
    let stored: Option<String> = connection
        .query_row(
            "SELECT value_json FROM business_settings WHERE key=?1",
            [KEY],
            |row| row.get(0),
        )
        .optional()?;
    match stored {
        Some(value) => serde_json::from_str(&value)
            .map_err(|_| CoreError::storage("Invalid assistant host settings")),
        None => Ok(json!({"revision":"", "settings":{}})),
    }
}

fn validate(settings: &Value) -> Result<(), CoreError> {
    let object = settings
        .as_object()
        .ok_or_else(|| CoreError::invalid_input("Host settings must be an object"))?;
    if object.keys().any(|key| key != "mvu_settings") {
        return Err(CoreError::tavern_unsupported("Host settings namespace"));
    }
    if object
        .get("mvu_settings")
        .is_some_and(|value| !value.is_object())
    {
        return Err(CoreError::invalid_input("MVU settings must be an object"));
    }
    fn reject_credentials(value: &Value) -> Result<(), CoreError> {
        match value {
            Value::Object(object) => {
                for (key, value) in object {
                    // MVU custom model profiles require a separate credential owner.
                    if key == "密钥" && value.as_str() != Some("") {
                        return Err(CoreError::tavern_unsupported("MVU custom API credentials"));
                    }
                    reject_credentials(value)?;
                }
            }
            Value::Array(values) => {
                for value in values {
                    reject_credentials(value)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    reject_credentials(settings)
}

impl Storage {
    pub(crate) fn replace_tavern_host_settings(
        &self,
        expected_revision: &str,
        settings_json: &str,
    ) -> Result<Value, CoreError> {
        let settings: Value = serde_json::from_str(settings_json)
            .map_err(|_| CoreError::invalid_input("Invalid host settings JSON"))?;
        validate(&settings)?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        if snapshot(&transaction)?["revision"].as_str() != Some(expected_revision) {
            return Err(CoreError::tavern_conflict(
                "Assistant host settings changed",
            ));
        }
        let saved = json!({"revision":Uuid::new_v4().to_string(), "settings":settings});
        transaction.execute(
            "INSERT INTO business_settings(key,value_json,updated_at_ms) VALUES (?1,?2,?3)
             ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at_ms=excluded.updated_at_ms",
            params![KEY, saved.to_string(), crate::storage::now_ms()?],
        )?;
        transaction.commit()?;
        Ok(saved)
    }
}
