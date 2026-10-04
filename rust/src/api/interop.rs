use super::{
    core::KeveraCore,
    prompt_presets::{PromptModulePlacementView, PromptModuleRoleView, PromptPresetView},
};
use crate::{
    error::CoreError,
    preset,
    prompt::{PromptModulePlacement, PromptModuleRole},
};
use rusqlite::params;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct InteropWarningView {
    pub code: String,
    pub context: String,
}
#[derive(Clone, Debug)]
pub struct ImportPreviewView {
    pub name: String,
    pub content_count: u32,
    pub ordered_count: u32,
    pub enabled_count: u32,
    pub warnings: Vec<InteropWarningView>,
    pub can_import: bool,
    pub sampling_parameters: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptInteropView {
    pub identifier: String,
    pub marker: bool,
    pub extension: bool,
    pub injection_order: i64,
    pub generation_triggers: Vec<String>,
    pub forbid_overrides: bool,
}
#[derive(Clone, Debug)]
pub struct PromptModuleEditInput {
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub role: PromptModuleRoleView,
    pub placement: PromptModulePlacementView,
    pub injection_depth: u32,
    pub keyword_triggers: Vec<String>,
    pub injection_order: i64,
    pub generation_triggers: Vec<String>,
    pub forbid_overrides: bool,
}

impl From<preset::CompatibilityWarning> for InteropWarningView {
    fn from(v: preset::CompatibilityWarning) -> Self {
        Self {
            code: v.code,
            context: v.context,
        }
    }
}
impl From<preset::ModuleInterop> for PromptInteropView {
    fn from(v: preset::ModuleInterop) -> Self {
        Self {
            identifier: v.identifier,
            marker: v.marker,
            extension: v.extension,
            injection_order: v.injection_order,
            generation_triggers: v.generation_triggers,
            forbid_overrides: v.forbid_overrides,
        }
    }
}

impl KeveraCore {
    pub fn preview_prompt_preset_import(
        &self,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<ImportPreviewView, CoreError> {
        let parsed = preset::parse(&bytes, &file_name)?;
        let parameters = match preset::sampling(&parsed.raw) {
            Ok(serde_json::Value::Object(obj)) => obj
                .into_iter()
                .map(|(key, value)| format!("{key}: {value}"))
                .collect(),
            _ => Vec::new(),
        };
        Ok(ImportPreviewView {
            name: parsed.name,
            content_count: parsed.modules.len() as u32,
            ordered_count: parsed.order.len() as u32,
            enabled_count: parsed.order.iter().filter(|(_, e)| *e).count() as u32,
            warnings: parsed.warnings.into_iter().map(Into::into).collect(),
            can_import: parsed.can_import,
            sampling_parameters: parameters,
        })
    }
    pub fn import_prompt_preset(
        &self,
        bytes: Vec<u8>,
        file_name: String,
        apply_sampling: bool,
    ) -> Result<PromptPresetView, CoreError> {
        let parsed = preset::parse(&bytes, &file_name)?;
        let id = self
            .inner
            .storage
            .import_st_preset(parsed, apply_sampling)?;
        self.get_prompt_preset(id)?
            .ok_or_else(|| CoreError::storage("Imported preset is missing."))
    }
    pub fn preview_prompt_preset_export(
        &self,
        id: String,
    ) -> Result<Vec<InteropWarningView>, CoreError> {
        let (_, warnings) = self.inner.storage.export_st_preset(&id)?;
        Ok(warnings.into_iter().map(Into::into).collect())
    }
    pub fn export_prompt_preset(&self, id: String, dest_path: String) -> Result<(), CoreError> {
        let (value, _) = self.inner.storage.export_st_preset(&id)?;
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|_| CoreError::internal("Could not serialize preset."))?;
        std::fs::write(Path::new(&dest_path), bytes).map_err(|e| CoreError::storage(e.to_string()))
    }
    pub fn update_prompt_module_interop(
        &self,
        preset_id: String,
        module_id: String,
        input: PromptModuleEditInput,
    ) -> Result<PromptPresetView, CoreError> {
        crate::prompt::validate_injection_depth(input.injection_depth)?;
        if input.name.trim().is_empty() {
            return Err(CoreError::invalid_input(
                "Invalid prompt module name or order.",
            ));
        }
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let json: Option<String> = tx.query_row(
            "SELECT interop_json FROM prompt_preset_modules WHERE preset_id=?1 AND id=?2",
            params![preset_id, module_id],
            |r| r.get(0),
        )?;
        let mut meta: Option<preset::ModuleInterop> = json
            .map(|s| {
                serde_json::from_str(&s).map_err(|_| CoreError::storage("Invalid module metadata."))
            })
            .transpose()?;
        if let Some(meta) = meta.as_mut() {
            meta.injection_order = input.injection_order;
            meta.generation_triggers = input.generation_triggers;
            meta.forbid_overrides = input.forbid_overrides;
        }
        let role = match input.role {
            PromptModuleRoleView::System => PromptModuleRole::System,
            PromptModuleRoleView::User => PromptModuleRole::User,
            PromptModuleRoleView::Assistant => PromptModuleRole::Assistant,
        };
        let placement = match input.placement {
            PromptModulePlacementView::Relative => PromptModulePlacement::Relative,
            PromptModulePlacementView::InChat => PromptModulePlacement::InChat,
        };
        let metadata = meta
            .map(|m| serde_json::to_string(&m))
            .transpose()
            .map_err(|e| CoreError::storage(e.to_string()))?;
        let keywords = serde_json::to_string(&input.keyword_triggers)
            .map_err(|e| CoreError::storage(e.to_string()))?;
        tx.execute("UPDATE prompt_preset_modules SET name=?3,content=?4,enabled=?5,role=?6,placement=?7,injection_depth=?8,triggers_json=?9,interop_json=?10 WHERE preset_id=?1 AND id=?2",params![preset_id,module_id,input.name,input.content,input.enabled,match role {PromptModuleRole::System=>"system",PromptModuleRole::User=>"user",PromptModuleRole::Assistant=>"assistant"},i64::from(placement==PromptModulePlacement::InChat),input.injection_depth,keywords,metadata])?;
        tx.execute(
            "UPDATE prompt_presets SET updated_at_ms=?2 WHERE id=?1",
            params![preset_id, crate::storage::now_ms()?],
        )?;
        tx.commit()?;
        drop(conn);
        self.get_prompt_preset(preset_id)?
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }
    pub fn attach_prompt_module(
        &self,
        preset_id: String,
        module_id: String,
    ) -> Result<PromptPresetView, CoreError> {
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_preset_modules WHERE preset_id=?1 AND id=?2)",
            params![preset_id, module_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(CoreError::not_found("Prompt module not found."));
        }
        tx.execute("INSERT INTO prompt_preset_layout(preset_id,entry_kind,entry_id,position,enabled) SELECT ?1,'module',?2,COALESCE(MAX(position),-1)+1,0 FROM prompt_preset_layout WHERE preset_id=?1",params![preset_id,module_id])?;
        tx.execute(
            "UPDATE prompt_preset_modules SET enabled=1 WHERE id=?1",
            [&module_id],
        )?;
        tx.commit()?;
        drop(conn);
        self.get_prompt_preset(preset_id)?
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }
    pub fn preview_character_card_import(
        &self,
        bytes: Vec<u8>,
    ) -> Result<ImportPreviewView, CoreError> {
        if bytes.len() > crate::card::import::MAX_CARD_PAYLOAD_BYTES {
            return Err(CoreError::invalid_input("Card payload too large."));
        }
        let data = if bytes.starts_with(&crate::card::png_text::PNG_SIGNATURE) {
            crate::card::png_text::read_card_chunk(&bytes)?.1
        } else {
            bytes
        };
        let card = crate::card::parse::parse_card(&data)?;
        let mut warnings = Vec::new();
        let fields = crate::card::parse::card_fields(&card.raw);
        if fields.get("character_book").is_some() {
            preset::warning(&mut warnings, "card_worldbook_inert", "character_book");
        }
        if fields
            .get("extensions")
            .and_then(|v| v.as_object())
            .is_some_and(|v| !v.is_empty())
        {
            preset::warning(&mut warnings, "interop_extensions_inert", "extensions");
        }
        for key in [
            "description",
            "personality",
            "scenario",
            "mes_example",
            "first_mes",
            "system_prompt",
            "post_history_instructions",
        ] {
            preset::macro_warnings(&preset::string(fields, key), &mut warnings);
        }
        for greeting in &card.alternate_greetings {
            preset::macro_warnings(greeting, &mut warnings);
        }
        for key in ["assets", "group_only_greetings", "nickname"] {
            if fields.get(key).is_some_and(|v| {
                !v.is_null() && v != &serde_json::json!([]) && v != &serde_json::json!("")
            }) {
                preset::warning(&mut warnings, "card_field_preserved", key);
            }
        }
        let count = [&card.description, &card.personality, &card.scenario]
            .iter()
            .filter(|s| !s.is_empty())
            .count()
            + card.alternate_greetings.len()
            + usize::from(card.first_message.is_some())
            + card.example_blocks.len();
        Ok(ImportPreviewView {
            name: card.name,
            content_count: count as u32,
            ordered_count: 0,
            enabled_count: 0,
            warnings: warnings.into_iter().map(Into::into).collect(),
            can_import: true,
            sampling_parameters: vec![],
        })
    }
}

#[derive(Clone, Debug)]
pub struct CharacterCardEditInput {
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub example_dialogue: String,
    pub system_prompt: String,
    pub post_history_instructions: String,
    pub first_message: String,
    pub alternate_greetings: Vec<String>,
}
impl KeveraCore {
    pub fn get_character_card_fields(
        &self,
        id: String,
    ) -> Result<CharacterCardEditInput, CoreError> {
        let c = self
            .inner
            .storage
            .get_character(&id)?
            .ok_or_else(|| CoreError::not_found("Character not found."))?;
        let raw = self
            .inner
            .storage
            .get_character_card_raw(&id)?
            .map(|b| {
                serde_json::from_slice(&b)
                    .map_err(|_| CoreError::storage("Invalid stored character card."))
            })
            .transpose()?;
        let value = raw
            .as_ref()
            .map(|r| crate::card::merge::merge_card(r, &c))
            .unwrap_or_else(|| crate::card::merge::synthesize_card(&c));
        let fields = &value["data"];
        Ok(CharacterCardEditInput {
            name: c.name,
            description: preset::string(fields, "description"),
            personality: preset::string(fields, "personality"),
            scenario: preset::string(fields, "scenario"),
            example_dialogue: preset::string(fields, "mes_example"),
            system_prompt: preset::string(fields, "system_prompt"),
            post_history_instructions: preset::string(fields, "post_history_instructions"),
            first_message: c.first_message.unwrap_or_default(),
            alternate_greetings: c.alternate_greetings,
        })
    }
    pub fn update_character_card_fields(
        &self,
        id: String,
        input: CharacterCardEditInput,
    ) -> Result<(), CoreError> {
        if input.name.trim().is_empty() {
            return Err(CoreError::invalid_input("Character name is required."));
        }
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        use rusqlite::OptionalExtension;
        let raw: Option<String> = tx
            .query_row(
                "SELECT raw_json FROM character_card_raw WHERE character_id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        let mut raw: serde_json::Value = raw
            .map(|r| {
                serde_json::from_str(&r)
                    .map_err(|_| CoreError::storage("Invalid stored character card."))
            })
            .transpose()?
            .unwrap_or_else(
                || serde_json::json!({"spec":"chara_card_v3","spec_version":"3.0","data":{}}),
            );
        // Promote every legacy field, including unknown extensions, before editing.
        if raw.get("spec").is_none() || raw.get("data").and_then(|v| v.as_object()).is_none() {
            let fields = raw.clone();
            raw = serde_json::json!({"spec":"chara_card_v3","spec_version":"3.0","data":fields});
        }
        for (key, value) in [
            ("name", &input.name),
            ("description", &input.description),
            ("personality", &input.personality),
            ("scenario", &input.scenario),
            ("mes_example", &input.example_dialogue),
            ("system_prompt", &input.system_prompt),
            (
                "post_history_instructions",
                &input.post_history_instructions,
            ),
            ("first_mes", &input.first_message),
        ] {
            raw["data"][key] = serde_json::json!(value);
        }
        raw["data"]["alternate_greetings"] = serde_json::json!(input.alternate_greetings);
        let definition = crate::card::import::assemble_definition(
            &input.description,
            &input.personality,
            &input.scenario,
        );
        let changed=tx.execute("UPDATE characters SET name=?2,definition=?3,first_message=?4,alternate_greetings_json=?5,updated_at_ms=?6 WHERE id=?1",params![id,input.name,definition,if input.first_message.is_empty(){None}else{Some(input.first_message)},serde_json::to_string(&input.alternate_greetings).map_err(|e|CoreError::internal(e.to_string()))?,crate::storage::now_ms()?])?;
        if changed == 0 {
            return Err(CoreError::not_found("Character not found."));
        }
        tx.execute("INSERT INTO character_card_raw(character_id,raw_json,imported_at_ms,format) VALUES (?1,?2,?3,'json') ON CONFLICT(character_id) DO UPDATE SET raw_json=excluded.raw_json",params![id,raw.to_string(),crate::storage::now_ms()?])?;
        tx.commit()?;
        Ok(())
    }
}

impl KeveraCore {
    pub fn preset_sampling_enabled(&self, id: String) -> Result<bool, CoreError> {
        Ok(preset::storage::runtime(&*self.inner.storage.lock()?, &id)?
            .is_some_and(|r| r.apply_sampling))
    }
    pub fn set_preset_sampling_enabled(&self, id: String, enabled: bool) -> Result<(), CoreError> {
        let conn = self.inner.storage.lock()?;
        let runtime = preset::storage::runtime(&conn, &id)?.ok_or_else(|| {
            CoreError::invalid_input("Preset has no imported sampling parameters.")
        })?;
        if enabled {
            preset::sampling(&runtime.settings)?;
        }
        conn.execute(
            "UPDATE prompt_preset_raw SET apply_sampling=?2 WHERE preset_id=?1",
            params![id, enabled],
        )?;
        Ok(())
    }
}

impl KeveraCore {
    /// Starts a new character chat with an explicitly selected greeting; no existing chat is modified.
    pub fn create_character_chat(
        &self,
        character_id: String,
        greeting_index: Option<u32>,
    ) -> Result<super::conversations::ConversationView, CoreError> {
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let (name,definition,first,alternates,raw):(String,String,Option<String>,String,Option<String>)=tx.query_row("SELECT c.name,c.definition,c.first_message,c.alternate_greetings_json,r.raw_json FROM characters c LEFT JOIN character_card_raw r ON r.character_id=c.id WHERE c.id=?1",[&character_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
        let alternatives: Vec<String> = serde_json::from_str(&alternates)
            .map_err(|_| CoreError::storage("Invalid stored greetings."))?;
        let greetings = first.into_iter().chain(alternatives).collect::<Vec<_>>();
        let greeting = greeting_index
            .map(|index| {
                greetings
                    .get(index as usize)
                    .ok_or_else(|| CoreError::invalid_input("Greeting index is out of range."))
            })
            .transpose()?;
        let conv = crate::storage::conversation::create_conversation_with_profile_in(
            &tx,
            &name,
            Some(&character_id),
            None,
            None,
            true,
        )?;
        if let Some(greeting) = greeting {
            let card = if let Some(raw) = raw {
                let raw: serde_json::Value = serde_json::from_str(&raw)
                    .map_err(|_| CoreError::storage("Invalid stored character card."))?;
                let domain = crate::prompt::Character {
                    id: character_id,
                    name: name.clone(),
                    definition: definition.clone(),
                    first_message: None,
                    alternate_greetings: vec![],
                    card_image_asset_id: None,
                    created_at_ms: 0,
                    updated_at_ms: 0,
                };
                preset::CardPromptFields::from_data(
                    &crate::card::merge::merge_card(&raw, &domain)["data"],
                )
            } else {
                preset::CardPromptFields {
                    description: definition.clone(),
                    ..Default::default()
                }
            };
            let configuration = crate::prompt::PromptConfiguration {
                character: Some(crate::prompt::CharacterPrompt { name, definition }),
                ..Default::default()
            };
            let text = crate::prompt::interop_runtime::expand(greeting, &configuration, &card, "")?;
            if !text.is_empty() {
                crate::storage::conversation::insert_outreach_message_in(
                    &tx,
                    &conv.id,
                    &text,
                    crate::storage::now_ms()?,
                )?;
            }
        }
        tx.commit()?;
        Ok(conv.into())
    }
}
