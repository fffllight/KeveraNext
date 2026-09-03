use rusqlite::{Connection, OptionalExtension, params};

use super::now_ms;
use crate::error::CoreError;

pub(crate) const BUSINESS_KEY_ACTIVE_PROVIDER_PROFILE: &str = "active_provider_profile_id";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProviderProfileRow {
    pub id: String,
    pub display_name: String,
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub position: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub reasoning_effort: Option<String>,
    pub use_responses_api: bool,
}

pub(crate) fn list_provider_profiles(
    conn: &Connection,
) -> Result<Vec<ProviderProfileRow>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, kind, base_url, model, allow_insecure_http,
                context_window_tokens, response_reserve_tokens, position,
                created_at_ms, updated_at_ms, reasoning_effort, use_responses_api
         FROM provider_profiles
         ORDER BY position ASC, created_at_ms ASC",
    )?;

    let rows = stmt
        .query_map([], |row| {
            let context_window: Option<i64> = row.get(6)?;
            let response_reserve: Option<i64> = row.get(7)?;
            Ok(ProviderProfileRow {
                id: row.get(0)?,
                display_name: row.get(1)?,
                kind: row.get(2)?,
                base_url: row.get(3)?,
                model: row.get(4)?,
                allow_insecure_http: row.get::<_, i64>(5)? != 0,
                context_window_tokens: context_window.map(|v| v as u64),
                response_reserve_tokens: response_reserve.map(|v| v as u64),
                position: row.get(8)?,
                created_at_ms: row.get(9)?,
                updated_at_ms: row.get(10)?,
                reasoning_effort: row.get(11)?,
                use_responses_api: row.get::<_, i64>(12)? != 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

pub(crate) fn get_provider_profile(
    conn: &Connection,
    id: &str,
) -> Result<Option<ProviderProfileRow>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, kind, base_url, model, allow_insecure_http,
                context_window_tokens, response_reserve_tokens, position,
                created_at_ms, updated_at_ms, reasoning_effort, use_responses_api
         FROM provider_profiles
         WHERE id = ?1",
    )?;

    let profile = stmt
        .query_row([id], |row| {
            let context_window: Option<i64> = row.get(6)?;
            let response_reserve: Option<i64> = row.get(7)?;
            Ok(ProviderProfileRow {
                id: row.get(0)?,
                display_name: row.get(1)?,
                kind: row.get(2)?,
                base_url: row.get(3)?,
                model: row.get(4)?,
                allow_insecure_http: row.get::<_, i64>(5)? != 0,
                context_window_tokens: context_window.map(|v| v as u64),
                response_reserve_tokens: response_reserve.map(|v| v as u64),
                position: row.get(8)?,
                created_at_ms: row.get(9)?,
                updated_at_ms: row.get(10)?,
                reasoning_effort: row.get(11)?,
                use_responses_api: row.get::<_, i64>(12)? != 0,
            })
        })
        .optional()?;

    Ok(profile)
}

pub(crate) fn insert_provider_profile(
    conn: &Connection,
    row: &ProviderProfileRow,
) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO provider_profiles(
           id, display_name, kind, base_url, model, allow_insecure_http,
           context_window_tokens, response_reserve_tokens, position,
           created_at_ms, updated_at_ms, reasoning_effort, use_responses_api
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            row.id,
            row.display_name,
            row.kind,
            row.base_url,
            row.model,
            i64::from(row.allow_insecure_http),
            row.context_window_tokens.map(|v| v as i64),
            row.response_reserve_tokens.map(|v| v as i64),
            row.position,
            row.created_at_ms,
            row.updated_at_ms,
            row.reasoning_effort,
            i64::from(row.use_responses_api),
        ],
    )?;
    Ok(())
}

pub(crate) fn update_provider_profile(
    conn: &Connection,
    row: &ProviderProfileRow,
) -> Result<(), CoreError> {
    let now = now_ms()?;
    conn.execute(
        "UPDATE provider_profiles
         SET display_name = ?1,
             kind = ?2,
             base_url = ?3,
             model = ?4,
             allow_insecure_http = ?5,
             context_window_tokens = ?6,
             response_reserve_tokens = ?7,
             position = ?8,
             updated_at_ms = ?9,
             reasoning_effort = ?10,
             use_responses_api = ?11
         WHERE id = ?12",
        params![
            row.display_name,
            row.kind,
            row.base_url,
            row.model,
            i64::from(row.allow_insecure_http),
            row.context_window_tokens.map(|v| v as i64),
            row.response_reserve_tokens.map(|v| v as i64),
            row.position,
            now,
            row.reasoning_effort,
            i64::from(row.use_responses_api),
            row.id,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_provider_profile(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.execute("DELETE FROM provider_profiles WHERE id = ?1", [id])?;
    Ok(())
}

pub(crate) fn next_provider_profile_position(conn: &Connection) -> Result<i64, CoreError> {
    let next: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM provider_profiles",
        [],
        |row| row.get(0),
    )?;
    Ok(next)
}

pub(crate) fn get_active_provider_profile_id(
    conn: &Connection,
) -> Result<Option<String>, CoreError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM business_settings WHERE key = ?1",
            [BUSINESS_KEY_ACTIVE_PROVIDER_PROFILE],
            |row| row.get(0),
        )
        .optional()?;

    let Some(raw) = raw else {
        return Ok(None);
    };

    if let Ok(id) = serde_json::from_str::<String>(&raw) {
        Ok(Some(id))
    } else {
        Ok(Some(raw))
    }
}

pub(crate) fn set_active_provider_profile_id(conn: &Connection, id: &str) -> Result<(), CoreError> {
    let now = now_ms()?;
    let value_json = serde_json::to_string(id)
        .map_err(|e| CoreError::internal(format!("failed to serialize active profile id: {e}")))?;
    conn.execute(
        "INSERT INTO business_settings(key, value_json, updated_at_ms)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET
           value_json = excluded.value_json,
           updated_at_ms = excluded.updated_at_ms",
        params![BUSINESS_KEY_ACTIVE_PROVIDER_PROFILE, value_json, now],
    )?;
    Ok(())
}

pub(crate) fn clear_active_provider_profile_id(conn: &Connection) -> Result<(), CoreError> {
    conn.execute(
        "DELETE FROM business_settings WHERE key = ?1",
        [BUSINESS_KEY_ACTIVE_PROVIDER_PROFILE],
    )?;
    Ok(())
}
