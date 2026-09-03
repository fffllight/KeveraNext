use std::collections::HashSet;

use rusqlite::{OptionalExtension, Transaction, params};
use uuid::Uuid;

use super::{Storage, now_ms};
use crate::{
    error::CoreError,
    prompt::{
        Character, CharacterPrompt, CustomPromptModule, ExampleDialogueTurn, Persona,
        PersonaPrompt, PromptConfiguration, PromptPreset, PromptPresetSummary,
    },
};

impl Storage {
    pub fn resolve_prompt_configuration(
        &self,
        conversation_id: &str,
    ) -> Result<PromptConfiguration, CoreError> {
        let connection = self.lock()?;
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

        let character = if let Some(char_id) = character_id {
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

        let mut statement = connection.prepare(
            "SELECT id, name, content, enabled, position
             FROM prompt_preset_modules
             WHERE preset_id = ?1
             ORDER BY position ASC, id ASC",
        )?;
        let rows = statement.query_map([&active_preset_id], |row| {
            let order = row.get::<_, i64>(4)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? != 0,
                order,
            ))
        })?;
        let custom_modules = rows
            .map(|row| {
                let (id, name, content, enabled, order) = row?;
                let order = u32::try_from(order).map_err(|error| {
                    CoreError::storage(format!("invalid prompt module position: {error}"))
                })?;
                Ok(CustomPromptModule {
                    id,
                    name,
                    content,
                    enabled,
                    order,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;

        Ok(PromptConfiguration {
            system_prompt,
            character,
            persona,
            scenario,
            example_dialogue,
            custom_modules,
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
        let name = validate_entity_name(name, "Character")?;
        let id = Uuid::new_v4().to_string();
        let now = now_ms()?;
        let greetings_json =
            serde_json::to_string(&alternate_greetings).unwrap_or_else(|_| "[]".to_string());
        self.lock()?.execute(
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
        let existing = self
            .get_character(id)?
            .ok_or_else(|| CoreError::not_found("Character not found."))?;
        let copy_name = format!("{} Copy", existing.name);
        let new_char = self.create_character_full(
            &copy_name,
            &existing.definition,
            existing.first_message,
            existing.alternate_greetings,
            existing.card_image_asset_id,
        )?;
        if let Some(raw) = self.get_character_card_raw(id)? {
            self.set_character_card_raw(&new_char.id, raw)?;
        }
        Ok(new_char)
    }

    pub fn delete_character(&self, id: &str) -> Result<(), CoreError> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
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
        tx.commit()?;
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
        let now = now_ms()?;
        let raw_json = String::from_utf8(raw_bytes.to_vec())
            .unwrap_or_else(|_| String::from_utf8_lossy(raw_bytes).into_owned());
        self.lock()?.execute(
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
        let count = self.lock()?.execute(
            "UPDATE characters SET card_image_asset_id = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![id, asset_id, now],
        )?;
        if count == 0 {
            return Err(CoreError::not_found("Character not found."));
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
        self.lock()?.execute(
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
        Ok(PromptPreset {
            id,
            name,
            system_prompt: system_prompt.to_owned(),
            scenario: scenario.to_owned(),
            example_dialogue: example_dialogue.to_vec(),
            custom_modules: Vec::new(),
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

        let mut statement = connection.prepare(
            "SELECT id, name, content, enabled, position
             FROM prompt_preset_modules
             WHERE preset_id = ?1
             ORDER BY position ASC, id ASC",
        )?;
        let mod_rows = statement.query_map([&id], |r| {
            let order = r.get::<_, i64>(4)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? != 0,
                order,
            ))
        })?;
        let custom_modules = mod_rows
            .map(|r| {
                let (mod_id, mod_name, content, enabled, order) = r?;
                let order = u32::try_from(order).map_err(|error| {
                    CoreError::storage(format!("invalid prompt module position: {error}"))
                })?;
                Ok(CustomPromptModule {
                    id: mod_id,
                    name: mod_name,
                    content,
                    enabled,
                    order,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;

        Ok(Some(PromptPreset {
            id,
            name,
            system_prompt,
            scenario,
            example_dialogue,
            custom_modules,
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

        let mut new_modules = Vec::with_capacity(existing.custom_modules.len());
        for module in existing.custom_modules {
            let new_mod_id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO prompt_preset_modules(id, preset_id, name, content, enabled, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    new_mod_id,
                    new_id,
                    module.name,
                    module.content,
                    i64::from(module.enabled),
                    i64::from(module.order)
                ],
            )?;
            new_modules.push(CustomPromptModule {
                id: new_mod_id,
                name: module.name,
                content: module.content,
                enabled: module.enabled,
                order: module.order,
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
        let name = validate_prompt_module_name(name)?;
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
        tx.execute(
            "INSERT INTO prompt_preset_modules(id, preset_id, name, content, enabled, position)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)",
            params![id, preset_id, name, content, position],
        )?;
        let now = now_ms()?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms = ?2 WHERE id = ?1",
            params![preset_id, now],
        )?;
        tx.commit()?;
        Ok(CustomPromptModule {
            id,
            name: name.to_owned(),
            content: content.to_owned(),
            enabled: true,
            order: u32::try_from(position).map_err(|error| {
                CoreError::storage(format!("invalid prompt module position: {error}"))
            })?,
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
        renumber_prompt_preset_modules(&tx, preset_id)?;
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
