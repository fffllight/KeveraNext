use super::*;
use crate::{api::core::KeveraCore, domain::GenerationStatus};

#[test]
fn tavern_host_snapshot_projects_the_active_prompt_budget() {
    use serde_json::{Value, json};

    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let chat = core.create_conversation("Budget".into(), None).unwrap();
    let snapshot = |core: &KeveraCore| -> Value {
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap()
    };
    assert_eq!(snapshot(&core)["host_budget"], Value::Null);

    core.inner
        .configure_prompt_budget(Some(4096), Some(256))
        .unwrap();
    assert_eq!(
        snapshot(&core)["host_budget"],
        json!({
            "max_prompt": 3840,
            "max_context": 4096,
            "max_response": 256,
        })
    );
    let input = core
        .inner
        .prepare_tavern_input(
            &chat.id,
            &core.inner.tavern_epoch().unwrap(),
            "{{maxContext}}",
            None,
        )
        .unwrap();
    assert_eq!(input["user_input"], "4096");

    core.inner.configure_prompt_budget(None, None).unwrap();
    assert_eq!(snapshot(&core)["host_budget"], Value::Null);
}

#[test]
fn tavern_snapshot_uses_edited_character_greetings() {
    use serde_json::{Value, json};

    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Original","description":"CARD","first_mes":"OLD",
        "alternate_greetings":["OLD ALT"],"extensions":{}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), None)
        .unwrap();
    core.inner
        .storage
        .update_character_full(
            &character.id,
            "Original",
            "CARD",
            Some("NEW".into()),
            vec!["NEW ALT".into()],
        )
        .unwrap();
    let snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(snapshot["greetings"]["first_mes"], "NEW");
    assert_eq!(
        snapshot["greetings"]["alternate_greetings"],
        json!(["NEW ALT"])
    );
}

#[test]
fn duplicating_character_preserves_saved_tavern_settings() {
    use serde_json::{Value, json};

    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Original","description":"",
        "character_book":{"name":"Original Lore","entries":[]},
        "extensions":{
            "tavern_helper":{
                "variables":{"hp":1},
                "scripts":[{"id":"counter","type":"script","name":"Counter","content":"old"}]
            },
            "regex_scripts":[{"id":"swap","scriptName":"Swap","findRegex":"/old/g",
                "replaceString":"old","placement":[2]}]
        }
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), None)
        .unwrap();
    let before: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let variables = before["variables"]["character"]["version"].clone();
    core.replace_tavern_variables(
        chat.id.clone(),
        serde_json::from_value(variables).unwrap(),
        json!({"hp":9}).to_string(),
    )
    .unwrap();
    let mut script = before["scripts"]["character"].clone();
    script.as_object_mut().unwrap().remove("epoch");
    script["enabled"] = json!(true);
    script["trees"][0]["content"] = json!("updated");
    core.replace_tavern_scripts(
        chat.id.clone(),
        before["epoch"].as_str().unwrap().into(),
        script.to_string(),
    )
    .unwrap();
    let mut regex = before["regexes"]["character"].clone();
    regex.as_object_mut().unwrap().remove("epoch");
    regex["enabled"] = json!(true);
    regex["rules"][0]["replaceString"] = json!("updated");
    core.replace_tavern_regexes(
        chat.id,
        before["epoch"].as_str().unwrap().into(),
        json!([regex]).to_string(),
    )
    .unwrap();

    let copy = core.duplicate_character(character.id).unwrap();
    let copy_chat = core.create_character_chat(copy.id, None).unwrap();
    let copied: Value =
        serde_json::from_str(&core.load_tavern_snapshot(copy_chat.id).unwrap()).unwrap();
    let copied_variables: Value = serde_json::from_str(
        copied["variables"]["character"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(copied_variables["hp"], 9);
    assert_eq!(copied["scripts"]["character"]["enabled"], true);
    assert_eq!(
        copied["scripts"]["character"]["trees"][0]["content"],
        "updated"
    );
    assert_eq!(copied["regexes"]["character"]["enabled"], true);
    assert_eq!(
        copied["regexes"]["character"]["rules"][0]["replaceString"],
        "updated"
    );
    assert_eq!(
        copied["worldbooks"]["bindings"]["character"]["data"],
        before["worldbooks"]["bindings"]["character"]["data"]
    );
}

#[test]
fn flat_v1_card_imports_tavern_variables_scripts_and_regexes() {
    use serde_json::{Value, json};

    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({
        "name": "Flat Tavern card",
        "description": "A flat V1 card",
        "data": {"unrelated": "kept"},
        "character_version": "1.0",
        "character_book": {"name": "Flat Book", "entries": []},
        "extensions": {
            "tavern_helper": {
                "variables": {"hp": 7},
                "scripts": [{"type":"script","id":"flat-script","name":"Counter",
                    "enabled":true,"content":"// source"}]
            },
            "regex_scripts": [{"id":"flat-regex","scriptName":"Display",
                "findRegex":"/foo/g","replaceString":"bar","placement":[2]}]
        }
    });
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), None)
        .unwrap();
    let snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    let variables: Value = serde_json::from_str(
        snapshot["variables"]["character"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(variables["hp"], 7);
    assert_eq!(
        snapshot["scripts"]["character"]["trees"][0]["id"],
        "flat-script"
    );
    assert_eq!(
        snapshot["regexes"]["character"]["rules"][0]["id"],
        "flat-regex"
    );
    assert_eq!(snapshot["character_version"], "1.0");
    assert_eq!(
        snapshot["worldbooks"]["bindings"]["character"]["data"]["primary"],
        "Flat Book"
    );
    let destination = directory.path().join("flat-card.json");
    crate::card::export::export_character_card(
        &core.inner.storage,
        &character.id,
        crate::card::import::CardFileFormat::Json,
        &destination,
    )
    .unwrap();
    let exported: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(exported["data"]["data"]["unrelated"], "kept");
    assert_eq!(
        exported["data"]["extensions"]["tavern_helper"]["scripts"][0]["id"],
        "flat-script"
    );
    let mut fields = core
        .get_character_card_fields(character.id.clone())
        .unwrap();
    fields.description = "Edited flat card".into();
    core.update_character_card_fields(character.id.clone(), fields)
        .unwrap();
    let edited: Value = serde_json::from_slice(
        &core
            .inner
            .storage
            .get_character_card_raw(&character.id)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(edited["data"]["description"], "Edited flat card");
    assert_eq!(
        edited["data"]["extensions"]["tavern_helper"]["scripts"][0]["id"],
        "flat-script"
    );
}

#[test]
fn unbound_worldbook_edits_change_the_editor_snapshot_projection() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let chat = core
        .create_conversation("Worldbook editor".into(), Some(false))
        .unwrap();
    let before: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let save = |expected: Option<&str>, content: &str| -> Value {
        serde_json::from_str(
            &core
                .tavern_worldbook_command(
                    chat.id.clone(),
                    before["epoch"].as_str().unwrap().into(),
                    json!({"type":"save","name":"Unbound","expected":expected,
                        "data":{"entries":{"1":{"uid":1,"content":content}}}})
                    .to_string(),
                )
                .unwrap(),
        )
        .unwrap()
    };
    let first = save(None, "first");
    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert!(
        initial["worldbooks"]["entries"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let revision = first["result"]["book"]["revision"].as_str().unwrap();
    assert!(
        initial["worldbooks"]["versions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        initial["worldbooks"]["catalog_versions"],
        json!([["Unbound", revision]])
    );
    save(Some(revision), "second");
    let changed: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(
        initial["worldbooks"]["names"],
        changed["worldbooks"]["names"]
    );
    assert_ne!(
        initial["worldbooks"]["catalog_versions"],
        changed["worldbooks"]["catalog_versions"]
    );
}

#[test]
fn colliding_embedded_worldbook_names_keep_the_suffix_within_the_name_limit() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    for (book_name, collision) in [
        ("x".repeat(510), format!("{} (2)", "x".repeat(508))),
        ("界".repeat(170), format!("{} (2)", "界".repeat(169))),
    ] {
        for index in 0..2 {
            let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
                "name":format!("Character {index}"),"description":"","personality":"","scenario":"",
                "first_mes":"","mes_example":"","character_book":{"name":book_name,"entries":[]}
            }});
            let character = core
                .import_character_card(serde_json::to_vec(&card).unwrap())
                .unwrap();
            let chat = core.create_character_chat(character.id, None).unwrap();
            let snapshot: Value =
                serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
            let selected = snapshot["worldbooks"]["bindings"]["character"]["data"]["primary"]
                .as_str()
                .unwrap();
            let expected = if index == 0 { &book_name } else { &collision };
            assert_eq!(selected, expected);
            assert!(selected.len() <= 512);
        }
    }
}

#[test]
fn deleting_a_missing_worldbook_does_not_clear_an_unresolved_character_binding() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let character = core
        .import_character_card(
            serde_json::to_vec(&json!({
                "spec":"chara_card_v2", "spec_version":"2.0", "data":{
                    "name":"Missing lore fixture", "description":"", "personality":"", "scenario":"",
                    "first_mes":"", "mes_example":"", "extensions":{"world":"Unresolved Book"}
                }
            }))
            .unwrap(),
        )
        .unwrap();
    let chat = core.create_character_chat(character.id, None).unwrap();
    let before: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        before["worldbooks"]["bindings"]["character"]["data"]["primary"],
        "Unresolved Book"
    );
    let result: Value = serde_json::from_str(
        &core
            .tavern_worldbook_command(
                chat.id.clone(),
                before["epoch"].as_str().unwrap().into(),
                json!({"type":"delete","name":"Unresolved Book","expected":null}).to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(result["result"]["deleted"], false);
    let after: Value = serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(
        after["worldbooks"]["bindings"],
        before["worldbooks"]["bindings"]
    );
    assert_eq!(
        after["worldbooks"]["missing"],
        before["worldbooks"]["missing"]
    );
}

#[test]
fn duplicate_global_worldbook_binding_is_rejected_without_changing_the_snapshot() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let chat = core
        .create_conversation("Duplicate lore".into(), Some(false))
        .unwrap();
    let before: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let epoch = before["epoch"].as_str().unwrap();
    core.tavern_worldbook_command(
        chat.id.clone(),
        epoch.into(),
        json!({"type":"save","name":"Book","expected":null,"data":{"entries":{
            "1":{"uid":1,"content":"ONLY_ONCE","constant":true}
        }}})
        .to_string(),
    )
    .unwrap();
    let saved: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        core.tavern_worldbook_command(
            chat.id.clone(), epoch.into(),
            json!({"type":"bind","scope":"global","revision":saved["worldbooks"]["bindings"]["global"]["revision"],
                "data":{"names":["Book","Book"]}}).to_string(),
        ).unwrap_err().code,
        "invalid_input"
    );
    let after: Value = serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(
        after["worldbooks"]["bindings"],
        saved["worldbooks"]["bindings"]
    );
    assert!(
        after["worldbooks"]["entries"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn tavern_regex_scopes_export_reopen_and_reject_partial_or_stale_updates() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Regex fixture","description":"","personality":"","scenario":"","first_mes":"","mes_example":"",
        "extensions":{"unrelated":{"keep":true},"regex_scripts":[{
            "id":"display","scriptName":"Display","findRegex":"/(?<=a+)b/g","replaceString":"c",
            "placement":[2],"markdownOnly":true,"futureField":{"keep":1}
        }]}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), None)
        .unwrap();
    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(initial["regexes"]["character"]["enabled"], false);
    let mut change = initial["regexes"]["character"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["enabled"] = json!(true);
    change["rules"][0]["replaceString"] = json!("updated");
    let updated: Value = serde_json::from_str(
        &core
            .replace_tavern_regexes(
                chat.id.clone(),
                initial["epoch"].as_str().unwrap().into(),
                json!([change]).to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    let mut global = initial["regexes"]["global"].clone();
    global.as_object_mut().unwrap().remove("epoch");
    global["rules"] = change["rules"].clone();
    global["rules"][0]["promptOnly"] = json!(true);
    assert_eq!(
        core.replace_tavern_regexes(
            chat.id.clone(),
            initial["epoch"].as_str().unwrap().into(),
            json!([global, change]).to_string()
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    let after: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(after["regexes"]["global"], initial["regexes"]["global"]);
    core.replace_tavern_regexes(
        chat.id.clone(),
        initial["epoch"].as_str().unwrap().into(),
        json!([global]).to_string(),
    )
    .unwrap();
    drop(core);
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let reopened: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        reopened["regexes"]["character"]["rules"],
        updated["character"]["rules"]
    );
    assert_eq!(reopened["regexes"]["character"]["enabled"], true);
    let destination = directory.path().join("regex-card.json");
    crate::card::export::export_character_card(
        &core.inner.storage,
        &character.id,
        crate::card::import::CardFileFormat::Json,
        &destination,
    )
    .unwrap();
    let exported: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(
        exported["data"]["extensions"]["unrelated"],
        card["data"]["extensions"]["unrelated"]
    );
    assert_eq!(
        exported["data"]["extensions"]["regex_scripts"][0]["replaceString"],
        "updated"
    );
    assert_eq!(
        exported["data"]["extensions"]["regex_scripts"][0]["futureField"]["keep"],
        1
    );
}

#[test]
fn tavern_script_trees_gate_execution_and_preserve_data_across_reopen_export() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Script fixture", "description":"{{char}} greets {{user}}", "personality":"Calm", "scenario":"", "first_mes":"", "mes_example":"",
        "extensions":{"tavern_helper":{"scripts":[{"type":"folder","name":"Folder","enabled":true,"scripts":[{
            "type":"script","enabled":true,"name":"Counter","content":"// source","data":{"count":7},"export_with":{"data":false}
        }]}]}}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), None)
        .unwrap();
    let first: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(first["macro_environment"]["char"], "Script fixture");
    assert_eq!(
        first["macro_environment"]["description"],
        "{{char}} greets {{user}}"
    );
    assert_eq!(first["macro_environment"]["personality"], "Calm");
    let scripts = &first["scripts"]["character"];
    assert_eq!(scripts["enabled"], false);
    assert_eq!(scripts["trees"][0]["scripts"][0]["data"]["count"], 7);
    let mut change = scripts.clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["enabled"] = json!(true);
    change["trees"][0]["scripts"][0]["data"]["count"] = json!(38);
    let saved = core
        .replace_tavern_scripts(
            chat.id.clone(),
            first["epoch"].as_str().unwrap().into(),
            change.to_string(),
        )
        .unwrap();
    assert_eq!(
        core.replace_tavern_scripts(
            chat.id.clone(),
            first["epoch"].as_str().unwrap().into(),
            change.to_string()
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    let mut collision = first["scripts"]["global"].clone();
    collision.as_object_mut().unwrap().remove("epoch");
    collision["trees"] = change["trees"].clone();
    assert_eq!(
        core.replace_tavern_scripts(
            chat.id.clone(),
            first["epoch"].as_str().unwrap().into(),
            collision.to_string()
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
    drop(core);
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let reopened: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(reopened["macro_environment"], first["macro_environment"]);
    assert_eq!(
        reopened["scripts"]["character"]["revision"],
        saved["revision"]
    );
    assert_eq!(reopened["scripts"]["character"]["trees"], saved["trees"]);
    assert_eq!(reopened["scripts"]["character"]["enabled"], true);
    assert_eq!(
        core.replace_tavern_scripts(
            chat.id,
            first["epoch"].as_str().unwrap().into(),
            change.to_string()
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    let destination = directory.path().join("script-card.json");
    crate::card::export::export_character_card(
        &core.inner.storage,
        &character.id,
        crate::card::import::CardFileFormat::Json,
        &destination,
    )
    .unwrap();
    let exported: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(
        exported["data"]["extensions"]["tavern_helper"]["scripts"][0]["scripts"][0]["data"],
        json!({})
    );
    assert_eq!(
        reopened["scripts"]["character"]["trees"][0]["scripts"][0]["data"]["count"],
        38
    );
}

#[test]
fn imported_script_id_cannot_alias_an_existing_global_script() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let ordinary = core
        .inner
        .storage
        .create_conversation("Existing scripts")
        .unwrap();
    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(ordinary.id.clone()).unwrap()).unwrap();
    let mut global = initial["scripts"]["global"].clone();
    global.as_object_mut().unwrap().remove("epoch");
    global["trees"] =
        json!([{"type":"script","id":"same","name":"Global","content":"","enabled":true}]);
    core.replace_tavern_scripts(
        ordinary.id,
        initial["epoch"].as_str().unwrap().into(),
        global.to_string(),
    )
    .unwrap();

    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Imported scripts","description":"","personality":"","scenario":"",
        "first_mes":"","mes_example":"","extensions":{"tavern_helper":{"scripts":[
            {"type":"script","id":"same","name":"Character","content":"","enabled":true}
        ]}}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, None).unwrap();
    assert_eq!(
        core.load_tavern_snapshot(chat.id).unwrap_err().code,
        "tavern_conflict"
    );
}

#[test]
fn tavern_imported_variables_use_one_owner_and_export_current_values() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let character = core
        .import_character_card(
            serde_json::to_vec(&json!({
                "spec":"chara_card_v2", "spec_version":"2.0", "data":{
                    "name":"Imported variables", "description":"", "personality":"", "scenario":"",
                    "first_mes":"", "mes_example":"", "extensions":{"tavern_helper":{
                        "variables":{"count":7}, "scripts":[], "unknown":"preserved"
                    }}
                }
            }))
            .unwrap(),
        )
        .unwrap();
    let preset = core.import_prompt_preset(serde_json::to_vec(&json!({
        "name":"Imported variables", "prompts":[{"identifier":"main", "name":"Main", "role":"system", "content":"Test"}],
        "prompt_order":[{"character_id":100001,"order":[{"identifier":"main","enabled":true}]}],
        "extensions":{"tavern_helper":{"variables":{"count":9},"scripts":[],"unknown":"preserved"}}
    })).unwrap(), "variables.json".into(), false).unwrap();
    let chat = core
        .inner
        .storage
        .create_conversation_with_profile(
            "Variables",
            Some(&character.id),
            None,
            Some(&preset.id),
            false,
        )
        .unwrap();
    for (scope, expected) in [
        (TavernVariableScope::Character, 7),
        (TavernVariableScope::Preset, 9),
    ] {
        let initial = core
            .inner
            .storage
            .load_tavern_variables(&chat.id, scope.clone(), "test")
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&initial.variables_json).unwrap()["count"],
            expected
        );
        core.inner
            .storage
            .replace_tavern_variables(&chat.id, &initial.version, r#"{"count":38}"#)
            .unwrap();
        assert_eq!(
            core.inner
                .storage
                .replace_tavern_variables(&chat.id, &initial.version, "{}")
                .unwrap_err()
                .code,
            "tavern_conflict"
        );
    }
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    for scope in [TavernVariableScope::Character, TavernVariableScope::Preset] {
        let value = storage
            .load_tavern_variables(&chat.id, scope, "reopened")
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&value.variables_json).unwrap(),
            json!({"count":38})
        );
    }
    let (output, _) = storage.export_st_preset(&preset.id).unwrap();
    assert_eq!(
        output["extensions"]["tavern_helper"]["variables"],
        json!({"count":38})
    );
    assert_eq!(
        output["extensions"]["tavern_helper"]["unknown"],
        "preserved"
    );
    let destination = directory.path().join("card.json");
    crate::card::export::export_character_card(
        &storage,
        &character.id,
        crate::card::import::CardFileFormat::Json,
        &destination,
    )
    .unwrap();
    let output: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(
        output["data"]["extensions"]["tavern_helper"]["variables"],
        json!({"count":38})
    );
    assert_eq!(
        output["data"]["extensions"]["tavern_helper"]["unknown"],
        "preserved"
    );
}

#[test]
fn tavern_variables_persist_and_reject_stale_or_foreign_writes() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let chat = storage.create_conversation("Tavern").unwrap();
    let other = storage.create_conversation("Other").unwrap();
    let initial = storage
        .load_tavern_variables(&chat.id, TavernVariableScope::Chat, "test")
        .unwrap();
    assert_eq!(initial.variables_json, "{}");
    let saved = storage
        .replace_tavern_variables(
            &chat.id,
            &initial.version,
            r#"{"score":1,"nested":{"x":[2]}}"#,
        )
        .unwrap();
    assert_eq!(
        storage
            .replace_tavern_variables(&chat.id, &initial.version, "{}")
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(
        storage
            .replace_tavern_variables(&other.id, &saved.version, "{}")
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(
        storage
            .replace_tavern_variables(&chat.id, &saved.version, "[]")
            .unwrap_err()
            .code,
        "invalid_input"
    );
    drop(storage);

    let storage = Storage::open(directory.path()).unwrap();
    let reopened = storage
        .load_tavern_variables(&chat.id, TavernVariableScope::Chat, "test")
        .unwrap();
    assert_eq!(reopened, saved);
    storage.delete_conversation(&chat.id).unwrap();
    let count: i64 = storage
        .lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM tavern_variables", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn tavern_message_variables_follow_variant_identity_and_character_binding() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let first_character = storage.create_character("First", "").unwrap();
    let second_character = storage.create_character("Second", "").unwrap();
    let chat = storage
        .create_conversation_with_profile("Tavern", Some(&first_character.id), None, None, false)
        .unwrap();
    let character = storage
        .load_tavern_variables(&chat.id, TavernVariableScope::Character, "test")
        .unwrap();
    storage
        .update_conversation_profile(
            &chat.id,
            Some(&second_character.id),
            None,
            &chat.prompt_preset_id,
        )
        .unwrap();
    assert_eq!(
        storage
            .replace_tavern_variables(&chat.id, &character.version, "{}")
            .unwrap_err()
            .code,
        "tavern_conflict"
    );

    let started = storage
        .start_generation(&chat.id, "hello", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();
    let scope = TavernVariableScope::Message {
        message_id: started.assistant_message_id.clone(),
    };
    let message = storage
        .load_tavern_variables(&chat.id, scope.clone(), "test")
        .unwrap();
    let saved = storage
        .replace_tavern_variables(&chat.id, &message.version, r#"{"hp":7}"#)
        .unwrap();
    // Simulate a different selected variant without changing the original UUID/data.
    storage
        .lock()
        .unwrap()
        .execute(
            "UPDATE messages SET variant_group_id = id, variant_active = 0 WHERE id = ?1",
            [&started.assistant_message_id],
        )
        .unwrap();
    assert_eq!(
        storage
            .replace_tavern_variables(&chat.id, &saved.version, "{}")
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    storage
        .lock()
        .unwrap()
        .execute(
            "UPDATE messages SET variant_active = 1 WHERE id = ?1",
            [&started.assistant_message_id],
        )
        .unwrap();
    assert_eq!(
        storage
            .load_tavern_variables(&chat.id, scope, "test")
            .unwrap(),
        saved
    );
    storage
        .delete_message_and_subsequent(&chat.id, &started.assistant_message_id)
        .unwrap();
    let count: i64 = storage
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM tavern_variables WHERE message_id IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn tavern_restore_invalidates_runtime_even_when_database_revision_matches() {
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), false).unwrap();
    let chat = core.inner.storage.create_conversation("Tavern").unwrap();
    let initial = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Global)
        .unwrap();
    let saved = core
        .replace_tavern_variables(
            chat.id.clone(),
            initial.version,
            r#"{"position":{"x":42}}"#.into(),
        )
        .unwrap();
    let backup = core.inner.prepare_full_backup().unwrap();
    core.inner.apply_restore(&backup.local_path).unwrap();
    let restored = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Global)
        .unwrap();
    assert_eq!(restored.variables_json, saved.variables_json);
    assert_eq!(restored.version.revision, saved.version.revision);
    assert_ne!(restored.version.epoch, saved.version.epoch);
    assert_eq!(
        core.replace_tavern_variables(chat.id.clone(), saved.version, "{}".into())
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    drop(core);
    let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), false).unwrap();
    let reopened = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Global)
        .unwrap();
    assert_eq!(reopened.variables_json, restored.variables_json);
    assert_eq!(
        core.replace_tavern_variables(chat.id, restored.version, "{}".into())
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
}

#[test]
fn tavern_api_rejects_oversized_variable_and_message_json_without_writes() {
    use serde_json::{Value, json};

    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), false).unwrap();
    let chat = core
        .inner
        .storage
        .create_conversation("Size boundary")
        .unwrap();
    let variables = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Chat)
        .unwrap();
    let oversized_value = "x".repeat(crate::preset::MAX_PRESET_BYTES);
    let oversized_variables = json!({"value": oversized_value}).to_string();
    assert!(oversized_variables.len() > crate::preset::MAX_PRESET_BYTES);
    assert_eq!(
        core.replace_tavern_variables(
            chat.id.clone(),
            variables.version.clone(),
            oversized_variables,
        )
        .unwrap_err()
        .code,
        "prompt_expansion_limit"
    );
    assert_eq!(
        core.load_tavern_variables(chat.id.clone(), TavernVariableScope::Chat)
            .unwrap(),
        variables
    );

    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    core.create_tavern_messages(
        chat.id.clone(),
        initial["epoch"].as_str().unwrap().into(),
        initial["transcript"].as_str().unwrap().into(),
        json!([{"role":"assistant", "message":"retained"}]).to_string(),
    )
    .unwrap();
    let before: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let message_id = before["messages"][0]["id"].as_str().unwrap();
    let oversized_changes =
        json!([{"id":message_id, "text":"x".repeat(crate::preset::MAX_PRESET_BYTES)}]).to_string();
    assert!(oversized_changes.len() > crate::preset::MAX_PRESET_BYTES);
    assert_eq!(
        core.apply_tavern_messages(
            chat.id.clone(),
            before["epoch"].as_str().unwrap().into(),
            before["transcript"].as_str().unwrap().into(),
            oversized_changes,
        )
        .unwrap_err()
        .code,
        "prompt_expansion_limit"
    );
    let after: Value = serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(after["messages"], before["messages"]);
    assert_eq!(after["transcript"], before["transcript"]);
}

#[test]
fn tavern_api_rejects_oversized_script_regex_swipe_and_settings_json_before_parse() {
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), false).unwrap();
    let chat = core
        .inner
        .storage
        .create_conversation("Size boundary")
        .unwrap();
    let snapshot: serde_json::Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let epoch = snapshot["epoch"].as_str().unwrap().to_owned();
    let oversized = "x".repeat(crate::preset::MAX_PRESET_BYTES + 1);

    assert_eq!(
        core.replace_tavern_scripts(chat.id.clone(), epoch.clone(), oversized.clone())
            .unwrap_err()
            .code,
        "prompt_expansion_limit"
    );
    assert_eq!(
        core.replace_tavern_regexes(chat.id.clone(), epoch.clone(), oversized.clone())
            .unwrap_err()
            .code,
        "prompt_expansion_limit"
    );
    assert_eq!(
        core.save_tavern_swipe_variables(
            chat.id,
            epoch.clone(),
            snapshot["transcript"].as_str().unwrap().into(),
            oversized.clone(),
        )
        .unwrap_err()
        .code,
        "prompt_expansion_limit"
    );
    assert_eq!(
        core.replace_tavern_host_settings(epoch, "".into(), oversized)
            .unwrap_err()
            .code,
        "prompt_expansion_limit"
    );
}

#[test]
fn tavern_message_batch_is_atomic_preserves_tail_and_reopens() {
    use crate::domain::MessagePart;
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let chat = storage.create_conversation("Message batch").unwrap();
    let first = storage
        .start_generation(&chat.id, "original user", &[], "mock")
        .unwrap();
    let nontext = MessagePart::Reference {
        label: "retained reference".into(),
        uri: "https://example.invalid/asset".into(),
    };
    storage
        .finish_generation(
            &first.generation_id,
            &first.assistant_message_id,
            GenerationStatus::Completed,
            &[
                nontext.clone(),
                MessagePart::Text {
                    text: "first reply".into(),
                },
            ],
            None,
        )
        .unwrap();
    let second = storage
        .start_generation(&chat.id, "tail user", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &second.generation_id,
            &second.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "tail reply".into(),
            }],
            None,
        )
        .unwrap();
    let snapshot = storage.load_tavern_snapshot(&chat.id, "epoch").unwrap();
    assert_eq!(snapshot["messages"].as_array().unwrap().len(), 4);
    let variable = storage
        .load_tavern_variables(
            &chat.id,
            TavernVariableScope::Message {
                message_id: first.assistant_message_id.clone(),
            },
            "epoch",
        )
        .unwrap();
    let changes = serde_json::json!([
        {"id": first.user_message_id, "text": "edited user"},
        {"id": first.assistant_message_id, "text": "edited assistant", "variables": {"expected": variable.version, "variables_json": "{\"score\":38}"}}
    ]);
    let before = storage.load_messages(&chat.id).unwrap();
    let mut invalid = changes.clone();
    invalid[1]["variables"]["expected"]["revision"] = serde_json::json!("stale");
    assert_eq!(
        storage
            .apply_tavern_messages(
                &chat.id,
                "epoch",
                snapshot["transcript"].as_str().unwrap(),
                serde_json::from_value(invalid).unwrap()
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(storage.load_messages(&chat.id).unwrap(), before);
    let saved = storage
        .apply_tavern_messages(
            &chat.id,
            "epoch",
            snapshot["transcript"].as_str().unwrap(),
            serde_json::from_value(changes.clone()).unwrap(),
        )
        .unwrap();
    assert_ne!(saved["transcript"], snapshot["transcript"]);
    assert_eq!(
        storage
            .apply_tavern_messages(
                &chat.id,
                "epoch",
                snapshot["transcript"].as_str().unwrap(),
                serde_json::from_value(changes).unwrap()
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    drop(storage);
    let storage = Storage::open(dir.path()).unwrap();
    let messages = storage.load_messages(&chat.id).unwrap();
    assert_eq!(&messages[2..], &before[2..]);
    assert_eq!(
        messages[1].parts,
        vec![
            nontext,
            MessagePart::Text {
                text: "edited assistant".into()
            }
        ]
    );
    let variables = storage
        .load_tavern_variables(&chat.id, variable.version.scope, "epoch")
        .unwrap();
    assert_eq!(variables.variables_json, "{\"score\":38}");
    assert!(
        storage.load_tavern_snapshot(&chat.id, "epoch").unwrap()["messages"][1]["swipes_data"][0]["score"]
            == 38
    );
}

#[test]
fn tavern_messages_creation_is_atomic_canonical_and_reopens() {
    use crate::domain::MessageStatus;
    use serde_json::{Value, json};
    let dir = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(dir.path().to_string_lossy().into_owned(), false).unwrap();
    let chat = core
        .inner
        .storage
        .create_conversation("Created floors")
        .unwrap();
    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let create = |expected: &Value, messages: Value| {
        core.create_tavern_messages(
            chat.id.clone(),
            expected["epoch"].as_str().unwrap().into(),
            expected["transcript"].as_str().unwrap().into(),
            messages.to_string(),
        )
    };
    assert_eq!(
        create(
            &initial,
            json!([
                {"role":"user","message":"Must roll back","data":{"score":1}},
                {"role":"tool","message":"Invalid role"}
            ])
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
    assert!(
        core.inner
            .storage
            .load_messages(&chat.id)
            .unwrap()
            .is_empty()
    );
    let result: Value = serde_json::from_str(
        &create(
            &initial,
            json!([
                {"role":"user","message":"  User input unchanged  "},
                {"role":"assistant","message":"Generated result","data":{"score":2}},
                {"role":"system","message":"System note","data":{}}
            ]),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result["messages"].as_array().unwrap().len(), 3);
    assert_eq!(result["variables"].as_object().unwrap().len(), 3);
    let rows = core.inner.storage.load_messages(&chat.id).unwrap();
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|m| m.generation_id.is_none() && m.status == MessageStatus::Complete)
    );
    assert_eq!(result["messages"][0]["text"], "  User input unchanged  ");
    let user_key = format!("message:{}", rows[0].id);
    let assistant_key = format!("message:{}", rows[1].id);
    let system_key = format!("message:{}", rows[2].id);
    assert_eq!(result["variables"][&user_key]["version"]["revision"], "");
    assert_ne!(result["variables"][&system_key]["version"]["revision"], "");
    assert_eq!(
        result["variables"][&assistant_key]["variables_json"],
        "{\"score\":2}"
    );
    assert_eq!(
        create(&initial, json!([{ "role":"assistant", "message":"Stale" }]))
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    // Appending later content preserves the original UUIDs and variables.
    let current: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    create(
        &current,
        json!([{ "role":"assistant", "message":"Later floor" }]),
    )
    .unwrap();
    let epoch = current["epoch"].as_str().unwrap().to_owned();
    drop(core);
    let core = KeveraCore::open(dir.path().to_string_lossy().into_owned(), false).unwrap();
    let reopened: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        &reopened["messages"].as_array().unwrap()[..3],
        result["messages"].as_array().unwrap()
    );
    assert_eq!(reopened["messages"].as_array().unwrap().len(), 4);
    assert_eq!(
        reopened["variables"][&assistant_key]["variables_json"],
        "{\"score\":2}"
    );
    assert_eq!(
        core.create_tavern_messages(
            chat.id.clone(),
            epoch,
            reopened["transcript"].as_str().unwrap().into(),
            "[]".into()
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    let connection = core.inner.storage.lock().unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM generations WHERE conversation_id=?1",
                [&chat.id],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn tavern_host_settings_reopen_and_reject_stale_or_credential_writes() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let chat = core
        .create_conversation("Settings fixture".into(), None)
        .unwrap();
    let initial: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    let epoch = initial["epoch"].as_str().unwrap().to_owned();
    assert_eq!(
        initial["host_settings"],
        json!({"revision":"", "settings":{}})
    );
    let settings = json!({"mvu_settings":{"通知":{"变量更新出错":true}, "profiles":[{"密钥":""}]}});
    let saved: Value = serde_json::from_str(
        &core
            .replace_tavern_host_settings(epoch.clone(), "".into(), settings.to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(saved["settings"], settings);
    assert_ne!(saved["revision"], "");
    assert_eq!(
        core.replace_tavern_host_settings(epoch.clone(), "".into(), "{}".into())
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    for rejected in [
        json!({"another_extension":{}}),
        json!({"mvu_settings":{"profiles":[{"密钥":"fixture"}]}}),
    ] {
        assert_eq!(
            core.replace_tavern_host_settings(
                epoch.clone(),
                saved["revision"].as_str().unwrap().into(),
                rejected.to_string()
            )
            .unwrap_err()
            .code,
            "tavern_unsupported"
        );
    }
    drop(core);
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let reopened: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(reopened["host_settings"], saved);
    assert_eq!(
        core.replace_tavern_host_settings(
            epoch,
            saved["revision"].as_str().unwrap().into(),
            "{}".into()
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    let other = core.create_conversation("Other chat".into(), None).unwrap();
    let other_snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(other.id).unwrap()).unwrap();
    assert_eq!(other_snapshot["host_settings"], saved);
}

#[test]
fn tavern_save_chat_commits_all_swipes_atomically_and_keeps_active_identity() {
    use crate::domain::MessagePart;
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let chat = storage.create_conversation("MVU swipe fixture").unwrap();
    let first = storage
        .start_generation(&chat.id, "USER", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &first.generation_id,
            &first.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "FIRST".into(),
            }],
            None,
        )
        .unwrap();
    let second = storage
        .prepare_regenerate_assistant_stage_a(&chat.id, &first.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &second.generation_id,
            &second.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "SECOND".into(),
            }],
            None,
        )
        .unwrap();
    let initial = storage.load_tavern_snapshot(&chat.id, "e").unwrap();
    assert_eq!(
        initial["messages"][1]["swipe_ids"],
        json!([first.assistant_message_id, second.assistant_message_id])
    );
    let change = |source: &Value, id: &str, value: Value| {
        json!({
            "active_id": second.assistant_message_id,
            "write": {"expected":source["variables"][format!("message:{id}")]["version"], "variables_json":value.to_string()}
        })
    };
    let first_change = change(
        &initial,
        &first.assistant_message_id,
        json!({"stat_data":{"hp":1},"snapshot":true}),
    );
    let second_change = change(
        &initial,
        &second.assistant_message_id,
        json!({"stat_data":{"hp":2}}),
    );
    let saved = storage
        .save_tavern_swipe_variables(
            &chat.id,
            "e",
            initial["transcript"].as_str().unwrap(),
            serde_json::from_value(json!([first_change, second_change])).unwrap(),
        )
        .unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 2);
    let updated = storage.load_tavern_snapshot(&chat.id, "e").unwrap();
    let current_first = change(
        &updated,
        &first.assistant_message_id,
        json!({"snapshot":false}),
    );
    // The valid first change rolls back when the second one has a stale revision.
    assert_eq!(
        storage
            .save_tavern_swipe_variables(
                &chat.id,
                "e",
                initial["transcript"].as_str().unwrap(),
                serde_json::from_value(json!([current_first, second_change])).unwrap()
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(
        storage.load_tavern_snapshot(&chat.id, "e").unwrap(),
        updated
    );
    // A different active floor cannot authorize writes to this archived variant.
    let mut wrong_floor = current_first.clone();
    wrong_floor["active_id"] = initial["messages"][0]["id"].clone();
    assert_eq!(
        storage
            .save_tavern_swipe_variables(
                &chat.id,
                "e",
                initial["transcript"].as_str().unwrap(),
                serde_json::from_value(json!([wrong_floor])).unwrap()
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    let batch = |second_write: Value| {
        serde_json::from_value(json!([
        {"id":first.user_message_id,"text":"EDITED USER"},
        {"id":second.assistant_message_id,"swipe_variables":[first_change["write"].clone(),second_write]}
    ])).unwrap()
    };
    // The same public batch must roll text edits back if any swipe is stale.
    assert_eq!(
        storage
            .apply_tavern_messages(
                &chat.id,
                "e",
                updated["transcript"].as_str().unwrap(),
                batch(second_change["write"].clone()),
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(
        storage.load_tavern_snapshot(&chat.id, "e").unwrap(),
        updated
    );
    let current = |id: &str, value: Value| change(&updated, id, value)["write"].clone();
    storage.apply_tavern_messages(&chat.id,"e",updated["transcript"].as_str().unwrap(),
        serde_json::from_value(json!([
            {"id":first.user_message_id,"text":"EDITED USER"},
            {"id":second.assistant_message_id,"swipe_variables":[
                current(&first.assistant_message_id,json!({"stat_data":{"hp":1},"snapshot":true})),
                current(&second.assistant_message_id,json!({"stat_data":{"hp":2}}))
            ]}
        ])).unwrap()).unwrap();
    storage
        .select_variant(&chat.id, &first.assistant_message_id)
        .unwrap();
    assert_eq!(
        storage
            .save_tavern_swipe_variables(
                &chat.id,
                "e",
                initial["transcript"].as_str().unwrap(),
                serde_json::from_value(json!([current_first])).unwrap()
            )
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    drop(storage);
    let storage = Storage::open(directory.path()).unwrap();
    let restored = storage.load_tavern_snapshot(&chat.id, "reopened").unwrap();
    assert_eq!(restored["messages"].as_array().unwrap().len(), 2);
    assert_eq!(restored["messages"][0]["text"], "EDITED USER");
    assert_eq!(restored["messages"][1]["text"], "FIRST");
    assert_eq!(
        restored["messages"][1]["swipes"],
        json!(["FIRST", "SECOND"])
    );
    assert_eq!(
        restored["messages"][1]["swipes_data"],
        json!([{"stat_data":{"hp":1},"snapshot":true},{"stat_data":{"hp":2}}])
    );
}
