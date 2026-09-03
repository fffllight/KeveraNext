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
use crate::storage::schema::init_database;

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
