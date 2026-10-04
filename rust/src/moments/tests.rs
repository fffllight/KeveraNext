use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use rusqlite::{Connection, params};

use super::{
    domain::{MomentAuthorView, MomentPost, MomentReaction},
    settings::{BanterLevel, ImageToolPreset, MomentSettings},
    storage::{
        bump_revision, get_character_recent_posts, get_feed, get_post, get_reaction, insert_post,
        insert_post_with_assets, insert_reaction, load_settings, save_settings, subscribe_watch,
        toggle_user_like, update_reaction_body,
    },
};
use crate::{
    asset::{Asset, AssetOrigin},
    error::{CoreError, CoreErrorKind},
    generation::{ActiveProvider, CoreInner, ProviderKind, ProviderSummary},
    provider::{
        CanonicalGenerationRequest, Provider, ProviderEvent, ProviderFinishReason, ProviderFuture,
        ProviderStream,
    },
    storage::{Storage, schema::init_database},
};

fn create_test_conn() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    init_database(&mut conn).unwrap();
    conn
}

#[test]
fn schema_migration_is_idempotent() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_database(&mut conn).expect("first migration succeeds");
    init_database(&mut conn).expect("second migration is idempotent");

    let tables = [
        "moments",
        "moment_reactions",
        "moment_jobs",
        "moment_job_steps",
        "moment_attachments",
        "business_settings",
    ];
    for table in tables {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        assert!(exists, "table {table} should exist");
    }
}

#[test]
fn image_tool_preset_validates_and_renders_typed_placeholders() {
    let preset = ImageToolPreset {
        server_id: "image-server".to_owned(),
        tool_name: "generate".to_owned(),
        arguments: serde_json::json!({
            "prompt": "{{prompt}}",
            "seed": "{{seed}}",
            "negative": "no text for {{prompt}}"
        }),
    };

    preset.validate().unwrap();
    assert_eq!(
        preset.render_arguments("a rainy street", 42),
        serde_json::json!({
            "prompt": "a rainy street",
            "seed": 42,
            "negative": "no text for a rainy street"
        })
    );

    let invalid = ImageToolPreset {
        arguments: serde_json::json!({"{{prompt}}": "not a value placeholder"}),
        ..preset
    };
    assert!(invalid.validate().is_err());
}

#[test]
fn regenerate_job_rejects_like_reactions() {
    let conn = create_test_conn();
    conn.execute(
        "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
         VALUES ('c1', 'Alice', 'Painter', 1000, 1000)",
        [],
    )
    .unwrap();
    insert_post(
        &conn,
        &MomentPost {
            id: "post".to_owned(),
            author_character_id: Some("c1".to_owned()),
            created_at_ms: 1000,
            body: "Hello".to_owned(),
            image_prompt: None,
            model: None,
            prompt_version: "v1".to_owned(),
        },
    )
    .unwrap();
    insert_reaction(
        &conn,
        &MomentReaction {
            id: "like".to_owned(),
            moment_id: "post".to_owned(),
            author_character_id: Some("c1".to_owned()),
            kind: "like".to_owned(),
            body: String::new(),
            reply_to_id: None,
            created_at_ms: 1001,
        },
    )
    .unwrap();

    let error =
        super::queue::enqueue_regenerate_job(&conn, "like", &MomentSettings::default(), "model")
            .unwrap_err();

    assert_eq!(error.kind, CoreErrorKind::InvalidInput);
    let job_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM moment_jobs", [], |row| row.get(0))
        .unwrap();
    assert_eq!(job_count, 0);
}

#[test]
fn moment_assets_are_loaded_in_position_order() {
    let conn = create_test_conn();
    let post = MomentPost {
        id: "post-with-images".to_owned(),
        author_character_id: None,
        created_at_ms: 1000,
        body: "Two photos".to_owned(),
        image_prompt: None,
        model: None,
        prompt_version: "moment-v1".to_owned(),
    };
    let assets = [
        Asset {
            id: "image-a".to_owned(),
            mime_type: "image/png".to_owned(),
            byte_size: 10,
            width: 100,
            height: 80,
            sha256: "a".repeat(64),
            relative_path: "assets/image-a.png".to_owned(),
            original_file_name: None,
            created_at_ms: 1000,
            origin: AssetOrigin::Generated,
        },
        Asset {
            id: "image-b".to_owned(),
            mime_type: "image/jpeg".to_owned(),
            byte_size: 20,
            width: 200,
            height: 160,
            sha256: "b".repeat(64),
            relative_path: "assets/image-b.jpg".to_owned(),
            original_file_name: None,
            created_at_ms: 1001,
            origin: AssetOrigin::Upload,
        },
    ];

    insert_post_with_assets(&conn, &post, &assets).unwrap();
    let feed = get_feed(&conn, "我").unwrap();
    assert_eq!(
        feed[0]
            .images
            .iter()
            .map(|image| image.asset_id.as_str())
            .collect::<Vec<_>>(),
        ["image-a", "image-b"]
    );
}

#[test]
fn settings_default_roundtrip_and_clamp() {
    let conn = create_test_conn();

    // 1. Initial load should return default
    let default_settings = load_settings(&conn).unwrap();
    assert_eq!(default_settings.concurrency, 2);
    assert_eq!(default_settings.user_display_name, "我");
    assert!(default_settings.auto_reply);
    assert!(default_settings.stagger_enabled);
    assert_eq!(default_settings.banter_level, BanterLevel::Normal);

    // 2. Save with concurrency 99 -> clamp to 6
    let mut modified = default_settings.clone();
    modified.concurrency = 99;
    modified.user_display_name = " Alice ".to_string();
    save_settings(&conn, &modified).unwrap();

    let loaded = load_settings(&conn).unwrap();
    assert_eq!(loaded.concurrency, 6);
    assert_eq!(loaded.user_display_name, " Alice ");

    // 3. Save with concurrency 0 -> clamp to 1
    let mut zero_settings = default_settings.clone();
    zero_settings.concurrency = 0;
    zero_settings.user_display_name = "".to_string(); // empty -> defaults to "我"
    save_settings(&conn, &zero_settings).unwrap();

    let loaded2 = load_settings(&conn).unwrap();
    assert_eq!(loaded2.concurrency, 1);
    assert_eq!(loaded2.user_display_name, "我");
}

#[test]
fn moments_crud_feed_and_soft_delete() {
    let conn = create_test_conn();

    // Insert a character into characters table
    let char_id = "char-1";
    conn.execute(
        "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
         VALUES (?1, 'Bob', 'A helpful robot', 1000, 1000)",
        [char_id],
    )
    .unwrap();

    // 1. Insert character post
    let post_char = MomentPost {
        id: "post-1".to_string(),
        author_character_id: Some(char_id.to_string()),
        created_at_ms: 1000,
        body: "Hello from Bob!".to_string(),
        image_prompt: Some("a robot enjoying coffee".to_string()),
        model: Some("gpt-4o".to_string()),
        prompt_version: "moment-v1".to_string(),
    };
    insert_post(&conn, &post_char).unwrap();

    // 2. Insert user post
    let post_user = MomentPost {
        id: "post-2".to_string(),
        author_character_id: None,
        created_at_ms: 2000,
        body: "User's day out".to_string(),
        image_prompt: None,
        model: None,
        prompt_version: "moment-v1".to_string(),
    };
    insert_post(&conn, &post_user).unwrap();

    // Check get_post and recent posts
    let p1 = get_post(&conn, "post-1").unwrap().expect("post-1 exists");
    assert_eq!(p1.body, "Hello from Bob!");
    let recent = get_character_recent_posts(&conn, char_id, 5).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].id, "post-1");

    // 3. Toggle user like on post-1
    assert!(
        toggle_user_like(&conn, "post-1").unwrap(),
        "should be liked"
    );
    let feed1 = get_feed(&conn, "我").unwrap();
    assert_eq!(feed1.len(), 2);
    // post-2 is newer (2000 ms), so it's first
    assert_eq!(feed1[0].id, "post-2");
    assert_eq!(feed1[1].id, "post-1");
    assert_eq!(feed1[1].likes.len(), 1);
    assert!(feed1[1].user_liked);

    // Toggle again -> unliked
    assert!(
        !toggle_user_like(&conn, "post-1").unwrap(),
        "should be unliked"
    );
    let feed2 = get_feed(&conn, "我").unwrap();
    assert_eq!(feed2[1].likes.len(), 0);
    assert!(!feed2[1].user_liked);

    // 4. Reactions: comment & reply
    let rx_comment = MomentReaction {
        id: "rx-1".to_string(),
        moment_id: "post-1".to_string(),
        author_character_id: Some(char_id.to_string()),
        kind: "comment".to_string(),
        body: "First comment".to_string(),
        reply_to_id: None,
        created_at_ms: 3000,
    };
    insert_reaction(&conn, &rx_comment).unwrap();

    let rx_reply = MomentReaction {
        id: "rx-2".to_string(),
        moment_id: "post-1".to_string(),
        author_character_id: None, // user reply
        kind: "comment".to_string(),
        body: "Reply from user".to_string(),
        reply_to_id: Some("rx-1".to_string()),
        created_at_ms: 3100,
    };
    insert_reaction(&conn, &rx_reply).unwrap();

    // Check feed with comments and reply_to_author_name
    let feed3 = get_feed(&conn, "我").unwrap();
    let post1_view = &feed3[1];
    assert_eq!(post1_view.comments.len(), 2);
    assert_eq!(post1_view.comments[0].body, "First comment");
    assert_eq!(post1_view.comments[1].body, "Reply from user");
    assert_eq!(
        post1_view.comments[1].reply_to_author_name.as_deref(),
        Some("Bob")
    );

    // Update reaction body (regenerate test)
    update_reaction_body(&conn, "rx-1", "Regenerated comment").unwrap();
    let rx_check = get_reaction(&conn, "rx-1").unwrap().unwrap();
    assert_eq!(rx_check.body, "Regenerated comment");

    // 5. Delete character -> Soft reference check
    conn.execute("DELETE FROM characters WHERE id = ?1", [char_id])
        .unwrap();

    let feed4 = get_feed(&conn, "我").unwrap();
    let post1_deleted_view = &feed4[1];
    match &post1_deleted_view.author {
        MomentAuthorView::Character { name, .. } => {
            assert!(name.is_empty());
        }
        _ => panic!("expected Character author"),
    }
    match &post1_deleted_view.comments[0].author {
        MomentAuthorView::Character { name, .. } => {
            assert!(name.is_empty());
        }
        _ => panic!("expected Character author"),
    }
}

#[tokio::test]
async fn revision_and_watch_event() {
    let (initial_rev, mut rx) = subscribe_watch();
    assert!(initial_rev >= 1);

    let next_rev = bump_revision();
    assert_eq!(next_rev, initial_rev + 1);

    let event = rx.recv().await.unwrap();
    assert_eq!(event.revision, next_rev);
}

#[tokio::test]
async fn engine_complete_once_and_cancellation() {
    use super::engine::complete_once;
    use crate::provider::MockProvider;
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;

    let provider = Arc::new(MockProvider::default());
    let token = CancellationToken::new();

    // 1. Successful roundtrip
    let res = complete_once(
        provider.clone(),
        "You are helpful.".to_string(),
        "Hi".to_string(),
        Some(token.clone()),
    )
    .await
    .unwrap();
    assert!(!res.is_empty());

    // 2. Cancellation
    let cancelled_token = CancellationToken::new();
    cancelled_token.cancel();
    let cancelled_res = complete_once(
        provider.clone(),
        "You are helpful.".to_string(),
        "Hi".to_string(),
        Some(cancelled_token),
    )
    .await;
    assert!(cancelled_res.is_err());

    let partial_eof = complete_once(
        provider.clone(),
        "You are helpful.".to_string(),
        "/partial-eof".to_string(),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(partial_eof.kind, CoreErrorKind::Protocol);

    // 3. Resolve active provider from CoreInner
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());

    let (_active_prov, model) = super::engine::resolve_provider(&core, None).unwrap();
    assert_eq!(model, core.provider_summary().unwrap().model);

    // 4. Resolve preset provider
    let preset = super::settings::ProviderPreset {
        kind: "openai_compatible".to_string(),
        base_url: Some("https://api.openai.com/v1".to_string()),
        api_key: "test-key".to_string(),
        model: "gpt-4o-mini".to_string(),
        allow_insecure_http: true,
        profile_id: None,
    };
    let (_preset_prov, preset_model) =
        super::engine::resolve_provider(&core, Some(&preset)).unwrap();
    assert_eq!(preset_model, "gpt-4o-mini");
}

#[tokio::test]
async fn bound_provider_profile_uses_responses_api_and_reasoning_effort() {
    use super::{
        engine::{complete_once, resolve_provider},
        settings::ProviderPreset,
    };
    use crate::storage::provider_profiles::ProviderProfileRow;
    use std::sync::Arc;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 2048];
        loop {
            let read = socket.read(&mut buffer).await.unwrap();
            assert!(read > 0, "client closed before request completed");
            bytes.extend_from_slice(&buffer[..read]);
            let Some(header_end) = bytes.windows(4).position(|item| item == b"\r\n\r\n") else {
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

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        let body = concat!(
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{}}\n\n"
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();
        request
    });

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    storage
        .insert_provider_profile(&ProviderProfileRow {
            id: "moments-profile".to_owned(),
            display_name: "Moments Responses".to_owned(),
            kind: "openai_compatible".to_owned(),
            base_url: format!("http://{address}/v1"),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: true,
            context_window_tokens: Some(64_000),
            response_reserve_tokens: Some(2_048),
            position: 0,
            created_at_ms: 1,
            updated_at_ms: 1,
            reasoning_effort: Some("high".to_owned()),
            use_responses_api: true,
        })
        .unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());
    *core.moments_model_credentials.lock().unwrap() =
        Some(crate::generation::MomentsModelCredentials {
            model_id: "moments-profile".into(),
            kind: "openai_compatible".into(),
            base_url: format!("http://{address}/v1"),
            api_key: "test-key".into(),
            headers: vec![],
        });
    let preset = ProviderPreset {
        profile_id: Some("moments-profile".to_owned()),
        kind: "gemini".to_owned(),
        base_url: Some("https://stale.invalid".to_owned()),
        api_key: "stale-key".to_owned(),
        model: "stale-model".to_owned(),
        allow_insecure_http: false,
    };

    let (provider, model) = resolve_provider(&core, Some(&preset)).unwrap();
    assert_eq!(model, "gpt-5.1");
    let output = complete_once(provider, "system".to_owned(), "user".to_owned(), None)
        .await
        .unwrap();
    assert_eq!(output, "ok");

    let request = server.await.unwrap();
    assert!(request.starts_with("POST /v1/responses HTTP/1.1\r\n"));
    assert!(request.contains("authorization: Bearer test-key"));
    assert!(!request.contains("stale-key"));
    let (_, request_body) = request.split_once("\r\n\r\n").unwrap();
    let request_json: serde_json::Value = serde_json::from_str(request_body).unwrap();
    assert_eq!(request_json["model"], "gpt-5.1");
    assert_eq!(request_json["reasoning"]["effort"], "high");
}

#[test]
fn concurrency_gate_limits_concurrent_permits() {
    use super::engine::ConcurrencyGate;
    use std::sync::Arc;

    let gate = Arc::new(ConcurrencyGate::new());
    assert_eq!(gate.running_count(), 0);

    let permit1 = gate.try_acquire(2).expect("permit 1");
    assert_eq!(gate.running_count(), 1);

    let permit2 = gate.try_acquire(2).expect("permit 2");
    assert_eq!(gate.running_count(), 2);

    assert!(gate.try_acquire(2).is_none(), "should not exceed limit 2");

    drop(permit1);
    assert_eq!(gate.running_count(), 1);

    let permit3 = gate.try_acquire(2).expect("permit 3 after drop");
    assert_eq!(gate.running_count(), 2);

    drop(permit2);
    drop(permit3);
    assert_eq!(gate.running_count(), 0);
}

#[test]
fn prompt_builders_and_budget_truncations() {
    use super::{
        domain::{MomentAuthorView, MomentPostView, MomentReactionView},
        prompts::{
            build_comment_prompt, build_outreach_prompt, build_post_prompt, build_reply_prompt,
        },
    };

    let char_name = "Alice";
    let long_identity = "X".repeat(2000);
    let user_name = "Bob";

    // 1. Post prompt
    let recent = vec![MomentPost {
        id: "p1".to_string(),
        author_character_id: Some("c1".to_string()),
        created_at_ms: 100,
        body: "Hello world".to_string(),
        image_prompt: None,
        model: None,
        prompt_version: "v1".to_string(),
    }];
    let (sys, usr) = build_post_prompt(char_name, &long_identity, &recent, user_name, None);
    assert!(sys.contains("你是Alice。"));
    assert!(usr.contains("Hello world"));
    // Identity should be truncated to 1200 chars
    assert!(!sys.contains(&"X".repeat(1201)));

    // 2. Comment prompt
    let post_view = MomentPostView {
        id: "p1".to_string(),
        author: MomentAuthorView::Character {
            id: "c1".to_string(),
            name: "Alice".to_string(),
            image_asset_id: None,
        },
        created_at_ms: 100,
        body: "Beautiful sunset today!".to_string(),
        image_prompt: Some("golden hour over mountains".to_string()),
        model: None,
        prompt_version: "v1".to_string(),
        images: vec![],
        likes: vec![],
        user_liked: false,
        comments: vec![],
    };
    let comments = vec![MomentReactionView {
        id: "r1".to_string(),
        moment_id: "p1".to_string(),
        author: MomentAuthorView::User {
            name: "Bob".to_string(),
        },
        kind: "comment".to_string(),
        body: "Looks amazing!".to_string(),
        reply_to_id: None,
        reply_to_author_name: None,
        created_at_ms: 150,
    }];
    let (c_sys, c_usr) = build_comment_prompt(
        char_name,
        &long_identity,
        &post_view,
        &comments,
        user_name,
        None,
    );
    assert!(c_sys.contains("好友（用户）叫Bob。"));
    assert!(c_usr.contains("golden hour over mountains"));
    assert!(c_usr.contains("Looks amazing!"));

    // 3. Reply prompt
    let (r_sys, r_usr) = build_reply_prompt(
        char_name,
        &long_identity,
        &post_view,
        &comments[0],
        user_name,
        None,
    );
    assert!(r_sys.contains("你是Alice。"));
    assert!(r_usr.contains("<target_comment>\nBob: Looks amazing!\n</target_comment>"));

    // 4. Outreach prompt
    let (o_sys, o_usr) = build_outreach_prompt(
        char_name,
        &long_identity,
        &post_view,
        &comments,
        user_name,
        true, // post is user's
        None,
    );
    assert!(o_sys.contains("你是Alice。"));
    assert!(o_usr.contains("这条动态是Bob发的。"));
}

#[test]
fn parser_fault_tolerance_and_quote_stripping() {
    use super::parse::{
        MomentReactionDraft, parse_post_reply, parse_reaction_reply, strip_outer_quotes,
    };

    // 1. Post reply parsing
    // Standard JSON
    let (b1, p1) =
        parse_post_reply(r#"{"body": "Just had coffee!", "prompt": "a cup on wooden table"}"#)
            .unwrap();
    assert_eq!(b1, "Just had coffee!");
    assert_eq!(p1.as_deref(), Some("a cup on wooden table"));

    // Markdown fence wrapped
    let (b2, p2) = parse_post_reply(
        "```json\n{\"body\": \"Rainy afternoon...\", \"prompt\": \"raindrops on window\"}\n```",
    )
    .unwrap();
    assert_eq!(b2, "Rainy afternoon...");
    assert_eq!(p2.as_deref(), Some("raindrops on window"));

    // Non-JSON fallback
    let (b3, p3) = parse_post_reply("Just a plain text status update without JSON.").unwrap();
    assert_eq!(b3, "Just a plain text status update without JSON.");
    assert_eq!(p3, None);

    // Empty body failure
    assert!(parse_post_reply("   ").is_err());
    assert!(parse_post_reply(r#"{"body": "  "}"#).is_err());

    // 2. Reaction reply parsing
    // Standard JSON
    let r1 = parse_reaction_reply(r#"{"like": true, "comment": "Great photo!"}"#).unwrap();
    assert_eq!(
        r1,
        MomentReactionDraft {
            like: true,
            comment: Some("Great photo!".to_string())
        }
    );

    // String "true" tolerance
    let r2 = parse_reaction_reply(r#"{"like": "true", "comment": ""}"#).unwrap();
    assert_eq!(
        r2,
        MomentReactionDraft {
            like: true,
            comment: None
        }
    );

    // Non-JSON text treated as comment
    let r3 = parse_reaction_reply("```\n\"Awesome idea!\"\n```").unwrap();
    assert_eq!(
        r3,
        MomentReactionDraft {
            like: false,
            comment: Some("Awesome idea!".to_string())
        }
    );

    // Silence
    let r4 = parse_reaction_reply("   ").unwrap();
    assert_eq!(
        r4,
        MomentReactionDraft {
            like: false,
            comment: None
        }
    );

    // 3. Quote stripping
    assert_eq!(strip_outer_quotes(r#""Hello world""#), "Hello world");
    assert_eq!(strip_outer_quotes("“你好”"), "你好");
    assert_eq!(strip_outer_quotes("「很好的想法」"), "很好的想法");
    // Quote with inner quote not stripped
    assert_eq!(
        strip_outer_quotes(r#""He said "yes" to me""#),
        r#""He said "yes" to me""#
    );
}

async fn wait_for_completed_job(storage: &Storage, job_id: &str) -> super::domain::MomentJobView {
    for _ in 0..50 {
        let job = super::queue::list_jobs(&storage.lock().unwrap())
            .unwrap()
            .into_iter()
            .find(|job| job.id == job_id)
            .expect("enqueued job must exist");
        if job.state == "done" {
            return job;
        }
        assert!(
            job.state != "failed" && job.state != "cancelled",
            "job {job_id} ended as {}: {:?}",
            job.state,
            job.error,
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("job {job_id} did not complete within 5 seconds");
}

async fn wait_for_failed_job(storage: &Storage, job_id: &str) -> super::domain::MomentJobView {
    for _ in 0..50 {
        let job = super::queue::list_jobs(&storage.lock().unwrap())
            .unwrap()
            .into_iter()
            .find(|job| job.id == job_id)
            .expect("enqueued job must exist");
        if job.state == "failed" {
            return job;
        }
        assert!(
            job.state != "done" && job.state != "partial" && job.state != "cancelled",
            "job {job_id} unexpectedly ended as {}",
            job.state,
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("job {job_id} did not fail within 5 seconds");
}

struct FixedMomentProvider {
    response: String,
}

impl Provider for FixedMomentProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        let response = self.response.clone();
        Box::pin(async move {
            Ok(Box::pin(futures_util::stream::iter([
                ProviderEvent::TextDelta(response),
                ProviderEvent::Completed {
                    finish_reason: ProviderFinishReason::Stop,
                    continuation: None,
                },
            ])) as ProviderStream)
        })
    }
}

struct FailingMomentProvider {
    calls: Arc<AtomicUsize>,
}

impl Provider for FailingMomentProvider {
    fn generate(&self, _request: CanonicalGenerationRequest) -> ProviderFuture {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(CoreError::provider("fixture failure")) })
    }
}

fn set_test_provider(core: &CoreInner, provider: Arc<dyn Provider>) {
    *core.provider.lock().unwrap() = ActiveProvider {
        instance: provider,
        summary: ProviderSummary {
            kind: ProviderKind::Unconfigured,
            base_url: None,
            model: "moments-test".to_owned(),
        },
    };
}

#[tokio::test]
async fn generated_post_keeps_text_and_prompt_without_an_image_tool() {
    use super::queue::{MomentRunner, enqueue_post_job};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());
    let character = core.storage.create_character("Alice", "Painter").unwrap();
    set_test_provider(
        &core,
        Arc::new(FixedMomentProvider {
            response: r#"{"body":"Generated post","prompt":"blue fixture pixel"}"#.to_owned(),
        }),
    );

    let job_id = {
        let conn = core.storage.lock().unwrap();
        enqueue_post_job(
            &conn,
            &character.id,
            &[],
            &MomentSettings {
                stagger_enabled: false,
                ..Default::default()
            },
            "moments-test",
        )
        .unwrap()
    };
    let runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    runner.start();
    runner.notify();
    wait_for_completed_job(&core.storage, &job_id).await;
    runner.stop();

    let feed = get_feed(&core.storage.lock().unwrap(), "我").unwrap();
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].body, "Generated post");
    assert_eq!(feed[0].image_prompt.as_deref(), Some("blue fixture pixel"));
    assert!(feed[0].images.is_empty());
}

#[tokio::test(start_paused = true)]
async fn idle_runner_sleeps_until_notified() {
    use super::queue::{MomentRunner, enqueue_post_job};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());
    let character = core.storage.create_character("Alice", "Painter").unwrap();
    set_test_provider(
        &core,
        Arc::new(FixedMomentProvider {
            response: r#"{"body":"Generated post","prompt":"blue fixture pixel"}"#.to_owned(),
        }),
    );
    let runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    runner.start();
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    // Inserted behind the runner's back: only a timer wakeup could find it.
    let job_id = {
        let conn = core.storage.lock().unwrap();
        enqueue_post_job(
            &conn,
            &character.id,
            &[],
            &MomentSettings {
                stagger_enabled: false,
                ..Default::default()
            },
            "moments-test",
        )
        .unwrap()
    };
    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    let job = super::queue::list_jobs(&core.storage.lock().unwrap())
        .unwrap()
        .into_iter()
        .find(|job| job.id == job_id)
        .unwrap();
    assert_eq!(job.state, "queued");

    runner.notify();
    wait_for_completed_job(&core.storage, &job_id).await;
    runner.stop();
}

#[tokio::test]
async fn failed_post_job_is_not_replayed_after_runner_restart() {
    use super::queue::{MomentRunner, enqueue_post_job};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());
    let character = core.storage.create_character("Alice", "Painter").unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    set_test_provider(
        &core,
        Arc::new(FailingMomentProvider {
            calls: Arc::clone(&calls),
        }),
    );

    let job_id = {
        let conn = core.storage.lock().unwrap();
        enqueue_post_job(
            &conn,
            &character.id,
            &[],
            &MomentSettings {
                stagger_enabled: false,
                ..Default::default()
            },
            "moments-test",
        )
        .unwrap()
    };
    let first_runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    first_runner.start();
    first_runner.notify();
    let failed = wait_for_failed_job(&core.storage, &job_id).await;
    first_runner.stop();
    assert_eq!(failed.steps.len(), 1);
    assert_eq!(failed.steps[0].state, "failed");

    let second_runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    second_runner.start();
    second_runner.notify();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    second_runner.stop();

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let conn = core.storage.lock().unwrap();
    let moment_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM moments", [], |row| row.get(0))
        .unwrap();
    let job_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM moment_jobs", [], |row| row.get(0))
        .unwrap();
    assert_eq!((moment_count, job_count), (0, 1));
}

#[test]
fn automatic_replies_stop_at_the_comment_limit() {
    use super::queue::enqueue_replies_job;

    let conn = create_test_conn();
    conn.execute(
        "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
         VALUES ('c1', 'Alice', 'Painter', 1000, 1000)",
        [],
    )
    .unwrap();
    insert_post(
        &conn,
        &MomentPost {
            id: "post-limit".to_owned(),
            author_character_id: Some("c1".to_owned()),
            created_at_ms: 1000,
            body: "Hello".to_owned(),
            image_prompt: None,
            model: None,
            prompt_version: "v1".to_owned(),
        },
    )
    .unwrap();
    for index in 0..20 {
        insert_reaction(
            &conn,
            &MomentReaction {
                id: format!("comment-{index}"),
                moment_id: "post-limit".to_owned(),
                author_character_id: None,
                kind: "comment".to_owned(),
                body: "reply".to_owned(),
                reply_to_id: None,
                created_at_ms: 1001 + index,
            },
        )
        .unwrap();
    }

    let job = enqueue_replies_job(
        &conn,
        "post-limit",
        "comment-19",
        None,
        &MomentSettings::default(),
        "moments-test",
    )
    .unwrap();
    let job_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM moment_jobs", [], |row| row.get(0))
        .unwrap();
    assert!(job.is_none());
    assert_eq!(job_count, 0);
}

#[tokio::test]
async fn test_post_and_reactions_jobs_with_runner() {
    use super::queue::{MomentRunner, enqueue_post_job, enqueue_reactions_job};
    use std::sync::Arc;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());

    // Insert 2 characters
    {
        let conn = core.storage.lock().unwrap();
        conn.execute(
            "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
             VALUES ('c1', 'Alice', 'Creative painter', 1000, 1000),
                    ('c2', 'Bob', 'Curious photographer', 1000, 1000)",
            [],
        )
        .unwrap();
    }

    let runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    runner.start();

    // 1. Enqueue Post Job
    let settings = MomentSettings {
        stagger_enabled: false, // immediate execution in tests
        ..Default::default()
    };
    let job_id = {
        let conn = core.storage.lock().unwrap();
        enqueue_post_job(&conn, "c1", &["c2".to_string()], &settings, "deterministic").unwrap()
    };
    runner.notify();

    // Wait until job is done
    let completed = wait_for_completed_job(&core.storage, &job_id).await;
    assert_eq!(completed.steps.len(), 2); // post + comment

    // Verify post and comment landed in feed
    let feed = {
        let conn = core.storage.lock().unwrap();
        super::storage::get_feed(&conn, "我").unwrap()
    };
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].comments.len(), 1);

    // 2. Enqueue Reactions Job (invite c1 on the same moment)
    let moment_id = feed[0].id.clone();
    let rx_job_id = {
        let conn = core.storage.lock().unwrap();
        enqueue_reactions_job(
            &conn,
            &moment_id,
            &["c1".to_string()],
            &settings,
            "deterministic",
        )
        .unwrap()
    };
    runner.notify();

    wait_for_completed_job(&core.storage, &rx_job_id).await;

    runner.stop();
}

#[tokio::test]
async fn test_replies_and_banter_jobs() {
    use super::queue::{MomentRunner, enqueue_banter_job, enqueue_replies_job};
    use std::sync::Arc;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());

    // Insert characters
    {
        let conn = core.storage.lock().unwrap();
        conn.execute(
            "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
             VALUES ('c1', 'Alice', 'Creative painter', 1000, 1000),
                    ('c2', 'Bob', 'Curious photographer', 1000, 1000)",
            [],
        )
        .unwrap();

        // Insert post by c1
        super::storage::insert_post(
            &conn,
            &MomentPost {
                id: "post-rep".to_string(),
                author_character_id: Some("c1".to_string()),
                created_at_ms: 1000,
                body: "My new painting".to_string(),
                image_prompt: None,
                model: None,
                prompt_version: "v1".to_string(),
            },
        )
        .unwrap();

        // c2 comments on post-rep
        super::storage::insert_reaction(
            &conn,
            &MomentReaction {
                id: "rx-c2".to_string(),
                moment_id: "post-rep".to_string(),
                author_character_id: Some("c2".to_string()),
                kind: "comment".to_string(),
                body: "Love the colors!".to_string(),
                reply_to_id: None,
                created_at_ms: 1100,
            },
        )
        .unwrap();

        // User comments replying to c2
        super::storage::insert_reaction(
            &conn,
            &MomentReaction {
                id: "rx-user".to_string(),
                moment_id: "post-rep".to_string(),
                author_character_id: None,
                kind: "comment".to_string(),
                body: "Agree with you Bob!".to_string(),
                reply_to_id: Some("rx-c2".to_string()),
                created_at_ms: 1200,
            },
        )
        .unwrap();
    }

    let runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    runner.start();

    // 1. Trigger replies job: replying to rx-user
    let settings = MomentSettings::default();
    let replies_job = {
        let conn = core.storage.lock().unwrap();
        enqueue_replies_job(
            &conn,
            "post-rep",
            "rx-user",
            Some("rx-c2"),
            &settings,
            "deterministic",
        )
        .unwrap()
        .expect("replies job enqueued")
    };
    runner.notify();

    wait_for_completed_job(&core.storage, &replies_job).await;

    // 2. Trigger banter job
    let banter_job = {
        let conn = core.storage.lock().unwrap();
        enqueue_banter_job(&conn, "post-rep", &settings, "deterministic").unwrap()
    };
    runner.notify();

    wait_for_completed_job(&core.storage, &banter_job).await;

    runner.stop();
}

#[tokio::test]
async fn test_regenerate_and_outreach_jobs() {
    use super::queue::{MomentRunner, enqueue_outreach_job, enqueue_regenerate_job};
    use std::sync::Arc;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());

    // Insert character and post
    {
        let conn = core.storage.lock().unwrap();
        conn.execute(
            "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
             VALUES ('c1', 'Alice', 'Creative painter', 1000, 1000)",
            [],
        )
        .unwrap();

        super::storage::insert_post(
            &conn,
            &MomentPost {
                id: "post-out".to_string(),
                author_character_id: Some("c1".to_string()),
                created_at_ms: 1000,
                body: "Stargazing tonight".to_string(),
                image_prompt: None,
                model: None,
                prompt_version: "v1".to_string(),
            },
        )
        .unwrap();

        super::storage::insert_reaction(
            &conn,
            &MomentReaction {
                id: "rx-to-regen".to_string(),
                moment_id: "post-out".to_string(),
                author_character_id: Some("c1".to_string()),
                kind: "comment".to_string(),
                body: "Initial comment".to_string(),
                reply_to_id: None,
                created_at_ms: 1100,
            },
        )
        .unwrap();
    }

    let runner = Arc::new(MomentRunner::new(Arc::clone(&core)));
    runner.start();

    // 1. Regenerate
    let settings = MomentSettings::default();
    let regen_job = {
        let conn = core.storage.lock().unwrap();
        enqueue_regenerate_job(&conn, "rx-to-regen", &settings, "deterministic").unwrap()
    };
    runner.notify();

    wait_for_completed_job(&core.storage, &regen_job).await;

    let rx_after = {
        let conn = core.storage.lock().unwrap();
        super::storage::get_reaction(&conn, "rx-to-regen")
            .unwrap()
            .unwrap()
    };
    assert_ne!(rx_after.body, "Initial comment");

    // 2. Outreach
    let outreach_job = {
        let conn = core.storage.lock().unwrap();
        enqueue_outreach_job(&conn, "post-out", "c1", &settings, "deterministic").unwrap()
    };
    runner.notify();

    wait_for_completed_job(&core.storage, &outreach_job).await;

    // Verify conversation was created with message and searchable in FTS
    let convs = core.storage.list_conversations().unwrap();
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].character_id.as_deref(), Some("c1"));

    let search_res = core.storage.search("Mock", Some(10)).unwrap();
    assert!(
        !search_res.is_empty(),
        "outreach message should be indexed in FTS"
    );

    runner.stop();
}

#[test]
fn test_cancel_retry_and_pruning() {
    use super::queue::{cancel_job, enqueue_post_job, prune_finished_jobs, retry_job};
    use std::sync::{Arc, Mutex};

    let conn = create_test_conn();
    conn.execute(
        "INSERT INTO characters(id, name, definition, created_at_ms, updated_at_ms)
         VALUES ('c1', 'Alice', 'Painter', 1000, 1000)",
        [],
    )
    .unwrap();

    let settings = MomentSettings::default();
    let job_id = enqueue_post_job(&conn, "c1", &[], &settings, "model").unwrap();

    // 1. Cancel
    let cancels = Arc::new(Mutex::new(HashMap::new()));
    assert!(cancel_job(&conn, &job_id, &cancels).unwrap());

    let state: String = conn
        .query_row(
            "SELECT state FROM moment_jobs WHERE id = ?1",
            [&job_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "cancelled");

    // 2. Retry only allowed for failed
    assert!(
        !retry_job(&conn, &job_id).unwrap(),
        "cannot retry cancelled job"
    );

    conn.execute(
        "UPDATE moment_jobs SET state = 'failed' WHERE id = ?1",
        [&job_id],
    )
    .unwrap();
    assert!(retry_job(&conn, &job_id).unwrap(), "can retry failed job");
    let state2: String = conn
        .query_row(
            "SELECT state FROM moment_jobs WHERE id = ?1",
            [&job_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state2, "queued");

    // 3. Prune > 50 finished jobs
    for i in 0..60 {
        let id = format!("j-prune-{i}");
        conn.execute(
            "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
             VALUES (?1, 'post', 'done', '{}', 'm', NULL, ?2, ?2)",
            params![id, 1000 + i],
        )
        .unwrap();
    }
    prune_finished_jobs(&conn).unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(1) FROM moment_jobs WHERE state = 'done'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 50);
}

#[test]
fn test_runner_waits_for_explicit_start_without_ambient_tokio_runtime() {
    let handle = std::thread::spawn(|| {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let temp = tempfile::tempdir().unwrap();
        let core =
            crate::api::core::KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false)
                .unwrap();

        let character = core
            .create_character("Alice".to_owned(), "system".to_owned())
            .unwrap();
        let job_id = core.create_moment_post_job(character.id, vec![]).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(100));
        let queued = core
            .list_moment_jobs()
            .unwrap()
            .into_iter()
            .find(|job| job.id == job_id)
            .unwrap();
        assert_eq!(queued.state, "queued");

        core.start_moment_runner();
        core.start_moment_runner();

        let mut completed = false;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let jobs = core.list_moment_jobs().unwrap();
            if let Some(job) = jobs.iter().find(|j| j.id == job_id)
                && (job.state == "done" || job.state == "failed")
            {
                completed = true;
                break;
            }
        }
        assert!(
            completed,
            "Job must be processed even when started on std thread without ambient tokio runtime"
        );
    });
    handle.join().unwrap();
}
