use std::fs;

use rusqlite::params;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::{
    domain::{GenerationStatus, MessagePart, MessageRole, MessageStatus, SearchResultSource},
    prompt::ExampleDialogueTurn,
    provider::ProviderContinuation,
    tool::{ToolCall, ToolResult, ToolRunStatus},
};

#[test]
fn automatic_title_eligibility_migrates_once_and_survives_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let english = storage.create_conversation("New chat").unwrap();
    let chinese = storage.create_conversation("新建聊天").unwrap();
    let custom = storage.create_conversation("My title").unwrap();
    storage
        .lock()
        .unwrap()
        .execute_batch("ALTER TABLE conversations DROP COLUMN auto_title;")
        .unwrap();
    drop(storage);

    let storage = Storage::open(directory.path()).unwrap();
    assert!(storage.conversation_auto_title(&english.id).unwrap());
    assert!(storage.conversation_auto_title(&chinese.id).unwrap());
    assert!(!storage.conversation_auto_title(&custom.id).unwrap());
    // A manual rename to the same default text must still revoke eligibility.
    storage
        .rename_conversation(&chinese.id, "新建聊天")
        .unwrap();
    let default = storage
        .create_conversation_with_profile("Localized placeholder", None, None, None, true)
        .unwrap();
    let custom_default_text = storage.create_conversation("New chat").unwrap();
    drop(storage);

    let storage = Storage::open(directory.path()).unwrap();
    assert!(!storage.conversation_auto_title(&chinese.id).unwrap());
    assert!(
        !storage
            .conversation_auto_title(&custom_default_text.id)
            .unwrap()
    );
    assert!(storage.conversation_auto_title(&default.id).unwrap());
}

#[test]
#[ignore = "manual release-mode performance measurement"]
fn benchmark_load_messages() {
    use std::{hint::black_box, time::Instant};

    for count in [100, 1_000, 10_000] {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let conversation_id = storage.create_conversation("Benchmark").unwrap().id;
        {
            let mut connection = storage.lock().unwrap();
            let transaction = connection.transaction().unwrap();
            let parts = [MessagePart::Text {
                text: "对话 benchmark text. ".repeat(50),
            }];
            for position in 0..count {
                let id = format!("message-{position}");
                transaction.execute(
                    "INSERT INTO messages(id, conversation_id, role, status, position, created_at_ms)
                     VALUES (?1, ?2, 'user', 'complete', ?3, 0)",
                    params![id, conversation_id, position],
                ).unwrap();
                message::insert_parts(&transaction, &id, &parts).unwrap();
            }
            transaction.commit().unwrap();
        }
        assert_eq!(
            storage.load_messages(&conversation_id).unwrap().len(),
            count as usize
        );
        let mut samples = Vec::new();
        for _ in 0..21 {
            let start = Instant::now();
            let messages = storage.load_messages(black_box(&conversation_id)).unwrap();
            samples.push(start.elapsed());
            black_box(messages);
        }
        samples.sort();
        eprintln!(
            "load_messages count={count} median={:?} p95={:?}",
            samples[10], samples[19]
        );
    }
}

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
fn transcript_load_preserves_empty_messages_and_part_order_and_rejects_corruption() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Transcript").unwrap();
    let started = storage
        .start_generation(&conversation.id, "hello", &[], "mock")
        .unwrap();
    let parts = vec![
        MessagePart::NativeReasoning {
            text: "reasoning".into(),
        },
        MessagePart::Text {
            text: "answer".into(),
        },
    ];
    {
        let connection = storage.lock().unwrap();
        // Insert in reverse physical order: logical order comes from part_index.
        for index in [1, 0] {
            connection.execute(
                "INSERT INTO message_parts(message_id, part_index, part_json) VALUES (?1, ?2, ?3)",
                params![started.assistant_message_id, index as i64, serde_json::to_string(&parts[index]).unwrap()],
            ).unwrap();
        }
        connection
            .execute(
                "DELETE FROM message_parts WHERE message_id = ?1",
                [&started.user_message_id],
            )
            .unwrap();
    }
    let messages = storage.load_messages(&conversation.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert!(messages[0].parts.is_empty());
    assert_eq!(messages[0].id, started.user_message_id.unwrap());
    assert_eq!(messages[1].id, started.assistant_message_id);
    assert_eq!(messages[1].parts, parts);
    assert!(storage.load_messages("missing").unwrap().is_empty());

    storage.lock().unwrap().execute(
        "UPDATE message_parts SET part_json = 'invalid json' WHERE message_id = ?1 AND part_index = 1",
        [&started.assistant_message_id],
    ).unwrap();
    assert!(storage.load_messages(&conversation.id).is_err());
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
fn reopening_interrupts_triggered_generation_message() {
    let directory = tempfile::tempdir().unwrap();
    let conversation_id;
    {
        let storage = Storage::open(directory.path()).unwrap();
        conversation_id = storage.create_conversation("Test").unwrap().id;
        storage
            .start_triggered_generation(&conversation_id, "mock")
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].status, MessageStatus::Interrupted);
    assert!(
        matches!(messages[0].parts.as_slice(), [MessagePart::Error { kind, .. }] if kind == "interrupted")
    );
}

#[test]
fn regenerating_continued_triggered_reply_uses_preceding_user_message() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    let sent = storage
        .start_generation(&conversation_id, "hello", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &sent.generation_id,
            &sent.assistant_message_id,
            GenerationStatus::Failed,
            &[],
            None,
        )
        .unwrap();
    storage
        .delete_message_and_subsequent(&conversation_id, &sent.assistant_message_id)
        .unwrap();
    let triggered = storage
        .start_triggered_generation(&conversation_id, "mock")
        .unwrap();
    let text = [MessagePart::Text {
        text: "reply".to_owned(),
    }];
    storage
        .finish_generation(
            &triggered.generation_id,
            &triggered.assistant_message_id,
            GenerationStatus::Completed,
            &text,
            None,
        )
        .unwrap();
    let continued = storage
        .prepare_continue_assistant_stage_a(
            &conversation_id,
            &triggered.assistant_message_id,
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &continued.generation_id,
            &triggered.assistant_message_id,
            GenerationStatus::Completed,
            &text,
            None,
        )
        .unwrap();

    let regenerated = storage
        .prepare_regenerate_assistant_stage_a(
            &conversation_id,
            &triggered.assistant_message_id,
            "mock",
        )
        .unwrap();

    assert_eq!(regenerated.user_message_id, sent.user_message_id);
    assert!(regenerated.preserved_prior_variant);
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
                None,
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
fn edit_assistant_message_collapses_text_and_drops_stale_continuation() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    let started = storage
        .start_generation(&conversation_id, "hello", &[], "gemini_interactions")
        .unwrap();
    let continuation = ProviderContinuation {
        owner_message_id: started.assistant_message_id.clone(),
        provider: "gemini_interactions".to_owned(),
        model: "gemini-test".to_owned(),
        schema_version: 1,
        payload: "{\"steps\":[]}".to_owned(),
    };
    // Shape of a continued reply: one text part per continuation.
    storage
        .finish_generation_with_continuation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[
                MessagePart::NativeReasoning {
                    text: "think".to_owned(),
                },
                MessagePart::Text {
                    text: "Once upon".to_owned(),
                },
                MessagePart::Text {
                    text: " a time".to_owned(),
                },
            ],
            None,
            Some(&continuation),
            None,
        )
        .unwrap();

    let user_message_id = started.user_message_id.clone().unwrap();
    assert!(
        storage
            .edit_assistant_message(&conversation_id, &user_message_id, "nope")
            .is_err()
    );
    assert!(
        storage
            .edit_assistant_message(&conversation_id, &started.assistant_message_id, "  ")
            .is_err()
    );

    storage
        .edit_assistant_message(
            &conversation_id,
            &started.assistant_message_id,
            "Once upon a midnight",
        )
        .unwrap();
    drop(storage);

    let reopened = Storage::open(directory.path()).unwrap();
    let messages = reopened.load_messages(&conversation_id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].status, MessageStatus::Complete);
    assert_eq!(
        messages[1].parts,
        vec![
            MessagePart::NativeReasoning {
                text: "think".to_owned(),
            },
            MessagePart::Text {
                text: "Once upon a midnight".to_owned(),
            },
        ]
    );
    assert!(
        reopened
            .load_provider_continuations(&conversation_id, "gemini_interactions")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn edit_assistant_message_rejects_incomplete_reply() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation_id = storage.create_conversation("Test").unwrap().id;
    let started = storage
        .start_generation(&conversation_id, "hello", &[], "mock")
        .unwrap();
    assert!(
        storage
            .edit_assistant_message(&conversation_id, &started.assistant_message_id, "x")
            .is_err()
    );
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
                    attachments: Vec::new(),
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
            output: json!({"text": "hello"}),
            attachments: Vec::new(),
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
fn mcp_servers_survive_reopen_without_transport_state() {
    let directory = tempfile::tempdir().unwrap();
    {
        let storage = Storage::open(directory.path()).unwrap();
        assert!(storage.list_mcp_servers().unwrap().is_empty());
        storage
            .insert_mcp_server(&crate::storage::mcp_servers::McpServerRow {
                id: "mcp-reopen".to_owned(),
                display_name: "Reopen MCP".to_owned(),
                server_url: "http://10.0.2.2:8000/mcp".to_owned(),
                allow_insecure_http: true,
                enabled: true,
                position: 0,
                created_at_ms: 1000,
                updated_at_ms: 1000,
            })
            .unwrap();
    }
    let reopened = Storage::open(directory.path()).unwrap();
    let servers = reopened.list_mcp_servers().unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].server_url, "http://10.0.2.2:8000/mcp");
    assert!(servers[0].enabled);
    assert!(servers[0].allow_insecure_http);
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
        .import_file(
            &src_path,
            Some("photo.png".to_owned()),
            crate::asset::AssetOrigin::Upload,
        )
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
    let asset1 = storage
        .asset_store()
        .import_file(&src1, None, crate::asset::AssetOrigin::Upload)
        .unwrap();
    let asset2 = storage
        .asset_store()
        .import_file(&src2, None, crate::asset::AssetOrigin::Upload)
        .unwrap();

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
fn delete_conversation_prunes_file_and_tool_result_attachments() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let file_asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("file.png".to_owned()))
        .unwrap();
    let tool_asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("tool.png".to_owned()))
        .unwrap();
    let file_path = storage.resolve_asset_file(&file_asset.id).unwrap();
    let tool_path = storage.resolve_asset_file(&tool_asset.id).unwrap();
    let conversation = storage.create_conversation("Attachments").unwrap();
    let started = storage
        .start_generation(
            &conversation.id,
            "attachments",
            &[file_asset.clone(), tool_asset.clone()],
            "mock",
        )
        .unwrap();
    let user_message_id = started.user_message_id.unwrap();
    let parts = vec![
        MessagePart::File {
            attachment_id: file_asset.id.clone(),
            reference: file_asset.relative_path.clone(),
            name: "file.png".to_owned(),
            mime_type: file_asset.mime_type.clone(),
            size_bytes: file_asset.byte_size,
        },
        MessagePart::ToolResult {
            call_id: "call-image".to_owned(),
            name: "image_tool".to_owned(),
            result: ToolResult::Success {
                output: json!({"ok": true}),
                attachments: vec![crate::tool::ToolAttachment {
                    attachment_id: tool_asset.id.clone(),
                    mime_type: tool_asset.mime_type.clone(),
                    width: tool_asset.width,
                    height: tool_asset.height,
                    byte_size: tool_asset.byte_size,
                    sha256: tool_asset.sha256.clone(),
                }],
            },
        },
    ];
    {
        let mut connection = storage.lock().unwrap();
        let tx = connection.transaction().unwrap();
        tx.execute(
            "DELETE FROM message_parts WHERE message_id = ?1",
            [&user_message_id],
        )
        .unwrap();
        super::message::insert_parts(&tx, &user_message_id, &parts).unwrap();
        super::message::reindex_message_attachments(
            &tx,
            &user_message_id,
            &conversation.id,
            &parts,
        )
        .unwrap();
        tx.commit().unwrap();
    }

    storage.delete_conversation(&conversation.id).unwrap();

    for (asset, path) in [(file_asset, file_path), (tool_asset, tool_path)] {
        assert!(storage.get_asset(&asset.id).unwrap().is_none());
        assert!(!path.exists());
    }
}

#[test]
fn truncate_conversation_prunes_indexed_file_attachments() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Truncate attachments").unwrap();
    let first = storage
        .start_generation(&conversation.id, "first", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &first.generation_id,
            &first.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "first reply".to_owned(),
            }],
            None,
        )
        .unwrap();

    let asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("downstream.png".to_owned()))
        .unwrap();
    let path = storage.resolve_asset_file(&asset.id).unwrap();
    let second = storage
        .start_generation(
            &conversation.id,
            "second",
            std::slice::from_ref(&asset),
            "mock",
        )
        .unwrap();
    let second_user_id = second.user_message_id.unwrap();
    let parts = [MessagePart::File {
        attachment_id: asset.id.clone(),
        reference: asset.relative_path.clone(),
        name: "downstream.png".to_owned(),
        mime_type: asset.mime_type.clone(),
        size_bytes: asset.byte_size,
    }];
    {
        let mut connection = storage.lock().unwrap();
        let tx = connection.transaction().unwrap();
        tx.execute(
            "DELETE FROM message_parts WHERE message_id = ?1",
            [&second_user_id],
        )
        .unwrap();
        super::message::insert_parts(&tx, &second_user_id, &parts).unwrap();
        super::message::reindex_message_attachments(&tx, &second_user_id, &conversation.id, &parts)
            .unwrap();
        tx.commit().unwrap();
    }

    storage
        .truncate_conversation_after(&conversation.id, &first.assistant_message_id)
        .unwrap();

    assert!(storage.get_asset(&asset.id).unwrap().is_none());
    assert!(!path.exists());
}

#[test]
fn character_image_ownership_preserves_shared_assets_and_prunes_orphans() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let first_asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("first.png".to_owned()))
        .unwrap();
    let replacement_asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("replacement.png".to_owned()))
        .unwrap();
    let first_path = storage.resolve_asset_file(&first_asset.id).unwrap();
    let replacement_path = storage.resolve_asset_file(&replacement_asset.id).unwrap();

    let first_character = storage.create_character("First", "Definition").unwrap();
    storage
        .set_character_image_asset_id(&first_character.id, Some(&first_asset.id))
        .unwrap();
    let second_character = storage.duplicate_character(&first_character.id).unwrap();
    let conversation = storage.create_conversation("Shared image").unwrap();
    storage
        .start_generation(
            &conversation.id,
            "shared",
            std::slice::from_ref(&first_asset),
            "mock",
        )
        .unwrap();

    storage.delete_conversation(&conversation.id).unwrap();
    assert!(storage.get_asset(&first_asset.id).unwrap().is_some());
    assert!(first_path.exists());
    assert_eq!(
        storage
            .get_character(&second_character.id)
            .unwrap()
            .unwrap()
            .card_image_asset_id
            .as_deref(),
        Some(first_asset.id.as_str())
    );

    storage.delete_character(&first_character.id).unwrap();
    assert!(storage.get_asset(&first_asset.id).unwrap().is_some());
    storage
        .set_character_image_asset_id(&second_character.id, Some(&replacement_asset.id))
        .unwrap();
    assert!(storage.get_asset(&first_asset.id).unwrap().is_none());
    assert!(!first_path.exists());
    assert!(replacement_path.exists());

    storage.delete_character(&second_character.id).unwrap();
    assert!(storage.get_asset(&replacement_asset.id).unwrap().is_none());
    assert!(!replacement_path.exists());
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
                attachments: Vec::new(),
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
    let asset_a = storage
        .asset_store()
        .import_file(&src_a, None, crate::asset::AssetOrigin::Upload)
        .unwrap();
    let asset_b = storage
        .asset_store()
        .import_file(&src_b, None, crate::asset::AssetOrigin::Upload)
        .unwrap();
    let asset_c = storage
        .asset_store()
        .import_file(&src_c, None, crate::asset::AssetOrigin::Upload)
        .unwrap();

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
        .create_conversation_with_profile("Chat", Some(&c.id), None, None, false)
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
fn character_card_migration_and_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let c = storage.create_character("Hero", "Courageous").unwrap();
    assert_eq!(c.first_message, None);
    assert!(c.alternate_greetings.is_empty());

    let updated = storage
        .update_character_full(
            &c.id,
            "Hero",
            "Braver",
            Some("Halt!".to_owned()),
            vec!["Who?".to_owned()],
        )
        .unwrap();
    assert_eq!(updated.first_message.as_deref(), Some("Halt!"));
    assert_eq!(updated.alternate_greetings, vec!["Who?".to_owned()]);

    let loaded = storage.get_character(&c.id).unwrap().unwrap();
    assert_eq!(loaded.first_message.as_deref(), Some("Halt!"));
    assert_eq!(loaded.alternate_greetings, vec!["Who?".to_owned()]);

    let asset_id = Uuid::new_v4().to_string();
    storage
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO assets (id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms)
             VALUES (?1, 'image/png', 67, 1, 1, 'mock_sha', 'assets/mock.png', 'card.png', 0)",
            [&asset_id],
        )
        .unwrap();
    storage
        .set_character_image_asset_id(&c.id, Some(&asset_id))
        .unwrap();
    let loaded = storage.get_character(&c.id).unwrap().unwrap();
    assert_eq!(
        loaded.card_image_asset_id.as_deref(),
        Some(asset_id.as_str())
    );

    storage
        .set_character_card_raw(&c.id, br#"{"spec":"chara_card_v3"}"#.to_vec())
        .unwrap();
    assert_eq!(
        storage.get_character_card_raw(&c.id).unwrap().unwrap(),
        br#"{"spec":"chara_card_v3"}"#.to_vec()
    );
}

#[test]
fn character_raw_deleted_with_character() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let c = storage.create_character("Hero", "Courageous").unwrap();
    storage
        .set_character_card_raw(&c.id, br#"{"spec":"chara_card_v3"}"#.to_vec())
        .unwrap();
    assert!(storage.get_character_card_raw(&c.id).unwrap().is_some());

    storage.delete_character(&c.id).unwrap();
    assert!(storage.get_character_card_raw(&c.id).unwrap().is_none());
}

#[test]
fn prompt_layout_schema_migration_and_defaults() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let connection = storage.lock().unwrap();

    // 1. Check module columns exist with default values
    let mut stmt = connection
        .prepare("PRAGMA table_info(prompt_preset_modules)")
        .unwrap();
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .collect::<Result<std::collections::HashSet<String>, _>>()
        .unwrap();
    assert!(cols.contains("role"));
    assert!(cols.contains("placement"));
    assert!(cols.contains("injection_depth"));
    assert!(cols.contains("triggers_json"));

    // 2. Default preset has layout entries created automatically
    let default_preset_id: String = connection
        .query_row(
            "SELECT id FROM prompt_presets WHERE is_default = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();

    let mut layout_stmt = connection
        .prepare("SELECT entry_kind, entry_id, position, enabled FROM prompt_preset_layout WHERE preset_id = ?1 ORDER BY position ASC")
        .unwrap();
    let rows = layout_stmt
        .query_map([&default_preset_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    // 6 anchors (no modules in fresh default)
    assert_eq!(rows.len(), 6);
    let expected_anchors = [
        "system",
        "character",
        "persona",
        "scenario",
        "example_dialogue",
        "chat_history",
    ];
    for (i, (kind, id, pos, enabled)) in rows.iter().enumerate() {
        assert_eq!(kind, "anchor");
        assert_eq!(id, expected_anchors[i]);
        assert_eq!(*pos, i as i64);
        assert_eq!(*enabled, 1);
    }
}

#[test]
fn prompt_layout_migration_with_existing_modules() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let preset = storage
        .create_prompt_preset("Test Preset", "System", "Scenario", &[])
        .unwrap();
    let module = storage
        .add_custom_prompt_to_preset(&preset.id, "Lorebook", "Some lore")
        .unwrap();

    {
        let connection = storage.lock().unwrap();
        connection
            .execute(
                "DELETE FROM prompt_preset_layout WHERE preset_id = ?1",
                [&preset.id],
            )
            .unwrap();
    }

    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();
    let connection = reopened.lock().unwrap();

    let mut layout_stmt = connection
        .prepare("SELECT entry_kind, entry_id, position, enabled FROM prompt_preset_layout WHERE preset_id = ?1 ORDER BY position ASC")
        .unwrap();
    let rows = layout_stmt
        .query_map([&preset.id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    assert_eq!(rows.len(), 7);
    assert_eq!(rows[4].0, "module");
    assert_eq!(rows[4].1, module.id);
    assert_eq!(rows[4].2, 4);
    assert_eq!(rows[4].3, 1);
    assert_eq!(rows[5].0, "anchor");
    assert_eq!(rows[5].1, "example_dialogue");
    assert_eq!(rows[6].0, "anchor");
    assert_eq!(rows[6].1, "chat_history");
}

#[test]
fn delete_preset_cascades_layout() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let preset = storage
        .create_prompt_preset("Test Preset", "System", "Scenario", &[])
        .unwrap();

    {
        let connection = storage.lock().unwrap();
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM prompt_preset_layout WHERE preset_id = ?1",
                [&preset.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 6);
    }

    storage.delete_prompt_preset(&preset.id).unwrap();

    {
        let connection = storage.lock().unwrap();
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM prompt_preset_layout WHERE preset_id = ?1",
                [&preset.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }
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
        .create_conversation_with_profile("Chat", None, Some(&p.id), None, false)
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
        .create_conversation_with_profile("Game", None, None, Some(&custom.id), false)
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
    // A fixed old timestamp detects a missing update without waiting on the clock.
    let reset_timestamp = || {
        storage
            .lock()
            .unwrap()
            .execute(
                "UPDATE prompt_presets SET updated_at_ms = 1 WHERE id = ?1",
                [&custom.id],
            )
            .unwrap();
    };
    let assert_touched = || {
        assert!(
            storage
                .get_prompt_preset(&custom.id)
                .unwrap()
                .unwrap()
                .updated_at_ms
                > 1
        );
    };

    reset_timestamp();
    let m1 = storage
        .add_custom_prompt_to_preset(&custom.id, "Mod1", "Content1")
        .unwrap();
    assert_touched();

    reset_timestamp();
    storage
        .update_custom_prompt_in_preset(&custom.id, &m1.id, "Mod1 Updated", "Content1", true)
        .unwrap();
    assert_touched();

    let m2 = storage
        .add_custom_prompt_to_preset(&custom.id, "Mod2", "Content2")
        .unwrap();
    reset_timestamp();
    storage
        .reorder_custom_prompts_in_preset(&custom.id, &[m2.id.clone(), m1.id.clone()])
        .unwrap();
    assert_touched();

    reset_timestamp();
    storage
        .delete_custom_prompt_from_preset(&custom.id, &m1.id)
        .unwrap();
    assert_touched();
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
    assert_eq!(sum2.last_message_preview, None);
    assert_eq!(
        sum2.last_message_preview_code.as_deref(),
        Some("image_count")
    );
    assert_eq!(sum2.last_message_preview_image_count, Some(1));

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
    assert_eq!(sum2_multi.last_message_preview, None);
    assert_eq!(
        sum2_multi.last_message_preview_code.as_deref(),
        Some("image_count")
    );
    assert_eq!(sum2_multi.last_message_preview_image_count, Some(2));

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
    assert_eq!(sum3.last_message_preview, None);
    assert_eq!(
        sum3.last_message_preview_code.as_deref(),
        Some("generation_failed")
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
                attachments: Vec::new(),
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
        .create_conversation_with_profile("Tea Party", Some(&alice.id), None, None, false)
        .unwrap();
    let conv_b = storage
        .create_conversation_with_profile("Tech Review", Some(&bob.id), None, None, false)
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

    // Regenerate: the old response is archived as an inactive swipe variant
    // and must no longer be searchable
    assert_eq!(
        storage.search("FIRST_UNIQUE_RESPONSE", None).unwrap().len(),
        0,
        "Old assistant response must leave the search index during regenerate"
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
fn phase17_regenerate_archives_variant_and_extends_group() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Swipe Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Tell a joke", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "FIRST_RESPONSE".to_owned(),
            }],
            None,
        )
        .unwrap();

    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &regen.generation_id,
            &regen.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "SECOND_RESPONSE".to_owned(),
            }],
            None,
        )
        .unwrap();

    // The old message survives as an inactive variant of the same group.
    let (old_group, old_active, old_row_count): (Option<String>, i64, i64) = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT variant_group_id, variant_active,
                        (SELECT COUNT(*) FROM messages m2
                         WHERE m2.variant_group_id = messages.variant_group_id)
                 FROM messages WHERE id = ?1",
                [&started.assistant_message_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    };
    assert!(old_group.is_some(), "regenerated message joins a group");
    assert_eq!(old_active, 0, "archived variant is inactive");
    assert_eq!(old_row_count, 2, "group holds both variants");

    // The new variant shares the group and is the visible reply.
    let new_group: Option<String> = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT variant_group_id FROM messages WHERE id = ?1",
                [&regen.assistant_message_id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(new_group, old_group, "new variant joins the same group");

    let visible = storage.load_messages(&conv.id).unwrap();
    let assistant_texts: Vec<&str> = visible
        .iter()
        .filter(|m| m.role == MessageRole::Assistant)
        .filter_map(|m| {
            m.parts.iter().find_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        assistant_texts,
        vec!["SECOND_RESPONSE"],
        "visible transcript shows only the new variant"
    );

    // Both variants are durable: the archived text is intact on disk.
    let archived_parts =
        super::message::load_parts(&storage.lock().unwrap(), &started.assistant_message_id)
            .unwrap();
    assert!(
        archived_parts
            .iter()
            .any(|p| matches!(p, MessagePart::Text { text } if text == "FIRST_RESPONSE"))
    );
}

#[test]
fn phase17_swipe_groups_follow_message_position_when_timestamps_are_non_monotonic() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Swipe order").unwrap();
    {
        let connection = storage.lock().unwrap();
        for (id, position, created_at_ms, group, active) in [
            ("a1", 0, 3000, "group-a", 0),
            ("a2", 1, 3001, "group-a", 1),
            ("b1", 2, 1000, "group-b", 0),
            ("b2", 3, 1001, "group-b", 1),
        ] {
            connection
                .execute(
                    "INSERT INTO messages(
                       id, conversation_id, role, status, position, created_at_ms,
                       variant_group_id, variant_active
                     ) VALUES (?1, ?2, 'assistant', 'complete', ?3, ?4, ?5, ?6)",
                    params![id, conversation.id, position, created_at_ms, group, active],
                )
                .unwrap();
        }
    }

    let groups = storage.list_swipe_groups(&conversation.id).unwrap();

    assert_eq!(
        groups
            .iter()
            .map(|group| group.group_id.as_str())
            .collect::<Vec<_>>(),
        ["group-a", "group-b"]
    );
}

#[test]
fn phase17_swipe_switch_rejects_failed_variants_without_changing_visibility() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Swipe status").unwrap();
    {
        let connection = storage.lock().unwrap();
        for (id, status, position, active) in
            [("complete", "complete", 0, 1), ("failed", "failed", 1, 0)]
        {
            connection
                .execute(
                    "INSERT INTO messages(
                       id, conversation_id, role, status, position, created_at_ms,
                       variant_group_id, variant_active
                     ) VALUES (?1, ?2, 'assistant', ?3, ?4, 1000, 'group', ?5)",
                    params![id, conversation.id, status, position, active],
                )
                .unwrap();
        }
    }

    let error = storage
        .select_variant(&conversation.id, "failed")
        .unwrap_err();

    assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
    let connection = storage.lock().unwrap();
    let active_id: String = connection
        .query_row(
            "SELECT id FROM messages
             WHERE conversation_id = ?1 AND variant_group_id = 'group' AND variant_active = 1",
            [&conversation.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(active_id, "complete");
}

#[test]
fn phase17_swipe_switch_restores_variant_visibility_without_truncation() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Switch Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Greetings", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "SWIPE_ONE".to_owned(),
            }],
            None,
        )
        .unwrap();

    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &regen.generation_id,
            &regen.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "SWIPE_TWO".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Follow-up exchange must survive variant switching untouched.
    let followup = storage
        .start_generation(&conv.id, "Continue", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &followup.generation_id,
            &followup.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "FOLLOWUP_REPLY".to_owned(),
            }],
            None,
        )
        .unwrap();

    storage
        .select_variant(&conv.id, &started.assistant_message_id)
        .unwrap();

    let visible = storage.load_messages(&conv.id).unwrap();
    let assistant_texts: Vec<&str> = visible
        .iter()
        .filter(|m| m.role == MessageRole::Assistant)
        .filter_map(|m| {
            m.parts.iter().find_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        assistant_texts,
        vec!["SWIPE_ONE", "FOLLOWUP_REPLY"],
        "switching restores the first variant and keeps downstream messages"
    );

    // Search visibility follows the active flag.
    assert_eq!(storage.search("SWIPE_ONE", None).unwrap().len(), 1);
    assert_eq!(storage.search("SWIPE_TWO", None).unwrap().len(), 0);

    // Only complete assistant variants can switch; user messages and
    // non-grouped messages are rejected.
    let user_id = started.user_message_id.unwrap();
    let error = storage.select_variant(&conv.id, &user_id).unwrap_err();
    assert!(
        error
            .debug_context
            .contains("Only assistant messages can switch")
    );

    // Conversation row count is stable across browsing (no truncation).
    let message_count: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(message_count, 5, "browsing never mutates the message log");
}

#[test]
fn phase17_swipe_truncates_downstream_causally() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Causal Chat").unwrap();
    let s1 = storage
        .start_generation(&conv.id, "First turn", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "TURN_ONE_REPLY".to_owned(),
            }],
            None,
        )
        .unwrap();

    let s2 = storage
        .start_generation(&conv.id, "Second turn", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "TURN_TWO_REPLY".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Swiping the first reply truncates the whole second exchange.
    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &s1.assistant_message_id, "mock")
        .unwrap();

    let message_count: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(
        message_count, 3,
        "user message + archived variant + new variant survive"
    );

    let positions: Vec<i64> = {
        let connection = storage.lock().unwrap();
        let mut statement = connection
            .prepare("SELECT position FROM messages WHERE conversation_id = ?1 ORDER BY position")
            .unwrap();
        statement
            .query_map([&conv.id], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        positions,
        vec![0, 1, 2],
        "new variant appends after group tail"
    );
    assert_eq!(
        storage.search("TURN_TWO_REPLY", None).unwrap().len(),
        0,
        "truncated downstream leaves the search index"
    );
    assert_eq!(
        storage.search("Second turn", None).unwrap().len(),
        0,
        "truncated user message leaves the search index"
    );
    let _ = regen;
}

#[test]
fn phase17_regenerate_failed_target_replaces_without_group_growth() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Retry Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Hello", &[], "mock")
        .unwrap();
    // A directly-failed generation (no group yet) is deleted on regenerate.
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Failed,
            &[],
            None,
        )
        .unwrap();

    let retry = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();

    let (failed_row_exists, new_group): (i64, Option<String>) = {
        let connection = storage.lock().unwrap();
        let exists: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE id = ?1",
                [&started.assistant_message_id],
                |row| row.get(0),
            )
            .unwrap();
        let group: Option<String> = connection
            .query_row(
                "SELECT variant_group_id FROM messages WHERE id = ?1",
                [&retry.assistant_message_id],
                |row| row.get(0),
            )
            .unwrap();
        (exists, group)
    };
    assert_eq!(failed_row_exists, 0, "failed message is deleted on retry");
    assert!(
        new_group.is_none(),
        "fresh replacement after total failure joins no group"
    );

    // A failed swipe attempt inside an existing group keeps the group and
    // replaces the failed variant.
    storage
        .finish_generation(
            &retry.generation_id,
            &retry.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "RECOVERED_REPLY".to_owned(),
            }],
            None,
        )
        .unwrap();

    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &retry.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &regen.generation_id,
            &regen.assistant_message_id,
            GenerationStatus::Failed,
            &[],
            None,
        )
        .unwrap();

    let retry2 = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &regen.assistant_message_id, "mock")
        .unwrap();

    let (group_size, failed_row_exists): (i64, i64) = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT
                   (SELECT COUNT(*) FROM messages WHERE variant_group_id IS NOT NULL
                    AND conversation_id = ?2),
                   (SELECT COUNT(*) FROM messages WHERE id = ?1)",
                params![regen.assistant_message_id, conv.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    };
    assert_eq!(failed_row_exists, 0, "failed variant is deleted on retry");
    assert_eq!(
        group_size, 2,
        "group keeps the completed variant and the fresh replacement"
    );
    let _ = retry2;
}

#[test]
fn phase17_variant_healing_after_active_variant_deletion() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Healing Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Hi", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "HEALING_ONE".to_owned(),
            }],
            None,
        )
        .unwrap();

    let regen = storage
        .prepare_regenerate_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &regen.generation_id,
            &regen.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "HEALING_TWO".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Deleting the visible variant leaves the group headless; healing must
    // re-activate the remaining archived variant.
    storage
        .delete_message_and_subsequent(&conv.id, &regen.assistant_message_id)
        .unwrap();

    let visible = storage.load_messages(&conv.id).unwrap();
    let assistant_texts: Vec<&str> = visible
        .iter()
        .filter(|m| m.role == MessageRole::Assistant)
        .filter_map(|m| {
            m.parts.iter().find_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        assistant_texts,
        vec!["HEALING_ONE"],
        "headless group heals to its remaining variant"
    );
    assert_eq!(storage.search("HEALING_ONE", None).unwrap().len(), 1);
}

#[test]
fn phase17_continue_appends_text_and_rolls_back_on_failure() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Continue Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Begin the story", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "PART_ONE".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Continue attaches to the existing tail message without creating rows.
    let cont = storage
        .prepare_continue_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    assert_eq!(cont.assistant_message_id, started.assistant_message_id);
    assert_eq!(cont.user_message_id, None);
    let initial = storage
        .load_messages_with_terminal_generations(&conv.id)
        .unwrap();
    assert_eq!(
        initial.last().unwrap().1.as_deref(),
        Some(started.generation_id.as_str())
    );

    let message_count_before: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(message_count_before, 2, "continue adds no message rows");

    let continuation = crate::provider::ProviderContinuation {
        owner_message_id: started.assistant_message_id.clone(),
        provider: "mock".to_owned(),
        model: "test-model".to_owned(),
        schema_version: 1,
        payload: "replay-before-cancel".to_owned(),
    };
    storage
        .finish_generation_with_continuation(
            &cont.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "PART_TWO".to_owned(),
            }],
            None,
            Some(&continuation),
            None,
        )
        .unwrap();

    let parts = super::message::load_parts(&storage.lock().unwrap(), &started.assistant_message_id)
        .unwrap();
    let texts: Vec<&str> = parts
        .iter()
        .filter_map(|p| match p {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["PART_ONE", "PART_TWO"], "text is appended");
    assert_eq!(storage.search("PART_ONE", None).unwrap().len(), 1);
    assert_eq!(storage.search("PART_TWO", None).unwrap().len(), 1);
    let committed = storage
        .load_messages_with_terminal_generations(&conv.id)
        .unwrap();
    assert_eq!(
        committed.last().unwrap().1.as_deref(),
        Some(cont.generation_id.as_str())
    );
    assert_eq!(committed.last().unwrap().0.parts, parts);

    let empty_cancelled = storage
        .prepare_continue_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &empty_cancelled.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Cancelled,
            &[MessagePart::Text {
                text: String::new(),
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        storage
            .load_provider_continuations(&conv.id, "mock")
            .unwrap(),
        vec![continuation.clone()],
        "empty cancellation keeps the original replay payload"
    );

    let cancelled = storage
        .prepare_continue_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &cancelled.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Cancelled,
            &[
                MessagePart::Text {
                    text: "PART_THREE".to_owned(),
                },
                MessagePart::Text {
                    text: String::new(),
                },
                MessagePart::Error {
                    kind: "cancelled".to_owned(),
                    message: "cancelled".to_owned(),
                },
            ],
            None,
        )
        .unwrap();
    let parts = super::message::load_parts(&storage.lock().unwrap(), &started.assistant_message_id)
        .unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!(
        parts[2],
        MessagePart::Text {
            text: "PART_THREE".to_owned()
        }
    );
    assert_eq!(storage.search("PART_THREE", None).unwrap().len(), 1);
    assert!(
        storage
            .load_provider_continuations(&conv.id, "mock")
            .unwrap()
            .is_empty(),
        "appended cancellation text invalidates the old replay payload"
    );

    // A failed continuation rolls back: original text untouched.
    let cont2 = storage
        .prepare_continue_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &cont2.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Failed,
            &[MessagePart::Text {
                text: "FAILED_PART".to_owned(),
            }],
            None,
        )
        .unwrap();

    let parts_after_failure =
        super::message::load_parts(&storage.lock().unwrap(), &started.assistant_message_id)
            .unwrap();
    assert_eq!(
        parts_after_failure, parts,
        "failed continue leaves the original text intact"
    );
    assert!(storage.search("FAILED_PART", None).unwrap().is_empty());

    let (message_status, generation_status): (String, String) = {
        let connection = storage.lock().unwrap();
        let status: String = connection
            .query_row(
                "SELECT status FROM messages WHERE id = ?1",
                [&started.assistant_message_id],
                |row| row.get(0),
            )
            .unwrap();
        let gen_status: String = connection
            .query_row(
                "SELECT status FROM generations WHERE id = ?1",
                [&cont2.generation_id],
                |row| row.get(0),
            )
            .unwrap();
        (status, gen_status)
    };
    assert_eq!(message_status, "complete", "target stays complete");
    let rolled_back = storage
        .load_messages_with_terminal_generations(&conv.id)
        .unwrap();
    assert_eq!(
        rolled_back.last().unwrap().1.as_deref(),
        Some(cont2.generation_id.as_str())
    );
    assert_eq!(rolled_back.last().unwrap().0.parts, parts);

    assert_eq!(
        generation_status, "failed",
        "generation row carries the failure"
    );
}

#[test]
fn phase17_continue_requires_complete_visible_tail() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Guard Chat").unwrap();
    let s1 = storage
        .start_generation(&conv.id, "First", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "REPLY_ONE".to_owned(),
            }],
            None,
        )
        .unwrap();
    let s2 = storage
        .start_generation(&conv.id, "Second", &[], "mock")
        .unwrap();

    // Non-tail assistant message is rejected.
    let error = storage
        .prepare_continue_assistant_stage_a(&conv.id, &s1.assistant_message_id, "mock")
        .unwrap_err();
    assert!(
        error
            .debug_context
            .contains("Continue is only available for the last reply")
    );

    // Non-complete tail message is rejected (s2 is still generating).
    let error = storage
        .prepare_continue_assistant_stage_a(&conv.id, &s2.assistant_message_id, "mock")
        .unwrap_err();
    assert!(
        error
            .debug_context
            .contains("Only complete messages can be continued")
    );

    // User messages are rejected outright.
    let error = storage
        .prepare_continue_assistant_stage_a(&conv.id, &s1.user_message_id.unwrap(), "mock")
        .unwrap_err();
    assert!(
        error
            .debug_context
            .contains("Only assistant messages can be continued")
    );
}

#[test]
fn phase17_continue_recovery_preserves_original_text() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Recovery Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Hello", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "ORIGINAL_TEXT".to_owned(),
            }],
            None,
        )
        .unwrap();

    // Leave a continue generation nonterminal, then reopen: recovery must
    // mark the generation interrupted without clobbering the target.
    let cont = storage
        .prepare_continue_assistant_stage_a(&conv.id, &started.assistant_message_id, "mock")
        .unwrap();
    drop(cont);
    drop(storage);

    let storage = Storage::open(directory.path()).unwrap();
    let parts = super::message::load_parts(&storage.lock().unwrap(), &started.assistant_message_id)
        .unwrap();
    let texts: Vec<&str> = parts
        .iter()
        .filter_map(|p| match p {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        vec!["ORIGINAL_TEXT"],
        "startup recovery must not clobber the continue target"
    );

    let (message_status, interrupting_generations): (String, i64) = {
        let connection = storage.lock().unwrap();
        let status: String = connection
            .query_row(
                "SELECT status FROM messages WHERE id = ?1",
                [&started.assistant_message_id],
                |row| row.get(0),
            )
            .unwrap();
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM generations
                 WHERE status = 'interrupted' AND kind = 'continue'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        (status, count)
    };
    assert_eq!(message_status, "complete");
    assert_eq!(interrupting_generations, 1);
}

#[test]
fn phase17_impersonate_is_headless_and_recovers_cleanly() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let conv = storage.create_conversation("Impersonate Chat").unwrap();
    let started = storage
        .start_generation(&conv.id, "Hi", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "GREETING".to_owned(),
            }],
            None,
        )
        .unwrap();

    let message_count_before: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };

    let draft = storage
        .prepare_impersonate_stage_a(&conv.id, "mock")
        .unwrap();

    let (kind, user_id, assistant_id): (String, Option<String>, Option<String>) = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT kind, user_message_id, assistant_message_id FROM generations
                 WHERE id = ?1",
                [&draft.generation_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    };
    assert_eq!(kind, "impersonate");
    assert_eq!(user_id, None);
    assert_eq!(assistant_id, None);

    let message_count_mid: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(
        message_count_mid, message_count_before,
        "impersonate creates no message rows"
    );

    // Completing the draft persists nothing on the message side.
    storage
        .finish_generation(
            &draft.generation_id,
            "",
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "DRAFT_REPLY".to_owned(),
            }],
            None,
        )
        .unwrap();
    let message_count_after: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(message_count_after, message_count_before);
    assert_eq!(storage.search("DRAFT_REPLY", None).unwrap().len(), 0);

    // A nonterminal impersonate recovers without touching any message.
    let pending = storage
        .prepare_impersonate_stage_a(&conv.id, "mock")
        .unwrap();
    drop(pending);
    drop(storage);

    let storage = Storage::open(directory.path()).unwrap();
    let interrupted_drafts: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM generations
                 WHERE status = 'interrupted' AND kind = 'impersonate'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(interrupted_drafts, 1);
    let final_count: i64 = {
        let connection = storage.lock().unwrap();
        connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
                [&conv.id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(final_count, message_count_before);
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
fn phase12b_snippet_maps_expanding_unicode_case_fold_to_original_characters() {
    let content = format!("İé {}", "tail ".repeat(80));
    let snippet = super::search::build_snippet(&content, "é", 40);

    assert!(snippet.contains("İé"));
    assert!(snippet.chars().count() <= 41);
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

#[tokio::test]
async fn phase12c1_conversation_export_metadata_and_messages() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();

    let char_view = storage
        .create_character("Alice In Wonderland", "A curious girl")
        .unwrap();
    let persona_view = storage
        .create_persona("Explorer", "Loves adventuring")
        .unwrap();
    let preset_view = storage
        .create_prompt_preset(
            "Adventure Preset",
            "System instruction",
            "In the forest",
            &[],
        )
        .unwrap();

    let conv = storage
        .create_conversation_with_profile(
            "Rabbit Hole Adventure",
            Some(&char_view.id),
            Some(&persona_view.id),
            Some(&preset_view.id),
            false,
        )
        .unwrap();

    let s1 = storage
        .start_generation(&conv.id, "Hello Alice, what do you see?", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "I see a white rabbit with a pocket watch!".to_owned(),
            }],
            None,
        )
        .unwrap();

    let export = storage
        .get_conversation_export_projection(&conv.id)
        .unwrap();
    assert_eq!(export.format, "kevera-conversation");
    assert_eq!(export.version, 1);
    assert_eq!(export.conversation.title, "Rabbit Hole Adventure");
    assert_eq!(
        export.conversation.character_name.as_deref(),
        Some("Alice In Wonderland")
    );
    assert_eq!(
        export.conversation.persona_name.as_deref(),
        Some("Explorer")
    );
    assert_eq!(
        export.conversation.prompt_preset_name.as_deref(),
        Some("Adventure Preset")
    );
    assert_eq!(export.conversation.messages.len(), 2);
    assert_eq!(export.conversation.messages[0].role, "user");
    assert_eq!(export.conversation.messages[1].role, "assistant");

    let md = crate::export::render_markdown(&export);
    assert!(md.contains("# Rabbit Hole Adventure"));
    assert!(md.contains("Character: Alice In Wonderland"));
    assert!(md.contains("Persona: Explorer"));
    assert!(md.contains("Preset: Adventure Preset"));
    assert!(md.contains("## You"));
    assert!(md.contains("Hello Alice, what do you see?"));
    assert!(md.contains("## Alice In Wonderland"));
    assert!(md.contains("I see a white rabbit with a pocket watch!"));

    let json_str = crate::export::render_json(&export).unwrap();
    assert!(json_str.contains("\"format\": \"kevera-conversation\""));
    assert!(json_str.contains("\"version\": 1"));
    assert!(json_str.contains("\"title\": \"Rabbit Hole Adventure\""));
}

#[tokio::test]
async fn phase12c1_conversation_export_strict_privacy_boundary() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();

    let reasoning_nonce = "NONCE_REASONING_78234190";
    let draft_nonce = "NONCE_DRAFT_84920183";
    let tool_arg_nonce = "NONCE_TOOL_ARG_1192834";
    let tool_res_nonce = "NONCE_TOOL_RES_9928341";
    let continuation_nonce = "NONCE_CONTINUATION_4482910";
    let sys_prompt_nonce = "NONCE_SYS_PROMPT_5561029";
    let char_def_nonce = "NONCE_CHAR_DEF_6672819";
    let persona_content_nonce = "NONCE_PERSONA_CONTENT_7783920";

    let char_view = storage
        .create_character("Privacy Char", char_def_nonce)
        .unwrap();
    let persona_view = storage
        .create_persona("Privacy Persona", persona_content_nonce)
        .unwrap();
    let preset_view = storage
        .create_prompt_preset("Privacy Preset", sys_prompt_nonce, "Secret scenario", &[])
        .unwrap();

    let conv = storage
        .create_conversation_with_profile(
            "Privacy Test Conversation",
            Some(&char_view.id),
            Some(&persona_view.id),
            Some(&preset_view.id),
            false,
        )
        .unwrap();

    let s = storage
        .start_generation(&conv.id, "User visible question", &[], "mock")
        .unwrap();

    let assistant_parts = vec![
        MessagePart::NativeReasoning {
            text: reasoning_nonce.to_owned(),
        },
        MessagePart::TaggedDraft {
            text: draft_nonce.to_owned(),
        },
        MessagePart::ToolCall {
            call: crate::tool::ToolCall {
                id: "call_1".to_owned(),
                name: "test_tool".to_owned(),
                arguments: serde_json::json!({ "secret": tool_arg_nonce }),
            },
        },
        MessagePart::ToolResult {
            call_id: "call_1".to_owned(),
            name: "test_tool".to_owned(),
            result: crate::tool::ToolResult::Success {
                output: serde_json::json!({ "secret_result": tool_res_nonce }),
                attachments: Vec::new(),
            },
        },
        MessagePart::Text {
            text: "Assistant final visible text".to_owned(),
        },
    ];

    let continuation = crate::provider::ProviderContinuation {
        owner_message_id: s.assistant_message_id.clone(),
        provider: "gemini".to_owned(),
        model: "gemini-2.5".to_owned(),
        schema_version: 1,
        payload: continuation_nonce.to_owned(),
    };

    storage
        .finish_generation_with_continuation(
            &s.generation_id,
            &s.assistant_message_id,
            GenerationStatus::Completed,
            &assistant_parts,
            None,
            Some(&continuation),
            None,
        )
        .unwrap();

    let export = storage
        .get_conversation_export_projection(&conv.id)
        .unwrap();
    let md = crate::export::render_markdown(&export);
    let json_str = crate::export::render_json(&export).unwrap();

    for output in [&md, &json_str] {
        assert!(
            !output.contains(reasoning_nonce),
            "Reasoning must not appear in export"
        );
        assert!(
            !output.contains(draft_nonce),
            "Draft must not appear in export"
        );
        assert!(
            !output.contains(tool_arg_nonce),
            "Tool args must not appear in export"
        );
        assert!(
            !output.contains(tool_res_nonce),
            "Tool results must not appear in export"
        );
        assert!(
            !output.contains(continuation_nonce),
            "Continuation must not appear in export"
        );
        assert!(
            !output.contains(sys_prompt_nonce),
            "System prompt must not appear in export"
        );
        assert!(
            !output.contains(char_def_nonce),
            "Character definition must not appear in export"
        );
        assert!(
            !output.contains(persona_content_nonce),
            "Persona content must not appear in export"
        );
        assert!(
            !output.contains("Secret scenario"),
            "Scenario must not appear in export"
        );

        assert!(
            output.contains("Privacy Char"),
            "Character name should appear in export"
        );
        assert!(
            output.contains("Privacy Persona"),
            "Persona name should appear in export"
        );
        assert!(
            output.contains("Privacy Preset"),
            "Preset name should appear in export"
        );
        assert!(
            output.contains("User visible question"),
            "User text must appear"
        );
        assert!(
            output.contains("Assistant final visible text"),
            "Final assistant text must appear"
        );
    }
}

#[tokio::test]
async fn phase12c1_conversation_export_partial_assistant_omitted() {
    use crate::export::ExportMessagePart;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();

    let conv = storage.create_conversation("Partial Conv").unwrap();

    // 1. Failed generation
    let s_failed = storage
        .start_generation(&conv.id, "Question 1", &[], "mock")
        .unwrap();
    let failed_err = CoreError::provider("Generation failed due to network");
    storage
        .finish_generation(
            &s_failed.generation_id,
            &s_failed.assistant_message_id,
            GenerationStatus::Failed,
            &[MessagePart::Text {
                text: "Partial text that should not appear".to_owned(),
            }],
            Some(&failed_err),
        )
        .unwrap();

    // 2. Interrupted generation
    let s_interrupted = storage
        .start_generation(&conv.id, "Question 2", &[], "mock")
        .unwrap();
    let interrupted_err = CoreError::provider("Generation was interrupted by restart");
    storage
        .finish_generation(
            &s_interrupted.generation_id,
            &s_interrupted.assistant_message_id,
            GenerationStatus::Interrupted,
            &[MessagePart::Text {
                text: "Another partial text that should not appear".to_owned(),
            }],
            Some(&interrupted_err),
        )
        .unwrap();

    // 3. Complete generation
    let s_complete = storage
        .start_generation(&conv.id, "Question 3", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &s_complete.generation_id,
            &s_complete.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "Valid complete answer 3".to_owned(),
            }],
            None,
        )
        .unwrap();

    let export = storage
        .get_conversation_export_projection(&conv.id)
        .unwrap();
    let md = crate::export::render_markdown(&export);
    let json_str = crate::export::render_json(&export).unwrap();

    for output in [&md, &json_str] {
        assert!(!output.contains("Partial text that should not appear"));
        assert!(!output.contains("Another partial text that should not appear"));
        assert!(!output.contains("Generation failed due to network"));
        assert!(!output.contains("Generation was interrupted"));
        assert!(output.contains("Question 1"));
        assert!(output.contains("Question 2"));
        assert!(output.contains("Question 3"));
        assert!(output.contains("Valid complete answer 3"));
    }

    // Assistant messages: only Question 3's complete answer is present
    let assistant_msgs: Vec<_> = export
        .conversation
        .messages
        .iter()
        .filter(|m| m.role == "assistant")
        .collect();
    assert_eq!(assistant_msgs.len(), 1);
    if let ExportMessagePart::Text { text } = &assistant_msgs[0].parts[0] {
        assert_eq!(text, "Valid complete answer 3");
    } else {
        panic!("Expected text part");
    }
}

#[tokio::test]
async fn phase12c1_conversation_export_read_only_and_archived() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();

    let conv = storage.create_conversation("Archived Readonly").unwrap();
    let _initial_activity = conv.last_activity_at_ms;
    let _initial_updated = conv.updated_at_ms;

    // Archive it
    storage.set_conversation_archived(&conv.id, true).unwrap();
    let conv_archived = storage
        .list_conversation_summaries(true)
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    assert!(conv_archived.is_archived);

    // Export archived conversation
    let export = storage
        .get_conversation_export_projection(&conv.id)
        .unwrap();
    assert_eq!(export.conversation.title, "Archived Readonly");

    // Check that activity timestamp was not modified by export
    let conv_after = storage
        .list_conversation_summaries(true)
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .unwrap();
    assert_eq!(
        conv_after.last_activity_at_ms,
        conv_archived.last_activity_at_ms
    );
}

#[tokio::test]
async fn phase12c1_conversation_export_busy_guard_and_file_lifecycle() {
    use crate::generation::CoreInner;

    let temp = tempfile::tempdir().unwrap();
    let core = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(temp.path()).unwrap(), false).unwrap(),
    );

    let conv = core.storage.create_conversation("Busy Chat").unwrap();

    // Prepare export when idle: succeeds
    let prepared = core
        .prepare_conversation_export(&conv.id, crate::export::ExportFormat::Markdown)
        .unwrap();
    assert!(std::path::Path::new(&prepared.local_path).is_file());
    assert_eq!(prepared.suggested_filename, "Busy Chat.md");
    assert_eq!(prepared.mime_type, "text/markdown");

    // Cleanup prepared file
    core.cleanup_prepared_file(&prepared.local_path).unwrap();
    assert!(!std::path::Path::new(&prepared.local_path).exists());

    // Now simulate active generation on conv
    let reservation = core.reserve_conversation(&conv.id).unwrap();

    // While busy, prepare_conversation_export must return ConversationBusy
    let busy_err = core
        .prepare_conversation_export(&conv.id, crate::export::ExportFormat::Json)
        .unwrap_err();
    assert_eq!(busy_err.kind, crate::error::CoreErrorKind::ConversationBusy);

    drop(reservation);

    // Idle again: export succeeds
    let prepared_json = core
        .prepare_conversation_export(&conv.id, crate::export::ExportFormat::Json)
        .unwrap();
    assert!(std::path::Path::new(&prepared_json.local_path).is_file());
    assert_eq!(prepared_json.suggested_filename, "Busy Chat.json");
    assert_eq!(prepared_json.mime_type, "application/json");

    core.cleanup_prepared_file(&prepared_json.local_path)
        .unwrap();
    assert!(!std::path::Path::new(&prepared_json.local_path).exists());
}

#[test]
fn prepared_file_cleanup_cannot_escape_the_tmp_directory() {
    use crate::generation::CoreInner;

    let temp = tempfile::tempdir().unwrap();
    let core = CoreInner::new(Storage::open(temp.path()).unwrap()).unwrap();
    std::fs::create_dir_all(temp.path().join("tmp")).unwrap();
    let database = temp.path().join("kevera.sqlite3");
    let before = std::fs::metadata(&database).unwrap().len();
    let escaping_path = temp.path().join("tmp/../kevera.sqlite3");

    core.cleanup_prepared_file(escaping_path.to_str().unwrap())
        .unwrap();

    assert!(database.is_file());
    assert_eq!(std::fs::metadata(database).unwrap().len(), before);
}

#[tokio::test]
async fn phase12c2_full_backup_roundtrip_restores_all_state_and_assets() {
    use crate::generation::CoreInner;

    fn schema_signature(storage: &Storage) -> Vec<(String, String, String)> {
        let connection = storage.lock().unwrap();
        let mut statement = connection
            .prepare(
                "SELECT type, name, sql
                 FROM sqlite_master
                 WHERE type IN ('table', 'index', 'trigger')
                   AND name NOT LIKE 'sqlite_%'
                   AND sql IS NOT NULL
                 ORDER BY type, name",
            )
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    let temp = tempfile::tempdir().unwrap();
    let core = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(temp.path()).unwrap(), false).unwrap(),
    );

    // 1. Setup conversation, character, persona, preset
    let char_view = core
        .storage
        .create_character("Alice", "Adventurer in wonderland")
        .unwrap();
    let persona_view = core
        .storage
        .create_persona("Traveler", "Curious explorer")
        .unwrap();
    let preset_view = core
        .storage
        .create_prompt_preset("Fantasy RP", "You are an AI narrator", "Forest", &[])
        .unwrap();

    let conv = core.storage.create_conversation("Adventure Tale").unwrap();
    core.storage
        .update_conversation_profile(
            &conv.id,
            Some(&char_view.id),
            Some(&persona_view.id),
            &preset_view.id,
        )
        .unwrap();

    // Store an image asset
    let test_png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let img_path = temp.path().join("test_sample.png");
    std::fs::write(&img_path, test_png).unwrap();

    let stored_asset = core
        .storage
        .asset_store()
        .import_file(
            &img_path,
            Some("sample.png".to_owned()),
            crate::asset::AssetOrigin::Upload,
        )
        .unwrap();
    {
        let conn = core.storage.lock().unwrap();
        conn.execute(
            "INSERT INTO assets (id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                stored_asset.id,
                stored_asset.mime_type,
                stored_asset.byte_size as i64,
                stored_asset.width as i64,
                stored_asset.height as i64,
                stored_asset.sha256,
                stored_asset.relative_path,
                stored_asset.original_file_name,
                stored_asset.created_at_ms,
            ],
        )
        .unwrap();
    }

    // Add user and assistant messages
    let s = core
        .storage
        .start_generation(
            &conv.id,
            "Look at this magic crystal",
            std::slice::from_ref(&stored_asset),
            "mock",
        )
        .unwrap();
    core.storage
        .finish_generation(
            &s.generation_id,
            &s.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "The crystal shines with ancient blue light.".to_owned(),
            }],
            None,
        )
        .unwrap();
    let mut backup_scene_state = crate::scene_state::SceneState {
        scene: crate::scene_state::EnvironmentState {
            location: Some("Crystal cavern".to_owned()),
            situation: Some("The crystal is awakening".to_owned()),
            ..Default::default()
        },
        ..Default::default()
    };
    backup_scene_state.characters.insert(
        char_view.id.clone(),
        crate::scene_state::CharacterRuntimeState {
            action: Some("studying the crystal".to_owned()),
            affect: crate::scene_state::AffectState {
                openness: 77,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    backup_scene_state.variables.insert(
        "crystal_awake".to_owned(),
        crate::scene_state::CustomVariableValue::Bool(true),
    );
    backup_scene_state
        .locked_fields
        .insert("scene.location".to_owned());
    let active_scene_snapshot = core.storage.get_active_scene_snapshot(&conv.id).unwrap();
    core.storage
        .update_scene_state_manually(
            &conv.id,
            &backup_scene_state,
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.id.as_str()),
            active_scene_snapshot
                .as_ref()
                .map(|snapshot| snapshot.revision),
        )
        .unwrap();

    // Configure MCP
    let mcp_srv = crate::storage::mcp_servers::McpServerRow {
        id: "mcp-test".to_owned(),
        display_name: "Example MCP".to_owned(),
        server_url: "https://example.com/mcp".to_owned(),
        allow_insecure_http: false,
        enabled: true,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
    };
    core.storage.insert_mcp_server(&mcp_srv).unwrap();

    // Seed current-schema state added after the original Phase 12C2 backup test.
    let provider_profile = crate::storage::provider_profiles::ProviderProfileRow {
        id: "provider-current-schema".to_owned(),
        display_name: "Current OpenAI".to_owned(),
        kind: "openai_compatible".to_owned(),
        base_url: "https://api.example.com/v1".to_owned(),
        model: "gpt-5.6".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: Some(128_000),
        response_reserve_tokens: Some(8_192),
        position: 0,
        created_at_ms: 2_000,
        updated_at_ms: 2_000,
        reasoning_effort: Some("high".to_owned()),
        use_responses_api: true,
    };
    core.storage
        .insert_provider_profile(&provider_profile)
        .unwrap();
    core.storage
        .set_active_provider_profile_id(&provider_profile.id)
        .unwrap();
    core.storage
        .set_album_asset_favorite(&stored_asset.id, true)
        .unwrap();
    core.storage
        .set_album_asset_hidden(&stored_asset.id, true)
        .unwrap();
    {
        let connection = core.storage.lock().unwrap();
        connection
            .execute(
                "INSERT INTO moments(
                   id, author_character_id, created_at_ms, body, image_prompt, model, prompt_version
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    "moment-current-schema",
                    char_view.id,
                    2_000,
                    "A restored moment",
                    "blue crystal",
                    "gpt-5.6",
                    "v1"
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO business_settings(key, value_json, updated_at_ms)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    "ui.display",
                    r#"{"theme_mode":"dark","markdown_user":true,"markdown_reasoning":false,"markdown_assistant":true,"auto_collapse_code_block":true,"auto_collapse_code_block_lines":8,"code_block_wrap":true}"#,
                    2_000
                ],
            )
            .unwrap();
    }
    let schema_before_backup = schema_signature(&core.storage);

    // 2. Prepare full backup
    let prepared_backup = core.prepare_full_backup().unwrap();
    assert!(
        prepared_backup
            .suggested_filename
            .ends_with(".kevera-backup")
    );
    assert!(std::path::Path::new(&prepared_backup.local_path).is_file());

    // Verify ZIP archive contents and manifest
    {
        let file = std::fs::File::open(&prepared_backup.local_path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut entry_names = Vec::new();
        for i in 0..zip.len() {
            entry_names.push(zip.by_index(i).unwrap().name().to_owned());
        }
        assert!(entry_names.contains(&"manifest.json".to_owned()));
        assert!(entry_names.contains(&"database.sqlite".to_owned()));
        assert!(entry_names.iter().any(|n| n.starts_with("assets/")));

        let mut manifest_entry = zip.by_name("manifest.json").unwrap();
        let mut manifest_str = String::new();
        std::io::Read::read_to_string(&mut manifest_entry, &mut manifest_str).unwrap();
        let manifest: crate::backup::BackupManifest = serde_json::from_str(&manifest_str).unwrap();
        assert_eq!(manifest.format, "kevera-backup");
        assert_eq!(manifest.format_version, 1);
        assert!(!manifest.secrets_included);
        assert_eq!(manifest.assets.len(), 1);
        assert_eq!(manifest.assets[0].asset_id, stored_asset.id);
    }

    // 3. Mutate live state (delete conversation, alter character, delete preset)
    core.storage.delete_conversation(&conv.id).unwrap();
    assert!(
        core.storage
            .list_conversations()
            .unwrap()
            .into_iter()
            .all(|c| c.id != conv.id)
    );
    core.storage.delete_prompt_preset(&preset_view.id).unwrap();
    core.storage
        .update_character(&char_view.id, "Alice Updated", "Different")
        .unwrap();
    core.storage
        .delete_provider_profile(&provider_profile.id)
        .unwrap();
    core.storage.clear_active_provider_profile_id().unwrap();
    core.storage
        .set_album_asset_favorite(&stored_asset.id, false)
        .unwrap();
    core.storage
        .set_album_asset_hidden(&stored_asset.id, false)
        .unwrap();
    {
        let connection = core.storage.lock().unwrap();
        connection
            .execute(
                "DELETE FROM moments WHERE id = ?1",
                ["moment-current-schema"],
            )
            .unwrap();
        connection
            .execute(
                "DELETE FROM business_settings WHERE key = ?1",
                ["ui.display"],
            )
            .unwrap();
    }

    // 4. Restore from backup
    core.apply_restore(&prepared_backup.local_path).unwrap();

    // Close every live handle and exercise the same startup path as an app reopen.
    drop(core);
    let core = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(temp.path()).unwrap(), false).unwrap(),
    );

    // 5. Verify restored state after reopen
    assert_eq!(schema_signature(&core.storage), schema_before_backup);
    let restored_conv = core
        .storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id)
        .expect("Conversation must be restored");
    assert_eq!(restored_conv.title, "Adventure Tale");
    assert_eq!(
        restored_conv.character_id.as_deref(),
        Some(char_view.id.as_str())
    );
    assert_eq!(
        restored_conv.persona_id.as_deref(),
        Some(persona_view.id.as_str())
    );
    assert_eq!(restored_conv.prompt_preset_id, preset_view.id);

    let restored_messages = core.storage.load_messages(&conv.id).unwrap();
    assert_eq!(restored_messages.len(), 2);
    assert_eq!(restored_messages[0].role, MessageRole::User);
    assert_eq!(restored_messages[1].role, MessageRole::Assistant);

    let restored_scene_state = core.storage.get_active_scene_state(&conv.id).unwrap();
    assert_eq!(restored_scene_state, backup_scene_state);

    let restored_char = core.storage.get_character(&char_view.id).unwrap().unwrap();
    assert_eq!(restored_char.name, "Alice");
    assert_eq!(restored_char.definition, "Adventurer in wonderland");

    let restored_preset = core
        .storage
        .get_prompt_preset(&preset_view.id)
        .unwrap()
        .unwrap();
    assert_eq!(restored_preset.name, "Fantasy RP");

    let restored_mcp_servers = core.storage.list_mcp_servers().unwrap();
    assert_eq!(restored_mcp_servers.len(), 1);
    assert!(restored_mcp_servers[0].enabled);
    assert_eq!(
        restored_mcp_servers[0].server_url,
        "https://example.com/mcp"
    );

    let restored_profile = core
        .storage
        .get_provider_profile(&provider_profile.id)
        .unwrap()
        .expect("Provider profile must be restored");
    assert_eq!(restored_profile.reasoning_effort.as_deref(), Some("high"));
    assert!(restored_profile.use_responses_api);
    assert_eq!(
        core.storage
            .get_active_provider_profile_id()
            .unwrap()
            .as_deref(),
        None, // Restore starts with Mock until a profile is explicitly activated.
    );

    {
        let connection = core.storage.lock().unwrap();
        let favorite: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM album_favorite_assets WHERE asset_id = ?1",
                [&stored_asset.id],
                |row| row.get(0),
            )
            .unwrap();
        let hidden: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM album_hidden_assets WHERE asset_id = ?1",
                [&stored_asset.id],
                |row| row.get(0),
            )
            .unwrap();
        let moment_body: String = connection
            .query_row(
                "SELECT body FROM moments WHERE id = ?1",
                ["moment-current-schema"],
                |row| row.get(0),
            )
            .unwrap();
        let display_settings: String = connection
            .query_row(
                "SELECT value_json FROM business_settings WHERE key = ?1",
                ["ui.display"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(favorite, 1);
        assert_eq!(hidden, 1);
        assert_eq!(moment_body, "A restored moment");
        let display_settings: serde_json::Value = serde_json::from_str(&display_settings).unwrap();
        assert_eq!(display_settings["theme_mode"], "dark");
        assert_eq!(display_settings["code_block_wrap"], true);
    }

    // Verify restored asset file exists and is readable
    let restored_asset_file = core
        .storage
        .asset_store()
        .resolve_path(&stored_asset.relative_path)
        .unwrap();
    assert!(restored_asset_file.is_file());

    // Verify FTS search works on restored conversation messages
    let search_hits = core.storage.search("crystal", None).unwrap();
    assert!(
        !search_hits.is_empty(),
        "Restored content must be indexed in FTS5"
    );

    // Clean up prepared backup file
    core.cleanup_prepared_file(&prepared_backup.local_path)
        .unwrap();
    assert!(!std::path::Path::new(&prepared_backup.local_path).exists());
}

#[tokio::test]
async fn phase12c2_restore_fails_cleanly_on_tampered_asset_and_leaves_live_untouched() {
    use crate::generation::CoreInner;
    use zip::write::SimpleFileOptions;

    let temp = tempfile::tempdir().unwrap();
    let core = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(temp.path()).unwrap(), false).unwrap(),
    );

    let conv = core.storage.create_conversation("Safe Chat").unwrap();

    // Create an invalid zip containing a manifest with mismatched hash
    let fake_zip_path = temp.path().join("tampered.kevera-backup");
    {
        let file = std::fs::File::create(&fake_zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default();

        let manifest = crate::backup::BackupManifest {
            format: "kevera-backup".to_owned(),
            format_version: 1,
            created_at_ms: 1000,
            source_schema_version: 1,
            database: crate::backup::BackupDatabaseMeta {
                path: "database.sqlite".to_owned(),
                size_bytes: 100,
                sha256: "deadbeef0000".to_owned(), // Mismatched!
            },
            assets: vec![],
            secrets_included: false,
            api_keys: None,
        };

        zip.start_file("manifest.json", options).unwrap();
        std::io::Write::write_all(&mut zip, &serde_json::to_vec(&manifest).unwrap()).unwrap();
        zip.start_file("database.sqlite", options).unwrap();
        std::io::Write::write_all(&mut zip, b"not 100 bytes and wrong hash").unwrap();
        zip.finish().unwrap();
    }

    // Attempt restore: must fail
    let err = core
        .apply_restore(&fake_zip_path.to_string_lossy())
        .unwrap_err();
    assert_eq!(err.kind, crate::error::CoreErrorKind::InvalidInput);

    // Live state MUST be completely untouched
    let live_conv = core
        .storage
        .list_conversations()
        .unwrap()
        .into_iter()
        .find(|c| c.id == conv.id);
    assert!(live_conv.is_some());
    assert_eq!(live_conv.unwrap().title, "Safe Chat");
}

#[tokio::test]
async fn phase12c2_backup_and_restore_blocked_when_busy() {
    use crate::generation::CoreInner;

    let temp = tempfile::tempdir().unwrap();
    let core = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(temp.path()).unwrap(), false).unwrap(),
    );

    let conv = core
        .storage
        .create_conversation("Active Busy Chat")
        .unwrap();
    let prepared_idle_backup = core.prepare_full_backup().unwrap();

    // Simulate active generation
    let reservation = core.reserve_conversation(&conv.id).unwrap();

    // Backup blocked
    let backup_err = core.prepare_full_backup().unwrap_err();
    assert_eq!(
        backup_err.kind,
        crate::error::CoreErrorKind::ConversationBusy
    );

    // Restore blocked
    let restore_err = core
        .apply_restore(&prepared_idle_backup.local_path)
        .unwrap_err();
    assert_eq!(
        restore_err.kind,
        crate::error::CoreErrorKind::ConversationBusy
    );

    drop(reservation);

    // Idle again: restore succeeds
    core.apply_restore(&prepared_idle_backup.local_path)
        .unwrap();
    core.cleanup_prepared_file(&prepared_idle_backup.local_path)
        .unwrap();
}

#[tokio::test]
async fn phase12c2_restore_recovers_nonterminal_generation_and_tool_runs() {
    use crate::generation::CoreInner;

    // Source: a database whose last generation never reached a terminal
    // state (as after a crash), plus a requested tool run.
    let source_dir = tempfile::tempdir().unwrap();
    let source = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(source_dir.path()).unwrap(), false).unwrap(),
    );
    let conversation = source.storage.create_conversation("Stuck Chat").unwrap();
    let started = source
        .storage
        .start_generation(&conversation.id, "hello", &[], "mock")
        .unwrap();
    let call = ToolCall {
        id: "call-1".to_owned(),
        name: "echo".to_owned(),
        arguments: json!({"text": "hello"}),
    };
    let tool_run = source
        .storage
        .create_tool_run(&started.generation_id, &call)
        .unwrap();
    assert_eq!(tool_run.status, ToolRunStatus::Requested);

    let prepared = source.prepare_full_backup().unwrap();

    // Restore into a fresh target core.
    let target_dir = tempfile::tempdir().unwrap();
    let target = std::sync::Arc::new(
        CoreInner::new_with_debug_tools(Storage::open(target_dir.path()).unwrap(), false).unwrap(),
    );
    target.apply_restore(&prepared.local_path).unwrap();

    // The restored generation must be terminal: its assistant message is
    // interrupted with a visible error part, the generation row is
    // interrupted, and the requested tool run is interrupted.
    let messages = target.storage.load_messages(&conversation.id).unwrap();
    assert_eq!(messages.len(), 2);
    let assistant = &messages[1];
    assert_eq!(assistant.status, MessageStatus::Interrupted);
    assert!(matches!(
        assistant.parts.as_slice(),
        [MessagePart::Error { .. }]
    ));
    {
        let connection = target.storage.lock().unwrap();
        let generation_status: String = connection
            .query_row(
                "SELECT status FROM generations WHERE id = ?1",
                [&started.generation_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(generation_status, "interrupted");
        let tool_run_status: String = connection
            .query_row(
                "SELECT status FROM tool_runs WHERE id = ?1",
                [&tool_run.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tool_run_status, "interrupted");
    }

    // The restored conversation is not stuck busy: retrying the interrupted
    // assistant message is accepted instead of returning ConversationBusy.
    let retry = target.storage.prepare_retry_generation_stage_a(
        &conversation.id,
        &started.assistant_message_id,
        "mock",
    );
    assert!(retry.is_ok());

    source.cleanup_prepared_file(&prepared.local_path).unwrap();
}

#[test]
fn prompt_layout_reorder_and_toggle() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let preset = storage
        .create_prompt_preset("Layout Preset", "System", "Scenario", &[])
        .unwrap();

    // 默认 6 个 anchor
    assert_eq!(preset.layout.len(), 6);
    assert_eq!(preset.layout[0].entry_id, "system");
    assert_eq!(preset.layout[1].entry_id, "character");
    assert_eq!(preset.layout[2].entry_id, "persona");
    assert_eq!(preset.layout[3].entry_id, "scenario");
    assert_eq!(preset.layout[4].entry_id, "example_dialogue");
    assert_eq!(preset.layout[5].entry_id, "chat_history");

    // 颠倒顺序：chat_history 放在最前面
    let mut reversed_entries = preset
        .layout
        .iter()
        .map(|e| (e.entry_kind, e.entry_id.clone()))
        .collect::<Vec<_>>();
    reversed_entries.reverse();

    storage
        .reorder_prompt_preset_layout(&preset.id, &reversed_entries)
        .unwrap();

    let updated = storage.get_prompt_preset(&preset.id).unwrap().unwrap();
    assert_eq!(updated.layout[0].entry_id, "chat_history");
    assert_eq!(updated.layout[5].entry_id, "system");

    // 禁用 system / chat_history anchor 被引擎守卫拒绝（二者为必需锚点）
    let err = storage.toggle_layout_entry(
        &preset.id,
        crate::prompt::LayoutEntryKind::Anchor,
        "system",
        false,
    );
    assert!(err.is_err());
    let err = storage.toggle_layout_entry(
        &preset.id,
        crate::prompt::LayoutEntryKind::Anchor,
        "chat_history",
        false,
    );
    assert!(err.is_err());

    let updated2 = storage.get_prompt_preset(&preset.id).unwrap().unwrap();
    let system_entry = updated2
        .layout
        .iter()
        .find(|e| e.entry_id == "system")
        .unwrap();
    assert!(system_entry.enabled);
    let chat_entry = updated2
        .layout
        .iter()
        .find(|e| e.entry_id == "chat_history")
        .unwrap();
    assert!(chat_entry.enabled);
}

#[test]
fn prompt_module_v2_crud_and_cascade_layout() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let preset = storage
        .create_prompt_preset("Module V2 Preset", "System", "Scenario", &[])
        .unwrap();

    // 添加 V2 module
    let module = storage
        .add_custom_prompt_to_preset_v2(
            &preset.id,
            "InChat Note",
            "Remember: be polite",
            crate::prompt::PromptModuleRole::Assistant,
            crate::prompt::PromptModulePlacement::InChat,
            2,
            vec!["polite".to_owned(), "friendly".to_owned()],
        )
        .unwrap();

    assert_eq!(module.role, crate::prompt::PromptModuleRole::Assistant);
    assert_eq!(
        module.placement,
        crate::prompt::PromptModulePlacement::InChat
    );
    assert_eq!(module.injection_depth, 2);
    assert_eq!(module.triggers, vec!["polite", "friendly"]);

    // 验证 layout 中已包含该 module
    let preset_after_add = storage.get_prompt_preset(&preset.id).unwrap().unwrap();
    assert_eq!(preset_after_add.layout.len(), 7);
    let layout_mod = preset_after_add
        .layout
        .iter()
        .find(|e| e.entry_id == module.id)
        .unwrap();
    assert_eq!(
        layout_mod.entry_kind,
        crate::prompt::LayoutEntryKind::Module
    );
    assert!(layout_mod.enabled);

    // 更新 V2 module
    storage
        .update_custom_prompt_in_preset_v2(
            &preset.id,
            &module.id,
            "InChat Note Updated",
            "Be very polite",
            false,
            crate::prompt::PromptModuleRole::User,
            crate::prompt::PromptModulePlacement::Relative,
            5,
            vec!["urgent".to_owned()],
        )
        .unwrap();

    let preset_after_update = storage.get_prompt_preset(&preset.id).unwrap().unwrap();
    let mod_updated = &preset_after_update.custom_modules[0];
    assert_eq!(mod_updated.name, "InChat Note Updated");
    assert_eq!(mod_updated.content, "Be very polite");
    assert!(!mod_updated.enabled);
    assert_eq!(mod_updated.role, crate::prompt::PromptModuleRole::User);
    assert_eq!(
        mod_updated.placement,
        crate::prompt::PromptModulePlacement::Relative
    );
    assert_eq!(mod_updated.injection_depth, 5);
    assert_eq!(mod_updated.triggers, vec!["urgent"]);

    // 删除 module 并验证级联和连续重编号
    storage
        .delete_custom_prompt_from_preset(&preset.id, &module.id)
        .unwrap();

    let preset_after_del = storage.get_prompt_preset(&preset.id).unwrap().unwrap();
    assert_eq!(preset_after_del.custom_modules.len(), 0);
    assert_eq!(preset_after_del.layout.len(), 6);
    assert!(
        !preset_after_del
            .layout
            .iter()
            .any(|e| e.entry_id == module.id)
    );
    for (i, entry) in preset_after_del.layout.iter().enumerate() {
        assert_eq!(entry.position, i as i64);
    }
}

#[test]
fn prompt_module_injection_depth_is_bounded() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let preset = storage
        .create_prompt_preset("Depth Bound Preset", "System", "Scenario", &[])
        .unwrap();

    let too_deep = storage.add_custom_prompt_to_preset_v2(
        &preset.id,
        "Too Deep",
        "content",
        crate::prompt::PromptModuleRole::System,
        crate::prompt::PromptModulePlacement::InChat,
        10000,
        vec![],
    );
    assert!(too_deep.is_err());

    let bounded = storage
        .add_custom_prompt_to_preset_v2(
            &preset.id,
            "Bounded",
            "content",
            crate::prompt::PromptModuleRole::System,
            crate::prompt::PromptModulePlacement::InChat,
            9999,
            vec![],
        )
        .unwrap();
    assert_eq!(bounded.injection_depth, 9999);

    let updated_too_deep = storage.update_custom_prompt_in_preset_v2(
        &preset.id,
        &bounded.id,
        "Bounded",
        "content",
        true,
        crate::prompt::PromptModuleRole::System,
        crate::prompt::PromptModulePlacement::InChat,
        10000,
        vec![],
    );
    assert!(updated_too_deep.is_err());
}

#[test]
fn album_schema_origin_column_exists_and_defaults_upload() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conn = storage.lock().unwrap();

    let mut stmt = conn.prepare("PRAGMA table_info(assets)").unwrap();
    let cols: std::collections::HashSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(
        cols.contains("origin"),
        "assets table should have origin column"
    );

    conn.execute(
        "INSERT INTO assets (id, mime_type, byte_size, width, height, sha256, relative_path, created_at_ms)
         VALUES ('test-asset', 'image/png', 100, 10, 10, 'sha', 'assets/test-asset.png', 1000)",
        [],
    )
    .unwrap();

    let origin: String = conn
        .query_row(
            "SELECT origin FROM assets WHERE id = 'test-asset'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(origin, "upload");
}

#[test]
fn album_index_backfill_rebuilds_from_existing_parts() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        // Create baseline tables without message_attachments
        conn.execute_batch(
            "CREATE TABLE assets (
                id TEXT PRIMARY KEY,
                mime_type TEXT NOT NULL,
                byte_size INTEGER NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                relative_path TEXT NOT NULL,
                original_file_name TEXT,
                created_at_ms INTEGER NOT NULL
            );
            CREATE TABLE conversations (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                is_pinned INTEGER NOT NULL DEFAULT 0,
                is_archived INTEGER NOT NULL DEFAULT 0,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                last_activity_at_ms INTEGER NOT NULL DEFAULT 0,
                character_id TEXT,
                persona_id TEXT,
                prompt_preset_id TEXT
            );
            CREATE TABLE messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                generation_id TEXT,
                role TEXT NOT NULL,
                status TEXT NOT NULL,
                position INTEGER NOT NULL,
                created_at_ms INTEGER NOT NULL,
                variant_group_id TEXT,
                variant_active INTEGER NOT NULL DEFAULT 1,
                UNIQUE(conversation_id, position)
            );
            CREATE TABLE message_parts (
                message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                part_index INTEGER NOT NULL,
                part_json TEXT NOT NULL,
                PRIMARY KEY(message_id, part_index)
            );
            CREATE TABLE characters (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                definition TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE personas (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE prompt_presets (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                system_prompt TEXT NOT NULL,
                scenario TEXT NOT NULL,
                example_dialogue_json TEXT NOT NULL,
                is_default INTEGER NOT NULL,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE prompt_preset_modules (
                id TEXT PRIMARY KEY,
                preset_id TEXT NOT NULL,
                name TEXT NOT NULL,
                content TEXT NOT NULL,
                enabled INTEGER NOT NULL,
                position INTEGER NOT NULL,
                role TEXT NOT NULL DEFAULT 'system',
                placement INTEGER NOT NULL DEFAULT 0,
                injection_depth INTEGER NOT NULL DEFAULT 4,
                triggers_json TEXT NOT NULL DEFAULT '[]'
            );
            CREATE TABLE mcp_config (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                enabled INTEGER NOT NULL,
                server_url TEXT NOT NULL,
                allow_insecure_http INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE generations (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL,
                user_message_id TEXT,
                assistant_message_id TEXT,
                kind TEXT NOT NULL DEFAULT 'normal',
                provider TEXT NOT NULL,
                status TEXT NOT NULL,
                error_kind TEXT,
                error_user_message TEXT,
                error_debug_context TEXT,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE provider_continuations (
                owner_message_id TEXT PRIMARY KEY,
                provider TEXT NOT NULL,
                model TEXT NOT NULL,
                schema_version INTEGER NOT NULL,
                payload TEXT NOT NULL
            );
            CREATE TABLE tool_runs (
                id TEXT PRIMARY KEY,
                generation_id TEXT NOT NULL,
                call_id TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                arguments_json TEXT NOT NULL,
                status TEXT NOT NULL,
                result_json TEXT,
                created_at_ms INTEGER NOT NULL,
                completed_at_ms INTEGER
            );
            INSERT INTO mcp_config(id, enabled, server_url, allow_insecure_http) VALUES (1, 0, '', 0);",
        ).unwrap();

        // Seed conversation and messages
        conn.execute(
            "INSERT INTO conversations(id, title, created_at_ms, updated_at_ms) VALUES ('c1', 'Conv 1', 1000, 1000)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO messages(id, conversation_id, role, status, position, created_at_ms)
             VALUES ('m1', 'c1', 'user', 'complete', 0, 1000)",
            [],
        )
        .unwrap();

        // Image part
        let image_json = serde_json::to_string(&MessagePart::Image {
            attachment_id: "img-asset-1".to_owned(),
            reference: "assets/img-asset-1.png".to_owned(),
            mime_type: "image/png".to_owned(),
            width: Some(100),
            height: Some(100),
        })
        .unwrap();
        // File part
        let file_json = serde_json::to_string(&MessagePart::File {
            attachment_id: "file-asset-1".to_owned(),
            reference: "assets/file-asset-1.pdf".to_owned(),
            name: "doc.pdf".to_owned(),
            mime_type: "application/pdf".to_owned(),
            size_bytes: 500,
        })
        .unwrap();
        // ToolResult part with a structured generated attachment
        let tool_result_json = serde_json::to_string(&MessagePart::ToolResult {
            call_id: "call-1".to_owned(),
            name: "calculator".to_owned(),
            result: ToolResult::Success {
                output: serde_json::json!({"result": 42}),
                attachments: vec![crate::tool::ToolAttachment {
                    attachment_id: "tool-asset-1".to_owned(),
                    mime_type: "image/png".to_owned(),
                    width: 100,
                    height: 100,
                    byte_size: 123,
                    sha256: "tool-sha".to_owned(),
                }],
            },
        })
        .unwrap();

        conn.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES ('m1', 0, ?1)",
            [&image_json],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES ('m1', 1, ?1)",
            [&file_json],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO message_parts(message_id, part_index, part_json) VALUES ('m1', 2, ?1)",
            [&tool_result_json],
        )
        .unwrap();
    }

    // Now open via Storage::open, which triggers migrate_schema
    let storage = Storage::open(directory.path()).unwrap();
    let conn = storage.lock().unwrap();

    let mut stmt = conn
        .prepare(
            "SELECT message_id, conversation_id, attachment_id, part_kind
         FROM message_attachments ORDER BY part_kind ASC, attachment_id ASC",
        )
        .unwrap();

    let rows: Vec<(String, String, String, String)> = stmt
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    drop(stmt);

    assert_eq!(
        rows.len(),
        3,
        "image, file, and tool-result attachments should be indexed"
    );
    assert_eq!(
        rows[0],
        (
            "m1".to_owned(),
            "c1".to_owned(),
            "file-asset-1".to_owned(),
            "file".to_owned()
        )
    );
    assert_eq!(
        rows[1],
        (
            "m1".to_owned(),
            "c1".to_owned(),
            "img-asset-1".to_owned(),
            "image".to_owned()
        )
    );
    assert_eq!(
        rows[2],
        (
            "m1".to_owned(),
            "c1".to_owned(),
            "tool-asset-1".to_owned(),
            "image".to_owned()
        )
    );

    // Idempotent re-run
    drop(conn);
    drop(storage);
    let reopened = Storage::open(directory.path()).unwrap();
    let conn = reopened.lock().unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM message_attachments", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 3);
}

#[test]
fn album_hidden_assets_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conn = storage.lock().unwrap();

    conn.execute(
        "INSERT INTO album_hidden_assets(asset_id, hidden_at_ms) VALUES ('hidden-1', 12345)",
        [],
    )
    .unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM album_hidden_assets WHERE asset_id = 'hidden-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);

    conn.execute(
        "DELETE FROM album_hidden_assets WHERE asset_id = 'hidden-1'",
        [],
    )
    .unwrap();
    let count_after: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM album_hidden_assets WHERE asset_id = 'hidden-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count_after, 0);
}

const SAMPLE_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn generated_tool_result_part(asset: &crate::asset::Asset) -> MessagePart {
    MessagePart::ToolResult {
        call_id: "draw-1".to_owned(),
        name: "draw".to_owned(),
        result: ToolResult::Success {
            output: json!({"ok": true}),
            attachments: vec![crate::tool::ToolAttachment {
                attachment_id: asset.id.clone(),
                mime_type: asset.mime_type.clone(),
                width: asset.width,
                height: asset.height,
                byte_size: asset.byte_size,
                sha256: asset.sha256.clone(),
            }],
        },
    }
}

#[test]
fn discarded_generation_parts_remove_unpersisted_tool_assets() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Tool assets").unwrap();
    let started = storage
        .start_generation(&conversation.id, "hello", &[], "mock")
        .unwrap();
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[MessagePart::Text {
                text: "reply".to_owned(),
            }],
            None,
        )
        .unwrap();

    let impersonate_asset = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    let impersonate_path = directory.path().join(&impersonate_asset.relative_path);
    let impersonate = storage
        .prepare_impersonate_stage_a(&conversation.id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &impersonate.generation_id,
            "",
            GenerationStatus::Completed,
            &[generated_tool_result_part(&impersonate_asset)],
            None,
        )
        .unwrap();
    assert!(!impersonate_path.exists());

    let failed_continue_asset = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    let failed_continue_path = directory.path().join(&failed_continue_asset.relative_path);
    let failed_continue = storage
        .prepare_continue_assistant_stage_a(&conversation.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &failed_continue.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Failed,
            &[generated_tool_result_part(&failed_continue_asset)],
            None,
        )
        .unwrap();
    assert!(!failed_continue_path.exists());

    let completed_continue_asset = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    let completed_continue_path = directory
        .path()
        .join(&completed_continue_asset.relative_path);
    let completed_continue = storage
        .prepare_continue_assistant_stage_a(&conversation.id, &started.assistant_message_id, "mock")
        .unwrap();
    storage
        .finish_generation(
            &completed_continue.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[generated_tool_result_part(&completed_continue_asset)],
            None,
        )
        .unwrap();
    assert!(completed_continue_path.exists());
    assert!(
        storage
            .get_asset(&completed_continue_asset.id)
            .unwrap()
            .is_some()
    );
}

#[test]
fn terminal_persistence_failure_removes_unpersisted_tool_assets() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Failed persistence").unwrap();
    let started = storage
        .start_generation(&conversation.id, "hello", &[], "mock")
        .unwrap();
    let asset = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    let asset_path = directory.path().join(&asset.relative_path);

    storage.fail_next_terminal_write();
    assert!(
        storage
            .finish_generation(
                &started.generation_id,
                &started.assistant_message_id,
                GenerationStatus::Completed,
                &[generated_tool_result_part(&asset)],
                None,
            )
            .is_err()
    );
    assert!(!asset_path.exists());
    assert!(storage.get_asset(&asset.id).unwrap().is_none());
}

#[test]
fn startup_removes_files_without_canonical_asset_rows() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let canonical = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("canonical.png".to_owned()))
        .unwrap();
    let canonical_path = directory.path().join(&canonical.relative_path);
    let orphan = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    let orphan_path = directory.path().join(&orphan.relative_path);
    let interrupted_temp = storage.asset_store.assets_dir().join(".tmp_interrupted");
    fs::write(&interrupted_temp, SAMPLE_PNG).unwrap();
    drop(storage);

    let reopened = Storage::open(directory.path()).unwrap();
    assert!(canonical_path.exists());
    assert!(reopened.get_asset(&canonical.id).unwrap().is_some());
    assert!(!orphan_path.exists());
    assert!(!interrupted_temp.exists());
}

#[test]
fn failed_asset_row_insert_removes_materialized_file() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    {
        let conn = storage.lock().unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_asset_insert
             BEFORE INSERT ON assets
             BEGIN
               SELECT RAISE(ABORT, 'asset write failed');
             END;",
        )
        .unwrap();
    }

    assert!(
        storage
            .import_asset_from_bytes(SAMPLE_PNG, Some("failed.png".to_owned()))
            .is_err()
    );
    assert!(
        fs::read_dir(storage.asset_store().assets_dir())
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn mutation_index_writes_attachment_rows_in_same_transaction() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("test.png".to_owned()))
        .unwrap();
    let conv = storage.create_conversation("Index Test").unwrap();
    let _started = storage
        .start_generation(
            &conv.id,
            "Look at this",
            std::slice::from_ref(&asset),
            "mock",
        )
        .unwrap();
    let conn = storage.lock().unwrap();
    let row: (String, String) = conn
        .query_row(
            "SELECT attachment_id, part_kind FROM message_attachments WHERE conversation_id = ?1",
            [&conv.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(row.0, asset.id);
    assert_eq!(row.1, "image");
}

#[test]
fn generation_finalize_writes_attachment_rows() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conv = storage.create_conversation("Finalize Test").unwrap();
    let started = storage
        .start_generation(&conv.id, "Generate an image", &[], "mock")
        .unwrap();
    let assistant_image = MessagePart::Image {
        attachment_id: "ast-img-1".to_owned(),
        reference: "assets/ast-img-1.png".to_owned(),
        mime_type: "image/png".to_owned(),
        width: Some(200),
        height: Some(200),
    };
    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[assistant_image],
            None,
        )
        .unwrap();
    let conn = storage.lock().unwrap();
    let row: (String, String) = conn
        .query_row(
            "SELECT attachment_id, part_kind FROM message_attachments WHERE message_id = ?1",
            [&started.assistant_message_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(row.0, "ast-img-1");
    assert_eq!(row.1, "image");
}

#[test]
fn message_parts_rewrite_reindexes() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let asset_a = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("a.png".to_owned()))
        .unwrap();
    let asset_b = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("b.png".to_owned()))
        .unwrap();
    let conv = storage.create_conversation("Rewrite Test").unwrap();
    let started = storage
        .start_generation(&conv.id, "Init", std::slice::from_ref(&asset_a), "mock")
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

    // Verify initial index has asset_a
    {
        let conn = storage.lock().unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM message_attachments WHERE attachment_id = ?1",
                [&asset_a.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
    }

    // Edit user message to have asset_b instead of asset_a
    let user_msg_id = started.user_message_id.as_deref().unwrap();
    storage
        .edit_user_message_stage_a(crate::storage::EditUserMessageParams {
            conversation_id: &conv.id,
            user_message_id: user_msg_id,
            new_text: "Updated",
            retained_asset_ids: &[],
            new_assets: std::slice::from_ref(&asset_b),
            regenerate: false,
            provider: "mock",
        })
        .unwrap();

    let conn = storage.lock().unwrap();
    let count_a: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message_attachments WHERE attachment_id = ?1",
            [&asset_a.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        count_a, 0,
        "asset_a should be deleted from attachments index"
    );
    let count_b: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message_attachments WHERE attachment_id = ?1",
            [&asset_b.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count_b, 1, "asset_b should be in attachments index");
}

#[test]
fn prune_unreferenced_uses_index_table() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("prune.png".to_owned()))
        .unwrap();
    let conv = storage.create_conversation("Prune Test").unwrap();
    // Message text contains asset.id as a substring, but no image/file part!
    let text_containing_id = format!("This text mentions {}", asset.id);
    let started = storage
        .start_generation(&conv.id, &text_containing_id, &[], "mock")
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

    // Call prune_unreferenced_assets
    let mut conn = storage.lock().unwrap();
    let tx = conn.transaction().unwrap();
    let unreferenced =
        crate::storage::asset::prune_unreferenced_assets(&tx, std::slice::from_ref(&asset.id))
            .unwrap();
    tx.commit().unwrap();

    assert_eq!(
        unreferenced.len(),
        1,
        "asset should be recognized as unreferenced even if part_json text matches its id"
    );
    assert_eq!(unreferenced[0], asset.relative_path);
}

#[test]
fn conversation_delete_cascades_index_rows() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("cascade.png".to_owned()))
        .unwrap();
    let conv = storage.create_conversation("Cascade Test").unwrap();
    let started = storage
        .start_generation(&conv.id, "Hello", std::slice::from_ref(&asset), "mock")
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

    {
        let conn = storage.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM message_attachments WHERE conversation_id = ?1",
                [&conv.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    storage.delete_conversation(&conv.id).unwrap();

    let conn = storage.lock().unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message_attachments WHERE conversation_id = ?1",
            [&conv.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        count, 0,
        "deleting conversation must cascade delete message_attachments"
    );
}

#[test]
fn album_buckets_group_by_character_and_order_by_latest_photo() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let char_a = storage.create_character("Alice", "system a").unwrap();
    let char_b = storage.create_character("Bob", "system b").unwrap();

    let asset_a = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("a.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset_a).unwrap();
    let asset_b = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("b.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset_b).unwrap();
    let asset_unbound = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("u.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset_unbound).unwrap();

    // Conversation A bound to Alice
    let conv_a = storage.create_conversation("Chat A").unwrap();
    storage
        .update_conversation_profile(&conv_a.id, Some(&char_a.id), None, &conv_a.prompt_preset_id)
        .unwrap();

    // Conversation B bound to Bob
    let conv_b = storage.create_conversation("Chat B").unwrap();
    storage
        .update_conversation_profile(&conv_b.id, Some(&char_b.id), None, &conv_b.prompt_preset_id)
        .unwrap();

    // Conversation Unbound
    let conv_u = storage.create_conversation("Chat Unbound").unwrap();

    // Send with timestamps: A @ 1000, B @ 2000, U @ 3000
    let s_a = storage
        .start_generation(
            &conv_a.id,
            "photo a",
            std::slice::from_ref(&asset_a),
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &s_a.generation_id,
            &s_a.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    let s_b = storage
        .start_generation(
            &conv_b.id,
            "photo b",
            std::slice::from_ref(&asset_b),
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &s_b.generation_id,
            &s_b.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    let s_u = storage
        .start_generation(
            &conv_u.id,
            "photo u",
            std::slice::from_ref(&asset_unbound),
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &s_u.generation_id,
            &s_u.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // Manually skew message created_at_ms to verify strict ordering
    {
        let conn = storage.lock().unwrap();
        conn.execute(
            "UPDATE messages SET created_at_ms = 1000 WHERE id = ?1",
            [&s_a.user_message_id.as_ref().unwrap()],
        )
        .unwrap();
        conn.execute(
            "UPDATE messages SET created_at_ms = 2000 WHERE id = ?1",
            [&s_b.user_message_id.as_ref().unwrap()],
        )
        .unwrap();
        conn.execute(
            "UPDATE messages SET created_at_ms = 3000 WHERE id = ?1",
            [&s_u.user_message_id.as_ref().unwrap()],
        )
        .unwrap();
    }

    let buckets = storage.album_buckets().unwrap();
    assert_eq!(buckets.len(), 3);

    // Latest first: Unbound (3000) -> Bob (2000) -> Alice (1000)
    assert_eq!(buckets[0].character_id, None);
    assert!(buckets[0].character_name.is_empty());
    assert_eq!(buckets[0].photo_count, 1);
    assert_eq!(buckets[0].cover_asset_id, asset_unbound.id);
    assert_eq!(buckets[0].latest_photo_at_ms, 3000);

    assert_eq!(buckets[1].character_id, Some(char_b.id));
    assert_eq!(buckets[1].character_name, "Bob");
    assert_eq!(buckets[1].photo_count, 1);
    assert_eq!(buckets[1].cover_asset_id, asset_b.id);
    assert_eq!(buckets[1].latest_photo_at_ms, 2000);

    assert_eq!(buckets[2].character_id, Some(char_a.id));
    assert_eq!(buckets[2].character_name, "Alice");
    assert_eq!(buckets[2].photo_count, 1);
    assert_eq!(buckets[2].cover_asset_id, asset_a.id);
    assert_eq!(buckets[2].latest_photo_at_ms, 1000);
}

#[test]
fn album_photos_deduplicate_identical_asset_in_same_character() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let character = storage.create_character("Alice", "system").unwrap();
    let asset = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("shared.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset).unwrap();

    let conv = storage.create_conversation("Chat").unwrap();
    storage
        .update_conversation_profile(&conv.id, Some(&character.id), None, &conv.prompt_preset_id)
        .unwrap();

    // Message 1 with asset
    let s1 = storage
        .start_generation(&conv.id, "msg 1", std::slice::from_ref(&asset), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // Message 2 with same asset
    let s2 = storage
        .start_generation(&conv.id, "msg 2", std::slice::from_ref(&asset), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    let msg1_id = s1.user_message_id.unwrap();
    let msg2_id = s2.user_message_id.unwrap();

    {
        let conn = storage.lock().unwrap();
        conn.execute(
            "UPDATE messages SET created_at_ms = 1000 WHERE id = ?1",
            [&msg1_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE messages SET created_at_ms = 2000 WHERE id = ?1",
            [&msg2_id],
        )
        .unwrap();
    }

    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(
        photos.len(),
        1,
        "identical asset in character must deduplicate to 1 photo"
    );
    assert_eq!(photos[0].asset_id, asset.id);
    assert_eq!(
        photos[0].taken_at_ms, 1000,
        "taken_at_ms must be the earliest occurrence"
    );
    assert_eq!(
        photos[0].message_id, msg1_id,
        "message_id must point to the earliest message"
    );
    assert_eq!(photos[0].conversation_id, conv.id);
}

#[test]
fn album_hiding_filters_out_assets_across_buckets_and_photos() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let character = storage.create_character("Alice", "system").unwrap();
    let asset1 = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("1.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset1).unwrap();
    let asset2 = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("2.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset2).unwrap();

    let conv = storage.create_conversation("Chat").unwrap();
    storage
        .update_conversation_profile(&conv.id, Some(&character.id), None, &conv.prompt_preset_id)
        .unwrap();

    let s1 = storage
        .start_generation(&conv.id, "1", std::slice::from_ref(&asset1), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    let s2 = storage
        .start_generation(&conv.id, "2", std::slice::from_ref(&asset2), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // Initial state: 2 photos
    let buckets = storage.album_buckets().unwrap();
    assert_eq!(buckets[0].photo_count, 2);
    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(photos.len(), 2);

    // Hide asset1
    storage.set_album_asset_hidden(&asset1.id, true).unwrap();

    let buckets = storage.album_buckets().unwrap();
    assert_eq!(buckets[0].photo_count, 1);
    assert_eq!(buckets[0].cover_asset_id, asset2.id);

    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(photos.len(), 1);
    assert_eq!(photos[0].asset_id, asset2.id);

    // Unhide asset1
    storage.set_album_asset_hidden(&asset1.id, false).unwrap();

    let buckets = storage.album_buckets().unwrap();
    assert_eq!(buckets[0].photo_count, 2);
    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(photos.len(), 2);
}

#[test]
fn album_favorite_assets_and_queries() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let char_alice = storage.create_character("Alice", "system").unwrap();
    let char_bob = storage.create_character("Bob", "system").unwrap();
    let asset1 = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("alice.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset1).unwrap();
    let asset2 = storage
        .asset_store
        .import_bytes(
            SAMPLE_PNG,
            Some("bob.png".to_owned()),
            crate::asset::AssetOrigin::Generated,
        )
        .unwrap();
    storage.persist_asset(&asset2).unwrap();

    let conv_a = storage.create_conversation("Chat A").unwrap();
    storage
        .update_conversation_profile(
            &conv_a.id,
            Some(&char_alice.id),
            None,
            &conv_a.prompt_preset_id,
        )
        .unwrap();
    let s1 = storage
        .start_generation(&conv_a.id, "1", std::slice::from_ref(&asset1), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s1.generation_id,
            &s1.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    let conv_b = storage.create_conversation("Chat B").unwrap();
    storage
        .update_conversation_profile(
            &conv_b.id,
            Some(&char_bob.id),
            None,
            &conv_b.prompt_preset_id,
        )
        .unwrap();
    let s2 = storage
        .start_generation(&conv_b.id, "2", std::slice::from_ref(&asset2), "mock")
        .unwrap();
    storage
        .finish_generation(
            &s2.generation_id,
            &s2.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // Initially: no favorites
    assert!(storage.album_favorite_bucket().unwrap().is_none());
    let fav_photos = storage.album_favorite_photos().unwrap();
    assert!(fav_photos.is_empty());

    // Favorite asset1 (Alice)
    storage.set_album_asset_favorite(&asset1.id, true).unwrap();

    let fav_bucket = storage.album_favorite_bucket().unwrap().unwrap();
    assert_eq!(fav_bucket.photo_count, 1);
    assert_eq!(fav_bucket.cover_asset_id, asset1.id);
    assert!(fav_bucket.character_name.is_empty());

    let fav_photos = storage.album_favorite_photos().unwrap();
    assert_eq!(fav_photos.len(), 1);
    assert_eq!(fav_photos[0].asset_id, asset1.id);
    assert!(fav_photos[0].is_favorite);

    // Regular character query should report is_favorite = true
    let alice_photos = storage.album_photos(Some(&char_alice.id)).unwrap();
    assert_eq!(alice_photos.len(), 1);
    assert!(alice_photos[0].is_favorite);

    let bob_photos = storage.album_photos(Some(&char_bob.id)).unwrap();
    assert_eq!(bob_photos.len(), 1);
    assert!(!bob_photos[0].is_favorite);

    // Favorite asset2 (Bob)
    std::thread::sleep(std::time::Duration::from_millis(10));
    storage.set_album_asset_favorite(&asset2.id, true).unwrap();

    let fav_bucket = storage.album_favorite_bucket().unwrap().unwrap();
    assert_eq!(fav_bucket.photo_count, 2);
    // asset2 was favorited later, so it is the cover
    assert_eq!(fav_bucket.cover_asset_id, asset2.id);

    let fav_photos = storage.album_favorite_photos().unwrap();
    assert_eq!(fav_photos.len(), 2);
    assert_eq!(fav_photos[0].asset_id, asset2.id);
    assert_eq!(fav_photos[1].asset_id, asset1.id);

    // Hiding asset2 should remove it from favorites view
    storage.set_album_asset_hidden(&asset2.id, true).unwrap();
    let fav_bucket = storage.album_favorite_bucket().unwrap().unwrap();
    assert_eq!(fav_bucket.photo_count, 1);
    assert_eq!(fav_bucket.cover_asset_id, asset1.id);

    // Unfavorite asset1
    storage.set_album_asset_favorite(&asset1.id, false).unwrap();
    assert!(storage.album_favorite_bucket().unwrap().is_none());
}

#[test]
fn album_backfill_scanner_materializes_legacy_tool_call_images() {
    use base64::Engine;
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let character = storage.create_character("Alice", "system").unwrap();
    let conv = storage.create_conversation("Tool Chat").unwrap();
    storage
        .update_conversation_profile(&conv.id, Some(&character.id), None, &conv.prompt_preset_id)
        .unwrap();

    // Create a message containing a legacy ToolResult with base64 image in output
    let started = storage
        .start_generation(&conv.id, "draw me something", &[], "mock")
        .unwrap();

    let b64 = base64::engine::general_purpose::STANDARD.encode(SAMPLE_PNG);
    let legacy_part = MessagePart::ToolResult {
        call_id: "draw_call_1".to_owned(),
        name: "mcp_draw".to_owned(),
        result: ToolResult::Success {
            output: json!({
                "content": [
                    {
                        "type": "image",
                        "data": b64,
                        "mimeType": "image/png"
                    }
                ]
            }),
            attachments: Vec::new(),
        },
    };

    storage
        .finish_generation(
            &started.generation_id,
            &started.assistant_message_id,
            GenerationStatus::Completed,
            &[
                MessagePart::ToolCall {
                    call: ToolCall {
                        id: "draw_call_1".into(),
                        name: "mcp_draw".into(),
                        arguments: json!({"prompt":"旧日海滩。夕阳"}),
                    },
                },
                legacy_part,
            ],
            None,
        )
        .unwrap();

    // Before backfill: 0 photos in album
    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(photos.len(), 0);

    // Run scanner
    let report = storage.scan_unmaterialized_tool_images().unwrap();
    assert_eq!(report.materialized_images, 1);

    // After backfill: 1 photo in album
    let photos = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(photos.len(), 1);
    assert_eq!(photos[0].display_title, "旧日海滩");
    assert_eq!(photos[0].prompt.as_deref(), Some("旧日海滩。夕阳"));

    // Idempotent: running again does nothing
    let report_again = storage.scan_unmaterialized_tool_images().unwrap();
    assert_eq!(report_again.materialized_images, 0);
}

#[test]
fn album_origin_filtering_separates_generated_and_uploaded_photos() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let character = storage.create_character("Alice", "system").unwrap();
    let conv = storage.create_conversation("Chat").unwrap();
    storage
        .update_conversation_profile(&conv.id, Some(&character.id), None, &conv.prompt_preset_id)
        .unwrap();

    // 1. User upload asset
    let upload_asset = storage
        .import_asset_from_bytes(SAMPLE_PNG, Some("upload.png".to_owned()))
        .unwrap();
    let session_upload = storage
        .start_generation(
            &conv.id,
            "upload",
            std::slice::from_ref(&upload_asset),
            "mock",
        )
        .unwrap();
    storage
        .finish_generation(
            &session_upload.generation_id,
            &session_upload.assistant_message_id,
            GenerationStatus::Completed,
            &[],
            None,
        )
        .unwrap();

    // 2. Generated asset via tool result
    let gen_asset = storage
        .asset_store
        .import_bytes(SAMPLE_PNG, None, crate::asset::AssetOrigin::Generated)
        .unwrap();
    storage.persist_asset(&gen_asset).unwrap();

    let session_gen = storage
        .start_generation(&conv.id, "gen", &[], "mock")
        .unwrap();
    let gen_part = MessagePart::ToolResult {
        call_id: "draw_1".to_owned(),
        name: "draw".to_owned(),
        result: ToolResult::Success {
            output: serde_json::json!({ "content": [] }),
            attachments: vec![crate::tool::ToolAttachment {
                attachment_id: gen_asset.id.clone(),
                mime_type: gen_asset.mime_type.clone(),
                width: gen_asset.width,
                height: gen_asset.height,
                byte_size: gen_asset.byte_size,
                sha256: gen_asset.sha256.clone(),
            }],
        },
    };
    storage
        .finish_generation(
            &session_gen.generation_id,
            &session_gen.assistant_message_id,
            GenerationStatus::Completed,
            &[gen_part],
            None,
        )
        .unwrap();

    // Album queries only expose generated assets.
    let gen_only = storage.album_photos(Some(&character.id)).unwrap();
    assert_eq!(gen_only.len(), 1);
    assert_eq!(gen_only[0].asset_id, gen_asset.id);
    assert_eq!(gen_only[0].prompt, None);

    let buckets_gen_only = storage.album_buckets().unwrap();
    assert_eq!(buckets_gen_only.len(), 1);
    assert_eq!(buckets_gen_only[0].photo_count, 1);

    storage
        .set_album_asset_favorite(&upload_asset.id, true)
        .unwrap();
    storage
        .set_album_asset_favorite(&gen_asset.id, true)
        .unwrap();
    assert_eq!(
        storage
            .album_favorite_bucket()
            .unwrap()
            .unwrap()
            .photo_count,
        1
    );
    assert_eq!(
        storage.album_favorite_photos().unwrap()[0].asset_id,
        gen_asset.id
    );
}

#[test]
fn provider_profile_crud_and_position_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let initial = storage.list_provider_profiles().unwrap();
    assert!(initial.is_empty());

    let pos0 = storage.next_provider_profile_position().unwrap();
    assert_eq!(pos0, 0);

    let profile1 = super::provider_profiles::ProviderProfileRow {
        id: "p1".to_owned(),
        display_name: "Profile 1".to_owned(),
        kind: "openai_compatible".to_owned(),
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-4o".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: Some(128000),
        response_reserve_tokens: Some(4096),
        position: pos0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
        reasoning_effort: Some("high".to_owned()),
        use_responses_api: true,
    };
    storage.insert_provider_profile(&profile1).unwrap();

    let fetched = storage.get_provider_profile("p1").unwrap().unwrap();
    assert_eq!(fetched, profile1);
    assert_eq!(fetched.reasoning_effort.as_deref(), Some("high"));
    assert!(fetched.use_responses_api);

    let pos1 = storage.next_provider_profile_position().unwrap();
    assert_eq!(pos1, 1);

    let mut updated = profile1.clone();
    updated.display_name = "Profile 1 Updated".to_owned();
    updated.model = "gpt-4o-mini".to_owned();
    updated.allow_insecure_http = true;
    updated.context_window_tokens = None;
    updated.response_reserve_tokens = None;
    updated.reasoning_effort = None;
    updated.use_responses_api = false;
    storage.update_provider_profile(&updated).unwrap();

    let fetched_updated = storage.get_provider_profile("p1").unwrap().unwrap();
    assert_eq!(fetched_updated.display_name, "Profile 1 Updated");
    assert_eq!(fetched_updated.model, "gpt-4o-mini");
    assert!(fetched_updated.allow_insecure_http);
    assert_eq!(fetched_updated.context_window_tokens, None);
    assert_eq!(fetched_updated.response_reserve_tokens, None);
    assert_eq!(fetched_updated.reasoning_effort, None);
    assert!(!fetched_updated.use_responses_api);

    // Active pointer operations
    assert_eq!(storage.get_active_provider_profile_id().unwrap(), None);
    storage.set_active_provider_profile_id("p1").unwrap();
    assert_eq!(
        storage.get_active_provider_profile_id().unwrap(),
        Some("p1".to_owned())
    );
    storage.clear_active_provider_profile_id().unwrap();
    assert_eq!(storage.get_active_provider_profile_id().unwrap(), None);

    // Delete non-existent silently succeeds
    storage.delete_provider_profile("non-existent").unwrap();

    // Delete existing
    storage.delete_provider_profile("p1").unwrap();
    assert!(storage.get_provider_profile("p1").unwrap().is_none());
    assert!(storage.list_provider_profiles().unwrap().is_empty());
}

#[test]
fn provider_profile_check_constraint_rejects_mock() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let mock_profile = super::provider_profiles::ProviderProfileRow {
        id: "p-mock".to_owned(),
        display_name: "Mock Profile".to_owned(),
        kind: "mock".to_owned(),
        base_url: "".to_owned(),
        model: "mock".to_owned(),
        allow_insecure_http: false,
        context_window_tokens: None,
        response_reserve_tokens: None,
        position: 0,
        created_at_ms: 1000,
        updated_at_ms: 1000,
        reasoning_effort: None,
        use_responses_api: false,
    };
    let result = storage.insert_provider_profile(&mock_profile);
    assert!(result.is_err());
}

#[test]
fn provider_profile_migration_idempotent_and_defaults() {
    let directory = tempfile::tempdir().unwrap();
    let db_path = directory.path().join("kevera.sqlite3");

    // Create legacy table without reasoning_effort and use_responses_api
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE provider_profiles (
               id TEXT PRIMARY KEY,
               display_name TEXT NOT NULL,
               kind TEXT NOT NULL CHECK(kind IN ('openai_compatible','gemini')),
               base_url TEXT NOT NULL DEFAULT '',
               model TEXT NOT NULL DEFAULT '',
               allow_insecure_http INTEGER NOT NULL DEFAULT 0,
               context_window_tokens INTEGER,
               response_reserve_tokens INTEGER,
               position INTEGER NOT NULL DEFAULT 0,
               created_at_ms INTEGER NOT NULL,
               updated_at_ms INTEGER NOT NULL
             );
             INSERT INTO provider_profiles (
               id, display_name, kind, base_url, model, allow_insecure_http,
               position, created_at_ms, updated_at_ms
             ) VALUES ('legacy-1', 'Legacy OpenAI', 'openai_compatible', 'https://api.openai.com/v1', 'gpt-4o', 0, 0, 100, 100);",
        ).unwrap();
    }

    // Opening Storage runs migrate_schema
    let storage = Storage::open(directory.path()).unwrap();
    let legacy = storage.get_provider_profile("legacy-1").unwrap().unwrap();
    assert_eq!(legacy.reasoning_effort, None);
    assert!(!legacy.use_responses_api);

    // Opening again runs migrate_schema a second time idempotently
    drop(storage);
    let storage2 = Storage::open(directory.path()).unwrap();
    let legacy2 = storage2.get_provider_profile("legacy-1").unwrap().unwrap();
    assert_eq!(legacy2.reasoning_effort, None);
    assert!(!legacy2.use_responses_api);
}

#[test]
fn mcp_servers_crud_and_position_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    let initial = storage.list_mcp_servers().unwrap();
    assert!(initial.is_empty());

    let pos0 = storage.next_mcp_server_position().unwrap();
    assert_eq!(pos0, 0);

    let server1 = super::mcp_servers::McpServerRow {
        id: "m1".to_owned(),
        display_name: "My Server".to_owned(),
        server_url: "https://mcp.example.com/sse".to_owned(),
        allow_insecure_http: false,
        enabled: true,
        position: pos0,
        created_at_ms: 2000,
        updated_at_ms: 2000,
    };
    storage.insert_mcp_server(&server1).unwrap();

    let fetched = storage.get_mcp_server("m1").unwrap().unwrap();
    assert_eq!(fetched, server1);

    let pos1 = storage.next_mcp_server_position().unwrap();
    assert_eq!(pos1, 1);

    let mut updated = server1.clone();
    updated.display_name = "Renamed Server".to_owned();
    updated.enabled = false;
    storage.update_mcp_server(&updated).unwrap();

    let fetched_updated = storage.get_mcp_server("m1").unwrap().unwrap();
    assert_eq!(fetched_updated.display_name, "Renamed Server");
    assert!(!fetched_updated.enabled);

    // Delete
    storage.delete_mcp_server("non-existent").unwrap();
    storage.delete_mcp_server("m1").unwrap();
    assert!(storage.get_mcp_server("m1").unwrap().is_none());
    assert!(storage.list_mcp_servers().unwrap().is_empty());
}

#[test]
fn mcp_config_migration_scenarios() {
    // Case 1: enabled = 1 with non-empty URL -> migrated to mcp_servers and mcp_config dropped
    {
        let directory = tempfile::tempdir().unwrap();
        let db_path = directory.path().join("kevera.sqlite3");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "CREATE TABLE mcp_config (
                    id INTEGER PRIMARY KEY CHECK(id = 1),
                    enabled INTEGER NOT NULL,
                    server_url TEXT NOT NULL,
                    allow_insecure_http INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO mcp_config(id, enabled, server_url, allow_insecure_http)
                 VALUES (1, 1, 'https://test.mcp/sse', 1)",
                [],
            )
            .unwrap();
        }

        let storage = Storage::open(directory.path()).unwrap();
        let servers = storage.list_mcp_servers().unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].display_name, "Migrated server");
        assert_eq!(servers[0].server_url, "https://test.mcp/sse");
        assert!(servers[0].allow_insecure_http);
        assert!(servers[0].enabled);

        // Verify mcp_config table is dropped
        let conn = storage.lock().unwrap();
        let mcp_config_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='mcp_config')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!mcp_config_exists);
    }

    // Case 2: enabled = 0 -> only dropped, not migrated
    {
        let directory = tempfile::tempdir().unwrap();
        let db_path = directory.path().join("kevera.sqlite3");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "CREATE TABLE mcp_config (
                    id INTEGER PRIMARY KEY CHECK(id = 1),
                    enabled INTEGER NOT NULL,
                    server_url TEXT NOT NULL,
                    allow_insecure_http INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO mcp_config(id, enabled, server_url, allow_insecure_http)
                 VALUES (1, 0, 'https://disabled.mcp', 0)",
                [],
            )
            .unwrap();
        }

        let storage = Storage::open(directory.path()).unwrap();
        let servers = storage.list_mcp_servers().unwrap();
        assert!(servers.is_empty());

        let conn = storage.lock().unwrap();
        let mcp_config_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='mcp_config')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!mcp_config_exists);
    }

    // Case 3: no mcp_config table -> runs idempotently without error
    {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let servers = storage.list_mcp_servers().unwrap();
        assert!(servers.is_empty());
    }
}

#[test]
fn corrupt_prompt_triggers_fail_both_preset_and_generation_reads() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("Conversation").unwrap();
    let preset = storage
        .list_prompt_presets()
        .unwrap()
        .into_iter()
        .find(|preset| preset.is_default)
        .unwrap();
    let module = storage
        .add_custom_prompt_to_preset(&preset.id, "Conditional", "Context")
        .unwrap();
    storage
        .lock()
        .unwrap()
        .execute(
            "UPDATE prompt_preset_modules SET triggers_json = 'broken' WHERE id = ?1",
            [&module.id],
        )
        .unwrap();
    let preset_error = storage.get_prompt_preset(&preset.id).unwrap_err();
    let generation_error = storage
        .resolve_prompt_configuration(&conversation.id)
        .unwrap_err();
    assert_eq!(preset_error.kind, crate::error::CoreErrorKind::Storage);
    assert_eq!(generation_error.kind, crate::error::CoreErrorKind::Storage);
    assert!(
        generation_error
            .debug_context
            .contains("invalid prompt module triggers")
    );
}

#[test]
fn chinese_substrings_use_only_searchable_text_and_respect_limit() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("测试聊天").unwrap();
    storage
        .start_generation(
            &conversation.id,
            "今天天气很好，我们去公园散步吧。百分号%下划线_",
            &[],
            "mock",
        )
        .unwrap();
    for query in ["天气", "公园", "%", "_"] {
        let results = storage.search(query, Some(1)).unwrap();
        assert_eq!(results.len(), 1, "query: {query}");
        assert_eq!(results[0].source, SearchResultSource::UserMessage);
    }
    assert!(storage.search("不存在", None).unwrap().is_empty());
}

#[test]
fn attachment_backfill_runs_once_and_survives_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();
    let conversation = storage.create_conversation("old database").unwrap();
    let started = storage
        .start_generation(&conversation.id, "hello", &[], "mock")
        .unwrap();
    {
        let conn = storage.lock().unwrap();
        conn.execute(
            "UPDATE message_parts SET part_json=?1 WHERE message_id=?2",
            params![
                serde_json::to_string(&MessagePart::Image {
                    attachment_id: "old-image".into(),
                    reference: "asset://old-image".into(),
                    mime_type: "image/png".into(),
                    width: None,
                    height: None
                })
                .unwrap(),
                started.user_message_id
            ],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 0).unwrap();
    }
    drop(storage);
    let storage = Storage::open(directory.path()).unwrap();
    {
        let conn = storage.lock().unwrap();
        assert_eq!(
            conn.query_row("SELECT attachment_id FROM message_attachments", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "old-image"
        );
        conn.execute_batch("DELETE FROM message_attachments;")
            .unwrap();
    }
    drop(storage);
    let storage = Storage::open(directory.path()).unwrap();
    let conn = storage.lock().unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM message_attachments", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
