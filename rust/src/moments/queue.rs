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
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    domain::{MomentAuthorView, MomentJobStepView, MomentJobView, MomentPost, MomentReaction},
    engine::{ConcurrencyGate, complete_once, resolve_provider},
    parse::{parse_post_reply, parse_reaction_reply, strip_outer_quotes},
    prompts::{
        build_banter_prompt, build_comment_prompt, build_outreach_prompt, build_post_prompt,
        build_reply_prompt,
    },
    settings::{BanterLevel, MomentSettings},
    storage::{
        bump_revision, count_moment_comments, get_character_recent_posts, get_reaction,
        insert_post, insert_reaction, load_settings, update_reaction_body,
    },
};
use crate::{
    error::CoreError,
    generation::CoreInner,
    storage::{Storage, now_ms},
};

const MAX_COMMENT_LIMIT_FOR_REPLIES: usize = 20;
const MAX_FINISHED_JOBS_HISTORY: usize = 50;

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

    if let Ok(map) = cancellations.lock()
        && let Some(token) = map.get(job_id)
    {
        token.cancel();
    }

    let now = now_ms()?;
    connection.execute(
        "UPDATE moment_jobs SET state = 'cancelled', finished_at_ms = ?2 WHERE id = ?1",
        params![job_id, now],
    )?;
    connection.execute(
        "UPDATE moment_job_steps SET state = 'cancelled' WHERE job_id = ?1 AND state = 'pending'",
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

pub fn list_jobs(
    connection: &Connection,
    _user_display_name: &str,
) -> Result<Vec<MomentJobView>, CoreError> {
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
                character_name: row
                    .get::<_, Option<String>>(7)?
                    .unwrap_or_else(|| "(已删除)".to_owned()),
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

        let progress_label = if j.state == "done" {
            format!("{total}/{total} 完成")
        } else if j.state == "failed" {
            "核心步骤失败".to_owned()
        } else if j.state == "cancelled" {
            "已中止".to_owned()
        } else if j.state == "partial" {
            format!("{answered}/{total} 部分完成 ({failed} 失败)")
        } else {
            format!("{}/{} 进行中", answered + failed, total)
        };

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
            progress_label,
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

fn try_claim_step(storage: &Storage, job_id: &str, character_id: &str) -> bool {
    let Ok(conn) = storage.lock() else {
        return false;
    };
    let Ok(tx) = conn.unchecked_transaction() else {
        return false;
    };

    let updated = tx
        .execute(
            "UPDATE moment_job_steps SET state = 'running'
             WHERE job_id = ?1 AND character_id = ?2 AND state = 'pending'",
            params![job_id, character_id],
        )
        .unwrap_or(0);

    if updated > 0 {
        let _ = tx.execute(
            "UPDATE moment_jobs SET state = 'running' WHERE id = ?1 AND state = 'queued'",
            params![job_id],
        );
        let _ = tx.commit();
        bump_revision();
        true
    } else {
        false
    }
}

pub struct MomentRunner {
    core: Arc<CoreInner>,
    gate: Arc<ConcurrencyGate>,
    notify: Arc<Notify>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    shutdown: AtomicBool,
}

impl MomentRunner {
    pub fn new(core: Arc<CoreInner>) -> Self {
        Self {
            core,
            gate: Arc::new(ConcurrencyGate::new()),
            notify: Arc::new(Notify::new()),
            cancellations: Arc::new(Mutex::new(HashMap::new())),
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
        let this = Arc::clone(self);
        self.core.async_handle().spawn(async move {
            this.run_loop().await;
        });
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.notify();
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

            // Claim step in DB (synchronous, drops lock immediately)
            if !try_claim_step(&self.core.storage, &step.job_id, &step.character_id) {
                continue;
            }

            // Create cancellation token for job if not already present
            let token = {
                let mut map = self.cancellations.lock().unwrap();
                map.entry(step.job_id.clone()).or_default().clone()
            };

            // Spawn execution
            let runner_core = Arc::clone(&self.core);
            let runner_notify = Arc::clone(&self.notify);
            let runner_cancellations = Arc::clone(&self.cancellations);
            let job_id = step.job_id;
            let character_id = step.character_id;
            let action = step.action;
            let kind = step.kind;
            let payload_json = step.payload_json;

            tokio::spawn(async move {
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

                finish_step(
                    &runner_core,
                    &runner_cancellations,
                    &job_id,
                    &character_id,
                    &action,
                    step_result,
                );
                runner_notify.notify_waiters();
            });
        }
    }
}

async fn execute_step(
    core: &Arc<CoreInner>,
    _job_id: &str,
    character_id: &str,
    action: &str,
    _kind: &str,
    payload_json: &str,
    token: CancellationToken,
) -> Result<String, CoreError> {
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
                return Ok(serde_json::json!({ "body": post.body }).to_string());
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

            let raw = complete_once(provider, sys, usr, Some(token)).await?;
            let (body, image_prompt) = parse_post_reply(&raw)?;

            let now = now_ms()?;
            let post = MomentPost {
                id: payload.moment_id.clone(),
                author_character_id: Some(character_id.to_owned()),
                created_at_ms: now,
                body,
                image_prompt,
                model: Some(model_label),
                prompt_version: "moment-v1".to_owned(),
            };

            {
                let conn = core.storage.lock()?;
                insert_post(&conn, &post)?;
            }

            Ok(serde_json::json!({ "body": post.body }).to_string())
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

            let raw = complete_once(provider, sys, usr, Some(token)).await?;
            let draft = parse_reaction_reply(&raw)?;

            let now = now_ms()?;
            if draft.like {
                let rx_like = MomentReaction {
                    id: Uuid::new_v4().to_string(),
                    moment_id: moment_id.clone(),
                    author_character_id: Some(character_id.to_owned()),
                    kind: "like".to_owned(),
                    body: String::new(),
                    reply_to_id: None,
                    created_at_ms: now,
                };
                let conn = core.storage.lock()?;
                insert_reaction(&conn, &rx_like)?;
            }

            if let Some(comment_body) = draft.comment.clone() {
                let rx_comment = MomentReaction {
                    id: Uuid::new_v4().to_string(),
                    moment_id: moment_id.clone(),
                    author_character_id: Some(character_id.to_owned()),
                    kind: "comment".to_owned(),
                    body: comment_body,
                    reply_to_id: None,
                    created_at_ms: now + 1,
                };
                let conn = core.storage.lock()?;
                insert_reaction(&conn, &rx_comment)?;
            }

            Ok(serde_json::json!({
                "liked": draft.like,
                "comment": draft.comment,
            })
            .to_string())
        }
        "reply" => {
            let payload: RepliesJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let (post_view, target_reaction) = {
                let conn = core.storage.lock()?;
                let feed = super::storage::get_feed(&conn, &settings.user_display_name)?;
                let pv = feed
                    .into_iter()
                    .find(|p| p.id == payload.moment_id)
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

            let raw = complete_once(provider, sys, usr, Some(token)).await?;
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
            {
                let conn = core.storage.lock()?;
                insert_reaction(&conn, &rx)?;
            }

            Ok(serde_json::json!({ "comment": reply_text }).to_string())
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

            let raw = complete_once(provider, sys, usr, Some(token)).await?;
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
            {
                let conn = core.storage.lock()?;
                insert_reaction(&conn, &rx)?;
            }

            Ok(serde_json::json!({ "comment": banter_text }).to_string())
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
                    complete_once(provider, sys, usr, Some(token)).await?
                } else {
                    let (sys, usr) = build_comment_prompt(
                        &char_name,
                        &char_def,
                        &post_view,
                        &post_view.comments,
                        &settings.user_display_name,
                        Some(&settings.comment_prompt),
                    );
                    let raw = complete_once(provider, sys, usr, Some(token)).await?;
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
                let raw = complete_once(provider, sys, usr, Some(token)).await?;
                let draft = parse_reaction_reply(&raw)?;
                draft.comment.unwrap_or_default()
            };

            let new_comment = strip_outer_quotes(&raw);
            if new_comment.is_empty() {
                return Err(CoreError::protocol("Regenerate produced empty comment"));
            }

            {
                let conn = core.storage.lock()?;
                update_reaction_body(&conn, &payload.target_reaction_id, &new_comment)?;
            }

            Ok(serde_json::json!({ "comment": new_comment }).to_string())
        }
        "outreach" => {
            let payload: OutreachJobPayload = serde_json::from_str(payload_json)
                .map_err(|e| CoreError::invalid_input(format!("Bad payload: {e}")))?;

            let (post_view, post_is_users) = {
                let conn = core.storage.lock()?;
                let feed = super::storage::get_feed(&conn, &settings.user_display_name)?;
                let pv = feed
                    .into_iter()
                    .find(|p| p.id == payload.moment_id)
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

            let raw = complete_once(provider, sys, usr, Some(token)).await?;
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

            let conv = core.storage.create_conversation_with_profile(
                &title,
                Some(character_id),
                None,
                None,
            )?;

            core.storage
                .insert_outreach_message(&conv.id, &outreach_text)?;

            Ok(serde_json::json!({
                "conversation_id": conv.id,
                "message": outreach_text,
            })
            .to_string())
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
) {
    let Ok(conn) = core.storage.lock() else {
        return;
    };

    let (step_state, outcome_json, step_error) = match result {
        Ok(out) => ("answered", Some(out), None),
        Err(err) if err.is_cancelled() => ("cancelled", None, Some(err.to_string())),
        Err(err) => ("failed", None, Some(err.to_string())),
    };

    let Ok(tx) = conn.unchecked_transaction() else {
        return;
    };

    let _ = tx.execute(
        "UPDATE moment_job_steps
         SET state = ?3, outcome_json = ?4, error = ?5
         WHERE job_id = ?1 AND character_id = ?2",
        params![job_id, character_id, step_state, outcome_json, step_error],
    );

    // If core step failed, fail the job immediately (unless already cancelled)
    let is_core_action = action == "post" || action == "outreach";
    if step_state == "failed" && is_core_action {
        let now = now_ms().unwrap_or(0);
        let _ = tx.execute(
            "UPDATE moment_jobs SET state = 'failed', error = ?2, finished_at_ms = ?3 WHERE id = ?1 AND state != 'cancelled'",
            params![job_id, step_error, now],
        );
        let _ = tx.commit();
        let _ = prune_finished_jobs(&conn);
        if let Ok(mut map) = cancellations.lock() {
            map.remove(job_id);
        }
        bump_revision();
        return;
    }

    // Check if all steps for this job are terminal
    let mut stmt = match tx.prepare("SELECT action, state FROM moment_job_steps WHERE job_id = ?1")
    {
        Ok(s) => s,
        Err(_) => return,
    };

    let steps = match stmt.query_map([job_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    }) {
        Ok(rows) => rows.filter_map(Result::ok).collect::<Vec<_>>(),
        Err(_) => return,
    };
    drop(stmt);

    let all_terminal = steps
        .iter()
        .all(|(_, st)| st == "answered" || st == "failed" || st == "cancelled");

    if all_terminal {
        let core_failed = steps
            .iter()
            .any(|(act, st)| (act == "post" || act == "outreach") && st == "failed");
        let any_failed = steps.iter().any(|(_, st)| st == "failed");
        let all_failed = steps.iter().all(|(_, st)| st == "failed");
        let all_cancelled = steps.iter().all(|(_, st)| st == "cancelled");

        let final_state = if all_cancelled {
            "cancelled"
        } else if core_failed || all_failed {
            "failed"
        } else if any_failed {
            "partial"
        } else {
            "done"
        };

        let now = now_ms().unwrap_or(0);
        let _ = tx.execute(
            "UPDATE moment_jobs SET state = ?2, finished_at_ms = ?3 WHERE id = ?1 AND state != 'cancelled'",
            params![job_id, final_state, now],
        );
        if let Ok(mut map) = cancellations.lock() {
            map.remove(job_id);
        }
    }

    let _ = tx.commit();
    let _ = prune_finished_jobs(&conn);
    bump_revision();
}
