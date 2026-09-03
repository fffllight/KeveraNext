use std::fs;

use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::{
    domain::{GenerationStatus, MessagePart, MessageRole, MessageStatus, SearchResultSource},
    mcp::McpConfig,
    prompt::ExampleDialogueTurn,
    provider::ProviderContinuation,
    tool::{ToolCall, ToolResult, ToolRunStatus},
};

#[test]
fn messages_survive_reopen_and_keep_order() {
    let directory = tempfile::tempdir().unwrap();
    let conversation_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let conversation = storage.create_conversation("Test").unwrap();
        conversation_id = conversation.id;
        let started = storage
            .start_generation(&conversation_id, "hello", &[], "mock")
            .unwrap();
        storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "world".to_owned(),
                }],
                None,
            )
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, MessageRole::User);
    assert_eq!(messages[1].role, MessageRole::Assistant);
    assert_eq!(
        messages[1].parts,
        vec![MessagePart::Text {
            text: "world".to_owned()
        }]
    );
}

#[test]
fn reopening_marks_nonterminal_generation_interrupted() {
    let directory = tempfile::tempdir().unwrap();
    let conversation_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let conversation = storage.create_conversation("Test").unwrap();
        conversation_id = conversation.id;
        storage
            .start_generation(&conversation_id, "hello", &[], "mock")
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Interrupted);
    assert!(matches!(messages[1].parts[0], MessagePart::Error { .. }));
}

#[test]
fn provider_continuation_is_committed_with_completed_message() {
    let directory = tempfile::tempdir().unwrap();
    let conversation_id;
    let assistant_message_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        conversation_id = storage.create_conversation("Test").unwrap().id;
        let started = storage
            .start_generation(&conversation_id, "hello", &[], "gemini_interactions")
            .unwrap();
        assistant_message_id = started.assistant_message_id.clone();
        let continuation = ProviderContinuation {
            owner_message_id: started.assistant_message_id.clone(),
            provider: "gemini_interactions".to_owned(),
            model: "gemini-test".to_owned(),
            schema_version: 1,
            payload: "{\"steps\":[]}".to_owned(),
        };
        storage
            .finish_generation_with_continuation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: "world".to_owned(),
                }],
                None,
                Some(&continuation),
            )
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages[1].status, MessageStatus::Complete);
    let continuations = reopened
        .load_provider_continuations(&conversation_id, "gemini_interactions")
        .unwrap();
    assert_eq!(continuations.len(), 1);
    assert_eq!(continuations[0].owner_message_id, assistant_message_id);
    assert_eq!(continuations[0].schema_version, 1);
}

#[test]
fn tool_run_lifecycle_survives_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let generation_id;
    let tool_run_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        let started = storage
            .start_generation(&conversation_id, "hello", &[], "mock")
            .unwrap();
        generation_id = started.generation_id;
        let call = ToolCall {
            id: "call-1".to_owned(),
            name: "echo".to_owned(),
            arguments: json!({"text": "hello"}),
        };
        let run = storage.create_tool_run(&generation_id, &call).unwrap();
        tool_run_id = run.id.clone();
        storage.mark_tool_run_running(&run.id).unwrap();
        storage
            .finish_tool_run(
                &run.id,
                ToolRunStatus::Completed,
                Some(&ToolResult::Success {
                    output: json!({"text": "hello"}),
                }),
            )
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let runs = reopened.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].id, tool_run_id);
    assert_eq!(runs[0].status, ToolRunStatus::Completed);
    assert_eq!(
        runs[0].result,
        Some(ToolResult::Success {
            output: json!({"text": "hello"})
        })
    );
    assert!(runs[0].completed_at_ms.is_some());
}

#[test]
fn reopening_marks_requested_and_running_tool_runs_interrupted() {
    let directory = tempfile::tempdir().unwrap();
    let generation_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Test").unwrap().id;
        let started = storage
            .start_generation(&conversation_id, "hello", &[], "mock")
            .unwrap();
        generation_id = started.generation_id;
        let requested = ToolCall {
            id: "call-requested".to_owned(),
            name: "echo".to_owned(),
            arguments: json!({"text": "requested"}),
        };
        let running = ToolCall {
            id: "call-running".to_owned(),
            name: "echo".to_owned(),
            arguments: json!({"text": "running"}),
        };
        storage.create_tool_run(&generation_id, &requested).unwrap();
        let running = storage.create_tool_run(&generation_id, &running).unwrap();
        storage.mark_tool_run_running(&running.id).unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let runs = reopened.load_tool_runs(&generation_id).unwrap();
    assert_eq!(runs.len(), 2);
    assert!(
        runs.iter().all(|run| {
            run.status == ToolRunStatus::Interrupted && run.completed_at_ms.is_some()
        })
    );
    assert!(runs.iter().all(|run| run.result.is_none()));
}

#[test]
fn mcp_config_survives_reopen_without_transport_state() {
    let directory = tempfile::tempdir().unwrap();
    {
        let storage = Storage::open(directory.path()).unwrap();
        assert_eq!(storage.load_mcp_config().unwrap(), McpConfig::default());
        storage
            .save_mcp_config(&McpConfig {
                enabled: true,
                server_url: "http://10.0.2.2:8000/mcp".to_owned(),
                allow_insecure_http: true,
            })
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    assert_eq!(
        reopened.load_mcp_config().unwrap(),
        McpConfig {
            enabled: true,
            server_url: "http://10.0.2.2:8000/mcp".to_owned(),
            allow_insecure_http: true,
        }
    );
}

#[test]
fn prompt_configuration_and_module_order_survive_restart() {
    let directory = tempfile::tempdir().unwrap();
    let (a_id, b_id, c_id, char_id, persona_id, default_id);
    {
        let storage = Storage::open(directory.path()).unwrap();
        default_id = storage
            .list_prompt_presets()
            .unwrap()
            .into_iter()
            .find(|p| p.is_default)
            .unwrap()
            .id;
        let preset = storage.get_prompt_preset(&default_id).unwrap().unwrap();
        assert_eq!(preset.system_prompt, "You are a helpful assistant.");
        let examples = vec![
            ExampleDialogueTurn {
                role: crate::prompt::ExampleDialogueRole::User,
                content: "例子 A".to_owned(),
            },
            ExampleDialogueTurn {
                role: crate::prompt::ExampleDialogueRole::Assistant,
                content: "Example B".to_owned(),
            },
        ];
        storage
            .update_prompt_preset_fields(&default_id, "Default", "系统 👋", "场景", &examples)
            .unwrap();

        let character = storage.create_character("角色", "第一行\n第二行").unwrap();
        char_id = character.id;
        let persona = storage
            .create_persona("ユーザー", "persona content")
            .unwrap();
        persona_id = persona.id;

        let a = storage
            .add_custom_prompt_to_preset(&default_id, "A", "alpha")
            .unwrap();
        let b = storage
            .add_custom_prompt_to_preset(&default_id, "B", "beta")
            .unwrap();
        let c = storage
            .add_custom_prompt_to_preset(&default_id, "C", "gamma")
            .unwrap();
        (a_id, b_id, c_id) = (a.id, b.id, c.id);
        storage
            .reorder_custom_prompts_in_preset(
                &default_id,
                &[c_id.clone(), a_id.clone(), b_id.clone()],
            )
            .unwrap();
        storage
            .update_custom_prompt_in_preset(&default_id, &b_id, "B", "beta", false)
            .unwrap();
    }

    let reopened = Storage::open(directory.path()).unwrap();
    let preset = reopened.get_prompt_preset(&default_id).unwrap().unwrap();
    assert_eq!(preset.system_prompt, "系统 👋");
    assert_eq!(preset.scenario, "场景");
    assert_eq!(preset.example_dialogue.len(), 2);

    let char_loaded = reopened.get_character(&char_id).unwrap().unwrap();
    assert_eq!(char_loaded.definition, "第一行\n第二行");
    let persona_loaded = reopened.get_persona(&persona_id).unwrap().unwrap();
    assert_eq!(persona_loaded.name, "ユーザー");

    assert_eq!(
        preset
            .custom_modules
            .iter()
            .map(|module| (module.id.as_str(), module.order, module.enabled))
            .collect::<Vec<_>>(),
        vec![
            (c_id.as_str(), 0, true),
            (a_id.as_str(), 1, true),
            (b_id.as_str(), 2, false),
        ]
    );

    reopened
        .delete_custom_prompt_from_preset(&default_id, &a_id)
        .unwrap();
    let after_delete = reopened.get_prompt_preset(&default_id).unwrap().unwrap();
    assert_eq!(
        after_delete
            .custom_modules
            .iter()
            .map(|module| (module.id.as_str(), module.order))
            .collect::<Vec<_>>(),
        vec![(c_id.as_str(), 0), (b_id.as_str(), 1)]
    );
}

#[test]
fn example_dialogue_does_not_create_conversation_messages() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Conversation").unwrap();
    let default_id = storage
        .list_prompt_presets()
        .unwrap()
        .into_iter()
        .find(|p| p.is_default)
        .unwrap()
        .id;
    let examples = vec![
        ExampleDialogueTurn {
            role: crate::prompt::ExampleDialogueRole::User,
            content: "Example user".to_owned(),
        },
        ExampleDialogueTurn {
            role: crate::prompt::ExampleDialogueRole::Assistant,
            content: "Example assistant".to_owned(),
        },
    ];

    storage
        .update_prompt_preset_fields(
            &default_id,
            "Default",
            "You are a helpful assistant.",
            "",
            &examples,
        )
        .unwrap();

    assert!(storage.load_messages(&conversation.id).unwrap().is_empty());
}

#[test]
fn prompt_reorder_rejects_partial_or_duplicate_identity_lists() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let default_id = storage
        .list_prompt_presets()
        .unwrap()
        .into_iter()
        .find(|p| p.is_default)
        .unwrap()
        .id;
    let a = storage
        .add_custom_prompt_to_preset(&default_id, "A", "alpha")
        .unwrap();
    let b = storage
        .add_custom_prompt_to_preset(&default_id, "B", "beta")
        .unwrap();

    assert!(
        storage
            .reorder_custom_prompts_in_preset(&default_id, std::slice::from_ref(&a.id))
            .is_err()
    );
    assert!(
        storage
            .reorder_custom_prompts_in_preset(&default_id, &[a.id.clone(), a.id.clone()])
            .is_err()
    );
    let preset = storage.get_prompt_preset(&default_id).unwrap().unwrap();
    assert_eq!(
        preset
            .custom_modules
            .iter()
            .map(|module| module.id.as_str())
            .collect::<Vec<_>>(),
        vec![a.id.as_str(), b.id.as_str()]
    );
}

#[test]
fn asset_and_images_persist_and_restore_after_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let src_dir = tempfile::tempdir().unwrap();
    let png_bytes = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27, 0x0A, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let src_path = src_dir.path().join("photo.png");
    fs::write(&src_path, png_bytes).unwrap();

    let storage = Storage::open(directory.path()).unwrap();
    let asset = storage
        .asset_store()
        .import_file(&src_path, Some("photo.png".to_owned()))
        .unwrap();

    let conversation = storage.create_conversation("Chat with Image").unwrap();
    let started = storage
        .start_generation(
            &conversation.id,
            "What is this?",
            std::slice::from_ref(&asset),
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "It is a 1x1 PNG".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Close storage and reopen
    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();

    // Verify message was loaded with Image part
    let messages = reopened.load_messages(&conversation.id).unwrap();
    assert_eq!(messages.len(), 2);
    let user_msg = &messages[0];
    assert_eq!(user_msg.parts.len(), 2);
    match &user_msg.parts[0] {
        MessagePart::Text { text } => assert_eq!(text, "What is this?"),
        other => panic!("expected text part, got {:?}", other),
    }
    match &user_msg.parts[1] {
        MessagePart::Image {
            attachment_id,
            reference,
            mime_type,
            width,
            height,
        } => {
            assert_eq!(attachment_id, &asset.id);
            assert_eq!(reference, &asset.relative_path);
            assert_eq!(mime_type, "image/png");
            assert_eq!(*width, Some(1));
            assert_eq!(*height, Some(1));
        }
        other => panic!("expected image part, got {:?}", other),
    }

    // Verify asset metadata query
    let fetched = reopened.get_asset(&asset.id).unwrap().unwrap();
    assert_eq!(fetched.id, asset.id);
    assert_eq!(fetched.mime_type, "image/png");
    assert_eq!(fetched.byte_size, asset.byte_size);
    assert_eq!(fetched.width, 1);
    assert_eq!(fetched.height, 1);

    // Verify file resolution on disk
    let resolved = reopened.resolve_asset_file(&asset.id).unwrap();
    assert!(resolved.exists());
    assert_eq!(fs::read(&resolved).unwrap(), png_bytes);
}

#[test]
fn delete_conversation_cleans_up_orphaned_asset_file_and_row() {
    let directory = tempfile::tempdir().unwrap();
    let src_dir = tempfile::tempdir().unwrap();
    let png_bytes = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27, 0x0A, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let src1 = src_dir.path().join("img1.png");
    let src2 = src_dir.path().join("img2.png");
    fs::write(&src1, png_bytes).unwrap();
    fs::write(&src2, png_bytes).unwrap();

    let storage = Storage::open(directory.path()).unwrap();
    let asset1 = storage.asset_store().import_file(&src1, None).unwrap();
    let asset2 = storage.asset_store().import_file(&src2, None).unwrap();

    let conv1 = storage.create_conversation("Conv 1").unwrap();
    let conv2 = storage.create_conversation("Conv 2").unwrap();

    // Conv 1 has asset 1 and asset 2
    storage
        .start_generation(&conv1.id, "q1", &[asset1.clone(), asset2.clone()], "mock")
        .unwrap();

    // Conv 2 also has asset 2
    storage
        .start_generation(&conv2.id, "q2", std::slice::from_ref(&asset2), "mock")
        .unwrap();

    let path1 = storage.resolve_asset_file(&asset1.id).unwrap();
    let path2 = storage.resolve_asset_file(&asset2.id).unwrap();
    assert!(path1.exists());
    assert!(path2.exists());

    // Delete Conv 1: asset 1 is unreferenced and should be deleted; asset 2 is still referenced by Conv 2!
    storage.delete_conversation(&conv1.id).unwrap();

    assert!(!path1.exists(), "asset1 file must be deleted");
    assert!(
        storage.get_asset(&asset1.id).unwrap().is_none(),
        "asset1 row must be deleted"
    );

    assert!(
        path2.exists(),
        "asset2 file must remain because conv2 references it"
    );
    assert!(
        storage.get_asset(&asset2.id).unwrap().is_some(),
        "asset2 row must remain"
    );

    // Now delete Conv 2: asset 2 should be deleted
    storage.delete_conversation(&conv2.id).unwrap();
    assert!(!path2.exists(), "asset2 file must now be deleted");
    assert!(
        storage.get_asset(&asset2.id).unwrap().is_none(),
        "asset2 row must now be deleted"
    );
}

#[test]
fn truncate_primitive_cleans_up_downstream_state_and_preserves_prefix() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage.create_conversation("Linear").unwrap();

    // Turn 1: U1, A1
    let s1 = storage
        .start_generation(&conv.id, "U1", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A1".into() }],
            None,
        )
        .unwrap();

    // Turn 2: U2, A2
    let s2 = storage
        .start_generation(&conv.id, "U2", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A2".into() }],
            None,
        )
        .unwrap();
    let call = ToolCall {
        id: "call-1".into(),
        name: "echo".into(),
        arguments: json!({ "msg": "hi" }),
    };
    let run = storage.create_tool_run(&s2.generation_id, &call).unwrap();
    storage
        .finish_tool_run(
            &run.id,
            ToolRunStatus::Completed,
            Some(&ToolResult::Success {
                output: json!({ "msg": "hi" }),
            }),
        )
        .unwrap();

    // Turn 3: U3, A3
    let s3 = storage
        .start_generation(&conv.id, "U3", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s3.generation_id,
            &s3.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A3".into() }],
            None,
        )
        .unwrap();

    let messages = storage.load_messages(&conv.id).unwrap();
    assert_eq!(messages.len(), 6);
    let u2_id = &messages[2].id;

    // Truncate after U2 (keep through U2):
    // Remaining should be exactly U1, A1, U2. (positions 0, 1, 2)
    storage
        .truncate_conversation_after(&conv.id, u2_id)
        .unwrap();

    let remaining = storage.load_messages(&conv.id).unwrap();
    assert_eq!(remaining.len(), 3);
    assert_eq!(remaining[0].role, MessageRole::User);
    assert_eq!(remaining[1].role, MessageRole::Assistant);
    assert_eq!(remaining[2].role, MessageRole::User);
    assert_eq!(remaining[2].id, *u2_id);

    // ToolRun from generation s2 (which was for A2, position 3) must be deleted
    let tool_runs = storage.load_tool_runs(&s2.generation_id).unwrap();
    assert!(tool_runs.is_empty());
}

#[test]
fn delete_message_and_subsequent_removes_target_and_future() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage.create_conversation("DeleteTurn").unwrap();

    let s1 = storage
        .start_generation(&conv.id, "U1", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A1".into() }],
            None,
        )
        .unwrap();

    let s2 = storage
        .start_generation(&conv.id, "U2", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A2".into() }],
            None,
        )
        .unwrap();

    let messages = storage.load_messages(&conv.id).unwrap();
    assert_eq!(messages.len(), 4);
    let u2_id = &messages[2].id;

    // Delete from U2 onwards:
    storage
        .delete_message_and_subsequent(&conv.id, u2_id)
        .unwrap();

    let remaining = storage.load_messages(&conv.id).unwrap();
    assert_eq!(remaining.len(), 2);
    assert_eq!(remaining[0].role, MessageRole::User);
    assert_eq!(remaining[1].role, MessageRole::Assistant);
}

#[test]
fn edit_user_message_stage_a_retains_and_prunes_assets_correctly() {
    let directory = tempfile::tempdir().unwrap();
    let src_dir = tempfile::tempdir().unwrap();
    let png_bytes = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27, 0x0A, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let src_a = src_dir.path().join("a.png");
    let src_b = src_dir.path().join("b.png");
    let src_c = src_dir.path().join("c.png");
    fs::write(&src_a, png_bytes).unwrap();
    fs::write(&src_b, png_bytes).unwrap();
    fs::write(&src_c, png_bytes).unwrap();

    let storage = Storage::open(directory.path()).unwrap();
    let asset_a = storage.asset_store().import_file(&src_a, None).unwrap();
    let asset_b = storage.asset_store().import_file(&src_b, None).unwrap();
    let asset_c = storage.asset_store().import_file(&src_c, None).unwrap();

    let conv = storage.create_conversation("Assets").unwrap();
    let s = storage
        .start_generation(
            &conv.id,
            "initial text",
            &[asset_a.clone(), asset_b.clone()],
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &s.generation_id,
            &s.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "done".into(),
            }],
            None,
        )
        .unwrap();

    let messages = storage.load_messages(&conv.id).unwrap();
    let user_id = &messages[0].id;

    let path_a = storage.resolve_asset_file(&asset_a.id).unwrap();
    let path_b = storage.resolve_asset_file(&asset_b.id).unwrap();
    let path_c = storage
        .asset_store()
        .resolve_path(&asset_c.relative_path)
        .unwrap();
    assert!(path_a.exists());
    assert!(path_b.exists());
    assert!(path_c.exists());

    // Edit user message: retain B, add C, drop A
    let edit_started = storage
        .edit_user_message_stage_a(EditUserMessageParams {
            conversation_id: &conv.id,
            user_message_id: user_id,
            new_text: "edited text",
            retained_asset_ids: std::slice::from_ref(&asset_b.id),
            new_assets: std::slice::from_ref(&asset_c),
            regenerate: true,
            provider: "mock",
        })
        .unwrap()
        .expect("should start new generation placeholder");

    // Old assistant was truncated, new assistant placeholder exists
    let messages = storage.load_messages(&conv.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].id, *user_id);
    assert_eq!(messages[1].id, edit_started.assistant_message_id);

    // A was dropped and had no other references, so file & row must be gone
    assert!(!path_a.exists(), "Asset A should be deleted");
    assert!(storage.get_asset(&asset_a.id).unwrap().is_none());

    // B was retained, so file & row must exist
    assert!(path_b.exists(), "Asset B should remain");
    assert!(storage.get_asset(&asset_b.id).unwrap().is_some());

    // C was added, so file & row must exist
    assert!(path_c.exists(), "Asset C should exist");
    assert!(storage.get_asset(&asset_c.id).unwrap().is_some());
}

#[test]
fn phase7_to_phase11_migration_test() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    // Set up old Phase 7 schema directly
    {
        let connection = rusqlite::Connection::open(&db_path).unwrap();
        connection
                .execute_batch(
                    "CREATE TABLE conversations (
                       id TEXT PRIMARY KEY,
                       title TEXT NOT NULL,
                       created_at_ms INTEGER NOT NULL,
                       updated_at_ms INTEGER NOT NULL
                     );
                     CREATE TABLE prompt_configuration (
                       id INTEGER PRIMARY KEY CHECK(id = 1),
                       system_prompt TEXT NOT NULL,
                       character_name TEXT NOT NULL,
                       character_definition TEXT NOT NULL,
                       persona_name TEXT NOT NULL,
                       persona_content TEXT NOT NULL,
                       scenario TEXT NOT NULL,
                       example_dialogue_json TEXT NOT NULL
                     );
                     CREATE TABLE prompt_modules (
                       id TEXT PRIMARY KEY,
                       name TEXT NOT NULL,
                       content TEXT NOT NULL,
                       enabled INTEGER NOT NULL,
                       position INTEGER NOT NULL
                     );
                     INSERT INTO prompt_configuration VALUES (
                       1,
                       'Migrated System Prompt',
                       'Alice',
                       'Alice is a detective.',
                       'Bob',
                       'Bob is a witness.',
                       'Crime scene',
                       '[{\"role\":\"user\",\"content\":\"Hello\"},{\"role\":\"assistant\",\"content\":\"Hi\"}]'
                     );
                     INSERT INTO prompt_modules VALUES (
                       'mod-1', 'Rules', 'Be polite', 1, 0
                     );
                     INSERT INTO conversations VALUES (
                       'conv-1', 'Test Conv', 1000, 1000
                     );",
                )
                .unwrap();
    }

    // Open with Phase 11 Storage::open
    let storage = Storage::open(directory.path()).unwrap();

    // 1. Verify Character was migrated
    let characters = storage.list_characters().unwrap();
    assert_eq!(characters.len(), 1);
    assert_eq!(characters[0].name, "Alice");
    assert_eq!(characters[0].definition, "Alice is a detective.");

    // 2. Verify Persona was migrated
    let personas = storage.list_personas().unwrap();
    assert_eq!(personas.len(), 1);
    assert_eq!(personas[0].name, "Bob");
    assert_eq!(personas[0].content, "Bob is a witness.");

    // 3. Verify Default PromptPreset was migrated with modules
    let presets = storage.list_prompt_presets().unwrap();
    assert_eq!(presets.len(), 1);
    assert_eq!(presets[0].name, "Default");
    assert!(presets[0].is_default);

    let default_preset = storage.get_prompt_preset(&presets[0].id).unwrap().unwrap();
    assert_eq!(default_preset.system_prompt, "Migrated System Prompt");
    assert_eq!(default_preset.scenario, "Crime scene");
    assert_eq!(default_preset.example_dialogue.len(), 2);
    assert_eq!(default_preset.custom_modules.len(), 1);
    assert_eq!(default_preset.custom_modules[0].name, "Rules");
    assert_eq!(default_preset.custom_modules[0].content, "Be polite");

    // 4. Verify conversation bindings were migrated
    let convs = storage.list_conversations().unwrap();
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].character_id, Some(characters[0].id.clone()));
    assert_eq!(convs[0].persona_id, Some(personas[0].id.clone()));
    assert_eq!(convs[0].prompt_preset_id, default_preset.id);

    // 5. Verify resolved prompt configuration matches original assembly
    let resolved = storage.resolve_prompt_configuration("conv-1").unwrap();
    assert_eq!(resolved.system_prompt, "Migrated System Prompt");
    assert_eq!(resolved.character.as_ref().unwrap().name, "Alice");
    assert_eq!(
        resolved.character.as_ref().unwrap().definition,
        "Alice is a detective."
    );
    assert_eq!(resolved.persona.as_ref().unwrap().name, "Bob");
    assert_eq!(
        resolved.persona.as_ref().unwrap().content,
        "Bob is a witness."
    );
    assert_eq!(resolved.scenario, "Crime scene");
    assert_eq!(resolved.example_dialogue.len(), 2);
    assert_eq!(resolved.custom_modules.len(), 1);

    // 6. Test idempotency on reopen
    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();
    assert_eq!(reopened.list_characters().unwrap().len(), 1);
    assert_eq!(reopened.list_personas().unwrap().len(), 1);
    assert_eq!(reopened.list_prompt_presets().unwrap().len(), 1);
}

#[test]
fn migration_empty_character_and_persona_does_not_create_garbage() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    {
        let connection = rusqlite::Connection::open(&db_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE conversations (
                       id TEXT PRIMARY KEY,
                       title TEXT NOT NULL,
                       created_at_ms INTEGER NOT NULL,
                       updated_at_ms INTEGER NOT NULL
                     );
                     CREATE TABLE prompt_configuration (
                       id INTEGER PRIMARY KEY CHECK(id = 1),
                       system_prompt TEXT NOT NULL,
                       character_name TEXT NOT NULL,
                       character_definition TEXT NOT NULL,
                       persona_name TEXT NOT NULL,
                       persona_content TEXT NOT NULL,
                       scenario TEXT NOT NULL,
                       example_dialogue_json TEXT NOT NULL
                     );
                     INSERT INTO prompt_configuration VALUES (
                       1, 'Only System', '', '', '  ', '', '', '[]'
                     );
                     INSERT INTO conversations VALUES (
                       'conv-1', 'Test Conv', 1000, 1000
                     );",
            )
            .unwrap();
    }

    let storage = Storage::open(directory.path()).unwrap();
    assert!(storage.list_characters().unwrap().is_empty());
    assert!(storage.list_personas().unwrap().is_empty());

    let convs = storage.list_conversations().unwrap();
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].character_id, None);
    assert_eq!(convs[0].persona_id, None);
}

#[test]
fn character_crud_and_cascade_null() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let c = storage.create_character("Hero", "Courageous").unwrap();
    assert_eq!(c.name, "Hero");
    assert_eq!(c.definition, "Courageous");

    let updated = storage
        .update_character(&c.id, "Super Hero", "Braver")
        .unwrap();
    assert_eq!(updated.name, "Super Hero");
    assert_eq!(updated.definition, "Braver");

    let dup = storage.duplicate_character(&c.id).unwrap();
    assert_eq!(dup.name, "Super Hero Copy");
    assert_ne!(dup.id, c.id);

    let conv = storage
        .create_conversation_with_profile("Chat", Some(&c.id), None, None)
        .unwrap();
    assert_eq!(conv.character_id, Some(c.id.clone()));

    // Delete character -> conversation character_id becomes NULL
    storage.delete_character(&c.id).unwrap();
    assert!(storage.get_character(&c.id).unwrap().is_none());

    let loaded_conv = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|item| item.id == conv.id)
        .unwrap();
    assert_eq!(loaded_conv.character_id, None);
}

#[test]
fn persona_crud_and_cascade_null() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let p = storage.create_persona("Player 1", "Level 10").unwrap();
    assert_eq!(p.name, "Player 1");

    let dup = storage.duplicate_persona(&p.id).unwrap();
    assert_eq!(dup.name, "Player 1 Copy");
    assert_ne!(dup.id, p.id);

    let conv = storage
        .create_conversation_with_profile("Chat", None, Some(&p.id), None)
        .unwrap();
    assert_eq!(conv.persona_id, Some(p.id.clone()));

    storage.delete_persona(&p.id).unwrap();
    assert!(storage.get_persona(&p.id).unwrap().is_none());

    let loaded_conv = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|item| item.id == conv.id)
        .unwrap();
    assert_eq!(loaded_conv.persona_id, None);
}

#[test]
fn prompt_preset_crud_and_delete_rebinds_to_default() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let default_preset_id = storage.list_prompt_presets().unwrap()[0].id.clone();

    // Default preset cannot be deleted
    let err = storage.delete_prompt_preset(&default_preset_id);
    assert!(err.is_err());

    // Create custom preset with modules
    let custom = storage
        .create_prompt_preset("RPG Mode", "You are DM", "Dungeon", &[])
        .unwrap();
    storage
        .add_custom_prompt_to_preset(&custom.id, "Lore", "Ancient kingdom")
        .unwrap();

    // Duplicate custom preset deep-copies module
    let duplicated = storage.duplicate_prompt_preset(&custom.id).unwrap();
    assert_eq!(duplicated.name, "RPG Mode Copy");
    assert_eq!(duplicated.custom_modules.len(), 1);
    assert_ne!(
        duplicated.custom_modules[0].id,
        storage
            .get_prompt_preset(&custom.id)
            .unwrap()
            .unwrap()
            .custom_modules[0]
            .id
    );

    // Bind conversation to custom preset
    let conv = storage
        .create_conversation_with_profile("Game", None, None, Some(&custom.id))
        .unwrap();
    assert_eq!(conv.prompt_preset_id, custom.id);

    // Delete custom preset -> conversation rebinds to default
    storage.delete_prompt_preset(&custom.id).unwrap();
    assert!(storage.get_prompt_preset(&custom.id).unwrap().is_none());

    let loaded_conv = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|item| item.id == conv.id)
        .unwrap();
    assert_eq!(loaded_conv.prompt_preset_id, default_preset_id);
}

#[test]
fn prompt_preset_module_mutation_touches_parent_updated_at() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let custom = storage
        .create_prompt_preset("Preset A", "System", "Scenario", &[])
        .unwrap();
    let t0 = custom.updated_at_ms;

    std::thread::sleep(std::time::Duration::from_millis(10));
    let m1 = storage
        .add_custom_prompt_to_preset(&custom.id, "Mod1", "Content1")
        .unwrap();
    let t1 = storage
        .get_prompt_preset(&custom.id)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    assert!(t1 >= t0);

    std::thread::sleep(std::time::Duration::from_millis(10));
    storage
        .update_custom_prompt_in_preset(&custom.id, &m1.id, "Mod1 Updated", "Content1", true)
        .unwrap();
    let t2 = storage
        .get_prompt_preset(&custom.id)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    assert!(t2 >= t1);

    let m2 = storage
        .add_custom_prompt_to_preset(&custom.id, "Mod2", "Content2")
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    storage
        .reorder_custom_prompts_in_preset(&custom.id, &[m2.id.clone(), m1.id.clone()])
        .unwrap();
    let t3 = storage
        .get_prompt_preset(&custom.id)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    assert!(t3 >= t2);

    std::thread::sleep(std::time::Duration::from_millis(10));
    storage
        .delete_custom_prompt_from_preset(&custom.id, &m1.id)
        .unwrap();
    let t4 = storage
        .get_prompt_preset(&custom.id)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    assert!(t4 >= t3);
}

#[test]
fn default_preset_uniqueness_enforced_by_unique_index() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conn = storage.lock().unwrap();
    let second_id = Uuid::new_v4().to_string();
    let err = conn.execute(
            "INSERT INTO prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)
             VALUES (?1, 'Another Default', 'Sys', '', '[]', 1, 100, 100)",
            [&second_id],
        );
    assert!(
        err.is_err(),
        "second is_default=1 must violate unique partial index"
    );
}

#[test]
fn multiple_defaults_migration_normalizes_to_single_default() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
                "CREATE TABLE characters (
                   id TEXT PRIMARY KEY, name TEXT NOT NULL, definition TEXT NOT NULL,
                   created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
                 );
                 CREATE TABLE personas (
                   id TEXT PRIMARY KEY, name TEXT NOT NULL, content TEXT NOT NULL,
                   created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
                 );
                 CREATE TABLE prompt_presets (
                   id TEXT PRIMARY KEY, name TEXT NOT NULL, system_prompt TEXT NOT NULL,
                   scenario TEXT NOT NULL, example_dialogue_json TEXT NOT NULL,
                   is_default INTEGER NOT NULL, created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
                 );
                 CREATE TABLE prompt_preset_modules (
                   id TEXT PRIMARY KEY, preset_id TEXT NOT NULL, name TEXT NOT NULL,
                   content TEXT NOT NULL, enabled INTEGER NOT NULL, position INTEGER NOT NULL
                 );
                 CREATE TABLE conversations (
                   id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at_ms INTEGER NOT NULL,
                   updated_at_ms INTEGER NOT NULL, prompt_preset_id TEXT
                 );
                 INSERT INTO prompt_presets VALUES ('d1', 'First Default', 'Sys1', '', '[]', 1, 10, 10);
                 INSERT INTO prompt_presets VALUES ('d2', 'Second Default', 'Sys2', '', '[]', 1, 20, 20);
                 INSERT INTO conversations VALUES ('c1', 'Conv 1', 100, 100, 'd2');
                 INSERT INTO conversations VALUES ('c2', 'Conv 2', 200, 200, NULL);",
            )
            .unwrap();
    }

    let storage = Storage::open(directory.path()).unwrap();
    let presets = storage.list_prompt_presets().unwrap();
    let defaults: Vec<_> = presets.iter().filter(|p| p.is_default).collect();
    assert_eq!(defaults.len(), 1, "exactly one default preset must remain");
    assert_eq!(
        defaults[0].id, "d1",
        "oldest created_at_ms should be the canonical default"
    );

    let d2 = storage.get_prompt_preset("d2").unwrap().unwrap();
    assert!(!d2.is_default);

    let c1 = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == "c1")
        .unwrap();
    assert_eq!(c1.prompt_preset_id, "d2");

    let c2 = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == "c2")
        .unwrap();
    assert_eq!(c2.prompt_preset_id, "d1");
}

#[test]
fn migration_handles_missing_prompt_config_row_and_drops_old_tables() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE prompt_configuration (
                   id INTEGER PRIMARY KEY, system_prompt TEXT NOT NULL,
                   character_name TEXT NOT NULL, character_definition TEXT NOT NULL,
                   persona_name TEXT NOT NULL, persona_content TEXT NOT NULL,
                   scenario TEXT NOT NULL, example_dialogue_json TEXT NOT NULL
                 );
                 CREATE TABLE prompt_modules (
                   id TEXT PRIMARY KEY, name TEXT NOT NULL, content TEXT NOT NULL,
                   enabled INTEGER NOT NULL, position INTEGER NOT NULL
                 );
                 CREATE TABLE conversations (
                   id TEXT PRIMARY KEY, title TEXT NOT NULL,
                   created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
                 );
                 INSERT INTO prompt_modules VALUES ('m-old', 'Old Mod', 'Old Content', 1, 0);",
        )
        .unwrap();
    }

    let storage = Storage::open(directory.path()).unwrap();
    let default_id = storage
        .list_prompt_presets()
        .unwrap()
        .into_iter()
        .find(|p| p.is_default)
        .unwrap()
        .id;
    let default_preset = storage.get_prompt_preset(&default_id).unwrap().unwrap();
    assert_eq!(default_preset.custom_modules.len(), 1);
    assert_eq!(default_preset.custom_modules[0].name, "Old Mod");

    let conn = storage.lock().unwrap();
    let old_config_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='prompt_configuration')",
                [],
                |row| row.get(0),
            )
            .unwrap();
    let old_modules_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='prompt_modules')",
                [],
                |row| row.get(0),
            )
            .unwrap();
    assert!(!old_config_exists);
    assert!(!old_modules_exists);
}

#[test]
fn resolve_prompt_configuration_fails_on_missing_bound_preset() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage.create_conversation("Conv").unwrap();

    {
        let conn = storage.lock().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = OFF;
                 UPDATE conversations SET prompt_preset_id = 'nonexistent-preset';
                 PRAGMA foreign_keys = ON;",
        )
        .unwrap();
    }

    let err = storage.resolve_prompt_configuration(&conv.id);
    assert!(err.is_err(), "must fail explicitly on missing bound preset");
    let err = err.unwrap_err();
    assert_eq!(err.kind, crate::error::CoreErrorKind::Storage);
    assert!(
        err.debug_context
            .contains("bound prompt preset 'nonexistent-preset' does not exist")
    );
}

#[test]
fn delete_assistant_clears_surviving_user_generation_id() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage.create_conversation("DeleteAssistantTest").unwrap();

    let s1 = storage
        .start_generation(&conv.id, "User query", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Assistant answer".into(),
            }],
            None,
        )
        .unwrap();

    let msgs_before = storage.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_before.len(), 2);
    let user_msg_id = msgs_before[0].id.clone();
    assert_eq!(msgs_before[0].generation_id, Some(s1.generation_id.clone()));
    assert_eq!(msgs_before[1].generation_id, Some(s1.generation_id.clone()));

    // Delete assistant message and everything subsequent
    storage
        .delete_message_and_subsequent(&conv.id, &s1.assistant_message_id)
        .unwrap();

    let msgs_after = storage.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_after.len(), 1);
    assert_eq!(msgs_after[0].id, user_msg_id);
    assert_eq!(
        msgs_after[0].generation_id, None,
        "surviving user message must have generation_id cleared when generation is deleted"
    );

    // Verify persistence across storage restart
    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();
    let msgs_reopened = reopened.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_reopened.len(), 1);
    assert_eq!(msgs_reopened[0].id, user_msg_id);
    assert_eq!(
        msgs_reopened[0].generation_id, None,
        "cleared generation_id must persist across reopen"
    );
}

#[test]
fn truncate_after_user_clears_generation_id() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage
        .create_conversation("TruncateAfterUserTest")
        .unwrap();

    // Turn 1
    let s1 = storage
        .start_generation(&conv.id, "U1", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A1".into() }],
            None,
        )
        .unwrap();

    // Turn 2
    let s2 = storage
        .start_generation(&conv.id, "U2", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text { text: "A2".into() }],
            None,
        )
        .unwrap();

    let msgs_before = storage.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_before.len(), 4);
    let u1_id = msgs_before[0].id.clone();

    // Truncate after U1
    storage
        .truncate_conversation_after(&conv.id, &u1_id)
        .unwrap();

    let msgs_after = storage.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_after.len(), 1);
    assert_eq!(msgs_after[0].id, u1_id);
    assert_eq!(
        msgs_after[0].generation_id, None,
        "surviving U1 must have generation_id cleared since its generation row was deleted"
    );

    // Verify persistence across storage restart
    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();
    let msgs_reopened = reopened.load_messages(&conv.id).unwrap();
    assert_eq!(msgs_reopened.len(), 1);
    assert_eq!(msgs_reopened[0].id, u1_id);
    assert_eq!(
        msgs_reopened[0].generation_id, None,
        "cleared generation_id must persist across reopen"
    );
}

#[test]
fn phase12a_migration_preserves_historical_ordering_without_overwriting_timestamps() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    {
        let connection = rusqlite::Connection::open(&db_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE conversations (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    created_at_ms INTEGER NOT NULL,
                    updated_at_ms INTEGER NOT NULL
                 );
                 INSERT INTO conversations VALUES ('c-old', 'Old Chat', 1000, 1000);
                 INSERT INTO conversations VALUES ('c-mid', 'Mid Chat', 2000, 2000);
                 INSERT INTO conversations VALUES ('c-new', 'New Chat', 3000, 3000);",
            )
            .unwrap();
    }

    let storage = Storage::open(directory.path()).unwrap();
    let convs = storage.list_conversations().unwrap();
    assert_eq!(convs.len(), 3);

    let old = convs.iter().find(|c| c.id == "c-old").unwrap();
    let mid = convs.iter().find(|c| c.id == "c-mid").unwrap();
    let new = convs.iter().find(|c| c.id == "c-new").unwrap();

    assert_eq!(old.last_activity_at_ms, 1000);
    assert_eq!(mid.last_activity_at_ms, 2000);
    assert_eq!(new.last_activity_at_ms, 3000);
    assert!(!old.is_pinned);
    assert!(!old.is_archived);

    let summaries = storage.list_conversation_summaries(false).unwrap();
    assert_eq!(summaries.len(), 3);
    assert_eq!(summaries[0].id, "c-new");
    assert_eq!(summaries[1].id, "c-mid");
    assert_eq!(summaries[2].id, "c-old");
}

#[test]
fn phase12a_sorting_rules_and_archived_filtering() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let c1 = storage.create_conversation("Unpinned Old").unwrap();
    let c2 = storage.create_conversation("Unpinned New").unwrap();
    let c3 = storage.create_conversation("Pinned Old").unwrap();
    let c4 = storage.create_conversation("Pinned New").unwrap();
    let c5 = storage.create_conversation("Archived Newest").unwrap();

    {
        let conn = storage.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 1000 WHERE id = ?1",
            [&c1.id],
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 3000 WHERE id = ?1",
            [&c2.id],
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 500, is_pinned = 1 WHERE id = ?1",
            [&c3.id],
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 2500, is_pinned = 1 WHERE id = ?1",
            [&c4.id],
        )
        .unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 4000, is_archived = 1 WHERE id = ?1",
            [&c5.id],
        )
        .unwrap();
    }

    let active = storage.list_conversation_summaries(false).unwrap();
    assert_eq!(active.len(), 4);
    assert_eq!(active[0].id, c4.id, "pinned higher activity must be 1st");
    assert_eq!(active[1].id, c3.id, "pinned lower activity must be 2nd");
    assert_eq!(active[2].id, c2.id, "unpinned higher activity must be 3rd");
    assert_eq!(active[3].id, c1.id, "unpinned lower activity must be 4th");

    let archived = storage.list_conversation_summaries(true).unwrap();
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].id, c5.id);
}

#[test]
fn phase12a_stable_tie_breaker() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let c1 = storage.create_conversation("Conv A").unwrap();
    let c2 = storage.create_conversation("Conv B").unwrap();
    let c3 = storage.create_conversation("Conv C").unwrap();

    {
        let conn = storage.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET last_activity_at_ms = 1000, created_at_ms = 500 WHERE id IN (?1, ?2, ?3)",
            [&c1.id, &c2.id, &c3.id],
        ).unwrap();
    }

    let list1 = storage.list_conversation_summaries(false).unwrap();
    let list2 = storage.list_conversation_summaries(false).unwrap();
    let ids1: Vec<_> = list1.iter().map(|c| &c.id).collect();
    let ids2: Vec<_> = list2.iter().map(|c| &c.id).collect();
    assert_eq!(
        ids1, ids2,
        "sorting must be strictly deterministic across queries"
    );
}

#[test]
fn phase12a_archive_and_unarchive_semantics() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Test Conv").unwrap();
    storage.set_conversation_pinned(&conv.id, true).unwrap();

    let before_archive = storage.list_conversation_summaries(false).unwrap();
    assert_eq!(before_archive.len(), 1);
    assert!(before_archive[0].is_pinned);
    assert!(!before_archive[0].is_archived);

    // Archive: must clear pin atomically
    storage.set_conversation_archived(&conv.id, true).unwrap();

    let active_after_archive = storage.list_conversation_summaries(false).unwrap();
    assert!(active_after_archive.is_empty());

    let archived_list = storage.list_conversation_summaries(true).unwrap();
    assert_eq!(archived_list.len(), 1);
    assert_eq!(archived_list[0].id, conv.id);
    assert!(archived_list[0].is_archived);
    assert!(
        !archived_list[0].is_pinned,
        "archive must atomically clear pin"
    );

    // Unarchive: must remain unpinned
    storage.set_conversation_archived(&conv.id, false).unwrap();

    let active_after_unarchive = storage.list_conversation_summaries(false).unwrap();
    assert_eq!(active_after_unarchive.len(), 1);
    assert_eq!(active_after_unarchive[0].id, conv.id);
    assert!(!active_after_unarchive[0].is_archived);
    assert!(
        !active_after_unarchive[0].is_pinned,
        "unarchive must keep is_pinned = false"
    );

    let archived_after_unarchive = storage.list_conversation_summaries(true).unwrap();
    assert!(archived_after_unarchive.is_empty());
}

#[test]
fn phase12a_rename_and_pin_activity_timestamp_invariance() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Initial Title").unwrap();
    let initial_activity = conv.last_activity_at_ms;

    // Rename
    storage
        .rename_conversation(&conv.id, "Updated Title")
        .unwrap();
    let renamed = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    assert_eq!(renamed.title, "Updated Title");
    assert_eq!(
        renamed.last_activity_at_ms, initial_activity,
        "rename must NOT alter last_activity_at_ms"
    );

    // Rename validation
    assert!(
        storage.rename_conversation(&conv.id, "   ").is_err(),
        "empty title must fail"
    );

    // Pin
    storage.set_conversation_pinned(&conv.id, true).unwrap();
    let pinned = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    assert!(pinned.is_pinned);
    assert_eq!(
        pinned.last_activity_at_ms, initial_activity,
        "pin must NOT alter last_activity_at_ms"
    );
}

#[test]
fn phase12a_activity_semantics_send_edit_regenerate_retry() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Activity Test").unwrap();
    let t0 = conv.last_activity_at_ms;

    std::thread::sleep(std::time::Duration::from_millis(10));

    // Send user message
    let s1 = storage
        .start_generation(&conv.id, "msg1", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "reply1".into(),
            }],
            None,
        )
        .unwrap();

    let conv_after_send = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    let t1 = conv_after_send.last_activity_at_ms;
    assert!(t1 > t0, "send must update last_activity_at_ms");

    std::thread::sleep(std::time::Duration::from_millis(10));

    // Edit user message
    let msgs = storage.load_messages(&conv.id).unwrap();
    let u1_id = &msgs[0].id;
    storage
        .edit_user_message_stage_a(EditUserMessageParams {
            conversation_id: &conv.id,
            user_message_id: u1_id,
            new_text: "edited msg1",
            retained_asset_ids: &[],
            new_assets: &[],
            regenerate: false,
            provider: "mock",
        })
        .unwrap();

    let conv_after_edit = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    let t2 = conv_after_edit.last_activity_at_ms;
    assert!(t2 > t1, "edit must update last_activity_at_ms");

    std::thread::sleep(std::time::Duration::from_millis(10));

    // Profile switch: must NOT update activity
    let presets = storage.list_prompt_presets().unwrap();
    let default_preset = presets.iter().find(|p| p.is_default).unwrap();
    storage
        .update_conversation_profile(&conv.id, None, None, &default_preset.id)
        .unwrap();

    let conv_after_profile = storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    assert_eq!(
        conv_after_profile.last_activity_at_ms, t2,
        "profile switch must NOT alter last_activity_at_ms"
    );
}

#[test]
fn phase12a_preview_generation_rules() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    // 1. Assistant message with reasoning + final text
    let conv1 = storage.create_conversation("Chat 1").unwrap();
    let s1 = storage
        .start_generation(&conv1.id, "prompt1", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[
                MessagePart::NativeReasoning {
                    text: "private chain of thought".into(),
                },
                MessagePart::Text {
                    text: "Final public answer".into(),
                },
            ],
            None,
        )
        .unwrap();

    let summaries = storage.list_conversation_summaries(false).unwrap();
    let sum1 = summaries.iter().find(|s| s.id == conv1.id).unwrap();
    assert_eq!(
        sum1.last_message_preview.as_deref(),
        Some("Final public answer"),
        "reasoning must be excluded"
    );

    // 2. Image-only message
    let conv2 = storage.create_conversation("Chat 2").unwrap();
    let dummy_img1 = MessagePart::Image {
        attachment_id: "att-1".into(),
        reference: "ref1".into(),
        mime_type: "image/png".into(),
        width: Some(100),
        height: Some(100),
    };
    let dummy_img2 = MessagePart::Image {
        attachment_id: "att-2".into(),
        reference: "ref2".into(),
        mime_type: "image/png".into(),
        width: Some(100),
        height: Some(100),
    };

    let conn = storage.lock().unwrap();
    let now = now_ms().unwrap();
    conn.execute(
        "INSERT INTO messages (id, conversation_id, role, status, position, created_at_ms) VALUES ('m-img', ?1, 'user', 'complete', 1, ?2)",
        rusqlite::params![conv2.id, now],
    ).unwrap();
    conn.execute(
        "INSERT INTO message_parts (message_id, part_index, part_json) VALUES ('m-img', 0, ?1)",
        rusqlite::params![serde_json::to_string(&dummy_img1).unwrap()],
    )
    .unwrap();
    drop(conn);

    let summaries = storage.list_conversation_summaries(false).unwrap();
    let sum2 = summaries.iter().find(|s| s.id == conv2.id).unwrap();
    assert_eq!(sum2.last_message_preview.as_deref(), Some("[Image]"));

    // Two images
    let conn = storage.lock().unwrap();
    conn.execute(
        "INSERT INTO message_parts (message_id, part_index, part_json) VALUES ('m-img', 1, ?1)",
        rusqlite::params![serde_json::to_string(&dummy_img2).unwrap()],
    )
    .unwrap();
    drop(conn);

    let summaries = storage.list_conversation_summaries(false).unwrap();
    let sum2_multi = summaries.iter().find(|s| s.id == conv2.id).unwrap();
    assert_eq!(
        sum2_multi.last_message_preview.as_deref(),
        Some("[2 images]")
    );

    // 3. Mixed image + text
    let conn = storage.lock().unwrap();
    let text_part = MessagePart::Text {
        text: "Photo caption".into(),
    };
    conn.execute(
        "INSERT INTO message_parts (message_id, part_index, part_json) VALUES ('m-img', 2, ?1)",
        rusqlite::params![serde_json::to_string(&text_part).unwrap()],
    )
    .unwrap();
    drop(conn);

    let summaries = storage.list_conversation_summaries(false).unwrap();
    let sum2_mixed = summaries.iter().find(|s| s.id == conv2.id).unwrap();
    assert_eq!(
        sum2_mixed.last_message_preview.as_deref(),
        Some("Photo caption"),
        "mixed image + text must prioritize text"
    );

    // 4. Interrupted / failed generation
    let conv3 = storage.create_conversation("Chat 3").unwrap();
    let s3 = storage
        .start_generation(&conv3.id, "prompt3", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s3.generation_id,
            &s3.assistant_message_id,
            GenerationStatus::Failed,
            &[],
            None,
        )
        .unwrap();

    let summaries = storage.list_conversation_summaries(false).unwrap();
    let sum3 = summaries.iter().find(|s| s.id == conv3.id).unwrap();
    assert_eq!(
        sum3.last_message_preview.as_deref(),
        Some("Generation failed")
    );
}

#[test]
fn phase12a_persistence_across_restart() {
    let directory = tempfile::tempdir().unwrap();
    let conv_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        let conv = storage.create_conversation("Persistent Chat").unwrap();
        conv_id = conv.id;
        storage
            .rename_conversation(&conv_id, "Renamed Persistent")
            .unwrap();
        storage.set_conversation_pinned(&conv_id, true).unwrap();
    }

    let reopened = Storage::open(directory.path()).unwrap();
    let summaries = reopened.list_conversation_summaries(false).unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].id, conv_id);
    assert_eq!(summaries[0].title, "Renamed Persistent");
    assert!(summaries[0].is_pinned);
    assert!(!summaries[0].is_archived);
}

// ==========================================
// Phase 12B: Local Full-Text Search Tests
// ==========================================

#[test]
fn phase12b_fts5_probe_and_table_exists() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conn = storage.lock().unwrap();

    let mut stmt = conn.prepare("PRAGMA compile_options;").unwrap();
    let opts: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(
        opts.iter().any(|o| o == "ENABLE_FTS5"),
        "SQLite must be compiled with ENABLE_FTS5"
    );

    let has_search_docs: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='search_documents')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(has_search_docs, "search_documents virtual table must exist");
}

#[test]
fn phase12b_title_search_and_rename_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Dragon Tavern").unwrap();
    let results = storage.search("Dragon", None).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].conversation_id, conv.id);
    assert_eq!(results[0].source, SearchResultSource::ConversationTitle);
    assert_eq!(results[0].conversation_title, "Dragon Tavern");

    // Rename
    storage
        .rename_conversation(&conv.id, "Moon Tavern")
        .unwrap();

    let old_results = storage.search("Dragon", None).unwrap();
    assert_eq!(old_results.len(), 0, "Old title must no longer match");

    let new_results = storage.search("Moon", None).unwrap();
    assert_eq!(new_results.len(), 1, "New title must match");
    assert_eq!(new_results[0].conversation_id, conv.id);
    assert_eq!(new_results[0].conversation_title, "Moon Tavern");
}

#[test]
fn phase12b_user_and_assistant_search_and_privacy_boundaries() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Bakery Order").unwrap();

    let started = storage
        .start_generation(&conv.id, "Order croissant and espresso", &[], "mock")
        .unwrap();

    // Verify user message is immediately searchable before generation completes
    let user_hits = storage.search("croissant", None).unwrap();
    assert_eq!(user_hits.len(), 1);
    assert_eq!(user_hits[0].source, SearchResultSource::UserMessage);
    assert!(user_hits[0].message_id.is_some());

    // Complete generation with text and private elements
    let parts = vec![
        MessagePart::NativeReasoning {
            text: "TOP_SECRET_REASONING_PLAN".to_owned(),
        },
        MessagePart::TaggedDraft {
            text: "SECRET_DRAFT_SCRATCHPAD".to_owned(),
        },
        MessagePart::ToolCall {
            call: ToolCall {
                id: "c1".to_owned(),
                name: "order_item".to_owned(),
                arguments: json!({"item": "SECRET_TOOL_ARG"}),
            },
        },
        MessagePart::ToolResult {
            call_id: "c1".to_owned(),
            name: "order_item".to_owned(),
            result: ToolResult::Success {
                output: json!({"status": "SECRET_TOOL_RESULT"}),
            },
        },
        MessagePart::Error {
            kind: "internal".to_owned(),
            message: "SECRET_ERROR_MESSAGE".to_owned(),
        },
        MessagePart::Text {
            text: "Here is your fresh pastry and drink.".to_owned(),
        },
    ];

    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &parts,
            None,
        )
        .unwrap();

    // 1. Assistant text is searchable
    let assistant_hits = storage.search("pastry", None).unwrap();
    assert_eq!(assistant_hits.len(), 1);
    assert_eq!(
        assistant_hits[0].source,
        SearchResultSource::AssistantMessage
    );

    // 2. Hard Privacy Exclusions: ALL private elements MUST return 0 results
    assert_eq!(
        storage
            .search("TOP_SECRET_REASONING_PLAN", None)
            .unwrap()
            .len(),
        0,
        "Native reasoning must NOT be searchable"
    );
    assert_eq!(
        storage
            .search("SECRET_DRAFT_SCRATCHPAD", None)
            .unwrap()
            .len(),
        0,
        "Tagged draft must NOT be searchable"
    );
    assert_eq!(
        storage.search("SECRET_TOOL_ARG", None).unwrap().len(),
        0,
        "Tool call arguments must NOT be searchable"
    );
    assert_eq!(
        storage.search("SECRET_TOOL_RESULT", None).unwrap().len(),
        0,
        "Tool result must NOT be searchable"
    );
    assert_eq!(
        storage.search("SECRET_ERROR_MESSAGE", None).unwrap().len(),
        0,
        "Error part must NOT be searchable"
    );
}

#[test]
fn phase12b_failed_or_incomplete_assistant_not_indexed() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Weather Inquiry").unwrap();
    let started = storage
        .start_generation(&conv.id, "Check sunny weather", &[], "mock")
        .unwrap();

    // Fail generation with some partial text
    let partial_parts = vec![MessagePart::Text {
        text: "Incomplete partial response".to_owned(),
    }];
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Failed,
            &partial_parts,
            None,
        )
        .unwrap();

    // User message is searchable
    let user_hits = storage.search("sunny", None).unwrap();
    assert_eq!(user_hits.len(), 1);

    // Partial/failed assistant text is NOT indexed
    let partial_hits = storage.search("Incomplete", None).unwrap();
    assert_eq!(
        partial_hits.len(),
        0,
        "Failed generation text must not be indexed"
    );
}

#[test]
fn phase12b_character_search_and_rename_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let alice = storage
        .create_character("Alice", "A curious adventurer")
        .unwrap();
    let bob = storage
        .create_character("Bob", "A cautious engineer")
        .unwrap();

    let conv_a = storage
        .create_conversation_with_profile("Tea Party", Some(&alice.id), None, None)
        .unwrap();
    let conv_b = storage
        .create_conversation_with_profile("Tech Review", Some(&bob.id), None, None)
        .unwrap();

    // Search character names
    let alice_hits = storage.search("Alice", None).unwrap();
    assert_eq!(alice_hits.len(), 1);
    assert_eq!(alice_hits[0].conversation_id, conv_a.id);
    assert_eq!(alice_hits[0].source, SearchResultSource::Character);
    assert_eq!(alice_hits[0].character_name.as_deref(), Some("Alice"));

    let bob_hits = storage.search("Bob", None).unwrap();
    assert_eq!(bob_hits.len(), 1);
    assert_eq!(bob_hits[0].conversation_id, conv_b.id);

    // Rename Alice -> Luna
    storage
        .update_character(&alice.id, "Luna", "A celestial explorer")
        .unwrap();

    let old_hits = storage.search("Alice", None).unwrap();
    assert_eq!(old_hits.len(), 0, "Old character name must not match");

    let new_hits = storage.search("Luna", None).unwrap();
    assert_eq!(new_hits.len(), 1);
    assert_eq!(new_hits[0].conversation_id, conv_a.id);

    // Rebind conversation profile to Bob
    storage
        .update_conversation_profile(&conv_a.id, Some(&bob.id), None, &conv_a.prompt_preset_id)
        .unwrap();

    let luna_rebound = storage.search("Luna", None).unwrap();
    assert_eq!(luna_rebound.len(), 0);

    let bob_rebound = storage.search("Bob", None).unwrap();
    assert_eq!(bob_rebound.len(), 2, "Both conversations now bound to Bob");
}

#[test]
fn phase12b_persona_and_preset_content_exclusion() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    storage
        .create_persona("SecretPersona", "UNINDEXED_PERSONA_CONTENT_BODY")
        .unwrap();
    storage
        .create_prompt_preset(
            "SecretPreset",
            "UNINDEXED_SYSTEM_PROMPT_BODY",
            "UNINDEXED_SCENARIO_BODY",
            &[],
        )
        .unwrap();

    assert_eq!(
        storage
            .search("UNINDEXED_PERSONA_CONTENT_BODY", None)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        storage
            .search("UNINDEXED_SYSTEM_PROMPT_BODY", None)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        storage
            .search("UNINDEXED_SCENARIO_BODY", None)
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn phase12b_edit_user_message_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Fruit Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "I want apple pie", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Apple pie is great.".to_owned(),
            }],
            None,
        )
        .unwrap();

    assert_eq!(storage.search("apple", None).unwrap().len(), 2); // user + assistant

    // Edit user message to "banana cake"
    let messages = storage.load_messages(&conv.id).unwrap();
    let user_msg = messages
        .iter()
        .find(|m| m.role == MessageRole::User)
        .unwrap();

    storage
        .edit_user_message_stage_a(EditUserMessageParams {
            conversation_id: &conv.id,
            user_message_id: &user_msg.id,
            new_text: "I want banana cake",
            retained_asset_ids: &[],
            new_assets: &[],
            regenerate: false,
            provider: "mock",
        })
        .unwrap();

    // User "apple" is gone; assistant was truncated
    assert_eq!(
        storage.search("apple", None).unwrap().len(),
        0,
        "Old user and truncated assistant must no longer match"
    );

    let banana_hits = storage.search("banana", None).unwrap();
    assert_eq!(banana_hits.len(), 1);
    assert_eq!(banana_hits[0].source, SearchResultSource::UserMessage);
}

#[test]
fn phase12b_regenerate_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Regen Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Tell a joke", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "FIRST_UNIQUE_RESPONSE".to_owned(),
            }],
            None,
        )
        .unwrap();

    assert_eq!(
        storage.search("FIRST_UNIQUE_RESPONSE", None).unwrap().len(),
        1
    );

    // Regenerate
    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();

    // Old response is deleted and unsearchable
    assert_eq!(
        storage.search("FIRST_UNIQUE_RESPONSE", None).unwrap().len(),
        0,
        "Old assistant response must be removed during regenerate"
    );

    // Complete new response
    storage
        .finish_generation(
            &regen.generation_id,
            &regen.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "SECOND_UNIQUE_RESPONSE".to_owned(),
            }],
            None,
        )
        .unwrap();

    assert_eq!(
        storage
            .search("SECOND_UNIQUE_RESPONSE", None)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn phase12b_truncate_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Story Chat").unwrap();
    let s1 = storage
        .start_generation(&conv.id, "Chapter one intro", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Chapter one reply".to_owned(),
            }],
            None,
        )
        .unwrap();

    let s2 = storage
        .start_generation(&conv.id, "Chapter two climax", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Chapter two resolution".to_owned(),
            }],
            None,
        )
        .unwrap();

    assert_eq!(storage.search("climax", None).unwrap().len(), 1);
    assert_eq!(storage.search("resolution", None).unwrap().len(), 1);

    // Truncate conversation after s1 assistant message
    storage
        .truncate_conversation_after(&conv.id, &s1.assistant_message_id)
        .unwrap();

    // Chapter two messages are deleted from search
    assert_eq!(
        storage.search("climax", None).unwrap().len(),
        0,
        "Truncated messages must not appear in search"
    );
    assert_eq!(
        storage.search("resolution", None).unwrap().len(),
        0,
        "Truncated messages must not appear in search"
    );

    // Chapter one messages still match
    assert_eq!(storage.search("intro", None).unwrap().len(), 1);
    assert_eq!(storage.search("reply", None).unwrap().len(), 1);
}

#[test]
fn phase12b_delete_conversation_consistency() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Vanishing Tavern").unwrap();
    let started = storage
        .start_generation(&conv.id, "Secret dragon treasure", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Hidden under the floorboards".to_owned(),
            }],
            None,
        )
        .unwrap();

    assert_eq!(storage.search("Vanishing", None).unwrap().len(), 1);
    assert_eq!(storage.search("treasure", None).unwrap().len(), 1);
    assert_eq!(storage.search("floorboards", None).unwrap().len(), 1);

    // Delete conversation
    storage.delete_conversation(&conv.id).unwrap();

    assert_eq!(storage.search("Vanishing", None).unwrap().len(), 0);
    assert_eq!(storage.search("treasure", None).unwrap().len(), 0);
    assert_eq!(storage.search("floorboards", None).unwrap().len(), 0);
}

#[test]
fn phase12b_archive_and_pin_behavior() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let active_conv = storage.create_conversation("Active Chat").unwrap();
    let archived_conv = storage.create_conversation("Archived Chat").unwrap();

    let s1 = storage
        .start_generation(&active_conv.id, "Quantum superposition", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Quantum mechanics explanation".to_owned(),
            }],
            None,
        )
        .unwrap();

    let s2 = storage
        .start_generation(&archived_conv.id, "General relativity", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Spacetime curvature explanation".to_owned(),
            }],
            None,
        )
        .unwrap();

    storage
        .set_conversation_archived(&archived_conv.id, true)
        .unwrap();
    storage
        .set_conversation_pinned(&active_conv.id, true)
        .unwrap();

    // Search in archived
    let relativity_hits = storage.search("relativity", None).unwrap();
    assert_eq!(relativity_hits.len(), 1);
    assert_eq!(relativity_hits[0].conversation_id, archived_conv.id);
    assert!(
        relativity_hits[0].is_archived,
        "Archived conversation results must have is_archived = true"
    );

    // Search in active
    let quantum_hits = storage.search("Quantum", None).unwrap();
    assert!(!quantum_hits.is_empty());
    assert!(
        !quantum_hits[0].is_archived,
        "Active conversation results must have is_archived = false"
    );
}

#[test]
fn phase12b_search_is_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Readonly Test").unwrap();
    let before_activity = conv.last_activity_at_ms;

    // Execute multiple searches
    let _ = storage.search("Readonly", None).unwrap();
    let _ = storage.search("nonexistent", None).unwrap();

    let conversations = storage.list_conversations().unwrap();
    let current = conversations.iter().find(|c| c.id == conv.id).unwrap();
    assert_eq!(
        current.last_activity_at_ms, before_activity,
        "Search must NEVER alter last_activity_at_ms"
    );
}

#[test]
fn phase12b_rebuild_equivalence() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let c1 = storage.create_conversation("Alpha Tavern").unwrap();
    let s1 = storage
        .start_generation(&c1.id, "First user message", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "First assistant response".to_owned(),
            }],
            None,
        )
        .unwrap();

    let before_hits = storage.search("Alpha", None).unwrap();
    assert_eq!(before_hits.len(), 1);

    let before_user_hits = storage.search("First", None).unwrap();
    assert_eq!(before_user_hits.len(), 2);

    // Rebuild index
    storage.rebuild_search_index().unwrap();

    let after_hits = storage.search("Alpha", None).unwrap();
    assert_eq!(after_hits.len(), 1);
    assert_eq!(
        after_hits[0].conversation_id,
        before_hits[0].conversation_id
    );

    let after_user_hits = storage.search("First", None).unwrap();
    assert_eq!(after_user_hits.len(), 2);
    assert_eq!(after_user_hits[0].snippet, before_user_hits[0].snippet);
}

#[test]
fn phase12b_query_syntax_resilience_and_limits() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let _conv = storage.create_conversation("Syntax Testing").unwrap();

    // Query characters that would crash raw FTS5 or LIKE if unescaped
    let special_queries = ["\"", "*", "(", ")", "OR", "NEAR", ":", "100%", "a_b", "\\"];
    for q in special_queries {
        let result = storage.search(q, None);
        assert!(
            result.is_ok(),
            "Query with special syntax '{q}' must not crash or error"
        );
    }

    // Empty and whitespace
    assert_eq!(storage.search("", None).unwrap().len(), 0);
    assert_eq!(storage.search("   ", None).unwrap().len(), 0);

    // Oversized query (>256 chars)
    let long_query = "a".repeat(257);
    let err = storage.search(&long_query, None);
    assert!(err.is_err(), "Oversized query must return error");

    // Limit enforcement
    let c = storage.create_conversation("Limit Chat").unwrap();
    for i in 0..10 {
        let s = storage
            .start_generation(&c.id, &format!("Keyword match number {i}"), &[], "mock")
            .unwrap();
        storage
            .finish_generation(
                &s.generation_id,
                &s.assistant_message_id,
                GenerationStatus::Completed,
                &[MessagePart::Text {
                    text: format!("Response keyword {i}"),
                }],
                None,
            )
            .unwrap();
    }

    let capped = storage.search("Keyword", Some(3)).unwrap();
    assert_eq!(capped.len(), 3, "Results must be capped to requested limit");
}
