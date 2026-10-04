use std::{
    collections::HashSet,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use super::session::MAX_TOOL_ITERATIONS;
use super::*;
use crate::{
    api::ToolStateView,
    domain::{MessageRole, MessageStatus},
    error::CoreErrorKind,
    provider::{
        GeminiInteractionsConfig, GeminiInteractionsProvider, ProviderContinuation, ProviderEvent,
        ProviderFuture, ProviderStream,
    },
    tool::{ToolResult, ToolRunStatus},
};
use futures_util::StreamExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{mpsc, oneshot},
};

struct ChannelSink(mpsc::UnboundedSender<GenerationEvent>);

impl EventSink for ChannelSink {
    fn add(&self, event: GenerationEvent) {
        let _ = self.0.send(event);
    }

    fn add_error(&self, error: CoreError) {
        panic!("unexpected event stream error: {error:?}");
    }
}

struct SafeChannelSink {
    events: mpsc::UnboundedSender<GenerationEvent>,
    errors: Arc<Mutex<Vec<CoreError>>>,
}

/// Test-side stand-in for the Web prompt listeners. It answers the Core prompt
/// request by rewriting `data` from the projected `settings`, or leaves the
/// request unanswered when `None` is given so the caller can exercise
/// cancellation.
struct PromptSink {
    core: Arc<CoreInner>,
    conversation_id: String,
    rewrite: Option<fn(&mut serde_json::Value, &serde_json::Value)>,
}

impl tavern::TavernGenerationSink for PromptSink {
    fn add(&self, event: serde_json::Value) {
        if event["type"] != "prompt" {
            return;
        }
        let Some(rewrite) = self.rewrite else {
            return;
        };
        let core = Arc::clone(&self.core);
        let conversation_id = self.conversation_id.clone();
        let generation_id = event["generation_id"].as_str().unwrap().to_owned();
        let request_id = event["request_id"].as_str().unwrap().to_owned();
        let mut data = event["data"].clone();
        rewrite(&mut data, &event["settings"]);
        let data = data.to_string();
        // `add` is invoked from the Core session task, so the ambient runtime is
        // the same one the test drives.
        tokio::spawn(async move {
            let _ = core.tavern_prompt_hooks.complete(
                &conversation_id,
                &generation_id,
                &request_id,
                &data,
            );
        });
    }
}

fn prompt_sink(
    core: &Arc<CoreInner>,
    conversation_id: &str,
    rewrite: Option<fn(&mut serde_json::Value, &serde_json::Value)>,
) -> Arc<dyn tavern::TavernGenerationSink> {
    Arc::new(PromptSink {
        core: Arc::clone(core),
        conversation_id: conversation_id.to_owned(),
        rewrite,
    })
}

/// Accepts the prompt unchanged, carrying the original Web message references.
fn identity_prompt(data: &mut serde_json::Value, _settings: &serde_json::Value) {
    let count = data["prompt"].as_array().unwrap().len();
    data["source_indices"] = serde_json::json!((0..count).collect::<Vec<_>>());
}

impl EventSink for SafeChannelSink {
    fn add(&self, event: GenerationEvent) {
        let _ = self.events.send(event);
    }

    fn add_error(&self, error: CoreError) {
        if let Ok(mut lock) = self.errors.lock() {
            lock.push(error);
        }
    }
}

fn test_core() -> (tempfile::TempDir, Arc<CoreInner>, String) {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    (
        directory,
        Arc::new(CoreInner::new(storage).unwrap()),
        conversation_id,
    )
}

async fn run_to_completion(receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>) -> String {
    let mut text = String::new();
    loop {
        match next_event(receiver).await {
            GenerationEvent::TextDelta { delta, .. } => text.push_str(&delta),
            GenerationEvent::Completed { .. } => return text,
            _ => {}
        }
    }
}

#[tokio::test]
async fn tavern_trigger_prepares_bound_worldbook_and_regex_with_receipt_before_native_completion() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Lore","description":"","personality":"","scenario":"","first_mes":"OLD_KEY","mes_example":"",
        "extensions":{},"character_book":{"name":"TriggerLore","entries":[
            {"id":1,"keys":["MATCH_KEY"],"enabled":true,"content":"WORLD {{incvar::worldRuns}}","position":"before_char"}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&chat.id, &epoch).unwrap();
    let mut regex = snapshot["regexes"]["global"].clone();
    regex.as_object_mut().unwrap().remove("epoch");
    regex["rules"] = json!([{"id":"trigger-history","findRegex":"/OLD_KEY/","replaceString":"MATCH_KEY {{char}}","placement":[2],"promptOnly":true}]);
    core.storage
        .replace_tavern_regexes(
            &chat.id,
            serde_json::from_value(json!([regex])).unwrap(),
            &epoch,
        )
        .unwrap();
    let preview = || {
        let context = core
            .tavern_history_context(&chat.id, &epoch, "", None, &Default::default())
            .unwrap();
        let result = crate::prompt::tavern_input::evaluate_serialized(
            &context.to_string(),
            "prepareHistory",
            &CancellationToken::new(),
        )
        .unwrap();
        serde_json::from_value(json!({"transcript":context["transcript"],
            "expected":[context["snapshot"]["variables"]["global"]["version"], context["snapshot"]["variables"]["chat"]["version"]],"result":result})).unwrap()
    };
    let stale = preview();
    let variables = core
        .storage
        .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Chat, &epoch)
        .unwrap();
    core.storage
        .replace_tavern_variables(&chat.id, &variables.version, r#"{"concurrent":true}"#)
        .unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    assert_eq!(
        core.start_tavern_trigger(
            chat.id.clone(),
            epoch.clone(),
            Arc::new(ChannelSink(sender.clone())),
            prompt_sink(core, &chat.id, None),
            Some(stale),
            |_| panic!("stale plan acknowledged")
        )
        .await
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
    assert_eq!(core.storage.load_messages(&chat.id).unwrap().len(), 1);
    let plan = preview();
    let captured = Arc::new(Mutex::new(Vec::new()));
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let mut acknowledged = false;
    core.start_tavern_trigger(
        chat.id.clone(),
        epoch.clone(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, &chat.id, Some(identity_prompt)),
        Some(plan),
        |event| {
            assert_eq!(event["type"], "history_prepared");
            let snapshot = core
                .storage
                .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Chat, &epoch)
                .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&snapshot.variables_json).unwrap(),
                json!({"concurrent":true,"worldRuns":1})
            );
            assert_eq!(core.storage.load_messages(&chat.id).unwrap().len(), 1);
            assert!(captured.lock().unwrap().is_empty());
            acknowledged = true;
        },
    )
    .await
    .unwrap();
    assert!(acknowledged);
    run_to_completion(&mut receiver).await;
    let text = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("WORLD 1"), "{text}");
    assert!(text.contains("MATCH_KEY Lore"), "{text}");
    assert!(!text.contains("OLD_KEY"), "{text}");
    let before = core.storage.load_messages(&chat.id).unwrap();
    assert_eq!(before.len(), 2);
    assert_eq!(
        before[0].parts[0],
        MessagePart::Text {
            text: "OLD_KEY".into()
        }
    );
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Chat, "reopen")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["worldRuns"],
        1
    );
    assert_eq!(reopened.load_messages(&chat.id).unwrap(), before);
}

#[tokio::test]
async fn native_generation_activates_bound_worldbook_and_commits_entry_macros() {
    use serde_json::{Value, json};
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Native","description":"CARD","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "extensions":{"depth_prompt":{"prompt":"CARD_DEEP","depth":1,"role":"system"}},
        "character_book":{"name":"NativeLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"BEFORE {{incvar::nativeRuns}}","position":"before_char"},
            {"id":2,"enabled":true,"constant":true,"content":"AFTER","position":"after_char"},
            {"id":3,"enabled":true,"constant":true,"content":"DEEP_WORLD","position":"after_char","extensions":{"position":4,"depth":1}}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(texts[0], "BEFORE 1", "{texts:?}");
    assert!(texts.iter().any(|text| text == "CARD"), "{texts:?}");
    // The scan's depth group sits one message from the end, before the user turn,
    // and the card depth note keeps ST's DEPTH_PROMPT-first order.
    assert_eq!(
        &texts[texts.len() - 4..],
        ["AFTER", "OLD", "CARD_DEEP\nDEEP_WORLD", "USER_INPUT"],
        "{texts:?}"
    );
    // The scan only shapes the request: the saved chat keeps its own text.
    let saved = core.storage.load_messages(&chat.id).unwrap();
    assert_eq!(saved[0].parts[0], MessagePart::Text { text: "OLD".into() });
    assert_eq!(
        saved[1].parts[0],
        MessagePart::Text {
            text: "USER_INPUT".into()
        }
    );
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Chat, "reopen")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["nativeRuns"],
        1
    );
}

#[tokio::test]
async fn native_generation_runs_card_creator_notes_macro_effects() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    // No other field carries a macro, so the eager card pass must still reach
    // creator_notes: ST evaluates every card field for its effects.
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Notes","description":"CARD","personality":"","scenario":"","first_mes":"OLD",
        "mes_example":"","creator_notes":"NOTES {{incglobalvar::notes}}","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(
            &chat.id,
            crate::tavern::TavernVariableScope::Global,
            "reopen",
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["notes"],
        1
    );
}

#[tokio::test]
async fn legacy_creatorcomment_reaches_tavern_macros_and_native_effects() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({
        "name":"Legacy","description":"CARD","first_mes":"OLD",
        "creatorcomment":"{{incglobalvar::legacy_notes}}"
    });
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, None).unwrap();
    let snapshot: Value =
        serde_json::from_str(&api.load_tavern_snapshot(chat.id.clone()).unwrap()).unwrap();
    assert_eq!(snapshot["creator_notes"], card["creatorcomment"]);
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(
            &chat.id,
            crate::tavern::TavernVariableScope::Global,
            "reopen",
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["legacy_notes"],
        1
    );
}

#[tokio::test]
async fn native_generation_runs_unselected_card_greeting_macro_effects() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Greetings","description":"CARD","personality":"","scenario":"",
        "first_mes":"FIRST {{incglobalvar::greetings}}",
        "alternate_greetings":["ALT {{incglobalvar::greetings}}"],"extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    // No greeting is inserted into history; ST still evaluates every card field
    // for macro effects while preparing a request.
    let chat = api.create_character_chat(character.id, None).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(
            &chat.id,
            crate::tavern::TavernVariableScope::Global,
            "reopen",
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["greetings"],
        2
    );
}

#[tokio::test]
async fn imported_preset_native_generation_places_scanned_worldbook_in_its_own_slots() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Imported","description":"CARD","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "extensions":{"depth_prompt":{"prompt":"CARD_DEEP","depth":1,"role":"system"}},
        "character_book":{"name":"ImportedLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"BEFORE {{incvar::importedRuns}}","position":"before_char"},
            {"id":2,"enabled":true,"constant":true,"content":"AFTER","position":"after_char"},
            {"id":3,"enabled":true,"constant":true,"content":"DEEP_WORLD","position":"after_char","extensions":{"position":4,"depth":1}}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let prompts = json!({"name":"Worldbook preset",
    "prompts":[
        {"identifier":"main","content":"MAIN_PROMPT"},
        {"identifier":"worldInfoBefore","content":"INERT"},
        {"identifier":"worldInfoAfter","content":"INERT"},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"worldInfoBefore","enabled":true},
        {"identifier":"worldInfoAfter","enabled":true},{"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "worldbook").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&chat.id, Some(&character.id), None, &preset)
        .unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    // The preset's own slots carry the scan's blocks, and the scan's depth group
    // still reaches the chat history even though the preset layout omits it.
    assert_eq!(
        texts,
        [
            "MAIN_PROMPT",
            "BEFORE 1",
            "AFTER",
            "OLD",
            "CARD_DEEP\nDEEP_WORLD",
            "USER_INPUT"
        ]
    );
}

#[tokio::test]
async fn native_generation_rejects_unsupported_worldbook_rules_before_the_provider() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Gated","description":"CARD","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "character_book":{"name":"GatedLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"GATED","position":"before_char",
             "extensions":{"useProbability":true,"probability":50}}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    let error = loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Failed { error, .. } => break error,
            GenerationEvent::Completed { .. } => panic!("unsupported entry was silently dropped"),
            _ => {}
        }
    };
    assert_eq!(error.code, "tavern_unsupported");
    assert!(captured.lock().unwrap().is_empty());
}

#[tokio::test]
async fn native_worldbook_activation_names_the_missing_context_window() {
    use serde_json::json;
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Unbudgeted","description":"CARD","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "character_book":{"name":"UnbudgetedLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"LORE","position":"before_char"}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    let error = loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Failed { error, .. } => break error,
            GenerationEvent::Completed { .. } => panic!("unbudgeted scan was silently accepted"),
            _ => {}
        }
    };
    assert_eq!(error.code, "worldbook_context_unknown");
    assert!(
        error.debug_context.contains("context window"),
        "{:?}",
        error.debug_context
    );
}

#[tokio::test]
async fn native_preset_classic_macros_expand_and_commit_variables() {
    use serde_json::{Value, json};
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let conversation = core.storage.create_conversation("Macros").unwrap().id;
    let epoch = core.tavern_epoch().unwrap();
    let variables = core
        .storage
        .load_tavern_variables(
            &conversation,
            crate::tavern::TavernVariableScope::Chat,
            &epoch,
        )
        .unwrap();
    core.storage
        .replace_tavern_variables(&conversation, &variables.version, r#"{"mood":"calm"}"#)
        .unwrap();
    let prompts = json!({"name":"Macro preset",
    "prompts":[
        {"identifier":"main","content":"MAIN {{getvar::mood}} RUNS {{incvar::runs}}"},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "macro").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&conversation, None, None, &preset)
        .unwrap();
    // Prompt inspection renders the same fields without writing them.
    let inspected = core
        .inspect_prompt(&conversation, "USER_INPUT")
        .unwrap()
        .into_iter()
        .map(|entry| entry.content)
        .collect::<Vec<_>>();
    assert_eq!(inspected[0], "MAIN calm RUNS 1", "{inspected:?}");
    let after_preview = core
        .storage
        .load_tavern_variables(
            &conversation,
            crate::tavern::TavernVariableScope::Chat,
            &epoch,
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&after_preview.variables_json).unwrap(),
        json!({"mood":"calm"}),
        "prompt inspection must not commit macro effects"
    );
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(!texts.iter().any(|text| text.contains("{{")), "{texts:?}");
    let generation = core
        .storage
        .load_tavern_variables(
            &conversation,
            crate::tavern::TavernVariableScope::Chat,
            &epoch,
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&generation.variables_json).unwrap(),
        json!({"mood":"calm","runs":1}),
        "only the generation commits its effects"
    );
}

#[tokio::test]
async fn native_preset_renders_card_and_budget_host_macros() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Host","description":"CARD","first_mes":"HI",
        "alternate_greetings":["ALT"],
        "creator_notes":"NOTES", "character_version":"2.1",
        "extensions":{"depth_prompt":{"prompt":"DEEP","depth":1,"role":"system"}},
        "mes_example":""
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let prompts = json!({"name":"Host preset",
    "prompts":[
        {"identifier":"main","content":"HOST {{charversion}} {{char_version}} {{creatornotes}} {{chardepthprompt}} {{maxContext}} {{maxResponse}} {{maxPrompt}}"},
        {"identifier":"dialogueExamples","content":""},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"dialogueExamples","enabled":true},
        {"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "host").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&chat.id, Some(&character.id), None, &preset)
        .unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        texts
            .iter()
            .any(|text| text == "HOST 2.1 2.1 NOTES DEEP 4096 256 3840"),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|text| text.contains("{{")), "{texts:?}");
}

#[tokio::test]
async fn native_generation_exposes_worldbook_outlets_only_to_the_outlet_macro() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Outlet","description":"CARD {{outlet::main}}","first_mes":"OLD","mes_example":"",
        "character_book":{"name":"OutletLore","entries":[
            {"id":1,"enabled":true,"constant":true,"content":"BEFORE","position":"before_char"},
            {"id":2,"enabled":true,"constant":true,"content":"OUTLET_CONTENT","position":"after_char",
             "extensions":{"position":7,"outlet_name":"main"}}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let prompts = json!({"name":"Outlet preset",
    "prompts":[
        {"identifier":"main","content":"MAIN {{outlet::main}} MISSING {{outlet::absent}}"},
        {"identifier":"charDescription","content":""},
        {"identifier":"worldInfoBefore","content":""},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"charDescription","enabled":true},
        {"identifier":"worldInfoBefore","enabled":true},{"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "outlet").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&chat.id, Some(&character.id), None, &preset)
        .unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        texts
            .iter()
            .any(|text| text == "MAIN OUTLET_CONTENT MISSING "),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "CARD OUTLET_CONTENT"),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text == "BEFORE"), "{texts:?}");
    // ST exposes outlets through the macro only: the content must not also appear
    // as an injection of its own.
    let occurrences = texts
        .iter()
        .filter(|text| text.contains("OUTLET_CONTENT"))
        .count();
    assert_eq!(occurrences, 2, "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("{{")), "{texts:?}");
}

#[tokio::test]
async fn native_host_clock_and_seeded_macros_share_one_request_stamp() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    // The card field is expanded by the worldbook scan path, the module by the
    // configuration pass: both must render the same clock and the same draw.
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Clock","description":"CARD {{isotime}} {{random::alpha,beta,gamma}}","personality":"","scenario":"","first_mes":"OLD","mes_example":""
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    let prompts = json!({"name":"Clock preset",
    "prompts":[
        {"identifier":"main","content":"MAIN {{isotime}} {{random::alpha,beta,gamma}} {{isodate}}"},
        {"identifier":"charDescription","content":""},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"charDescription","enabled":true},
        {"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "clock").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&chat.id, Some(&character.id), None, &preset)
        .unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(!texts.iter().any(|text| text.contains("{{")), "{texts:?}");
    let card_text = texts.iter().find(|text| text.starts_with("CARD ")).unwrap();
    let main_text = texts.iter().find(|text| text.starts_with("MAIN ")).unwrap();
    let clock = |text: &str| text.split(' ').nth(1).unwrap().to_owned();
    let draw = |text: &str| text.split(' ').nth(2).unwrap().to_owned();
    assert_eq!(clock(card_text), clock(main_text), "one clock per request");
    assert!(
        clock(card_text).len() == 5 && clock(card_text).as_bytes()[2] == b':',
        "{card_text}"
    );
    assert_eq!(
        draw(card_text),
        draw(main_text),
        "one seeded draw per request"
    );
    assert!(
        ["alpha", "beta", "gamma"].contains(&draw(card_text).as_str()),
        "{card_text}"
    );
    let date = main_text.split(' ').nth(3).unwrap();
    assert_eq!(date.len(), 10, "{main_text}");
    assert_eq!(date.as_bytes()[4], b'-', "{main_text}");
}

#[tokio::test]
async fn native_preset_accepts_extension_metadata_and_card_depth_note() {
    use serde_json::{Value, json};
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    // No character book: the depth note decides on its own that the scan runs.
    let card = json!({
        "data":{"unrelated":"flat V1 field"},
        "name":"DepthOnly","description":"CARD","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "extensions":{"depth_prompt":{"prompt":"CARD_DEEP {{incvar::deepRuns}}","depth":1,"role":"system"}}
    });
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api
        .create_character_chat(character.id.clone(), Some(0))
        .unwrap();
    // Extension metadata such as SPreset carries no prompt dependency; the import
    // already reports it as inert, so it must not block generation.
    let prompts = json!({"name":"Metadata preset",
    "extensions":{"SPreset":{"MacroNest":true},"tavern_helper":{"scripts":[]}},
    "prompts":[
        {"identifier":"main","content":"MAIN {{getglobalvar::line}}"},
        {"identifier":"chatHistory","marker":true}
    ],
    "prompt_order":[{"character_id":100001,"order":[
        {"identifier":"main","enabled":true},{"identifier":"chatHistory","enabled":true}
    ]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "metadata").unwrap(),
            true,
        )
        .unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let globals = core
        .storage
        .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Global, &epoch)
        .unwrap();
    core.storage
        .replace_tavern_variables(&chat.id, &globals.version, r#"{"line":"FIRST"}"#)
        .unwrap();
    core.storage
        .update_conversation_profile(&chat.id, Some(&character.id), None, &preset)
        .unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        chat.id.clone(),
        "USER_INPUT".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    let texts = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(texts[0], "MAIN FIRST", "{texts:?}");
    // Depth 1 counts from the end, so the note lands after the greeting.
    assert_eq!(
        &texts[texts.len() - 3..],
        ["OLD", "CARD_DEEP 1", "USER_INPUT"],
        "{texts:?}"
    );
    drop(api);
    let reopened = Storage::open(directory.path()).unwrap();
    let variables = reopened
        .load_tavern_variables(&chat.id, crate::tavern::TavernVariableScope::Chat, "reopen")
        .unwrap();
    // The base pass reads the depth note twice, the same count ST's
    // prepareAndOverrideData produces, so a write macro there runs twice.
    assert_eq!(
        serde_json::from_str::<Value>(&variables.variables_json).unwrap()["deepRuns"],
        2
    );
}

#[tokio::test]
async fn native_preset_seeded_and_host_macros_expand_inside_one_request() {
    use serde_json::json;
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let conversation = core.storage.create_conversation("Random").unwrap().id;
    // `{{outlet::}}` is a world book dependency Kevera does not implement, so it
    // keeps failing before the provider instead of shipping a placeholder.
    for (content, unsupported) in [
        ("PICK {{random::alpha,beta,gamma}}", false),
        ("CLOCK {{time}}", false),
        ("PICKED {{pick::alpha,beta,gamma}}", false),
        ("IDLE {{idle_duration}}", true),
    ] {
        let prompts = json!({"name":"Random preset",
        "prompts":[
            {"identifier":"main","content":content},
            {"identifier":"chatHistory","marker":true}
        ],
        "prompt_order":[{"character_id":100001,"order":[
            {"identifier":"main","enabled":true},{"identifier":"chatHistory","enabled":true}
        ]}]});
        let preset = core
            .storage
            .import_st_preset(
                crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "random").unwrap(),
                true,
            )
            .unwrap();
        core.storage
            .update_conversation_profile(&conversation, None, None, &preset)
            .unwrap();
        let captured = Arc::new(Mutex::new(Vec::new()));
        core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation.clone(),
            "USER_INPUT".into(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        if unsupported {
            let error = loop {
                match next_event(&mut receiver).await {
                    GenerationEvent::Failed { error, .. } => break error,
                    GenerationEvent::Completed { .. } => {
                        panic!("{{{{idle_duration}}}} was accepted as a placeholder")
                    }
                    _ => {}
                }
            };
            assert_eq!(error.code, "tavern_unsupported");
            assert!(captured.lock().unwrap().is_empty());
            continue;
        }
        run_to_completion(&mut receiver).await;
        let first = captured
            .lock()
            .unwrap()
            .iter()
            .flat_map(|message| &message.parts)
            .filter_map(|part| match part {
                crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
                _ => None,
            })
            .next()
            .unwrap();
        assert!(!first.contains("{{"), "{first}");
        match unsupported {
            _ if first.starts_with("PICK ") => assert!(
                ["PICK alpha", "PICK beta", "PICK gamma"].contains(&first.as_str()),
                "{first}"
            ),
            _ if first.starts_with("PICKED ") => {
                assert!(
                    ["PICKED alpha", "PICKED beta", "PICKED gamma"].contains(&first.as_str()),
                    "{first}"
                );
                // {{pick}} is stable per conversation, so a second generation in
                // the same chat must choose the same item.
                captured.lock().unwrap().clear();
                let (sender, mut receiver) = mpsc::unbounded_channel();
                core.start_text_generation(
                    conversation.clone(),
                    "USER_INPUT".into(),
                    Arc::new(ChannelSink(sender)),
                )
                .unwrap();
                run_to_completion(&mut receiver).await;
                let again = captured
                    .lock()
                    .unwrap()
                    .iter()
                    .flat_map(|message| &message.parts)
                    .filter_map(|part| match part {
                        crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
                        _ => None,
                    })
                    .next()
                    .unwrap();
                assert_eq!(again, first, "{{pick}} must be stable per chat");
                continue;
            }
            _ => {
                let clock = first.trim_start_matches("CLOCK ");
                assert_eq!(clock.len(), 5, "{first}");
                assert_eq!(&clock[2..3], ":", "{first}");
            }
        }
    }
}

#[tokio::test]
async fn tavern_trigger_preserves_existing_turn_order_in_provider_request() {
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let (_directory, core, conversation) = test_core();
    let epoch = core.tavern_epoch().unwrap();
    let snapshot = core
        .storage
        .load_tavern_snapshot(&conversation, &epoch)
        .unwrap();
    core.storage.create_tavern_messages(&conversation, &epoch, snapshot["transcript"].as_str().unwrap(),
        serde_json::from_value(serde_json::json!([
            {"role":"user","message":"USER_ONE"}, {"role":"assistant","message":"ASSISTANT_ONE"},
            {"role":"assistant","message":"CANCELLED_TEXT"},
            {"role":"assistant","message":"FAILED_TEXT"},
            {"role":"assistant","message":"INTERRUPTED_TEXT"},
            {"role":"user","message":"USER_TWO"}, {"role":"assistant","message":"ASSISTANT_TWO"}
        ])).unwrap()).unwrap();
    let rows = core.storage.load_messages(&conversation).unwrap();
    for (index, status) in [(2, "cancelled"), (3, "failed"), (4, "interrupted")] {
        core.storage
            .lock()
            .unwrap()
            .execute(
                "UPDATE messages SET status=?2 WHERE id=?1",
                rusqlite::params![rows[index].id, status],
            )
            .unwrap();
    }
    let before = core.storage.load_messages(&conversation).unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        conversation.clone(),
        epoch,
        Arc::new(ChannelSink(sender)),
        prompt_sink(&core, &conversation, Some(identity_prompt)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(
        run_to_completion(&mut receiver).await,
        "Mock response: USER_TWO"
    );
    let ids: Vec<_> = captured
        .lock()
        .unwrap()
        .iter()
        .filter_map(|m| m.source_message_id.clone())
        .collect();
    assert_eq!(ids, before.iter().map(|m| m.id.clone()).collect::<Vec<_>>());
    assert_eq!(core.storage.load_messages(&conversation).unwrap().len(), 8);
}

#[tokio::test]
async fn tavern_trigger_uses_existing_user_message_waits_for_busy_and_reopens_terminal_state() {
    for cancelled in [false, true] {
        let (directory, core, conversation) = test_core();
        let epoch = core.tavern_epoch().unwrap();
        let snapshot = core
            .storage
            .load_tavern_snapshot(&conversation, &epoch)
            .unwrap();
        core.storage.create_tavern_messages(&conversation, &epoch,
            snapshot["transcript"].as_str().unwrap(),
            serde_json::from_value(serde_json::json!([{
                "role":"user", "message":"Existing user message with several chunks", "data":{"created":1}
            }])).unwrap()).unwrap();
        let before = core.storage.load_messages(&conversation).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        assert_eq!(
            core.start_tavern_trigger(
                conversation.clone(),
                "stale".into(),
                Arc::new(ChannelSink(sender.clone())),
                prompt_sink(&core, &conversation, Some(identity_prompt)),
                None,
                |_| {}
            )
            .await
            .unwrap_err()
            .code,
            "tavern_conflict"
        );
        assert_eq!(core.storage.load_messages(&conversation).unwrap().len(), 1);
        let busy = core.reserve_conversation(&conversation).unwrap();
        let runner = core.clone();
        let chat = conversation.clone();
        let task = tokio::spawn(async move {
            let hook = prompt_sink(&runner, &chat, Some(identity_prompt));
            runner
                .start_tavern_trigger(
                    chat,
                    epoch,
                    Arc::new(ChannelSink(sender)),
                    hook,
                    None,
                    |_| {},
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert!(!task.is_finished());
        assert_eq!(core.storage.load_messages(&conversation).unwrap().len(), 1);
        drop(busy);
        let generation = task.await.unwrap().unwrap();
        if cancelled {
            while !matches!(
                next_event(&mut receiver).await,
                GenerationEvent::TextDelta { .. }
            ) {}
            assert!(core.cancel_generation(&generation).unwrap());
            while !matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Cancelled { .. }
            ) {}
        } else {
            assert_eq!(
                run_to_completion(&mut receiver).await,
                "Mock response: Existing user message with several chunks"
            );
        }
        let after = core.storage.load_messages(&conversation).unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].id, before[0].id);
        assert_eq!(after[0].parts, before[0].parts);
        assert_eq!(after[1].role, MessageRole::Assistant);
        assert_eq!(
            after[1].status,
            if cancelled {
                MessageStatus::Cancelled
            } else {
                MessageStatus::Complete
            }
        );
        let row: (String, String, Option<String>) = core
            .storage
            .lock()
            .unwrap()
            .query_row(
                "SELECT kind,status,user_message_id FROM generations WHERE id=?1",
                [&generation],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "trigger".into(),
                if cancelled { "cancelled" } else { "completed" }.into(),
                None
            )
        );
        drop(core);
        let reopened = Storage::open(directory.path()).unwrap();
        let messages = reopened.load_messages(&conversation).unwrap();
        assert_eq!(messages[1].parts, after[1].parts);
        assert_eq!(messages[1].status, after[1].status);
        let snapshot = reopened
            .load_tavern_snapshot(&conversation, "reopened")
            .unwrap();
        assert_eq!(snapshot["messages"][0]["swipes_data"][0]["created"], 1);
    }
}

#[tokio::test]
async fn phase17_core_continue_appends_mock_text_to_tail() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    let first_text = run_to_completion(&mut r1).await;
    assert_eq!(first_text, "Mock response: Hello");

    let messages = core.storage.load_messages(&conv_id).unwrap();
    let a_id = messages[1].id.clone();

    let (s2, mut r2) = mpsc::unbounded_channel();
    core.continue_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s2)))
        .unwrap();
    let mut referenced_ids = HashSet::new();
    let mut continuation_text = String::new();
    loop {
        match next_event(&mut r2).await {
            GenerationEvent::Started {
                assistant_message_id,
                ..
            } => {
                referenced_ids.insert(assistant_message_id);
            }
            GenerationEvent::TextDelta {
                assistant_message_id,
                delta,
                ..
            } => {
                referenced_ids.insert(assistant_message_id);
                continuation_text.push_str(&delta);
            }
            GenerationEvent::Completed {
                assistant_message_id,
                ..
            } => {
                referenced_ids.insert(assistant_message_id);
                break;
            }
            _ => {}
        }
    }
    assert_eq!(
        referenced_ids,
        HashSet::from([a_id.clone()]),
        "continue events target the existing tail message"
    );
    assert!(
        continuation_text.starts_with("Mock response: Continue your last reply"),
        "mock echoes the synthetic instruction, got: {continuation_text}"
    );

    let messages_after = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(messages_after.len(), 2, "no new message rows");
    let parts = &messages_after[1].parts;
    let texts: Vec<&str> = parts
        .iter()
        .filter_map(|p| match p {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        vec!["Mock response: Hello", continuation_text.as_str()],
        "continuation is appended after the original text"
    );
}

#[tokio::test]
async fn phase17_cancelled_continue_keeps_streamed_text() {
    struct StreamingUntilCancelled;
    impl Provider for StreamingUntilCancelled {
        fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
            Box::pin(async {
                Ok(Box::pin(
                    futures_util::stream::iter(vec![ProviderEvent::TextDelta("PART_TWO".into())])
                        .chain(futures_util::stream::pending()),
                ) as ProviderStream)
            })
        }
    }

    let (_dir, core, conv_id) = test_core();
    let (first_sender, mut first_receiver) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(first_sender)),
    )
    .unwrap();
    run_to_completion(&mut first_receiver).await;
    let assistant_id = core.storage.load_messages(&conv_id).unwrap()[1].id.clone();
    core.provider.lock().unwrap().instance = Arc::new(StreamingUntilCancelled);

    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .continue_generation(
            conv_id.clone(),
            assistant_id.clone(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::TextDelta { .. }
        ) {
            break;
        }
    }
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Cancelled { .. }
        ) {
            break;
        }
    }
    let messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        vec![
            MessagePart::Text {
                text: "Mock response: Hello".into()
            },
            MessagePart::Text {
                text: "PART_TWO".into()
            },
        ]
    );
}

#[tokio::test]
async fn phase17_core_impersonate_streams_draft_without_persisting() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    run_to_completion(&mut r1).await;
    let before = core.storage.load_messages(&conv_id).unwrap().len();

    let (s2, mut r2) = mpsc::unbounded_channel();
    core.impersonate_next_user_message(conv_id.clone(), Arc::new(ChannelSink(s2)))
        .unwrap();
    let mut draft_text = String::new();
    loop {
        match next_event(&mut r2).await {
            GenerationEvent::TextDelta {
                assistant_message_id,
                delta,
                ..
            } => {
                assert!(
                    assistant_message_id.is_empty(),
                    "impersonate events carry no message id"
                );
                draft_text.push_str(&delta);
            }
            GenerationEvent::Completed {
                assistant_message_id,
                ..
            } => {
                assert!(assistant_message_id.is_empty());
                break;
            }
            _ => {}
        }
    }
    assert!(
        draft_text.starts_with("Mock response: Draft the next message"),
        "mock echoes the impersonate instruction, got: {draft_text}"
    );

    let after = core.storage.load_messages(&conv_id).unwrap().len();
    assert_eq!(after, before, "impersonate persists no message rows");
}

#[tokio::test]
async fn phase17_core_select_variant_and_busy_guard() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    run_to_completion(&mut r1).await;

    let (s2, mut r2) = mpsc::unbounded_channel();
    core.regenerate_assistant(
        conv_id.clone(),
        core.storage.load_messages(&conv_id).unwrap()[1].id.clone(),
        Arc::new(ChannelSink(s2)),
    )
    .unwrap();
    run_to_completion(&mut r2).await;

    let messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(messages.len(), 2, "visible transcript stays one reply");

    // Browse back to the first variant via the Core entry.
    let first_variant_id = {
        let connection = core.storage.lock().unwrap();
        connection
            .query_row(
                "SELECT id FROM messages
                 WHERE conversation_id = ?1 AND variant_group_id IS NOT NULL
                 ORDER BY position ASC LIMIT 1",
                [&conv_id],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
    };
    core.select_variant(&conv_id, &first_variant_id).unwrap();
    let visible = core.storage.load_messages(&conv_id).unwrap();
    let texts: Vec<&str> = visible[1]
        .parts
        .iter()
        .filter_map(|p| match p {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        vec!["Mock response: Hello"],
        "switching restores the archived variant"
    );

    // Browsing is blocked while a generation is active.
    let (s3, _r3) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "/delay busy".into(),
        vec![],
        Arc::new(ChannelSink(s3)),
    )
    .unwrap();
    let error = core
        .select_variant(&conv_id, &first_variant_id)
        .unwrap_err();
    assert_eq!(error.code, "conversation_busy");
}

async fn next_event(receiver: &mut mpsc::UnboundedReceiver<GenerationEvent>) -> GenerationEvent {
    tokio::time::timeout(std::time::Duration::from_secs(2), receiver.recv())
        .await
        .expect("generation timed out")
        .expect("event stream ended before terminal event")
}

struct TestResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    chunks: Vec<(Duration, Vec<u8>)>,
}

struct TestServer {
    base_url: String,
    request: oneshot::Receiver<String>,
    client_closed: oneshot::Receiver<bool>,
}

struct SequenceTestServer {
    base_url: String,
    requests: mpsc::UnboundedReceiver<String>,
}

async fn test_server(response: TestResponse) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (request_sender, request) = oneshot::channel();
    let (closed_sender, client_closed) = oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let raw_request = read_http_request(&mut socket).await;
        let _ = request_sender.send(raw_request);
        let body_length = response
            .chunks
            .iter()
            .map(|(_, chunk)| chunk.len())
            .sum::<usize>();
        let headers = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            response.status, response.reason, response.content_type, body_length
        );
        if socket.write_all(headers.as_bytes()).await.is_err() {
            let _ = closed_sender.send(true);
            return;
        }
        let (mut reader, mut writer) = tokio::io::split(socket);
        let mut probe = [0_u8; 1];
        for (delay, chunk) in response.chunks {
            tokio::select! {
                result = reader.read(&mut probe) => {
                    let _ = closed_sender.send(matches!(result, Ok(0) | Err(_)));
                    return;
                }
                () = tokio::time::sleep(delay) => {}
            }
            if writer.write_all(&chunk).await.is_err() {
                let _ = closed_sender.send(true);
                return;
            }
            let _ = writer.flush().await;
        }
        let _ = writer.shutdown().await;
        let _ = closed_sender.send(false);
    });
    TestServer {
        base_url: format!("http://{address}/v1"),
        request,
        client_closed,
    }
}

async fn sequence_test_server(responses: Vec<TestResponse>) -> SequenceTestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (request_sender, requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        for response in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let raw_request = read_http_request(&mut socket).await;
            request_sender.send(raw_request).unwrap();
            let body_length = response
                .chunks
                .iter()
                .map(|(_, chunk)| chunk.len())
                .sum::<usize>();
            let headers = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.status, response.reason, response.content_type, body_length
            );
            socket.write_all(headers.as_bytes()).await.unwrap();
            for (delay, chunk) in response.chunks {
                tokio::time::sleep(delay).await;
                socket.write_all(&chunk).await.unwrap();
                socket.flush().await.unwrap();
            }
            socket.shutdown().await.unwrap();
        }
    });
    SequenceTestServer {
        base_url: format!("http://{address}/v1"),
        requests,
    }
}

fn request_json(raw_request: &str) -> serde_json::Value {
    let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 2048];
    loop {
        let read = socket.read(&mut buffer).await.unwrap();
        assert!(read > 0, "client closed before request completed");
        bytes.extend_from_slice(&buffer[..read]);
        let Some(header_end) = bytes.windows(4).position(|item| item == b"\r\n\r\n") else {
            assert!(
                bytes.len() < 64 * 1024,
                "test request headers were too large"
            );
            continue;
        };
        let body_start = header_end + 4;
        let headers = String::from_utf8_lossy(&bytes[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        if bytes.len() >= body_start + content_length {
            bytes.truncate(body_start + content_length);
            return String::from_utf8(bytes).unwrap();
        }
    }
}

fn configure_network(core: &CoreInner, base_url: String) {
    core.configure_open_ai_compatible(
        base_url,
        "test-secret".to_owned(),
        "test-model".to_owned(),
        true,
    )
    .unwrap();
}

fn configure_gemini_test(core: &CoreInner, base_url: String) {
    let base_url = base_url.strip_suffix("/v1").unwrap_or(&base_url);
    let instance = GeminiInteractionsProvider::new_with_base_url(
        GeminiInteractionsConfig {
            api_key: "test-gemini-secret".to_owned(),
            model: "test-gemini".to_owned(),
            reasoning_effort: None,
            allow_insecure_http: true,
        },
        base_url,
    )
    .unwrap();
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(instance),
        summary: ProviderSummary {
            kind: ProviderKind::Gemini,
            base_url: None,
            model: "test-gemini".to_owned(),
        },
    };
}

fn gemini_success(answer: &str, signature: Option<&str>) -> Vec<u8> {
    let thought = signature.map_or_else(String::new, |signature| {
        format!(
            concat!(
                "event: step.start\n",
                "data: {{\"index\":0,\"step\":{{\"type\":\"thought\"}},\"event_type\":\"step.start\"}}\n\n",
                "event: step.delta\n",
                "data: {{\"index\":0,\"delta\":{{\"signature\":\"{signature}\",\"type\":\"thought_signature\"}},\"event_type\":\"step.delta\"}}\n\n",
                "event: step.stop\n",
                "data: {{\"index\":0,\"event_type\":\"step.stop\"}}\n\n"
            ),
            signature = signature,
        )
    });
    let output_index = usize::from(signature.is_some());
    format!(
        concat!(
            "event: interaction.created\n",
            "data: {{\"interaction\":{{\"status\":\"in_progress\"}},\"event_type\":\"interaction.created\"}}\n\n",
            "{thought}",
            "event: step.start\n",
            "data: {{\"index\":{output_index},\"step\":{{\"type\":\"model_output\"}},\"event_type\":\"step.start\"}}\n\n",
            "event: step.delta\n",
            "data: {{\"index\":{output_index},\"delta\":{{\"text\":{answer_json},\"type\":\"text\"}},\"event_type\":\"step.delta\"}}\n\n",
            "event: step.stop\n",
            "data: {{\"index\":{output_index},\"event_type\":\"step.stop\"}}\n\n",
            "event: interaction.completed\n",
            "data: {{\"interaction\":{{\"status\":\"completed\",\"usage\":{{\"total_input_tokens\":2,\"total_output_tokens\":3,\"total_tokens\":5}}}},\"event_type\":\"interaction.completed\"}}\n\n"
        ),
        thought = thought,
        output_index = output_index,
        answer_json = serde_json::to_string(answer).unwrap(),
    )
    .into_bytes()
}

fn success_tail() -> Vec<u8> {
    concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"!\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}\n\n",
        "data: [DONE]\n\n"
    )
    .as_bytes()
    .to_vec()
}

fn openai_tool_turn(calls: &[(&str, &str, serde_json::Value)]) -> Vec<u8> {
    let tool_calls = calls
        .iter()
        .enumerate()
        .map(|(index, (id, name, arguments))| {
            serde_json::json!({
                "index": index,
                "id": id,
                "type": "function",
                "function": {
                    "name": name,
                    "arguments": serde_json::to_string(arguments).unwrap(),
                },
            })
        })
        .collect::<Vec<_>>();
    format!(
        concat!(
            "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":{tool_calls}}},\"finish_reason\":\"tool_calls\"}}]}}\n\n",
            "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}}}\n\n",
            "data: [DONE]\n\n"
        ),
        tool_calls = serde_json::to_string(&tool_calls).unwrap(),
    )
    .into_bytes()
}

fn openai_success(answer: &str) -> Vec<u8> {
    format!(
        concat!(
            "data: {{\"choices\":[{{\"delta\":{{\"content\":{answer}}},\"finish_reason\":null}}]}}\n\n",
            "data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n",
            "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":3,\"completion_tokens\":4,\"total_tokens\":7}}}}\n\n",
            "data: [DONE]\n\n"
        ),
        answer = serde_json::to_string(answer).unwrap(),
    )
    .into_bytes()
}

fn gemini_tool_turn(
    call_id: &str,
    name: &str,
    arguments: &serde_json::Value,
    signature: &str,
) -> Vec<u8> {
    let arguments = serde_json::to_string(arguments).unwrap();
    let split = arguments.len() / 2;
    let (first, second) = arguments.split_at(split);
    format!(
        concat!(
            "data: {{\"interaction\":{{\"status\":\"in_progress\"}},\"event_type\":\"interaction.created\"}}\n\n",
            "data: {{\"index\":0,\"step\":{{\"type\":\"thought\"}},\"event_type\":\"step.start\"}}\n\n",
            "data: {{\"index\":0,\"delta\":{{\"signature\":{signature},\"type\":\"thought_signature\"}},\"event_type\":\"step.delta\"}}\n\n",
            "data: {{\"index\":0,\"event_type\":\"step.stop\"}}\n\n",
            "data: {{\"index\":1,\"step\":{{\"id\":{call_id},\"name\":{name},\"type\":\"function_call\"}},\"event_type\":\"step.start\"}}\n\n",
            "data: {{\"index\":1,\"delta\":{{\"type\":\"arguments_delta\",\"arguments\":{first}}},\"event_type\":\"step.delta\"}}\n\n",
            "data: {{\"index\":1,\"delta\":{{\"type\":\"arguments_delta\",\"arguments\":{second}}},\"event_type\":\"step.delta\"}}\n\n",
            "data: {{\"index\":1,\"event_type\":\"step.stop\"}}\n\n",
            "data: {{\"interaction\":{{\"status\":\"requires_action\",\"usage\":{{\"total_input_tokens\":2,\"total_output_tokens\":1,\"total_tokens\":3}}}},\"event_type\":\"interaction.requires_action\"}}\n\n"
        ),
        signature = serde_json::to_string(signature).unwrap(),
        call_id = serde_json::to_string(call_id).unwrap(),
        name = serde_json::to_string(name).unwrap(),
        first = serde_json::to_string(first).unwrap(),
        second = serde_json::to_string(second).unwrap(),
    )
    .into_bytes()
}

struct EndlessToolProvider(AtomicUsize);

impl Provider for EndlessToolProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        let index = self.0.fetch_add(1, Ordering::SeqCst);
        let event = ProviderEvent::ToolCallsRequested {
            calls: vec![crate::tool::ToolCall {
                id: format!("loop-{index}"),
                name: "echo".to_owned(),
                arguments: serde_json::json!({"text": index.to_string()}),
            }],
            continuation: None,
        };
        Box::pin(async move { Ok(Box::pin(futures_util::stream::iter([event])) as ProviderStream) })
    }
}

#[tokio::test]
async fn success_is_persisted_before_completed_event() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "hello".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        vec![MessagePart::Text {
            text: "Mock response: hello".to_owned()
        }]
    );
}

#[test]
fn real_prompt_preparation_excludes_private_parts_and_keeps_current_user_once() {
    let (_directory, core, conversation_id) = test_core();
    let started = core
        .storage
        .start_generation(&conversation_id, "earlier user", &[], "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[
                MessagePart::NativeReasoning {
                    text: "SECRET_CHAIN".to_owned(),
                },
                MessagePart::TaggedDraft {
                    text: "PRIVATE_DRAFT".to_owned(),
                },
                MessagePart::ToolCall {
                    call: crate::tool::ToolCall {
                        id: "call-1".to_owned(),
                        name: "echo".to_owned(),
                        arguments: serde_json::json!({"schema_marker": "TOOL_INPUT"}),
                    },
                },
                MessagePart::ToolResult {
                    call_id: "call-1".to_owned(),
                    name: "echo".to_owned(),
                    result: ToolResult::Success {
                        output: serde_json::json!({"schema_marker": "TOOL_OUTPUT"}),
                        attachments: Vec::new(),
                    },
                },
                MessagePart::Text {
                    text: "FINAL".to_owned(),
                },
            ],
            None,
        )
        .unwrap();

    let assembly = core
        .assemble_prompt(&conversation_id, "current user", None)
        .unwrap();
    let rendered = assembly
        .inspection
        .iter()
        .map(|entry| entry.content.as_str())
        .collect::<Vec<_>>();
    assert!(rendered.contains(&"earlier user"));
    assert!(rendered.contains(&"FINAL"));
    assert_eq!(
        rendered
            .iter()
            .filter(|content| **content == "current user")
            .count(),
        1
    );
    assert!(rendered.iter().all(|content| {
        !content.contains("SECRET_CHAIN")
            && !content.contains("PRIVATE_DRAFT")
            && !content.contains("TOOL_INPUT")
            && !content.contains("TOOL_OUTPUT")
    }));
}

#[test]
fn provider_switch_does_not_change_prompt_assembly() {
    let (_directory, core, conversation_id) = test_core();
    let mock = core
        .assemble_prompt(&conversation_id, "same input", None)
        .unwrap()
        .messages;
    core.configure_open_ai_compatible(
        "https://example.com/v1".to_owned(),
        "test-secret".to_owned(),
        "openai-model".to_owned(),
        false,
    )
    .unwrap();
    let openai = core
        .assemble_prompt(&conversation_id, "same input", None)
        .unwrap()
        .messages;
    core.configure_gemini("test-secret".to_owned(), "gemini-model".to_owned())
        .unwrap();
    let gemini = core
        .assemble_prompt(&conversation_id, "same input", None)
        .unwrap()
        .messages;

    assert_eq!(mock, openai);
    assert_eq!(openai, gemini);
}

#[test]
fn prompt_inspection_matches_generation_input_normalization() {
    let (_directory, core, conversation_id) = test_core();
    let inspection = core
        .inspect_prompt(&conversation_id, "  current user  ")
        .unwrap();

    assert_eq!(inspection.last().unwrap().content, "current user");
}

#[test]
fn production_core_has_no_debug_tools() {
    let directory = tempfile::tempdir().unwrap();
    let core =
        CoreInner::new_with_debug_tools(Storage::open(directory.path()).unwrap(), false).unwrap();
    assert!(
        !core
            .tool_runtime
            .definitions()
            .iter()
            .any(|d| d.name == "echo")
    );
}

#[tokio::test]
async fn cancellation_stops_and_persists_partial_response() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "a response with several chunks".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::TextDelta { .. }
        ) {
            break;
        }
    }
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Cancelled { .. }
        ) {
            break;
        }
    }
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
    assert!(!messages[1].parts.is_empty());
}

#[tokio::test]
async fn provider_failure_is_structured_and_persisted() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "/fail".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let error = loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            break error;
        }
    };
    assert_eq!(error.kind, crate::error::CoreErrorKind::Provider);
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Failed);
    assert!(matches!(messages[1].parts[0], MessagePart::Error { .. }));
}

#[tokio::test]
async fn provider_eof_is_protocol_failure_not_cancellation() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "/eof".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let error = loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            break error;
        }
    };
    assert_eq!(error.kind, crate::error::CoreErrorKind::Protocol);
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Failed);
}

#[tokio::test]
async fn cancel_works_before_started_is_consumed() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "one two three".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    assert!(core.cancel_generation(&generation_id).unwrap());

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Cancelled { .. }
        ) {
            break;
        }
    }
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
}

#[tokio::test]
async fn native_reasoning_stays_separate_from_final_text() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "/reason demo".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert!(matches!(
        messages[1].parts.as_slice(),
        [
            MessagePart::NativeReasoning { .. },
            MessagePart::Text { .. }
        ]
    ));
}

#[tokio::test]
async fn dropping_core_releases_ownership_and_recovery_marks_interrupted() {
    let (directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "one two three four five six seven eight nine ten".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    assert!(matches!(
        next_event(&mut receiver).await,
        GenerationEvent::Started { .. }
    ));

    let weak_core = Arc::downgrade(&core);
    drop(core);
    assert!(weak_core.upgrade().is_none());

    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Interrupted);
}

#[tokio::test]
async fn openai_request_and_streaming_protocol_reach_canonical_events() {
    let reasoning =
        b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think \"},\"finish_reason\":null}]}\r\n\r\n"
            .to_vec();
    let text_event =
        "data: {\"choices\":[{\"delta\":{\"content\":\"你好🙂\"},\"finish_reason\":null}]}\n\n"
            .as_bytes()
            .to_vec();
    let utf8_start = text_event.iter().position(|byte| *byte >= 0x80).unwrap();
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![
            (Duration::ZERO, reasoning),
            (
                Duration::from_millis(5),
                text_event[..utf8_start + 1].to_vec(),
            ),
            (
                Duration::from_millis(5),
                text_event[utf8_start + 1..].to_vec(),
            ),
            (Duration::from_millis(5), success_tail()),
        ],
    })
    .await;
    let TestServer {
        base_url,
        request,
        client_closed,
    } = server;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "hello".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let mut saw_usage = false;
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::UsageUpdated {
                input_tokens,
                output_tokens,
                total_tokens,
                ..
            } => {
                assert_eq!(
                    (input_tokens, output_tokens, total_tokens),
                    (Some(3), Some(4), Some(7))
                );
                saw_usage = true;
            }
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
            _ => {}
        }
    }
    assert!(saw_usage);
    let raw_request = request.await.unwrap();
    assert!(raw_request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    assert!(
        raw_request
            .to_ascii_lowercase()
            .contains("authorization: bearer test-secret\r\n")
    );
    assert!(
        raw_request
            .to_ascii_lowercase()
            .contains("content-type: application/json\r\n")
    );
    assert!(
        raw_request
            .to_ascii_lowercase()
            .contains("accept: text/event-stream\r\n")
    );
    let (_, body) = raw_request.split_once("\r\n\r\n").unwrap();
    let json: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(json["model"], "test-model");
    assert_eq!(json["stream"], true);
    assert_eq!(json["messages"][0]["role"], "system");
    assert_eq!(
        json["messages"][0]["content"],
        "You are a helpful assistant."
    );
    assert_eq!(json["messages"][1]["role"], "user");
    assert_eq!(json["messages"][1]["content"], "hello");
    assert!(!client_closed.await.unwrap());

    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        [
            MessagePart::NativeReasoning {
                text: "think ".to_owned()
            },
            MessagePart::Text {
                text: "你好🙂!".to_owned()
            }
        ]
    );
}

#[tokio::test]
async fn duplicate_openai_tool_ids_fail_before_any_tool_execution() {
    let server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[
                    ("duplicate", "echo", serde_json::json!({"text": "first"})),
                    ("duplicate", "echo", serde_json::json!({"text": "second"})),
                ]),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, openai_success("done"))],
        },
    ])
    .await;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let terminal = loop {
        let event = next_event(&mut receiver).await;
        if matches!(
            event,
            GenerationEvent::Completed { .. } | GenerationEvent::Failed { .. }
        ) {
            break event;
        }
    };
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert!(runs.is_empty(), "ambiguous calls executed: {runs:?}");
    assert!(
        matches!(terminal, GenerationEvent::Failed { error, .. } if error.kind == CoreErrorKind::Protocol)
    );
}

#[tokio::test]
async fn openai_tool_loop_uses_one_runtime_and_accumulates_usage() {
    let mut server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[(
                    "call-openai-1",
                    "echo",
                    serde_json::json!({"text": "hello"}),
                )]),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, openai_success("phase6-openai-ok"))],
        },
    ])
    .await;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let mut events = Vec::new();
    loop {
        let event = next_event(&mut receiver).await;
        let terminal = matches!(event, GenerationEvent::Completed { .. });
        events.push(event);
        if terminal {
            break;
        }
    }

    assert!(matches!(
        events
            .iter()
            .rev()
            .find(|event| matches!(event, GenerationEvent::UsageUpdated { .. })),
        Some(GenerationEvent::UsageUpdated {
            input_tokens: Some(5),
            output_tokens: Some(5),
            total_tokens: Some(10),
            ..
        })
    ));
    let first = request_json(&server.requests.recv().await.unwrap());
    assert_eq!(first["tools"][0]["function"]["name"], "echo");
    assert!(first["messages"].as_array().unwrap().iter().all(|message| {
        !message["content"]
            .as_str()
            .unwrap_or_default()
            .contains("Echo text for deterministic tool-runtime tests")
    }));
    let second = request_json(&server.requests.recv().await.unwrap());
    assert_eq!(second["messages"][2]["role"], "assistant");
    assert_eq!(
        second["messages"][2]["tool_calls"][0]["id"],
        "call-openai-1"
    );
    assert_eq!(second["messages"][3]["role"], "tool");
    assert_eq!(second["messages"][3]["tool_call_id"], "call-openai-1");

    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Completed);
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert!(matches!(
        messages[1].parts.last(),
        Some(MessagePart::Text { text }) if text == "phase6-openai-ok"
    ));
}

#[tokio::test]
async fn gemini_tool_loop_replays_function_result_and_survives_restart() {
    let mut server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_tool_turn(
                    "call-gemini-1",
                    "echo",
                    &serde_json::json!({"text": "hello"}),
                    "sig-tool-1",
                ),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, gemini_success("phase6-gemini-ok", None))],
        },
    ])
    .await;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    let core = Arc::new(CoreInner::new(storage).unwrap());
    configure_gemini_test(&core, server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let mut last_usage = None;
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::UsageUpdated {
                input_tokens,
                output_tokens,
                total_tokens,
                ..
            } => last_usage = Some((input_tokens, output_tokens, total_tokens)),
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
            _ => {}
        }
    }
    assert_eq!(last_usage, Some((Some(4), Some(4), Some(8))));
    let first = request_json(&server.requests.recv().await.unwrap());
    assert_eq!(first["tools"][0]["name"], "echo");
    assert_eq!(first["store"], false);
    let second = request_json(&server.requests.recv().await.unwrap());
    assert_eq!(second["store"], false);
    let function_call = second["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["type"] == "function_call")
        .unwrap();
    assert_eq!(function_call["id"], "call-gemini-1");
    let function_result = second["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["type"] == "function_result")
        .unwrap();
    assert_eq!(function_result["call_id"], "call-gemini-1");
    assert_eq!(function_result["name"], "echo");
    assert!(second.to_string().contains("sig-tool-1"));

    drop(core);
    let reopened = Storage::open(directory.path()).unwrap();
    let runs = reopened.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Completed);
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert!(matches!(
        messages[1].parts.last(),
        Some(MessagePart::Text { text }) if text == "phase6-gemini-ok"
    ));
    let continuations = reopened
        .load_provider_continuations(&conversation_id, "gemini_interactions")
        .unwrap();
    assert_eq!(continuations.len(), 1);
    assert!(continuations[0].payload.contains("sig-tool-1"));
    assert!(
        continuations[0].payload.contains("function_result"),
        "the opaque continuation must retain the tool result for future turns"
    );
}

#[tokio::test]
async fn cancellation_during_tool_marks_run_cancelled_without_late_completion() {
    let (_directory, core, conversation_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "/tool delay".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::ToolStateUpdated {
                status: ToolStateView::Running,
                ..
            }
        ) {
            break;
        }
    }
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Cancelled { .. } => break,
            GenerationEvent::Completed { .. }
            | GenerationEvent::ToolStateUpdated {
                status: ToolStateView::Completed,
                ..
            } => panic!("cancelled tool emitted completion"),
            _ => {}
        }
    }
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Cancelled);
    assert_eq!(
        core.storage.load_messages(&conversation_id).unwrap()[1].status,
        MessageStatus::Cancelled
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    while let Ok(event) = receiver.try_recv() {
        assert!(!matches!(
            event,
            GenerationEvent::Completed { .. }
                | GenerationEvent::ToolStateUpdated {
                    status: ToolStateView::Completed,
                    ..
                }
        ));
    }
}

#[tokio::test]
async fn openai_and_gemini_share_one_connected_mcp_tool_registration() {
    let mcp_server = crate::mcp::tests::spawn_server(false).await;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let openai_conversation = storage.create_conversation("OpenAI MCP").unwrap().id;
    let gemini_conversation = storage.create_conversation("Gemini MCP").unwrap().id;
    let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
    let mcp_srv = crate::storage::mcp_servers::McpServerRow {
        id: "test-mcp".to_owned(),
        display_name: "Test MCP".to_owned(),
        server_url: mcp_server.url.clone(),
        allow_insecure_http: true,
        enabled: true,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
    };
    core.storage.insert_mcp_server(&mcp_srv).unwrap();
    core.mcp_manager
        .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
        .await;
    core.connect_mcp_server("test-mcp").await.unwrap();
    assert_eq!(
        core.tool_runtime
            .definitions()
            .iter()
            .filter(|definition| definition.name == "echo")
            .count(),
        1
    );

    let mut openai = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[(
                    "call-phase6b-openai",
                    "echo",
                    serde_json::json!({"text": "shared"}),
                )]),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, openai_success("phase6b-openai-ok"))],
        },
    ])
    .await;
    configure_network(&core, openai.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        openai_conversation,
        "use remote echo".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => {
                panic!("unexpected OpenAI MCP failure: {error:?}")
            }
            _ => {}
        }
    }
    let _ = openai.requests.recv().await.unwrap();
    let openai_continuation = request_json(&openai.requests.recv().await.unwrap());
    assert!(openai_continuation.to_string().contains("shared"));

    let mut gemini = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_tool_turn(
                    "call-phase6b-gemini",
                    "echo",
                    &serde_json::json!({"text": "shared"}),
                    "sig-phase6b",
                ),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, gemini_success("phase6b-gemini-ok", None))],
        },
    ])
    .await;
    configure_gemini_test(&core, gemini.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        gemini_conversation,
        "use remote echo".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => {
                panic!("unexpected Gemini MCP failure: {error:?}")
            }
            _ => {}
        }
    }
    let _ = gemini.requests.recv().await.unwrap();
    let gemini_continuation = request_json(&gemini.requests.recv().await.unwrap());
    assert!(gemini_continuation.to_string().contains("shared"));
    assert_eq!(core.mcp_manager.list_status().await[0].tool_count, 5);
}

#[tokio::test]
async fn mcp_tool_error_continues_but_protocol_error_is_fatal() {
    let mcp_server = crate::mcp::tests::spawn_server(false).await;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let tool_error_conversation = storage.create_conversation("Tool error").unwrap().id;
    let protocol_error_conversation = storage.create_conversation("Protocol error").unwrap().id;
    let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
    let mcp_srv = crate::storage::mcp_servers::McpServerRow {
        id: "test-mcp".to_owned(),
        display_name: "Test MCP".to_owned(),
        server_url: mcp_server.url.clone(),
        allow_insecure_http: true,
        enabled: true,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
    };
    core.storage.insert_mcp_server(&mcp_srv).unwrap();
    core.mcp_manager
        .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
        .await;
    core.connect_mcp_server("test-mcp").await.unwrap();

    let mut tool_error_provider = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[("call-tool-error", "tool_error", serde_json::json!({}))]),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, openai_success("recovered-from-tool-error"))],
        },
    ])
    .await;
    configure_network(&core, tool_error_provider.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            tool_error_conversation,
            "call a failing tool".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => {
                panic!("tool-level MCP failure ended generation: {error:?}")
            }
            _ => {}
        }
    }
    let _ = tool_error_provider.requests.recv().await.unwrap();
    let continuation = request_json(&tool_error_provider.requests.recv().await.unwrap());
    assert!(continuation.to_string().contains("invalid query"));
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs[0].status, ToolRunStatus::Failed);
    assert!(matches!(runs[0].result, Some(ToolResult::Failure { .. })));

    let protocol_error_provider = sequence_test_server(vec![TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(
            Duration::ZERO,
            openai_tool_turn(&[(
                "call-protocol-error",
                "protocol_error",
                serde_json::json!({}),
            )]),
        )],
    }])
    .await;
    configure_network(&core, protocol_error_provider.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            protocol_error_conversation,
            "call a broken tool".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let error = loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            break error;
        }
    };
    assert_eq!(error.kind, crate::error::CoreErrorKind::Tool);
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs[0].status, ToolRunStatus::Failed);
    assert!(runs[0].result.is_none());
}

#[tokio::test]
async fn cancelling_an_mcp_call_never_sends_a_late_provider_continuation() {
    let mcp_server = crate::mcp::tests::spawn_server(false).await;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Cancel MCP").unwrap().id;
    let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
    let mcp_srv = crate::storage::mcp_servers::McpServerRow {
        id: "test-mcp".to_owned(),
        display_name: "Test MCP".to_owned(),
        server_url: mcp_server.url.clone(),
        allow_insecure_http: true,
        enabled: true,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
    };
    core.storage.insert_mcp_server(&mcp_srv).unwrap();
    core.mcp_manager
        .apply_config_change("test-mcp", Some(&mcp_srv), &core.tool_runtime)
        .await;
    core.connect_mcp_server("test-mcp").await.unwrap();
    let mut provider = sequence_test_server(vec![TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(
            Duration::ZERO,
            openai_tool_turn(&[("call-delay", "delay", serde_json::json!({}))]),
        )],
    }])
    .await;
    configure_network(&core, provider.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "wait remotely".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::ToolStateUpdated {
                status: ToolStateView::Running,
                ..
            }
        ) {
            break;
        }
    }
    mcp_server.delay_started.notified().await;
    // Repeated connection must preserve the pending remote request, and a
    // second call must be able to reach the same server while it is waiting.
    core.connect_mcp_server("test-mcp").await.unwrap();
    let echo = core
        .tool_runtime
        .execute(
            &crate::tool::ToolCall {
                id: "parallel-echo".to_owned(),
                name: "echo".to_owned(),
                arguments: serde_json::json!({"text": "parallel"}),
            },
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(
        echo,
        crate::tool::ToolExecution::Result(ToolResult::Success { .. })
    ));
    assert_eq!(
        core.storage.load_tool_runs(&generation_id).unwrap()[0].status,
        ToolRunStatus::Running
    );
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Cancelled { .. } => break,
            GenerationEvent::Completed { .. } => {
                panic!("cancelled MCP generation completed")
            }
            _ => {}
        }
    }
    assert_eq!(
        core.storage.load_tool_runs(&generation_id).unwrap()[0].status,
        ToolRunStatus::Cancelled
    );
    assert_eq!(
        core.storage.load_messages(&conversation_id).unwrap()[1].status,
        MessageStatus::Cancelled
    );
    let _ = provider.requests.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(provider.requests.try_recv().is_err());
    while let Ok(event) = receiver.try_recv() {
        assert!(!matches!(event, GenerationEvent::Completed { .. }));
    }
}

#[tokio::test]
async fn mock_tool_result_is_scoped_to_the_current_generation() {
    let (_directory, core, conversation_id) = test_core();
    for expected in ["first", "second"] {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            format!("/tool echo {expected}"),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        loop {
            if matches!(
                next_event(&mut receiver).await,
                GenerationEvent::Completed { .. }
            ) {
                break;
            }
        }
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert!(matches!(
            messages.last().unwrap().parts.last(),
            Some(MessagePart::Text { text }) if text == &format!("Mock tool response: {expected}")
        ));
    }
}

#[tokio::test]
async fn execution_failure_stops_generation_for_both_provider_adapters() {
    for (gemini, tool_name, arguments) in [
        (
            false,
            "echo",
            serde_json::json!({"text": "hello", "fail": true}),
        ),
        (
            true,
            "echo",
            serde_json::json!({"text": "hello", "fail": true}),
        ),
    ] {
        let body = if gemini {
            gemini_tool_turn("call-fail", tool_name, &arguments, "sig-fail")
        } else {
            openai_tool_turn(&[("call-fail", tool_name, arguments)])
        };
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, body)],
        })
        .await;
        let (_directory, core, conversation_id) = test_core();
        if gemini {
            configure_gemini_test(&core, server.base_url);
        } else {
            configure_network(&core, server.base_url);
        }
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "use tool".to_owned(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let error = loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Failed { error, .. } => break error,
                GenerationEvent::Completed { .. } => panic!("failing tool completed"),
                _ => {}
            }
        };
        assert_eq!(error.kind, CoreErrorKind::Tool);
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Failed);
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Failed
        );
    }
}

#[tokio::test]
async fn unknown_and_invalid_tool_calls_return_failure_to_model() {
    for (gemini, tool_name, arguments) in [
        (false, "missing", serde_json::json!({})),
        (false, "echo", serde_json::json!({})),
        (true, "missing", serde_json::json!({})),
        (true, "echo", serde_json::json!({})),
    ] {
        let tool_turn = if gemini {
            gemini_tool_turn("call-fail", tool_name, &arguments, "sig-fail")
        } else {
            openai_tool_turn(&[("call-fail", tool_name, arguments)])
        };
        let mut server = sequence_test_server(vec![
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(Duration::ZERO, tool_turn)],
            },
            TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: vec![(
                    Duration::ZERO,
                    if gemini {
                        gemini_success("recovered", None)
                    } else {
                        openai_success("recovered")
                    },
                )],
            },
        ])
        .await;
        let (_directory, core, conversation_id) = test_core();
        if gemini {
            configure_gemini_test(&core, server.base_url);
        } else {
            configure_network(&core, server.base_url);
        }
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation_id = core
            .start_text_generation(
                conversation_id.clone(),
                "use tool".into(),
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
                _ => {}
            }
        }
        let runs = core.storage.load_tool_runs(&generation_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, ToolRunStatus::Failed);
        assert!(matches!(runs[0].result, Some(ToolResult::Failure { .. })));
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Complete
        );
        let _ = server.requests.recv().await.unwrap();
        let continuation = request_json(&server.requests.recv().await.unwrap());
        assert!(continuation.to_string().contains("call-fail"));
    }
}

#[tokio::test]
async fn multiple_calls_execute_serially_and_persist_independent_runs() {
    let mut server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[
                    ("call-a", "echo", serde_json::json!({"text": "A"})),
                    ("call-b", "echo", serde_json::json!({"text": "B"})),
                ]),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, openai_success("both-done"))],
        },
    ])
    .await;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "use two tools".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let mut states = Vec::new();
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::ToolStateUpdated {
                tool_name, status, ..
            } => states.push((tool_name, status)),
            GenerationEvent::Completed { .. } => break,
            GenerationEvent::Failed { error, .. } => panic!("unexpected failure: {error:?}"),
            _ => {}
        }
    }
    assert_eq!(
        states,
        [
            ("echo".to_owned(), ToolStateView::Running),
            ("echo".to_owned(), ToolStateView::Completed),
            ("echo".to_owned(), ToolStateView::Running),
            ("echo".to_owned(), ToolStateView::Completed),
        ]
    );
    assert_eq!(
        core.storage.load_tool_runs(&generation_id).unwrap().len(),
        2
    );
    let _first = server.requests.recv().await.unwrap();
    let second = request_json(&server.requests.recv().await.unwrap());
    assert_eq!(second["messages"][0]["role"], "system");
    assert_eq!(second["messages"][1]["role"], "user");
    assert_eq!(
        second["messages"][2]["tool_calls"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn tool_loop_limit_is_structured_and_stops_before_ninth_execution() {
    let (_directory, core, conversation_id) = test_core();
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(EndlessToolProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "endless-tools".to_owned(),
        },
    };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "loop".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let error = loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            break error;
        }
    };
    assert_eq!(error.kind, CoreErrorKind::Tool);
    assert!(error.debug_context.contains("ToolLoopLimitExceeded"));
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), MAX_TOOL_ITERATIONS);
    assert!(
        runs.iter()
            .all(|run| run.status == ToolRunStatus::Completed)
    );
}

#[tokio::test]
async fn provider_failure_after_tool_success_keeps_completed_tool_run() {
    let server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                openai_tool_turn(&[(
                    "call-before-failure",
                    "echo",
                    serde_json::json!({"text": "done"}),
                )]),
            )],
        },
        TestResponse {
            status: 500,
            reason: "Internal Server Error",
            content_type: "application/json",
            chunks: vec![(
                Duration::ZERO,
                br#"{"error":{"message":"continuation failed"}}"#.to_vec(),
            )],
        },
    ])
    .await;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    let error = loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            break error;
        }
    };
    assert_eq!(error.kind, CoreErrorKind::Provider);
    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Completed);
}

#[tokio::test]
async fn tool_running_persistence_failure_does_not_leave_requested_run() {
    let (_directory, core, conversation_id) = test_core();
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(EndlessToolProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "tool-write-failure".to_owned(),
        },
    };
    {
        let connection = core.storage.lock().unwrap();
        connection
            .execute_batch(
                "CREATE TRIGGER fail_tool_running
                 BEFORE UPDATE OF status ON tool_runs
                 WHEN NEW.status = 'running'
                 BEGIN
                   SELECT RAISE(ABORT, 'injected running transition failure');
                 END;",
            )
            .unwrap();
    }

    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Failed { .. }
        ) {
            break;
        }
    }

    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Failed);
}

#[tokio::test]
async fn tool_result_persistence_failure_does_not_leave_running_run() {
    let (_directory, core, conversation_id) = test_core();
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(EndlessToolProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "tool-result-write-failure".to_owned(),
        },
    };
    {
        let connection = core.storage.lock().unwrap();
        connection
            .execute_batch(
                "CREATE TRIGGER fail_completed_tool_result
                 BEFORE UPDATE OF status ON tool_runs
                 WHEN NEW.status = 'completed'
                 BEGIN
                   SELECT RAISE(ABORT, 'injected result persistence failure');
                 END;",
            )
            .unwrap();
    }

    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id,
            "use echo".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Failed { .. }
        ) {
            break;
        }
    }

    let runs = core.storage.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, ToolRunStatus::Failed);
}

#[tokio::test]
async fn openai_http_statuses_are_structured_and_persisted() {
    for (status, reason, expected) in [
        (401, "Unauthorized", CoreErrorKind::Authentication),
        (429, "Too Many Requests", CoreErrorKind::RateLimit),
        (500, "Internal Server Error", CoreErrorKind::Provider),
        (502, "Bad Gateway", CoreErrorKind::Provider),
        (503, "Service Unavailable", CoreErrorKind::Provider),
    ] {
        let body = if status == 502 {
            b"<html>proxy failure</html>".to_vec()
        } else {
            format!("{{\"error\":{{\"message\":\"status {status}\"}}}}").into_bytes()
        };
        let server = test_server(TestResponse {
            status,
            reason,
            content_type: if status == 502 {
                "text/html"
            } else {
                "application/json"
            },
            chunks: vec![(Duration::ZERO, body)],
        })
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(
            error.kind, expected,
            "unexpected category for HTTP {status}"
        );
        assert!(error.debug_context.len() < 9 * 1024);
        let messages = core.storage.load_messages(&conversation_id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
    }
}

#[tokio::test]
async fn malformed_json_eof_and_invalid_tool_calls_fail_explicitly() {
    for (body, expected) in [
        (
            b"data: {\"choices\":\n\n".to_vec(),
            CoreErrorKind::Protocol,
        ),
        (
            b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"},\"finish_reason\":null}]}\n\n"
                .to_vec(),
            CoreErrorKind::Protocol,
        ),
        (
            b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"call-1\"}]},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n"
                .to_vec(),
            CoreErrorKind::Protocol,
        ),
        (b"data: [DONE]\n\n".to_vec(), CoreErrorKind::Protocol),
    ] {
        let server = test_server(TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, body)],
        })
        .await;
        let (_directory, core, conversation_id) = test_core();
        configure_network(&core, server.base_url);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        let error = loop {
            if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
                break error;
            }
        };
        assert_eq!(error.kind, expected);
        assert_eq!(
            core.storage.load_messages(&conversation_id).unwrap()[1].status,
            MessageStatus::Failed
        );
    }
}

#[tokio::test]
async fn network_cancel_before_first_event_aborts_http_and_persists_terminal_state() {
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(Duration::from_secs(5), success_tail())],
    })
    .await;
    let TestServer {
        base_url,
        request,
        client_closed,
    } = server;
    let (directory, core, conversation_id) = test_core();
    configure_network(&core, base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    request.await.unwrap();
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Cancelled { .. } => break,
            GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                panic!("cancelled generation emitted content or completion")
            }
            _ => {}
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(2), client_closed)
            .await
            .unwrap()
            .unwrap()
    );
    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
    assert!(messages[1].parts.is_empty());
}

#[tokio::test]
async fn network_mid_stream_cancel_keeps_partial_content_without_completion() {
    let first =
        b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"},\"finish_reason\":null}]}\n\n"
            .to_vec();
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![
            (Duration::ZERO, first),
            (Duration::from_secs(5), success_tail()),
        ],
    })
    .await;
    let TestServer {
        base_url,
        request: _,
        client_closed,
    } = server;
    let (_directory, core, conversation_id) = test_core();
    configure_network(&core, base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::TextDelta { .. }
        ) {
            break;
        }
    }
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Cancelled { .. } => break,
            GenerationEvent::Completed { .. } => panic!("cancelled stream completed"),
            _ => {}
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(2), client_closed)
            .await
            .unwrap()
            .unwrap()
    );
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
    assert_eq!(
        messages[1].parts,
        [MessagePart::Text {
            text: "hello".to_owned()
        }]
    );
}

#[tokio::test]
async fn gemini_request_continuation_survives_restart_and_is_resubmitted() {
    let first_server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(
            Duration::ZERO,
            gemini_success("first answer", Some("sig-1")),
        )],
    })
    .await;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    let core = Arc::new(CoreInner::new(storage).unwrap());
    configure_gemini_test(&core, first_server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "first question".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
    let first_request = first_server.request.await.unwrap();
    assert!(first_request.starts_with("POST /v1beta/interactions HTTP/1.1\r\n"));
    assert!(
        first_request
            .to_ascii_lowercase()
            .contains("x-goog-api-key: test-gemini-secret\r\n")
    );
    let (_, first_body) = first_request.split_once("\r\n\r\n").unwrap();
    let first_json: serde_json::Value = serde_json::from_str(first_body).unwrap();
    assert_eq!(first_json["stream"], true);
    assert_eq!(first_json["store"], false);
    assert_eq!(first_json["input"][0]["type"], "user_input");
    assert_eq!(
        core.storage
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap()
            .len(),
        1
    );
    drop(core);

    let second_server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(Duration::ZERO, gemini_success("second answer", None))],
    })
    .await;
    let reopened = Arc::new(CoreInner::new(Storage::open(directory.path()).unwrap()).unwrap());
    configure_gemini_test(&reopened, second_server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    reopened
        .start_text_generation(
            conversation_id.clone(),
            "second question".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
    let second_request = second_server.request.await.unwrap();
    let (_, second_body) = second_request.split_once("\r\n\r\n").unwrap();
    let second_json: serde_json::Value = serde_json::from_str(second_body).unwrap();
    assert_eq!(second_json["input"][0]["type"], "user_input");
    assert_eq!(second_json["input"][1]["type"], "thought");
    assert_eq!(second_json["input"][1]["signature"], "sig-1");
    assert_eq!(second_json["input"][2]["type"], "model_output");
    assert_eq!(second_json["input"][3]["type"], "user_input");
}

#[tokio::test]
async fn gemini_continuation_never_reaches_openai_request() {
    let gemini_server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(
            Duration::ZERO,
            gemini_success("answer", Some("private-sig")),
        )],
    })
    .await;
    let (_directory, core, conversation_id) = test_core();
    configure_gemini_test(&core, gemini_server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "first".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }

    let openai_server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(Duration::ZERO, success_tail())],
    })
    .await;
    configure_network(&core, openai_server.base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id,
        "second".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
    let request = openai_server.request.await.unwrap();
    assert!(!request.contains("private-sig"));
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    let json: serde_json::Value = serde_json::from_str(body).unwrap();
    let messages = json["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["role"], "user");
    assert_eq!(messages[2]["role"], "assistant");
    assert_eq!(messages[3]["role"], "user");
}

#[tokio::test]
async fn gemini_mid_stream_cancel_drops_http_without_persisting_continuation() {
    let partial = concat!(
        "data: {\"interaction\":{\"status\":\"in_progress\"},\"event_type\":\"interaction.created\"}\n\n",
        "data: {\"index\":0,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
        "data: {\"index\":0,\"delta\":{\"text\":\"partial\",\"type\":\"text\"},\"event_type\":\"step.delta\"}\n\n"
    )
    .as_bytes()
    .to_vec();
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![
            (Duration::ZERO, partial),
            (Duration::from_secs(5), gemini_success("late", None)),
        ],
    })
    .await;
    let TestServer {
        base_url,
        request: _,
        client_closed,
    } = server;
    let (_directory, core, conversation_id) = test_core();
    configure_gemini_test(&core, base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "question".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::TextDelta { .. }
        ) {
            break;
        }
    }
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Cancelled { .. }
        ) {
            break;
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(2), client_closed)
            .await
            .unwrap()
            .unwrap()
    );
    assert!(
        core.storage
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap()
            .is_empty()
    );
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
    assert_eq!(
        messages[1].parts,
        [MessagePart::Text {
            text: "partial".to_owned()
        }]
    );
}

#[tokio::test]
async fn gemini_cancel_before_first_event_drops_http_cleanly() {
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(Duration::from_secs(5), gemini_success("late", None))],
    })
    .await;
    let TestServer {
        base_url,
        request,
        client_closed,
    } = server;
    let (_directory, core, conversation_id) = test_core();
    configure_gemini_test(&core, base_url);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conversation_id.clone(),
            "question".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
    request.await.unwrap();
    assert!(core.cancel_generation(&generation_id).unwrap());
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::Cancelled { .. } => break,
            GenerationEvent::TextDelta { .. } | GenerationEvent::Completed { .. } => {
                panic!("cancelled Gemini request emitted content or completion")
            }
            _ => {}
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(2), client_closed)
            .await
            .unwrap()
            .unwrap()
    );
    assert!(
        core.storage
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        core.storage.load_messages(&conversation_id).unwrap()[1].status,
        MessageStatus::Cancelled
    );
}

#[tokio::test]
async fn mock_provider_deterministic_image_counting_and_followup() {
    let (directory, core, conversation_id) = test_core();
    let src_png = directory.path().join("fixture.png");
    std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_generation(
        conversation_id.clone(),
        "first look".to_owned(),
        vec![src_png.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let mut turn1_text = String::new();
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::TextDelta { delta, .. } => turn1_text.push_str(&delta),
            GenerationEvent::Completed { .. } => break,
            _ => {}
        }
    }
    assert_eq!(turn1_text, "Mock received 1 image: first look");

    // Turn 2 follow up without re-attaching image
    let (sender2, mut receiver2) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "follow up question".to_owned(),
        Arc::new(ChannelSink(sender2)),
    )
    .unwrap();

    let mut turn2_text = String::new();
    loop {
        match next_event(&mut receiver2).await {
            GenerationEvent::TextDelta { delta, .. } => turn2_text.push_str(&delta),
            GenerationEvent::Completed { .. } => break,
            _ => {}
        }
    }
    // Historical image from Turn 1 must still be counted in canonical context!
    assert_eq!(turn2_text, "Mock received 1 image: follow up question");
}

#[tokio::test]
async fn openai_vision_roundtrip_with_fake_server() {
    let server = test_server(TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![
            (Duration::ZERO, b"data: {\"choices\":[{\"delta\":{\"content\":\"saw photo\"},\"finish_reason\":null}]}\n\n".to_vec()),
            (Duration::from_millis(5), success_tail()),
        ],
    })
    .await;
    let TestServer {
        base_url,
        request,
        client_closed: _,
    } = server;

    let (directory, core, conversation_id) = test_core();
    configure_network(&core, base_url);

    let src_png = directory.path().join("photo.png");
    std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_generation(
        conversation_id.clone(),
        "What is this?".to_owned(),
        vec![src_png.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let req_body = request.await.unwrap();
    let body_json = request_json(&req_body);
    assert_eq!(body_json["stream"], true);

    let messages = body_json["messages"].as_array().unwrap();
    // System message + User message
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["role"], "user");

    let content_parts = messages[1]["content"].as_array().unwrap();
    assert_eq!(content_parts[0]["type"], "text");
    assert_eq!(content_parts[0]["text"], "What is this?");
    assert_eq!(content_parts[1]["type"], "image_url");

    let url = content_parts[1]["image_url"]["url"].as_str().unwrap();
    assert!(url.starts_with("data:image/png;base64,"));
    let base64_payload = url.strip_prefix("data:image/png;base64,").unwrap();
    use base64::prelude::{BASE64_STANDARD, Engine};
    let decoded = BASE64_STANDARD.decode(base64_payload).unwrap();
    assert_eq!(decoded, crate::asset::tests::MIN_PNG);

    // Await generation complete
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }

    // Safety check 1: Prompt preview does NOT contain data:image/ or base64
    let preview = core.inspect_prompt(&conversation_id, "").unwrap();
    for entry in &preview {
        assert!(!entry.content.contains("data:image/"));
        assert!(!entry.content.contains(base64_payload));
        if entry.content.contains("[Image]") {
            assert!(entry.content.contains("mime: image/png"));
        }
    }

    // Safety check 2: SQLite verification
    let db_messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(db_messages.len(), 2);
    let user_msg = &db_messages[0];
    assert_eq!(user_msg.parts.len(), 2);
    assert!(matches!(user_msg.parts[0], MessagePart::Text { ref text } if text == "What is this?"));
    assert!(
        matches!(user_msg.parts[1], MessagePart::Image { ref mime_type, .. } if mime_type == "image/png")
    );

    let continuations = core
        .storage
        .load_provider_continuations(&conversation_id, "openai_compatible")
        .unwrap();
    assert!(continuations.is_empty());
}

#[tokio::test]
async fn gemini_vision_and_restart_continuity_with_fake_server() {
    let mut server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("turn 1 answer", Some("sig-turn1")),
            )],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(
                Duration::ZERO,
                gemini_success("turn 2 answer", Some("sig-turn2")),
            )],
        },
    ])
    .await;

    let (directory, core, conversation_id) = test_core();
    configure_gemini_test(&core, server.base_url.clone());

    let src_jpg = directory.path().join("photo.jpg");
    std::fs::write(&src_jpg, crate::asset::tests::MIN_JPEG).unwrap();

    // Round 1: user text + image
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_generation(
        conversation_id.clone(),
        "Describe the scene".to_owned(),
        vec![src_jpg.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let raw1 = server.requests.recv().await.unwrap();
    let json1 = request_json(&raw1);
    assert_eq!(json1["stream"], true);
    assert_eq!(json1["store"], false);
    let user_content1 = json1["input"][0]["content"].as_array().unwrap();
    assert_eq!(user_content1[0]["type"], "text");
    assert_eq!(user_content1[0]["text"], "Describe the scene");
    assert_eq!(user_content1[1]["type"], "image");
    assert_eq!(user_content1[1]["mime_type"], "image/jpeg");
    let base64_data = user_content1[1]["data"].as_str().unwrap();
    use base64::prelude::{BASE64_STANDARD, Engine};
    let decoded = BASE64_STANDARD.decode(base64_data).unwrap();
    assert_eq!(decoded, crate::asset::tests::MIN_JPEG);

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }

    // Verify continuation saved, but has NO image
    let continuations = core
        .storage
        .load_provider_continuations(&conversation_id, "gemini_interactions")
        .unwrap();
    assert_eq!(continuations.len(), 1);
    assert!(!continuations[0].payload.contains(base64_data));
    assert!(!continuations[0].payload.contains("image"));

    // Close Core, reopen storage
    drop(core);
    let reopened_storage = Storage::open(directory.path()).unwrap();
    let core2 = Arc::new(CoreInner::new(reopened_storage).unwrap());
    configure_gemini_test(&core2, server.base_url);

    // Round 2: follow-up text only
    let (sender2, mut receiver2) = mpsc::unbounded_channel();
    core2
        .start_text_generation(
            conversation_id.clone(),
            "what about the tree on the left?".to_owned(),
            Arc::new(ChannelSink(sender2)),
        )
        .unwrap();

    let raw2 = server.requests.recv().await.unwrap();
    let json2 = request_json(&raw2);
    let input2 = json2["input"].as_array().unwrap();

    // Must have:
    // 1. Historical UserInput (Round 1 text + image)
    // 2. Continued Assistant steps (Thought + ModelOutput)
    // 3. New UserInput (Round 2 text)
    assert_eq!(input2[0]["type"], "user_input");
    assert_eq!(input2[0]["content"][1]["type"], "image");
    assert_eq!(input2[0]["content"][1]["data"], base64_data);

    assert_eq!(input2[1]["type"], "thought");
    assert_eq!(input2[1]["signature"], "sig-turn1");
    assert_eq!(input2[2]["type"], "model_output");

    assert_eq!(input2[3]["type"], "user_input");
    assert_eq!(
        input2[3]["content"][0]["text"],
        "what about the tree on the left?"
    );

    loop {
        if matches!(
            next_event(&mut receiver2).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
}

#[tokio::test]
async fn vision_tool_loop_preserves_images_across_turns() {
    let calls = [("call-vision-1", "echo", serde_json::json!({"text": "done"}))];
    let tool_turn = openai_tool_turn(&calls);
    let final_turn = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Final answer after echo.\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n"
    )
    .as_bytes()
    .to_vec();

    let mut server = sequence_test_server(vec![
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, tool_turn)],
        },
        TestResponse {
            status: 200,
            reason: "OK",
            content_type: "text/event-stream",
            chunks: vec![(Duration::ZERO, final_turn)],
        },
    ])
    .await;

    let (directory, core, conversation_id) = test_core();
    configure_network(&core, server.base_url);

    let src_png = directory.path().join("photo.png");
    std::fs::write(&src_png, crate::asset::tests::MIN_PNG).unwrap();

    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_generation(
        conversation_id.clone(),
        "/tool echo".to_owned(),
        vec![src_png.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();

    let req1_raw = server.requests.recv().await.unwrap();
    let req1_json = request_json(&req1_raw);
    let user_content1 = req1_json["messages"][1]["content"].as_array().unwrap();
    assert_eq!(user_content1[1]["type"], "image_url");

    let req2_raw = server.requests.recv().await.unwrap();
    let req2_json = request_json(&req2_raw);
    let user_content2 = req2_json["messages"][1]["content"].as_array().unwrap();
    // Request #2 in the tool loop MUST still contain the image!
    assert_eq!(user_content2[1]["type"], "image_url");

    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Completed { .. }
        ) {
            break;
        }
    }
}

#[tokio::test]
async fn edit_user_middle_and_regenerate_truncates_downstream_causal_chain() {
    let (_dir, core, conv_id) = test_core();

    // Turn 1: U1, A1
    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U1".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // Turn 2: U2, A2
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U2".into(),
        vec![],
        Arc::new(ChannelSink(s2)),
    )
    .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

    // Turn 3: U3, A3
    let (s3, mut r3) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U3".into(),
        vec![],
        Arc::new(ChannelSink(s3)),
    )
    .unwrap();
    while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}

    let messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(messages.len(), 6);
    let u2_id = messages[2].id.clone();
    let old_a2_id = messages[3].id.clone();

    // Edit U2 and regenerate
    let (s_edit, mut r_edit) = mpsc::unbounded_channel();
    core.edit_user_message_and_regenerate(
        conv_id.clone(),
        u2_id.clone(),
        "U2_edited".into(),
        vec![],
        vec![],
        Arc::new(ChannelSink(s_edit)),
    )
    .unwrap();
    while !matches!(
        next_event(&mut r_edit).await,
        GenerationEvent::Completed { .. }
    ) {}

    let new_messages = core.storage.load_messages(&conv_id).unwrap();
    // Should have U1 (0), A1 (1), U2_edited (2), A2_new (3)
    assert_eq!(new_messages.len(), 4);
    assert_eq!(new_messages[0].role, MessageRole::User);
    assert_eq!(new_messages[1].role, MessageRole::Assistant);
    assert_eq!(new_messages[2].role, MessageRole::User);
    assert_eq!(new_messages[2].id, u2_id);
    match &new_messages[2].parts[0] {
        MessagePart::Text { text } => assert_eq!(text, "U2_edited"),
        other => panic!("expected text part, got {:?}", other),
    }
    assert_eq!(new_messages[3].role, MessageRole::Assistant);
    assert_ne!(
        new_messages[3].id, old_a2_id,
        "must have a new assistant message id"
    );
    assert_eq!(new_messages[3].status, MessageStatus::Complete);
}

#[tokio::test]
async fn edit_user_without_regenerate_truncates_and_updates_content() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U1".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    let messages = core.storage.load_messages(&conv_id).unwrap();
    let u1_id = messages[0].id.clone();

    core.edit_user_message(
        conv_id.clone(),
        u1_id.clone(),
        "U1_updated".into(),
        vec![],
        vec![],
    )
    .unwrap();

    let remaining = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, u1_id);
    match &remaining[0].parts[0] {
        MessagePart::Text { text } => assert_eq!(text, "U1_updated"),
        other => panic!("expected text part, got {:?}", other),
    }
}

#[tokio::test]
async fn edit_assistant_message_rewrites_continued_reply_in_place() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    run_to_completion(&mut r1).await;
    let a1_id = core.storage.load_messages(&conv_id).unwrap()[1].id.clone();

    let (s2, mut r2) = mpsc::unbounded_channel();
    core.continue_generation(conv_id.clone(), a1_id.clone(), Arc::new(ChannelSink(s2)))
        .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
    let continued = core.storage.load_messages(&conv_id).unwrap();
    let text_parts = continued[1]
        .parts
        .iter()
        .filter(|part| matches!(part, MessagePart::Text { .. }))
        .count();
    assert!(text_parts > 1, "continue should append a text part");

    let (s3, mut r3) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Next".into(),
        vec![],
        Arc::new(ChannelSink(s3)),
    )
    .unwrap();
    run_to_completion(&mut r3).await;

    core.edit_assistant_message(conv_id.clone(), a1_id.clone(), "Edited reply".into())
        .unwrap();

    let messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(messages.len(), 4, "editing a reply must not truncate");
    assert_eq!(messages[1].id, a1_id);
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        vec![MessagePart::Text {
            text: "Edited reply".into()
        }]
    );
}

#[tokio::test]
async fn regenerate_assistant_replaces_response_and_uses_latest_prompt_config() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    let messages = core.storage.load_messages(&conv_id).unwrap();
    let old_a_id = messages[1].id.clone();

    // Bind character (Captain) to the conversation
    let character = core
        .storage
        .create_character("Captain", "You are a pirate captain.")
        .unwrap();
    let preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();
    core.update_conversation_profile(&conv_id, Some(&character.id), None, &preset_id)
        .unwrap();

    // Regenerate assistant
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.regenerate_assistant(conv_id.clone(), old_a_id.clone(), Arc::new(ChannelSink(s2)))
        .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

    let new_messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(new_messages.len(), 2);
    assert_eq!(new_messages[0].role, MessageRole::User);
    assert_eq!(new_messages[1].role, MessageRole::Assistant);
    assert_ne!(new_messages[1].id, old_a_id);

    // Verify that Prompt Inspection uses the latest Character Captain
    let inspection = core.inspect_prompt(&conv_id, "").unwrap();
    assert!(
        inspection
            .iter()
            .any(|entry| entry.content == "You are a pirate captain.")
    );
}

#[tokio::test]
async fn retry_failed_and_interrupted_generation() {
    let (_dir, core, conv_id) = test_core();

    // Start generation and simulate failure
    let (s1, mut r1) = mpsc::unbounded_channel();
    let gen_id = core
        .start_generation(
            conv_id.clone(),
            "Fail turn".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    let messages = core.storage.load_messages(&conv_id).unwrap();
    let a_id = messages[1].id.clone();

    // Mark as failed in storage
    let error = CoreError::provider("Simulated failure");
    core.storage
        .finish_generation(
            &gen_id,
            &a_id,
            GenerationStatus::Failed,
            &[MessagePart::Error {
                kind: "provider".into(),
                message: "Simulated failure".into(),
            }],
            Some(&error),
        )
        .unwrap();

    // Retry failed generation
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.retry_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s2)))
        .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

    let retried_messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(retried_messages.len(), 2);
    assert_eq!(retried_messages[1].status, MessageStatus::Complete);
    assert_ne!(retried_messages[1].id, a_id);

    // Now test retry on an interrupted generation (e.g. after restart)
    let interrupted_a_id = retried_messages[1].id.clone();
    core.storage
        .finish_generation(
            "interrupted-gen",
            &interrupted_a_id,
            GenerationStatus::Interrupted,
            &[MessagePart::Error {
                kind: "interrupted".into(),
                message: "interrupted".into(),
            }],
            None,
        )
        .unwrap();

    // Retry interrupted generation
    let (s3, mut r3) = mpsc::unbounded_channel();
    core.retry_generation(
        conv_id.clone(),
        interrupted_a_id.clone(),
        Arc::new(ChannelSink(s3)),
    )
    .unwrap();
    while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}

    let post_retry_messages = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(post_retry_messages.len(), 2);
    assert_eq!(post_retry_messages[1].status, MessageStatus::Complete);
}

#[tokio::test]
async fn active_generation_busy_guard_blocks_all_mutations() {
    let server = sequence_test_server(vec![TestResponse {
        status: 200,
        reason: "OK",
        content_type: "text/event-stream",
        chunks: vec![(
            Duration::from_millis(500),
            b"data: {\"choices\":[{\"delta\":{\"content\":\"slow\"}}]}\n\n".to_vec(),
        )],
    }])
    .await;

    let (_dir, core, conv_id) = test_core();
    configure_network(&core, server.base_url);

    let (s1, _r1) = mpsc::unbounded_channel();
    let generation_id = core
        .start_generation(
            conv_id.clone(),
            "Active prompt".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

    let messages = core.storage.load_messages(&conv_id).unwrap();
    let u_id = messages[0].id.clone();
    let a_id = messages[1].id.clone();

    // All mutations on this active conversation MUST return ConversationBusy!
    let err_edit = core.edit_user_message(
        conv_id.clone(),
        u_id.clone(),
        "new text".into(),
        vec![],
        vec![],
    );
    assert_eq!(err_edit.unwrap_err().kind, CoreErrorKind::ConversationBusy);

    let (s_err, _) = mpsc::unbounded_channel();
    let err_regen =
        core.regenerate_assistant(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s_err)));
    assert_eq!(err_regen.unwrap_err().kind, CoreErrorKind::ConversationBusy);

    let (s_err2, _) = mpsc::unbounded_channel();
    let err_retry =
        core.retry_generation(conv_id.clone(), a_id.clone(), Arc::new(ChannelSink(s_err2)));
    assert_eq!(err_retry.unwrap_err().kind, CoreErrorKind::ConversationBusy);

    let err_del = core.delete_message_and_subsequent(&conv_id, &u_id);
    assert_eq!(err_del.unwrap_err().kind, CoreErrorKind::ConversationBusy);

    // Cancel the generation so clean up happens
    core.cancel_generation(&generation_id).unwrap();
}

#[tokio::test]
async fn gemini_continuation_invalidation_on_regenerate_and_edit() {
    let (_dir, core, conv_id) = test_core();

    // Turn 1
    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U1".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}
    let msgs1 = core.storage.load_messages(&conv_id).unwrap();
    let a1_id = msgs1[1].id.clone();

    // Commit fake Gemini continuation for A1
    let cont1 = ProviderContinuation {
        owner_message_id: a1_id.clone(),
        provider: "gemini_interactions".into(),
        model: "gemini-2.5-flash".into(),
        schema_version: 1,
        payload: "sig1".into(),
    };
    core.storage
        .finish_generation_with_continuation(
            "gen-1",
            &a1_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A1".into() }],
            None,
            Some(&cont1),
            None,
        )
        .unwrap();

    // Turn 2
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U2".into(),
        vec![],
        Arc::new(ChannelSink(s2)),
    )
    .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
    let msgs2 = core.storage.load_messages(&conv_id).unwrap();
    let a2_id = msgs2[3].id.clone();

    // Commit fake Gemini continuation for A2
    let cont2 = ProviderContinuation {
        owner_message_id: a2_id.clone(),
        provider: "gemini_interactions".into(),
        model: "gemini-2.5-flash".into(),
        schema_version: 1,
        payload: "sig2".into(),
    };
    core.storage
        .finish_generation_with_continuation(
            "gen-2",
            &a2_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A2".into() }],
            None,
            Some(&cont2),
            None,
        )
        .unwrap();

    // Verify both continuations exist
    let continuations = core
        .storage
        .load_provider_continuations(&conv_id, "gemini_interactions")
        .unwrap();
    assert_eq!(continuations.len(), 2);
    assert_eq!(continuations[0].payload, "sig1");
    assert_eq!(continuations[1].payload, "sig2");

    // Regenerate A2:
    // sig1 must remain, sig2 must be deleted!
    let (s_regen, mut r_regen) = mpsc::unbounded_channel();
    core.regenerate_assistant(
        conv_id.clone(),
        a2_id.clone(),
        Arc::new(ChannelSink(s_regen)),
    )
    .unwrap();
    while !matches!(
        next_event(&mut r_regen).await,
        GenerationEvent::Completed { .. }
    ) {}

    let continuations_after_regen = core
        .storage
        .load_provider_continuations(&conv_id, "gemini_interactions")
        .unwrap();
    assert_eq!(continuations_after_regen.len(), 1);
    assert_eq!(continuations_after_regen[0].payload, "sig1");

    // Now edit U1:
    // All continuations must be deleted!
    let u1_id = msgs1[0].id.clone();
    let (s_edit, mut r_edit) = mpsc::unbounded_channel();
    core.edit_user_message_and_regenerate(
        conv_id.clone(),
        u1_id,
        "U1_new".into(),
        vec![],
        vec![],
        Arc::new(ChannelSink(s_edit)),
    )
    .unwrap();
    while !matches!(
        next_event(&mut r_edit).await,
        GenerationEvent::Completed { .. }
    ) {}

    let continuations_after_edit = core
        .storage
        .load_provider_continuations(&conv_id, "gemini_interactions")
        .unwrap();
    assert!(
        continuations_after_edit.is_empty(),
        "all signatures must be gone after editing early turn"
    );
}

#[tokio::test]
async fn provider_switch_after_mutation() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "U1".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}
    let msgs = core.storage.load_messages(&conv_id).unwrap();
    let a1_id = msgs[1].id.clone();

    // Add Gemini continuation
    let cont = ProviderContinuation {
        owner_message_id: a1_id.clone(),
        provider: "gemini_interactions".into(),
        model: "gemini-2.5-flash".into(),
        schema_version: 1,
        payload: "sig1".into(),
    };
    core.storage
        .finish_generation_with_continuation(
            "gen-1",
            &a1_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A1".into() }],
            None,
            Some(&cont),
            None,
        )
        .unwrap();

    // Clear the provider profile and regenerate with the test provider
    core.clear_active_provider().unwrap();
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.regenerate_assistant(conv_id.clone(), a1_id, Arc::new(ChannelSink(s2)))
        .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

    // The unconfigured test provider uses empty continuations
    let mock_conts = core
        .storage
        .load_provider_continuations(&conv_id, "unconfigured")
        .unwrap();
    assert!(mock_conts.is_empty());
}

#[tokio::test]
async fn vision_mutation_retains_and_updates_images() {
    let (_dir, core, conv_id) = test_core();
    let src_dir = tempfile::tempdir().unwrap();
    let png = crate::asset::tests::MIN_PNG;
    let img1 = src_dir.path().join("img1.png");
    let img2 = src_dir.path().join("img2.png");
    std::fs::write(&img1, png).unwrap();
    std::fs::write(&img2, png).unwrap();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Look at this image".into(),
        vec![img1.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    let msgs = core.storage.load_messages(&conv_id).unwrap();
    let u_id = msgs[0].id.clone();
    let old_asset_id = match &msgs[0].parts[1] {
        MessagePart::Image { attachment_id, .. } => attachment_id.clone(),
        other => panic!("expected image part, got {:?}", other),
    };

    // Edit user message: drop old image, add img2
    let (s2, mut r2) = mpsc::unbounded_channel();
    core.edit_user_message_and_regenerate(
        conv_id.clone(),
        u_id.clone(),
        "Look at new image".into(),
        vec![],
        vec![img2.to_str().unwrap().to_owned()],
        Arc::new(ChannelSink(s2)),
    )
    .unwrap();
    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}

    let msgs_after = core.storage.load_messages(&conv_id).unwrap();
    assert_eq!(msgs_after.len(), 2);
    let new_asset_id = match &msgs_after[0].parts[1] {
        MessagePart::Image { attachment_id, .. } => attachment_id.clone(),
        other => panic!("expected image part, got {:?}", other),
    };
    assert_ne!(new_asset_id, old_asset_id);

    // Old asset was dropped and had no other references -> cleaned up!
    assert!(core.storage.get_asset(&old_asset_id).unwrap().is_none());
    assert!(core.storage.get_asset(&new_asset_id).unwrap().is_some());
}

#[tokio::test]
async fn conversation_updated_timestamp_updates_on_mutation() {
    let (_dir, core, conv1_id) = test_core();
    let _conv2 = core.storage.create_conversation("Second").unwrap();

    // Mutate conv1
    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv1_id.clone(),
        "Hello".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // conv1 should be at the top of list_conversations
    let list = core.storage.list_conversations().unwrap();
    assert_eq!(list[0].id, conv1_id);
}

#[tokio::test]
async fn restart_after_mutation_persists_new_state() {
    let directory = tempfile::tempdir().unwrap();
    let conv_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let core = Arc::new(CoreInner::new(storage).unwrap());
        let conv = core.storage.create_conversation("Restart").unwrap();
        conv_id = conv.id;

        let (s1, mut r1) = mpsc::unbounded_channel();
        core.start_generation(
            conv_id.clone(),
            "U1".into(),
            vec![],
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();
        while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

        let msgs = core.storage.load_messages(&conv_id).unwrap();
        let u1_id = msgs[0].id.clone();

        let (s2, mut r2) = mpsc::unbounded_channel();
        core.edit_user_message_and_regenerate(
            conv_id.clone(),
            u1_id,
            "U1_mutated".into(),
            vec![],
            vec![],
            Arc::new(ChannelSink(s2)),
        )
        .unwrap();
        while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
    }

    // Reopen core
    let reopened_storage = Storage::open(directory.path()).unwrap();
    let msgs = reopened_storage.load_messages(&conv_id).unwrap();
    assert_eq!(msgs.len(), 2);
    match &msgs[0].parts[0] {
        MessagePart::Text { text } => assert_eq!(text, "U1_mutated"),
        other => panic!("expected text part, got {:?}", other),
    }
    assert_eq!(msgs[1].status, MessageStatus::Complete);
}

#[tokio::test]
async fn update_conversation_profile_busy_guard_test() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "Start".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();

    let default_preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();

    // While active, updating profile on this conversation must return ConversationBusy
    let err = core.update_conversation_profile(&conv_id, None, None, &default_preset_id);
    assert!(err.is_err());
    assert_eq!(
        err.unwrap_err().kind,
        crate::error::CoreErrorKind::ConversationBusy
    );

    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // Once completed, updating profile succeeds
    let char = core
        .storage
        .create_character("Sensei", "Wise teacher")
        .unwrap();
    assert!(
        core.update_conversation_profile(&conv_id, Some(&char.id), None, &default_preset_id)
            .is_ok()
    );
}

#[tokio::test]
async fn conversation_profile_switch_changes_prompt_assembly() {
    let (_dir, core, conv_id) = test_core();

    let default_preset_id = core.storage.list_prompt_presets().unwrap()[0].id.clone();
    let char_a = core
        .storage
        .create_character("Hero", "Hero definition")
        .unwrap();
    let char_b = core
        .storage
        .create_character("Villain", "Villain definition")
        .unwrap();

    core.update_conversation_profile(&conv_id, Some(&char_a.id), None, &default_preset_id)
        .unwrap();
    let insp_a = core.inspect_prompt(&conv_id, "hello").unwrap();
    assert!(insp_a.iter().any(|e| e.content.contains("Hero definition")));
    assert!(
        !insp_a
            .iter()
            .any(|e| e.content.contains("Villain definition"))
    );

    // Switch to char_b
    core.update_conversation_profile(&conv_id, Some(&char_b.id), None, &default_preset_id)
        .unwrap();
    let insp_b = core.inspect_prompt(&conv_id, "hello").unwrap();
    assert!(
        insp_b
            .iter()
            .any(|e| e.content.contains("Villain definition"))
    );
    assert!(!insp_b.iter().any(|e| e.content.contains("Hero definition")));
}

#[tokio::test]
async fn concurrent_start_generation_race_on_same_conversation_enforces_exclusivity() {
    let (_dir, core, conv_id) = test_core();

    let barrier = Arc::new(tokio::sync::Barrier::new(2));

    let (s1, mut r1) = mpsc::unbounded_channel();
    let (s2, r2) = mpsc::unbounded_channel();
    let sink1: Arc<dyn EventSink> = Arc::new(ChannelSink(s1));
    let sink2: Arc<dyn EventSink> = Arc::new(ChannelSink(s2));

    let core1 = Arc::clone(&core);
    let conv_id1 = conv_id.clone();
    let b1 = Arc::clone(&barrier);
    let handle1 = tokio::spawn(async move {
        b1.wait().await;
        core1.start_text_generation(conv_id1, "Prompt 1".to_string(), sink1)
    });

    let core2 = Arc::clone(&core);
    let conv_id2 = conv_id.clone();
    let b2 = Arc::clone(&barrier);
    let handle2 = tokio::spawn(async move {
        b2.wait().await;
        core2.start_text_generation(conv_id2, "Prompt 2".to_string(), sink2)
    });

    let (res1, res2) = tokio::join!(handle1, handle2);
    let res1 = res1.unwrap();
    let res2 = res2.unwrap();

    let (winner_res, loser_res) = match (&res1, &res2) {
        (Ok(_), Err(_)) => (res1, res2),
        (Err(_), Ok(_)) => (res2, res1),
        _ => panic!("Expected exactly one winner and one loser, got: ({res1:?}, {res2:?})"),
    };

    assert!(winner_res.is_ok());
    let loser_err = loser_res.unwrap_err();
    assert_eq!(loser_err.kind, CoreErrorKind::ConversationBusy);

    // Verify that the winner can complete normally
    let mut completed = false;
    let mut active_receiver = if r1.recv().await.is_some() { r1 } else { r2 };
    while let Some(event) = active_receiver.recv().await {
        if matches!(event, GenerationEvent::Completed { .. }) {
            completed = true;
            break;
        }
    }
    assert!(completed);

    // Verify exactly one active/completed generation session was persisted in SQLite
    let messages = core.storage.load_messages(&conv_id).unwrap();
    let user_messages: Vec<_> = messages
        .iter()
        .filter(|m| m.role == MessageRole::User)
        .collect();
    assert_eq!(
        user_messages.len(),
        1,
        "only the winning turn should be inserted into SQLite"
    );
}

#[tokio::test]
async fn global_concurrent_race_between_different_conversations_allows_exactly_one_winner() {
    let (_dir, core, conv1) = test_core();
    let conv2 = core.storage.create_conversation("Second").unwrap().id;

    let (s1, r1) = mpsc::unbounded_channel();
    let (s2, r2) = mpsc::unbounded_channel();

    let core1 = Arc::clone(&core);
    let c1 = conv1.clone();
    let handle1 = tokio::spawn(async move {
        core1.start_text_generation(c1, "Prompt 1".to_string(), Arc::new(ChannelSink(s1)))
    });

    let core2 = Arc::clone(&core);
    let c2 = conv2.clone();
    let handle2 = tokio::spawn(async move {
        core2.start_text_generation(c2, "Prompt 2".to_string(), Arc::new(ChannelSink(s2)))
    });

    let (res1, res2) = tokio::join!(handle1, handle2);
    let res1 = res1.unwrap();
    let res2 = res2.unwrap();

    let (winner_conv, loser_conv, loser_err) = match (&res1, &res2) {
        (Ok(_), Err(err)) => (conv1.clone(), conv2.clone(), err),
        (Err(err), Ok(_)) => (conv2.clone(), conv1.clone(), err),
        _ => panic!("Expected exactly one winner and one loser, got: ({res1:?}, {res2:?})"),
    };

    assert_eq!(loser_err.kind, CoreErrorKind::ConversationBusy);

    // Loser conversation must have ZERO messages in SQLite (Stage A rejected)
    let loser_messages = core.storage.load_messages(&loser_conv).unwrap();
    assert!(
        loser_messages.is_empty(),
        "loser turn must leave no user message or assistant placeholder"
    );

    // Winner completes normally
    let mut active_receiver = if res1.is_ok() { r1 } else { r2 };
    while !matches!(
        next_event(&mut active_receiver).await,
        GenerationEvent::Completed { .. }
    ) {}

    let winner_messages = core.storage.load_messages(&winner_conv).unwrap();
    assert_eq!(winner_messages.len(), 2);
}

#[tokio::test]
async fn active_generation_blocks_send_on_different_conversation_until_completed() {
    let (_dir, core, conv1) = test_core();
    let conv2 = core.storage.create_conversation("Second").unwrap().id;

    let (s1, mut r1) = mpsc::unbounded_channel();
    let res1 = core.start_text_generation(
        conv1.clone(),
        "Prompt 1".to_string(),
        Arc::new(ChannelSink(s1)),
    );
    assert!(res1.is_ok(), "conv1 generation should start");

    // While conv1 is active, sending on conv2 must fail with ConversationBusy
    let (s2, _) = mpsc::unbounded_channel();
    let res2 = core.start_text_generation(
        conv2.clone(),
        "Prompt 2".to_string(),
        Arc::new(ChannelSink(s2)),
    );
    assert!(res2.is_err());
    assert_eq!(
        res2.unwrap_err().kind,
        CoreErrorKind::ConversationBusy,
        "must reject cross-conversation generation while another is active"
    );

    // Wait for conv1 to complete
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // After completion, sending on conv2 must succeed
    let (s3, mut r3) = mpsc::unbounded_channel();
    let res3 = core.start_text_generation(
        conv2.clone(),
        "Prompt 2".to_string(),
        Arc::new(ChannelSink(s3)),
    );
    assert!(
        res3.is_ok(),
        "conv2 generation must succeed after conv1 completes"
    );
    while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}
}

#[tokio::test]
async fn active_generation_blocks_send_on_different_conversation_until_cancelled() {
    let (_dir, core, conv1) = test_core();
    let conv2 = core.storage.create_conversation("Second").unwrap().id;

    let (s1, mut r1) = mpsc::unbounded_channel();
    let gen_id = core
        .start_text_generation(
            conv1.clone(),
            "/delay 50".to_string(),
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

    // While conv1 is generating, sending on conv2 is blocked
    let (s2, _) = mpsc::unbounded_channel();
    let res2 = core.start_text_generation(
        conv2.clone(),
        "Prompt 2".to_string(),
        Arc::new(ChannelSink(s2)),
    );
    assert!(res2.is_err());
    assert_eq!(res2.unwrap_err().kind, CoreErrorKind::ConversationBusy);

    // Cancel generation on conv1
    assert!(core.cancel_generation(&gen_id).unwrap());
    while !matches!(next_event(&mut r1).await, GenerationEvent::Cancelled { .. }) {}

    // After cancel, sending on conv2 must succeed
    let (s3, mut r3) = mpsc::unbounded_channel();
    let res3 = core.start_text_generation(
        conv2.clone(),
        "Prompt 2".to_string(),
        Arc::new(ChannelSink(s3)),
    );
    assert!(
        res3.is_ok(),
        "conv2 generation must succeed after conv1 is cancelled"
    );
    while !matches!(next_event(&mut r3).await, GenerationEvent::Completed { .. }) {}
}

#[tokio::test]
async fn reservation_cleans_up_on_failure_and_does_not_leak_busy_state() {
    let (_dir, core, conv_id) = test_core();

    let (s1, _r1) = mpsc::unbounded_channel();
    // Empty message fails validation before session spawn
    let err = core.start_generation(
        conv_id.clone(),
        "".to_string(),
        vec![],
        Arc::new(ChannelSink(s1)),
    );
    assert!(err.is_err());
    assert_eq!(err.unwrap_err().kind, CoreErrorKind::InvalidInput);

    // Conversation must NOT be left in reserved/busy state
    let (s2, mut r2) = mpsc::unbounded_channel();
    let ok = core.start_text_generation(
        conv_id,
        "Valid message".to_string(),
        Arc::new(ChannelSink(s2)),
    );
    assert!(
        ok.is_ok(),
        "subsequent send must succeed if reservation cleaned up properly"
    );

    while !matches!(next_event(&mut r2).await, GenerationEvent::Completed { .. }) {}
}

#[tokio::test]
async fn delete_active_conversation_is_blocked_by_busy_guard() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    let _gen_id = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_string(),
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

    // While active, deleting the conversation must fail with ConversationBusy
    let delete_err = core.delete_conversation(&conv_id);
    assert!(delete_err.is_err());
    assert_eq!(
        delete_err.unwrap_err().kind,
        CoreErrorKind::ConversationBusy
    );

    // Conversation still exists in storage
    assert!(
        core.storage
            .list_conversations()
            .unwrap()
            .iter()
            .any(|c| c.id == conv_id)
    );

    // Wait for generation to complete
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // Now deletion must succeed
    assert!(core.delete_conversation(&conv_id).is_ok());
    assert!(
        !core
            .storage
            .list_conversations()
            .unwrap()
            .iter()
            .any(|c| c.id == conv_id)
    );
}

#[tokio::test]
async fn phase12a_archive_blocked_while_busy_rename_and_pin_allowed() {
    let (_dir, core, conv_id) = test_core();

    let (s1, mut r1) = mpsc::unbounded_channel();
    let _gen_id = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_string(),
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

    // Archive is blocked by busy guard
    let archive_err = core.set_conversation_archived(&conv_id, true);
    assert!(archive_err.is_err());
    assert_eq!(
        archive_err.unwrap_err().kind,
        CoreErrorKind::ConversationBusy
    );

    // Rename and Pin are allowed while active
    assert!(
        core.rename_conversation(&conv_id, "Renamed Mid Flight")
            .is_ok()
    );
    assert!(core.set_conversation_pinned(&conv_id, true).is_ok());

    // Wait for generation to complete
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // Now archive succeeds
    assert!(core.set_conversation_archived(&conv_id, true).is_ok());
    let archived_list = core.list_conversation_summaries(true).unwrap();
    assert!(archived_list.iter().any(|c| c.id == conv_id));
}

#[tokio::test]
async fn mcp_connect_allows_generation_while_destructive_mutations_remain_exclusive() {
    let (_dir, core, conv_id) = test_core();
    let server = crate::mcp::tests::spawn_custom_server(vec!["remote_echo"]).await;
    let row = crate::storage::mcp_servers::McpServerRow {
        id: "test-srv".to_owned(),
        display_name: "Test MCP".to_owned(),
        server_url: server.url.clone(),
        allow_insecure_http: true,
        enabled: true,
        position: 0,
        created_at_ms: 0,
        updated_at_ms: 0,
    };
    core.storage.insert_mcp_server(&row).unwrap();
    core.mcp_manager
        .apply_config_change(&row.id, Some(&row), &core.tool_runtime)
        .await;

    // 1. When tool runtime mutation reservation is held, start_text_generation is rejected with RuntimeBusy.
    let reservation = core.reserve_tool_runtime_mutation().unwrap();
    let (s0, _r0) = mpsc::unbounded_channel();
    let busy_err = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_string(),
            Arc::new(ChannelSink(s0)),
        )
        .unwrap_err();
    assert_eq!(busy_err.kind, CoreErrorKind::RuntimeBusy);
    assert!(
        busy_err
            .debug_context
            .contains("MCP tools are currently being updated")
    );

    // Dropping reservation allows generation to proceed.
    drop(reservation);

    let (s1, mut r1) = mpsc::unbounded_channel();
    let _gen_id = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_string(),
            Arc::new(ChannelSink(s1)),
        )
        .unwrap();

    // Connecting is additive and must also work while background work is active.
    let activity = core.reserve_background_operation().unwrap().unwrap();
    let connected = core.connect_mcp_server("test-srv").await.unwrap();
    assert_eq!(connected.state, crate::mcp::McpConnectionState::Connected);
    assert_eq!(connected.tool_count, 1);

    let disconnect_err = core.disconnect_mcp_server("test-srv").await.unwrap_err();
    assert_eq!(disconnect_err.kind, CoreErrorKind::ConversationBusy);
    drop(activity);

    // Wait for generation to finish
    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // 3. Once generation finishes, mutating reservation succeeds.
    let reservation = core.reserve_tool_runtime_mutation();
    assert!(reservation.is_ok());
}

#[tokio::test]
async fn mcp_handshake_allows_new_generation_but_excludes_restore_until_dropped() {
    let server = crate::mcp::tests::spawn_hanging_server().await;
    let directory = tempfile::tempdir().unwrap();
    let api =
        crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().to_owned(), true)
            .unwrap();
    let core = &api.inner;
    let conversation = core.storage.create_conversation("Concurrent MCP").unwrap();
    let preparing = core.reserve_conversation(&conversation.id).unwrap();
    let background = core.reserve_background_operation().unwrap().unwrap();
    {
        let create = api.create_mcp_server(crate::api::core::McpServerInput {
            display_name: "Slow MCP".to_owned(),
            server_url: server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
        });
        tokio::pin!(create);
        tokio::select! {
            result = &mut create => panic!("creation finished before handshake: {result:?}"),
            result = tokio::time::timeout(Duration::from_secs(2), server.delay_started.notified()) => {
                result.expect("MCP handshake must reach the server during active work");
            },
        }
        assert_eq!(
            core.list_mcp_servers().await[0].state,
            crate::mcp::McpConnectionState::Connecting
        );
        drop(preparing);
        drop(background);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        core.start_text_generation(
            conversation.id,
            "Hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();
        assert_eq!(
            run_to_completion(&mut receiver).await,
            "Mock response: Hello"
        );
        assert!(core.reserve_system_mutation().is_err());
        assert!(core.reserve_tool_runtime_mutation().is_err());
    }
    assert!(core.reserve_system_mutation().is_ok());
    assert!(core.reserve_tool_runtime_mutation().is_ok());
}

#[tokio::test]
async fn phase11_3_terminal_persistence_failure_degrades_core_and_blocks_new_generation() {
    let (_dir, core, conv_id) = test_core();

    // Inject terminal write failure
    core.storage.fail_next_terminal_write();

    let (s1, mut r1) = mpsc::unbounded_channel();
    let errors = Arc::new(Mutex::new(Vec::new()));
    let _gen_id = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_string(),
            Arc::new(SafeChannelSink {
                events: s1,
                errors: Arc::clone(&errors),
            }),
        )
        .unwrap();

    // Drain events: should receive Started and TextDelta, but NOT Completed
    let mut saw_started = false;
    let mut saw_completed = false;
    let mut live_text = String::new();
    while let Some(event) = r1.recv().await {
        match event {
            GenerationEvent::Started { .. } => saw_started = true,
            GenerationEvent::Completed { .. } => saw_completed = true,
            GenerationEvent::TextDelta { delta, .. } => live_text.push_str(&delta),
            _ => {}
        }
    }
    assert!(saw_started);
    assert!(!saw_completed);
    assert_eq!(errors.lock().unwrap().len(), 1);
    let (snapshot, _) = core.observations.subscribe();
    let crate::api::GenerationWatchUpdate::Snapshot { generations, .. } = snapshot else {
        panic!()
    };
    assert!(!live_text.is_empty());
    assert_eq!(generations[0].text, live_text);
    assert!(!generations[0].terminal_persisted);
    assert_eq!(generations[0].status, "failed");
    assert!(generations[0].error.is_some());
    assert!(core.observations.take_completed().is_empty());

    // Core must now be degraded: next generation fails with Storage error
    let (s2, _r2) = mpsc::unbounded_channel();
    let degraded_err = core
        .start_text_generation(
            conv_id.clone(),
            "Second".to_string(),
            Arc::new(ChannelSink(s2)),
        )
        .unwrap_err();
    assert_eq!(degraded_err.kind, CoreErrorKind::Storage);
    assert!(
        degraded_err
            .debug_context
            .contains("Restart Kevera after resolving the storage problem")
    );

    // Busy guard also reports the degraded state
    let busy_check = core.reserve_conversation(&conv_id).err().unwrap();
    assert_eq!(busy_check.kind, CoreErrorKind::Storage);
}

#[tokio::test]
async fn continue_terminal_persistence_failure_retains_suffix_on_resubscribe() {
    let (_dir, core, conv_id) = test_core();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conv_id.clone(),
        "Hello".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;
    core.observations.take_completed();
    let original = core.storage.load_messages(&conv_id).unwrap();
    let assistant_id = original[1].id.clone();
    core.storage.fail_next_terminal_write();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let errors = Arc::new(Mutex::new(Vec::new()));
    let generation_id = core
        .continue_generation(
            conv_id.clone(),
            assistant_id.clone(),
            Arc::new(SafeChannelSink {
                events: sender,
                errors: Arc::clone(&errors),
            }),
        )
        .unwrap();
    let mut suffix = String::new();
    while let Some(event) = receiver.recv().await {
        match event {
            GenerationEvent::TextDelta { delta, .. } => suffix.push_str(&delta),
            GenerationEvent::Completed { .. } => panic!("terminal write failed"),
            _ => {}
        }
    }
    assert!(!suffix.is_empty());
    assert_eq!(errors.lock().unwrap().len(), 1);
    assert_eq!(core.storage.load_messages(&conv_id).unwrap(), original);
    assert_eq!(original[1].status, MessageStatus::Complete);
    let (snapshot, _) = core.observations.subscribe();
    let crate::api::GenerationWatchUpdate::Snapshot { generations, .. } = snapshot else {
        panic!()
    };
    assert_eq!(generations[0].generation_id, generation_id);
    assert_eq!(generations[0].assistant_message_id, assistant_id);
    assert_eq!(generations[0].status, "failed");
    assert!(!generations[0].terminal_persisted);
    assert_eq!(generations[0].text, suffix);
    assert!(core.observations.take_completed().is_empty());
}

#[test]
fn prompt_preparation_terminal_persistence_failure_degrades_core() {
    let (_dir, core, conv_id) = test_core();
    core.configure_prompt_budget(Some(2), Some(1)).unwrap();
    core.storage.fail_next_terminal_write();

    let (sender, _receiver) = mpsc::unbounded_channel();
    let error = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap_err();
    assert_eq!(error.kind, CoreErrorKind::Storage);

    let messages = core.storage.load_messages(&conv_id).unwrap();
    assert!(
        messages
            .iter()
            .any(|message| message.status == MessageStatus::Generating)
    );

    let degraded = core.reserve_conversation(&conv_id).err().unwrap();
    assert_eq!(degraded.kind, CoreErrorKind::Storage);
    assert!(
        degraded
            .debug_context
            .contains("Restart Kevera after resolving the storage problem")
    );
}

#[test]
fn scene_state_setup_failure_terminalizes_started_generation() {
    let (_dir, core, conv_id) = test_core();
    let mut settings = core.storage.get_scene_state_settings().unwrap();
    settings.inject_into_prompt = false;
    core.storage.set_scene_state_settings(&settings).unwrap();
    core.storage
        .update_scene_state_manually(
            &conv_id,
            &crate::scene_state::SceneState::default(),
            None,
            None,
        )
        .unwrap();
    {
        let connection = core.storage.lock().unwrap();
        connection
            .execute(
                "UPDATE scene_state_snapshots SET state_json = '{' WHERE conversation_id = ?1",
                [&conv_id],
            )
            .unwrap();
    }

    let (sender, _receiver) = mpsc::unbounded_channel();
    let generation_id = core
        .start_text_generation(
            conv_id.clone(),
            "Hello".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .expect("post-Stage-A setup failures must become terminal generation failures");

    let (status, error_kind): (String, Option<String>) = {
        let connection = core.storage.lock().unwrap();
        connection
            .query_row(
                "SELECT status, error_kind FROM generations WHERE id = ?1",
                [&generation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    };
    assert_eq!(status, GenerationStatus::Failed.as_str());
    assert_eq!(error_kind.as_deref(), Some("Storage"));
    assert!(
        core.storage
            .load_messages(&conv_id)
            .unwrap()
            .iter()
            .all(|message| message.status != MessageStatus::Generating)
    );
}

#[tokio::test]
async fn phase11_3_inspect_mutation_impact_detects_tool_activity() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv_id = storage.create_conversation("Impact Test").unwrap().id;

    // No tool activity initially
    let impact_empty = storage.inspect_mutation_impact(&conv_id, None).unwrap();
    assert!(!impact_empty.has_tool_activity);

    // Start generation 1
    let started = storage
        .start_generation(&conv_id, "run a tool", &[], "test-provider")
        .unwrap();
    let messages = storage.load_messages(&conv_id).unwrap();
    let user_msg_1_id = messages[0].id.clone();

    let call = crate::tool::ToolCall {
        id: "call-1".to_owned(),
        name: "echo".to_owned(),
        arguments: serde_json::json!({"text": "hi"}),
    };
    storage
        .create_tool_run(&started.generation_id, &call)
        .unwrap();

    // Finish generation 1
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // Whole conversation impact check
    let impact_all = storage.inspect_mutation_impact(&conv_id, None).unwrap();
    assert!(impact_all.has_tool_activity);

    // From user_msg_1 onwards (covers gen_id and tool run)
    let impact_from_user1 = storage
        .inspect_mutation_impact(&conv_id, Some(&user_msg_1_id))
        .unwrap();
    assert!(impact_from_user1.has_tool_activity);

    // Start generation 2 after generation 1
    let _started2 = storage
        .start_generation(&conv_id, "after tool run", &[], "test-provider")
        .unwrap();
    let messages2 = storage.load_messages(&conv_id).unwrap();
    let user_msg_2_id = messages2[2].id.clone();

    // From user_msg_2 onwards (does NOT cover the earlier tool run in generation 1)
    let impact_from_later = storage
        .inspect_mutation_impact(&conv_id, Some(&user_msg_2_id))
        .unwrap();
    assert!(!impact_from_later.has_tool_activity);
}

#[tokio::test]
async fn phase11_3_insecure_http_validation_open_ai_and_mcp() {
    let (_dir, core, _conv_id) = test_core();

    // OpenAI: plain HTTP rejected without allow_insecure_http
    let err_openai = core.configure_open_ai_compatible(
        "http://example.com/v1".to_owned(),
        "secret".to_owned(),
        "model".to_owned(),
        false,
    );
    assert!(err_openai.is_err());
    assert_eq!(err_openai.unwrap_err().kind, CoreErrorKind::InvalidInput);

    // OpenAI: plain HTTP accepted with allow_insecure_http
    let ok_openai = core.configure_open_ai_compatible(
        "http://example.com/v1".to_owned(),
        "secret".to_owned(),
        "model".to_owned(),
        true,
    );
    assert!(ok_openai.is_ok());

    // MCP: plain HTTP rejected without allow_insecure_http
    assert!(crate::mcp::validate_server_url("http://example.com/mcp", false).is_err());

    // MCP: plain HTTP accepted with allow_insecure_http
    assert!(crate::mcp::validate_server_url("http://example.com/mcp", true).is_ok());
}

#[tokio::test]
async fn prompt_budget_configuration_and_truncation_in_generation() {
    let (_directory, core, conversation_id) = test_core();

    // 1. Validation tests
    assert!(core.configure_prompt_budget(Some(0), Some(10)).is_err());
    assert!(core.configure_prompt_budget(Some(100), Some(100)).is_err());
    assert!(core.configure_prompt_budget(Some(100), Some(200)).is_err());
    assert!(core.configure_prompt_budget(Some(100), None).is_err());

    // 2. Generation without budget sends all history
    let s1 = core
        .storage
        .start_generation(&conversation_id, "msg1", &[], "mock")
        .unwrap();
    core.storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "reply1".to_owned(),
            }],
            None,
        )
        .unwrap();

    let _s2 = core
        .storage
        .start_generation(&conversation_id, "msg2", &[], "mock")
        .unwrap();

    let full_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
    let full_count = full_assembly.messages.len();

    // 3. Configure a tight budget that truncates oldest message
    let configuration = core
        .storage
        .resolve_prompt_configuration(&conversation_id)
        .unwrap();
    let projected =
        ContextProjection::project(core.storage.load_messages(&conversation_id).unwrap(), None)
            .unwrap();
    let (mandatory, _, _) = calculate_mandatory_and_split_history(
        &configuration,
        projected.messages,
        "",
        None,
        None,
        "",
        None,
    )
    .unwrap();

    let mandatory = mandatory
        + crate::prompt::estimator::estimate_tool_definitions_tokens(
            &core.chat_tool_definitions(&conversation_id).unwrap(),
        );
    let context_window = mandatory + 10 + 2;
    core.configure_prompt_budget(Some(context_window), Some(10))
        .unwrap();
    let truncated_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
    assert!(truncated_assembly.messages.len() < full_count);
    let actual_tokens = truncated_assembly
        .messages
        .iter()
        .map(crate::prompt::estimator::estimate_canonical_message_tokens)
        .sum::<u64>();
    assert!(actual_tokens + 10 <= context_window);

    // The inspection list surfaces the truncation boundary exactly once,
    // positioned before the oldest kept conversation entry.
    let truncation_entries: Vec<&PromptInspectionEntry> = truncated_assembly
        .inspection
        .iter()
        .filter(|entry| {
            matches!(
                entry.source,
                crate::prompt::PromptSource::HistoryTruncation { .. }
            )
        })
        .collect();
    assert_eq!(truncation_entries.len(), 1, "one truncation marker");
    match &truncation_entries[0].source {
        crate::prompt::PromptSource::HistoryTruncation {
            dropped_message_count,
            dropped_estimated_tokens,
        } => {
            assert!(*dropped_message_count >= 1);
            assert!(*dropped_estimated_tokens > 0);
            assert!(truncation_entries[0].content.is_empty());
        }
        other => panic!("unexpected source: {other:?}"),
    }
    let first_truncation_index = truncated_assembly
        .inspection
        .iter()
        .position(|entry| {
            matches!(
                entry.source,
                crate::prompt::PromptSource::HistoryTruncation { .. }
            )
        })
        .unwrap();
    let first_conversation_index = truncated_assembly
        .inspection
        .iter()
        .position(|entry| {
            matches!(
                entry.source,
                crate::prompt::PromptSource::Conversation { .. }
            )
        })
        .expect("kept history present");
    assert!(first_truncation_index < first_conversation_index);

    // 4. Over-budget mandatory fails generation
    core.configure_prompt_budget(Some(mandatory + 10 - 1), Some(10))
        .unwrap();
    let err = core.assemble_prompt(&conversation_id, "", None);
    assert!(err.is_err());
    let err = err.unwrap_err();
    assert_eq!(err.kind, CoreErrorKind::InvalidInput);
    assert_eq!(err.code, "prompt_budget_exceeded");

    // 5. Unset budget restores full history and drops the truncation marker
    core.configure_prompt_budget(None, None).unwrap();
    let restored_assembly = core.assemble_prompt(&conversation_id, "", None).unwrap();
    assert_eq!(restored_assembly.messages.len(), full_count);
    assert!(restored_assembly.inspection.iter().all(|entry| {
        !matches!(
            entry.source,
            crate::prompt::PromptSource::HistoryTruncation { .. }
        )
    }));
}

#[test]
fn mandatory_budget_uses_the_exact_triggered_prompt_projection() {
    let mut configuration = crate::prompt::PromptConfiguration::default();
    configuration
        .custom_modules
        .push(crate::prompt::CustomPromptModule {
            interop: None,
            id: "weather".to_owned(),
            name: "Weather".to_owned(),
            content: "x".repeat(4000),
            enabled: true,
            order: 0,
            role: crate::prompt::PromptModuleRole::System,
            placement: crate::prompt::PromptModulePlacement::Relative,
            injection_depth: 0,
            triggers: vec!["rain".to_owned()],
        });
    let current = crate::provider::CanonicalMessage {
        name: None,
        source_message_id: Some("user-current".to_owned()),
        role: crate::provider::CanonicalMessageRole::User,
        parts: vec![crate::provider::CanonicalMessagePart::Text(
            "clear sky".to_owned(),
        )],
    };

    let (mandatory, history, current) = calculate_mandatory_and_split_history(
        &configuration,
        vec![current],
        "",
        Some("user-current"),
        None,
        "clear sky",
        None,
    )
    .unwrap();
    assert!(history.is_empty());
    let exact = PromptAssembler::assemble(
        &configuration,
        crate::context_projection::ProjectedConversation {
            messages: vec![current.unwrap()],
        },
        "",
        None,
        None,
    )
    .unwrap()
    .messages
    .iter()
    .map(crate::prompt::estimator::estimate_canonical_message_tokens)
    .sum::<u64>();

    assert_eq!(mandatory, exact);
    assert!(mandatory < 100);
}

#[test]
fn continue_budget_keeps_the_target_assistant_as_mandatory_context() {
    let configuration = crate::prompt::PromptConfiguration::default();
    let old = crate::provider::CanonicalMessage {
        name: None,
        source_message_id: Some("old-user".to_owned()),
        role: crate::provider::CanonicalMessageRole::User,
        parts: vec![crate::provider::CanonicalMessagePart::Text(
            "old history".repeat(200),
        )],
    };
    let target = crate::provider::CanonicalMessage {
        name: None,
        source_message_id: Some("assistant-target".to_owned()),
        role: crate::provider::CanonicalMessageRole::Assistant,
        parts: vec![crate::provider::CanonicalMessagePart::Text(
            "unfinished reply".to_owned(),
        )],
    };

    let (_, history, mandatory) = calculate_mandatory_and_split_history(
        &configuration,
        vec![old.clone(), target.clone()],
        "",
        None,
        Some("assistant-target"),
        "old history",
        Some(CONTINUE_INSTRUCTION),
    )
    .unwrap();

    assert_eq!(history, vec![old]);
    assert_eq!(mandatory, Some(target));
}

#[tokio::test]
async fn restore_replaces_mcp_sessions_and_resets_the_active_provider_runtime() {
    let directory = tempfile::tempdir().unwrap();
    let core = Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(directory.path()).unwrap(), false).unwrap(),
    );
    let restored_row = crate::storage::mcp_servers::McpServerRow {
        id: "restored".to_owned(),
        display_name: "Restored".to_owned(),
        server_url: "https://restored.example/mcp".to_owned(),
        allow_insecure_http: false,
        enabled: true,
        position: 0,
        created_at_ms: 1,
        updated_at_ms: 1,
    };
    core.storage.insert_mcp_server(&restored_row).unwrap();
    core.mcp_manager.sync_from_storage(&core.storage).unwrap();
    let backup = core.prepare_full_backup().unwrap();

    core.tool_runtime
        .replace_dynamic(vec![Arc::new(crate::tool::EchoTool::new())])
        .unwrap();
    core.storage.delete_mcp_server("restored").unwrap();
    let stale_row = crate::storage::mcp_servers::McpServerRow {
        id: "stale".to_owned(),
        display_name: "Stale".to_owned(),
        server_url: "https://stale.example/mcp".to_owned(),
        ..restored_row
    };
    core.storage.insert_mcp_server(&stale_row).unwrap();
    core.mcp_manager.sync_from_storage(&core.storage).unwrap();
    core.configure_open_ai_compatible(
        "https://example.com/v1".to_owned(),
        "secret".to_owned(),
        "model".to_owned(),
        false,
    )
    .unwrap();

    core.apply_restore(&backup.local_path).unwrap();

    let statuses = core.list_mcp_servers().await;
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].server_id, "restored");
    assert_eq!(
        statuses[0].state,
        crate::mcp::McpConnectionState::Disconnected
    );
    assert!(
        !core
            .tool_runtime
            .definitions()
            .iter()
            .any(|d| d.name == "echo")
    );
    assert_eq!(
        core.provider_summary().unwrap().kind,
        ProviderKind::Unconfigured
    );
}

#[tokio::test]
async fn provider_profile_lifecycle_activation_budget_and_busy_guard() {
    let (_dir, core, conv_id) = test_core();

    // 1. Initial state is unconfigured, with no active profile pointer
    assert_eq!(core.storage.get_active_provider_profile_id().unwrap(), None);
    assert_eq!(
        core.provider_summary().unwrap().kind,
        ProviderKind::Unconfigured
    );

    // 2. Create profile 1 (openai_compatible with budget)
    let row1 = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p1".to_owned(),
        display_name: "OpenAI Profile".to_owned(),
        kind: "openai_compatible".to_owned(),
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-4o".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: Some(64000),
        response_reserve_tokens: Some(2048),
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
        reasoning_effort: None,
        use_responses_api: false,
    };
    core.storage.insert_provider_profile(&row1).unwrap();

    // 3. Create profile 2 (gemini without budget)
    let row2 = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p2".to_owned(),
        display_name: "Gemini Profile".to_owned(),
        kind: "gemini".to_owned(),
        base_url: "".to_owned(),
        model: "gemini-2.0-flash".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 1,
        created_at_ms: 2000,
        updated_at_ms: 2000,
        reasoning_effort: None,
        use_responses_api: false,
    };
    core.storage.insert_provider_profile(&row2).unwrap();

    // 4. Busy guard: while generation is active, activating provider is blocked
    let (s1, mut r1) = mpsc::unbounded_channel();
    core.start_generation(
        conv_id.clone(),
        "/delay 600".into(),
        vec![],
        Arc::new(ChannelSink(s1)),
    )
    .unwrap();

    let busy_err = core
        .activate_provider_profile("p1", "test-openai-key")
        .unwrap_err();
    assert_eq!(busy_err.kind, CoreErrorKind::ConversationBusy);
    assert_eq!(busy_err.code, "conversation_busy");
    assert_eq!(
        core.clear_active_provider().unwrap_err().kind,
        CoreErrorKind::ConversationBusy
    );

    while !matches!(next_event(&mut r1).await, GenerationEvent::Completed { .. }) {}

    // 5. After generation completes, activating profile 1 succeeds
    let summary1 = core
        .activate_provider_profile("p1", "test-openai-key")
        .unwrap();
    assert_eq!(summary1.kind, ProviderKind::OpenAiCompatible);
    assert_eq!(summary1.model, "gpt-4o");
    assert_eq!(
        core.storage.get_active_provider_profile_id().unwrap(),
        Some("p1".to_owned())
    );

    // Check that budget was applied to prompt_budget
    let budget1 = core.get_prompt_budget().unwrap().unwrap();
    assert_eq!(budget1.context_window_tokens, 64000);
    assert_eq!(budget1.response_reserve_tokens, 2048);

    // 6. Delete active profile p1 is rejected
    let del_err = core.delete_provider_profile("p1");
    assert!(del_err.is_err());
    assert_eq!(del_err.unwrap_err().kind, CoreErrorKind::InvalidInput);

    // 7. Activating profile 2 succeeds
    let summary2 = core
        .activate_provider_profile("p2", "test-gemini-key")
        .unwrap();
    assert_eq!(summary2.kind, ProviderKind::Gemini);
    assert_eq!(summary2.model, "gemini-2.0-flash");
    assert_eq!(
        core.storage.get_active_provider_profile_id().unwrap(),
        Some("p2".to_owned())
    );

    // Profile 2 has no budget, so budget is reset to None
    assert_eq!(core.get_prompt_budget().unwrap(), None);

    // 8. Now p1 is no longer active, deleting p1 succeeds
    core.delete_provider_profile("p1").unwrap();
    assert!(core.storage.get_provider_profile("p1").unwrap().is_none());

    // 9. Clearing the provider clears the active pointer and budget
    core.clear_active_provider().unwrap();
    assert_eq!(
        core.provider_summary().unwrap().kind,
        ProviderKind::Unconfigured
    );
    assert_eq!(core.storage.get_active_provider_profile_id().unwrap(), None);
    assert_eq!(core.get_prompt_budget().unwrap(), None);
}

#[test]
fn system_mutation_reservation_excludes_new_generation_and_moment_work() {
    let (_dir, core, conversation_id) = test_core();

    let moment = core.reserve_background_operation().unwrap().unwrap();
    assert!(core.reserve_system_mutation().is_err());
    assert!(core.prepare_full_backup().is_err());
    drop(moment);

    let system_mutation = core.reserve_system_mutation().unwrap();
    let (sender, _receiver) = mpsc::unbounded_channel();
    assert_eq!(
        core.start_generation(
            conversation_id,
            "blocked".to_owned(),
            Vec::new(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap_err()
        .kind,
        CoreErrorKind::RuntimeBusy
    );
    assert!(core.reserve_background_operation().unwrap().is_none());
    drop(system_mutation);

    assert!(core.reserve_background_operation().unwrap().is_some());
}

#[test]
fn moment_step_reservation_excludes_provider_and_tool_runtime_mutations() {
    let (_dir, core, _conversation_id) = test_core();

    let moment = core.reserve_background_operation().unwrap().unwrap();
    assert!(core.reserve_provider_mutation().is_err());
    assert_eq!(
        core.reserve_tool_runtime_mutation().err().unwrap().kind,
        CoreErrorKind::ConversationBusy
    );
    drop(moment);

    let provider_mutation = core.reserve_provider_mutation().unwrap();
    assert!(core.reserve_background_operation().unwrap().is_none());
    drop(provider_mutation);

    let tool_mutation = core.reserve_tool_runtime_mutation().unwrap();
    assert!(core.reserve_background_operation().unwrap().is_none());
    drop(tool_mutation);

    assert!(core.reserve_background_operation().unwrap().is_some());
}

#[tokio::test]
async fn gemini_provider_profile_custom_base_url_and_insecure_http() {
    let (_dir, core, _conv_id) = test_core();

    // 1. Insecure http without allow_insecure_http is rejected on activation
    let row_insecure = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p-insecure".to_owned(),
        display_name: "Insecure Gemini".to_owned(),
        kind: "gemini".to_owned(),
        base_url: "http://192.168.1.50:8080".to_owned(),
        model: "gemini-2.5-flash".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
        reasoning_effort: None,
        use_responses_api: false,
    };
    core.storage.insert_provider_profile(&row_insecure).unwrap();

    let err = core.activate_provider_profile("p-insecure", "secret");
    assert!(err.is_err());
    assert!(
        err.unwrap_err()
            .debug_context
            .contains("uses unencrypted HTTP")
    );

    // 2. Custom https base_url succeeds and populates summary base_url
    let row_custom = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p-custom".to_owned(),
        display_name: "Custom Gemini".to_owned(),
        kind: "gemini".to_owned(),
        base_url: "https://my-gemini-proxy.com/api".to_owned(),
        model: "gemini-2.5-flash".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 1,
        created_at_ms: 2000,
        updated_at_ms: 2000,
        reasoning_effort: Some("high".to_owned()),
        use_responses_api: false,
    };
    core.storage.insert_provider_profile(&row_custom).unwrap();

    let summary = core
        .activate_provider_profile("p-custom", "secret")
        .unwrap();
    assert_eq!(summary.kind, ProviderKind::Gemini);
    assert_eq!(summary.model, "gemini-2.5-flash");
    assert_eq!(
        summary.base_url,
        Some("https://my-gemini-proxy.com/api".to_owned())
    );
}

#[tokio::test]
async fn openai_provider_profile_with_responses_api_activation() {
    let (_dir, core, _conv_id) = test_core();

    // 1. Base URL ending with /responses is rejected
    let row_invalid = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p-resp-invalid".to_owned(),
        display_name: "Invalid Responses Profile".to_owned(),
        kind: "openai_compatible".to_owned(),
        base_url: "https://api.openai.com/v1/responses".to_owned(),
        model: "gpt-4o".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
        reasoning_effort: None,
        use_responses_api: true,
    };
    core.storage.insert_provider_profile(&row_invalid).unwrap();

    let err = core.activate_provider_profile("p-resp-invalid", "secret");
    assert!(err.is_err());
    assert!(
        err.unwrap_err()
            .debug_context
            .contains("not the responses endpoint")
    );

    // 2. Normal root URL with use_responses_api activates OpenAiResponsesProvider
    let row_valid = crate::storage::provider_profiles::ProviderProfileRow {
        id: "p-resp-valid".to_owned(),
        display_name: "Valid Responses Profile".to_owned(),
        kind: "openai_compatible".to_owned(),
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-5.1".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 1,
        created_at_ms: 2000,
        updated_at_ms: 2000,
        reasoning_effort: Some("high".to_owned()),
        use_responses_api: true,
    };
    core.storage.insert_provider_profile(&row_valid).unwrap();

    let summary = core
        .activate_provider_profile("p-resp-valid", "secret")
        .unwrap();
    assert_eq!(summary.kind, ProviderKind::OpenAiCompatible);
    assert_eq!(summary.model, "gpt-5.1");
    assert_eq!(
        summary.base_url,
        Some("https://api.openai.com/v1".to_owned())
    );
}

#[tokio::test]
async fn startup_mcp_connects_enabled_servers_and_isolates_failures() {
    use crate::mcp::McpConnectionState;

    let server = crate::mcp::tests::spawn_custom_server(vec!["startup_tool"]).await;
    let retry_server = crate::mcp::tests::spawn_custom_server(vec!["retry_tool"]).await;
    let disabled_server = crate::mcp::tests::spawn_hanging_server().await;
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let mut failed_row = None;
    for (position, (id, url, enabled)) in [
        ("failed", retry_server.url.replace("/mcp", "/missing"), true),
        ("healthy", server.url.clone(), true),
        ("disabled", disabled_server.url.clone(), false),
    ]
    .into_iter()
    .enumerate()
    {
        let row = crate::storage::mcp_servers::McpServerRow {
            id: id.to_owned(),
            display_name: id.to_owned(),
            server_url: url,
            allow_insecure_http: true,
            enabled,
            position: position as i64,
            created_at_ms: 0,
            updated_at_ms: 0,
        };
        storage.insert_mcp_server(&row).unwrap();
        if id == "failed" {
            failed_row = Some(row);
        }
    }
    let core = Arc::new(CoreInner::new_with_debug_tools(storage, false).unwrap());
    tokio::time::timeout(Duration::from_secs(5), core.connect_enabled_mcp_servers())
        .await
        .unwrap();
    let statuses = core.list_mcp_servers().await;
    assert_eq!(statuses[0].state, McpConnectionState::Error);
    assert!(statuses[0].error.is_some());
    assert_eq!(statuses[1].state, McpConnectionState::Connected);
    assert_eq!(statuses[1].tool_count, 1);
    assert_eq!(statuses[2].state, McpConnectionState::Disabled);
    assert_eq!(
        core.tool_runtime.definitions_from("healthy")[0].name,
        "startup_tool"
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(50),
            disabled_server.delay_started.notified()
        )
        .await
        .is_err()
    );

    // A failed startup attempt still permits the normal manual connection path.
    let mut row = failed_row.unwrap();
    row.server_url = retry_server.url.clone();
    core.mcp_manager
        .apply_config_change(&row.id, Some(&row), &core.tool_runtime)
        .await;
    let retried = core.connect_mcp_server(&row.id).await.unwrap();
    assert_eq!(retried.state, McpConnectionState::Connected);
    assert_eq!(
        core.tool_runtime.definitions_from("failed")[0].name,
        "retry_tool"
    );
    assert_eq!(core.tool_runtime.definitions_from("healthy").len(), 1);
}

#[tokio::test]
async fn core_open_with_mcp_servers_loads_disconnected_status() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();

    let s1 = crate::storage::mcp_servers::McpServerRow {
        id: "mcp1".to_owned(),
        display_name: "MCP Server 1".to_owned(),
        server_url: "https://mcp1.example.com/mcp".to_owned(),
        allow_insecure_http: false,
        enabled: true,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
    };
    let s2 = crate::storage::mcp_servers::McpServerRow {
        id: "mcp2".to_owned(),
        display_name: "MCP Server 2".to_owned(),
        server_url: "https://mcp2.example.com/mcp".to_owned(),
        allow_insecure_http: false,
        enabled: true,
        position: 1,
        created_at_ms: 2000,
        updated_at_ms: 2000,
    };
    storage.insert_mcp_server(&s1).unwrap();
    storage.insert_mcp_server(&s2).unwrap();

    let core = CoreInner::new_with_debug_tools(storage, false).unwrap();
    let statuses = core.list_mcp_servers().await;
    assert_eq!(statuses.len(), 2);
    assert_eq!(statuses[0].server_id, "mcp1");
    assert_eq!(
        statuses[0].state,
        crate::mcp::McpConnectionState::Disconnected
    );
    assert_eq!(statuses[1].server_id, "mcp2");
    assert_eq!(
        statuses[1].state,
        crate::mcp::McpConnectionState::Disconnected
    );
}

struct SceneUpdateProvider(AtomicUsize);

impl Provider for SceneUpdateProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        let step = self.0.fetch_add(1, Ordering::SeqCst);
        let events = if step == 0 {
            vec![ProviderEvent::ToolCallsRequested {
                calls: vec![crate::tool::ToolCall {
                    id: "call-1".to_owned(),
                    name: "update_scene_state".to_owned(),
                    arguments: serde_json::json!({
                        "ops": [
                            {
                                "op": "set",
                                "path": "scene.location",
                                "value": "Enchanted Forest"
                            },
                            {
                                "op": "set",
                                "path": "scene.weather",
                                "value": "Misty"
                            },
                            {
                                "op": "set",
                                "path": "variables.danger_level",
                                "value": 5
                            }
                        ]
                    }),
                }],
                continuation: None,
            }]
        } else {
            vec![
                ProviderEvent::TextDelta("We have entered the forest.".to_owned()),
                ProviderEvent::Completed {
                    finish_reason: crate::provider::ProviderFinishReason::Stop,
                    continuation: None,
                },
            ]
        };
        Box::pin(async move { Ok(Box::pin(futures_util::stream::iter(events)) as ProviderStream) })
    }
}

struct CaptureSceneRequestProvider {
    captured: Arc<Mutex<Option<(String, serde_json::Value)>>>,
}

impl Provider for CaptureSceneRequestProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        let prompt_text = request
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter_map(|part| match part {
                crate::provider::CanonicalMessagePart::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let scene_schema = request
            .tool_definitions
            .iter()
            .find(|definition| definition.name == "update_scene_state")
            .map(|definition| definition.input_schema.clone())
            .unwrap_or(serde_json::Value::Null);
        *self.captured.lock().unwrap() = Some((prompt_text, scene_schema));
        Box::pin(async move {
            Ok(
                Box::pin(futures_util::stream::iter(vec![ProviderEvent::Completed {
                    finish_reason: crate::provider::ProviderFinishReason::Stop,
                    continuation: None,
                }])) as ProviderStream,
            )
        })
    }
}

#[tokio::test]
async fn next_generation_receives_the_active_snapshot_and_bound_character_id() {
    let (_directory, core, conversation_id) = test_core();
    let character = core
        .storage
        .create_character("Alice", "A test character")
        .unwrap();
    let conversation = core
        .storage
        .get_conversation(&conversation_id)
        .unwrap()
        .unwrap();
    core.storage
        .update_conversation_profile(
            &conversation_id,
            Some(&character.id),
            None,
            &conversation.prompt_preset_id,
        )
        .unwrap();

    let (first_sender, mut first_receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "Start".to_owned(),
        Arc::new(ChannelSink(first_sender)),
    )
    .unwrap();
    run_to_completion(&mut first_receiver).await;
    let mut state = crate::scene_state::SceneState {
        scene: crate::scene_state::EnvironmentState {
            location: Some("Moonlit Library".to_owned()),
            ..Default::default()
        },
        ..Default::default()
    };
    state.characters.insert(
        character.id.clone(),
        crate::scene_state::CharacterRuntimeState {
            action: Some("reading".to_owned()),
            ..Default::default()
        },
    );
    let active_scene_snapshot = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap();
    core.storage
        .update_scene_state_manually(
            &conversation_id,
            &state,
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.id.as_str()),
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.revision),
        )
        .unwrap();

    let captured = Arc::new(Mutex::new(None));
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(CaptureSceneRequestProvider {
            captured: Arc::clone(&captured),
        }),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "capture-scene".to_owned(),
        },
    };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id,
        "What happens next?".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;

    let (prompt_text, schema) = captured.lock().unwrap().clone().unwrap();
    assert!(prompt_text.contains("Moonlit Library"));
    assert!(prompt_text.contains("Alice"));
    assert!(prompt_text.contains("reading"));
    assert_eq!(
        schema["properties"]["ops"]["items"]["properties"]["character_id"]["enum"],
        serde_json::json!([character.id])
    );
}

#[tokio::test]
async fn generation_with_scene_state_tool_persists_snapshot_atomically() {
    let (_directory, core, conversation_id) = test_core();
    // Swap provider
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(SceneUpdateProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "scene-updater".to_owned(),
        },
    };

    let (sender, mut receiver) = mpsc::unbounded_channel();
    let _gen_id = core
        .start_text_generation(
            conversation_id.clone(),
            "Look around".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

    loop {
        let evt = next_event(&mut receiver).await;
        eprintln!("EVENT: {evt:?}");
        if matches!(evt, GenerationEvent::Completed { .. }) {
            break;
        }
    }

    // Verify snapshot committed to SQLite
    let active_snap = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap()
        .expect("active snapshot committed");
    assert_eq!(
        active_snap.state.scene.location.as_deref(),
        Some("Enchanted Forest")
    );
    assert_eq!(active_snap.state.scene.weather.as_deref(), Some("Misty"));
    assert_eq!(
        active_snap.state.variables.get("danger_level"),
        Some(&crate::scene_state::CustomVariableValue::Integer(5))
    );

    // Verify changes diff
    let changes = core
        .storage
        .list_scene_state_changes(
            &conversation_id,
            active_snap.anchor_message_id.as_deref().unwrap(),
        )
        .unwrap();
    assert!(!changes.is_empty());
    assert!(changes.iter().any(|c| c.path == "scene.location"));

    // Verify prompt inspection now includes scene state
    let inspection = core
        .inspect_prompt(&conversation_id, "Next action")
        .unwrap();
    assert!(
        inspection
            .iter()
            .any(|e| matches!(e.source, crate::prompt::PromptSource::SceneState { .. }))
    );
}

#[tokio::test]
async fn terminal_write_failure_rolls_back_both_assistant_and_scene_snapshot() {
    let (_directory, core, conversation_id) = test_core();
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(SceneUpdateProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "scene-updater".to_owned(),
        },
    };
    core.storage.fail_next_terminal_write();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let errors = Arc::new(Mutex::new(Vec::new()));
    core.start_text_generation(
        conversation_id.clone(),
        "Look around".to_owned(),
        Arc::new(SafeChannelSink {
            events: sender,
            errors: Arc::clone(&errors),
        }),
    )
    .unwrap();

    while receiver.recv().await.is_some() {}

    assert_eq!(errors.lock().unwrap().len(), 1);
    assert!(
        core.storage
            .get_active_scene_snapshot(&conversation_id)
            .unwrap()
            .is_none()
    );
    let messages = core.storage.load_messages(&conversation_id).unwrap();
    assert_eq!(messages.last().unwrap().status, MessageStatus::Generating);
    assert!(messages.last().unwrap().parts.is_empty());
}

struct CancelSceneUpdateProvider {
    step: AtomicUsize,
    phase2_started: Arc<tokio::sync::Notify>,
}

struct ErrorSceneUpdateProvider(AtomicUsize);

impl Provider for ErrorSceneUpdateProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        let step = self.0.fetch_add(1, Ordering::SeqCst);
        if step == 0 {
            Box::pin(async move {
                Ok(Box::pin(futures_util::stream::iter(vec![
                    ProviderEvent::ToolCallsRequested {
                        calls: vec![crate::tool::ToolCall {
                            id: "call-error".to_owned(),
                            name: "update_scene_state".to_owned(),
                            arguments: serde_json::json!({
                                "ops": [{
                                    "op": "set",
                                    "path": "scene.location",
                                    "value": "Should Not Commit"
                                }]
                            }),
                        }],
                        continuation: None,
                    },
                ])) as ProviderStream)
            })
        } else {
            Box::pin(async move { Err(CoreError::provider("injected provider failure")) })
        }
    }
}

#[tokio::test]
async fn provider_error_after_scene_tool_drops_pending_state() {
    let (_directory, core, conversation_id) = test_core();
    let (first_sender, mut first_receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "Start".to_owned(),
        Arc::new(ChannelSink(first_sender)),
    )
    .unwrap();
    run_to_completion(&mut first_receiver).await;
    let previous = crate::scene_state::SceneState {
        scene: crate::scene_state::EnvironmentState {
            location: Some("Stable Room".to_owned()),
            ..Default::default()
        },
        ..Default::default()
    };
    let active_scene_snapshot = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap();
    core.storage
        .update_scene_state_manually(
            &conversation_id,
            &previous,
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.id.as_str()),
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.revision),
        )
        .unwrap();
    let previous_snapshot = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap()
        .unwrap();

    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(ErrorSceneUpdateProvider(AtomicUsize::new(0))),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "error-scene".to_owned(),
        },
    };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "Fail after tool".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Failed { .. }
        ) {
            break;
        }
    }

    let active = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap()
        .unwrap();
    assert_eq!(active.id, previous_snapshot.id);
    assert_eq!(active.state, previous);
    let snapshot_count: i64 = core
        .storage
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM scene_state_snapshots WHERE conversation_id = ?1",
            [&conversation_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(snapshot_count, 1);
}

impl Provider for CancelSceneUpdateProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        let step = self.step.fetch_add(1, Ordering::SeqCst);
        if step == 0 {
            let events = vec![ProviderEvent::ToolCallsRequested {
                calls: vec![crate::tool::ToolCall {
                    id: "call-cancel".to_owned(),
                    name: "update_scene_state".to_owned(),
                    arguments: serde_json::json!({
                        "ops": [
                            {
                                "op": "set",
                                "path": "scene.location",
                                "value": "Cancelled Castle"
                            }
                        ]
                    }),
                }],
                continuation: None,
            }];
            Box::pin(
                async move { Ok(Box::pin(futures_util::stream::iter(events)) as ProviderStream) },
            )
        } else {
            let notify = Arc::clone(&self.phase2_started);
            Box::pin(async move {
                notify.notify_waiters();
                tokio::time::sleep(Duration::from_secs(30)).await;
                let events = vec![ProviderEvent::TextDelta("Halfway through...".to_owned())];
                Ok(Box::pin(futures_util::stream::iter(events)) as ProviderStream)
            })
        }
    }
}

#[tokio::test]
async fn generation_cancellation_drops_pending_scene_state() {
    let (_directory, core, conversation_id) = test_core();
    let phase2_started = Arc::new(tokio::sync::Notify::new());
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(CancelSceneUpdateProvider {
            step: AtomicUsize::new(0),
            phase2_started: Arc::clone(&phase2_started),
        }),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "cancel-updater".to_owned(),
        },
    };

    let (sender, mut receiver) = mpsc::unbounded_channel();
    let gen_id = core
        .start_text_generation(
            conversation_id.clone(),
            "Go inside".to_owned(),
            Arc::new(ChannelSink(sender)),
        )
        .unwrap();

    phase2_started.notified().await;

    assert!(core.cancel_generation(&gen_id).unwrap());
    loop {
        if matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Cancelled { .. }
        ) {
            break;
        }
    }

    // Ensure NO scene snapshot was committed!
    let active_snap = core
        .storage
        .get_active_scene_snapshot(&conversation_id)
        .unwrap();
    assert!(active_snap.is_none());
}

#[tokio::test]
async fn scene_state_disabled_strips_tool_and_injection() {
    let (_directory, core, conversation_id) = test_core();
    // Disable scene state feature
    let mut settings = core.storage.get_scene_state_settings().unwrap();
    settings.enabled = false;
    core.storage.set_scene_state_settings(&settings).unwrap();

    // Verify prompt inspection does NOT include scene state
    let inspection = core.inspect_prompt(&conversation_id, "Hello").unwrap();
    assert!(
        !inspection
            .iter()
            .any(|e| matches!(e.source, crate::prompt::PromptSource::SceneState { .. }))
    );

    let captured = Arc::new(Mutex::new(None));
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: Arc::new(CaptureSceneRequestProvider {
            captured: Arc::clone(&captured),
        }),
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "capture-disabled".to_owned(),
        },
    };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "Hello".to_owned(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    run_to_completion(&mut receiver).await;

    let (prompt, schema) = captured.lock().unwrap().clone().unwrap();
    assert!(!prompt.contains("Current Scene State"));
    assert_eq!(schema, serde_json::Value::Null);
    assert!(
        core.storage
            .get_active_scene_snapshot(&conversation_id)
            .unwrap()
            .is_none()
    );
}

#[test]
fn restore_active_profile_consistency() {
    let (_dir, core, _) = test_core();
    let row = crate::storage::provider_profiles::ProviderProfileRow {
        id: "review-profile".into(),
        display_name: "Review".into(),
        kind: "openai_compatible".into(),
        base_url: "https://example.invalid/v1".into(),
        model: "review-model".into(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 0,
        created_at_ms: 1,
        updated_at_ms: 1,
        reasoning_effort: None,
        use_responses_api: false,
    };
    core.storage.insert_provider_profile(&row).unwrap();
    core.activate_provider_profile(&row.id, "synthetic-review-key")
        .unwrap();
    let backup = core.prepare_full_backup().unwrap();
    core.apply_restore(&backup.local_path).unwrap();
    assert_eq!(
        core.provider_summary().unwrap().kind,
        ProviderKind::Unconfigured
    );
    assert_eq!(
        core.storage.get_active_provider_profile_id().unwrap(),
        None,
        "Unconfigured runtime must not report a real profile as active"
    );
}

#[test]
fn restore_logging_settings_consistency() {
    let (_dir, core, _) = test_core();
    let backup = core.prepare_full_backup().unwrap();
    let settings = crate::logging::LoggingSettings {
        context_enabled: true,
        ..Default::default()
    };
    {
        let conn = core.storage.lock().unwrap();
        crate::moments::storage::save_business_setting(
            &conn,
            crate::logging::BUSINESS_KEY_LOGGING,
            &serde_json::to_string(&settings).unwrap(),
        )
        .unwrap();
    }
    core.logs.apply_settings(settings).unwrap();
    core.apply_restore(&backup.local_path).unwrap();
    let persisted = {
        let conn = core.storage.lock().unwrap();
        crate::moments::storage::load_business_setting(&conn, crate::logging::BUSINESS_KEY_LOGGING)
            .unwrap()
            .and_then(|raw| serde_json::from_str::<crate::logging::LoggingSettings>(&raw).ok())
            .unwrap_or_default()
    };
    assert!(!persisted.context_enabled);
    assert_eq!(
        core.logs.settings(),
        persisted,
        "Runtime logging settings must match the restored database"
    );
}

#[tokio::test]
async fn native_protocols_complete_image_tool_roundtrips_and_persist_signed_continuations() {
    use crate::api::providers::{ModelInput, RequestHeader, SupplierInput};
    use serde_json::json;
    for claude in [true, false] {
        let (directory, core, conversation) = test_core();
        let events = if claude {
            vec![
                json!({"type":"message_start","message":{"usage":{"input_tokens":10}}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":"signed-thought"}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Checking image"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call-native","name":"echo","input":{"text":"echoed"}}}),
                json!({"type":"content_block_stop","index":1}),
                json!({"type":"message_delta","delta":{},"usage":{"output_tokens":5}}),
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":10}}),
                json!({"type":"message_stop"}),
            ]
        } else {
            vec![
                json!({"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":5,"totalTokenCount":15}}),
                json!({"candidates":[{"content":{"parts":[{"text":"Checking image","thought":true,"thoughtSignature":"signed-thought"},{"functionCall":{"id":"call-native","name":"echo","args":{"text":"echoed"}},"thoughtSignature":"signed-call"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":10,"totalTokenCount":20}}),
            ]
        };
        let final_events = if claude {
            vec![
                json!({"type":"message_start","message":{"usage":{"input_tokens":20}}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":"done"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{},"usage":{"output_tokens":0}}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
                json!({"type":"message_stop"}),
            ]
        } else {
            vec![
                json!({"usageMetadata":{"promptTokenCount":20,"candidatesTokenCount":0,"totalTokenCount":20}}),
                json!({"candidates":[{"content":{"parts":[{"text":"done"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":20,"candidatesTokenCount":1,"totalTokenCount":21}}),
            ]
        };
        let responses = [events, final_events]
            .into_iter()
            .map(|events| TestResponse {
                status: 200,
                reason: "OK",
                content_type: "text/event-stream",
                chunks: events
                    .into_iter()
                    .map(|event| (Duration::ZERO, format!("data: {event}\n\n").into_bytes()))
                    .collect(),
            })
            .collect();
        let mut server = sequence_test_server(responses).await;
        let protocol = if claude {
            "claude_messages"
        } else {
            "gemini_generate_content"
        };
        let supplier = SupplierInput {
            display_name: "Native".into(),
            kind: if claude { "claude" } else { "gemini" }.into(),
            base_url: server.base_url.clone(),
            allow_insecure_http: true,
            custom_body: r#"{"custom_option":{"a":1,"b":2}}"#.into(),
        };
        let model = ModelInput {
            display_name: "Alias".into(),
            model: "upstream".into(),
            protocol: protocol.into(),
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            custom_body: r#"{"custom_option":{"a":3}}"#.into(),
            vision: Some(true),
            tools: Some(true),
            reasoning: Some(true),
            favorite: false,
            single_system_message: false,
        };
        let options = crate::api::providers::options(
            &supplier,
            &model,
            &[
                RequestHeader {
                    name: "X-Test".into(),
                    value: "provider".into(),
                },
                RequestHeader {
                    name: "x-test".into(),
                    value: "model".into(),
                },
            ],
        )
        .unwrap();
        *core.provider.lock().unwrap() = ActiveProvider {
            instance: crate::provider::catalog::build(&supplier, &model, "test-key", options)
                .unwrap(),
            summary: ProviderSummary {
                kind: if claude {
                    ProviderKind::Claude
                } else {
                    ProviderKind::GeminiGenerateContent
                },
                base_url: Some(server.base_url.clone()),
                model: "upstream".into(),
            },
        };
        let image = directory.path().join("native.png");
        std::fs::write(&image, crate::asset::tests::MIN_PNG).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let generation = core
            .start_generation(
                conversation.clone(),
                "Use echo and inspect the image".into(),
                vec![image.to_str().unwrap().into()],
                Arc::new(ChannelSink(sender)),
            )
            .unwrap();
        let mut usage = None;
        loop {
            match next_event(&mut receiver).await {
                GenerationEvent::UsageUpdated {
                    input_tokens,
                    output_tokens,
                    total_tokens,
                    ..
                } => {
                    usage = Some((input_tokens, output_tokens, total_tokens));
                }
                GenerationEvent::Completed { .. } => break,
                GenerationEvent::Failed { error, .. } => panic!("{protocol} failed: {error:?}"),
                _ => (),
            }
        }
        assert_eq!(
            usage,
            Some((Some(30), Some(11), if claude { None } else { Some(41) }))
        );
        let first = server.requests.recv().await.unwrap();
        assert!(first.contains("x-test: model"));
        let first = request_json(&first);
        assert_eq!(first["custom_option"], json!({"a":3,"b":2}));
        assert!(
            first
                .to_string()
                .contains(if claude { "image/png" } else { "inlineData" })
        );
        let second = request_json(&server.requests.recv().await.unwrap()).to_string();
        assert!(second.contains("signed-thought"));
        assert!(second.contains("call-native"));
        assert!(second.contains("echoed"));
        assert_eq!(
            core.storage.load_tool_runs(&generation).unwrap()[0].status,
            ToolRunStatus::Completed
        );
        drop(core);
        let reopened = Storage::open(directory.path()).unwrap();
        let continuations = reopened
            .load_provider_continuations(&conversation, protocol)
            .unwrap();
        assert_eq!(continuations.len(), 1);
        assert!(continuations[0].payload.contains("signed-thought"));
        assert!(continuations[0].payload.contains("done"));
    }
}

struct BudgetToolProvider(AtomicUsize);

impl Provider for BudgetToolProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Ok(Box::pin(futures_util::stream::iter(vec![
                ProviderEvent::ToolCallsRequested {
                    calls: vec![crate::tool::ToolCall {
                        id: "large-echo".into(),
                        name: "echo".into(),
                        arguments: serde_json::json!({"text": "x".repeat(16000)}),
                    }],
                    continuation: None,
                },
            ])) as ProviderStream)
        })
    }
}

#[tokio::test]
async fn tool_definitions_and_tool_continuations_cannot_bypass_prompt_budget() {
    let (_directory, core, conversation_id) = test_core();
    let provider = Arc::new(BudgetToolProvider(AtomicUsize::new(0)));
    core.provider.lock().unwrap().instance = provider.clone();
    let prompt_tokens = core
        .assemble_prompt(&conversation_id, "hello", None)
        .unwrap()
        .messages
        .iter()
        .map(crate::prompt::estimator::estimate_canonical_message_tokens)
        .sum::<u64>();
    let tool_tokens = crate::prompt::estimator::estimate_tool_definitions_tokens(
        &core.chat_tool_definitions(&conversation_id).unwrap(),
    );
    assert!(tool_tokens > 0);
    core.configure_prompt_budget(Some(prompt_tokens + 64), Some(64))
        .unwrap();
    assert!(core.inspect_prompt(&conversation_id, "hello").is_err());
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "hello".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    loop {
        if let GenerationEvent::Failed { error, .. } = next_event(&mut receiver).await {
            assert_eq!(error.code, "prompt_budget_exceeded");
            break;
        }
    }
    assert_eq!(provider.0.load(Ordering::SeqCst), 0);

    // Enough for a complete first request, but not the later tool transcript.
    core.configure_prompt_budget(Some(prompt_tokens + tool_tokens + 128), Some(64))
        .unwrap();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_text_generation(
        conversation_id.clone(),
        "hello".into(),
        Arc::new(ChannelSink(sender)),
    )
    .unwrap();
    let mut saw_completed_tool = false;
    loop {
        match next_event(&mut receiver).await {
            GenerationEvent::ToolStateUpdated {
                status: ToolStateView::Completed,
                ..
            } => saw_completed_tool = true,
            GenerationEvent::Failed { error, .. } => {
                assert_eq!(error.code, "prompt_budget_exceeded");
                break;
            }
            GenerationEvent::Completed { .. } => panic!("over-budget tool continuation completed"),
            _ => {}
        }
    }
    assert!(saw_completed_tool);
    assert_eq!(provider.0.load(Ordering::SeqCst), 1);
    assert_eq!(
        core.storage
            .load_messages(&conversation_id)
            .unwrap()
            .last()
            .unwrap()
            .status,
        MessageStatus::Failed
    );
}

#[tokio::test]
async fn detached_generation_recovers_snapshot_and_finishes_without_observers() {
    use crate::api::GenerationWatchUpdate;
    let (_directory, core, conversation) = test_core();
    let id = core
        .start_generation(
            conversation.clone(),
            "background response".into(),
            vec![],
            Arc::new(observation::DiscardSink),
        )
        .unwrap();
    let (_, mut observer) = core.observations.subscribe();
    let delta = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let GenerationWatchUpdate::Event {
                event: GenerationEvent::TextDelta { delta, .. },
                ..
            } = observer.recv().await.unwrap()
            {
                break delta;
            }
        }
    })
    .await
    .unwrap();
    drop(observer);
    assert!(core.reserve_conversation(&conversation).is_err());
    let (snapshot, observer) = core.observations.subscribe();
    let GenerationWatchUpdate::Snapshot { generations, .. } = snapshot else {
        panic!()
    };
    assert_eq!(generations[0].generation_id, id);
    assert!(generations[0].text.starts_with(&delta));
    drop(observer);
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if core.generation_state.lock().unwrap().sessions.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let messages = core.storage.load_messages(&conversation).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        vec![MessagePart::Text {
            text: "Mock response: background response".into()
        }]
    );
    let (terminal, _) = core.observations.subscribe();
    let GenerationWatchUpdate::Snapshot { generations, .. } = terminal else {
        panic!()
    };
    assert_eq!(generations[0].status, "completed");
    assert!(core.reserve_conversation(&conversation).is_ok());
    assert_eq!(core.observations.take_completed().len(), 1);
    assert!(core.observations.take_completed().is_empty());
}

#[tokio::test]
async fn detached_generation_only_stops_on_explicit_cancel() {
    use crate::api::GenerationWatchUpdate;
    let (_directory, core, conversation) = test_core();
    let id = core
        .start_generation(
            conversation.clone(),
            "background cancellation".into(),
            vec![],
            Arc::new(observation::DiscardSink),
        )
        .unwrap();
    assert!(core.cancel_generation(&id).unwrap());
    let (initial, mut observer) = core.observations.subscribe();
    let already_cancelled = matches!(initial, GenerationWatchUpdate::Snapshot { generations, .. } if generations[0].status == "cancelled");
    tokio::time::timeout(Duration::from_secs(3), async {
        if already_cancelled {
            return;
        }
        loop {
            if let GenerationWatchUpdate::Event {
                event: GenerationEvent::Cancelled { .. },
                ..
            } = observer.recv().await.unwrap()
            {
                break;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        core.storage.load_messages(&conversation).unwrap()[1].status,
        MessageStatus::Cancelled
    );
    assert!(core.reserve_conversation(&conversation).is_ok());
    assert!(core.observations.take_completed().is_empty());
}

#[test]
fn last_core_reference_can_be_released_on_its_owned_runtime() {
    assert!(tokio::runtime::Handle::try_current().is_err());
    let (_directory, core, _) = test_core();
    let handle = core.async_handle().clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    handle.spawn(async move {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(core)));
        sender.send(result.is_ok()).unwrap();
    });
    assert!(receiver.recv_timeout(Duration::from_secs(3)).unwrap());
}

#[test]
fn restore_rejects_invalid_logging_before_replacing_live_data() {
    let (_directory, core, conversation) = test_core();
    {
        let conn = core.storage.lock().unwrap();
        crate::moments::storage::save_business_setting(
            &conn,
            crate::logging::BUSINESS_KEY_LOGGING,
            r#"{"retention_days":366}"#,
        )
        .unwrap();
    }
    let backup = core.prepare_full_backup().unwrap();
    core.storage
        .rename_conversation(&conversation, "still live")
        .unwrap();
    let error = core.apply_restore(&backup.local_path).unwrap_err();
    assert_eq!(error.kind, CoreErrorKind::InvalidInput);
    assert_eq!(
        core.storage.list_conversations().unwrap()[0].title,
        "still live"
    );
    assert!(core.reserve_provider_mutation().is_ok());
}

#[test]
fn backup_api_keys_roundtrip_preserves_bindings_and_reopened_data() {
    let (_source_dir, source, _) = test_core();
    source.storage.create_conversation("backed up").unwrap();
    let keys = serde_json::json!({
        "profile.example.api_key": serde_json::json!({
            "api_key": "example-key", "target": "original-endpoint"
        }).to_string()
    })
    .to_string();
    let backup = source
        .prepare_full_backup_with_api_keys(Some(&keys))
        .unwrap();
    let (target_dir, target, _) = test_core();
    let restored = target.restore_backup(&backup.local_path).unwrap();
    assert!(restored.reinitialize_error.is_none());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(restored.api_keys_json.as_ref().unwrap())
            .unwrap(),
        serde_json::from_str::<serde_json::Value>(&keys).unwrap()
    );
    drop(target);
    let reopened = crate::storage::Storage::open(target_dir.path()).unwrap();
    assert_eq!(reopened.list_conversations().unwrap()[0].title, "backed up");
    let database = std::fs::read(target_dir.path().join("kevera.sqlite3")).unwrap();
    assert!(
        !database
            .windows(b"example-key".len())
            .any(|window| window == b"example-key")
    );
    let old_backup = source.prepare_full_backup().unwrap();
    assert!(
        source
            .restore_backup(&old_backup.local_path)
            .unwrap()
            .api_keys_json
            .is_none()
    );
}

#[tokio::test]
async fn interop_preset_preview_matches_dispatch_and_generation_types_reach_wire() {
    let (_dir, core, conversation) = test_core();
    let prompts = serde_json::json!({"name":"Wire preset","temperature":0.42,"top_p":0.8,"frequency_penalty":0.1,"presence_penalty":0.2,"openai_max_tokens":128,
        "prompts":[{"identifier":"normal","content":"NORMAL","injection_trigger":["normal"]},{"identifier":"swipe","content":"SWIPE","injection_trigger":["swipe"]},{"identifier":"regen","content":"REGEN","injection_trigger":["regenerate"]},{"identifier":"continue","content":"CONTINUE","injection_trigger":["continue"]},{"identifier":"chatHistory","marker":true}],
        "prompt_order":[{"character_id":100001,"order":[{"identifier":"normal","enabled":true},{"identifier":"swipe","enabled":true},{"identifier":"regen","enabled":true},{"identifier":"continue","enabled":true},{"identifier":"chatHistory","enabled":true}]}]});
    let preset = core
        .storage
        .import_st_preset(
            crate::preset::parse(&serde_json::to_vec(&prompts).unwrap(), "wire").unwrap(),
            true,
        )
        .unwrap();
    core.storage
        .update_conversation_profile(&conversation, None, None, &preset)
        .unwrap();
    let responses=(0..4).map(|_|TestResponse{status:200,reason:"OK",content_type:"text/event-stream",chunks:vec![(Duration::ZERO,b"data: {\"choices\":[{\"delta\":{\"content\":\"answer\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".to_vec())]}).collect();
    let mut server = sequence_test_server(responses).await;
    configure_network(&core, server.base_url.clone());
    let preview = core
        .inspect_prompt(&conversation, "HELLO")
        .unwrap()
        .into_iter()
        .map(|e| e.content)
        .collect::<Vec<_>>();
    for (index, expected) in ["NORMAL", "SWIPE", "CONTINUE", "NORMAL"]
        .into_iter()
        .enumerate()
    {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let sink = Arc::new(ChannelSink(sender));
        match index {
            0 => {
                core.start_text_generation(conversation.clone(), "HELLO".into(), sink)
                    .unwrap();
            }
            1 => {
                let assistant = core
                    .storage
                    .load_messages(&conversation)
                    .unwrap()
                    .last()
                    .unwrap()
                    .id
                    .clone();
                core.regenerate_assistant(conversation.clone(), assistant, sink)
                    .unwrap();
            }
            2 => {
                let assistant = core
                    .storage
                    .load_messages(&conversation)
                    .unwrap()
                    .last()
                    .unwrap()
                    .id
                    .clone();
                core.continue_generation(conversation.clone(), assistant, sink)
                    .unwrap();
            }
            _ => {
                let assistant = core
                    .storage
                    .load_messages(&conversation)
                    .unwrap()
                    .last()
                    .unwrap()
                    .clone();
                core.storage
                    .finish_generation(
                        assistant.generation_id.as_deref().unwrap(),
                        &assistant.id,
                        GenerationStatus::Failed,
                        &[],
                        Some(&CoreError::provider("failed reply")),
                    )
                    .unwrap();
                core.regenerate_assistant(conversation.clone(), assistant.id, sink)
                    .unwrap();
            }
        }
        run_to_completion(&mut receiver).await;
        let wire = request_json(&server.requests.recv().await.unwrap());
        assert_eq!(wire["temperature"], 0.42);
        assert_eq!(wire["top_p"], 0.8);
        assert_eq!(wire["frequency_penalty"], 0.1);
        assert_eq!(wire["presence_penalty"], 0.2);
        assert_eq!(wire["max_tokens"], 128);
        let content = wire["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["content"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(content[0], expected);
        assert!(!content.iter().any(|item| item == "REGEN"));
        if index == 0 {
            assert_eq!(content, preview);
        }
    }
}

#[tokio::test]
async fn trigger_rejects_unexpanded_helper_variable_macros_before_provider() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Macro fixture","description":"","personality":"","scenario":"",
        "first_mes":"State: {{format_message_variable::stat_data}}","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    struct Observe(Arc<AtomicUsize>);
    impl Provider for Observe {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    core.provider.lock().unwrap().instance = Arc::new(Observe(calls.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    // The Web hook passes the prompt through without expanding the macro-like
    // expression, so Core must refuse rather than send the literal placeholder.
    core.start_tavern_trigger(
        chat.id.clone(),
        core.tavern_epoch().unwrap(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, &chat.id, Some(identity_prompt)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    // The prompt hook runs before the session reports Started, so a rejected
    // expansion produces only the terminal failure.
    assert!(
        matches!(receiver.recv().await.unwrap(), GenerationEvent::Failed { error, terminal_persisted:true, .. } if error.code == "tavern_unsupported")
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let messages = core.storage.load_messages(&chat.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].status, MessageStatus::Failed);
    assert!(
        matches!(&messages[0].parts[0], MessagePart::Text{text} if text == "State: {{format_message_variable::stat_data}}")
    );
}

#[tokio::test]
async fn trigger_prompt_hook_expands_macro_like_before_provider() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Macro fixture","description":"","personality":"","scenario":"",
        "first_mes":"State: {{format_message_variable::stat_data}}","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    let captured = Arc::new(Mutex::new(Vec::new()));
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        chat.id.clone(),
        core.tavern_epoch().unwrap(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, &chat.id, Some(expand_macro_like)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    run_to_completion(&mut receiver).await;
    let messages = captured.lock().unwrap();
    let text = messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text)
                if text.contains("EXPANDED_STATE") =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .next()
        .expect("the greeting reached the provider");
    assert_eq!(text, "State: EXPANDED_STATE");
    assert!(!messages.iter().flat_map(|message| &message.parts).any(
        |part| matches!(part, crate::provider::CanonicalMessagePart::Text(text)
                if text.contains("format_message_variable"))
    ));
}

/// Simulates the Web `demacroOnPrompt` pass that the real host registers.
fn expand_macro_like(data: &mut serde_json::Value, _settings: &serde_json::Value) {
    const MACRO: &str = "{{format_message_variable::stat_data}}";
    if let Some(prompt) = data["prompt"].as_array_mut() {
        for message in prompt {
            if let Some(text) = message["content"].as_str()
                && let Some(head) = text.strip_suffix(MACRO)
            {
                message["content"] = serde_json::Value::String(format!("{head}EXPANDED_STATE"));
            }
        }
    }
}

/// Mirrors the fixed bridge, where the host callback and the public stream are
/// one ordered channel: the prompt request precedes `started` on it.
struct OrderedHostSink {
    core: Arc<CoreInner>,
    conversation_id: String,
    order: Arc<Mutex<Vec<String>>>,
    events: mpsc::UnboundedSender<GenerationEvent>,
}

impl tavern::TavernGenerationSink for OrderedHostSink {
    fn add(&self, event: serde_json::Value) {
        let kind = event["type"].as_str().unwrap_or_default().to_owned();
        self.order.lock().unwrap().push(kind.clone());
        if kind != "prompt" {
            return;
        }
        let mut data = event["data"].clone();
        expand_macro_like(&mut data, &event["settings"]);
        let _ = self.core.tavern_prompt_hooks.complete(
            &self.conversation_id,
            event["generation_id"].as_str().unwrap(),
            event["request_id"].as_str().unwrap(),
            &data.to_string(),
        );
    }
}

impl EventSink for OrderedHostSink {
    fn add(&self, event: GenerationEvent) {
        let kind = match &event {
            GenerationEvent::Started { .. } => "started",
            GenerationEvent::Completed { .. } => "completed",
            GenerationEvent::Failed { .. } => "failed",
            GenerationEvent::Cancelled { .. } => "cancelled",
            GenerationEvent::TextDelta { .. } => "delta",
            _ => "other",
        };
        self.order.lock().unwrap().push(kind.to_owned());
        let _ = self.events.send(event);
    }

    fn add_error(&self, error: CoreError) {
        panic!("unexpected event stream error: {error:?}");
    }
}

/// Never answers, like a host that lost the callback owning the wait.
struct SilentPromptSink {
    prompts: mpsc::UnboundedSender<String>,
}

impl tavern::TavernGenerationSink for SilentPromptSink {
    fn add(&self, event: serde_json::Value) {
        if event["type"] == "prompt" {
            let _ = self.prompts.send(
                event["generation_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }
}

#[tokio::test]
async fn trigger_prompt_request_precedes_started_on_the_same_host_channel() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Order fixture","description":"","personality":"","scenario":"",
        "first_mes":"State: {{format_message_variable::stat_data}}","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    let captured = Arc::new(Mutex::new(Vec::new()));
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let order = Arc::new(Mutex::new(Vec::new()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let sink = Arc::new(OrderedHostSink {
        core: Arc::clone(core),
        conversation_id: chat.id.clone(),
        order: Arc::clone(&order),
        events: sender,
    });
    let prepared = Arc::clone(&order);
    core.start_tavern_trigger(
        chat.id.clone(),
        core.tavern_epoch().unwrap(),
        sink.clone(),
        sink,
        None,
        move |event| {
            assert_eq!(event["type"], "history_prepared");
            prepared.lock().unwrap().push("history_prepared".to_owned());
        },
    )
    .await
    .unwrap();
    run_to_completion(&mut receiver).await;
    let order = order.lock().unwrap();
    // The prompt callback is owned by the host that triggered the generation,
    // so it must be observable before the session reports Started.
    assert_eq!(&order[..3], ["history_prepared", "prompt", "started"]);
    assert_eq!(order.last().unwrap(), "completed");
    assert_eq!(order.iter().filter(|kind| *kind == "prompt").count(), 1);
    drop(order);
    // The callback rewrote the request, not the saved chat.
    let messages = core.storage.load_messages(&chat.id).unwrap();
    assert!(matches!(&messages[0].parts[0], MessagePart::Text{text}
            if text == "State: {{format_message_variable::stat_data}}"));
    let request = captured.lock().unwrap();
    assert!(request.iter().flat_map(|message| &message.parts).any(
        |part| matches!(part, crate::provider::CanonicalMessagePart::Text(text)
                if text == "State: EXPANDED_STATE")
    ));
}

#[tokio::test]
async fn trigger_prompt_wait_is_released_by_cancelling_the_native_generation() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Cancel fixture","description":"","personality":"","scenario":"",
        "first_mes":"Cancel me","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    struct Observe(Arc<AtomicUsize>);
    impl Provider for Observe {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    core.provider.lock().unwrap().instance = Arc::new(Observe(calls.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let (prompts, mut requested) = mpsc::unbounded_channel();
    let generation = core
        .start_tavern_trigger(
            chat.id.clone(),
            core.tavern_epoch().unwrap(),
            Arc::new(ChannelSink(sender)),
            Arc::new(SilentPromptSink { prompts }),
            None,
            |_| {},
        )
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), requested.recv())
            .await
            .expect("prompt request timed out")
            .unwrap(),
        generation
    );
    assert!(core.cancel_generation(&generation).unwrap());
    assert!(matches!(
        next_event(&mut receiver).await,
        GenerationEvent::Cancelled { .. }
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let messages = core.storage.load_messages(&chat.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].status, MessageStatus::Cancelled);
    let row: (String, String) = core
        .storage
        .lock()
        .unwrap()
        .query_row(
            "SELECT kind,status FROM generations WHERE id=?1",
            [&generation],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(row, ("trigger".to_owned(), "cancelled".to_owned()));
}

#[tokio::test]
async fn trigger_applies_the_web_worldbook_entry_removal_to_its_own_scan() {
    use serde_json::{Value, json};
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Filter","description":"","personality":"","scenario":"","first_mes":"OLD","mes_example":"",
        "extensions":{},"character_book":{"name":"FilterLore","entries":[
            {"id":1,"keys":[],"enabled":true,"constant":true,"content":"KEEP_ENTRY"},
            {"id":2,"keys":[],"enabled":true,"constant":true,"content":"DROP_ENTRY"}
        ]}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    core.configure_prompt_budget(Some(4096), Some(256)).unwrap();
    let epoch = core.tavern_epoch().unwrap();
    let snapshot = core.storage.load_tavern_snapshot(&chat.id, &epoch).unwrap();
    let entries = snapshot["worldbooks"]["entries"]
        .as_array()
        .unwrap()
        .clone();
    let dropped = entries
        .iter()
        .find(|entry| entry["content"] == "DROP_ENTRY")
        .expect("imported entry is bound");
    let key = json!({"world": dropped["world"], "uid": dropped["uid"]});
    let evaluate = |context: &Value| {
        crate::prompt::tavern_input::evaluate_serialized(
            &context.to_string(),
            "prepareHistory",
            &CancellationToken::new(),
        )
        .unwrap()
    };
    // The Web adapter publishes the scan's activation and strips it before the
    // plan crosses to Core, so the plan Core compares has the stripped shape.
    let evaluate_plan = |result: Value| {
        assert!(
            result["activated"]
                .as_array()
                .is_some_and(|value| !value.is_empty())
        );
        let mut result = result;
        result.as_object_mut().unwrap().remove("activated");
        result
    };
    let context = core
        .tavern_history_context(&chat.id, &epoch, "", None, &Default::default())
        .unwrap();
    let expected = json!([
        context["snapshot"]["variables"]["global"]["version"],
        context["snapshot"]["variables"]["chat"]["version"]
    ]);
    // Without the listener decision both real entries activate.
    let unfiltered = evaluate(&context);
    let activated = format!(
        "{}{}",
        unfiltered["worldbook"]["before"].as_str().unwrap(),
        unfiltered["worldbook"]["after"].as_str().unwrap()
    );
    assert!(activated.contains("KEEP_ENTRY"), "{activated}");
    assert!(activated.contains("DROP_ENTRY"), "{activated}");
    let mut filtered = context.clone();
    filtered["worldbook_removed"] = json!([key]);
    let result = evaluate(&filtered);
    assert_eq!(result["worldbook"]["after"].as_str().unwrap(), "KEEP_ENTRY");
    let plan = json!({"transcript":context["transcript"], "expected":expected,
        "result":evaluate_plan(result), "worldbook_removed":[key]});
    let captured = Arc::new(Mutex::new(Vec::new()));
    struct Capture(Arc<Mutex<Vec<crate::provider::CanonicalMessage>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.messages.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        chat.id.clone(),
        epoch.clone(),
        Arc::new(ChannelSink(sender.clone())),
        prompt_sink(core, &chat.id, Some(identity_prompt)),
        Some(serde_json::from_value(plan).unwrap()),
        |_| {},
    )
    .await
    .unwrap();
    run_to_completion(&mut receiver).await;
    let text = captured
        .lock()
        .unwrap()
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            crate::provider::CanonicalMessagePart::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("KEEP_ENTRY"), "{text}");
    assert!(!text.contains("DROP_ENTRY"), "{text}");

    // A filter key that no bound entry matches is a stale binding, not a filter.
    let mut unknown = context.clone();
    unknown["worldbook_removed"] = json!([{"world":"FilterLore","uid":9999}]);
    let unknown_result = evaluate(&unknown);
    assert_eq!(
        core.start_tavern_trigger(
            chat.id.clone(),
            epoch.clone(),
            Arc::new(ChannelSink(sender)),
            prompt_sink(core, &chat.id, Some(identity_prompt)),
            Some(
                serde_json::from_value(json!({"transcript":context["transcript"],
                    "expected":expected, "result":evaluate_plan(unknown_result),
                    "worldbook_removed":[{"world":"FilterLore","uid":9999}]}))
                .unwrap()
            ),
            |_| panic!("unknown worldbook entry acknowledged")
        )
        .await
        .unwrap_err()
        .code,
        "tavern_conflict"
    );
}

/// Simulates the Web listener that overrides request sampling through
/// CHAT_COMPLETION_SETTINGS_READY.
fn override_sampling(data: &mut serde_json::Value, _settings: &serde_json::Value) {
    data["sampling"] = serde_json::json!({"temperature": 0.11, "max_tokens": 77});
}

/// Simulates a listener using a knob Core cannot honour.
fn unsupported_sampling(data: &mut serde_json::Value, _settings: &serde_json::Value) {
    data["sampling"] = serde_json::json!({"top_k": 40});
}

/// Simulates a listener that accepts every tool Core resolved for the request.
fn keep_resolved_tools(data: &mut serde_json::Value, settings: &serde_json::Value) {
    data["tools"] = settings["tools"].clone();
}

/// Simulates a listener that drops the first resolved tool.
fn drop_first_tool(data: &mut serde_json::Value, settings: &serde_json::Value) {
    let kept = settings["tools"]
        .as_array()
        .map(|tools| tools[1..].to_vec())
        .unwrap_or_default();
    data["tools"] = serde_json::Value::Array(kept);
}

/// Simulates a listener advertising a tool Kevera's runtime cannot execute.
fn invent_tool(data: &mut serde_json::Value, _settings: &serde_json::Value) {
    data["tools"] = serde_json::json!([{"type":"function","function":{
        "name":"invented","description":"","parameters":{}
    }}]);
}

/// Simulates a listener rewriting a definition Core owns.
fn redefine_tool(data: &mut serde_json::Value, settings: &serde_json::Value) {
    let mut tools = settings["tools"].as_array().cloned().unwrap_or_default();
    if let Some(first) = tools.first_mut() {
        first["function"]["description"] = serde_json::json!("hijacked");
    }
    data["tools"] = serde_json::Value::Array(tools);
}

#[tokio::test]
async fn trigger_prompt_hook_applies_chat_completion_sampling_overrides() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Sampling fixture","description":"","personality":"","scenario":"",
        "first_mes":"Plain greeting","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    let captured = Arc::new(Mutex::new(None));
    struct Capture(Arc<Mutex<Option<crate::provider::SamplingParameters>>>);
    impl Provider for Capture {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            *self.0.lock().unwrap() = request.sampling.clone();
            crate::provider::MockProvider::default().generate(request)
        }
    }
    core.provider.lock().unwrap().instance = Arc::new(Capture(captured.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        chat.id.clone(),
        core.tavern_epoch().unwrap(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, &chat.id, Some(override_sampling)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    run_to_completion(&mut receiver).await;
    let sampling = captured.lock().unwrap().clone().expect("sampling was sent");
    assert_eq!(sampling.temperature, Some(0.11));
    assert_eq!(sampling.max_output_tokens, Some(77));
    assert_eq!(sampling.top_p, None);
    assert_eq!(sampling.presence_penalty, None);
}

#[tokio::test]
async fn trigger_rejects_unsupported_chat_completion_settings_before_provider() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Sampling rejection","description":"","personality":"","scenario":"",
        "first_mes":"Plain greeting","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    struct Observe(Arc<AtomicUsize>);
    impl Provider for Observe {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    core.provider.lock().unwrap().instance = Arc::new(Observe(calls.clone()));
    let (sender, mut receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        chat.id.clone(),
        core.tavern_epoch().unwrap(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, &chat.id, Some(unsupported_sampling)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    assert!(matches!(
        next_event(&mut receiver).await,
        GenerationEvent::Failed { error, .. } if error.code == "tavern_unsupported"
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let messages = core.storage.load_messages(&chat.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].status, MessageStatus::Failed);
}

/// Captures the tool definitions the provider was actually asked to advertise.
struct ToolCapture(Arc<Mutex<Vec<String>>>);

impl Provider for ToolCapture {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        *self.0.lock().unwrap() = request
            .tool_definitions
            .iter()
            .map(|definition| definition.name.clone())
            .collect();
        crate::provider::MockProvider::default().generate(request)
    }
}

fn tool_capture() -> (Arc<Mutex<Vec<String>>>, Arc<ToolCapture>) {
    let names = Arc::new(Mutex::new(Vec::new()));
    (names.clone(), Arc::new(ToolCapture(names)))
}

async fn start_trigger_with_prompt(
    core: &Arc<CoreInner>,
    chat_id: &str,
    rewrite: fn(&mut serde_json::Value, &serde_json::Value),
) -> mpsc::UnboundedReceiver<GenerationEvent> {
    let (sender, receiver) = mpsc::unbounded_channel();
    core.start_tavern_trigger(
        chat_id.to_owned(),
        core.tavern_epoch().unwrap(),
        Arc::new(ChannelSink(sender)),
        prompt_sink(core, chat_id, Some(rewrite)),
        None,
        |_| {},
    )
    .await
    .unwrap();
    receiver
}

#[tokio::test]
async fn trigger_prompt_hook_projects_the_resolved_tools_and_applies_a_filter() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Tool fixture","description":"","personality":"","scenario":"",
        "first_mes":"Plain greeting","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let chat = api.create_character_chat(character.id, Some(0)).unwrap();
    let core = &api.inner;
    let resolved = core.chat_tool_definitions(&chat.id).unwrap();
    assert!(!resolved.is_empty(), "fixture expects a runtime tool");
    let (names, capture) = tool_capture();
    core.provider.lock().unwrap().instance = capture;

    // A listener that keeps every projected tool leaves the request untouched.
    let mut receiver = start_trigger_with_prompt(core, &chat.id, keep_resolved_tools).await;
    run_to_completion(&mut receiver).await;
    assert_eq!(
        *names.lock().unwrap(),
        resolved
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>()
    );

    // A listener that drops the first projected tool shrinks the advertised set.
    let mut receiver = start_trigger_with_prompt(core, &chat.id, drop_first_tool).await;
    run_to_completion(&mut receiver).await;
    assert_eq!(
        *names.lock().unwrap(),
        resolved[1..]
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn trigger_rejects_tools_kevera_does_not_own_before_provider() {
    let directory = tempfile::tempdir().unwrap();
    let api = crate::api::core::KeveraCore::open(directory.path().to_str().unwrap().into(), false)
        .unwrap();
    let card = serde_json::json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
        "name":"Tool rejection","description":"","personality":"","scenario":"",
        "first_mes":"Plain greeting","mes_example":"","extensions":{}
    }});
    let character = api
        .import_character_card(serde_json::to_vec(&card).unwrap())
        .unwrap();
    let core = &api.inner;
    struct Observe(Arc<AtomicUsize>);
    impl Provider for Observe {
        fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::provider::MockProvider::default().generate(request)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    core.provider.lock().unwrap().instance = Arc::new(Observe(calls.clone()));
    for rewrite in [invent_tool, redefine_tool] {
        let chat = api
            .create_character_chat(character.id.clone(), Some(0))
            .unwrap();
        let mut receiver = start_trigger_with_prompt(core, &chat.id, rewrite).await;
        assert!(matches!(
            next_event(&mut receiver).await,
            GenerationEvent::Failed { error, .. } if error.code == "tavern_unsupported"
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let messages = core.storage.load_messages(&chat.id).unwrap();
        assert_eq!(messages[1].status, MessageStatus::Failed);
    }
}
