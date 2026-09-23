use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use super::Storage;
use crate::{
    error::CoreError,
    tavern::{TavernVariableScope, TavernVariableSnapshot, TavernVariableVersion},
};

mod host_settings;
mod messages;
mod regexes;
mod scripts;
mod worldbooks;

pub(crate) use messages::{TavernMessageChange, TavernMessageCreating, TavernSwipeVariableChange};
pub(crate) use regexes::TavernRegexChange;
pub(crate) use scripts::TavernScriptChange;
pub(crate) use worldbooks::WorldbookCommand;

pub(super) fn init_schema(connection: &Connection) -> Result<(), CoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS tavern_variables (
            owner TEXT PRIMARY KEY,
            conversation_id TEXT UNIQUE REFERENCES conversations(id) ON DELETE CASCADE,
            character_id TEXT UNIQUE REFERENCES characters(id) ON DELETE CASCADE,
            preset_id TEXT UNIQUE REFERENCES prompt_presets(id) ON DELETE CASCADE,
            message_id TEXT UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
            revision TEXT NOT NULL,
            variables_json TEXT NOT NULL CHECK(json_valid(variables_json) AND json_type(variables_json) = 'object'),
            CHECK (
                (owner = 'global' AND conversation_id IS NULL AND character_id IS NULL AND preset_id IS NULL AND message_id IS NULL)
                OR (owner = 'chat:' || conversation_id AND conversation_id IS NOT NULL AND character_id IS NULL AND preset_id IS NULL AND message_id IS NULL)
                OR (owner = 'character:' || character_id AND conversation_id IS NULL AND character_id IS NOT NULL AND preset_id IS NULL AND message_id IS NULL)
                OR (owner = 'preset:' || preset_id AND conversation_id IS NULL AND character_id IS NULL AND preset_id IS NOT NULL AND message_id IS NULL)
                OR (owner = 'message:' || message_id AND conversation_id IS NULL AND character_id IS NULL AND preset_id IS NULL AND message_id IS NOT NULL)
            )
        );",
    )?;
    scripts::init_schema(connection)?;
    regexes::init_schema(connection)?;
    worldbooks::init_schema(connection)?;
    Ok(())
}

struct Owner {
    key: String,
    conversation: Option<String>,
    character: Option<String>,
    preset: Option<String>,
    message: Option<String>,
}

impl Storage {
    pub(crate) fn commit_tavern_macro_effects(
        &self,
        conversation_id: &str,
        expected: &[TavernVariableVersion],
        changes: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let scopes = [TavernVariableScope::Global, TavernVariableScope::Chat];
        if expected.len() != scopes.len()
            || expected
                .iter()
                .zip(&scopes)
                .any(|(version, scope)| version.scope != *scope)
            || changes
                .keys()
                .any(|scope| scope != "global" && scope != "chat")
        {
            return Err(CoreError::invalid_input("Invalid prompt macro scopes"));
        }
        // Read dependencies matter too: a concurrent write must not make a macro
        // commit a result computed from stale values in either scope.
        for version in expected {
            if snapshot(
                &transaction,
                conversation_id,
                version.scope.clone(),
                &version.epoch,
            )?
            .version
                != *version
            {
                return Err(CoreError::tavern_conflict("Prompt macro variables changed"));
            }
        }
        let mut saved = serde_json::Map::new();
        for (scope, version) in ["global", "chat"].iter().zip(expected) {
            if let Some(value) = changes.get(*scope) {
                saved.insert(
                    (*scope).into(),
                    serde_json::json!(replace(
                        &transaction,
                        conversation_id,
                        version,
                        &value.to_string(),
                    )?),
                );
            }
        }
        transaction.commit()?;
        Ok(serde_json::Value::Object(saved))
    }

    pub(crate) fn prepare_tavern_generation(
        &self,
        conversation_id: &str,
        provider: &str,
    ) -> Result<String, CoreError> {
        let id = Uuid::new_v4().to_string();
        let now = super::now_ms()?;
        let connection = self.lock()?;
        // One existing generations row; helper output never creates message rows.
        connection.execute(
            "INSERT INTO generations(id, conversation_id, kind, provider, status, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, 'tavern', ?3, 'generating', ?4, ?4)",
            params![id, conversation_id, provider, now],
        )?;
        Ok(id)
    }
}

fn resolve_owner(
    connection: &Connection,
    conversation_id: &str,
    scope: &TavernVariableScope,
) -> Result<Owner, CoreError> {
    let (character, preset): (Option<String>, String) = connection
        .query_row(
            "SELECT character_id, prompt_preset_id FROM conversations WHERE id = ?1",
            [conversation_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| CoreError::not_found("Tavern conversation does not exist"))?;
    let mut owner = Owner {
        key: String::new(),
        conversation: None,
        character: None,
        preset: None,
        message: None,
    };
    owner.key = match scope {
        TavernVariableScope::Global => "global".into(),
        TavernVariableScope::Chat => {
            owner.conversation = Some(conversation_id.into());
            format!("chat:{conversation_id}")
        }
        TavernVariableScope::Character => {
            let id = character
                .ok_or_else(|| CoreError::invalid_input("No character is bound to this chat"))?;
            owner.character = Some(id.clone());
            format!("character:{id}")
        }
        TavernVariableScope::Preset => {
            owner.preset = Some(preset.clone());
            format!("preset:{preset}")
        }
        TavernVariableScope::Message { message_id } => {
            let active: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE id = ?1 AND conversation_id = ?2
                    AND (variant_group_id IS NULL OR variant_active = 1))",
                params![message_id, conversation_id],
                |row| row.get(0),
            )?;
            if !active {
                return Err(CoreError::tavern_conflict(
                    "message is no longer in the active transcript",
                ));
            }
            owner.message = Some(message_id.clone());
            format!("message:{message_id}")
        }
    };
    Ok(owner)
}

fn load(connection: &Connection, owner: &str) -> Result<(String, String), CoreError> {
    if let Some(saved) = connection
        .query_row(
            "SELECT revision, variables_json FROM tavern_variables WHERE owner = ?1",
            [owner],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
    {
        return Ok(saved);
    }
    // Imported settings are initial values. Materialize them once so later
    // writes, reopen and exports all use the same versioned variable owner.
    let source = if let Some(id) = owner.strip_prefix("character:") {
        Some((
            id,
            true,
            "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
        ))
    } else {
        owner.strip_prefix("preset:").map(|id| {
            (
                id,
                false,
                "SELECT raw_json FROM prompt_preset_raw WHERE preset_id=?1",
            )
        })
    };
    if let Some((id, character, sql)) = source {
        let raw: Option<String> = connection
            .query_row(sql, [id], |row| row.get(0))
            .optional()?;
        if let Some(raw) = raw {
            let raw: serde_json::Value = serde_json::from_str(&raw)
                .map_err(|_| CoreError::storage("Invalid imported assistant settings JSON"))?;
            let root = if character {
                crate::card::parse::card_fields(&raw)
            } else {
                &raw
            };
            if root
                .pointer("/extensions/tavern_helper")
                .is_some_and(|value| !value.is_object())
                || (root.pointer("/extensions/tavern_helper").is_none()
                    && root
                        .pointer("/extensions/TavernHelper_characterScriptVariables")
                        .is_some())
            {
                return Err(CoreError::tavern_unsupported(
                    "Legacy assistant variable settings require migration",
                ));
            }
            if let Some(value) = root.pointer("/extensions/tavern_helper/variables") {
                if !value.is_object() {
                    return Err(CoreError::tavern_unsupported(
                        "Imported assistant variables must be an object",
                    ));
                }
                let revision = Uuid::new_v4().to_string();
                let variables = value.to_string();
                connection.execute(
                    "INSERT INTO tavern_variables(owner,character_id,preset_id,revision,variables_json) VALUES (?1,?2,?3,?4,?5)",
                    params![owner, character.then_some(id), (!character).then_some(id), revision, variables],
                )?;
                return Ok((revision, variables));
            }
        }
    }
    Ok((String::new(), "{}".into()))
}

impl Storage {
    pub(crate) fn export_tavern_settings(
        &self,
        owner: &str,
        output: &mut serde_json::Value,
    ) -> Result<(), CoreError> {
        let connection = self.lock()?;
        worldbooks::export(&connection, owner, output)?;
        let saved: Option<String> = connection
            .query_row(
                "SELECT variables_json FROM tavern_variables WHERE owner=?1",
                [owner],
                |row| row.get(0),
            )
            .optional()?;
        let mut fields = Vec::new();
        if let Some(saved) = saved {
            let variables = serde_json::from_str(&saved)
                .map_err(|_| CoreError::storage("Invalid assistant variable JSON"))?;
            fields.push(("variables", variables));
        }
        if let Some(trees) = scripts::export(&connection, owner)? {
            fields.push(("scripts", trees));
        }
        if let Some(rules) = regexes::export(&connection, owner)? {
            let extensions = output
                .as_object_mut()
                .ok_or_else(|| CoreError::storage("Invalid export object"))?
                .entry("extensions")
                .or_insert_with(|| serde_json::json!({}));
            extensions
                .as_object_mut()
                .ok_or_else(|| CoreError::tavern_unsupported("Invalid extension settings"))?
                .insert("regex_scripts".into(), rules);
        }
        if !fields.is_empty() {
            let mut target = output;
            for key in ["extensions", "tavern_helper"] {
                let object = target.as_object_mut().ok_or_else(|| {
                    CoreError::tavern_unsupported(
                        "Imported assistant settings container must be an object",
                    )
                })?;
                target = object.entry(key).or_insert_with(|| serde_json::json!({}));
            }
            target
                .as_object_mut()
                .ok_or_else(|| {
                    CoreError::tavern_unsupported(
                        "Imported assistant settings container must be an object",
                    )
                })?
                .extend(fields.into_iter().map(|(key, value)| (key.into(), value)));
        }
        Ok(())
    }
}

fn snapshot(
    connection: &Connection,
    conversation_id: &str,
    scope: TavernVariableScope,
    epoch: &str,
) -> Result<TavernVariableSnapshot, CoreError> {
    let owner = resolve_owner(connection, conversation_id, &scope)?;
    let (revision, variables_json) = load(connection, &owner.key)?;
    Ok(TavernVariableSnapshot {
        version: TavernVariableVersion {
            scope,
            owner: owner.key,
            revision,
            epoch: epoch.into(),
        },
        variables_json,
    })
}

fn replace(
    connection: &Connection,
    conversation_id: &str,
    expected: &TavernVariableVersion,
    variables_json: &str,
) -> Result<TavernVariableSnapshot, CoreError> {
    let owner = resolve_owner(connection, conversation_id, &expected.scope)?;
    replace_owned(connection, owner, expected, variables_json)
}

fn replace_owned(
    connection: &Connection,
    owner: Owner,
    expected: &TavernVariableVersion,
    variables_json: &str,
) -> Result<TavernVariableSnapshot, CoreError> {
    let value: serde_json::Value = serde_json::from_str(variables_json)
        .map_err(|_| CoreError::invalid_input("Tavern variables must be a JSON object"))?;
    if !value.is_object() {
        return Err(CoreError::invalid_input(
            "Tavern variables must be a JSON object",
        ));
    }
    let variables_json = value.to_string();
    if owner.key != expected.owner {
        return Err(CoreError::tavern_conflict("variable scope binding changed"));
    }
    if load(connection, &owner.key)?.0 != expected.revision {
        return Err(CoreError::tavern_conflict("variable revision changed"));
    }
    let revision = Uuid::new_v4().to_string();
    connection.execute(
        "INSERT INTO tavern_variables(owner, conversation_id, character_id, preset_id, message_id, revision, variables_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(owner) DO UPDATE SET revision = excluded.revision, variables_json = excluded.variables_json",
        params![owner.key, owner.conversation, owner.character, owner.preset, owner.message, revision, variables_json],
    )?;
    Ok(TavernVariableSnapshot {
        version: TavernVariableVersion {
            revision,
            ..expected.clone()
        },
        variables_json,
    })
}

impl Storage {
    pub(crate) fn now_rfc3339(&self) -> Result<String, CoreError> {
        super::now_rfc3339(&*self.lock()?)
    }

    /// Whether the bound character card carries an extension depth note. Native
    /// assembly injects it at depth like ST, independent of any bound worldbook,
    /// so it decides on its own whether that scan has to run.
    pub(crate) fn has_tavern_depth_note(&self, conversation: &str) -> Result<bool, CoreError> {
        let connection = self.lock()?;
        let character: Option<String> = connection
            .query_row(
                "SELECT character_id FROM conversations WHERE id=?1",
                [conversation],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        let Some(character) = character else {
            return Ok(false);
        };
        let raw: Option<String> = connection
            .query_row(
                "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
                [&character],
                |row| row.get(0),
            )
            .optional()?;
        let Some(raw) = raw else {
            return Ok(false);
        };
        let card: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|_| CoreError::storage("Invalid stored character card"))?;
        let data = card
            .get("data")
            .filter(|value| value.is_object())
            .unwrap_or(&card);
        Ok(data
            .pointer("/extensions/depth_prompt/prompt")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|text| !text.trim().is_empty()))
    }
}

impl Storage {
    pub(crate) fn load_tavern_variables(
        &self,
        conversation_id: &str,
        scope: TavernVariableScope,
        epoch: &str,
    ) -> Result<TavernVariableSnapshot, CoreError> {
        snapshot(&*self.lock()?, conversation_id, scope, epoch)
    }

    pub(crate) fn replace_tavern_variables(
        &self,
        conversation_id: &str,
        expected: &TavernVariableVersion,
        variables_json: &str,
    ) -> Result<TavernVariableSnapshot, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let saved = replace(&transaction, conversation_id, expected, variables_json)?;
        transaction.commit()?;
        Ok(saved)
    }
}

#[cfg(test)]
mod tests;
