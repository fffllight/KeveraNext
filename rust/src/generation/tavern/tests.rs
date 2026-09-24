use super::*;
use crate::{
    provider::{Provider, ProviderFuture},
    storage::Storage,
};
use tokio::sync::mpsc;

struct Sink(mpsc::UnboundedSender<Value>);
impl TavernGenerationSink for Sink {
    fn add(&self, value: Value) {
        let _ = self.0.send(value);
    }
}
fn options(id: &str, input: &str) -> TavernGenerateOptions {
    TavernGenerateOptions {
        generation_id: id.into(),
        run_id: format!("test-run-{id}"),
        user_input: input.into(),
        ordered_prompts: None,
        input_prepared: false,
        preparation: Default::default(),
        prompt_hook: false,
        output_hook: false,
        history_plan: None,
    }
}
fn core() -> (tempfile::TempDir, Arc<CoreInner>, String) {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let conv = storage.create_conversation("Assistant test").unwrap().id;
    (dir, Arc::new(CoreInner::new(storage).unwrap()), conv)
}

#[test]
fn input_macro_plan_commits_once_and_rejects_stale_read_dependencies_atomically() {
    use crate::{
        prompt::tavern_input::{InputPlan, prepare},
        tavern::{TavernVariableScope, TavernVariableVersion},
    };
    let (directory, core, conversation) = core();
    let epoch = core.tavern_epoch().unwrap();
    let input = "{{incglobalvar::count}}|{{incvar::count}}";
    let snapshot = core
        .storage
        .load_tavern_snapshot(&conversation, &epoch)
        .unwrap();
    let expected = |snapshot: &Value| {
        ["global", "chat"]
            .map(|scope| {
                serde_json::from_value::<TavernVariableVersion>(
                    snapshot["variables"][scope]["version"].clone(),
                )
                .unwrap()
            })
            .to_vec()
    };
    let plan = InputPlan {
        user_input: input.into(),
        expected: expected(&snapshot),
        result: prepare(&snapshot, input, "", &CancellationToken::new()).unwrap(),
    };
    assert_eq!(plan.result.text, "1|1");
    let receipt = core
        .prepare_tavern_input(&conversation, &epoch, input, Some(&plan))
        .unwrap();
    assert_eq!(receipt["user_input"], "1|1");
    assert_eq!(
        core.prepare_tavern_input(&conversation, &epoch, input, Some(&plan))
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    let snapshot = core
        .storage
        .load_tavern_snapshot(&conversation, &epoch)
        .unwrap();
    let expected = expected(&snapshot);
    let mut plan = InputPlan {
        user_input: input.into(),
        expected: expected.clone(),
        result: prepare(&snapshot, input, "", &CancellationToken::new()).unwrap(),
    };
    plan.result.text = "wrong projection".into();
    assert_eq!(
        core.prepare_tavern_input(&conversation, &epoch, input, Some(&plan))
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    core.storage
        .replace_tavern_variables(&conversation, &expected[1], r#"{"count":9}"#)
        .unwrap();
    assert_eq!(
        core.storage
            .commit_tavern_macro_effects(&conversation, &expected, &plan.result.variables)
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    for (scope, count) in [
        (TavernVariableScope::Global, 1),
        (TavernVariableScope::Chat, 9),
    ] {
        let variables = storage
            .load_tavern_variables(&conversation, scope, &epoch)
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&variables.variables_json).unwrap()["count"],
            count
        );
    }
}

#[tokio::test]
async fn preset_input_preparation_commits_once_before_generation_and_reopens() {
    use crate::{provider::CanonicalMessagePart::Text, tavern::TavernVariableScope};
    let (directory, core, conversation) = core();
    let epoch = core.tavern_epoch().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (id, input, prepared, expected) in [
        ("direct", "{{incvar::count}}", false, "1"),
        (
            "web-prepared",
            "{{incvar::count}}",
            true,
            "{{incvar::count}}",
        ),
    ] {
        let mut request = options(id, input);
        request.input_prepared = prepared;
        let (sender, _) = mpsc::unbounded_channel();
        core.run_tavern_generation(
            conversation.clone(),
            epoch.clone(),
            request,
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
        assert_eq!(
            captured.lock().unwrap().last().unwrap().parts,
            vec![Text(expected.into())]
        );
    }
    assert!(
        core.storage
            .load_messages(&conversation)
            .unwrap()
            .is_empty()
    );
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let variables = storage
        .load_tavern_variables(&conversation, TavernVariableScope::Chat, &epoch)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["count"],
        // The prepared literal bypasses input substitution, but the separate
        // worldbook temporary-input scan still evaluates it once.
        2
    );
}

#[tokio::test]
async fn preset_field_overrides_reach_provider_without_mutating_card_or_saved_history() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Character","description":"ORIGINAL_DESCRIPTION {{incvar::unused}}","personality":"ORIGINAL_PERSONALITY",
        "scenario":"ORIGINAL_SCENE","first_mes":"ORIGINAL_HISTORY","mes_example":"",
        "system_prompt":"SYSTEM","post_history_instructions":"POST"
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, Some(0)).unwrap();
    let original = core
        .inner
        .storage
        .resolve_prompt_configuration(&chat.id)
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut request = options("fields", "INPUT");
    request.preparation = serde_json::from_value(json!({"overrides":{
        "char_description":"REQUEST {{char}}", "char_personality":"", "scenario":"REQUEST_SCENE",
        "persona_description":"REQUEST_PERSONA", "dialogue_examples":"<START>\n{{user}}: Example input\n{{char}}: Example reply"
    }})).unwrap();
    let mut imported = original.clone();
    imported.interop = Some(crate::preset::PresetRuntime {
        settings: json!({}),
        apply_sampling: false,
    });
    let unchanged = imported.clone();
    assert_eq!(
        request
            .preparation
            .apply_preset_fields(&mut imported)
            .unwrap_err()
            .code,
        "tavern_unsupported"
    );
    assert_eq!(imported, unchanged);
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(
            chat.id.clone(),
            core.inner.tavern_epoch().unwrap(),
            request,
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    let content: Vec<_> = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        content
            .iter()
            .any(|text| text == "REQUEST Character\n\nREQUEST_SCENE")
    );
    assert!(content.iter().any(|text| text == "REQUEST_PERSONA"));
    assert!(content.iter().any(|text| text == "Example input"));
    assert!(content.iter().any(|text| text == "Example reply"));
    for expected in ["SYSTEM", "POST", "ORIGINAL_HISTORY", "INPUT"] {
        assert!(
            content.iter().any(|text| text == expected),
            "{expected}: {content:?}"
        );
    }
    assert!(
        !content
            .iter()
            .any(|text| text.contains("ORIGINAL_DESCRIPTION")
                || text.contains("ORIGINAL_PERSONALITY")
                || text.contains("ORIGINAL_SCENE"))
    );
    assert_eq!(
        core.inner
            .storage
            .resolve_prompt_configuration(&chat.id)
            .unwrap(),
        original
    );
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    assert_eq!(
        storage.resolve_prompt_configuration(&chat.id).unwrap(),
        original
    );
    assert_eq!(storage.load_messages(&chat.id).unwrap().len(), 1);
}

#[tokio::test]
async fn preset_history_overrides_exclude_saved_summary_and_preserve_canonical_messages() {
    use crate::{
        domain::MessagePart, provider::CanonicalMessagePart::Text,
        storage::context_summary::ContextSummary,
    };
    let (directory, core, conversation) = core();
    for (user, reply) in [
        ("OLD_USER", "OLD_REPLY"),
        ("MIDDLE_USER_1", "MIDDLE_REPLY_1"),
        ("MIDDLE_USER_2", "MIDDLE_REPLY_2"),
        ("NEW_USER", "NEW_REPLY {{user}}"),
    ] {
        let session = core
            .storage
            .start_generation(&conversation, user, &[], "mock")
            .unwrap();
        core.storage
            .finish_generation(
                &session.generation_id,
                &session.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text { text: reply.into() }],
                None,
            )
            .unwrap();
    }
    let original = core.storage.load_messages(&conversation).unwrap();
    let summary = ContextSummary::new(&original[..2], "SAVED_SUMMARY".into()).unwrap();
    core.storage
        .commit_context_summary(&conversation, &summary, None)
        .unwrap();
    core.storage.set_context_summary_enabled(true).unwrap();
    let ordinary = core.assemble_prompt(&conversation, "INPUT", None).unwrap();
    assert!(
        ordinary
            .inspection
            .iter()
            .any(|entry| entry.content == "SAVED_SUMMARY")
    );
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (index, preparation, expected) in [
        (
            0,
            json!({}),
            vec![
                "OLD_USER",
                "OLD_REPLY",
                "MIDDLE_USER_1",
                "MIDDLE_REPLY_1",
                "MIDDLE_USER_2",
                "MIDDLE_REPLY_2",
                "NEW_USER",
                "NEW_REPLY User",
                "INPUT",
            ],
        ),
        (1, json!({"max_chat_history":0}), vec!["INPUT"]),
        (
            2,
            json!({"max_chat_history":1.9}),
            vec!["NEW_REPLY User", "INPUT"],
        ),
        (
            3,
            json!({"max_chat_history":-5}),
            vec!["MIDDLE_REPLY_2", "NEW_USER", "NEW_REPLY User", "INPUT"],
        ),
        (
            4,
            json!({"max_chat_history":0,"overrides":{"chat_history":{"prompts":[{"role":"system","content":"OVERRIDE {{user}}"}],"with_depth_entries":false,"author_note":""}}}),
            vec!["OVERRIDE User", "INPUT"],
        ),
        (
            5,
            json!({"overrides":{"chat_history":{"prompts":[]}}}),
            vec!["INPUT"],
        ),
    ] {
        let mut request = options(&format!("history-{index}"), "INPUT");
        request.preparation = serde_json::from_value(preparation).unwrap();
        let (sender, _) = mpsc::unbounded_channel();
        core.run_tavern_generation(
            conversation.clone(),
            core.tavern_epoch().unwrap(),
            request,
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
        let content: Vec<_> = captured
            .lock()
            .unwrap()
            .iter()
            .flat_map(|message| message.parts.iter())
            .filter_map(|part| match part {
                Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(content[1..], expected, "case {index}");
    }
    captured.lock().unwrap().clear();
    let mut unsupported = options("history-effect", "INPUT");
    unsupported.preparation =
        serde_json::from_value(json!({"overrides":{"chat_history":{"prompts":[
            {"role":"user","content":"{{incvar::unused}}"}
        ]}}}))
        .unwrap();
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.run_tavern_generation(
            conversation.clone(),
            core.tavern_epoch().unwrap(),
            unsupported,
            Arc::new(Sink(sender))
        )
        .await
        .unwrap_err()
        .code,
        "tavern_unsupported"
    );
    assert!(captured.lock().unwrap().is_empty());
    assert_eq!(core.storage.load_messages(&conversation).unwrap(), original);
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    assert_eq!(storage.load_messages(&conversation).unwrap(), original);
    assert_eq!(
        storage
            .summary_transcript(&conversation)
            .unwrap()
            .1
            .unwrap(),
        summary
    );
}

#[tokio::test]
async fn helper_generation_returns_text_without_sending_and_reopens_terminal_state() {
    let (dir, core, conv) = core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.run_tavern_generation(
        conv.clone(),
        core.tavern_epoch().unwrap(),
        options("external-id", "One-shot input"),
        Arc::new(Sink(sender)),
    )
    .await
    .unwrap();
    let mut events = Vec::new();
    while let Some(event) = receiver.recv().await {
        events.push(event);
    }
    assert_eq!(events.first().unwrap()["type"], "history_prepared");
    assert_eq!(events[1]["type"], "started");
    assert_eq!(events.last().unwrap()["type"], "completed");
    assert_eq!(
        events.last().unwrap()["text"],
        "Mock response: One-shot input"
    );
    assert!(core.storage.load_messages(&conv).unwrap().is_empty());
    assert!(
        !core
            .stop_tavern_generation(&conv, "external-id", "test-run-external-id")
            .unwrap()
    );
    drop(core);
    let storage = Storage::open(dir.path()).unwrap();
    assert!(storage.load_messages(&conv).unwrap().is_empty());
    let status: (String, String, Option<String>, Option<String>) = storage.lock().unwrap()
        .query_row("SELECT kind,status,user_message_id,assistant_message_id FROM generations WHERE conversation_id=?1", [&conv],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))).unwrap();
    assert_eq!(status, ("tavern".into(), "completed".into(), None, None));
}

struct PendingProvider;

#[tokio::test]
async fn raw_input_reads_core_variables_and_prompt_regex_without_mutating_explicit_messages() {
    use crate::{provider::CanonicalMessagePart::Text, tavern::TavernVariableScope};
    let (_directory, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let variables = core
        .storage
        .load_tavern_variables(&conv, TavernVariableScope::Chat, &epoch)
        .unwrap();
    core.storage
        .replace_tavern_variables(&conv, &variables.version, r#"{"value":"aab","count":3}"#)
        .unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
    let mut change = snapshot["regexes"]["global"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["rules"] = json!([
        {"id":"prompt","findRegex":"/(?<=a+)b/g","replaceString":"{{getvar::count}}","placement":[1],"promptOnly":true},
        {"id":"display","findRegex":"/a/g","replaceString":"wrong","placement":[1],"markdownOnly":true},
        {"id":"source","findRegex":"/a/g","replaceString":"wrong","placement":[1]}
    ]);
    core.storage
        .replace_tavern_regexes(
            &conv,
            serde_json::from_value(json!([change])).unwrap(),
            &epoch,
        )
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut request = options("raw-input", "{{getvar::value}}");
    // Upstream explicit custom prompts do not pass through substituteParams.
    request.ordered_prompts = Some(
        serde_json::from_value(json!([
            {"role":"system","content":"{{getvar::count}}"}, "user_input"
        ]))
        .unwrap(),
    );
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.run_tavern_generation(conv.clone(), epoch.clone(), request, Arc::new(Sink(sender)))
        .await
        .unwrap();
    assert_eq!(
        captured.lock().unwrap()[0].parts,
        vec![Text("{{getvar::count}}".into())]
    );
    assert_eq!(captured.lock().unwrap()[1].parts, vec![Text("aa3".into())]);
    let mut last = Value::Null;
    while let Some(event) = receiver.recv().await {
        last = event;
    }
    assert_eq!(last["text"], "Mock response: aa3");
    assert!(core.storage.load_messages(&conv).unwrap().is_empty());

    captured.lock().unwrap().clear();
    let mut request = options("raw-write", "{{incvar::count}}{{incglobalvar::total}}");
    request.ordered_prompts = Some(serde_json::from_value(json!(["unsupported-slot"])).unwrap());
    let (sender, _) = mpsc::unbounded_channel();
    let error = core
        .run_tavern_generation(conv.clone(), epoch.clone(), request, Arc::new(Sink(sender)))
        .await
        .unwrap_err();
    assert_eq!(error.code, "tavern_unsupported");
    assert!(captured.lock().unwrap().is_empty());
    let chat = core
        .storage
        .load_tavern_variables(&conv, TavernVariableScope::Chat, &epoch)
        .unwrap();
    let global = core
        .storage
        .load_tavern_variables(&conv, TavernVariableScope::Global, &epoch)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&chat.variables_json).unwrap()["count"],
        4
    );
    assert_eq!(
        serde_json::from_str::<Value>(&global.variables_json).unwrap()["total"],
        1
    );
}
impl Provider for PendingProvider {
    fn generate(&self, _: CanonicalGenerationRequest) -> ProviderFuture {
        Box::pin(std::future::pending())
    }
}

struct CaptureRawProvider {
    messages: Arc<std::sync::Mutex<Vec<crate::provider::CanonicalMessage>>>,
}

#[tokio::test]
async fn prompt_hook_waits_for_valid_response_and_sends_modified_canonical_messages() {
    use crate::provider::{CanonicalMessagePart::Text, CanonicalMessageRole};
    let (_dir, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut request = options("hook", "{{get_chat_variable::state}}");
    request.ordered_prompts = Some(vec![]);
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.run_tavern_generation(conv.clone(), epoch.clone(), request, Arc::new(Sink(sender)))
            .await
            .unwrap_err()
            .code,
        "tavern_unsupported"
    );
    assert!(captured.lock().unwrap().is_empty());

    let mut request = options("hook", "{{get_chat_variable::state}}");
    request.ordered_prompts = Some(serde_json::from_value(json!(["dialogue_examples"])).unwrap());
    request.preparation = serde_json::from_value(json!({"overrides":{
        "dialogue_examples":"<START>\nUser: original example"}}))
    .unwrap();
    request.prompt_hook = true;
    let (sender, mut events) = mpsc::unbounded_channel();
    let task_core = core.clone();
    let task_conv = conv.clone();
    let task_epoch = epoch.clone();
    let task = tokio::spawn(async move {
        task_core
            .run_tavern_generation(task_conv, task_epoch, request, Arc::new(Sink(sender)))
            .await
    });
    assert_eq!(events.recv().await.unwrap()["type"], "history_prepared");
    let event = events.recv().await.unwrap();
    assert_eq!(event["type"], "prompt");
    assert_eq!(
        event["data"]["prompt"][1]["content"],
        "{{get_chat_variable::state}}"
    );
    assert_eq!(event["data"]["prompt"][0]["name"], "example_user");
    assert_eq!(event["data"]["prompt"][0]["content"], "original example");
    // Helper generation advertises no tools, so the projection is an empty set
    // rather than a missing value a listener could misread.
    assert_eq!(event["settings"]["tools"], json!([]));
    assert!(captured.lock().unwrap().is_empty());
    assert!(events.try_recv().is_err());
    let id = event["request_id"].as_str().unwrap();
    let data = json!({"prompt":[
        {"role":"assistant","name":"example_assistant","content":[{"type":"text","text":"expanded"}]},
        {"role":"user","content":"inserted"}
    ]})
    .to_string();
    assert_eq!(
        core.complete_tavern_prompt("foreign", &epoch, "hook", id, &data)
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert_eq!(
        core.complete_tavern_prompt(
            &conv,
            &epoch,
            "hook",
            id,
            r#"{"prompt":[{"role":"user","content":"x","unexpected":true}]}"#
        )
        .unwrap_err()
        .code,
        "tavern_unsupported"
    );
    core.complete_tavern_prompt(&conv, &epoch, "hook", id, &data)
        .unwrap();
    assert_eq!(
        core.complete_tavern_prompt(&conv, &epoch, "hook", id, &data)
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    task.await.unwrap().unwrap();
    assert_eq!(events.recv().await.unwrap()["type"], "started");
    let messages = captured.lock().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, CanonicalMessageRole::Assistant);
    assert_eq!(messages[0].parts, [Text("expanded".into())]);
    assert_eq!(messages[0].name.as_deref(), Some("example_assistant"));
    assert_eq!(messages[1].name, None);
    assert_eq!(messages[1].parts, [Text("inserted".into())]);
    assert!(core.storage.load_messages(&conv).unwrap().is_empty());
}

#[tokio::test]
async fn prompt_hook_refuses_tools_helper_generation_never_advertises() {
    let (_dir, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let mut request = options("tools", "hello");
    request.ordered_prompts = Some(vec![]);
    request.prompt_hook = true;
    let (sender, mut events) = mpsc::unbounded_channel();
    let task_core = core.clone();
    let task_conv = conv.clone();
    let task_epoch = epoch.clone();
    let task = tokio::spawn(async move {
        task_core
            .run_tavern_generation(task_conv, task_epoch, request, Arc::new(Sink(sender)))
            .await
    });
    let event = loop {
        let event = events.recv().await.unwrap();
        if event["type"] == "prompt" {
            break event;
        }
    };
    // Helper generation resolves no tools, so its projection is an empty set and
    // a listener can only keep it that way.
    assert_eq!(event["settings"]["tools"], json!([]));
    let data = json!({"prompt":[{"role":"user","content":"x"}],"tools":[{"type":"function",
        "function":{"name":"invented","description":"","parameters":{}}}]})
    .to_string();
    core.complete_tavern_prompt(
        &conv,
        &epoch,
        "tools",
        event["request_id"].as_str().unwrap(),
        &data,
    )
    .unwrap();
    assert_eq!(task.await.unwrap().unwrap_err().code, "tavern_unsupported");
}

#[tokio::test]
async fn cancelled_prompt_wait_rejects_late_reply_after_id_reuse_and_rechecks_budget() {
    let (_dir, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    core.configure_prompt_budget(Some(128), Some(32)).unwrap();
    let start = || {
        let mut request = options("reused", "short");
        request.ordered_prompts = Some(vec![]);
        request.prompt_hook = true;
        let (sender, events) = mpsc::unbounded_channel();
        let core = core.clone();
        let conv = conv.clone();
        let epoch = epoch.clone();
        (
            tokio::spawn(async move {
                core.run_tavern_generation(conv, epoch, request, Arc::new(Sink(sender)))
                    .await
            }),
            events,
        )
    };
    let (task, mut events) = start();
    assert_eq!(events.recv().await.unwrap()["type"], "history_prepared");
    let first = events.recv().await.unwrap();
    assert_eq!(first["type"], "prompt");
    core.stop_tavern_generation(&conv, "reused", "test-run-reused")
        .unwrap();
    assert_eq!(
        task.await.unwrap().unwrap_err().kind,
        crate::error::CoreErrorKind::Cancelled
    );
    assert!(events.recv().await.is_none());

    let (task, mut events) = start();
    assert_eq!(events.recv().await.unwrap()["type"], "history_prepared");
    let second = events.recv().await.unwrap();
    assert_ne!(first["request_id"], second["request_id"]);
    let data = json!({"prompt":[{"role":"user","content":"long ".repeat(300)}]}).to_string();
    assert_eq!(
        core.complete_tavern_prompt(
            &conv,
            &epoch,
            "reused",
            first["request_id"].as_str().unwrap(),
            &data
        )
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    core.complete_tavern_prompt(
        &conv,
        &epoch,
        "reused",
        second["request_id"].as_str().unwrap(),
        &data,
    )
    .unwrap();
    assert_eq!(
        task.await.unwrap().unwrap_err().code,
        "prompt_budget_exceeded"
    );
    assert!(events.recv().await.is_none());
    assert!(captured.lock().unwrap().is_empty());
    let states: Vec<String> = core
        .storage
        .lock()
        .unwrap()
        .prepare("SELECT status FROM generations ORDER BY rowid")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(states, ["cancelled", "failed"]);
}
impl Provider for CaptureRawProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        *self.messages.lock().unwrap() = request.messages.clone();
        crate::provider::MockProvider::default().generate(request)
    }
}

#[tokio::test]
async fn raw_generation_preserves_explicit_order_and_excludes_stored_history() {
    use crate::provider::{CanonicalMessagePart::Text, CanonicalMessageRole};
    let (_dir, core, conv) = core();
    let original = core
        .storage
        .start_generation(&conv, "Stored user", &[], "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &original.generation_id,
            &original.assistant_message_id,
            GenerationStatus::Completed,
            &[crate::domain::MessagePart::Text {
                text: "Stored reply".into(),
            }],
            None,
        )
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut config = options("raw", "Temporary input");
    config.ordered_prompts = Some(
        serde_json::from_value(json!([
            {"role":"system","content":"Explicit system"}, "user_input",
            {"role":"assistant","content":"Tail"}
        ]))
        .unwrap(),
    );
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.run_tavern_generation(
        conv.clone(),
        core.tavern_epoch().unwrap(),
        config,
        Arc::new(Sink(sender)),
    )
    .await
    .unwrap();
    let actual = captured.lock().unwrap().clone();
    assert_eq!(actual.len(), 3);
    for (message, (role, text)) in actual.iter().zip([
        (CanonicalMessageRole::System, "Explicit system"),
        (CanonicalMessageRole::User, "Temporary input"),
        (CanonicalMessageRole::Assistant, "Tail"),
    ]) {
        assert_eq!(message.role, role);
        assert_eq!(message.parts, vec![Text(text.into())]);
        assert!(message.source_message_id.is_none());
    }
    let mut completed = false;
    while let Some(event) = receiver.recv().await {
        if event["type"] == "completed" {
            assert_eq!(event["text"], "Mock response: Temporary input");
            completed = true;
        }
    }
    assert!(completed);
    assert_eq!(core.storage.load_messages(&conv).unwrap().len(), 2);
    core.configure_prompt_budget(Some(32), Some(16)).unwrap();
    let mut config = options("over-budget", &"x ".repeat(100));
    config.ordered_prompts = Some(vec![]);
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.run_tavern_generation(
            conv.clone(),
            core.tavern_epoch().unwrap(),
            config,
            Arc::new(Sink(sender))
        )
        .await
        .unwrap_err()
        .code,
        "prompt_budget_exceeded"
    );
    assert_eq!(*captured.lock().unwrap(), actual);
    assert_eq!(core.storage.load_messages(&conv).unwrap().len(), 2);
}

#[tokio::test]
async fn raw_history_uses_active_canonical_messages_and_depth_regex_before_classic_macros() {
    use crate::{
        domain::MessagePart, provider::CanonicalMessagePart::Text, tavern::TavernVariableScope,
    };
    let (dir, core, conv) = core();
    let original = core
        .storage
        .start_generation(&conv, "USER\r {{getvar::value}}", &[], "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &original.generation_id,
            &original.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "INACTIVE".into(),
            }],
            None,
        )
        .unwrap();
    let active = core
        .storage
        .prepare_regenerate_assistant_stage_a(&conv, &original.assistant_message_id, "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &active.generation_id,
            &active.assistant_message_id,
            GenerationStatus::Cancelled,
            &[
                MessagePart::Text {
                    text: "ACTIVE".into(),
                },
                MessagePart::NativeReasoning {
                    text: "PRIVATE_REASONING".into(),
                },
            ],
            None,
        )
        .unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let variables = core
        .storage
        .load_tavern_variables(&conv, TavernVariableScope::Chat, &epoch)
        .unwrap();
    core.storage
        .replace_tavern_variables(&conv, &variables.version, r#"{"value":"VALUE"}"#)
        .unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
    let mut change = snapshot["regexes"]["global"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["rules"] = json!([
        {"id":"user-history","findRegex":"/^USER/","replaceString":"HISTORY","placement":[1],"promptOnly":true,"minDepth":1,"maxDepth":1},
        {"id":"assistant-history","findRegex":"/^ACTIVE$/","replaceString":"{{getvar::value}}","placement":[2],"promptOnly":true,"minDepth":0,"maxDepth":0},
        {"id":"display","findRegex":"/./g","replaceString":"WRONG","placement":[1,2],"markdownOnly":true}
    ]);
    core.storage
        .replace_tavern_regexes(
            &conv,
            serde_json::from_value(json!([change])).unwrap(),
            &epoch,
        )
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (id, order, expected) in [
        (
            "history-inline",
            json!(["chat_history",{"role":"system","content":"TAIL"}]),
            vec!["HISTORY VALUE", "VALUE", "USER input", "TAIL"],
        ),
        (
            "history-explicit",
            json!(["user_input",{"role":"system","content":"HEAD"},"chat_history"]),
            vec!["USER input", "HEAD", "HISTORY VALUE", "VALUE"],
        ),
    ] {
        let mut request = options(id, "USER input");
        request.ordered_prompts = Some(serde_json::from_value(order).unwrap());
        let preview = core
            .tavern_history_context(
                &conv,
                &epoch,
                "USER input",
                request.ordered_prompts.as_deref(),
                &request.preparation,
            )
            .unwrap();
        assert_eq!(preview["history"][1]["content"], "ACTIVE");
        let (sender, _) = mpsc::unbounded_channel();
        core.run_tavern_generation(conv.clone(), epoch.clone(), request, Arc::new(Sink(sender)))
            .await
            .unwrap();
        assert_eq!(
            captured
                .lock()
                .unwrap()
                .iter()
                .map(|message| message.parts.clone())
                .collect::<Vec<_>>(),
            expected
                .into_iter()
                .map(|text| vec![Text(text.into())])
                .collect::<Vec<_>>()
        );
    }
    drop(core);
    let storage = Storage::open(dir.path()).unwrap();
    let history = storage.load_messages(&conv).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[1].id, active.assistant_message_id);
    assert_eq!(history[1].status, crate::domain::MessageStatus::Cancelled);
    assert_eq!(
        history[0].parts,
        [MessagePart::Text {
            text: "USER\r {{getvar::value}}".into()
        }]
    );
    assert!(
        history[1]
            .parts
            .iter()
            .any(|part| matches!(part, MessagePart::Text{text} if text=="ACTIVE"))
    );
}

#[tokio::test]
async fn raw_history_injects_imported_character_note_without_changing_messages() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Depth","description":"FIELD","personality":"","scenario":"","first_mes":"OLD","mes_example":"","creator_notes":"{{incglobalvar::notes}}",
        "extensions":{"depth_prompt":{"prompt":"  {{incvar::depth}} {{description}} | {{char}}\r\n ","depth":1,"role":2}}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (id, order, expected) in [
        (
            "depth-inline",
            json!(["chat_history",{"role":"system","content":"TAIL"}]),
            vec![
                ("assistant", "OLD"),
                ("assistant", "1 FIELD | Depth"),
                ("user", "INPUT"),
                ("system", "TAIL"),
            ],
        ),
        (
            "depth-explicit",
            json!(["user_input", "chat_history"]),
            vec![
                ("user", "INPUT"),
                ("assistant", "4 FIELD | Depth"),
                ("assistant", "OLD"),
            ],
        ),
        (
            "depth-excluded",
            json!(["user_input"]),
            vec![("user", "INPUT")],
        ),
    ] {
        let mut request = options(id, "INPUT");
        request.ordered_prompts = Some(serde_json::from_value(order).unwrap());
        let (sender, _) = mpsc::unbounded_channel();
        core.inner
            .run_tavern_generation(
                chat.id.clone(),
                epoch.clone(),
                request,
                Arc::new(Sink(sender)),
            )
            .await
            .unwrap();
        let messages = captured.lock().unwrap();
        assert_eq!(messages.len(), expected.len());
        for (message, (role, content)) in messages.iter().zip(expected) {
            assert_eq!(
                message.role,
                match role {
                    "assistant" => crate::provider::CanonicalMessageRole::Assistant,
                    "user" => crate::provider::CanonicalMessageRole::User,
                    _ => crate::provider::CanonicalMessageRole::System,
                }
            );
            assert_eq!(message.parts, [Text(content.into())]);
        }
    }
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(
            chat.id.clone(),
            epoch.clone(),
            options("preset-depth", "INPUT"),
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    let messages = captured.lock().unwrap().clone();
    assert_eq!(
        messages[messages.len() - 3..]
            .iter()
            .map(|message| message.parts.clone())
            .collect::<Vec<_>>(),
        vec![
            vec![Text("OLD".into())],
            vec![Text("10 FIELD | Depth".into())],
            vec![Text("INPUT".into())]
        ]
    );
    assert_eq!(
        messages[messages.len() - 2].role,
        crate::provider::CanonicalMessageRole::Assistant
    );
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let history = storage.load_messages(&chat.id).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        history[0].parts,
        [crate::domain::MessagePart::Text { text: "OLD".into() }]
    );
    assert_eq!(
        storage.load_tavern_snapshot(&chat.id, "reopen").unwrap()["depth_prompt"],
        card["data"]["extensions"]["depth_prompt"]
    );
    let reopened = storage.load_tavern_snapshot(&chat.id, "reopen").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(
            reopened["variables"]["chat"]["variables_json"]
                .as_str()
                .unwrap()
        )
        .unwrap()["depth"],
        12
    );
    assert_eq!(
        serde_json::from_str::<Value>(
            reopened["variables"]["global"]["variables_json"]
                .as_str()
                .unwrap()
        )
        .unwrap()["notes"],
        8
    );
}

#[tokio::test]
async fn history_effects_commit_before_hooks_and_survive_cancel_and_restart() {
    use crate::{
        prompt::{tavern_input, tavern_raw::HistoryPlan},
        tavern::TavernVariableScope,
    };
    let (directory, core, conv) = core();
    let source = format!("{{{{incvar::counter}}}} {}", "X".repeat(280));
    let original = core
        .storage
        .start_generation(&conv, &source, &[], "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &original.generation_id,
            &original.assistant_message_id,
            GenerationStatus::Completed,
            &[crate::domain::MessagePart::Text {
                text: "X".repeat(280),
            }],
            None,
        )
        .unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let order = || {
        serde_json::from_value::<Vec<crate::prompt::tavern_raw::RawPrompt>>(json!(["chat_history"]))
            .unwrap()
    };
    let context = core
        .tavern_history_context(&conv, &epoch, "", Some(&order()), &Default::default())
        .unwrap();
    let result = tavern_input::evaluate_serialized(
        &context.to_string(),
        "prepareHistoryPreview",
        &CancellationToken::new(),
    )
    .unwrap();
    let plan = json!({"transcript":context["transcript"],"expected":[context["snapshot"]["variables"]["global"]["version"],context["snapshot"]["variables"]["chat"]["version"]],"result":result});
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let make_request = |id: &str, with_plan: bool| {
        let mut request = options(id, "");
        request.ordered_prompts = Some(order());
        request.input_prepared = true;
        request.history_plan =
            with_plan.then(|| serde_json::from_value::<HistoryPlan>(plan.clone()).unwrap());
        request
    };
    let mut request = make_request("effects", true);
    request.prompt_hook = true;
    let (sender, mut events) = mpsc::unbounded_channel();
    let owned = core.clone();
    let chat = conv.clone();
    let e = epoch.clone();
    let task = tokio::spawn(async move {
        owned
            .run_tavern_generation(chat, e, request, Arc::new(Sink(sender)))
            .await
    });
    let receipt = events.recv().await.unwrap();
    assert_eq!(receipt["type"], "history_prepared");
    assert_eq!(
        serde_json::from_str::<Value>(
            receipt["variables"]["chat"]["variables_json"]
                .as_str()
                .unwrap()
        )
        .unwrap()["counter"],
        1
    );
    let prompt = events.recv().await.unwrap();
    assert_eq!(prompt["type"], "prompt");
    assert!(
        prompt["data"]["prompt"][0]["content"]
            .as_str()
            .unwrap()
            .starts_with("1 ")
    );
    core.stop_tavern_generation(&conv, "effects", "test-run-effects")
        .unwrap();
    assert_eq!(
        task.await.unwrap().unwrap_err().kind,
        crate::error::CoreErrorKind::Cancelled
    );
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.run_tavern_generation(
            conv.clone(),
            epoch.clone(),
            make_request("stale", true),
            Arc::new(Sink(sender))
        )
        .await
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    core.configure_prompt_budget(Some(128), Some(32)).unwrap();
    let mut budget_request = make_request("budget", false);
    budget_request.ordered_prompts = Some(
        serde_json::from_value(json!([
            {"role":"system","content":"X".repeat(400)},
            "chat_history"
        ]))
        .unwrap(),
    );
    let (sender, mut events) = mpsc::unbounded_channel();
    assert_eq!(
        core.run_tavern_generation(
            conv.clone(),
            epoch.clone(),
            budget_request,
            Arc::new(Sink(sender))
        )
        .await
        .unwrap_err()
        .code,
        "prompt_budget_exceeded"
    );
    let receipt = events.recv().await.unwrap();
    assert_eq!(receipt["type"], "history_prepared");
    assert!(receipt["variables"]["chat"].is_null());
    assert!(captured.lock().unwrap().is_empty());
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let value = storage
        .load_tavern_variables(&conv, TavernVariableScope::Chat, "reopen")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&value.variables_json).unwrap()["counter"],
        1
    );
    let messages = storage.load_messages(&conv).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(
        messages[0].parts,
        [crate::domain::MessagePart::Text { text: source }]
    );
}

#[tokio::test]
async fn helper_parallel_ids_cancel_independently_and_reject_foreign_stop() {
    let (_dir, core, conv) = core();
    core.provider.lock().unwrap().instance = Arc::new(PendingProvider);
    let mut tasks = Vec::new();
    for id in ["first", "second"] {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let owned = core.clone();
        let chat = conv.clone();
        tasks.push(tokio::spawn(async move {
            owned
                .run_tavern_generation(
                    chat,
                    owned.tavern_epoch().unwrap(),
                    options(id, "input"),
                    Arc::new(Sink(sender)),
                )
                .await
        }));
        let started = tokio::time::timeout(std::time::Duration::from_secs(5), receiver.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(started["type"], "history_prepared");
        let started = tokio::time::timeout(std::time::Duration::from_secs(5), receiver.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(started["type"], "started");
    }
    let (sender, _) = mpsc::unbounded_channel();
    assert!(core.delete_conversation(&conv).is_err());
    assert!(
        core.run_tavern_generation(
            conv.clone(),
            core.tavern_epoch().unwrap(),
            options("first", "duplicate"),
            Arc::new(Sink(sender))
        )
        .await
        .is_err()
    );
    assert_eq!(
        core.stop_tavern_generation("foreign", "first", "test-run-first")
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert!(
        core.stop_tavern_generation(&conv, "first", "test-run-first")
            .unwrap()
    );
    let first = tasks.remove(0).await.unwrap().unwrap_err();
    assert_eq!(first.kind, crate::error::CoreErrorKind::Cancelled);
    assert!(!tasks[0].is_finished());
    assert!(
        core.stop_tavern_generation(&conv, "second", "test-run-second")
            .unwrap()
    );
    assert_eq!(
        tasks.remove(0).await.unwrap().unwrap_err().kind,
        crate::error::CoreErrorKind::Cancelled
    );
    assert!(core.storage.load_messages(&conv).unwrap().is_empty());
    let cancelled: i64 = core
        .storage
        .lock()
        .unwrap()
        .query_row(
            "SELECT count(*) FROM generations WHERE kind='tavern' AND status='cancelled'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(cancelled, 2);
}

#[tokio::test]
async fn helper_does_not_emit_success_when_terminal_persistence_fails() {
    let (_dir, core, conv) = core();
    core.storage
        .fail_terminal_write
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let error = core
        .run_tavern_generation(
            conv,
            core.tavern_epoch().unwrap(),
            options("failed-save", "input"),
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind, crate::error::CoreErrorKind::Storage);
    while let Some(event) = receiver.recv().await {
        assert_ne!(event["type"], "completed");
    }
    assert!(core.reserve_background_operation().is_err());
}

/// Creates only a new, explicitly supplied test directory; never opens user data.
#[tokio::test]
#[ignore = "writes an Android integration fixture to KEVERA_TAVERN_FIXTURE_DIR"]
async fn write_tavern_android_fixture() {
    use crate::api::{
        core::KeveraCore,
        providers::{ModelInput, SupplierInput},
    };
    let path = std::path::PathBuf::from(
        std::env::var("KEVERA_TAVERN_FIXTURE_DIR").expect("fixture output directory"),
    );
    assert!(!path.exists(), "fixture output must be a new directory");
    let core = KeveraCore::open(path.to_str().unwrap().into(), false).unwrap();
    let provider = core
        .save_supplier(
            None,
            SupplierInput {
                display_name: "Tavern integration endpoint".into(),
                kind: "openai_compatible".into(),
                base_url: "http://10.0.2.2:19081/v1".into(),
                allow_insecure_http: true,
                custom_body: "{}".into(),
            },
            None,
            vec![],
        )
        .unwrap();
    let model = core
        .save_model(
            provider.id,
            None,
            ModelInput {
                display_name: "Deterministic HTTP fixture".into(),
                model: "tavern-fixture".into(),
                protocol: "openai_compatible".into(),
                context_window_tokens: Some(32768),
                response_reserve_tokens: Some(128),
                reasoning_effort: None,
                custom_body: "{}".into(),
                vision: None,
                tools: Some(false),
                reasoning: Some(false),
                favorite: false,
                single_system_message: false,
            },
            None,
            vec![],
        )
        .unwrap();
    let target = serde_json::to_string(&["openAiCompatible", "http://10.0.2.2:19081/v1"]).unwrap();
    core.activate_model(model.id, target, "synthetic-fixture-key".into(), vec![])
        .await
        .unwrap();
    let html = include_str!("../../../../test/fixtures/tavern_frontend.html");
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Tavern integration fixture","description":"A deterministic frontend integration fixture.",
        "first_mes":format!("```html\n{html}\n```"),"personality":"","scenario":"","mes_example":"",
        "extensions":{"tavern_helper":{"scripts":[{
            "type":"script","id":"kevera-script-fixture","name":"Script integration fixture","enabled":true,
            "content":include_str!("../../../../test/fixtures/tavern_script.js"),"data":{"count":0}
        }]}}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let conversation = core.create_character_chat(character.id, Some(0)).unwrap();
    assert_eq!(
        core.inner
            .storage
            .load_messages(&conversation.id)
            .unwrap()
            .len(),
        1
    );
    let snapshot = core
        .inner
        .storage
        .load_tavern_snapshot(&conversation.id, "fixture")
        .unwrap();
    std::fs::write(
        path.join("fixture-identity.json"),
        serde_json::to_vec(&serde_json::json!({
            "conversation_id":conversation.id,"message_id":snapshot["messages"][0]["id"]
        }))
        .unwrap(),
    )
    .unwrap();
    drop(core);
}

#[tokio::test]
async fn preset_worldbook_scan_commits_before_empty_overrides_and_preserves_sources_on_restart() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"World","description":"CARD","first_mes":"OLD","creator_notes":"{{incglobalvar::notes}}",
        "character_book":{"name":"Native","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"WORLD:{{incvar::count}}","position":"before_char"},
            {"id":2,"enabled":true,"constant":true,"content":"AFTER","position":"after_char"}
        ]}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, Some(0)).unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    core.inner
        .configure_prompt_budget(Some(4096), Some(256))
        .unwrap();
    let snapshot = core
        .inner
        .storage
        .load_tavern_snapshot(&chat.id, &epoch)
        .unwrap();
    let mut change = snapshot["regexes"]["global"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["rules"] = json!([{"id":"history","findRegex":"/^OLD$/","replaceString":"R{{incvar::regexCount}}:OLD","placement":[2],"promptOnly":true}]);
    core.inner
        .storage
        .replace_tavern_regexes(
            &chat.id,
            serde_json::from_value(json!([change])).unwrap(),
            &epoch,
        )
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (index,preparation) in [json!({}),json!({"max_chat_history":0,"overrides":{
        "world_info_before":"","world_info_after":"","char_description":"","char_personality":"","scenario":"","persona_description":"","dialogue_examples":"",
        "chat_history":{"prompts":[],"with_depth_entries":false,"author_note":""}
    }})].into_iter().enumerate() {
        let context:Value=serde_json::from_str(&core.load_tavern_history_context(chat.id.clone(),epoch.clone(),"INPUT".into(),"null".into(),Some(preparation.to_string())).unwrap()).unwrap();
        let result=crate::prompt::tavern_input::evaluate_serialized(&context.to_string(),"prepareHistoryPreview",&CancellationToken::new()).unwrap();
        let plan=json!({"transcript":context["transcript"],"expected":[context["snapshot"]["variables"]["global"]["version"],context["snapshot"]["variables"]["chat"]["version"]],"result":result});
        let mut request=options(&format!("native-world-{index}"),"INPUT");
        request.preparation=serde_json::from_value(preparation.clone()).unwrap();
        request.history_plan=Some(serde_json::from_value(plan.clone()).unwrap());
        let (sender,mut events)=mpsc::unbounded_channel();
        core.inner.run_tavern_generation(chat.id.clone(),epoch.clone(),request,Arc::new(Sink(sender))).await.unwrap();
        let receipt=events.recv().await.unwrap();
        assert_eq!(receipt["type"],"history_prepared");
        assert_eq!(serde_json::from_str::<Value>(receipt["variables"]["chat"]["variables_json"].as_str().unwrap()).unwrap()["count"],index+1);
        let content:Vec<_>=captured.lock().unwrap().iter().flat_map(|message|message.parts.iter()).filter_map(|part|match part {Text(text)=>Some(text.clone()),_=>None}).collect();
        if index==0 { assert_eq!(content[0],"WORLD:1");assert!(content.iter().any(|text|text=="CARD"));assert_eq!(&content[content.len()-3..],["AFTER","R1:OLD","INPUT"]); }
        else { assert_eq!(content.len(),2);assert_eq!(content[1],"INPUT"); }
        captured.lock().unwrap().clear();
        let mut stale=options(&format!("stale-native-{index}"),"INPUT");
        stale.preparation=serde_json::from_value(preparation).unwrap();
        stale.history_plan=Some(serde_json::from_value(plan).unwrap());
        let (sender,_)=mpsc::unbounded_channel();
        assert_eq!(core.inner.run_tavern_generation(chat.id.clone(),epoch.clone(),stale,Arc::new(Sink(sender))).await.unwrap_err().code,"tavern_conflict");
        assert!(captured.lock().unwrap().is_empty());
    }
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let reopened = storage.load_tavern_snapshot(&chat.id, "restart").unwrap();
    let chat_vars: Value = serde_json::from_str(
        reopened["variables"]["chat"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(chat_vars, json!({"count":2,"regexCount":1}));
    let global_vars: Value = serde_json::from_str(
        reopened["variables"]["global"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(global_vars["notes"], 4);
    assert_eq!(reopened["messages"], snapshot["messages"]);
    assert_eq!(
        reopened["worldbooks"]["bindings"],
        snapshot["worldbooks"]["bindings"]
    );
}

#[tokio::test]
async fn helper_plan_stamps_reach_the_scan_and_keep_the_web_projection_valid() {
    use crate::{api::core::KeveraCore, prompt::tavern_raw::MacroStamp};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    use crate::provider::CanonicalMessagePart::Text;
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Stamped","description":"CARD {{isotime}} {{random::alpha,beta,gamma}}","first_mes":"OLD",
        "character_book":{"name":"StampedLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"ENTRY {{isodate}}","position":"before_char"}
        ]}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, Some(0)).unwrap();
    core.inner
        .configure_prompt_budget(Some(4096), Some(256))
        .unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    // The Web previews with the stamps Core stamps into its context, then echoes
    // them back; Core's recompute must use exactly those values.
    let stamp = MacroStamp {
        seed: "web-seed".into(),
        time: "2026-01-02T03:04:05Z".into(),
    };
    let preparation = crate::prompt::tavern_raw::PreparationOptions::default();
    let context = core
        .inner
        .storage
        .load_tavern_snapshot(&chat.id, &epoch)
        .map(|snapshot| {
            crate::prompt::tavern_raw::history_context(
                &core
                    .inner
                    .storage
                    .resolve_prompt_configuration(&chat.id)
                    .unwrap(),
                &[],
                "",
                &snapshot,
                crate::context_projection::ContextProjection::project_tavern(
                    core.inner.storage.load_messages(&chat.id).unwrap(),
                )
                .unwrap()
                .messages,
                core.inner.get_prompt_budget().unwrap(),
                true,
                true,
                &stamp,
            )
            .unwrap()
        })
        .unwrap();
    assert_eq!(context["macro_time"], "2026-01-02T03:04:05Z");
    let preview = crate::prompt::tavern_input::evaluate_serialized(
        &context.to_string(),
        "prepareHistoryPreview",
        &CancellationToken::new(),
    )
    .unwrap();
    let plan = json!({
        "transcript": context["transcript"],
        "expected": [context["snapshot"]["variables"]["global"]["version"], context["snapshot"]["variables"]["chat"]["version"]],
        "result": preview,
        "macro_seed": stamp.seed,
        "macro_time": stamp.time,
    });
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut request = options("stamped", "INPUT");
    request.preparation = preparation;
    request.history_plan = Some(serde_json::from_value(plan).unwrap());
    let (sender, mut events) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(
            chat.id.clone(),
            epoch.clone(),
            request,
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    assert_eq!(events.recv().await.unwrap()["type"], "history_prepared");
    let texts: Vec<_> = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    // 03:04 UTC renders as 11:04 on this device, and both the entry and the card
    // field use that one stamp.
    let contains = |needle: &str| texts.iter().any(|text: &String| text.contains(needle));
    assert!(contains("CARD 11:04"), "{texts:?}");
    assert!(contains("ENTRY 2026-01-02"), "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("{{")), "{texts:?}");
}

#[tokio::test]
async fn worldbook_edit_enters_raw_provider_and_survives_export_and_restart() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Lore","description":"","personality":"","scenario":"","first_mes":"Old key","mes_example":"",
        "extensions":{"untouched":true},"character_book":{"name":"Shared","future":7,"entries":[
            {"id":2,"keys":["Old key"],"enabled":true,"content":"OLD","position":"before_char","extensions":{"future":8}},
            {"id":10,"keys":[],"enabled":true,"constant":true,"content":"AFTER","position":"after_char"}
        ]}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    let snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        snapshot["worldbooks"]["bindings"]["character"]["data"]["primary"],
        "Shared"
    );
    let command = |value: Value| {
        core.tavern_worldbook_command(chat.id.clone(), epoch.clone(), value.to_string())
            .map(|value| serde_json::from_str::<Value>(&value).unwrap())
    };
    let book = command(json!({"type":"get","name":"Shared"})).unwrap()["result"].clone();
    let mut invalid = book["data"].clone();
    let mut entry = invalid["entries"]
        .as_object_mut()
        .unwrap()
        .remove("2")
        .unwrap();
    entry["uid"] = json!(4_294_967_295_u64);
    invalid["entries"]["4294967295"] = entry;
    assert_eq!(
        command(json!({"type":"save","name":"Shared","expected":book["revision"],"data":invalid}))
            .unwrap_err()
            .code,
        "invalid_input"
    );
    let mut data = book["data"].clone();
    data["entries"]["2"]["content"] = json!("EDITED {{incvar::loreCount}}");
    command(json!({"type":"save","name":"Shared","expected":book["revision"],"data":data}))
        .unwrap();
    assert_eq!(
        command(json!({"type":"save","name":"Shared","expected":book["revision"],"data":data}))
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    // A second embedded import receives its own name; it cannot replace Shared.
    let second = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let second_chat = core.create_character_chat(second.id, None).unwrap();
    let second_snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(second_chat.id).unwrap()).unwrap();
    assert_eq!(
        second_snapshot["worldbooks"]["bindings"]["character"]["data"]["primary"],
        "Shared (2)"
    );
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    core.inner
        .configure_prompt_budget(Some(4096), Some(256))
        .unwrap();
    let make_request = || {
        let mut request = options("lore", "TEMP");
        request.ordered_prompts = Some(
            serde_json::from_value(json!([
                "world_info_before",
                "user_input",
                "world_info_after"
            ]))
            .unwrap(),
        );
        request
    };
    let order = make_request().ordered_prompts.unwrap();
    let context = core
        .inner
        .tavern_history_context(&chat.id, &epoch, "TEMP", Some(&order), &Default::default())
        .unwrap();
    let prepared = crate::prompt::tavern_input::evaluate_serialized(
        &context.to_string(),
        "prepareHistory",
        &CancellationToken::new(),
    )
    .unwrap();
    // Changing a bound book after Web preview invalidates even a matching result.
    let current = command(json!({"type":"get","name":"Shared"})).unwrap()["result"].clone();
    command(json!({"type":"save","name":"Shared","expected":current["revision"],"data":current["data"]})).unwrap();
    let mut stale = make_request();
    stale.history_plan = Some(serde_json::from_value(json!({"transcript":context["transcript"],"expected":[context["snapshot"]["variables"]["global"]["version"],context["snapshot"]["variables"]["chat"]["version"]],"result":prepared})).unwrap());
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.inner
            .clone()
            .run_tavern_generation(
                chat.id.clone(),
                epoch.clone(),
                stale,
                Arc::new(Sink(sender))
            )
            .await
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert!(captured.lock().unwrap().is_empty());
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .clone()
        .run_tavern_generation(
            chat.id.clone(),
            epoch.clone(),
            make_request(),
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    assert_eq!(
        captured
            .lock()
            .unwrap()
            .iter()
            .map(|message| message.parts.clone())
            .collect::<Vec<_>>(),
        vec![
            vec![Text("EDITED 1".into())],
            vec![Text("TEMP".into())],
            vec![Text("AFTER".into())]
        ]
    );
    // The enabled entry keeps native generation scanning instead of refusing.
    assert!(
        core.inner
            .storage
            .tavern_worldbook_scan_required(&chat.id)
            .unwrap()
    );
    assert_eq!(core.inner.storage.load_messages(&chat.id).unwrap().len(), 1);
    drop(core);
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let snapshot: Value =
        serde_json::from_str(&core.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(
            snapshot["variables"]["chat"]["variables_json"]
                .as_str()
                .unwrap()
        )
        .unwrap()["loreCount"],
        1
    );
    let path = directory.path().join("export.json");
    crate::card::export::export_character_card(
        &core.inner.storage,
        &character.id,
        crate::card::import::CardFileFormat::Json,
        &path,
    )
    .unwrap();
    let exported: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(exported["data"]["extensions"]["untouched"], true);
    assert_eq!(exported["data"]["character_book"]["future"], 7);
    assert_eq!(
        exported["data"]["character_book"]["entries"][0]["content"],
        "EDITED {{incvar::loreCount}}"
    );
    assert_eq!(
        exported["data"]["character_book"]["entries"][0]["extensions"]["future"],
        8
    );
    let epoch = snapshot["epoch"].as_str().unwrap().to_owned();
    let value: Value = serde_json::from_str(
        &core
            .tavern_worldbook_command(
                chat.id.clone(),
                epoch.clone(),
                json!({"type":"get","name":"Shared"}).to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    core.tavern_worldbook_command(
        chat.id.clone(),
        epoch,
        json!({"type":"delete","name":"Shared","expected":value["result"]["revision"]}).to_string(),
    )
    .unwrap();
    let after: Value = serde_json::from_str(&core.load_tavern_snapshot(chat.id).unwrap()).unwrap();
    assert_eq!(
        after["worldbooks"]["bindings"]["character"]["data"]["primary"],
        Value::Null
    );
    assert!(
        !after["worldbooks"]["names"]
            .as_array()
            .unwrap()
            .contains(&json!("Shared"))
    );
}

#[tokio::test]
async fn worldbook_depth_groups_combine_with_card_note_and_keep_canonical_history() {
    use crate::{
        api::core::KeveraCore, provider::CanonicalMessagePart::Text, tavern::TavernVariableScope,
    };
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Depth worldbook","description":"","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "extensions":{"depth_prompt":{"prompt":"{{getvar::deferred}}","depth":1,"role":"system"}},
        "character_book":{"name":"Depth","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"{{getvar::deferred}}","insertion_order":100,"extensions":{"position":4,"depth":1,"role":0}},
            {"id":2,"enabled":true,"constant":true,"content":"{{getvar::deferred}}","insertion_order":90,"extensions":{"position":4,"depth":0,"role":2}},
            {"id":3,"enabled":true,"constant":true,"content":"same","insertion_order":80,"extensions":{"position":4,"depth":1,"role":0}},
            {"id":4,"enabled":true,"constant":true,"content":"USER_DEPTH","extensions":{"position":4,"depth":1,"role":1}},
            {"id":5,"enabled":true,"constant":true,"content":"ASSISTANT_DEPTH","extensions":{"position":4,"depth":1,"role":2}},
            {"id":6,"enabled":true,"constant":true,"content":"FAR_DEPTH","extensions":{"position":4,"depth":10000,"role":0}}
        ]}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, Some(0)).unwrap();
    let variables = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Chat)
        .unwrap();
    core.replace_tavern_variables(
        chat.id.clone(),
        variables.version,
        json!({"deferred":"{{incvar::stage}}"}).to_string(),
    )
    .unwrap();
    core.inner
        .configure_prompt_budget(Some(4096), Some(128))
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    for (index, order, expected) in [
        (
            0,
            json!(["chat_history"]),
            vec![
                ("system", "FAR_DEPTH"),
                ("assistant", "OLD"),
                ("assistant", "ASSISTANT_DEPTH"),
                ("user", "USER_DEPTH"),
                ("system", "same\n1\n3"),
                ("user", "INPUT"),
                ("assistant", "2"),
            ],
        ),
        (
            1,
            json!(["user_input", "chat_history"]),
            vec![
                ("user", "INPUT"),
                ("system", "FAR_DEPTH"),
                ("assistant", "ASSISTANT_DEPTH"),
                ("user", "USER_DEPTH"),
                ("system", "same\n4\n6"),
                ("assistant", "OLD"),
                ("assistant", "5"),
            ],
        ),
        (2, json!(["user_input"]), vec![("user", "INPUT")]),
        (
            3,
            json!(["chat_history"]),
            vec![
                ("system", "FAR_DEPTH"),
                ("assistant", "ASSISTANT_DEPTH"),
                ("user", "USER_DEPTH"),
                ("system", "same\n7\n9"),
                ("user", "INPUT"),
                ("assistant", "8"),
            ],
        ),
        (
            4,
            json!(["world_info_before", "chat_history"]),
            vec![("system", "OVERRIDE_BEFORE"), ("user", "INPUT")],
        ),
        (
            5,
            Value::Null,
            vec![
                ("system", "You are a helpful assistant."),
                ("system", "FAR_DEPTH"),
                ("assistant", "OLD"),
                ("assistant", "ASSISTANT_DEPTH"),
                ("user", "USER_DEPTH"),
                ("system", "11\nsame\n12"),
                ("user", "INPUT"),
                ("assistant", "10"),
            ],
        ),
        (
            6,
            Value::Null,
            vec![
                ("system", "You are a helpful assistant."),
                ("system", "FAR_DEPTH"),
                ("assistant", "ASSISTANT_DEPTH"),
                ("user", "USER_DEPTH"),
                ("system", "14\nsame\n15"),
                ("user", "INPUT"),
                ("assistant", "13"),
            ],
        ),
        (
            7,
            Value::Null,
            vec![
                ("system", "OVERRIDE_BEFORE"),
                ("system", "You are a helpful assistant."),
                ("user", "INPUT"),
            ],
        ),
    ] {
        let mut request = options(&format!("depth-{index}"), "INPUT");
        request.ordered_prompts = if order.is_null() {
            None
        } else {
            Some(serde_json::from_value(order).unwrap())
        };
        if index == 3 || index == 6 {
            request.preparation.max_chat_history = Some(0.0);
        }
        if index == 4 || index == 7 {
            request.preparation = serde_json::from_value(json!({"overrides":{"world_info_before":"OVERRIDE_BEFORE","world_info_after":"","chat_history":{"prompts":[],"with_depth_entries":false,"author_note":""}}})).unwrap();
        }

        let (sender, _) = mpsc::unbounded_channel();
        core.inner
            .clone()
            .run_tavern_generation(
                chat.id.clone(),
                core.inner.tavern_epoch().unwrap(),
                request,
                Arc::new(Sink(sender)),
            )
            .await
            .unwrap();
        let actual = captured.lock().unwrap().clone();
        assert_eq!(actual.len(), expected.len());
        for (message, (role, content)) in actual.iter().zip(expected) {
            assert_eq!(
                message.role,
                match role {
                    "user" => crate::provider::CanonicalMessageRole::User,
                    "assistant" => crate::provider::CanonicalMessageRole::Assistant,
                    _ => crate::provider::CanonicalMessageRole::System,
                }
            );
            assert_eq!(message.parts, vec![Text(content.into())]);
        }
    }
    let variables = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Chat)
        .unwrap();
    core.replace_tavern_variables(
        chat.id.clone(),
        variables.version,
        json!({"stage":15,"deferred":"{{getvar::late}}","late":"{{incvar::stage}}"}).to_string(),
    )
    .unwrap();
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(
            chat.id.clone(),
            core.inner.tavern_epoch().unwrap(),
            options("preset-nested-depth", "INPUT"),
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    let messages = captured.lock().unwrap().clone();
    assert!(
        messages
            .iter()
            .any(|message| message.parts == vec![Text("17\nsame\n18".into())])
    );
    assert_eq!(messages.last().unwrap().parts, vec![Text("16".into())]);
    drop(core);
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let variables = core
        .load_tavern_variables(chat.id.clone(), TavernVariableScope::Chat)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["stage"],
        18
    );
    let history = core.inner.storage.load_messages(&chat.id).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        history[0].parts,
        vec![crate::domain::MessagePart::Text { text: "OLD".into() }]
    );
}

#[tokio::test]
async fn stream_output_waits_for_receipt_and_keeps_cleanup_effects_after_cancellation_on_reopen() {
    for outcome in ["finish", "cancel", "fail"] {
        let (dir, core, conv) = core();
        let epoch = core.tavern_epoch().unwrap();
        let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
        let mut change = snapshot["regexes"]["global"].clone();
        change.as_object_mut().unwrap().remove("epoch");
        change["rules"] = json!([{ "id":"output", "findRegex":"/TOKEN/g", "replaceString":"{{incvar::count}}", "placement":[2],
            "promptOnly":false,"markdownOnly":false,"trimStrings":[],"substituteRegex":0 }]);
        core.storage
            .replace_tavern_regexes(
                &conv,
                serde_json::from_value(json!([change])).unwrap(),
                &epoch,
            )
            .unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut config = options("stream", "test");
        config.output_hook = true;
        let task = {
            let core = core.clone();
            let conv = conv.clone();
            let epoch = epoch.clone();
            tokio::spawn(async move {
                core.run_tavern_generation(conv, epoch, config, Arc::new(Sink(sender)))
                    .await
            })
        };
        let final_event = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let event = receiver.recv().await.unwrap();
                assert_ne!(event["type"], "completed");
                if event["type"] == "output_finished" {
                    break event;
                }
            }
        })
        .await
        .unwrap();
        let status = || {
            core.storage
                .lock()
                .unwrap()
                .query_row(
                    "SELECT status FROM generations WHERE conversation_id=?1",
                    [&conv],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        assert_eq!(status(), "generating");
        assert_eq!(
            core.tavern_output_command(
                &conv,
                &epoch,
                &json!({"operation":"finish","generation_id":"stream","request_id":"wrong"})
                    .to_string()
            )
            .unwrap_err()
            .code,
            "tavern_conflict"
        );
        assert!(!task.is_finished());
        let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
        let text = format!(
            "{}: * TOKEN * \n{}: discard",
            snapshot["macro_environment"]["char"].as_str().unwrap(),
            snapshot["macro_environment"]["user"].as_str().unwrap()
        );
        let input = json!({"text":text, "delta":"TOKEN", "is_final":true});
        let result = crate::prompt::tavern_input::evaluate(
            &snapshot,
            input.clone(),
            "prepareOutput",
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(result["incremental"], "1");
        assert_eq!(result["final_text"], "*2*");
        assert_eq!(result["variables"]["chat"]["count"], 2);
        let command = json!({"operation":"prepare","plan":{"text":input["text"],"delta":input["delta"],"is_final":true,
            "expected":[snapshot["variables"]["global"]["version"],snapshot["variables"]["chat"]["version"]],"result":result}});
        if outcome == "cancel" {
            core.stop_tavern_generation(&conv, "stream", "test-run-stream")
                .unwrap();
        }
        if outcome == "fail" {
            core.tavern_output_command(
                &conv,
                &epoch,
                &json!({"operation":"fail","generation_id":"stream","run_id":"test-run-stream","unsupported":true})
                    .to_string(),
            )
            .unwrap();
        }
        core.tavern_output_command(&conv, &epoch, &command.to_string())
            .unwrap();
        assert_eq!(
            core.tavern_output_command(&conv, &epoch, &command.to_string())
                .unwrap_err()
                .code,
            "tavern_conflict"
        );
        if outcome == "finish" {
            core.tavern_output_command(&conv, &epoch, &json!({"operation":"finish","generation_id":"stream","request_id":final_event["request_id"]}).to_string()).unwrap();
        }
        let result = task.await.unwrap();
        match outcome {
            "finish" => {
                result.unwrap();
                assert_eq!(receiver.recv().await.unwrap()["type"], "completed");
            }
            "cancel" => assert_eq!(
                result.unwrap_err().kind,
                crate::error::CoreErrorKind::Cancelled
            ),
            _ => assert_eq!(result.unwrap_err().code, "tavern_unsupported"),
        }
        assert!(receiver.recv().await.is_none());
        for repeated in [
            json!({"operation":"finish","generation_id":"stream","request_id":final_event["request_id"]}),
            json!({"operation":"fail","generation_id":"stream","run_id":"test-run-stream","unsupported":false}),
        ] {
            assert_eq!(
                core.tavern_output_command(&conv, &epoch, &repeated.to_string())
                    .unwrap_err()
                    .code,
                "tavern_conflict"
            );
        }
        assert!(
            !core
                .stop_tavern_generation(&conv, "stream", "test-run-stream")
                .unwrap()
        );
        drop(core);
        let storage = Storage::open(dir.path()).unwrap();
        assert!(storage.load_messages(&conv).unwrap().is_empty());
        let generations: i64 = storage
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM generations WHERE conversation_id=?1",
                [&conv],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(generations, 1);
        let state: (String,Option<String>,Option<String>) = storage.lock().unwrap().query_row(
            "SELECT status,user_message_id,assistant_message_id FROM generations WHERE conversation_id=?1",[&conv],
            |row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).unwrap();
        assert_eq!(
            state,
            (
                match outcome {
                    "finish" => "completed",
                    "cancel" => "cancelled",
                    _ => "failed",
                }
                .into(),
                None,
                None
            )
        );
        let variables = storage
            .load_tavern_variables(&conv, crate::tavern::TavernVariableScope::Chat, "reopened")
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&variables.variables_json).unwrap()["count"],
            2
        );
    }
}

#[tokio::test]
async fn stale_output_failure_cannot_cancel_a_new_run_with_the_same_generation_id() {
    let (_dir, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let start = |sender: mpsc::UnboundedSender<Value>, run_id: &'static str| {
        let core = core.clone();
        let conv = conv.clone();
        let epoch = epoch.clone();
        tokio::spawn(async move {
            let mut config = options("reused", "test");
            config.output_hook = true;
            config.run_id = run_id.into();
            core.run_tavern_generation(conv, epoch, config, Arc::new(Sink(sender)))
                .await
        })
    };
    let first = start(sender.clone(), "old-run");
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if receiver.recv().await.unwrap()["type"] == "output_finished" {
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(
        core.stop_tavern_generation(&conv, "reused", "old-run")
            .unwrap()
    );
    assert_eq!(
        first.await.unwrap().unwrap_err().kind,
        crate::error::CoreErrorKind::Cancelled
    );

    let second = start(sender, "new-run");
    let pending = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let event = receiver.recv().await.unwrap();
            if event["type"] == "output_finished" {
                break event;
            }
        }
    })
    .await
    .unwrap();
    let old_failure =
        json!({"operation":"fail","generation_id":"reused","run_id":"old-run","unsupported":false});
    assert_eq!(
        core.tavern_output_command(&conv, &epoch, &old_failure.to_string())
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert!(
        !core
            .stop_tavern_generation(&conv, "reused", "old-run")
            .unwrap()
    );
    assert!(!second.is_finished());
    core.tavern_output_command(
        &conv,
        &epoch,
        &json!({"operation":"finish","generation_id":"reused","request_id":pending["request_id"]})
            .to_string(),
    )
    .unwrap();
    second.await.unwrap().unwrap();
}

#[test]
fn output_budget_macro_uses_the_same_host_projection_as_core() {
    let (_dir, core, conv) = core();
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
    let mut change = snapshot["regexes"]["global"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["rules"] = json!([{
        "id":"budget", "findRegex":"/TOKEN/g", "replaceString":"{{maxContext}}",
        "placement":[2], "trimStrings":[], "substituteRegex":0,
    }]);
    core.storage
        .replace_tavern_regexes(
            &conv,
            serde_json::from_value(json!([change])).unwrap(),
            &epoch,
        )
        .unwrap();
    let snapshot = core.load_tavern_macro_snapshot(&conv, &epoch).unwrap();
    let result = crate::prompt::tavern_input::evaluate(
        &snapshot,
        json!({"text":"TOKEN","delta":"TOKEN","is_final":false}),
        "prepareOutput",
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(result["incremental"], "4096");
    let plan = json!({"operation":"prepare","plan":{
        "text":"TOKEN","delta":"TOKEN","is_final":false,
        "expected":[snapshot["variables"]["global"]["version"],snapshot["variables"]["chat"]["version"]],
        "result":result,
    }});
    core.tavern_output_command(&conv, &epoch, &plan.to_string())
        .unwrap();
}

#[test]
fn output_cleanup_exception_preserves_earlier_regex_effects_in_core_storage() {
    let (dir, core, conv) = core();
    let epoch = core.tavern_epoch().unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
    let mut change = snapshot["regexes"]["global"].clone();
    change.as_object_mut().unwrap().remove("epoch");
    change["rules"] = json!([
        {"id":"write","findRegex":"/TOKEN/g","replaceString":"{{incvar::count}}","placement":[2],"trimStrings":[],"substituteRegex":0},
        {"id":"invalid","findRegex":"/[/","replaceString":"","placement":[2],"trimStrings":[],"substituteRegex":0}
    ]);
    core.storage
        .replace_tavern_regexes(
            &conv,
            serde_json::from_value(json!([change])).unwrap(),
            &epoch,
        )
        .unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&conv, &epoch).unwrap();
    let input = json!({"text":"TOKEN","delta":"TOKEN","is_final":false});
    let result = crate::prompt::tavern_input::evaluate(
        &snapshot,
        input,
        "prepareOutput",
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(result["error"], "invalid_input");
    assert_eq!(result["variables"]["chat"]["count"], 1);
    assert_eq!(result["incremental"], "");
    let plan = json!({"operation":"prepare","plan":{"text":"TOKEN","delta":"TOKEN","is_final":false,
        "expected":[snapshot["variables"]["global"]["version"],snapshot["variables"]["chat"]["version"]],"result":result}});
    core.tavern_output_command(&conv, &epoch, &plan.to_string())
        .unwrap();
    drop(core);
    let storage = Storage::open(dir.path()).unwrap();
    let variables = storage
        .load_tavern_variables(&conv, crate::tavern::TavernVariableScope::Chat, "reopened")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["count"],
        1
    );
}

#[tokio::test]
async fn raw_builtin_fields_and_named_examples_reach_provider_and_eager_effects_survive_restart() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Fields","description":"D{{incvar::phase}}","personality":"P{{incvar::phase}}",
        "scenario":"C{{incvar::phase}}","mes_example":"","system_prompt":"S{{incvar::phase}}",
        "post_history_instructions":"J{{incvar::phase}}","creator_notes":"N{{incvar::phase}}",
        "first_mes":"G{{incvar::phase}}","alternate_greetings":["A{{incvar::phase}}"],"extensions":{}
    }});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, None).unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let default_order = json!([
        "world_info_before",
        "persona_description",
        "char_description",
        "char_personality",
        "scenario",
        "world_info_after",
        "dialogue_examples",
        "chat_history",
        "user_input"
    ]);
    for (index, examples) in ["", "<START>\nUser: Named example"].into_iter().enumerate() {
        let mut request = options(&format!("default-fields-{index}"), "INPUT");
        request.ordered_prompts = Some(serde_json::from_value(default_order.clone()).unwrap());
        request.preparation = serde_json::from_value(json!({"max_chat_history":0,
            "overrides":{"char_description":"OVERRIDE {{user}}","dialogue_examples":examples}}))
        .unwrap();
        let (sender, _) = mpsc::unbounded_channel();
        let result = core
            .inner
            .run_tavern_generation(
                chat.id.clone(),
                epoch.clone(),
                request,
                Arc::new(Sink(sender)),
            )
            .await;
        if index == 0 {
            result.unwrap();
            let actual: Vec<_> = captured
                .lock()
                .unwrap()
                .iter()
                .map(|m| m.parts.clone())
                .collect();
            assert_eq!(
                actual,
                ["OVERRIDE {{user}}", "P4", "C5", "INPUT"].map(|s| vec![Text(s.into())])
            );
            captured.lock().unwrap().clear();
        } else {
            result.unwrap();
            let messages = captured.lock().unwrap();
            assert_eq!(
                messages.iter().map(|m| m.parts.clone()).collect::<Vec<_>>(),
                ["OVERRIDE {{user}}", "P13", "C14", "Named example", "INPUT"]
                    .map(|s| vec![Text(s.into())])
            );
            assert_eq!(messages[3].name.as_deref(), Some("example_user"));
            assert_eq!(
                messages[3].role,
                crate::provider::CanonicalMessageRole::System
            );
        }
        let snapshot = core
            .inner
            .storage
            .load_tavern_snapshot(&chat.id, &epoch)
            .unwrap();
        let values: Value = serde_json::from_str(
            snapshot["variables"]["chat"]["variables_json"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(values["phase"], 9 * (index + 1));
        assert!(snapshot["messages"].as_array().unwrap().is_empty());
    }
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let reopened = storage.load_tavern_snapshot(&chat.id, "reopened").unwrap();
    let values: Value = serde_json::from_str(
        reopened["variables"]["chat"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(values["phase"], 18);
    assert!(storage.load_messages(&chat.id).unwrap().is_empty());
}

#[tokio::test]
async fn worldbook_settings_drive_recursive_provider_input_and_reopen() {
    use crate::{api::core::KeveraCore, provider::CanonicalMessagePart::Text};
    let directory = tempfile::tempdir().unwrap();
    let core = KeveraCore::open(directory.path().to_str().unwrap().into(), false).unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
    "name":"Recursive","first_mes":"OLD","character_book":{"name":"Recursive","entries":[
        {"id":0,"enabled":true,"constant":true,"content":"NEXT","insertion_order":200,"position":"before_char"},
        {"id":1,"enabled":true,"keys":["NEXT"],"content":"RECURSIVE {{incvar::scan}}","insertion_order":100,"position":"before_char"}
    ]}}});
    let character = core
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = core.create_character_chat(character.id, Some(0)).unwrap();
    let epoch = core.inner.tavern_epoch().unwrap();
    core.inner
        .configure_prompt_budget(Some(4096), Some(256))
        .unwrap();
    let initial = core
        .inner
        .storage
        .load_tavern_snapshot(&chat.id, &epoch)
        .unwrap();
    let command = |value: Value| {
        core.tavern_worldbook_command(chat.id.clone(), epoch.clone(), value.to_string())
            .map(|value| serde_json::from_str::<Value>(&value).unwrap())
    };
    let mut data = initial["worldbooks"]["settings"]["data"].clone();
    data["recursive"] = json!(true);
    data["context_percentage"] = json!(100);
    let saved =
        command(json!({"type":"settings","revision":"","data":data})).unwrap()["metadata"].clone();
    let before = core
        .inner
        .storage
        .load_tavern_snapshot(&chat.id, &epoch)
        .unwrap();
    assert_eq!(
        command(
            json!({"type":"settings","revision":saved["settings"]["revision"],"data":data,
        "global_revision":saved["bindings"]["global"]["revision"],"global_names":["Missing"]})
        )
        .unwrap_err()
        .code,
        "not_found"
    );
    assert_eq!(
        core.inner
            .storage
            .load_tavern_snapshot(&chat.id, &epoch)
            .unwrap(),
        before
    );
    let make_request = || {
        let mut request = options("recursive-world", "INPUT");
        request.ordered_prompts =
            Some(serde_json::from_value(json!(["world_info_before", "user_input"])).unwrap());
        request
    };
    let request = make_request();
    let context = core
        .inner
        .tavern_history_context(
            &chat.id,
            &epoch,
            "INPUT",
            request.ordered_prompts.as_deref(),
            &Default::default(),
        )
        .unwrap();
    let prepared = crate::prompt::tavern_input::evaluate_serialized(
        &context.to_string(),
        "prepareHistory",
        &CancellationToken::new(),
    )
    .unwrap();
    // A settings revision matters even when the configuration and result are identical.
    command(json!({"type":"settings","revision":saved["settings"]["revision"],"data":data}))
        .unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    core.inner.provider.lock().unwrap().instance = Arc::new(CaptureRawProvider {
        messages: captured.clone(),
    });
    let mut stale = make_request();
    stale.history_plan=Some(serde_json::from_value(json!({"transcript":context["transcript"],"expected":[context["snapshot"]["variables"]["global"]["version"],context["snapshot"]["variables"]["chat"]["version"]],"result":prepared})).unwrap());
    let (sender, _) = mpsc::unbounded_channel();
    assert_eq!(
        core.inner
            .run_tavern_generation(
                chat.id.clone(),
                epoch.clone(),
                stale,
                Arc::new(Sink(sender))
            )
            .await
            .unwrap_err()
            .code,
        "tavern_conflict"
    );
    assert!(captured.lock().unwrap().is_empty());
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(
            chat.id.clone(),
            epoch.clone(),
            make_request(),
            Arc::new(Sink(sender)),
        )
        .await
        .unwrap();
    let content: Vec<_> = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(content, vec!["RECURSIVE 1\nNEXT", "INPUT"]);
    captured.lock().unwrap().clear();
    let current = core
        .inner
        .storage
        .load_tavern_snapshot(&chat.id, &epoch)
        .unwrap();
    data["budget_cap"] = json!(1);
    let capped=command(json!({"type":"settings","revision":current["worldbooks"]["settings"]["revision"],"data":data})).unwrap()["metadata"]["settings"].clone();
    let (sender, _) = mpsc::unbounded_channel();
    core.inner
        .run_tavern_generation(chat.id.clone(), epoch, request, Arc::new(Sink(sender)))
        .await
        .unwrap();
    let content: Vec<_> = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(content, vec!["INPUT"]);
    drop(core);
    let storage = Storage::open(directory.path()).unwrap();
    let restored = storage.load_tavern_snapshot(&chat.id, "restart").unwrap();
    assert_eq!(restored["worldbooks"]["settings"], capped);
    assert_eq!(restored["messages"].as_array().unwrap().len(), 1);
    assert_eq!(restored["messages"][0]["text"], "OLD");
    let variables: Value = serde_json::from_str(
        restored["variables"]["chat"]["variables_json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(variables["scan"], 1);
}
