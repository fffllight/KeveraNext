use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tokio::{sync::Notify, task::AbortHandle};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[cfg(test)]
use super::storage::insert_post;
use super::{
    domain::{MomentAuthorView, MomentJobStepView, MomentJobView, MomentPost, MomentReaction},
    engine::{ConcurrencyGate, complete_once, resolve_provider},
    parse::{parse_post_reply, parse_reaction_reply, strip_outer_quotes},
    prompts::{
        build_banter_prompt, build_comment_prompt, build_outreach_prompt, build_post_prompt,
        build_reply_prompt,
    },
    settings::{BanterLevel, ImageToolPreset, MomentSettings},
    storage::{
        assets_from_tool_attachments, bump_revision, count_moment_comments,
        get_character_recent_posts, get_reaction, insert_post_with_assets,
        insert_reaction_in_transaction, load_settings, update_reaction_body_in_transaction,
    },
};
use crate::{
    error::CoreError,
    generation::CoreInner,
    storage::{Storage, now_ms},
    tool::{ToolCall, ToolExecution, ToolResult},
};

const MAX_COMMENT_LIMIT_FOR_REPLIES: usize = 20;
const MAX_FINISHED_JOBS_HISTORY: usize = 50;

fn image_seed() -> u32 {
    let bytes = Uuid::new_v4().into_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 1_000_000
}

fn image_warning(code: &str, detail: Option<&str>) -> String {
    match detail.map(str::trim).filter(|detail| !detail.is_empty()) {
        Some(detail) => format!("{code}: {}", detail.chars().take(240).collect::<String>()),
        None => code.to_owned(),
    }
}

fn cleanup_tool_attachments(core: &CoreInner, attachments: &[crate::tool::ToolAttachment]) {
    for attachment in attachments {
        let relative_path = crate::asset::tool_attachment_relative_path(attachment);
        let _ = core.storage.asset_store().delete_file(&relative_path);
    }
}

async fn generate_post_images(
    core: &CoreInner,
    preset: &ImageToolPreset,
    prompt: &str,
    token: CancellationToken,
) -> Result<(Vec<crate::tool::ToolAttachment>, Option<String>), CoreError> {
    let call = ToolCall {
        id: Uuid::new_v4().to_string(),
        name: preset.tool_name.clone(),
        arguments: preset.render_arguments(prompt, image_seed()),
    };
    match core
        .tool_runtime
        .execute_from(&preset.server_id, &call, token)
        .await
    {
        Ok(ToolExecution::Cancelled) => Err(CoreError::cancelled()),
        Ok(ToolExecution::Result(ToolResult::Success { attachments, .. })) => {
            if attachments.is_empty() {
                Ok((
                    Vec::new(),
                    Some(image_warning("picture_none_returned", None)),
                ))
            } else {
                Ok((attachments, None))
            }
        }
        Ok(ToolExecution::Result(ToolResult::Failure { error })) => Ok((
            Vec::new(),
            Some(image_warning("picture_tool_failed", Some(&error.message))),
        )),
        Err(error) => Ok((
            Vec::new(),
            Some(image_warning("picture_tool_failed", Some(&error.message))),
        )),
    }
}

fn uniform_stagger_offset_ms() -> i64 {
    // 240_000 to 960_000 ms (uniform[240s, 960s])
    let u = u64::from_le_bytes(Uuid::new_v4().as_bytes()[0..8].try_into().unwrap());
    let range = 960_000 - 240_000;
    240_000 + (u % (range + 1)) as i64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PostJobPayload {
    pub character_id: String,
    pub audience: Vec<String>,
    pub moment_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReactionsJobPayload {
    pub moment_id: String,
    pub audience: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepliesJobPayload {
    pub moment_id: String,
    pub target_reaction_id: String,
    pub audience: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BanterJobPayload {
    pub moment_id: String,
    pub level: String,
    pub targets: HashMap<String, String>, // character_id -> target_reaction_id
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegenerateJobPayload {
    pub moment_id: String,
    pub target_reaction_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutreachJobPayload {
    pub moment_id: String,
    pub character_id: String,
}

// ---------------- Enqueue Functions ----------------

pub fn enqueue_post_job(
    connection: &Connection,
    character_id: &str,
    audience_ids: &[String],
    settings: &MomentSettings,
    model: &str,
) -> Result<String, CoreError> {
    // Verify author character exists
    let author_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
        [character_id],
        |row| row.get(0),
    )?;
    if !author_exists {
        return Err(CoreError::not_found("Author character not found"));
    }

    // Filter audience to existing characters, excluding the author.
    // If audience_ids is empty, default to all other existing characters.
    let target_audience: Vec<String> = if audience_ids.is_empty() {
        let mut stmt = connection
            .prepare("SELECT id FROM characters WHERE id != ?1 ORDER BY created_at_ms ASC")?;
        let rows = stmt.query_map([character_id], |row| row.get::<_, String>(0))?;
        rows.filter_map(Result::ok).collect()
    } else {
        audience_ids.to_vec()
    };

    let mut valid_audience = Vec::new();
    for aud_id in &target_audience {
        if aud_id == character_id {
            continue;
        }
        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
            [aud_id],
            |row| row.get(0),
        )?;
        if exists && !valid_audience.contains(aud_id) {
            valid_audience.push(aud_id.clone());
        }
    }

    let job_id = Uuid::new_v4().to_string();
    let moment_id = Uuid::new_v4().to_string();
    let now = now_ms()?;

    let payload = PostJobPayload {
        character_id: character_id.to_owned(),
        audience: valid_audience.clone(),
        moment_id,
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'post', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    // Step 1: author post (immediate)
    tx.execute(
        "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
         VALUES (?1, ?2, 'post', 'pending', ?3, NULL, NULL)",
        params![job_id, character_id, now],
    )?;

    // Subsequent audience comment steps
    for (idx, aud_id) in valid_audience.iter().enumerate() {
        let not_before = if settings.stagger_enabled && valid_audience.len() > 2 {
            if idx < 2 {
                now
            } else {
                now + uniform_stagger_offset_ms()
            }
        } else {
            now
        };

        tx.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
             VALUES (?1, ?2, 'comment', 'pending', ?3, NULL, NULL)",
            params![job_id, aud_id, not_before],
        )?;
    }

    tx.commit()?;
    bump_revision();
    Ok(job_id)
}

pub fn enqueue_reactions_job(
    connection: &Connection,
    moment_id: &str,
    audience_ids: &[String],
    settings: &MomentSettings,
    model: &str,
) -> Result<String, CoreError> {
    let moment_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM moments WHERE id = ?1)",
        [moment_id],
        |row| row.get(0),
    )?;
    if !moment_exists {
        return Err(CoreError::not_found("Moment not found"));
    }

    let mut valid_audience = Vec::new();
    for aud_id in audience_ids {
        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
            [aud_id],
            |row| row.get(0),
        )?;
        if exists && !valid_audience.contains(aud_id) {
            valid_audience.push(aud_id.clone());
        }
    }
    if valid_audience.is_empty() {
        return Err(CoreError::invalid_input(
            "No valid audience characters selected",
        ));
    }

    let job_id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let payload = ReactionsJobPayload {
        moment_id: moment_id.to_owned(),
        audience: valid_audience.clone(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'reactions', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    for (idx, aud_id) in valid_audience.iter().enumerate() {
        let not_before = if settings.stagger_enabled && valid_audience.len() > 2 {
            if idx < 2 {
                now
            } else {
                now + uniform_stagger_offset_ms()
            }
        } else {
            now
        };

        tx.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
             VALUES (?1, ?2, 'comment', 'pending', ?3, NULL, NULL)",
            params![job_id, aud_id, not_before],
        )?;
    }

    tx.commit()?;
    bump_revision();
    Ok(job_id)
}

pub fn enqueue_replies_job(
    connection: &Connection,
    moment_id: &str,
    target_user_reaction_id: &str,
    reply_to_id: Option<&str>,
    settings: &MomentSettings,
    model: &str,
) -> Result<Option<String>, CoreError> {
    if !settings.auto_reply {
        return Ok(None);
    }

    let total_comments = count_moment_comments(connection, moment_id)?;
    if total_comments >= MAX_COMMENT_LIMIT_FOR_REPLIES {
        return Ok(None);
    }

    let mut responders: Vec<String> = Vec::new();

    // Priority 1: Author of the comment being replied to (if any and is a character)
    if let Some(target_id) = reply_to_id {
        let replied_author: Option<Option<String>> = connection
            .query_row(
                "SELECT author_character_id FROM moment_reactions WHERE id = ?1",
                [target_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(Some(char_id)) = replied_author {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [&char_id],
                |row| row.get(0),
            )?;
            if exists && !responders.contains(&char_id) {
                responders.push(char_id);
            }
        }
    }

    // Priority 2: Post author (if post author is a character)
    if responders.len() < 2 {
        let post_author: Option<Option<String>> = connection
            .query_row(
                "SELECT author_character_id FROM moments WHERE id = ?1",
                [moment_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(Some(char_id)) = post_author {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [&char_id],
                |row| row.get(0),
            )?;
            if exists && !responders.contains(&char_id) {
                responders.push(char_id);
            }
        }
    }

    if responders.is_empty() {
        return Ok(None);
    }

    let job_id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let payload = RepliesJobPayload {
        moment_id: moment_id.to_owned(),
        target_reaction_id: target_user_reaction_id.to_owned(),
        audience: responders.clone(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'replies', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    for char_id in &responders {
        tx.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
             VALUES (?1, ?2, 'reply', 'pending', ?3, NULL, NULL)",
            params![job_id, char_id, now],
        )?;
    }

    tx.commit()?;
    bump_revision();
    Ok(Some(job_id))
}

pub fn enqueue_banter_job(
    connection: &Connection,
    moment_id: &str,
    settings: &MomentSettings,
    model: &str,
) -> Result<String, CoreError> {
    if settings.banter_level == BanterLevel::Off {
        return Err(CoreError::invalid_input("Banter is turned off in settings"));
    }

    // 1. Fetch all existing comments for this moment
    let mut stmt = connection.prepare(
        "SELECT id, author_character_id, reply_to_id, created_at_ms
         FROM moment_reactions
         WHERE moment_id = ?1 AND kind = 'comment'
         ORDER BY created_at_ms ASC",
    )?;

    struct ExistingComment {
        id: String,
        author_character_id: Option<String>,
        reply_to_id: Option<String>,
        created_at_ms: i64,
    }

    let comments = stmt
        .query_map([moment_id], |row| {
            Ok(ExistingComment {
                id: row.get(0)?,
                author_character_id: row.get(1)?,
                reply_to_id: row.get(2)?,
                created_at_ms: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    if comments.is_empty() {
        return Err(CoreError::invalid_input(
            "Cannot banter without existing comments on this post",
        ));
    }

    // 2. Extract participating characters (who commented, excluding user) and verify they still exist
    let mut participants = Vec::new();
    for c in &comments {
        if let Some(cid) = &c.author_character_id {
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
                [cid],
                |row| row.get(0),
            )?;
            if exists && !participants.contains(cid) {
                participants.push(cid.clone());
            }
        }
    }

    if participants.is_empty() {
        return Err(CoreError::invalid_input(
            "No active character comments found on this post to banter with",
        ));
    }

    let max_turns = match settings.banter_level {
        BanterLevel::Off => 0,
        BanterLevel::Normal => 3,
        BanterLevel::Lively => 5,
    };

    // Pre-schedule targets:
    // speaker -> target_reaction_id
    let mut targets: HashMap<String, String> = HashMap::new();
    let mut replied_to_ids: Vec<String> = comments
        .iter()
        .filter_map(|c| c.reply_to_id.clone())
        .collect();

    let turns = participants.iter().take(max_turns);
    for speaker in turns {
        // Score comments not authored by speaker
        let mut best_target: Option<(&ExistingComment, i64)> = None;
        for cand in &comments {
            if cand.author_character_id.as_deref() == Some(speaker) {
                continue;
            }
            let mut score = 0i64;
            if cand.author_character_id.is_none() {
                score += 2; // User comment +2
            }
            if !replied_to_ids.contains(&cand.id) {
                score += 1; // Unreplied +1
            }

            match best_target {
                None => best_target = Some((cand, score)),
                Some((_, best_score)) if score > best_score => {
                    best_target = Some((cand, score));
                }
                Some((prev, best_score)) if score == best_score => {
                    if cand.created_at_ms >= prev.created_at_ms {
                        best_target = Some((cand, score));
                    }
                }
                _ => {}
            }
        }

        if let Some((target, _)) = best_target {
            targets.insert(speaker.clone(), target.id.clone());
            replied_to_ids.push(target.id.clone());
        }
    }

    if targets.is_empty() {
        return Err(CoreError::invalid_input(
            "No banter targets could be scheduled",
        ));
    }

    let job_id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let payload = BanterJobPayload {
        moment_id: moment_id.to_owned(),
        level: format!("{:?}", settings.banter_level).to_lowercase(),
        targets: targets.clone(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'banter', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    for speaker in targets.keys() {
        tx.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
             VALUES (?1, ?2, 'banter', 'pending', ?3, NULL, NULL)",
            params![job_id, speaker, now],
        )?;
    }

    tx.commit()?;
    bump_revision();
    Ok(job_id)
}

pub fn enqueue_regenerate_job(
    connection: &Connection,
    target_reaction_id: &str,
    _settings: &MomentSettings,
    model: &str,
) -> Result<String, CoreError> {
    let rx = get_reaction(connection, target_reaction_id)?
        .ok_or_else(|| CoreError::not_found("Comment reaction not found"))?;
    if rx.kind != "comment" {
        return Err(CoreError::invalid_input(
            "Only comment reactions can be regenerated",
        ));
    }

    let char_id = rx
        .author_character_id
        .ok_or_else(|| CoreError::invalid_input("Cannot regenerate user reaction"))?;

    let char_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
        [&char_id],
        |row| row.get(0),
    )?;
    if !char_exists {
        return Err(CoreError::not_found("Reaction author character not found"));
    }

    let job_id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let payload = RegenerateJobPayload {
        moment_id: rx.moment_id.clone(),
        target_reaction_id: target_reaction_id.to_owned(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'regenerate', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    tx.execute(
        "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
         VALUES (?1, ?2, 'regenerate', 'pending', ?3, NULL, NULL)",
        params![job_id, char_id, now],
    )?;

    tx.commit()?;
    bump_revision();
    Ok(job_id)
}

pub fn enqueue_outreach_job(
    connection: &Connection,
    moment_id: &str,
    character_id: &str,
    _settings: &MomentSettings,
    model: &str,
) -> Result<String, CoreError> {
    let moment_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM moments WHERE id = ?1)",
        [moment_id],
        |row| row.get(0),
    )?;
    if !moment_exists {
        return Err(CoreError::not_found("Moment not found"));
    }

    let char_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)",
        [character_id],
        |row| row.get(0),
    )?;
    if !char_exists {
        return Err(CoreError::not_found("Character not found"));
    }

    let job_id = Uuid::new_v4().to_string();
    let now = now_ms()?;
    let payload = OutreachJobPayload {
        moment_id: moment_id.to_owned(),
        character_id: character_id.to_owned(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| CoreError::internal(format!("Failed to serialize payload: {e}")))?;

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO moment_jobs(id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms)
         VALUES (?1, 'outreach', 'queued', ?2, ?3, NULL, ?4, NULL)",
        params![job_id, payload_json, model, now],
    )?;

    tx.execute(
        "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms, outcome_json, error)
         VALUES (?1, ?2, 'outreach', 'pending', ?3, NULL, NULL)",
        params![job_id, character_id, now],
    )?;

    tx.commit()?;
    bump_revision();
    Ok(job_id)
}

// ---------------- Job Lifecycle & Pruning ----------------

pub fn cancel_job(
    connection: &Connection,
    job_id: &str,
    cancellations: &Mutex<HashMap<String, CancellationToken>>,
) -> Result<bool, CoreError> {
    let state: Option<String> = connection
        .query_row(
            "SELECT state FROM moment_jobs WHERE id = ?1",
            [job_id],
            |row| row.get(0),
        )
        .optional()?;

    let Some(st) = state else {
        return Ok(false);
    };

    if st != "queued" && st != "running" {
        return Ok(false);
    }

    if let Ok(mut map) = cancellations.lock()
        && let Some(token) = map.remove(job_id)
    {
        token.cancel();
    }

    let now = now_ms()?;
    connection.execute(
        "UPDATE moment_jobs SET state = 'cancelled', finished_at_ms = ?2 WHERE id = ?1",
        params![job_id, now],
    )?;
    connection.execute(
        "UPDATE moment_job_steps SET state = 'cancelled' WHERE job_id = ?1 AND state IN ('pending', 'running')",
        [job_id],
    )?;

    bump_revision();
    Ok(true)
}

pub fn retry_job(connection: &Connection, job_id: &str) -> Result<bool, CoreError> {
    let state: Option<String> = connection
        .query_row(
            "SELECT state FROM moment_jobs WHERE id = ?1",
            [job_id],
            |row| row.get(0),
        )
        .optional()?;

    let Some(st) = state else {
        return Ok(false);
    };

    // ONLY failed jobs can be retried (partial cannot be retried according to rules)
    if st != "failed" {
        return Ok(false);
    }

    let tx = connection.unchecked_transaction()?;
    tx.execute(
        "UPDATE moment_job_steps SET state = 'pending', error = NULL WHERE job_id = ?1 AND state = 'failed'",
        [job_id],
    )?;
    tx.execute(
        "UPDATE moment_jobs SET state = 'queued', error = NULL, finished_at_ms = NULL WHERE id = ?1",
        [job_id],
    )?;
    tx.commit()?;

    bump_revision();
    Ok(true)
}

pub fn prune_finished_jobs(connection: &Connection) -> Result<(), CoreError> {
    let mut stmt = connection.prepare(
        "SELECT id FROM moment_jobs
         WHERE state IN ('done', 'partial', 'failed', 'cancelled')
         ORDER BY finished_at_ms DESC, created_at_ms DESC
         LIMIT -1 OFFSET ?1",
    )?;
    let old_ids = stmt
        .query_map([MAX_FINISHED_JOBS_HISTORY as i64], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    if !old_ids.is_empty() {
        let tx = connection.unchecked_transaction()?;
        for id in old_ids {
            tx.execute("DELETE FROM moment_jobs WHERE id = ?1", [id])?;
        }
        tx.commit()?;
    }
    Ok(())
}

pub fn recover_running_steps_on_restart(connection: &Connection) -> Result<(), CoreError> {
    connection.execute(
        "UPDATE moment_job_steps SET state = 'pending' WHERE state = 'running'",
        [],
    )?;
    Ok(())
}

pub fn list_jobs(connection: &Connection) -> Result<Vec<MomentJobView>, CoreError> {
    let mut stmt = connection.prepare(
        "SELECT id, kind, state, payload_json, model, error, created_at_ms, finished_at_ms
         FROM moment_jobs
         ORDER BY created_at_ms DESC
         LIMIT 100",
    )?;

    struct RawJob {
        id: String,
        kind: String,
        state: String,
        payload_json: String,
        model: Option<String>,
        error: Option<String>,
        created_at_ms: i64,
        finished_at_ms: Option<i64>,
    }

    let raw_jobs = stmt
        .query_map([], |row| {
            Ok(RawJob {
                id: row.get(0)?,
                kind: row.get(1)?,
                state: row.get(2)?,
                payload_json: row.get(3)?,
                model: row.get(4)?,
                error: row.get(5)?,
                created_at_ms: row.get(6)?,
                finished_at_ms: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut step_stmt = connection.prepare(
        "SELECT s.job_id, s.character_id, s.action, s.state, s.not_before_ms, s.outcome_json, s.error,
                c.name
         FROM moment_job_steps s
         LEFT JOIN characters c ON s.character_id = c.id
         ORDER BY s.not_before_ms ASC",
    )?;

    let all_steps = step_stmt
        .query_map([], |row| {
            Ok(MomentJobStepView {
                job_id: row.get(0)?,
                character_id: row.get(1)?,
                action: row.get(2)?,
                state: row.get(3)?,
                not_before_ms: row.get(4)?,
                outcome_json: row.get(5)?,
                error: row.get(6)?,
                character_name: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(step_stmt);

    let mut steps_by_job: HashMap<String, Vec<MomentJobStepView>> = HashMap::new();
    for s in all_steps {
        steps_by_job.entry(s.job_id.clone()).or_default().push(s);
    }

    let mut job_views = Vec::with_capacity(raw_jobs.len());
    for j in raw_jobs {
        let steps = steps_by_job.remove(&j.id).unwrap_or_default();
        let total = steps.len();
        let answered = steps.iter().filter(|s| s.state == "answered").count();
        let failed = steps.iter().filter(|s| s.state == "failed").count();

        job_views.push(MomentJobView {
            id: j.id,
            kind: j.kind,
            state: j.state,
            payload_json: j.payload_json,
            model: j.model,
            error: j.error,
            created_at_ms: j.created_at_ms,
            finished_at_ms: j.finished_at_ms,
            steps,
            completed_steps: answered as u32,
            total_steps: total as u32,
            failed_steps: failed as u32,
        });
    }

    Ok(job_views)
}

// ---------------- Moment Runner ----------------

struct PendingCandidate {
    job_id: String,
    character_id: String,
    action: String,
    not_before_ms: i64,
    kind: String,
    payload_json: String,
}

fn find_next_pending_step(storage: &Storage) -> Option<PendingCandidate> {
    let conn = storage.lock().ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT s.job_id, s.character_id, s.action, s.not_before_ms,
                    j.kind, j.payload_json
             FROM moment_job_steps s
             JOIN moment_jobs j ON s.job_id = j.id
             WHERE j.state IN ('queued', 'running')
               AND s.state = 'pending'
               AND NOT (
                 s.action != 'post'
                 AND EXISTS (
                   SELECT 1 FROM moment_job_steps s2
                   WHERE s2.job_id = s.job_id AND s2.action = 'post' AND s2.state != 'answered'
                 )
               )
             ORDER BY (CASE s.action WHEN 'post' THEN 0 ELSE 1 END) ASC, s.not_before_ms ASC
             LIMIT 1",
        )
        .ok()?;

    stmt.query_row([], |row| {
        Ok(PendingCandidate {
            job_id: row.get(0)?,
            character_id: row.get(1)?,
            action: row.get(2)?,
            not_before_ms: row.get(3)?,
            kind: row.get(4)?,
            payload_json: row.get(5)?,
        })
    })
    .optional()
    .unwrap_or(None)
}

fn try_claim_step(storage: &Storage, job_id: &str, character_id: &str) -> Result<bool, CoreError> {
    let conn = storage.lock()?;
    let tx = conn.unchecked_transaction()?;

    let updated = tx.execute(
        "UPDATE moment_job_steps SET state = 'running'
         WHERE job_id = ?1 AND character_id = ?2 AND state = 'pending'
           AND EXISTS (
             SELECT 1 FROM moment_jobs
             WHERE id = ?1 AND state IN ('queued', 'running')
           )",
        params![job_id, character_id],
    )?;

    if updated > 0 {
        tx.execute(
            "UPDATE moment_jobs SET state = 'running' WHERE id = ?1 AND state = 'queued'",
            params![job_id],
        )?;
        tx.commit()?;
        bump_revision();
        Ok(true)
    } else {
        Ok(false)
    }
}

pub struct MomentRunner {
    core: Arc<CoreInner>,
    gate: Arc<ConcurrencyGate>,
    notify: Arc<Notify>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    step_aborts: Arc<Mutex<HashMap<(String, String), AbortHandle>>>,
    loop_abort: Mutex<Option<AbortHandle>>,
    started: AtomicBool,
    shutdown: AtomicBool,
}

impl MomentRunner {
    pub fn new(core: Arc<CoreInner>) -> Self {
        Self {
            core,
            gate: Arc::new(ConcurrencyGate::new()),
            notify: Arc::new(Notify::new()),
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            step_aborts: Arc::new(Mutex::new(HashMap::new())),
            loop_abort: Mutex::new(None),
            started: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
        }
    }

    pub fn notify(&self) {
        self.notify.notify_waiters();
    }

    pub fn cancel(&self, job_id: &str) -> Result<bool, CoreError> {
        let conn = self.core.storage.lock()?;
        cancel_job(&conn, job_id, &self.cancellations)
    }

    pub fn retry(&self, job_id: &str) -> Result<bool, CoreError> {
        let conn = self.core.storage.lock()?;
        let res = retry_job(&conn, job_id)?;
        if res {
            self.notify();
        }
        Ok(res)
    }

    pub fn start(self: &Arc<Self>) {
        if self
            .started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let this = Arc::clone(self);
        let task = self.core.async_handle().spawn(async move {
            this.run_loop().await;
        });
        if let Ok(mut slot) = self.loop_abort.lock() {
            *slot = Some(task.abort_handle());
        } else {
            task.abort();
        }
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.notify();
        if let Ok(mut cancellations) = self.cancellations.lock() {
            for cancellation in cancellations.values() {
                cancellation.cancel();
            }
            cancellations.clear();
        }
        if let Ok(mut tasks) = self.step_aborts.lock() {
            for task in tasks.values() {
                task.abort();
            }
            tasks.clear();
        }
        if let Ok(mut task) = self.loop_abort.lock()
            && let Some(task) = task.take()
        {
            task.abort();
        }
    }

    async fn run_loop(&self) {
        // Startup recovery
        if let Ok(conn) = self.core.storage.lock() {
            let _ = recover_running_steps_on_restart(&conn);
        }

        while !self.shutdown.load(Ordering::SeqCst) {
            let now = match now_ms() {
                Ok(t) => t,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            };

            let settings = self
                .core
                .storage
                .lock()
                .ok()
                .and_then(|c| load_settings(&c).ok())
                .unwrap_or_default();

            let concurrency_limit = settings.concurrency as usize;

            // Check next due step (synchronous, drops lock immediately)
            let step = match find_next_pending_step(&self.core.storage) {
                Some(s) => s,
                None => {
                    // No pending steps at all. Wait for notify.
                    tokio::select! {
                        _ = self.notify.notified() => {},
                        _ = tokio::time::sleep(Duration::from_secs(10)) => {},
                    }
                    continue;
                }
            };

            if step.not_before_ms > now {
                // Next step is not yet due. Sleep until it's due or notify.
                let wait_duration =
                    Duration::from_millis((step.not_before_ms - now).min(30_000) as u64);
                tokio::select! {
                    _ = self.notify.notified() => {},
                    _ = tokio::time::sleep(wait_duration) => {},
                }
                continue;
            }

            // Step is due now. Try to acquire concurrency permit.
            let permit = match self.gate.try_acquire(concurrency_limit) {
                Some(p) => p,
                None => {
                    // Saturated concurrency. Sleep briefly or wait for notify.
                    tokio::select! {
                        _ = self.notify.notified() => {},
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {},
                    }
                    continue;
                }
            };

            let activity = match self.core.reserve_background_operation() {
                Ok(Some(activity)) => activity,
                Ok(None) | Err(_) => {
                    drop(permit);
                    tokio::select! {
                        _ = self.notify.notified() => {},
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {},
                    }
                    continue;
                }
            };
            if self.shutdown.load(Ordering::SeqCst) {
                drop(activity);
                drop(permit);
                continue;
            }

            // Publish cancellation before claiming so cancel_job can always
            // stop a step once its database state becomes running.
            let token = {
                let Ok(mut map) = self.cancellations.lock() else {
                    continue;
                };
                if self.shutdown.load(Ordering::SeqCst) {
                    continue;
                }
                map.entry(step.job_id.clone()).or_default().clone()
            };

            // Claim step in DB (synchronous, drops lock immediately)
            match try_claim_step(&self.core.storage, &step.job_id, &step.character_id) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::error!(
                        job_id = %step.job_id,
                        character_id = %step.character_id,
                        operation = "moment_step_claim",
                        ?error,
                        "failed to claim Moment step"
                    );
                    continue;
                }
            }

            // Spawn execution
            let runner_core = Arc::clone(&self.core);
            let runner_notify = Arc::clone(&self.notify);
            let runner_cancellations = Arc::clone(&self.cancellations);
            let runner_step_aborts = Arc::clone(&self.step_aborts);
            let job_id = step.job_id;
            let character_id = step.character_id;
            let action = step.action;
            let kind = step.kind;
            let payload_json = step.payload_json;
            let task_key = (job_id.clone(), character_id.clone());
            let cleanup_key = task_key.clone();
            let (start_sender, start_receiver) = tokio::sync::oneshot::channel();

            let task = self.core.async_handle().spawn(async move {
                if start_receiver.await.is_err() {
                    return;
                }
                let _activity = activity;
                let _permit = permit;
                let step_result = execute_step(
                    &runner_core,
                    &job_id,
                    &character_id,
                    &action,
                    &kind,
                    &payload_json,
                    token,
                )
                .await;

                if let Err(error) = finish_step(
                    &runner_core,
                    &runner_cancellations,
                    &job_id,
                    &character_id,
                    &action,
                    step_result,
                ) {
                    tracing::error!(
                        job_id,
                        character_id,
                        action,
                        ?error,
                        "failed to persist moment step result"
                    );
                }
                runner_notify.notify_waiters();
                if let Ok(mut tasks) = runner_step_aborts.lock() {
                    tasks.remove(&cleanup_key);
                }
            });
            if let Ok(mut tasks) = self.step_aborts.lock() {
                if self.shutdown.load(Ordering::SeqCst) {
                    task.abort();
                } else {
                    tasks.insert(task_key, task.abort_handle());
                    let _ = start_sender.send(());
                }
            } else {
                task.abort();
            }
        }
    }
}

fn ensure_step_active(
    connection: &Connection,
    job_id: &str,
    token: &CancellationToken,
) -> Result<(), CoreError> {
    if token.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    let active: bool = connection.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM moment_jobs
           WHERE id = ?1 AND state IN ('queued', 'running')
         )",
        [job_id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(CoreError::cancelled())
    }
}

fn reconcile_job_terminal_state(connection: &Connection, job_id: &str) -> Result<bool, CoreError> {
    let mut statement =
        connection.prepare("SELECT action, state FROM moment_job_steps WHERE job_id = ?1")?;
    let steps = statement
        .query_map([job_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let all_terminal = steps
        .iter()
        .all(|(_, state)| state == "answered" || state == "failed" || state == "cancelled");
    if !all_terminal {
        return Ok(false);
    }

    let core_failed = steps
        .iter()
        .any(|(action, state)| (action == "post" || action == "outreach") && state == "failed");
    let any_failed = steps.iter().any(|(_, state)| state == "failed");
    let all_failed = steps.iter().all(|(_, state)| state == "failed");
    let all_cancelled = steps.iter().all(|(_, state)| state == "cancelled");
    let final_state = if all_cancelled {
        "cancelled"
    } else if core_failed || all_failed {
        "failed"
    } else if any_failed {
        "partial"
    } else {
        "done"
    };
    connection.execute(
        "UPDATE moment_jobs
         SET state = ?2, finished_at_ms = ?3
         WHERE id = ?1 AND state != 'cancelled'",
        params![job_id, final_state, now_ms()?],
    )?;
    Ok(true)
}

fn persist_answered_step(
    connection: &Connection,
    job_id: &str,
    character_id: &str,
    outcome_json: &str,
) -> Result<(), CoreError> {
    let updated = connection.execute(
        "UPDATE moment_job_steps
         SET state = 'answered', outcome_json = ?3, error = NULL
         WHERE job_id = ?1 AND character_id = ?2 AND state = 'running'",
        params![job_id, character_id, outcome_json],
    )?;
    if updated != 1 {
        return Err(CoreError::cancelled());
    }
    reconcile_job_terminal_state(connection, job_id)?;
    Ok(())
}

async fn execute_step(
    core: &Arc<CoreInner>,
    job_id: &str,
    character_id: &str,
    action: &str,
    _kind: &str,
    payload_json: &str,
    token: CancellationToken,
) -> Result<String, CoreError> {
    if token.is_cancelled() {
        return Err(CoreError::cancelled());
    }
    let settings = {
        let conn = core.storage.lock()?;
        load_settings(&conn)?
    };

    let (provider, model_label) = resolve_provider(core, settings.model_preset.as_ref())?;

    // Verify character still exists
    let character = {
        let conn = core.storage.lock()?;
        let char_opt: Option<(String, String)> = conn
            .query_row(
                "SELECT name, definition FROM characters WHERE id = ?1",
                [character_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match char_opt {
            Some(c) => c,
            None => {
                return Err(CoreError::not_found(format!(
                    "Character {character_id} not found"
                )));
            }
        }
    };

    let (char_name, char_def) = character;

    match action {
        "post" => {
            let payload: PostJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            // Replay protection: if post already exists in database, succeed immediately
            let existing_post = {
                let conn = core.storage.lock()?;
                super::storage::get_post(&conn, &payload.moment_id)?
            };
            if let Some(post) = existing_post {
                let outcome = serde_json::json!({ "body": post.body }).to_string();
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
                bump_revision();
                return Ok(outcome);
            }

            let recent_posts = {
                let conn = core.storage.lock()?;
                get_character_recent_posts(&conn, character_id, 5)?
            };

            let (sys, usr) = build_post_prompt(
                &char_name,
                &char_def,
                &recent_posts,
                &settings.user_display_name,
                Some(&settings.post_prompt),
            );

            let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
            let (body, image_prompt) = parse_post_reply(&raw)?;

            let (attachments, picture_warning) = match (&settings.image_tool, &image_prompt) {
                (Some(preset), Some(prompt)) if !prompt.trim().is_empty() => {
                    generate_post_images(core, preset, prompt.trim(), token.clone()).await?
                }
                (Some(_), _) => (Vec::new(), Some(image_warning("picture_no_prompt", None))),
                (None, _) => (Vec::new(), None),
            };
            let assets = match assets_from_tool_attachments(&attachments) {
                Ok(assets) => assets,
                Err(error) => {
                    cleanup_tool_attachments(core, &attachments);
                    return Err(error);
                }
            };

            let now = match now_ms() {
                Ok(now) => now,
                Err(error) => {
                    cleanup_tool_attachments(core, &attachments);
                    return Err(error);
                }
            };
            let post = MomentPost {
                id: payload.moment_id.clone(),
                author_character_id: Some(character_id.to_owned()),
                created_at_ms: now,
                body,
                image_prompt,
                model: Some(model_label),
                prompt_version: "moment-v1".to_owned(),
            };

            let outcome = serde_json::json!({
                "body": post.body,
                "image_count": attachments.len(),
                "image_warning": picture_warning,
            })
            .to_string();
            let persist_result = (|| {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                insert_post_with_assets(&tx, &post, &assets)?;
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
                Ok::<(), CoreError>(())
            })();
            if let Err(error) = persist_result {
                cleanup_tool_attachments(core, &attachments);
                return Err(error);
            }
            bump_revision();

            Ok(outcome)
        }
        "comment" => {
            let moment_id = if let Ok(p) = serde_json::from_str::<PostJobPayload>(payload_json) {
                p.moment_id
            } else if let Ok(p) = serde_json::from_str::<ReactionsJobPayload>(payload_json) {
                p.moment_id
            } else {
                return Err(CoreError::invalid_input("Invalid comment payload"));
            };

            let (post_view, comments) = {
                let conn = core.storage.lock()?;
                let pv =
                    super::storage::get_post_view(&conn, &moment_id, &settings.user_display_name)?
                        .ok_or_else(|| CoreError::not_found("Moment not found"))?;
                let cmts = pv.comments.clone();
                (pv, cmts)
            };

            let (sys, usr) = build_comment_prompt(
                &char_name,
                &char_def,
                &post_view,
                &comments,
                &settings.user_display_name,
                Some(&settings.comment_prompt),
            );

            let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
            let draft = parse_reaction_reply(&raw)?;

            let now = now_ms()?;
            let rx_like = draft.like.then(|| MomentReaction {
                id: Uuid::new_v4().to_string(),
                moment_id: moment_id.clone(),
                author_character_id: Some(character_id.to_owned()),
                kind: "like".to_owned(),
                body: String::new(),
                reply_to_id: None,
                created_at_ms: now,
            });
            let rx_comment = draft.comment.clone().map(|comment_body| MomentReaction {
                id: Uuid::new_v4().to_string(),
                moment_id: moment_id.clone(),
                author_character_id: Some(character_id.to_owned()),
                kind: "comment".to_owned(),
                body: comment_body,
                reply_to_id: None,
                created_at_ms: now + 1,
            });
            let outcome = serde_json::json!({
                "liked": draft.like,
                "comment": draft.comment,
            })
            .to_string();
            {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                if let Some(reaction) = rx_like.as_ref() {
                    insert_reaction_in_transaction(&tx, reaction)?;
                }
                if let Some(reaction) = rx_comment.as_ref() {
                    insert_reaction_in_transaction(&tx, reaction)?;
                }
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
            }
            bump_revision();

            Ok(outcome)
        }
        "reply" => {
            let payload: RepliesJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let (post_view, target_reaction) = {
                let conn = core.storage.lock()?;
                let pv = super::storage::get_post_view(
                    &conn,
                    &payload.moment_id,
                    &settings.user_display_name,
                )?
                .ok_or_else(|| CoreError::not_found("Moment not found"))?;
                let target = pv
                    .comments
                    .iter()
                    .find(|c| c.id == payload.target_reaction_id)
                    .cloned()
                    .ok_or_else(|| CoreError::not_found("Target comment not found"))?;
                (pv, target)
            };

            let (sys, usr) = build_reply_prompt(
                &char_name,
                &char_def,
                &post_view,
                &target_reaction,
                &settings.user_display_name,
                Some(&settings.reply_prompt),
            );

            let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
            let reply_text = strip_outer_quotes(&raw);
            if reply_text.is_empty() {
                return Err(CoreError::protocol("Empty reply response"));
            }

            let now = now_ms()?;
            let rx = MomentReaction {
                id: Uuid::new_v4().to_string(),
                moment_id: payload.moment_id,
                author_character_id: Some(character_id.to_owned()),
                kind: "comment".to_owned(),
                body: reply_text.clone(),
                reply_to_id: Some(payload.target_reaction_id),
                created_at_ms: now,
            };
            let outcome = serde_json::json!({ "comment": reply_text }).to_string();
            {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                insert_reaction_in_transaction(&tx, &rx)?;
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
            }
            bump_revision();

            Ok(outcome)
        }
        "banter" => {
            let payload: BanterJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let target_comment_id = payload.targets.get(character_id).ok_or_else(|| {
                CoreError::invalid_input("No target comment for this banter speaker")
            })?;

            let (post_view, target_reaction) = {
                let conn = core.storage.lock()?;
                let pv = super::storage::get_post_view(
                    &conn,
                    &payload.moment_id,
                    &settings.user_display_name,
                )?
                .ok_or_else(|| CoreError::not_found("Moment not found"))?;
                let target = pv
                    .comments
                    .iter()
                    .find(|c| c.id == *target_comment_id)
                    .cloned()
                    .ok_or_else(|| CoreError::not_found("Target comment not found"))?;
                (pv, target)
            };

            let (sys, usr) = build_banter_prompt(
                &char_name,
                &char_def,
                &post_view,
                &target_reaction,
                &settings.user_display_name,
                Some(&settings.reply_prompt),
            );

            let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
            let banter_text = strip_outer_quotes(&raw);
            if banter_text.is_empty() {
                return Err(CoreError::protocol("Empty banter response"));
            }

            let now = now_ms()?;
            let rx = MomentReaction {
                id: Uuid::new_v4().to_string(),
                moment_id: payload.moment_id,
                author_character_id: Some(character_id.to_owned()),
                kind: "comment".to_owned(),
                body: banter_text.clone(),
                reply_to_id: Some(target_comment_id.clone()),
                created_at_ms: now,
            };
            let outcome = serde_json::json!({ "comment": banter_text }).to_string();
            {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                insert_reaction_in_transaction(&tx, &rx)?;
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
            }
            bump_revision();

            Ok(outcome)
        }
        "regenerate" => {
            let payload: RegenerateJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let (post_view, existing_reaction) = {
                let conn = core.storage.lock()?;
                let pv = super::storage::get_post_view(
                    &conn,
                    &payload.moment_id,
                    &settings.user_display_name,
                )?
                .ok_or_else(|| CoreError::not_found("Moment not found"))?;
                let existing = pv
                    .comments
                    .iter()
                    .find(|c| c.id == payload.target_reaction_id)
                    .cloned()
                    .ok_or_else(|| CoreError::not_found("Comment not found"))?;
                (pv, existing)
            };

            let raw = if let Some(reply_to) = &existing_reaction.reply_to_id {
                let target_comment = post_view
                    .comments
                    .iter()
                    .find(|c| &c.id == reply_to)
                    .cloned();
                if let Some(target) = target_comment {
                    let (sys, usr) = build_reply_prompt(
                        &char_name,
                        &char_def,
                        &post_view,
                        &target,
                        &settings.user_display_name,
                        Some(&settings.reply_prompt),
                    );
                    complete_once(provider, sys, usr, Some(token.clone())).await?
                } else {
                    let (sys, usr) = build_comment_prompt(
                        &char_name,
                        &char_def,
                        &post_view,
                        &post_view.comments,
                        &settings.user_display_name,
                        Some(&settings.comment_prompt),
                    );
                    let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
                    let draft = parse_reaction_reply(&raw)?;
                    draft.comment.unwrap_or_default()
                }
            } else {
                let (sys, usr) = build_comment_prompt(
                    &char_name,
                    &char_def,
                    &post_view,
                    &post_view.comments,
                    &settings.user_display_name,
                    Some(&settings.comment_prompt),
                );
                let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
                let draft = parse_reaction_reply(&raw)?;
                draft.comment.unwrap_or_default()
            };

            let new_comment = strip_outer_quotes(&raw);
            if new_comment.is_empty() {
                return Err(CoreError::protocol("Regenerate produced empty comment"));
            }

            let outcome = serde_json::json!({ "comment": new_comment }).to_string();
            {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                update_reaction_body_in_transaction(
                    &tx,
                    &payload.target_reaction_id,
                    &new_comment,
                )?;
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
            }
            bump_revision();

            Ok(outcome)
        }
        "outreach" => {
            let payload: OutreachJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let (post_view, post_is_users) = {
                let conn = core.storage.lock()?;
                let pv = super::storage::get_post_view(
                    &conn,
                    &payload.moment_id,
                    &settings.user_display_name,
                )?
                .ok_or_else(|| CoreError::not_found("Moment not found"))?;
                let is_users = matches!(pv.author, MomentAuthorView::User { .. });
                (pv, is_users)
            };

            let (sys, usr) = build_outreach_prompt(
                &char_name,
                &char_def,
                &post_view,
                &post_view.comments,
                &settings.user_display_name,
                post_is_users,
                Some(&settings.outreach_prompt),
            );

            let raw = complete_once(provider, sys, usr, Some(token.clone())).await?;
            let outreach_text = strip_outer_quotes(&raw);
            if outreach_text.is_empty() {
                return Err(CoreError::protocol("Outreach produced empty message"));
            }

            // Title = first non-empty line of message truncated to 18 chars + '…'
            let first_line = outreach_text
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("私信");
            let title = if first_line.chars().count() > 18 {
                format!("{}…", first_line.chars().take(18).collect::<String>())
            } else {
                first_line.to_owned()
            };

            let outcome;
            {
                let conn = core.storage.lock()?;
                let tx = conn.unchecked_transaction()?;
                ensure_step_active(&tx, job_id, &token)?;
                let conversation =
                    crate::storage::conversation::create_conversation_with_profile_in(
                        &tx,
                        &title,
                        Some(character_id),
                        None,
                        None,
                        false,
                    )?;
                crate::storage::conversation::insert_outreach_message_in(
                    &tx,
                    &conversation.id,
                    &outreach_text,
                    now_ms()?,
                )?;
                outcome = serde_json::json!({
                    "conversation_id": conversation.id,
                    "message": outreach_text,
                })
                .to_string();
                persist_answered_step(&tx, job_id, character_id, &outcome)?;
                tx.commit()?;
            }
            bump_revision();

            Ok(outcome)
        }
        unknown => Err(CoreError::invalid_input(format!(
            "Unknown step action: {unknown}"
        ))),
    }
}

fn finish_step(
    core: &Arc<CoreInner>,
    cancellations: &Arc<Mutex<HashMap<String, CancellationToken>>>,
    job_id: &str,
    character_id: &str,
    action: &str,
    result: Result<String, CoreError>,
) -> Result<(), CoreError> {
    let conn = core.storage.lock()?;

    let (step_state, outcome_json, step_error) = match result {
        Ok(out) => ("answered", Some(out), None),
        Err(err) if err.is_cancelled() => ("cancelled", None, Some(err.to_string())),
        Err(err) => {
            core.logs.append_core_error(
                &format!("Moments job {job_id} · character {character_id} · {action}"),
                &err,
            );
            ("failed", None, Some(err.to_string()))
        }
    };

    let tx = conn.unchecked_transaction()?;

    tx.execute(
        "UPDATE moment_job_steps
         SET state = ?3, outcome_json = ?4, error = ?5
         WHERE job_id = ?1 AND character_id = ?2 AND state = 'running'",
        params![job_id, character_id, step_state, outcome_json, step_error],
    )?;

    // If core step failed, fail the job immediately (unless already cancelled)
    let is_core_action = action == "post" || action == "outreach";
    if step_state == "failed" && is_core_action {
        tx.execute(
            "UPDATE moment_jobs SET state = 'failed', error = ?2, finished_at_ms = ?3 WHERE id = ?1 AND state != 'cancelled'",
            params![job_id, step_error, now_ms()?],
        )?;
        tx.commit()?;
        prune_finished_jobs(&conn)?;
        if let Ok(mut map) = cancellations.lock() {
            map.remove(job_id);
        }
        bump_revision();
        return Ok(());
    }

    let all_terminal = reconcile_job_terminal_state(&tx, job_id)?;
    tx.commit()?;
    if all_terminal && let Ok(mut map) = cancellations.lock() {
        map.remove(job_id);
    }

    prune_finished_jobs(&conn)?;
    bump_revision();
    Ok(())
}

#[cfg(test)]
mod runner_shutdown_tests {
    use super::*;

    #[tokio::test]
    async fn stop_cancels_tokens_and_aborts_tracked_steps() {
        let directory = tempfile::tempdir().unwrap();
        let core = Arc::new(CoreInner::new(Storage::open(directory.path()).unwrap()).unwrap());
        let runner = MomentRunner::new(core);
        let cancellation = CancellationToken::new();
        runner
            .cancellations
            .lock()
            .unwrap()
            .insert("job".to_owned(), cancellation.clone());

        let task = tokio::spawn(std::future::pending::<()>());
        runner.step_aborts.lock().unwrap().insert(
            ("job".to_owned(), "character".to_owned()),
            task.abort_handle(),
        );

        runner.stop();

        assert!(cancellation.is_cancelled());
        assert!(runner.cancellations.lock().unwrap().is_empty());
        assert!(runner.step_aborts.lock().unwrap().is_empty());
        assert!(task.await.unwrap_err().is_cancelled());
    }

    #[test]
    fn cancellation_published_before_claim_prevents_the_step_from_starting() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let character = storage.create_character("Character", "Definition").unwrap();
        let cancellations = Mutex::new(HashMap::new());
        let token = CancellationToken::new();
        cancellations
            .lock()
            .unwrap()
            .insert("job".to_owned(), token.clone());
        {
            let conn = storage.lock().unwrap();
            conn.execute(
                "INSERT INTO moment_jobs(id, kind, state, payload_json, model, created_at_ms)
                 VALUES ('job', 'outreach', 'queued', '{}', 'mock', 0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms)
                 VALUES ('job', ?1, 'outreach', 'pending', 0)",
                [&character.id],
            )
            .unwrap();
            assert!(cancel_job(&conn, "job", &cancellations).unwrap());
        }

        assert!(token.is_cancelled());
        assert!(!try_claim_step(&storage, "job", &character.id).unwrap());
        let conn = storage.lock().unwrap();
        let step_state: String = conn
            .query_row(
                "SELECT state FROM moment_job_steps WHERE job_id = 'job'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(step_state, "cancelled");
    }

    #[test]
    fn failed_claim_transaction_does_not_start_or_persist_the_step() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let character = storage.create_character("Character", "Definition").unwrap();
        {
            let conn = storage.lock().unwrap();
            conn.execute(
                "INSERT INTO moment_jobs(id, kind, state, payload_json, model, created_at_ms)
                 VALUES ('job', 'outreach', 'queued', '{}', 'mock', 0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms)
                 VALUES ('job', ?1, 'outreach', 'pending', 0)",
                [&character.id],
            )
            .unwrap();
            conn.execute_batch(
                "CREATE TRIGGER fail_moment_job_claim
                 BEFORE UPDATE ON moment_jobs
                 BEGIN
                   SELECT RAISE(ABORT, 'claim write failed');
                 END;",
            )
            .unwrap();
        }

        assert!(try_claim_step(&storage, "job", &character.id).is_err());
        let conn = storage.lock().unwrap();
        let states: (String, String) = conn
            .query_row(
                "SELECT j.state, s.state
                 FROM moment_jobs j
                 JOIN moment_job_steps s ON s.job_id = j.id
                 WHERE j.id = 'job'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(states, ("queued".to_owned(), "pending".to_owned()));
    }

    #[test]
    fn moment_side_effect_and_answered_state_share_one_transaction() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let character = storage.create_character("Character", "Definition").unwrap();
        let post = MomentPost {
            id: "moment".to_owned(),
            author_character_id: Some(character.id.clone()),
            created_at_ms: 1,
            body: "body".to_owned(),
            image_prompt: None,
            model: Some("mock".to_owned()),
            prompt_version: "moment-v1".to_owned(),
        };
        let outcome = serde_json::json!({"body": "body"}).to_string();
        let conn = storage.lock().unwrap();
        conn.execute(
            "INSERT INTO moment_jobs(id, kind, state, payload_json, model, created_at_ms)
             VALUES ('job', 'post', 'running', '{}', 'mock', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms)
             VALUES ('job', ?1, 'post', 'running', 0)",
            [&character.id],
        )
        .unwrap();

        {
            let tx = conn.unchecked_transaction().unwrap();
            insert_post(&tx, &post).unwrap();
            persist_answered_step(&tx, "job", &character.id, &outcome).unwrap();
            tx.rollback().unwrap();
        }
        assert!(
            super::super::storage::get_post(&conn, "moment")
                .unwrap()
                .is_none()
        );
        let state: String = conn
            .query_row(
                "SELECT state FROM moment_job_steps WHERE job_id = 'job'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "running");

        {
            let tx = conn.unchecked_transaction().unwrap();
            insert_post(&tx, &post).unwrap();
            persist_answered_step(&tx, "job", &character.id, &outcome).unwrap();
            tx.commit().unwrap();
        }
        assert!(
            super::super::storage::get_post(&conn, "moment")
                .unwrap()
                .is_some()
        );
        let states: (String, String) = conn
            .query_row(
                "SELECT j.state, s.state
                 FROM moment_jobs j
                 JOIN moment_job_steps s ON s.job_id = j.id
                 WHERE j.id = 'job'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(states, ("done".to_owned(), "answered".to_owned()));
    }

    #[test]
    fn outreach_conversation_message_and_step_state_roll_back_together() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        let character = storage.create_character("Character", "Definition").unwrap();
        let conn = storage.lock().unwrap();
        conn.execute(
            "INSERT INTO moment_jobs(id, kind, state, payload_json, model, created_at_ms)
             VALUES ('job', 'outreach', 'running', '{}', 'mock', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO moment_job_steps(job_id, character_id, action, state, not_before_ms)
             VALUES ('job', ?1, 'outreach', 'running', 0)",
            [&character.id],
        )
        .unwrap();

        let tx = conn.unchecked_transaction().unwrap();
        let conversation = crate::storage::conversation::create_conversation_with_profile_in(
            &tx,
            "Outreach",
            Some(&character.id),
            None,
            None,
            false,
        )
        .unwrap();
        crate::storage::conversation::insert_outreach_message_in(&tx, &conversation.id, "hello", 1)
            .unwrap();
        persist_answered_step(
            &tx,
            "job",
            &character.id,
            &serde_json::json!({"conversation_id": conversation.id}).to_string(),
        )
        .unwrap();
        tx.rollback().unwrap();

        let conversations: i64 = conn
            .query_row("SELECT COUNT(*) FROM conversations", [], |row| row.get(0))
            .unwrap();
        let messages: i64 = conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap();
        let state: String = conn
            .query_row(
                "SELECT state FROM moment_job_steps WHERE job_id = 'job'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((conversations, messages, state.as_str()), (0, 0, "running"));
    }
    #[tokio::test]
    async fn reply_and_outreach_jobs_resolve_posts_older_than_feed_window() {
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(CoreInner::new(Storage::open(dir.path()).unwrap()).unwrap());
        let character = core.storage.create_character("audit", "character").unwrap();
        let job;
        {
            let conn = core.storage.lock().unwrap();
            for n in 0..201 {
                super::super::storage::insert_post(
                    &conn,
                    &MomentPost {
                        id: format!("post-{n}"),
                        author_character_id: Some(character.id.clone()),
                        created_at_ms: n,
                        body: "post".into(),
                        image_prompt: None,
                        model: None,
                        prompt_version: "v1".into(),
                    },
                )
                .unwrap();
            }
            super::super::storage::insert_reaction(
                &conn,
                &MomentReaction {
                    id: "target".into(),
                    moment_id: "post-0".into(),
                    author_character_id: None,
                    kind: "comment".into(),
                    body: "hello".into(),
                    reply_to_id: None,
                    created_at_ms: 202,
                },
            )
            .unwrap();
            let mut settings = load_settings(&conn).unwrap();
            settings.auto_reply = true;
            job = enqueue_replies_job(&conn, "post-0", "target", None, &settings, "mock")
                .unwrap()
                .unwrap();
            assert!(
                super::super::storage::get_post_view(&conn, "post-0", "user")
                    .unwrap()
                    .is_some()
            );
        }
        assert!(try_claim_step(&core.storage, &job, &character.id).unwrap());
        let payload = serde_json::to_string(&RepliesJobPayload {
            moment_id: "post-0".into(),
            target_reaction_id: "target".into(),
            audience: vec![character.id.clone()],
        })
        .unwrap();
        let result = execute_step(
            &core,
            &job,
            &character.id,
            "reply",
            "replies",
            &payload,
            CancellationToken::new(),
        )
        .await;
        assert!(result.is_ok(), "valid old post reply failed: {result:?}");
        let job = {
            let conn = core.storage.lock().unwrap();
            enqueue_outreach_job(
                &conn,
                "post-0",
                &character.id,
                &load_settings(&conn).unwrap(),
                "mock",
            )
            .unwrap()
        };
        assert!(try_claim_step(&core.storage, &job, &character.id).unwrap());
        let payload = serde_json::to_string(&OutreachJobPayload {
            moment_id: "post-0".into(),
            character_id: character.id.clone(),
        })
        .unwrap();
        let result = execute_step(
            &core,
            &job,
            &character.id,
            "outreach",
            "outreach",
            &payload,
            CancellationToken::new(),
        )
        .await;
        assert!(result.is_ok(), "valid old post outreach failed: {result:?}");
    }
}
