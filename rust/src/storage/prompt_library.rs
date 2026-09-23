use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{Storage, asset::prune_unreferenced_assets, now_ms};
use crate::{
    asset::Asset,
    error::CoreError,
    prompt::{
        Character, CharacterPrompt, CustomPromptModule, ExampleDialogueTurn, LayoutEntryKind,
        Persona, PersonaPrompt, PromptConfiguration, PromptLayoutEntry, PromptModulePlacement,
        PromptModuleRole, PromptPreset, PromptPresetSummary,
    },
};

pub(crate) struct CharacterCardImport<'a> {
    pub name: &'a str,
    pub definition: &'a str,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    pub card_image_asset: Option<&'a Asset>,
    pub raw_bytes: &'a [u8],
    pub format: &'a str,
}

fn insert_character_in(
    connection: &Connection,
    name: &str,
    definition: &str,
    first_message: Option<String>,
    alternate_greetings: Vec<String>,
    card_image_asset_id: Option<String>,
) -> Result<Character, CoreError> {
    let name = validate_entity_name(name, "Character")?;
    let id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let greetings_json = serde_json::to_string(&alternate_greetings)
        .map_err(|error| CoreError::internal(format!("failed to serialize greetings: {error}")))?;
    connection.execute(
        "INSERT INTO characters(id, name, definition, first_message, alternate_greetings_json, card_image_asset_id, created_at_ms, updated_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            name,
            definition,
            first_message,
            greetings_json,
            card_image_asset_id,
            now,
            now
        ],
    )?;
    Ok(Character {
        id,
        name,
        definition: definition.to_owned(),
        first_message,
        alternate_greetings,
        card_image_asset_id,
        created_at_ms: now,
        updated_at_ms: now,
    })
}

fn upsert_character_card_raw_in(
    connection: &Connection,
    character_id: &str,
    raw_bytes: &[u8],
    format: &str,
) -> Result<(), CoreError> {
    let now = now_ms()?;
    let raw_json = String::from_utf8(raw_bytes.to_vec())
        .unwrap_or_else(|_| String::from_utf8_lossy(raw_bytes).into_owned());
    connection.execute(
        "INSERT INTO character_card_raw (character_id, raw_json, imported_at_ms, format)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(character_id) DO UPDATE SET
            raw_json = excluded.raw_json,
            imported_at_ms = excluded.imported_at_ms,
            format = excluded.format",
        params![character_id, raw_json, now, format],
    )?;
    Ok(())
}

fn load_custom_modules(
    connection: &Connection,
    preset_id: &str,
) -> Result<Vec<CustomPromptModule>, CoreError> {
    let mut statement = connection.prepare(
        "SELECT id, name, content, enabled, position, role, placement, injection_depth, triggers_json, interop_json
         FROM prompt_preset_modules
         WHERE preset_id = ?1
         ORDER BY position ASC, id ASC",
    )?;
    let mut rows = statement.query([preset_id])?;
    let mut modules = Vec::new();
    while let Some(row) = rows.next()? {
        let role = match row.get::<_, String>(5)?.as_str() {
            "user" => PromptModuleRole::User,
            "assistant" => PromptModuleRole::Assistant,
            "system" => PromptModuleRole::System,
            value => {
                return Err(CoreError::storage(format!(
                    "invalid prompt module role: {value}"
                )));
            }
        };
        let placement = match row.get::<_, i64>(6)? {
            0 => PromptModulePlacement::Relative,
            1 => PromptModulePlacement::InChat,
            value => {
                return Err(CoreError::storage(format!(
                    "invalid prompt module placement: {value}"
                )));
            }
        };
        let order = u32::try_from(row.get::<_, i64>(4)?).map_err(|error| {
            CoreError::storage(format!("invalid prompt module position: {error}"))
        })?;
        let injection_depth = u32::try_from(row.get::<_, i64>(7)?)
            .map_err(|error| CoreError::storage(format!("invalid prompt module depth: {error}")))?;
        let triggers = serde_json::from_str(&row.get::<_, String>(8)?).map_err(|error| {
            CoreError::storage(format!("invalid prompt module triggers: {error}"))
        })?;
        let interop = row
            .get::<_, Option<String>>(9)?
            .map(|json| {
                serde_json::from_str(&json)
                    .map_err(|_| CoreError::storage("Invalid prompt module interop metadata."))
            })
            .transpose()?;
        modules.push(CustomPromptModule {
            interop,
            id: row.get(0)?,
            name: row.get(1)?,
            content: row.get(2)?,
            enabled: row.get::<_, i64>(3)? != 0,
            order,
            role,
            placement,
            injection_depth,
            triggers,
        });
    }
    Ok(modules)
}

impl Storage {
    pub fn resolve_prompt_configuration(
        &self,
        conversation_id: &str,
    ) -> Result<PromptConfiguration, CoreError> {
        let connection = self.lock()?;
        Self::resolve_prompt_configuration_from(&connection, conversation_id)
    }

    pub(super) fn resolve_prompt_configuration_from(
        connection: &Connection,
        conversation_id: &str,
    ) -> Result<PromptConfiguration, CoreError> {
        let (character_id, persona_id, prompt_preset_id) = connection
            .query_row(
                "SELECT character_id, persona_id, prompt_preset_id
                 FROM conversations WHERE id = ?1",
                [conversation_id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .map_err(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => {
                    CoreError::not_found("Conversation not found.")
                }
                other => CoreError::storage(other.to_string()),
            })?;

        let character = if let Some(ref char_id) = character_id {
            connection
                .query_row(
                    "SELECT name, definition FROM characters WHERE id = ?1",
                    [&char_id],
                    |row| {
                        let name: String = row.get(0)?;
                        let definition: String = row.get(1)?;
                        if name.trim().is_empty() && definition.trim().is_empty() {
                            Ok(None)
                        } else {
                            Ok(Some(CharacterPrompt { name, definition }))
                        }
                    },
                )
                .optional()?
                .flatten()
        } else {
            None
        };

        let persona = if let Some(p_id) = persona_id {
            connection
                .query_row(
                    "SELECT name, content FROM personas WHERE id = ?1",
                    [&p_id],
                    |row| {
                        let name: String = row.get(0)?;
                        let content: String = row.get(1)?;
                        if name.trim().is_empty() && content.trim().is_empty() {
                            Ok(None)
                        } else {
                            Ok(Some(PersonaPrompt { name, content }))
                        }
                    },
                )
                .optional()?
                .flatten()
        } else {
            None
        };

        let preset_row = connection
            .query_row(
                "SELECT id, system_prompt, scenario, example_dialogue_json
                 FROM prompt_presets WHERE id = ?1",
                [&prompt_preset_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?;

        let (active_preset_id, system_prompt, scenario, example_dialogue_json) = match preset_row {
            Some(row) => row,
            None => {
                return Err(CoreError::storage(format!(
                    "bound prompt preset '{prompt_preset_id}' does not exist (storage invariant violation)"
                )));
            }
        };

        let example_dialogue = serde_json::from_str::<Vec<ExampleDialogueTurn>>(
            &example_dialogue_json,
        )
        .map_err(|error| CoreError::storage(format!("invalid example dialogue: {error}")))?;

        let custom_modules = load_custom_modules(connection, &active_preset_id)?;

        let mut layout_statement = connection.prepare(
            "SELECT entry_kind, entry_id, position, enabled
             FROM prompt_preset_layout
             WHERE preset_id = ?1
             ORDER BY position ASC",
        )?;
        let layout_rows = layout_statement.query_map([&active_preset_id], |row| {
            let kind_str = row.get::<_, String>(0)?;
            let entry_kind = if kind_str == "module" {
                LayoutEntryKind::Module
            } else {
                LayoutEntryKind::Anchor
            };
            Ok(PromptLayoutEntry {
                entry_kind,
                entry_id: row.get(1)?,
                position: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
            })
        })?;
        let layout = layout_rows.collect::<Result<Vec<_>, _>>()?;

        let card = if let Some(char_id) = character_id {
            let raw: Option<(String, Option<String>, String)> = connection
                .query_row(
                    "SELECT r.raw_json,c.first_message,c.alternate_greetings_json
                     FROM character_card_raw r JOIN characters c ON c.id=r.character_id
                     WHERE r.character_id=?1",
                    [&char_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let (Some((raw, first_message, alternate_greetings)), Some(character)) =
                (raw, character.as_ref())
            {
                let raw: serde_json::Value = serde_json::from_str(&raw)
                    .map_err(|_| CoreError::storage("Invalid stored character card."))?;
                let alternate_greetings = serde_json::from_str(&alternate_greetings)
                    .map_err(|_| CoreError::storage("Invalid stored greetings."))?;
                let domain = Character {
                    id: char_id,
                    name: character.name.clone(),
                    definition: character.definition.clone(),
                    first_message,
                    alternate_greetings,
                    card_image_asset_id: None,
                    created_at_ms: 0,
                    updated_at_ms: 0,
                };
                let merged = crate::card::merge::merge_card(&raw, &domain);
                Some(crate::preset::CardPromptFields::from_data(&merged["data"]))
            } else {
                None
            }
        } else {
            None
        };
        Ok(PromptConfiguration {
            interop: crate::preset::storage::runtime(connection, &active_preset_id)?,
            card,
            generation_type: "normal".into(),
            system_prompt,
            character,
            persona,
            scenario,
            scene_state: None,
            tavern_worldbook: None,
            context_summary: None,
            scene_state_snapshot_id: None,
            scene_state_anchor_id: None,
            example_dialogue,
            custom_modules,
            layout,
        })
    }

    // --- Character CRUD ---
    pub fn create_character_full(
        &self,
        name: &str,
        definition: &str,
        first_message: Option<String>,
        alternate_greetings: Vec<String>,
        card_image_asset_id: Option<String>,
    ) -> Result<Character, CoreError> {
        let connection = self.lock()?;
        insert_character_in(
            &connection,
            name,
            definition,
            first_message,
            alternate_greetings,
            card_image_asset_id,
        )
    }

    pub(crate) fn import_character_card_atomic(
        &self,
        import: CharacterCardImport<'_>,
    ) -> Result<Character, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        if let Some(asset) = import.card_image_asset {
            super::insert_asset_row(&transaction, asset)?;
        }
        let character = insert_character_in(
            &transaction,
            import.name,
            import.definition,
            import.first_message,
            import.alternate_greetings,
            import.card_image_asset.map(|asset| asset.id.clone()),
        )?;
        upsert_character_card_raw_in(&transaction, &character.id, import.raw_bytes, import.format)?;
        transaction.commit()?;
        Ok(character)
    }

    pub fn create_character(&self, name: &str, definition: &str) -> Result<Character, CoreError> {
        self.create_character_full(name, definition, None, Vec::new(), None)
    }

    pub fn list_characters(&self) -> Result<Vec<Character>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, name, definition, first_message, alternate_greetings_json, card_image_asset_id, created_at_ms, updated_at_ms
             FROM characters
             ORDER BY updated_at_ms DESC, created_at_ms DESC, name ASC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            let greetings_json: String = row.get(4)?;
            let alternate_greetings = serde_json::from_str(&greetings_json).unwrap_or_default();
            Ok(Character {
                id: row.get(0)?,
                name: row.get(1)?,
                definition: row.get(2)?,
                first_message: row.get(3)?,
                alternate_greetings,
                card_image_asset_id: row.get(5)?,
                created_at_ms: row.get(6)?,
                updated_at_ms: row.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_character(&self, id: &str) -> Result<Option<Character>, CoreError> {
        self.lock()?
            .query_row(
                "SELECT id, name, definition, first_message, alternate_greetings_json, card_image_asset_id, created_at_ms, updated_at_ms
                 FROM characters WHERE id = ?1",
                [id],
                |row| {
                    let greetings_json: String = row.get(4)?;
                    let alternate_greetings =
                        serde_json::from_str(&greetings_json).unwrap_or_default();
                    Ok(Character {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        definition: row.get(2)?,
                        first_message: row.get(3)?,
                        alternate_greetings,
                        card_image_asset_id: row.get(5)?,
                        created_at_ms: row.get(6)?,
                        updated_at_ms: row.get(7)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn update_character_full(
        &self,
        id: &str,
        name: &str,
        definition: &str,
        first_message: Option<String>,
        alternate_greetings: Vec<String>,
    ) -> Result<Character, CoreError> {
        let name = validate_entity_name(name, "Character")?;
        let now = now_ms()?;
        let greetings_json =
            serde_json::to_string(&alternate_greetings).unwrap_or_else(|_| "[]".to_string());
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let changed = tx.execute(
            "UPDATE characters
             SET name = ?2, definition = ?3, first_message = ?4, alternate_greetings_json = ?5, updated_at_ms = ?6
             WHERE id = ?1",
            params![id, name, definition, first_message, greetings_json, now],
        )?;
        if changed == 0 {
            return Err(CoreError::not_found("Character not found."));
        }
        let (card_image_asset_id, created_at_ms) = tx.query_row(
            "SELECT card_image_asset_id, created_at_ms FROM characters WHERE id = ?1",
            [id],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?)),
        )?;
        tx.commit()?;
        Ok(Character {
            id: id.to_owned(),
            name,
            definition: definition.to_owned(),
            first_message,
            alternate_greetings,
            card_image_asset_id,
            created_at_ms,
            updated_at_ms: now,
        })
    }

    pub fn update_character(
        &self,
        id: &str,
        name: &str,
        definition: &str,
    ) -> Result<Character, CoreError> {
        let name = validate_entity_name(name, "Character")?;
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let changed = tx.execute(
            "UPDATE characters
             SET name = ?2, definition = ?3, updated_at_ms = ?4
             WHERE id = ?1",
            params![id, name, definition, now],
        )?;
        if changed == 0 {
            return Err(CoreError::not_found("Character not found."));
        }
        let (first_message, greetings_json, card_image_asset_id, created_at_ms) = tx.query_row(
            "SELECT first_message, alternate_greetings_json, card_image_asset_id, created_at_ms
             FROM characters WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )?;
        tx.commit()?;
        let alternate_greetings = serde_json::from_str(&greetings_json).unwrap_or_default();
        Ok(Character {
            id: id.to_owned(),
            name,
            definition: definition.to_owned(),
            first_message,
            alternate_greetings,
            card_image_asset_id,
            created_at_ms,
            updated_at_ms: now,
        })
    }

    pub fn duplicate_character(&self, id: &str) -> Result<Character, CoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let (name, definition, first_message, greetings_json, card_image_asset_id): (
            String,
            String,
            Option<String>,
            String,
            Option<String>,
        ) = transaction
            .query_row(
                "SELECT name, definition, first_message, alternate_greetings_json, card_image_asset_id
                 FROM characters WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?
            .ok_or_else(|| CoreError::not_found("Character not found."))?;
        let alternate_greetings = serde_json::from_str(&greetings_json)
            .map_err(|_| CoreError::storage("Invalid stored character greetings"))?;
        let copy_name = format!("{name} Copy");
        let copy = insert_character_in(
            &transaction,
            &copy_name,
            &definition,
            first_message,
            alternate_greetings,
            card_image_asset_id,
        )?;
        transaction.execute(
            "INSERT INTO character_card_raw(character_id,raw_json,imported_at_ms,format)
             SELECT ?1,raw_json,?2,format FROM character_card_raw WHERE character_id=?3",
            params![copy.id, now_ms()?, id],
        )?;
        let owner = format!("character:{}", copy.id);
        transaction.execute(
            "INSERT INTO tavern_variables(owner,character_id,revision,variables_json)
             SELECT ?1,?2,?3,variables_json FROM tavern_variables WHERE character_id=?4",
            params![owner, copy.id, Uuid::new_v4().to_string(), id],
        )?;
        transaction.execute(
            "INSERT INTO tavern_scripts(owner,character_id,revision,enabled,trees_json)
             SELECT ?1,?2,?3,enabled,trees_json FROM tavern_scripts WHERE character_id=?4",
            params![owner, copy.id, Uuid::new_v4().to_string(), id],
        )?;
        transaction.execute(
            "INSERT INTO tavern_regexes(owner,character_id,revision,enabled,rules_json)
             SELECT ?1,?2,?3,enabled,rules_json FROM tavern_regexes WHERE character_id=?4",
            params![owner, copy.id, Uuid::new_v4().to_string(), id],
        )?;
        transaction.execute(
            "INSERT INTO tavern_worldbook_bindings(owner,character_id,revision,data_json)
             SELECT ?1,?2,?3,data_json FROM tavern_worldbook_bindings WHERE character_id=?4",
            params![owner, copy.id, Uuid::new_v4().to_string(), id],
        )?;
        transaction.commit()?;
        Ok(copy)
    }

    pub fn delete_character(&self, id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let card_image_asset_id = tx
            .query_row(
                "SELECT card_image_asset_id FROM characters WHERE id = ?1",
                [id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::not_found("Character not found."))?;
        tx.execute(
            "DELETE FROM character_card_raw WHERE character_id = ?1",
            [id],
        )?;
        tx.execute(
            "UPDATE conversations SET character_id = NULL WHERE character_id = ?1",
            [id],
        )?;
        let deleted = tx.execute("DELETE FROM characters WHERE id = ?1", [id])?;
        if deleted == 0 {
            return Err(CoreError::not_found("Character not found."));
        }
        let unreferenced_paths = prune_unreferenced_assets(&tx, card_image_asset_id.as_slice())?;
        tx.commit()?;
        drop(connection);

        for path in unreferenced_paths {
            let _ = self.asset_store.delete_file(&path);
        }
        Ok(())
    }

    pub fn set_character_card_raw(
        &self,
        character_id: &str,
        raw_bytes: Vec<u8>,
    ) -> Result<(), CoreError> {
        self.set_character_card_raw_with_format(character_id, &raw_bytes, "json")
    }

    pub fn set_character_card_raw_with_format(
        &self,
        character_id: &str,
        raw_bytes: &[u8],
        format: &str,
    ) -> Result<(), CoreError> {
        let connection = self.lock()?;
        upsert_character_card_raw_in(&connection, character_id, raw_bytes, format)
    }

    pub fn get_character_card_raw(&self, character_id: &str) -> Result<Option<Vec<u8>>, CoreError> {
        let connection = self.lock()?;
        let result = connection
            .query_row(
                "SELECT raw_json FROM character_card_raw WHERE character_id = ?1",
                [character_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(result.map(|s| s.into_bytes()))
    }

    pub fn set_character_image_asset_id(
        &self,
        id: &str,
        asset_id: Option<&str>,
    ) -> Result<(), CoreError> {
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let previous_asset_id = tx
            .query_row(
                "SELECT card_image_asset_id FROM characters WHERE id = ?1",
                [id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::not_found("Character not found."))?;
        tx.execute(
            "UPDATE characters SET card_image_asset_id = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![id, asset_id, now],
        )?;
        let unreferenced_paths = if previous_asset_id.as_deref() == asset_id {
            Vec::new()
        } else {
            prune_unreferenced_assets(&tx, previous_asset_id.as_slice())?
        };
        tx.commit()?;
        drop(connection);

        for path in unreferenced_paths {
            let _ = self.asset_store.delete_file(&path);
        }
        Ok(())
    }

    // --- Persona CRUD ---
    pub fn create_persona(&self, name: &str, content: &str) -> Result<Persona, CoreError> {
        let name = validate_entity_name(name, "Persona")?;
        let id = Uuid::new_v4().to_string();
        let now = now_ms()?;
        let persona = Persona {
            id: id.clone(),
            name,
            content: content.to_owned(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.lock()?.execute(
            "INSERT INTO personas(id, name, content, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                persona.id,
                persona.name,
                persona.content,
                persona.created_at_ms,
                persona.updated_at_ms
            ],
        )?;
        Ok(persona)
    }

    pub fn list_personas(&self) -> Result<Vec<Persona>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, name, content, created_at_ms, updated_at_ms
             FROM personas
             ORDER BY updated_at_ms DESC, created_at_ms DESC, name ASC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Persona {
                id: row.get(0)?,
                name: row.get(1)?,
                content: row.get(2)?,
                created_at_ms: row.get(3)?,
                updated_at_ms: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_persona(&self, id: &str) -> Result<Option<Persona>, CoreError> {
        self.lock()?
            .query_row(
                "SELECT id, name, content, created_at_ms, updated_at_ms
                 FROM personas WHERE id = ?1",
                [id],
                |row| {
                    Ok(Persona {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        content: row.get(2)?,
                        created_at_ms: row.get(3)?,
                        updated_at_ms: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn update_persona(
        &self,
        id: &str,
        name: &str,
        content: &str,
    ) -> Result<Persona, CoreError> {
        let name = validate_entity_name(name, "Persona")?;
        let now = now_ms()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let changed = tx.execute(
            "UPDATE personas
             SET name = ?2, content = ?3, updated_at_ms = ?4
             WHERE id = ?1",
            params![id, name, content, now],
        )?;
        if changed == 0 {
            return Err(CoreError::not_found("Persona not found."));
        }
        let created_at_ms = tx.query_row(
            "SELECT created_at_ms FROM personas WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(Persona {
            id: id.to_owned(),
            name,
            content: content.to_owned(),
            created_at_ms,
            updated_at_ms: now,
        })
    }

    pub fn duplicate_persona(&self, id: &str) -> Result<Persona, CoreError> {
        let existing = self
            .get_persona(id)?
            .ok_or_else(|| CoreError::not_found("Persona not found."))?;
        let copy_name = format!("{} Copy", existing.name);
        self.create_persona(&copy_name, &existing.content)
    }

    pub fn delete_persona(&self, id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        tx.execute(
            "UPDATE conversations SET persona_id = NULL WHERE persona_id = ?1",
            [id],
        )?;
        let deleted = tx.execute("DELETE FROM personas WHERE id = ?1", [id])?;
        if deleted == 0 {
            return Err(CoreError::not_found("Persona not found."));
        }
        tx.commit()?;
        Ok(())
    }

    // --- Prompt Preset CRUD ---
    pub fn create_prompt_preset(
        &self,
        name: &str,
        system_prompt: &str,
        scenario: &str,
        example_dialogue: &[ExampleDialogueTurn],
    ) -> Result<PromptPreset, CoreError> {
        let name = validate_entity_name(name, "Prompt preset")?;
        let id = Uuid::new_v4().to_string();
        let now = now_ms()?;
        let example_dialogue_json = serde_json::to_string(example_dialogue)
            .map_err(|error| CoreError::storage(error.to_string()))?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        tx.execute(
            "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
            params![
                id,
                name,
                system_prompt,
                scenario,
                example_dialogue_json,
                now,
                now
            ],
        )?;
        let mut layout = Vec::new();
        for (pos, anchor) in [
            "system",
            "character",
            "persona",
            "scenario",
            "example_dialogue",
            "chat_history",
        ]
        .into_iter()
        .enumerate()
        {
            let pos = pos as i64;
            tx.execute(
                "INSERT INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
                 VALUES (?1, 'anchor', ?2, ?3, 1)",
                params![id, anchor, pos],
            )?;
            layout.push(PromptLayoutEntry {
                entry_kind: LayoutEntryKind::Anchor,
                entry_id: anchor.to_owned(),
                position: pos,
                enabled: true,
            });
        }
        tx.commit()?;
        Ok(PromptPreset {
            id,
            name,
            system_prompt: system_prompt.to_owned(),
            scenario: scenario.to_owned(),
            example_dialogue: example_dialogue.to_vec(),
            custom_modules: Vec::new(),
            layout,
            is_default: false,
            created_at_ms: now,
            updated_at_ms: now,
        })
    }

    pub fn list_prompt_presets(&self) -> Result<Vec<PromptPresetSummary>, CoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, name, is_default, updated_at_ms
             FROM prompt_presets
             ORDER BY is_default DESC, updated_at_ms DESC, name ASC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(PromptPresetSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                is_default: row.get::<_, i64>(2)? != 0,
                updated_at_ms: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_prompt_preset(&self, id: &str) -> Result<Option<PromptPreset>, CoreError> {
        let connection = self.lock()?;
        let row = connection
            .query_row(
                "SELECT id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms
                 FROM prompt_presets WHERE id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)? != 0,
                        row.get::<_, i64>(6)?,
                        row.get::<_, i64>(7)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            id,
            name,
            system_prompt,
            scenario,
            example_dialogue_json,
            is_default,
            created_at_ms,
            updated_at_ms,
        )) = row
        else {
            return Ok(None);
        };

        let example_dialogue = serde_json::from_str::<Vec<ExampleDialogueTurn>>(
            &example_dialogue_json,
        )
        .map_err(|error| CoreError::storage(format!("invalid example dialogue: {error}")))?;

        let custom_modules = load_custom_modules(&connection, &id)?;

        let mut layout_statement = connection.prepare(
            "SELECT entry_kind, entry_id, position, enabled
             FROM prompt_preset_layout
             WHERE preset_id = ?1
             ORDER BY position ASC",
        )?;
        let layout_rows = layout_statement.query_map([&id], |row| {
            let kind_str = row.get::<_, String>(0)?;
            let entry_kind = if kind_str == "module" {
                LayoutEntryKind::Module
            } else {
                LayoutEntryKind::Anchor
            };
            Ok(PromptLayoutEntry {
                entry_kind,
                entry_id: row.get(1)?,
                position: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
            })
        })?;
        let layout = layout_rows.collect::<Result<Vec<_>, _>>()?;

        Ok(Some(PromptPreset {
            id,
            name,
            system_prompt,
            scenario,
            example_dialogue,
            custom_modules,
            layout,
            is_default,
            created_at_ms,
            updated_at_ms,
        }))
    }

    pub fn update_prompt_preset_fields(
        &self,
        id: &str,
        name: &str,
        system_prompt: &str,
        scenario: &str,
        example_dialogue: &[ExampleDialogueTurn],
    ) -> Result<PromptPreset, CoreError> {
        let name = validate_entity_name(name, "Prompt preset")?;
        let now = now_ms()?;
        let example_dialogue_json = serde_json::to_string(example_dialogue)
            .map_err(|error| CoreError::storage(error.to_string()))?;
        let changed = self.lock()?.execute(
            "UPDATE prompt_presets
             SET name = ?2, system_prompt = ?3, scenario = ?4, example_dialogue_json = ?5, updated_at_ms = ?6
             WHERE id = ?1",
            params![id, name, system_prompt, scenario, example_dialogue_json, now],
        )?;
        if changed == 0 {
            return Err(CoreError::not_found("Prompt preset not found."));
        }
        self.get_prompt_preset(id)?
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn duplicate_prompt_preset(&self, id: &str) -> Result<PromptPreset, CoreError> {
        let existing = self
            .get_prompt_preset(id)?
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))?;
        let new_id = Uuid::new_v4().to_string();
        let new_name = format!("{} Copy", existing.name);
        let now = now_ms()?;
        let examples_json = serde_json::to_string(&existing.example_dialogue)
            .map_err(|error| CoreError::storage(error.to_string()))?;

        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        tx.execute(
            "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
            params![
                new_id,
                new_name,
                existing.system_prompt,
                existing.scenario,
                examples_json,
                now,
                now
            ],
        )?;

        let mut module_id_map = HashMap::new();
        let mut new_modules = Vec::with_capacity(existing.custom_modules.len());
        for module in &existing.custom_modules {
            let new_mod_id = Uuid::new_v4().to_string();
            let triggers_json =
                serde_json::to_string(&module.triggers).unwrap_or_else(|_| "[]".to_owned());
            let role_str = match module.role {
                PromptModuleRole::User => "user",
                PromptModuleRole::Assistant => "assistant",
                PromptModuleRole::System => "system",
            };
            let placement_val = match module.placement {
                PromptModulePlacement::InChat => 1i64,
                PromptModulePlacement::Relative => 0i64,
            };
            tx.execute(
                "INSERT INTO prompt_preset_modules(id, preset_id, name, content, enabled, position, role, placement, injection_depth, triggers_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    new_mod_id,
                    new_id,
                    module.name,
                    module.content,
                    i64::from(module.enabled),
                    i64::from(module.order),
                    role_str,
                    placement_val,
                    i64::from(module.injection_depth),
                    triggers_json,
                ],
            )?;
            tx.execute(
                "UPDATE prompt_preset_modules SET interop_json=?2 WHERE id=?1",
                params![
                    new_mod_id,
                    module
                        .interop
                        .as_ref()
                        .map(serde_json::to_string)
                        .transpose()
                        .map_err(|e| CoreError::storage(e.to_string()))?
                ],
            )?;
            module_id_map.insert(module.id.clone(), new_mod_id.clone());
            new_modules.push(CustomPromptModule {
                id: new_mod_id,
                name: module.name.clone(),
                content: module.content.clone(),
                enabled: module.enabled,
                order: module.order,
                role: module.role,
                placement: module.placement,
                injection_depth: module.injection_depth,
                triggers: module.triggers.clone(),
                interop: module.interop.clone(),
            });
        }

        tx.execute("INSERT INTO prompt_preset_raw(preset_id,raw_json,apply_sampling) SELECT ?2,raw_json,apply_sampling FROM prompt_preset_raw WHERE preset_id=?1",params![id,new_id])?;
        let mut new_layout = Vec::with_capacity(existing.layout.len());
        for entry in &existing.layout {
            let kind_str = match entry.entry_kind {
                LayoutEntryKind::Anchor => "anchor",
                LayoutEntryKind::Module => "module",
            };
            let target_entry_id = if entry.entry_kind == LayoutEntryKind::Module {
                module_id_map
                    .get(&entry.entry_id)
                    .cloned()
                    .unwrap_or_else(|| entry.entry_id.clone())
            } else {
                entry.entry_id.clone()
            };
            tx.execute(
                "INSERT INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    new_id,
                    kind_str,
                    target_entry_id,
                    entry.position,
                    i64::from(entry.enabled)
                ],
            )?;
            new_layout.push(PromptLayoutEntry {
                entry_kind: entry.entry_kind,
                entry_id: target_entry_id,
                position: entry.position,
                enabled: entry.enabled,
            });
        }

        tx.commit()?;

        Ok(PromptPreset {
            id: new_id,
            name: new_name,
            system_prompt: existing.system_prompt,
            scenario: existing.scenario,
            example_dialogue: existing.example_dialogue,
            custom_modules: new_modules,
            layout: new_layout,
            is_default: false,
            created_at_ms: now,
            updated_at_ms: now,
        })
    }

    pub fn delete_prompt_preset(&self, id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let is_default: Option<bool> = tx
            .query_row(
                "SELECT is_default FROM prompt_presets WHERE id = ?1",
                [id],
                |row| Ok(row.get::<_, i64>(0)? != 0),
            )
            .optional()?;
        let Some(is_default) = is_default else {
            return Err(CoreError::not_found("Prompt preset not found."));
        };
        if is_default {
            return Err(CoreError::invalid_input(
                "Cannot delete the default prompt preset.",
            ));
        }

        let default_id: String = tx.query_row(
            "SELECT id FROM prompt_presets WHERE is_default = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )?;

        tx.execute(
            "UPDATE conversations SET prompt_preset_id = ?1 WHERE prompt_preset_id = ?2",
            params![default_id, id],
        )?;
        tx.execute("DELETE FROM prompt_presets WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    // --- Preset Custom Modules Management ---
    pub fn add_custom_prompt_to_preset(
        &self,
        preset_id: &str,
        name: &str,
        content: &str,
    ) -> Result<CustomPromptModule, CoreError> {
        self.add_custom_prompt_to_preset_v2(
            preset_id,
            name,
            content,
            PromptModuleRole::System,
            PromptModulePlacement::Relative,
            4,
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_custom_prompt_to_preset_v2(
        &self,
        preset_id: &str,
        name: &str,
        content: &str,
        role: PromptModuleRole,
        placement: PromptModulePlacement,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<CustomPromptModule, CoreError> {
        let name = validate_prompt_module_name(name)?;
        crate::prompt::validate_injection_depth(injection_depth)?;
        let id = Uuid::new_v4().to_string();
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let preset_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE id = ?1)",
            [preset_id],
            |row| row.get(0),
        )?;
        if !preset_exists {
            return Err(CoreError::not_found("Prompt preset not found."));
        }
        let position = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM prompt_preset_modules WHERE preset_id = ?1",
            [preset_id],
            |row| row.get::<_, i64>(0),
        )?;
        let role_str = match role {
            PromptModuleRole::User => "user",
            PromptModuleRole::Assistant => "assistant",
            PromptModuleRole::System => "system",
        };
        let placement_val = match placement {
            PromptModulePlacement::InChat => 1i64,
            PromptModulePlacement::Relative => 0i64,
        };
        let triggers_json =
            serde_json::to_string(&triggers).map_err(|e| CoreError::storage(e.to_string()))?;

        let imported: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_preset_raw WHERE preset_id=?1)",
            [preset_id],
            |r| r.get(0),
        )?;
        let interop = imported.then(|| crate::preset::ModuleInterop {
            identifier: id.clone(),
            marker: false,
            extension: false,
            injection_order: 100,
            generation_triggers: vec![],
            forbid_overrides: false,
        });
        let interop_json = interop
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| CoreError::storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO prompt_preset_modules(id, preset_id, name, content, enabled, position, role, placement, injection_depth, triggers_json, interop_json)
             VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                preset_id,
                name,
                content,
                position,
                role_str,
                placement_val,
                i64::from(injection_depth),
                triggers_json,
                interop_json,
            ],
        )?;

        // 在 layout 中插入新 module：默认放在 example_dialogue 锚点之前（若有），或放在末尾
        let mut current_entries: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT entry_kind, entry_id FROM prompt_preset_layout WHERE preset_id = ?1 ORDER BY position ASC",
            )?;
            let rows = stmt.query_map([preset_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let insert_idx = current_entries
            .iter()
            .position(|(kind, entry_id)| kind == "anchor" && entry_id == "example_dialogue")
            .unwrap_or(current_entries.len());
        current_entries.insert(insert_idx, ("module".to_owned(), id.clone()));

        // 先插入新条目（使用临时负数位置以满足唯一键）
        tx.execute(
            "INSERT INTO prompt_preset_layout(preset_id, entry_kind, entry_id, position, enabled)
             VALUES (?1, 'module', ?2, -999999, 1)",
            params![preset_id, id],
        )?;

        // 两趟更新消除 UNIQUE(preset_id, position) 冲突
        for (pos, (kind, entry_id)) in current_entries.iter().enumerate() {
            tx.execute(
                "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
                params![preset_id, kind, -(pos as i64) - 1, entry_id],
            )?;
        }
        for (pos, (kind, entry_id)) in current_entries.iter().enumerate() {
            tx.execute(
                "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
                params![preset_id, kind, pos as i64, entry_id],
            )?;
        }

        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(CustomPromptModule {
            interop,
            id,
            name: name.to_owned(),
            content: content.to_owned(),
            enabled: true,
            order: u32::try_from(position).map_err(|error| {
                CoreError::storage(format!("invalid prompt module position: {error}"))
            })?,
            role,
            placement,
            injection_depth,
            triggers,
        })
    }

    pub fn update_custom_prompt_in_preset(
        &self,
        preset_id: &str,
        module_id: &str,
        name: &str,
        content: &str,
        enabled: bool,
    ) -> Result<(), CoreError> {
        let name = validate_prompt_module_name(name)?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let changed = tx.execute(
            "UPDATE prompt_preset_modules
             SET name = ?3, content = ?4, enabled = ?5
             WHERE id = ?1 AND preset_id = ?2",
            params![module_id, preset_id, name, content, i64::from(enabled)],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input("Prompt module does not exist."));
        }
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_custom_prompt_in_preset_v2(
        &self,
        preset_id: &str,
        module_id: &str,
        name: &str,
        content: &str,
        enabled: bool,
        role: PromptModuleRole,
        placement: PromptModulePlacement,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<(), CoreError> {
        let name = validate_prompt_module_name(name)?;
        crate::prompt::validate_injection_depth(injection_depth)?;
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let role_str = match role {
            PromptModuleRole::User => "user",
            PromptModuleRole::Assistant => "assistant",
            PromptModuleRole::System => "system",
        };
        let placement_val = match placement {
            PromptModulePlacement::InChat => 1i64,
            PromptModulePlacement::Relative => 0i64,
        };
        let triggers_json =
            serde_json::to_string(&triggers).map_err(|e| CoreError::storage(e.to_string()))?;

        let changed = tx.execute(
            "UPDATE prompt_preset_modules
             SET name = ?3, content = ?4, enabled = ?5, role = ?6, placement = ?7, injection_depth = ?8, triggers_json = ?9
             WHERE id = ?1 AND preset_id = ?2",
            params![
                module_id,
                preset_id,
                name,
                content,
                i64::from(enabled),
                role_str,
                placement_val,
                i64::from(injection_depth),
                triggers_json,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input("Prompt module does not exist."));
        }
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_custom_prompt_from_preset(
        &self,
        preset_id: &str,
        module_id: &str,
    ) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        if tx.execute(
            "DELETE FROM prompt_preset_modules WHERE id = ?1 AND preset_id = ?2",
            params![module_id, preset_id],
        )? == 0
        {
            return Err(CoreError::invalid_input("Prompt module does not exist."));
        }
        tx.execute(
            "DELETE FROM prompt_preset_layout WHERE preset_id = ?1 AND entry_kind = 'module' AND entry_id = ?2",
            params![preset_id, module_id],
        )?;
        renumber_prompt_preset_modules(&tx, preset_id)?;
        renumber_prompt_preset_layout(&tx, preset_id)?;
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn reorder_prompt_preset_layout(
        &self,
        preset_id: &str,
        ordered_entries: &[(LayoutEntryKind, String)],
    ) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let current_entries: Vec<(LayoutEntryKind, String)> = {
            let mut stmt = tx.prepare(
                "SELECT entry_kind, entry_id FROM prompt_preset_layout WHERE preset_id = ?1 ORDER BY position ASC",
            )?;
            let rows = stmt.query_map([preset_id], |row| {
                let kind_str = row.get::<_, String>(0)?;
                let kind = if kind_str == "module" {
                    LayoutEntryKind::Module
                } else {
                    LayoutEntryKind::Anchor
                };
                Ok((kind, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let requested: HashSet<(LayoutEntryKind, String)> =
            ordered_entries.iter().cloned().collect();
        let current: HashSet<(LayoutEntryKind, String)> = current_entries.into_iter().collect();
        if ordered_entries.len() != current.len()
            || requested.len() != ordered_entries.len()
            || requested != current
        {
            return Err(CoreError::invalid_input(
                "Layout reorder must contain every layout entry exactly once.",
            ));
        }

        for (pos, (kind, entry_id)) in ordered_entries.iter().enumerate() {
            let kind_str = match kind {
                LayoutEntryKind::Anchor => "anchor",
                LayoutEntryKind::Module => "module",
            };
            tx.execute(
                "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
                params![
                    preset_id,
                    kind_str,
                    -(i64::try_from(pos).unwrap_or(i64::MAX)) - 1,
                    entry_id
                ],
            )?;
        }
        for (pos, (kind, entry_id)) in ordered_entries.iter().enumerate() {
            let kind_str = match kind {
                LayoutEntryKind::Anchor => "anchor",
                LayoutEntryKind::Module => "module",
            };
            tx.execute(
                "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
                params![preset_id, kind_str, pos as i64, entry_id],
            )?;
        }

        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn toggle_layout_entry(
        &self,
        preset_id: &str,
        entry_kind: LayoutEntryKind,
        entry_id: &str,
        enabled: bool,
    ) -> Result<(), CoreError> {
        // `system` and `chat_history` anchors are engine-mandatory: the
        // assembler always emits a system block and always carries the
        // conversation history, so a disabled switch would silently lie to
        // the user. Re-enabling stays allowed to heal legacy rows.
        if !enabled
            && entry_kind == LayoutEntryKind::Anchor
            && matches!(entry_id, "system" | "chat_history")
        {
            return Err(CoreError::invalid_input(
                "The 'system' and 'chat_history' anchors are required and cannot be disabled.",
            ));
        }
        let kind_str = match entry_kind {
            LayoutEntryKind::Anchor => "anchor",
            LayoutEntryKind::Module => "module",
        };
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let changed = tx.execute(
            "UPDATE prompt_preset_layout SET enabled = ?4 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?3",
            params![preset_id, kind_str, entry_id, i64::from(enabled)],
        )?;
        if changed == 0 {
            return Err(CoreError::invalid_input("Layout entry does not exist."));
        }
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn reorder_custom_prompts_in_preset(
        &self,
        preset_id: &str,
        ordered_ids: &[String],
    ) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let current_ids = {
            let mut stmt = tx.prepare(
                "SELECT id FROM prompt_preset_modules WHERE preset_id = ?1 ORDER BY position ASC, id ASC",
            )?;
            stmt.query_map([preset_id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        let requested = ordered_ids.iter().collect::<HashSet<_>>();
        let current = current_ids.iter().collect::<HashSet<_>>();
        if ordered_ids.len() != current_ids.len()
            || requested.len() != ordered_ids.len()
            || requested != current
        {
            return Err(CoreError::invalid_input(
                "Prompt reorder must contain every module exactly once.",
            ));
        }
        for (position, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE prompt_preset_modules SET position = ?2 WHERE id = ?1",
                params![id, -(i64::try_from(position).unwrap_or(i64::MAX)) - 1],
            )?;
        }
        for (position, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE prompt_preset_modules SET position = ?2 WHERE id = ?1",
                params![
                    id,
                    i64::try_from(position).map_err(|error| {
                        CoreError::invalid_input(format!("too many prompt modules: {error}"))
                    })?
                ],
            )?;
        }
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(())
    }
}

pub(super) fn validate_prompt_module_name(name: &str) -> Result<&str, CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid_input(
            "Prompt module name cannot be empty.",
        ));
    }
    Ok(name)
}

pub(super) fn validate_entity_name(name: &str, entity_type: &str) -> Result<String, CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid_input(format!(
            "{entity_type} name cannot be empty."
        )));
    }
    if name.chars().count() > 100 {
        return Err(CoreError::invalid_input(format!(
            "{entity_type} name cannot exceed 100 characters."
        )));
    }
    Ok(name.to_owned())
}

pub(super) fn renumber_prompt_preset_modules(
    transaction: &Transaction<'_>,
    preset_id: &str,
) -> Result<(), CoreError> {
    let ids = {
        let mut statement = transaction.prepare(
            "SELECT id FROM prompt_preset_modules WHERE preset_id = ?1 ORDER BY position ASC, id ASC",
        )?;
        statement
            .query_map([preset_id], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?
    };
    for (position, id) in ids.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_preset_modules SET position = ?2 WHERE id = ?1",
            params![id, -(i64::try_from(position).unwrap_or(i64::MAX)) - 1],
        )?;
    }
    for (position, id) in ids.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_preset_modules SET position = ?2 WHERE id = ?1",
            params![
                id,
                i64::try_from(position).map_err(|error| {
                    CoreError::storage(format!("invalid prompt module position: {error}"))
                })?
            ],
        )?;
    }
    Ok(())
}

pub(super) fn renumber_prompt_preset_layout(
    transaction: &Transaction<'_>,
    preset_id: &str,
) -> Result<(), CoreError> {
    let mut stmt = transaction.prepare(
        "SELECT entry_kind, entry_id FROM prompt_preset_layout WHERE preset_id = ?1 ORDER BY position ASC",
    )?;
    let entries = stmt
        .query_map([preset_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    for (pos, (kind, entry_id)) in entries.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
            params![
                preset_id,
                kind,
                -(i64::try_from(pos).unwrap_or(i64::MAX)) - 1,
                entry_id
            ],
        )?;
    }
    for (pos, (kind, entry_id)) in entries.iter().enumerate() {
        transaction.execute(
            "UPDATE prompt_preset_layout SET position = ?3 WHERE preset_id = ?1 AND entry_kind = ?2 AND entry_id = ?4",
            params![preset_id, kind, pos as i64, entry_id],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod regression_prompt_toggle {
    use super::*;
    #[test]
    fn regression_disabled_in_chat_layout_is_not_injected() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(dir.path()).unwrap();
        let preset = storage
            .create_prompt_preset("Test", "sys", "", &[])
            .unwrap();
        let module = storage
            .add_custom_prompt_to_preset_v2(
                &preset.id,
                "Hidden",
                "mustnotappear",
                PromptModuleRole::System,
                PromptModulePlacement::InChat,
                0,
                vec![],
            )
            .unwrap();
        storage
            .toggle_layout_entry(&preset.id, LayoutEntryKind::Module, &module.id, false)
            .unwrap();
        let conv = storage
            .create_conversation_with_profile("test", None, None, Some(&preset.id), false)
            .unwrap();
        let config = storage.resolve_prompt_configuration(&conv.id).unwrap();
        let assembly = crate::prompt::PromptAssembler::assemble(
            &config,
            crate::context_projection::ProjectedConversation { messages: vec![] },
            "hello",
            None,
            None,
        )
        .unwrap();
        assert!(
            !assembly
                .inspection
                .iter()
                .any(|entry| entry.content.contains("mustnotappear")),
            "disabled in-chat module still enters provider prompt"
        );
    }
}
