use rusqlite::Connection;

use super::{
    domain::{MomentAuthorView, MomentPost, MomentReaction},
    settings::BanterLevel,
    storage::{
        bump_revision, get_character_recent_posts, get_feed, get_post, get_reaction, insert_post,
        insert_reaction, load_settings, save_settings, subscribe_watch, toggle_user_like,
        update_reaction_body,
    },
};
use crate::{
    generation::CoreInner,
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
    assert!(toggle_user_like(&conn, "post-1").unwrap(), "should be liked");
    let feed1 = get_feed(&conn, "我").unwrap();
    assert_eq!(feed1.len(), 2);
    // post-2 is newer (2000 ms), so it's first
    assert_eq!(feed1[0].id, "post-2");
    assert_eq!(feed1[1].id, "post-1");
    assert_eq!(feed1[1].likes.len(), 1);
    assert!(feed1[1].user_liked);

    // Toggle again -> unliked
    assert!(!toggle_user_like(&conn, "post-1").unwrap(), "should be unliked");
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
            assert_eq!(name, "(已删除)");
        }
        _ => panic!("expected Character author"),
    }
    match &post1_deleted_view.comments[0].author {
        MomentAuthorView::Character { name, .. } => {
            assert_eq!(name, "(已删除)");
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
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;
    use crate::provider::MockProvider;
    use super::engine::complete_once;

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

    // 3. Resolve active provider from CoreInner
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path()).unwrap();
    let core = Arc::new(CoreInner::new(storage).unwrap());

    let (_active_prov, model) = super::engine::resolve_provider(&core, None).unwrap();
    assert_eq!(model, "deterministic");

    // 4. Resolve preset provider
    let preset = super::settings::ProviderPreset {
        kind: "openai_compatible".to_string(),
        base_url: Some("https://api.openai.com/v1".to_string()),
        api_key: "test-key".to_string(),
        model: "gpt-4o-mini".to_string(),
    };
    let (_preset_prov, preset_model) =
        super::engine::resolve_provider(&core, Some(&preset)).unwrap();
    assert_eq!(preset_model, "gpt-4o-mini");
}

#[test]
fn concurrency_gate_limits_concurrent_permits() {
    use super::engine::ConcurrencyGate;

    let gate = ConcurrencyGate::new();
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
    let (c_sys, c_usr) =
        build_comment_prompt(char_name, &long_identity, &post_view, &comments, user_name, None);
    assert!(c_sys.contains("好友（用户）叫Bob。"));
    assert!(c_usr.contains("golden hour over mountains"));
    assert!(c_usr.contains("Looks amazing!"));

    // 3. Reply prompt
    let (r_sys, r_usr) =
        build_reply_prompt(char_name, &long_identity, &post_view, &comments[0], user_name, None);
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
    let (b1, p1) = parse_post_reply(r#"{"body": "Just had coffee!", "prompt": "a cup on wooden table"}"#).unwrap();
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
