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

pub(crate) fn migrate(conn: &mut Connection) -> Result<(), CoreError> {
    let tx = conn.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS providers (
        id TEXT PRIMARY KEY, display_name TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('openai_compatible','gemini','claude')),
        base_url TEXT NOT NULL, allow_insecure_http INTEGER NOT NULL DEFAULT 0,
        custom_body TEXT NOT NULL DEFAULT '{}', position INTEGER NOT NULL DEFAULT 0,
        created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS provider_models (
        id TEXT PRIMARY KEY, provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
        display_name TEXT NOT NULL, model TEXT NOT NULL,
        context_window_tokens INTEGER, response_reserve_tokens INTEGER,
        position INTEGER NOT NULL DEFAULT 0, created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL,
        reasoning_effort TEXT,
        protocol TEXT NOT NULL, custom_body TEXT NOT NULL DEFAULT '{}',
        vision INTEGER, tools INTEGER, reasoning INTEGER, favorite INTEGER NOT NULL DEFAULT 0,
        single_system_message INTEGER NOT NULL DEFAULT 0
    );")?;
    let model_cols = {
        let mut stmt = tx.prepare("PRAGMA table_info(provider_models)")?;
        stmt.query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?
    };
    if !model_cols.iter().any(|c| c == "single_system_message") {
        tx.execute_batch(
            "ALTER TABLE provider_models ADD COLUMN single_system_message INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    let old: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='provider_profiles')", [], |r| r.get(0))?;
    if old {
        let cols = {
            let mut stmt = tx.prepare("PRAGMA table_info(provider_profiles)")?;
            stmt.query_map([], |r| r.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?
        };
        if !cols.iter().any(|c| c == "reasoning_effort") {
            tx.execute_batch("ALTER TABLE provider_profiles ADD COLUMN reasoning_effort TEXT;")?;
        }
        if !cols.iter().any(|c| c == "use_responses_api") {
            tx.execute_batch("ALTER TABLE provider_profiles ADD COLUMN use_responses_api INTEGER NOT NULL DEFAULT 0;")?;
        }
        tx.execute_batch("INSERT INTO providers(id,display_name,kind,base_url,allow_insecure_http,position,created_at_ms,updated_at_ms)
            SELECT id,display_name,kind,base_url,allow_insecure_http,position,created_at_ms,updated_at_ms FROM provider_profiles;
        INSERT INTO provider_models(id,provider_id,display_name,model,context_window_tokens,response_reserve_tokens,position,created_at_ms,updated_at_ms,reasoning_effort,protocol)
            SELECT id,id,display_name,model,context_window_tokens,response_reserve_tokens,position,created_at_ms,updated_at_ms,reasoning_effort,
            CASE WHEN kind='gemini' THEN 'gemini_interactions' WHEN use_responses_api=1 THEN 'openai_responses' ELSE 'openai_compatible' END FROM provider_profiles;
        DROP TABLE provider_profiles;")?;
    }
    tx.commit()?;
    Ok(())
}

const PROFILE_SELECT: &str = "SELECT m.id,m.display_name,p.kind,p.base_url,m.model,p.allow_insecure_http,
    m.context_window_tokens,m.response_reserve_tokens,m.position,m.created_at_ms,m.updated_at_ms,
    m.reasoning_effort,(m.protocol='openai_responses') FROM provider_models m JOIN providers p ON p.id=m.provider_id";

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProviderProfileRow> {
    Ok(ProviderProfileRow {
        id: row.get(0)?,
        display_name: row.get(1)?,
        kind: row.get(2)?,
        base_url: row.get(3)?,
        model: row.get(4)?,
        allow_insecure_http: row.get(5)?,
        context_window_tokens: row.get::<_, Option<i64>>(6)?.map(|v| v as u64),
        response_reserve_tokens: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
        position: row.get(8)?,
        created_at_ms: row.get(9)?,
        updated_at_ms: row.get(10)?,
        reasoning_effort: row.get(11)?,
        use_responses_api: row.get(12)?,
    })
}

pub(crate) fn list_provider_profiles(
    conn: &Connection,
) -> Result<Vec<ProviderProfileRow>, CoreError> {
    Ok(conn
        .prepare(&format!(
            "{PROFILE_SELECT} ORDER BY m.favorite DESC,p.position,m.position,m.created_at_ms"
        ))?
        .query_map([], read_row)?
        .collect::<Result<Vec<_>, _>>()?)
}
pub(crate) fn get_provider_profile(
    conn: &Connection,
    id: &str,
) -> Result<Option<ProviderProfileRow>, CoreError> {
    Ok(conn
        .query_row(&format!("{PROFILE_SELECT} WHERE m.id=?1"), [id], read_row)
        .optional()?)
}

pub(crate) fn insert_provider_profile(
    conn: &Connection,
    row: &ProviderProfileRow,
) -> Result<(), CoreError> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("INSERT INTO providers(id,display_name,kind,base_url,allow_insecure_http,position,created_at_ms,updated_at_ms)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![row.id,row.display_name,row.kind,row.base_url,row.allow_insecure_http,row.position,row.created_at_ms,row.updated_at_ms])?;
    tx.execute("INSERT INTO provider_models(id,provider_id,display_name,model,context_window_tokens,response_reserve_tokens,position,created_at_ms,updated_at_ms,reasoning_effort,protocol)
        VALUES (?1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![row.id,row.display_name,row.model,row.context_window_tokens.map(|v|v as i64),row.response_reserve_tokens.map(|v|v as i64),row.position,row.created_at_ms,row.updated_at_ms,row.reasoning_effort,
        if row.kind == "gemini" { "gemini_interactions" } else if row.use_responses_api { "openai_responses" } else { "openai_compatible" }])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn update_provider_profile(
    conn: &Connection,
    row: &ProviderProfileRow,
) -> Result<(), CoreError> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE providers SET kind=?2,base_url=?3,allow_insecure_http=?4,updated_at_ms=?5
        WHERE id=(SELECT provider_id FROM provider_models WHERE id=?1)",
        params![
            row.id,
            row.kind,
            row.base_url,
            row.allow_insecure_http,
            now_ms()?
        ],
    )?;
    tx.execute("UPDATE provider_models SET display_name=?2,model=?3,context_window_tokens=?4,response_reserve_tokens=?5,position=?6,updated_at_ms=?7,reasoning_effort=?8,protocol=?9 WHERE id=?1",
        params![row.id,row.display_name,row.model,row.context_window_tokens.map(|v|v as i64),row.response_reserve_tokens.map(|v|v as i64),row.position,now_ms()?,row.reasoning_effort,if row.kind=="gemini"{"gemini_interactions"}else if row.kind=="claude"{"claude_messages"}else if row.use_responses_api{"openai_responses"}else{"openai_compatible"}])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn delete_provider_profile(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.execute("DELETE FROM provider_models WHERE id=?1", [id])?;
    Ok(())
}
pub(crate) fn next_provider_profile_position(conn: &Connection) -> Result<i64, CoreError> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(position),-1)+1 FROM provider_models",
        [],
        |r| r.get(0),
    )?)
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

#[cfg(test)]
mod migration_tests {
    use super::*;
    #[test]
    fn failed_provider_migration_preserves_old_table_and_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE provider_profiles(id TEXT PRIMARY KEY,display_name TEXT,kind TEXT,base_url TEXT,model TEXT,allow_insecure_http INTEGER,context_window_tokens INTEGER,response_reserve_tokens INTEGER,position INTEGER,created_at_ms INTEGER,updated_at_ms INTEGER);
            INSERT INTO provider_profiles VALUES('original','Original','invalid','https://example.com','model',0,NULL,NULL,0,1,1);").unwrap();
        assert!(migrate(&mut conn).is_err());
        assert_eq!(
            conn.query_row("SELECT id FROM provider_profiles", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "original"
        );
        assert!(
            !conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='providers')",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
        );
    }

    #[test]
    fn existing_model_rows_gain_an_off_single_system_flag() {
        let mut conn = Connection::open_in_memory().unwrap();
        // A provider_models table created before the compatibility column existed.
        conn.execute_batch(
            "CREATE TABLE providers(id TEXT PRIMARY KEY,display_name TEXT NOT NULL,kind TEXT NOT NULL CHECK(kind IN ('openai_compatible','gemini','claude')),
                base_url TEXT NOT NULL,allow_insecure_http INTEGER NOT NULL DEFAULT 0,custom_body TEXT NOT NULL DEFAULT '{}',
                position INTEGER NOT NULL DEFAULT 0,created_at_ms INTEGER NOT NULL,updated_at_ms INTEGER NOT NULL);
             CREATE TABLE provider_models(id TEXT PRIMARY KEY,provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
                display_name TEXT NOT NULL,model TEXT NOT NULL,context_window_tokens INTEGER,response_reserve_tokens INTEGER,
                position INTEGER NOT NULL DEFAULT 0,created_at_ms INTEGER NOT NULL,updated_at_ms INTEGER NOT NULL,
                reasoning_effort TEXT,protocol TEXT NOT NULL,custom_body TEXT NOT NULL DEFAULT '{}',
                vision INTEGER,tools INTEGER,reasoning INTEGER,favorite INTEGER NOT NULL DEFAULT 0);
             INSERT INTO providers(id,display_name,kind,base_url,position,created_at_ms,updated_at_ms)
                VALUES('p','Local','openai_compatible','https://example.com/v1',0,1,1);
             INSERT INTO provider_models(id,provider_id,display_name,model,position,created_at_ms,updated_at_ms,protocol)
                VALUES('m','p','Qwen','qwen',0,1,1,'openai_compatible');",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert!(
            !conn
                .query_row(
                    "SELECT single_system_message FROM provider_models WHERE id='m'",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
        );
        // Re-running the migration must not fail on the now-present column.
        migrate(&mut conn).unwrap();
    }
}
