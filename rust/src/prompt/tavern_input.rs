//! Bounded assistant text preparation; storage owns the resulting variable writes.
use crate::error::CoreError;
use rquickjs::{Context, Function, Module, Runtime};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreparedInput {
    pub text: String,
    pub variables: serde_json::Map<String, Value>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InputPlan {
    pub user_input: String,
    pub expected: Vec<crate::tavern::TavernVariableVersion>,
    pub result: PreparedInput,
}

#[derive(Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreparedTexts {
    pub texts: Vec<String>,
    pub variables: serde_json::Map<String, Value>,
}

/// Classic macros for native prompt fields. One `seed` and one `time` stamp per
/// request keep `{{random}}` and the host clock macros reproducible across every
/// evaluation of that request; without them the evaluator keeps rejecting them.
pub(crate) fn evaluate_prompt_texts(
    snapshot: &Value,
    texts: &[String],
    seed: &str,
    time: &str,
    cancellation: &CancellationToken,
) -> Result<PreparedTexts, CoreError> {
    serde_json::from_value(evaluate(
        snapshot,
        json!({"texts": texts, "seed": seed, "time": time}),
        "evaluatePromptTexts",
        cancellation,
    )?)
    .map_err(|_| CoreError::internal("Invalid expanded prompt fields"))
}

pub(crate) fn prepare(
    snapshot: &Value,
    text: &str,
    send_if_empty: &str,
    cancellation: &CancellationToken,
) -> Result<PreparedInput, CoreError> {
    serde_json::from_value(evaluate(
        snapshot,
        json!({"text": text, "sendIfEmpty": send_if_empty}),
        "prepare",
        cancellation,
    )?)
    .map_err(|_| CoreError::internal("Invalid prepared input variables"))
}

pub(crate) fn evaluate(
    snapshot: &Value,
    mut input: Value,
    function: &str,
    cancellation: &CancellationToken,
) -> Result<Value, CoreError> {
    if cancellation.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    input["snapshot"] = text_snapshot(snapshot);
    let input = input.to_string();
    evaluate_serialized(&input, function, cancellation)
}

pub(crate) fn text_snapshot(snapshot: &Value) -> Value {
    // Script source, message data and inactive swipe text are not macro inputs.
    let messages: Vec<_> = snapshot["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|message| {
            json!({
                "text": message["text"], "role": message["role"], "swipe_id": message["swipe_id"],
                "swipes": {"length": message["swipes"].as_array().map_or(0, Vec::len)},
            })
        })
        .collect();
    json!({
        // {{pick}} is stable per chat in ST, so the projection carries its identity.
        "conversation_id": snapshot["conversation_id"],
        "macro_environment": snapshot["macro_environment"], "messages": messages,
        "depth_prompt": snapshot["depth_prompt"],
        "creator_notes": snapshot["creator_notes"],
        "character_version": snapshot["character_version"],
        "greetings": snapshot["greetings"],
        "host_budget": snapshot["host_budget"],
        "worldbooks": snapshot["worldbooks"],
        "outlets": snapshot["outlets"],
        "greetings": snapshot["greetings"],
        "regexes": snapshot["regexes"], "variables": {
            "chat": snapshot["variables"]["chat"], "global": snapshot["variables"]["global"],
        },
    })
}

pub(crate) fn evaluate_serialized(
    input: &str,
    function: &str,
    cancellation: &CancellationToken,
) -> Result<Value, CoreError> {
    if input.len() > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    let runtime =
        Runtime::new().map_err(|_| CoreError::internal("Unable to create prompt text runtime"))?;
    runtime.set_memory_limit(64 * 1024 * 1024);
    runtime.set_max_stack_size(512 * 1024);
    // A full card scans many worldbook entries and history fields. The real
    // Cyberpunk card needs about one second here; scalar macro calls stay short.
    let execution_limit = if function == "prepareHistory" {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(250)
    };
    let deadline = Instant::now() + execution_limit;
    let interrupt = cancellation.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        interrupt.is_cancelled() || Instant::now() >= deadline
    })));
    // No external loader, IO or user code. The one pure host function keeps the
    // history budget on Core's existing token estimator.
    let context = Context::full(&runtime)
        .map_err(|_| CoreError::internal("Unable to create prompt text context"))?;
    let result: rquickjs::Result<String> = context.with(|ctx| {
        ctx.globals().set(
            "__keveraTextTokens",
            Function::new(ctx.clone(), |text: String| {
                if text.is_empty() {
                    0
                } else {
                    super::estimator::estimate_text_tokens(&text)
                        + super::estimator::MESSAGE_OVERHEAD_TOKENS
                }
            })?,
        )?;
        for (name, source) in [
            (
                "kevera/upstream/st/macros.js",
                include_str!("../../../tavern/upstream/st/macros.js"),
            ),
            (
                "kevera/upstream/st/regex.js",
                include_str!("../../../tavern/upstream/st/regex.js"),
            ),
            (
                "kevera/upstream/st/worldbook.js",
                include_str!("../../../tavern/upstream/st/worldbook.js"),
            ),
            (
                "kevera/upstream/st/output.js",
                include_str!("../../../tavern/upstream/st/output.js"),
            ),
            (
                "kevera/upstream/st/character_fields.js",
                include_str!("../../../tavern/upstream/st/character_fields.js"),
            ),
            (
                "kevera/macro_environment.js",
                include_str!("../../../tavern/macro_environment.js"),
            ),
        ] {
            Module::declare(ctx.clone(), name, source)?;
        }
        let module = Module::declare(
            ctx,
            "kevera/input.js",
            include_str!("../../../tavern/input.js"),
        )?;
        let (module, ready) = module.eval()?;
        ready.finish::<()>()?;
        let prepare: Function = module.get(function)?;
        prepare.call((input,))
    });
    if cancellation.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    // Never expose JS exception messages: they can contain private input/regex text.
    let result = result.map_err(|_| {
        CoreError::invalid_input(format!(
            "Assistant text macro/regex failed or exceeded its {} ms / 64 MiB execution limit",
            execution_limit.as_millis(),
        ))
    })?;
    if result.len() > crate::preset::MAX_PRESET_BYTES {
        return Err(CoreError::prompt_expansion_limit());
    }
    let result: Value = serde_json::from_str(&result)
        .map_err(|_| CoreError::internal("Invalid prompt text result"))?;
    if result["unsupported"] == true {
        return Err(CoreError::tavern_unsupported(
            "Assistant text requires an unsupported host macro dependency",
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_preview_budget_matches_core_estimator_at_unicode_boundaries() {
        let directory = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(directory.path()).unwrap();
        let conversation = storage.create_conversation("Token preview").unwrap();
        let snapshot = storage
            .load_tavern_snapshot(&conversation.id, "test")
            .unwrap();
        let cancellation = CancellationToken::new();
        for scalar in [
            0x7f, 0x80, 0x7ff, 0x800, 0x2fff, 0x3000, 0x303f, 0x3040, 0x309f, 0x30a0, 0x30ff,
            0x3400, 0x4dbf, 0x4e00, 0x9fff, 0xac00, 0xd7af, 0xf900, 0xfaff, 0xff00, 0xffef,
            0x1f600, 0x20000, 0x2a6df,
        ] {
            let text = format!("abc{}", char::from_u32(scalar).unwrap());
            let cost = super::super::estimator::estimate_text_tokens(&text) + 4;
            for budget in [cost - 1, cost] {
                let context = json!({"snapshot":text_snapshot(&snapshot), "history":[{"id":"m","role":"user","name":"User","content":text}],
                    "settings":{},"user_input":"","include_history":true,"input_inside_history":false,"history_budget":budget}).to_string();
                let actual =
                    evaluate_serialized(&context, "prepareHistory", &cancellation).unwrap();
                let preview =
                    evaluate_serialized(&context, "prepareHistoryPreview", &cancellation).unwrap();
                assert_eq!(actual, preview, "U+{scalar:X}, budget={budget}");
                assert_eq!(
                    actual["messages"].as_array().unwrap().len(),
                    usize::from(budget == cost)
                );
            }
        }
    }

    #[test]
    fn input_uses_js_text_semantics_and_interrupts_pathological_patterns() {
        let directory = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(directory.path()).unwrap();
        let conversation = storage.create_conversation("Text input").unwrap();
        let mut snapshot = storage
            .load_tavern_snapshot(&conversation.id, "test")
            .unwrap();
        let cancellation = CancellationToken::new();
        snapshot["regexes"]["global"]["rules"] = json!([{
            "id":"utf16", "findRegex":"/./g", "replaceString":"x", "placement":[1],
            "promptOnly":true, "substituteRegex":0, "trimStrings":[]
        }]);
        assert_eq!(
            prepare(&snapshot, "😀", "", &cancellation).unwrap().text,
            "xx"
        );
        assert_eq!(
            prepare(&snapshot, "", " a ", &cancellation).unwrap().text,
            "x"
        );
        snapshot["regexes"]["global"]["rules"][0]["findRegex"] = json!("/^(a+)+$/");
        let start = Instant::now();
        assert_eq!(
            prepare(
                &snapshot,
                &format!("{}!", "a".repeat(40)),
                "",
                &cancellation
            )
            .unwrap_err()
            .code,
            "invalid_input"
        );
        assert!(start.elapsed() < Duration::from_secs(3));
        cancellation.cancel();
        assert_eq!(
            prepare(&snapshot, "a", "", &cancellation).unwrap_err().kind,
            crate::error::CoreErrorKind::Cancelled
        );
    }
}
