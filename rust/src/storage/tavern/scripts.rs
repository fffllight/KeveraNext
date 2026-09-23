use super::{Owner, resolve_owner};
use crate::{error::CoreError, storage::Storage, tavern::TavernVariableScope};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TavernScriptChange {
    scope: String,
    owner: String,
    revision: String,
    enabled: bool,
    trees: Value,
}

pub(super) fn init_schema(connection: &Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS tavern_scripts (
          owner TEXT PRIMARY KEY,
          character_id TEXT UNIQUE REFERENCES characters(id) ON DELETE CASCADE,
          preset_id TEXT UNIQUE REFERENCES prompt_presets(id) ON DELETE CASCADE,
          revision TEXT NOT NULL,
          enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
          trees_json TEXT NOT NULL CHECK(json_valid(trees_json) AND json_type(trees_json)='array'),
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
            _ => {
                return Err(CoreError::tavern_unsupported(
                    "Unsupported assistant script scope",
                ));
            }
        },
    )
}

fn normalize(trees: &mut Value) -> Result<(), CoreError> {
    let trees = trees
        .as_array_mut()
        .ok_or_else(|| CoreError::invalid_input("Script trees must be an array"))?;
    let mut identities = HashSet::new();
    for tree in trees {
        normalize_item(tree, true, &mut identities)?;
    }
    Ok(())
}

fn normalize_item(
    value: &mut Value,
    allow_folder: bool,
    identities: &mut HashSet<String>,
) -> Result<(), CoreError> {
    let item = value
        .as_object_mut()
        .ok_or_else(|| CoreError::invalid_input("Script must be an object"))?;
    if item.get("type").is_some_and(|value| !value.is_string()) {
        return Err(CoreError::invalid_input("Script type must be a string"));
    }
    let kind = item
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("script")
        .to_owned();
    if kind != "script" && !(allow_folder && kind == "folder") {
        return Err(CoreError::invalid_input(
            "Script folders may only contain scripts",
        ));
    }
    item.entry("type").or_insert(json!(kind));
    item.entry("id")
        .or_insert_with(|| json!(Uuid::new_v4().to_string()));
    let id = item["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| CoreError::invalid_input("Script identity must be a nonempty string"))?;
    if !identities.insert(id.into()) {
        return Err(CoreError::invalid_input(
            "Duplicate script or folder identity",
        ));
    }
    item.entry("enabled").or_insert(json!(false));
    if !item["enabled"].is_boolean() {
        return Err(CoreError::invalid_input("Script enabled must be boolean"));
    }
    for key in if kind == "folder" {
        vec!["name", "icon", "color"]
    } else {
        vec!["name", "content", "info"]
    } {
        item.entry(key).or_insert(json!(match key {
            "icon" => "fa-solid fa-folder",
            "color" => "",
            _ => "",
        }));
        if !item[key].is_string() {
            return Err(CoreError::invalid_input(
                "Script text fields must be strings",
            ));
        }
    }
    if kind == "folder" {
        let children = item
            .entry("scripts")
            .or_insert(json!([]))
            .as_array_mut()
            .ok_or_else(|| CoreError::invalid_input("Folder scripts must be an array"))?;
        for child in children {
            normalize_item(child, false, identities)?;
        }
    } else {
        if !item.entry("data").or_insert(json!({})).is_object() {
            return Err(CoreError::invalid_input("Script data must be an object"));
        }
        let button = item
            .entry("button")
            .or_insert(json!({}))
            .as_object_mut()
            .ok_or_else(|| CoreError::invalid_input("Script button settings must be an object"))?;
        if !button.entry("enabled").or_insert(json!(true)).is_boolean() {
            return Err(CoreError::invalid_input(
                "Script button enabled must be boolean",
            ));
        }
        let buttons = button
            .entry("buttons")
            .or_insert(json!([]))
            .as_array()
            .ok_or_else(|| CoreError::invalid_input("Script buttons must be an array"))?;
        if buttons
            .iter()
            .any(|button| !button["name"].is_string() || !button["visible"].is_boolean())
        {
            return Err(CoreError::invalid_input("Invalid script button"));
        }
        let export = item
            .entry("export_with")
            .or_insert(json!({}))
            .as_object_mut()
            .ok_or_else(|| CoreError::invalid_input("Script export settings must be an object"))?;
        for field in ["data", "button"] {
            if !export.entry(field).or_insert(json!(true)).is_boolean() {
                return Err(CoreError::invalid_input(
                    "Script export flags must be boolean",
                ));
            }
        }
    }
    Ok(())
}

fn load(connection: &Connection, owner: &Owner) -> Result<(String, bool, Value), CoreError> {
    let saved: Option<(String, bool, String)> = connection
        .query_row(
            "SELECT revision,enabled,trees_json FROM tavern_scripts WHERE owner=?1",
            [&owner.key],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    if let Some((revision, enabled, trees)) = saved {
        return Ok((
            revision,
            enabled,
            serde_json::from_str(&trees)
                .map_err(|_| CoreError::storage("Invalid saved scripts"))?,
        ));
    }
    let raw: Option<String> = if let Some(id) = &owner.character {
        connection
            .query_row(
                "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?
    } else if let Some(id) = &owner.preset {
        connection
            .query_row(
                "SELECT raw_json FROM prompt_preset_raw WHERE preset_id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?
    } else {
        None
    };
    let mut trees = json!([]);
    if let Some(raw) = raw {
        let raw: Value = serde_json::from_str(&raw)
            .map_err(|_| CoreError::storage("Invalid imported script settings"))?;
        let root = if owner.character.is_some() {
            crate::card::parse::card_fields(&raw)
        } else {
            &raw
        };
        if root
            .pointer("/extensions/tavern_helper")
            .is_some_and(|value| !value.is_object())
            || (root.pointer("/extensions/tavern_helper").is_none()
                && root.pointer("/extensions/TavernHelper_scripts").is_some())
        {
            return Err(CoreError::tavern_unsupported(
                "Legacy script settings require migration",
            ));
        }
        if let Some(imported) = root.pointer("/extensions/tavern_helper/scripts") {
            trees = imported.clone();
        }
    }
    normalize(&mut trees)?;
    let enabled = owner.key == "global";
    let revision = Uuid::new_v4().to_string();
    connection.execute("INSERT INTO tavern_scripts(owner,character_id,preset_id,revision,enabled,trees_json) VALUES (?1,?2,?3,?4,?5,?6)",
        params![owner.key,owner.character,owner.preset,revision,enabled,trees.to_string()])?;
    Ok((revision, enabled, trees))
}

pub(super) fn snapshot(
    connection: &Connection,
    conversation: &str,
    scope: &str,
    epoch: &str,
) -> Result<Value, CoreError> {
    let owner = owner(connection, conversation, scope)?;
    let (revision, enabled, trees) = load(connection, &owner)?;
    Ok(
        json!({"scope":scope,"owner":owner.key,"revision":revision,"epoch":epoch,"enabled":enabled,"trees":trees}),
    )
}

pub(super) fn export(connection: &Connection, owner: &str) -> Result<Option<Value>, CoreError> {
    let saved: Option<String> = connection
        .query_row(
            "SELECT trees_json FROM tavern_scripts WHERE owner=?1",
            [owner],
            |row| row.get(0),
        )
        .optional()?;
    saved
        .map(|saved| {
            let mut trees: Value = serde_json::from_str(&saved)
                .map_err(|_| CoreError::storage("Invalid saved script trees"))?;
            let trees_array = trees
                .as_array_mut()
                .ok_or_else(|| CoreError::storage("Invalid saved script array"))?;
            for tree in trees_array {
                let scripts = if tree["type"] == "folder" {
                    tree["scripts"]
                        .as_array_mut()
                        .ok_or_else(|| CoreError::storage("Invalid saved script folder"))?
                        .iter_mut()
                        .collect::<Vec<_>>()
                } else {
                    vec![tree]
                };
                for script in scripts {
                    if script["export_with"]["data"] == false {
                        script["data"] = json!({});
                    }
                    if script["export_with"]["button"] == false {
                        script["button"]["buttons"] = json!([]);
                    }
                }
            }
            Ok(trees)
        })
        .transpose()
}

impl Storage {
    pub(crate) fn replace_tavern_scripts(
        &self,
        conversation: &str,
        change: TavernScriptChange,
        epoch: &str,
    ) -> Result<Value, CoreError> {
        let TavernScriptChange {
            scope,
            owner: expected_owner,
            revision: expected_revision,
            enabled,
            mut trees,
        } = change;
        normalize(&mut trees)?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let bound_owner = owner(&transaction, conversation, &scope)?;
        if bound_owner.key != expected_owner
            || load(&transaction, &bound_owner)?.0 != expected_revision
        {
            return Err(CoreError::tavern_conflict(
                "Script scope binding or revision changed",
            ));
        }
        // A script ID identifies one runtime. Reject cross-scope collisions rather
        // than binding buttons/data to an arbitrary first match.
        let mut ids = HashSet::new();
        for tree in trees
            .as_array_mut()
            .ok_or_else(|| CoreError::invalid_input("Script trees must be an array"))?
        {
            normalize_item(tree, true, &mut ids)?;
        }
        for other_scope in ["global", "preset", "character"] {
            if other_scope == scope {
                continue;
            }
            if other_scope == "character"
                && transaction.query_row(
                    "SELECT character_id IS NULL FROM conversations WHERE id=?1",
                    [conversation],
                    |row| row.get::<_, bool>(0),
                )?
            {
                continue;
            }
            let other = owner(&transaction, conversation, other_scope)?;
            let (_, _, mut other_trees) = load(&transaction, &other)?;
            for tree in other_trees
                .as_array_mut()
                .ok_or_else(|| CoreError::storage("Invalid script array"))?
            {
                normalize_item(tree, true, &mut ids)?;
            }
        }
        transaction.execute(
            "UPDATE tavern_scripts SET revision=?2,enabled=?3,trees_json=?4 WHERE owner=?1",
            params![
                bound_owner.key,
                Uuid::new_v4().to_string(),
                enabled,
                trees.to_string()
            ],
        )?;
        let saved = snapshot(&transaction, conversation, &scope, epoch)?;
        transaction.commit()?;
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_script_type_must_be_text() {
        for kind in [Value::Null, json!(1), json!(false)] {
            let mut trees = json!([{"type":kind,"id":"script"}]);
            assert_eq!(normalize(&mut trees).unwrap_err().code, "invalid_input");
        }
    }
}
