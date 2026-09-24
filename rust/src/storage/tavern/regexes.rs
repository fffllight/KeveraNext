use super::{Owner, resolve_owner};
use crate::{error::CoreError, storage::Storage, tavern::TavernVariableScope};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernRegexChange {
    scope: String,
    owner: String,
    revision: String,
    enabled: bool,
    rules: Value,
}

pub(super) fn init_schema(connection: &Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS tavern_regexes (
          owner TEXT PRIMARY KEY,
          character_id TEXT UNIQUE REFERENCES characters(id) ON DELETE CASCADE,
          preset_id TEXT UNIQUE REFERENCES prompt_presets(id) ON DELETE CASCADE,
          revision TEXT NOT NULL,
          enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
          rules_json TEXT NOT NULL CHECK(json_valid(rules_json) AND json_type(rules_json)='array'),
          CHECK((owner='global' AND character_id IS NULL AND preset_id IS NULL)
             OR (owner='character:'||character_id AND character_id IS NOT NULL AND preset_id IS NULL)
             OR (owner='preset:'||preset_id AND preset_id IS NOT NULL AND character_id IS NULL))
        );",
    )?;
    Ok(())
}

fn owner(connection: &Connection, conversation: &str, scope: &str) -> Result<Owner, CoreError> {
    resolve_owner(
        connection,
        conversation,
        &match scope {
            "global" => TavernVariableScope::Global,
            "preset" => TavernVariableScope::Preset,
            "character" => TavernVariableScope::Character,
            _ => return Err(CoreError::invalid_input("Invalid regex scope")),
        },
    )
}

fn normalize(rules: &mut Value) -> Result<(), CoreError> {
    if rules.to_string().len() > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::invalid_input("Regex settings exceed size limit"));
    }
    let rules = rules
        .as_array_mut()
        .ok_or_else(|| CoreError::invalid_input("Regex rules must be an array"))?;
    if rules.len() > 2000 {
        return Err(CoreError::invalid_input("Too many regex rules"));
    }
    let mut ids = HashSet::new();
    for rule in rules {
        let rule = rule
            .as_object_mut()
            .ok_or_else(|| CoreError::invalid_input("Regex rule must be an object"))?;
        rule.entry("id")
            .or_insert_with(|| json!(Uuid::new_v4().to_string()));
        for key in ["scriptName", "findRegex", "replaceString"] {
            if !rule.entry(key).or_insert(json!("")).is_string() {
                return Err(CoreError::invalid_input(
                    "Regex text fields must be strings",
                ));
            }
        }
        let id = rule["id"]
            .as_str()
            .ok_or_else(|| CoreError::invalid_input("Regex identity must be text"))?;
        if !ids.insert(id.to_owned()) {
            return Err(CoreError::invalid_input("Duplicate regex identity"));
        }
        for key in ["disabled", "markdownOnly", "promptOnly", "runOnEdit"] {
            if !rule.entry(key).or_insert(json!(false)).is_boolean() {
                return Err(CoreError::invalid_input("Regex flags must be boolean"));
            }
        }
        for key in ["minDepth", "maxDepth"] {
            let value = rule.entry(key).or_insert(Value::Null);
            if !value.is_null() && !value.is_number() {
                return Err(CoreError::invalid_input(
                    "Regex depth must be a number or null",
                ));
            }
        }
        if rule
            .entry("substituteRegex")
            .or_insert(json!(0))
            .as_u64()
            .is_none_or(|value| value > 2)
        {
            return Err(CoreError::tavern_unsupported(
                "Unsupported regex substitution mode",
            ));
        }
        let placements = rule.entry("placement").or_insert(json!([]));
        if !placements
            .as_array()
            .is_some_and(|items| items.iter().all(|value| value.as_u64().is_some()))
        {
            return Err(CoreError::invalid_input(
                "Regex placements must be an integer array",
            ));
        }
        let trims = rule.entry("trimStrings").or_insert(json!([]));
        if !trims
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string))
        {
            return Err(CoreError::invalid_input(
                "Regex trimStrings must be a string array",
            ));
        }
    }
    Ok(())
}

fn load(connection: &Connection, owner: &Owner) -> Result<(String, bool, Value), CoreError> {
    let saved: Option<(String, bool, String)> = connection
        .query_row(
            "SELECT revision,enabled,rules_json FROM tavern_regexes WHERE owner=?1",
            [&owner.key],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    if let Some((revision, enabled, rules)) = saved {
        return Ok((
            revision,
            enabled,
            serde_json::from_str(&rules)
                .map_err(|_| CoreError::storage("Invalid stored regex rules"))?,
        ));
    }
    let source = owner
        .character
        .as_ref()
        .map(|id| {
            (
                id,
                "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
                true,
            )
        })
        .or_else(|| {
            owner.preset.as_ref().map(|id| {
                (
                    id,
                    "SELECT raw_json FROM prompt_preset_raw WHERE preset_id=?1",
                    false,
                )
            })
        });
    let mut rules = json!([]);
    if let Some((id, sql, character)) = source {
        let raw: Option<String> = connection
            .query_row(sql, [id], |row| row.get(0))
            .optional()?;
        if let Some(raw) = raw {
            let raw: Value = serde_json::from_str(&raw)
                .map_err(|_| CoreError::storage("Invalid imported regex settings"))?;
            let root = if character {
                crate::card::parse::card_fields(&raw)
            } else {
                &raw
            };
            if let Some(imported) = root.pointer("/extensions/regex_scripts") {
                rules = imported.clone();
            }
        }
    }
    normalize(&mut rules)?;
    let revision = Uuid::new_v4().to_string();
    let enabled = owner.key == "global";
    connection.execute("INSERT INTO tavern_regexes(owner,character_id,preset_id,revision,enabled,rules_json) VALUES (?1,?2,?3,?4,?5,?6)",
        params![owner.key,owner.character,owner.preset,revision,enabled,rules.to_string()])?;
    Ok((revision, enabled, rules))
}

pub(super) fn snapshot(
    connection: &Connection,
    conversation: &str,
    scope: &str,
    epoch: &str,
) -> Result<Value, CoreError> {
    let owner = owner(connection, conversation, scope)?;
    let (revision, enabled, rules) = load(connection, &owner)?;
    Ok(
        json!({"scope":scope,"owner":owner.key,"revision":revision,"epoch":epoch,"enabled":enabled,"rules":rules}),
    )
}

pub(super) fn export(connection: &Connection, owner: &str) -> Result<Option<Value>, CoreError> {
    let saved: Option<String> = connection
        .query_row(
            "SELECT rules_json FROM tavern_regexes WHERE owner=?1",
            [owner],
            |row| row.get(0),
        )
        .optional()?;
    saved
        .map(|value| {
            serde_json::from_str(&value)
                .map_err(|_| CoreError::storage("Invalid stored regex rules"))
        })
        .transpose()
}

impl Storage {
    pub(crate) fn replace_tavern_regexes(
        &self,
        conversation: &str,
        mut changes: Vec<TavernRegexChange>,
        epoch: &str,
    ) -> Result<Value, CoreError> {
        if changes.is_empty() || changes.len() > 3 {
            return Err(CoreError::invalid_input("Invalid regex scope changes"));
        }
        let mut scopes = std::collections::HashSet::new();
        for change in &mut changes {
            if !scopes.insert(change.scope.clone()) {
                return Err(CoreError::invalid_input("Duplicate regex scope"));
            }
            normalize(&mut change.rules)?;
        }
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let mut saved = serde_json::Map::new();
        for change in changes {
            let bound = owner(&tx, conversation, &change.scope)?;
            if bound.key != change.owner || load(&tx, &bound)?.0 != change.revision {
                return Err(CoreError::tavern_conflict(
                    "Regex binding or revision changed",
                ));
            }
            tx.execute(
                "UPDATE tavern_regexes SET revision=?2,enabled=?3,rules_json=?4 WHERE owner=?1",
                params![
                    bound.key,
                    Uuid::new_v4().to_string(),
                    change.enabled,
                    change.rules.to_string()
                ],
            )?;
            saved.insert(
                change.scope.clone(),
                snapshot(&tx, conversation, &change.scope, epoch)?,
            );
        }
        tx.commit()?;
        Ok(Value::Object(saved))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_rules_reject_duplicate_ids() {
        let mut rules = json!([{"id":"same"},{"id":"same"}]);
        assert_eq!(normalize(&mut rules).unwrap_err().code, "invalid_input");
    }
}
