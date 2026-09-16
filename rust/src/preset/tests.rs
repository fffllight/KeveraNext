use super::*;
use crate::{
    context_projection::ProjectedConversation,
    prompt::{LayoutEntryKind, PromptAssembler, PromptModulePlacement, PromptModuleRole},
    provider::{CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole},
    storage::Storage,
};

#[test]
#[ignore = "requires KEVERA_TAVERN_PRESET pointing to the user's local preset"]
fn tavern_user_preset_roundtrip_preserves_scripts_and_regexes() {
    let path = std::env::var("KEVERA_TAVERN_PRESET").expect("set the local preset path");
    let bytes = std::fs::read(path).unwrap();
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    let parsed = parse(&bytes, "user-preset.json").unwrap();
    assert!(parsed.can_import);
    let original_prompts = original["prompts"].as_array().unwrap();
    let original_order = original["prompt_order"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["character_id"] == GLOBAL_ORDER_ID)
        .unwrap()["order"]
        .as_array()
        .unwrap();
    assert_eq!(parsed.modules.len(), original_prompts.len());
    assert_eq!(parsed.order.len(), original_order.len());
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let id = storage.import_st_preset(parsed, false).unwrap();
    drop(storage);
    let storage = Storage::open(directory.path()).unwrap();
    let (exported, _) = storage.export_st_preset(&id).unwrap();
    assert!(
        exported["extensions"] == original["extensions"],
        "extension payload changed"
    );
    assert!(
        exported["prompt_order"] == original["prompt_order"],
        "prompt order changed"
    );
    let exported_prompts = exported["prompts"].as_array().unwrap();
    assert_eq!(original_prompts.len(), exported_prompts.len());
    let mut differences = Vec::new();
    for (index, (old, new)) in original_prompts.iter().zip(exported_prompts).enumerate() {
        for (key, value) in old.as_object().unwrap() {
            if &new[key] != value {
                differences.push(format!("{index}.{key}"));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "changed prompt fields: {differences:?}"
    );
    let chat = storage
        .create_conversation_with_profile("User preset script audit", None, None, Some(&id), false)
        .unwrap();
    let snapshot = storage.load_tavern_snapshot(&chat.id, "audit").unwrap();
    assert_eq!(snapshot["scripts"]["preset"]["enabled"], false);
    assert_eq!(
        snapshot["scripts"]["preset"]["trees"]
            .as_array()
            .unwrap()
            .len(),
        original["extensions"]["tavern_helper"]["scripts"]
            .as_array()
            .unwrap()
            .len()
    );
}

fn fixture() -> Value {
    // Shape and builtin identifiers verified against release@8172dcd Default.json.
    // Text and extension values are synthetic; no community prompt is vendored.
    let mut prompts = vec![
        json!({"identifier":"unused","name":"Unused","content":"unused payload","future":{"v":2}}),
        json!({"identifier":"off","name":"Disabled","content":"OFF"}),
    ];
    for (id, content, marker) in [
        ("main", "Base {{char}} / {{user}}", false),
        ("charDescription", "IGNORED", true),
        ("charPersonality", "", true),
        ("scenario", "", true),
        ("personaDescription", "", true),
        ("dialogueExamples", "", true),
        ("chatHistory", "", true),
        ("jailbreak", "Post", false),
    ] {
        prompts.push(json!({"identifier":id,"name":format!("LABEL {id}"),"role":"system","content":content,"marker":marker,"forbid_overrides":false}));
    }
    for (id, role, order, text) in [
        ("high", "system", 200, "HIGH"),
        ("low", "system", 10, "LOW"),
        ("a", "assistant", 100, "A"),
        ("u", "user", 100, "U"),
        ("s1", "system", 100, "S1"),
        ("s2", "system", 100, "S2"),
    ] {
        prompts.push(json!({"identifier":id,"name":id,"role":role,"content":text,"injection_position":1,"injection_depth":1,"injection_order":order,"injection_trigger":["normal"]}));
    }
    let mut order = vec![];
    for id in [
        "main",
        "charDescription",
        "charPersonality",
        "scenario",
        "personaDescription",
        "dialogueExamples",
        "chatHistory",
        "jailbreak",
        "high",
        "s1",
        "low",
        "u",
        "a",
        "s2",
        "off",
    ] {
        order.push(json!({"identifier":id,"enabled":id!="off","future_order":7}));
    }
    json!({"name":"Test preset","prompts":prompts,"prompt_order":[{"character_id":100000,"order":[{"identifier":"off","enabled":true}]},{"character_id":100001,"order":order,"extra":"preserved"}],"extensions":{"future":[1,2]},"custom_future":{"a":9},"temperature":0.7,"openai_max_tokens":120,"personality_format":"P={{personality}}","scenario_format":"SC={{scenario}}","new_chat_prompt":"","new_example_chat_prompt":""})
}
fn import(storage: &Storage, value: &Value) -> String {
    storage
        .import_st_preset(
            parse(&serde_json::to_vec(value).unwrap(), "file.json").unwrap(),
            false,
        )
        .unwrap()
}
fn text(assembly: &crate::prompt::PromptAssembly) -> Vec<String> {
    assembly
        .inspection
        .iter()
        .map(|e| e.content.clone())
        .collect()
}
fn history() -> ProjectedConversation {
    ProjectedConversation {
        messages: vec![CanonicalMessage {
            name: None,
            source_message_id: Some("old".into()),
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Text("OLD".into())],
        }],
    }
}

#[test]
fn interop_roundtrip_edit_preserves_unknown_and_inactive_definitions_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let raw = fixture();
    let id = import(&storage, &raw);
    let preset = storage.get_prompt_preset(&id).unwrap().unwrap();
    let m = preset
        .custom_modules
        .iter()
        .find(|m| m.interop.as_ref().unwrap().identifier == "main")
        .unwrap();
    storage
        .update_custom_prompt_in_preset_v2(
            &id,
            &m.id,
            "Renamed",
            "Edited {{char}}",
            true,
            PromptModuleRole::User,
            PromptModulePlacement::InChat,
            3,
            vec![],
        )
        .unwrap();
    storage
        .update_prompt_preset_fields(&id, "Changed", "", "", &[])
        .unwrap();
    drop(storage);
    let storage = Storage::open(dir.path()).unwrap();
    let (out, _) = storage.export_st_preset(&id).unwrap();
    assert_eq!(out["extensions"], raw["extensions"]);
    assert_eq!(out["custom_future"], raw["custom_future"]);
    let parsed = parse(&serde_json::to_vec(&out).unwrap(), "round.json").unwrap();
    assert_eq!(
        parsed.modules.len(),
        raw["prompts"].as_array().unwrap().len()
    );
    assert_eq!(parsed.name, "Changed");
    let m = parsed.modules.iter().find(|m| m.id == "main").unwrap();
    assert_eq!(m.content, "Edited {{char}}");
    assert_eq!(m.role, PromptModuleRole::User);
    assert_eq!(m.injection_depth, 3);
    assert!(parsed.order.iter().any(|(id, e)| id == "off" && !e));
    assert!(!parsed.order.iter().any(|(id, _)| id == "unused"));
    assert_eq!(out["prompt_order"][1]["extra"], "preserved");
    assert_eq!(out["prompt_order"][1]["order"][0]["future_order"], 7);
    let unused = out["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["identifier"] == "unused")
        .unwrap();
    assert_eq!(unused["future"]["v"], 2);
    let copy = storage.duplicate_prompt_preset(&id).unwrap();
    let (copy, _) = storage.export_st_preset(&copy.id).unwrap();
    assert_eq!(copy["prompts"], out["prompts"]);
    let second = storage.import_st_preset(parsed, false).unwrap();
    assert_ne!(second, id);
    assert_eq!(
        storage.get_prompt_preset(&second).unwrap().unwrap().name,
        "Changed_2"
    );
}

#[test]
fn interop_runtime_slots_overrides_depth_order_and_generation_types() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = import(&storage, &fixture());
    let card = json!({"name":"C","description":"DESC","personality":"PERSONALITY","scenario":"SCENARIO","mes_example":"<START>\n{{user}}: EX-U\n{{char}}: EX-C","system_prompt":"Override {{original}}","post_history_instructions":"END {{char}} {{original}}"});
    let c = crate::card::import::import_character_card(
        &storage,
        &serde_json::to_vec(&card).unwrap(),
        crate::card::import::CardFileFormat::Json,
    )
    .unwrap();
    let persona = storage.create_persona("P", "PERSONA").unwrap();
    let conv = storage
        .create_conversation_with_profile(
            "Chat",
            Some(&c.character_id),
            Some(&persona.id),
            Some(&id),
            false,
        )
        .unwrap();
    let mut config = storage.resolve_prompt_configuration(&conv.id).unwrap();
    let assembled = PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap();
    assert_eq!(
        text(&assembled),
        vec![
            "Override Base C / P",
            "DESC",
            "P=PERSONALITY",
            "SC=SCENARIO",
            "PERSONA",
            "EX-U",
            "EX-C",
            "OLD",
            "LOW",
            "A",
            "U",
            "S1\nS2",
            "HIGH",
            "NOW",
            "END C Post"
        ]
    );
    assert_eq!(assembled.messages[9].role, CanonicalMessageRole::Assistant);
    assert_eq!(assembled.messages[10].role, CanonicalMessageRole::User);
    assert_eq!(assembled.messages[11].role, CanonicalMessageRole::System);
    config.generation_type = "continue".into();
    let continuing = PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap();
    assert!(!text(&continuing).contains(&"LOW".into()));
    // Independent depth counts, including the draft; list order doesn't determine same-depth order.
    let high = config
        .custom_modules
        .iter_mut()
        .find(|m| m.name == "high")
        .unwrap();
    high.interop.as_mut().unwrap().generation_triggers = vec![];
    high.injection_depth = 0;
    assert!(
        text(&PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap())
            .windows(2)
            .any(|w| w == ["NOW", "HIGH"])
    );
    let main = config
        .custom_modules
        .iter_mut()
        .find(|m| m.interop.as_ref().unwrap().identifier == "main")
        .unwrap();
    main.interop.as_mut().unwrap().forbid_overrides = true;
    assert_eq!(
        text(&PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap())[0],
        "Base C / P"
    );
    // A disabled history marker must not fall through into unconditional history append.
    let history_id = config
        .custom_modules
        .iter()
        .find(|m| m.interop.as_ref().unwrap().identifier == "chatHistory")
        .unwrap()
        .id
        .clone();
    config
        .layout
        .iter_mut()
        .find(|e| e.entry_id == history_id)
        .unwrap()
        .enabled = false;
    assert!(
        !text(&PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap())
            .iter()
            .any(|s| s == "OLD" || s == "NOW")
    );
}

#[test]
fn interop_global_order_is_selected_explicitly_and_ambiguity_is_diagnosed() {
    let mut raw = fixture();
    let good = parse(&serde_json::to_vec(&raw).unwrap(), "x").unwrap();
    assert!(good.can_import);
    assert_eq!(good.order[0].0, "main");
    raw["prompt_order"][1]["character_id"] = json!(77);
    let unresolved = parse(&serde_json::to_vec(&raw).unwrap(), "x").unwrap();
    assert!(!unresolved.can_import);
    assert!(unresolved.order.is_empty());
    raw["prompt_order"] = json!([
        fixture()["prompt_order"][1].clone(),
        fixture()["prompt_order"][1].clone()
    ]);
    assert!(
        !parse(&serde_json::to_vec(&raw).unwrap(), "x")
            .unwrap()
            .can_import
    );
    raw["prompt_order"] = json!([{"character_id":100001,"order":[]}]);
    let empty = parse(&serde_json::to_vec(&raw).unwrap(), "x").unwrap();
    assert!(empty.can_import);
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = storage.import_st_preset(empty, false).unwrap();
    let conv = storage
        .create_conversation_with_profile("Empty", None, None, Some(&id), false)
        .unwrap();
    drop(storage);
    let storage = Storage::open(dir.path()).unwrap();
    assert!(
        storage
            .get_prompt_preset(&id)
            .unwrap()
            .unwrap()
            .layout
            .is_empty()
    );
    assert!(
        PromptAssembler::assemble(
            &storage.resolve_prompt_configuration(&conv.id).unwrap(),
            history(),
            "NOW",
            None,
            None
        )
        .unwrap()
        .messages
        .is_empty()
    );
}

#[test]
fn interop_import_failure_rolls_back_all_rows_and_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let conv = storage.create_conversation("existing").unwrap();
    let count = storage.list_prompt_presets().unwrap().len();
    storage.lock().unwrap().execute_batch("CREATE TRIGGER reject_module BEFORE INSERT ON prompt_preset_modules WHEN NEW.name='high' BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
    assert!(
        storage
            .import_st_preset(
                parse(&serde_json::to_vec(&fixture()).unwrap(), "x").unwrap(),
                false
            )
            .is_err()
    );
    assert_eq!(storage.list_prompt_presets().unwrap().len(), count);
    assert_eq!(
        storage
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM prompt_preset_raw", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        storage
            .get_conversation(&conv.id)
            .unwrap()
            .unwrap()
            .prompt_preset_id,
        conv.prompt_preset_id
    );
    assert!(parse(b"{", "bad").is_err());
    assert!(parse(br#"{"prompts":"bad"}"#, "bad").is_err());
    let mut raw = fixture();
    raw["prompts"][0]["injection_depth"] = json!(10000);
    assert!(parse(&serde_json::to_vec(&raw).unwrap(), "bad").is_err());
}

#[test]
fn interop_disabled_and_unassigned_can_be_enabled_without_losing_identity() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = import(&storage, &fixture());
    let preset = storage.get_prompt_preset(&id).unwrap().unwrap();
    let off = preset
        .custom_modules
        .iter()
        .find(|m| m.interop.as_ref().unwrap().identifier == "off")
        .unwrap();
    storage
        .toggle_layout_entry(&id, LayoutEntryKind::Module, &off.id, true)
        .unwrap();
    let conv = storage
        .create_conversation_with_profile("c", None, None, Some(&id), false)
        .unwrap();
    assert!(
        text(
            &PromptAssembler::assemble(
                &storage.resolve_prompt_configuration(&conv.id).unwrap(),
                history(),
                "NOW",
                None,
                None
            )
            .unwrap()
        )
        .contains(&"OFF".into())
    );
}

#[test]
fn interop_sampling_is_opt_in_and_private_connection_fields_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let mut raw = fixture();
    raw["api_key"] = json!("not-a-real-key");
    raw["custom_url"] = json!("https://invalid.example");
    let id = import(&storage, &raw);
    let conv = storage
        .create_conversation_with_profile("c", None, None, Some(&id), false)
        .unwrap();
    assert!(
        PromptAssembler::assemble(
            &storage.resolve_prompt_configuration(&conv.id).unwrap(),
            history(),
            "NOW",
            None,
            None
        )
        .unwrap()
        .sampling
        .is_none()
    );
    let id2 = storage
        .import_st_preset(
            parse(&serde_json::to_vec(&raw).unwrap(), "x").unwrap(),
            true,
        )
        .unwrap();
    let conv2 = storage
        .create_conversation_with_profile("d", None, None, Some(&id2), false)
        .unwrap();
    let s = PromptAssembler::assemble(
        &storage.resolve_prompt_configuration(&conv2.id).unwrap(),
        history(),
        "NOW",
        None,
        None,
    )
    .unwrap()
    .sampling
    .unwrap();
    assert_eq!(s.temperature, Some(0.7));
    assert_eq!(s.max_output_tokens, Some(120));
    let (out, _) = storage.export_st_preset(&id2).unwrap();
    assert!(out.get("api_key").is_none());
    assert!(out.get("custom_url").is_none());
}

#[test]
#[ignore = "Explicitly supplied real upstream/community file; not a build dependency or vendored private content"]
fn interop_actual_format_sample_roundtrip_and_preview() {
    let path = std::env::var("KEVERA_ST_SAMPLE").expect("Set KEVERA_ST_SAMPLE");
    let bytes = std::fs::read(path).unwrap();
    let parsed = parse(&bytes, "sample.json").unwrap();
    assert!(parsed.can_import);
    let count = parsed.modules.len();
    let order = parsed.order.clone();
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = storage.import_st_preset(parsed, false).unwrap();
    let original = storage.get_prompt_preset(&id).unwrap().unwrap();
    let m = original
        .custom_modules
        .iter()
        .find(|m| m.interop.as_ref().is_some_and(|i| !i.marker))
        .unwrap();
    storage
        .update_custom_prompt_in_preset(
            &id,
            &m.id,
            "Edited name",
            "Edited runtime {{char}}",
            m.enabled,
        )
        .unwrap();
    let (out, warnings) = storage.export_st_preset(&id).unwrap();
    let again = parse(&serde_json::to_vec(&out).unwrap(), "again.json").unwrap();
    assert_eq!(again.modules.len(), count);
    assert_eq!(again.order, order);
    assert!(
        again
            .modules
            .iter()
            .any(|m| m.content == "Edited runtime {{char}}")
    );
    let conv = storage
        .create_conversation_with_profile("Sample", None, None, Some(&id), false)
        .unwrap();
    let assembly = PromptAssembler::assemble(
        &storage.resolve_prompt_configuration(&conv.id).unwrap(),
        history(),
        "NOW",
        None,
        None,
    )
    .unwrap();
    assert!(!assembly.messages.is_empty());
    assert!(
        assembly
            .inspection
            .iter()
            .all(|e| !e.content.starts_with("LABEL "))
    );
    eprintln!(
        "actual sample: {count} definitions, {} ordered, {} preview messages, {} compatibility diagnostics",
        order.len(),
        assembly.messages.len(),
        warnings.len()
    );
}

#[test]
fn interop_card_fields_edit_export_reimport_and_greeting_creation_are_atomic() {
    use crate::api::core::KeveraCore;
    let dir = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(dir.path().to_string_lossy().into(), false).unwrap();
    let value = json!({"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Old","description":"D","personality":"P","scenario":"S","first_mes":"FIRST {{char}}","alternate_greetings":["ALT {{char}}"],"mes_example":"<START>\n{{user}}: hi\n{{char}}: hello","system_prompt":"SYS","post_history_instructions":"PHI","character_book":{"unknown":1},"extensions":{"future":{"x":2}}},"unknown_root":17});
    let png = crate::card::png_text::write_card_dual_chunks(
        crate::card::png_text::MINIMAL_PNG,
        br#"{"name":"OLD_V2"}"#,
        &serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let preview = core.preview_character_card_import(png.clone()).unwrap();
    assert_eq!(preview.name, "Old");
    assert!(
        preview
            .warnings
            .iter()
            .any(|w| w.code == "card_worldbook_inert")
    );
    assert!(core.list_characters().unwrap().is_empty());
    let c = core.import_character_card(png.clone()).unwrap();
    let mut fields = core.get_character_card_fields(c.id.clone()).unwrap();
    fields.name = "New".into();
    fields.description = "Edited D\n\n---\n\ninside description".into();
    fields.personality = "Edited P".into();
    fields.scenario = "Edited S".into();
    fields.first_message = "FIRST2 {{char}} {{personality}}".into();
    fields.alternate_greetings = vec!["ALT2 {{char}}".into()];
    fields.example_dialogue = "<START>\n{{char}}: edited example".into();
    fields.system_prompt = "NEW SYS".into();
    fields.post_history_instructions = "NEW PHI".into();
    core.update_character_card_fields(c.id.clone(), fields)
        .unwrap();
    let out_path = dir.path().join("out.png");
    core.export_character_card(
        c.id.clone(),
        "png".into(),
        out_path.to_string_lossy().into(),
    )
    .unwrap();
    let out = std::fs::read(&out_path).unwrap();
    let (_, data) = crate::card::png_text::read_card_chunk(&out).unwrap();
    let exported: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(exported["unknown_root"], 17);
    assert_eq!(exported["data"]["extensions"], value["data"]["extensions"]);
    assert_eq!(exported["data"]["personality"], "Edited P");
    assert_eq!(exported["data"]["system_prompt"], "NEW SYS");
    let fresh = core.import_character_card(out).unwrap();
    let got = core.get_character_card_fields(fresh.id).unwrap();
    assert_eq!(got.name, "New_2");
    assert_eq!(got.description, "Edited D\n\n---\n\ninside description");
    assert_eq!(got.scenario, "Edited S");
    assert_eq!(got.alternate_greetings, vec!["ALT2 {{char}}"]);
    let first_chat = core.create_character_chat(c.id.clone(), Some(0)).unwrap();
    assert!(core.inner.storage.load_messages(&first_chat.id).unwrap()[0].parts.iter().any(|p|matches!(p,crate::domain::MessagePart::Text{text} if text=="FIRST2 New Edited P")));
    let count = core.list_conversations().unwrap().len();
    assert!(core.create_character_chat(c.id.clone(), Some(88)).is_err());
    assert_eq!(core.list_conversations().unwrap().len(), count);
    let chat = core.create_character_chat(c.id.clone(), Some(1)).unwrap();
    let messages = core.load_messages(chat.id.clone()).unwrap();
    assert_eq!(messages.len(), 1);
    let bad = &png[..png.len() - 12];
    assert!(core.preview_character_card_import(bad.to_vec()).is_err());
    drop(core);
    let storage = Storage::open(dir.path()).unwrap();
    let messages = storage.load_messages(&chat.id).unwrap();
    assert!(
        matches!(&messages[0].parts[0],crate::domain::MessagePart::Text{text} if text=="ALT2 New")
    );
    // A field edit failure cannot leave the editable entity newer than its raw card.
    let core = KeveraCore::open(dir.path().to_string_lossy().into(), false).unwrap();
    let mut edit = core.get_character_card_fields(c.id.clone()).unwrap();
    edit.name = "should rollback".into();
    core.inner.storage.lock().unwrap().execute_batch("CREATE TRIGGER reject_card_update BEFORE UPDATE ON character_card_raw BEGIN SELECT RAISE(ABORT,'failure'); END;").unwrap();
    assert!(
        core.update_character_card_fields(c.id.clone(), edit)
            .is_err()
    );
    assert_eq!(core.get_character_card_fields(c.id).unwrap().name, "New");
}

#[test]
#[ignore = "Explicit upstream PNG sample; not a build dependency"]
fn interop_actual_upstream_png_roundtrip() {
    let bytes =
        std::fs::read(std::env::var("KEVERA_ST_CARD_SAMPLE").expect("Set KEVERA_ST_CARD_SAMPLE"))
            .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let c = crate::card::import::import_character_card(
        &storage,
        &bytes,
        crate::card::import::CardFileFormat::Png,
    )
    .unwrap();
    let out = dir.path().join("card.png");
    crate::card::export::export_character_card(
        &storage,
        &c.character_id,
        crate::card::import::CardFileFormat::Png,
        &out,
    )
    .unwrap();
    let exported = std::fs::read(out).unwrap();
    let (_, before) = crate::card::png_text::read_card_chunk(&bytes).unwrap();
    let (_, after) = crate::card::png_text::read_card_chunk(&exported).unwrap();
    let before = crate::card::parse::parse_card(&before).unwrap();
    let after = crate::card::parse::parse_card(&after).unwrap();
    assert_eq!(before.description, after.description);
    assert_eq!(before.personality, after.personality);
    assert_eq!(before.scenario, after.scenario);
    assert_eq!(before.first_message, after.first_message);
    assert_eq!(before.alternate_greetings, after.alternate_greetings);
    assert!(
        storage
            .get_character(&c.character_id)
            .unwrap()
            .unwrap()
            .card_image_asset_id
            .is_some()
    );
}

#[test]
fn interop_release_source_slot_and_main_override_trigger_exceptions() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = import(&storage, &fixture());
    let conv = storage
        .create_conversation_with_profile("c", None, None, Some(&id), false)
        .unwrap();
    let mut config = storage.resolve_prompt_configuration(&conv.id).unwrap();
    config.card = Some(CardPromptFields {
        description: "DESC".into(),
        system_prompt: "OVERRIDE {{original}}".into(),
        ..Default::default()
    });
    for module in &mut config.custom_modules {
        let meta = module.interop.as_mut().unwrap();
        if meta.identifier == "main" || meta.identifier == "charDescription" {
            meta.generation_triggers = vec!["continue".into()];
        }
        if meta.identifier == "charDescription" {
            module.role = PromptModuleRole::User;
            module.placement = PromptModulePlacement::InChat;
        }
    }
    let result = PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap();
    assert_eq!(text(&result)[0], "OVERRIDE ");
    assert_eq!(text(&result).last().unwrap(), "DESC");
    assert_eq!(
        result.messages.last().unwrap().role,
        CanonicalMessageRole::System
    );
}

#[test]
fn interop_macro_expansion_is_bounded_and_disabled_text_is_not_evaluated() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let id = import(&storage, &fixture());
    let conv = storage
        .create_conversation_with_profile("c", None, None, Some(&id), false)
        .unwrap();
    let mut config = storage.resolve_prompt_configuration(&conv.id).unwrap();
    config.card = Some(CardPromptFields {
        description: "x".repeat(4096),
        ..Default::default()
    });
    let main = config
        .custom_modules
        .iter_mut()
        .find(|m| m.interop.as_ref().unwrap().identifier == "main")
        .unwrap();
    main.content = "{{description}}".repeat(3000);
    let main_id = main.id.clone();
    assert_eq!(
        PromptAssembler::assemble(&config, history(), "NOW", None, None)
            .unwrap_err()
            .code,
        "prompt_expansion_limit"
    );
    config
        .layout
        .iter_mut()
        .find(|e| e.entry_id == main_id)
        .unwrap()
        .enabled = false;
    assert!(PromptAssembler::assemble(&config, history(), "NOW", None, None).is_ok());
}

#[test]
fn interop_native_preset_export_and_new_modules_share_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let native = storage
        .create_prompt_preset("Native", "Hello {{char}}", "LOCAL SCENARIO", &[])
        .unwrap();
    let (exported, warnings) = storage.export_st_preset(&native.id).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.code == "preset_native_character_layout")
    );
    let phi = exported["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["identifier"] == "jailbreak")
        .unwrap();
    assert_eq!(phi["injection_depth"], 0);
    assert_eq!(phi["forbid_overrides"], false);
    let parsed = parse(&serde_json::to_vec(&exported).unwrap(), "native.json").unwrap();
    assert!(parsed.can_import);
    let id = storage.import_st_preset(parsed, false).unwrap();
    let added = storage
        .add_custom_prompt_to_preset_v2(
            &id,
            "Created",
            "created {{char}}",
            PromptModuleRole::System,
            PromptModulePlacement::Relative,
            4,
            vec![],
        )
        .unwrap();
    assert_eq!(added.interop.as_ref().unwrap().identifier, added.id);
    storage
        .toggle_layout_entry(&id, LayoutEntryKind::Module, &added.id, false)
        .unwrap();
    let c = storage
        .create_conversation_with_profile("c", None, None, Some(&id), false)
        .unwrap();
    let mut config = storage.resolve_prompt_configuration(&c.id).unwrap();
    config
        .custom_modules
        .push(crate::prompt::CustomPromptModule {
            id: "added".into(),
            name: "UI label".into(),
            content: "NEW {{char}}".into(),
            enabled: true,
            order: 50,
            role: PromptModuleRole::System,
            placement: PromptModulePlacement::InChat,
            injection_depth: 0,
            triggers: vec![],
            interop: None,
        });
    assert!(
        !text(&PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap())
            .iter()
            .any(|s| s.contains("NEW"))
    );
    config.layout.push(crate::prompt::PromptLayoutEntry {
        entry_kind: LayoutEntryKind::Module,
        entry_id: "added".into(),
        position: 50,
        enabled: true,
    });
    let actual = text(&PromptAssembler::assemble(&config, history(), "NOW", None, None).unwrap());
    assert_eq!(
        actual,
        vec![
            "Hello Assistant",
            "LOCAL SCENARIO",
            "OLD",
            "NOW",
            "NEW Assistant"
        ]
    );
}
