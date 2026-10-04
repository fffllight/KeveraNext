use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering},
};

use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::{
    domain::{
        MomentAuthorView, MomentImageView, MomentPost, MomentPostView, MomentReaction,
        MomentReactionView, MomentWatchEvent,
    },
    settings::MomentSettings,
};
use crate::{
    asset::{Asset, AssetOrigin},
    error::CoreError,
    storage::now_ms,
    tool::ToolAttachment,
};

pub(crate) const BUSINESS_KEY_MOMENTS: &str = "moments";
const DELETED_CHARACTER_NAME: &str = "";

static REVISION: AtomicU64 = AtomicU64::new(1);
static WATCH_SENDER: LazyLock<broadcast::Sender<MomentWatchEvent>> = LazyLock::new(|| {
    let (tx, _rx) = broadcast::channel(128);
    tx
});

pub fn current_revision() -> u64 {
    REVISION.load(Ordering::SeqCst)
}

pub fn bump_revision() -> u64 {
    let rev = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = WATCH_SENDER.send(MomentWatchEvent { revision: rev });
    rev
}

pub fn subscribe_watch() -> (u64, broadcast::Receiver<MomentWatchEvent>) {
    (current_revision(), WATCH_SENDER.subscribe())
}

pub fn load_business_setting(
    connection: &Connection,
    key: &str,
) -> Result<Option<String>, CoreError> {
    let result = connection
        .query_row(
            "SELECT value_json FROM business_settings WHERE key = ?1",
            [key],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(result)
}

pub fn save_business_setting(
    connection: &Connection,
    key: &str,
    value_json: &str,
) -> Result<(), CoreError> {
    let now = now_ms()?;
    connection.execute(
        "INSERT INTO business_settings(key, value_json, updated_at_ms)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET
           value_json = excluded.value_json,
           updated_at_ms = excluded.updated_at_ms",
        params![key, value_json, now],
    )?;
    Ok(())
}

pub fn load_settings(connection: &Connection) -> Result<MomentSettings, CoreError> {
    let raw = load_business_setting(connection, BUSINESS_KEY_MOMENTS)?;
    match raw {
        Some(json_str) => {
            let mut settings: MomentSettings = serde_json::from_str(&json_str).unwrap_or_default();
            settings.sanitize();
            Ok(settings)
        }
        None => Ok(MomentSettings::default()),
    }
}

pub fn save_settings(connection: &Connection, settings: &MomentSettings) -> Result<(), CoreError> {
    let mut sanitized = settings.clone();
    sanitized.sanitize();
    if let Some(preset) = &mut sanitized.model_preset {
        preset.api_key.clear();
    }
    let json_str = serde_json::to_string(&sanitized)
        .map_err(|e| CoreError::internal(format!("failed to serialize moment settings: {e}")))?;
    save_business_setting(connection, BUSINESS_KEY_MOMENTS, &json_str)?;
    bump_revision();
    Ok(())
}

#[cfg(test)]
pub fn insert_post(connection: &Connection, post: &MomentPost) -> Result<(), CoreError> {
    connection.execute(
        "INSERT INTO moments(id, author_character_id, created_at_ms, body, image_prompt, model, prompt_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO NOTHING",
        params![
            post.id,
            post.author_character_id,
            post.created_at_ms,
            post.body,
            post.image_prompt,
            post.model,
            post.prompt_version,
        ],
    )?;
    bump_revision();
    Ok(())
}

pub fn insert_post_with_assets(
    connection: &Connection,
    post: &MomentPost,
    assets: &[Asset],
) -> Result<(), CoreError> {
    insert_post_row(connection, post)?;
    for (position, asset) in assets.iter().enumerate() {
        connection.execute(
            "INSERT INTO assets(
               id, mime_type, byte_size, width, height, sha256, relative_path,
               original_file_name, created_at_ms, origin
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                asset.id,
                asset.mime_type,
                asset.byte_size as i64,
                asset.width as i64,
                asset.height as i64,
                asset.sha256,
                asset.relative_path,
                asset.original_file_name,
                asset.created_at_ms,
                asset.origin.as_str(),
            ],
        )?;
        connection.execute(
            "INSERT INTO moment_attachments(moment_id, asset_id, position)
             VALUES (?1, ?2, ?3)",
            params![post.id, asset.id, position as i64],
        )?;
    }
    Ok(())
}

pub fn assets_from_tool_attachments(
    attachments: &[ToolAttachment],
) -> Result<Vec<Asset>, CoreError> {
    let now = now_ms()?;
    Ok(attachments
        .iter()
        .map(|attachment| Asset {
            id: attachment.attachment_id.clone(),
            mime_type: attachment.mime_type.clone(),
            byte_size: attachment.byte_size,
            width: attachment.width,
            height: attachment.height,
            sha256: attachment.sha256.clone(),
            relative_path: crate::asset::tool_attachment_relative_path(attachment),
            original_file_name: None,
            created_at_ms: now,
            origin: AssetOrigin::Generated,
        })
        .collect())
}

fn insert_post_row(connection: &Connection, post: &MomentPost) -> Result<(), CoreError> {
    connection.execute(
        "INSERT INTO moments(id, author_character_id, created_at_ms, body, image_prompt, model, prompt_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            post.id,
            post.author_character_id,
            post.created_at_ms,
            post.body,
            post.image_prompt,
            post.model,
            post.prompt_version,
        ],
    )?;
    Ok(())
}

fn load_post_images(
    connection: &Connection,
    moment_id: &str,
) -> Result<Vec<MomentImageView>, CoreError> {
    let mut statement = connection.prepare(
        "SELECT a.id, a.mime_type, a.width, a.height
         FROM moment_attachments ma
         JOIN assets a ON a.id = ma.asset_id
         WHERE ma.moment_id = ?1
         ORDER BY ma.position ASC",
    )?;
    let rows = statement.query_map([moment_id], |row| {
        let width: i64 = row.get(2)?;
        let height: i64 = row.get(3)?;
        Ok(MomentImageView {
            asset_id: row.get(0)?,
            mime_type: row.get(1)?,
            width: width as u32,
            height: height as u32,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub fn get_post(connection: &Connection, post_id: &str) -> Result<Option<MomentPost>, CoreError> {
    let post = connection
        .query_row(
            "SELECT id, author_character_id, created_at_ms, body, image_prompt, model, prompt_version
             FROM moments WHERE id = ?1",
            [post_id],
            |row| {
                Ok(MomentPost {
                    id: row.get(0)?,
                    author_character_id: row.get(1)?,
                    created_at_ms: row.get(2)?,
                    body: row.get(3)?,
                    image_prompt: row.get(4)?,
                    model: row.get(5)?,
                    prompt_version: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(post)
}

pub fn get_character_recent_posts(
    connection: &Connection,
    character_id: &str,
    limit: usize,
) -> Result<Vec<MomentPost>, CoreError> {
    let mut stmt = connection.prepare(
        "SELECT id, author_character_id, created_at_ms, body, image_prompt, model, prompt_version
         FROM moments
         WHERE author_character_id = ?1
         ORDER BY created_at_ms DESC
         LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![character_id, limit as i64], |row| {
            Ok(MomentPost {
                id: row.get(0)?,
                author_character_id: row.get(1)?,
                created_at_ms: row.get(2)?,
                body: row.get(3)?,
                image_prompt: row.get(4)?,
                model: row.get(5)?,
                prompt_version: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn insert_reaction(
    connection: &Connection,
    reaction: &MomentReaction,
) -> Result<(), CoreError> {
    insert_reaction_in_transaction(connection, reaction)?;
    bump_revision();
    Ok(())
}

pub(crate) fn insert_reaction_in_transaction(
    connection: &Connection,
    reaction: &MomentReaction,
) -> Result<(), CoreError> {
    let sql = if reaction.kind == "like" {
        "INSERT INTO moment_reactions(id, moment_id, author_character_id, kind, body, reply_to_id, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT DO NOTHING"
    } else {
        "INSERT INTO moment_reactions(id, moment_id, author_character_id, kind, body, reply_to_id, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
    };
    connection.execute(
        sql,
        params![
            reaction.id,
            reaction.moment_id,
            reaction.author_character_id,
            reaction.kind,
            reaction.body,
            reaction.reply_to_id,
            reaction.created_at_ms,
        ],
    )?;
    Ok(())
}

#[cfg(test)]
pub fn update_reaction_body(
    connection: &Connection,
    reaction_id: &str,
    new_body: &str,
) -> Result<(), CoreError> {
    update_reaction_body_in_transaction(connection, reaction_id, new_body)?;
    bump_revision();
    Ok(())
}

pub(crate) fn update_reaction_body_in_transaction(
    connection: &Connection,
    reaction_id: &str,
    new_body: &str,
) -> Result<(), CoreError> {
    connection.execute(
        "UPDATE moment_reactions SET body = ?2 WHERE id = ?1",
        params![reaction_id, new_body],
    )?;
    Ok(())
}

pub fn get_reaction(
    connection: &Connection,
    reaction_id: &str,
) -> Result<Option<MomentReaction>, CoreError> {
    let res = connection
        .query_row(
            "SELECT id, moment_id, author_character_id, kind, body, reply_to_id, created_at_ms
             FROM moment_reactions WHERE id = ?1",
            [reaction_id],
            |row| {
                Ok(MomentReaction {
                    id: row.get(0)?,
                    moment_id: row.get(1)?,
                    author_character_id: row.get(2)?,
                    kind: row.get(3)?,
                    body: row.get(4)?,
                    reply_to_id: row.get(5)?,
                    created_at_ms: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(res)
}

pub fn toggle_user_like(connection: &Connection, moment_id: &str) -> Result<bool, CoreError> {
    let existing_id: Option<String> = connection
        .query_row(
            "SELECT id FROM moment_reactions
             WHERE moment_id = ?1 AND author_character_id IS NULL AND kind = 'like'",
            [moment_id],
            |row| row.get(0),
        )
        .optional()?;

    let liked = if let Some(id) = existing_id {
        connection.execute("DELETE FROM moment_reactions WHERE id = ?1", [id])?;
        false
    } else {
        let id = Uuid::new_v4().to_string();
        let now = now_ms()?;
        connection.execute(
            "INSERT INTO moment_reactions(id, moment_id, author_character_id, kind, body, reply_to_id, created_at_ms)
             VALUES (?1, ?2, NULL, 'like', '', NULL, ?3)",
            params![id, moment_id, now],
        )?;
        true
    };
    bump_revision();
    Ok(liked)
}

pub fn count_moment_comments(connection: &Connection, moment_id: &str) -> Result<usize, CoreError> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(1) FROM moment_reactions WHERE moment_id = ?1 AND kind = 'comment'",
        [moment_id],
        |row| row.get(0),
    )?;
    Ok(count as usize)
}

pub fn get_feed(
    connection: &Connection,
    user_display_name: &str,
) -> Result<Vec<MomentPostView>, CoreError> {
    // 1. Fetch moments (LIMIT 200, DESC) with author character soft-join
    let mut stmt = connection.prepare(
        "SELECT m.id, m.author_character_id, m.created_at_ms, m.body, m.image_prompt, m.model, m.prompt_version,
                c.name, c.card_image_asset_id
         FROM moments m
         LEFT JOIN characters c ON m.author_character_id = c.id
         ORDER BY m.created_at_ms DESC
         LIMIT 200",
    )?;

    struct RawPost {
        id: String,
        author_character_id: Option<String>,
        created_at_ms: i64,
        body: String,
        image_prompt: Option<String>,
        model: Option<String>,
        prompt_version: String,
        char_name: Option<String>,
        char_asset_id: Option<String>,
    }

    let raw_posts = stmt
        .query_map([], |row| {
            Ok(RawPost {
                id: row.get(0)?,
                author_character_id: row.get(1)?,
                created_at_ms: row.get(2)?,
                body: row.get(3)?,
                image_prompt: row.get(4)?,
                model: row.get(5)?,
                prompt_version: row.get(6)?,
                char_name: row.get(7)?,
                char_asset_id: row.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    if raw_posts.is_empty() {
        return Ok(Vec::new());
    }

    // 2. Fetch reactions for these posts
    let mut rx_stmt = connection.prepare(
        "SELECT r.id, r.moment_id, r.author_character_id, r.kind, r.body, r.reply_to_id, r.created_at_ms,
                c.name, c.card_image_asset_id
         FROM moment_reactions r
         LEFT JOIN characters c ON r.author_character_id = c.id
         WHERE r.moment_id IN (SELECT id FROM moments ORDER BY created_at_ms DESC LIMIT 200)
         ORDER BY r.created_at_ms ASC",
    )?;

    struct RawReaction {
        id: String,
        moment_id: String,
        author_character_id: Option<String>,
        kind: String,
        body: String,
        reply_to_id: Option<String>,
        created_at_ms: i64,
        char_name: Option<String>,
        char_asset_id: Option<String>,
    }

    let all_reactions = rx_stmt
        .query_map([], |row| {
            Ok(RawReaction {
                id: row.get(0)?,
                moment_id: row.get(1)?,
                author_character_id: row.get(2)?,
                kind: row.get(3)?,
                body: row.get(4)?,
                reply_to_id: row.get(5)?,
                created_at_ms: row.get(6)?,
                char_name: row.get(7)?,
                char_asset_id: row.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(rx_stmt);

    // Build author name lookup for reactions so reply_to_author_name can be resolved
    let mut reaction_author_names = std::collections::HashMap::new();
    for rx in &all_reactions {
        let name = match &rx.author_character_id {
            Some(_) => rx
                .char_name
                .clone()
                .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
            None => user_display_name.to_owned(),
        };
        reaction_author_names.insert(rx.id.clone(), name);
    }

    // Group reactions by moment_id
    let mut reactions_by_moment: std::collections::HashMap<String, Vec<&RawReaction>> =
        std::collections::HashMap::new();
    for rx in &all_reactions {
        reactions_by_moment
            .entry(rx.moment_id.clone())
            .or_default()
            .push(rx);
    }

    // 3. Assemble views
    let mut views = Vec::with_capacity(raw_posts.len());
    for p in raw_posts {
        let author = match p.author_character_id {
            Some(cid) => MomentAuthorView::Character {
                id: cid,
                name: p
                    .char_name
                    .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
                image_asset_id: p.char_asset_id,
            },
            None => MomentAuthorView::User {
                name: user_display_name.to_owned(),
            },
        };

        let mut likes = Vec::new();
        let mut comments = Vec::new();
        let mut user_liked = false;

        if let Some(rxs) = reactions_by_moment.get(&p.id) {
            for r in rxs {
                let rx_author = match &r.author_character_id {
                    Some(cid) => MomentAuthorView::Character {
                        id: cid.clone(),
                        name: r
                            .char_name
                            .clone()
                            .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
                        image_asset_id: r.char_asset_id.clone(),
                    },
                    None => {
                        if r.kind == "like" {
                            user_liked = true;
                        }
                        MomentAuthorView::User {
                            name: user_display_name.to_owned(),
                        }
                    }
                };

                if r.kind == "like" {
                    likes.push(rx_author);
                } else if r.kind == "comment" {
                    let reply_to_author = r
                        .reply_to_id
                        .as_ref()
                        .and_then(|id| reaction_author_names.get(id))
                        .cloned();

                    comments.push(MomentReactionView {
                        id: r.id.clone(),
                        moment_id: r.moment_id.clone(),
                        author: rx_author,
                        kind: r.kind.clone(),
                        body: r.body.clone(),
                        reply_to_id: r.reply_to_id.clone(),
                        reply_to_author_name: reply_to_author,
                        created_at_ms: r.created_at_ms,
                    });
                }
            }
        }

        let images = load_post_images(connection, &p.id)?;
        views.push(MomentPostView {
            id: p.id,
            author,
            created_at_ms: p.created_at_ms,
            body: p.body,
            image_prompt: p.image_prompt,
            images,
            model: p.model,
            prompt_version: p.prompt_version,
            likes,
            user_liked,
            comments,
        });
    }

    Ok(views)
}

pub fn get_post_view(
    connection: &Connection,
    moment_id: &str,
    user_display_name: &str,
) -> Result<Option<MomentPostView>, CoreError> {
    let mut stmt = connection.prepare(
        "SELECT m.id, m.author_character_id, m.created_at_ms, m.body, m.image_prompt, m.model, m.prompt_version,
                c.name, c.card_image_asset_id
         FROM moments m
         LEFT JOIN characters c ON m.author_character_id = c.id
         WHERE m.id = ?1",
    )?;

    struct RawPost {
        id: String,
        author_character_id: Option<String>,
        created_at_ms: i64,
        body: String,
        image_prompt: Option<String>,
        model: Option<String>,
        prompt_version: String,
        char_name: Option<String>,
        char_asset_id: Option<String>,
    }

    let post_opt = stmt
        .query_row([moment_id], |row| {
            Ok(RawPost {
                id: row.get(0)?,
                author_character_id: row.get(1)?,
                created_at_ms: row.get(2)?,
                body: row.get(3)?,
                image_prompt: row.get(4)?,
                model: row.get(5)?,
                prompt_version: row.get(6)?,
                char_name: row.get(7)?,
                char_asset_id: row.get(8)?,
            })
        })
        .optional()?;
    drop(stmt);

    let Some(p) = post_opt else {
        return Ok(None);
    };

    let mut rx_stmt = connection.prepare(
        "SELECT r.id, r.moment_id, r.author_character_id, r.kind, r.body, r.reply_to_id, r.created_at_ms,
                c.name, c.card_image_asset_id
         FROM moment_reactions r
         LEFT JOIN characters c ON r.author_character_id = c.id
         WHERE r.moment_id = ?1
         ORDER BY r.created_at_ms ASC",
    )?;

    struct RawReaction {
        id: String,
        author_character_id: Option<String>,
        kind: String,
        body: String,
        reply_to_id: Option<String>,
        created_at_ms: i64,
        char_name: Option<String>,
        char_asset_id: Option<String>,
    }

    let reactions = rx_stmt
        .query_map([moment_id], |row| {
            Ok(RawReaction {
                id: row.get(0)?,
                author_character_id: row.get(2)?,
                kind: row.get(3)?,
                body: row.get(4)?,
                reply_to_id: row.get(5)?,
                created_at_ms: row.get(6)?,
                char_name: row.get(7)?,
                char_asset_id: row.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(rx_stmt);

    let mut reaction_author_names = std::collections::HashMap::new();
    for rx in &reactions {
        let name = match &rx.author_character_id {
            Some(_) => rx
                .char_name
                .clone()
                .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
            None => user_display_name.to_owned(),
        };
        reaction_author_names.insert(rx.id.clone(), name);
    }

    let author = match p.author_character_id {
        Some(cid) => MomentAuthorView::Character {
            id: cid,
            name: p
                .char_name
                .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
            image_asset_id: p.char_asset_id,
        },
        None => MomentAuthorView::User {
            name: user_display_name.to_owned(),
        },
    };

    let mut likes = Vec::new();
    let mut comments = Vec::new();
    let mut user_liked = false;

    for r in &reactions {
        let rx_author = match &r.author_character_id {
            Some(cid) => MomentAuthorView::Character {
                id: cid.clone(),
                name: r
                    .char_name
                    .clone()
                    .unwrap_or_else(|| DELETED_CHARACTER_NAME.to_owned()),
                image_asset_id: r.char_asset_id.clone(),
            },
            None => {
                if r.kind == "like" {
                    user_liked = true;
                }
                MomentAuthorView::User {
                    name: user_display_name.to_owned(),
                }
            }
        };

        if r.kind == "like" {
            likes.push(rx_author);
        } else if r.kind == "comment" {
            let reply_to_author = r
                .reply_to_id
                .as_ref()
                .and_then(|id| reaction_author_names.get(id))
                .cloned();

            comments.push(MomentReactionView {
                id: r.id.clone(),
                moment_id: moment_id.to_owned(),
                author: rx_author,
                kind: r.kind.clone(),
                body: r.body.clone(),
                reply_to_id: r.reply_to_id.clone(),
                reply_to_author_name: reply_to_author,
                created_at_ms: r.created_at_ms,
            });
        }
    }

    let images = load_post_images(connection, &p.id)?;
    Ok(Some(MomentPostView {
        id: p.id,
        author,
        created_at_ms: p.created_at_ms,
        body: p.body,
        image_prompt: p.image_prompt,
        images,
        model: p.model,
        prompt_version: p.prompt_version,
        likes,
        user_liked,
        comments,
    }))
}
