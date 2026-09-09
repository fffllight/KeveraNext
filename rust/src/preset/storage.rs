use super::{CompatibilityWarning, GLOBAL_ORDER_ID, ParsedPreset, PresetRuntime, warning};
use crate::{
    error::CoreError,
    prompt::{LayoutEntryKind, PromptModulePlacement, PromptModuleRole, PromptPreset},
    storage::{Storage, now_ms},
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub(crate) fn runtime(
    connection: &rusqlite::Connection,
    id: &str,
) -> Result<Option<PresetRuntime>, CoreError> {
    let row: Option<(String, bool)> = connection
        .query_row(
            "SELECT raw_json,apply_sampling FROM prompt_preset_raw WHERE preset_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    row.map(|(raw, apply_sampling)| {
        let settings = serde_json::from_str(&raw)
            .map_err(|_| CoreError::storage("Invalid stored preset JSON."))?;
        if apply_sampling {
            super::sampling(&settings)
                .map_err(|_| CoreError::storage("Invalid stored preset sampling."))?;
        }
        Ok(PresetRuntime {
            settings,
            apply_sampling,
        })
    })
    .transpose()
}

impl Storage {
    pub(crate) fn import_st_preset(
        &self,
        parsed: ParsedPreset,
        apply_sampling: bool,
    ) -> Result<String, CoreError> {
        if !parsed.can_import {
            return Err(CoreError::invalid_input(
                "SillyTavern global prompt order could not be resolved.",
            ));
        }
        if apply_sampling {
            super::sampling(&parsed.raw)?;
        }
        let id = Uuid::new_v4().to_string();
        let now = now_ms()?;
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut name = parsed.name.clone();
        let mut suffix = 2;
        while tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM prompt_presets WHERE name=?1)",
            [&name],
            |r| r.get::<_, bool>(0),
        )? {
            name = format!("{}_{suffix}", parsed.name);
            suffix += 1;
        }
        tx.execute("INSERT INTO prompt_presets(id,name,system_prompt,scenario,example_dialogue_json,is_default,created_at_ms,updated_at_ms) VALUES (?1,?2,'','','[]',0,?3,?3)",params![id,name,now])?;
        let mut raw = parsed.raw;
        super::scrub_private(&mut raw);
        tx.execute(
            "INSERT INTO prompt_preset_raw(preset_id,raw_json,apply_sampling) VALUES (?1,?2,?3)",
            params![id, raw.to_string(), apply_sampling],
        )?;
        let mut identities = HashMap::new();
        for module in parsed.modules {
            let new_id = Uuid::new_v4().to_string();
            identities.insert(module.id.clone(), new_id.clone());
            let role = match module.role {
                PromptModuleRole::System => "system",
                PromptModuleRole::User => "user",
                PromptModuleRole::Assistant => "assistant",
            };
            let interop = serde_json::to_string(&module.interop)
                .map_err(|e| CoreError::internal(e.to_string()))?;
            tx.execute("INSERT INTO prompt_preset_modules(id,preset_id,name,content,enabled,position,role,placement,injection_depth,triggers_json,interop_json) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'[]',?10)", params![new_id,id,module.name,module.content,module.enabled,module.order,role,i64::from(module.placement==PromptModulePlacement::InChat),module.injection_depth,interop])?;
        }
        for (position, (external_id, enabled)) in parsed.order.iter().enumerate() {
            tx.execute("INSERT INTO prompt_preset_layout(preset_id,entry_kind,entry_id,position,enabled) VALUES (?1,'module',?2,?3,?4)",params![id,identities[external_id],position as i64,enabled])?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub(crate) fn export_st_preset(
        &self,
        id: &str,
    ) -> Result<(Value, Vec<CompatibilityWarning>), CoreError> {
        let preset = self
            .get_prompt_preset(id)?
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))?;
        let runtime = runtime(&*self.lock()?, id)?;
        let (mut output, warnings) = merge(&preset, runtime.as_ref().map(|r| &r.settings))?;
        self.export_tavern_settings(&format!("preset:{id}"), &mut output)?;
        Ok((output, warnings))
    }
}

pub(crate) fn merge(
    preset: &PromptPreset,
    raw: Option<&Value>,
) -> Result<(Value, Vec<CompatibilityWarning>), CoreError> {
    let mut out = raw.cloned().unwrap_or_else(|| json!({}));
    let mut warnings = Vec::new();
    let originals: HashMap<&str, &Value> = raw
        .and_then(|v| v["prompts"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v["identifier"].as_str().map(|id| (id, v)))
        .collect();
    let mut prompts = Vec::new();
    let mut identity = HashMap::new();
    let mut layout = preset.layout.iter().collect::<Vec<_>>();
    layout.sort_by_key(|e| e.position);
    let native_order: HashMap<&str, i64> = layout
        .iter()
        .filter(|e| e.entry_kind == LayoutEntryKind::Module)
        .enumerate()
        .map(|(rank, e)| (e.entry_id.as_str(), rank as i64))
        .collect();
    for m in &preset.custom_modules {
        let external = m
            .interop
            .as_ref()
            .map(|i| i.identifier.clone())
            .unwrap_or_else(|| m.id.clone());
        identity.insert(m.id.clone(), external.clone());
        let mut p = originals
            .get(external.as_str())
            .map(|v| (*v).clone())
            .unwrap_or_else(|| json!({}));
        p["identifier"] = json!(external);
        p["name"] = json!(m.name);
        p["content"] = json!(m.content);
        p["role"] = json!(match m.role {
            PromptModuleRole::System => "system",
            PromptModuleRole::User => "user",
            PromptModuleRole::Assistant => "assistant",
        });
        p["injection_position"] = json!(u8::from(m.placement == PromptModulePlacement::InChat));
        p["injection_depth"] = json!(m.injection_depth);
        p["injection_order"] = json!(m.interop.as_ref().map_or_else(
            || {
                native_order
                    .get(m.id.as_str())
                    .copied()
                    .unwrap_or(i64::from(m.order))
            },
            |i| i.injection_order
        ));
        p["injection_trigger"] = json!(
            m.interop
                .as_ref()
                .map(|i| i.generation_triggers.clone())
                .unwrap_or_default()
        );
        p["forbid_overrides"] = json!(m.interop.as_ref().is_some_and(|i| i.forbid_overrides));
        p["marker"] = json!(m.interop.as_ref().is_some_and(|i| i.marker));
        p["extension"] = json!(m.interop.as_ref().is_some_and(|i| i.extension));
        if !m.triggers.is_empty() {
            warning(
                &mut warnings,
                "preset_keyword_trigger_unrepresentable",
                &m.name,
            );
        }
        super::macro_warnings(&m.content, &mut warnings);
        prompts.push(p);
    }
    let selected_raw = raw
        .and_then(|v| v["prompt_order"].as_array())
        .and_then(|a| {
            a.iter()
                .find(|o| o["character_id"].as_i64() == Some(GLOBAL_ORDER_ID))
        });
    let old_entries: HashMap<&str, &Value> = selected_raw
        .and_then(|v| v["order"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v["identifier"].as_str().map(|id| (id, v)))
        .collect();
    let mut order = Vec::new();
    for e in layout {
        if e.entry_kind == LayoutEntryKind::Module {
            if let Some(m) = preset.custom_modules.iter().find(|m| m.id == e.entry_id) {
                let id = &identity[&m.id];
                let mut entry = old_entries
                    .get(id.as_str())
                    .map(|v| (*v).clone())
                    .unwrap_or_else(|| json!({}));
                entry["identifier"] = json!(id);
                entry["enabled"] = json!(e.enabled && m.enabled);
                order.push(entry);
            }
        } else {
            let (id, marker, content) = match e.entry_id.as_str() {
                "system" => ("main", false, preset.system_prompt.clone()),
                "character" => ("charDescription", true, String::new()),
                "persona" => ("personaDescription", true, String::new()),
                "scenario" => ("kevera_scenario", false, preset.scenario.clone()),
                "example_dialogue" => ("kevera_examples", false, String::new()),
                "chat_history" => ("chatHistory", true, String::new()),
                _ => {
                    warning(&mut warnings, "preset_anchor_unrepresentable", &e.entry_id);
                    continue;
                }
            };
            if id == "kevera_examples" {
                for (index, turn) in preset.example_dialogue.iter().enumerate() {
                    let id = format!("kevera_example_{index}");
                    prompts.push(json!({"identifier":id,"name":id,"role":match turn.role {crate::prompt::ExampleDialogueRole::User=>"user",crate::prompt::ExampleDialogueRole::Assistant=>"assistant"},"content":turn.content,"marker":false,"system_prompt":false,"injection_position":0}));
                    order.push(json!({"identifier":id,"enabled":e.enabled}));
                }
            } else {
                prompts.push(json!({"identifier":id,"name":id,"role":"system","content":content,"marker":marker,"system_prompt":marker || id=="main","injection_position":0,"forbid_overrides":id!="main"}));
                order.push(json!({"identifier":id,"enabled":e.enabled}));
                if id == "charDescription" {
                    warning(&mut warnings, "preset_native_character_layout", "character");
                }
            }
        }
    }
    if raw.is_none() {
        // The native card PHI uses depth 0. Keep an empty override target in ST
        // so exporting a native preset does not discard that runtime behavior.
        prompts.push(json!({"identifier":"jailbreak","name":"jailbreak","role":"system","content":"","marker":false,"system_prompt":true,"injection_position":1,"injection_depth":0,"injection_order":native_order.len(),"injection_trigger":[],"forbid_overrides":false}));
        order.push(json!({"identifier":"jailbreak","enabled":true}));
    }
    let live_ids: HashSet<String> = prompts
        .iter()
        .filter_map(|p| p["identifier"].as_str().map(str::to_owned))
        .collect();
    let mut orders = raw
        .and_then(|v| v["prompt_order"].as_array())
        .cloned()
        .unwrap_or_default();
    let mut selected = selected_raw
        .cloned()
        .unwrap_or_else(|| json!({"character_id":GLOBAL_ORDER_ID}));
    selected["order"] = json!(order);
    orders.retain(|v| v["character_id"].as_i64() != Some(GLOBAL_ORDER_ID));
    for other in &mut orders {
        if let Some(entries) = other["order"].as_array_mut() {
            entries.retain(|v| {
                v["identifier"]
                    .as_str()
                    .is_some_and(|id| live_ids.contains(id))
            });
        }
    }
    orders.push(selected);
    out["name"] = json!(preset.name);
    out["prompts"] = json!(prompts);
    out["prompt_order"] = json!(orders);
    super::scrub_private(&mut out);
    // Re-evaluate compatibility after edits, including markers and generation filters.
    let parsed = super::parse(
        &serde_json::to_vec(&out).map_err(|e| CoreError::internal(e.to_string()))?,
        &preset.name,
    )?;
    for item in parsed.warnings {
        warning(&mut warnings, &item.code, item.context);
    }
    Ok((out, warnings))
}
