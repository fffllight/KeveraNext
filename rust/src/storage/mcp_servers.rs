use rusqlite::{Connection, OptionalExtension, params};

use super::now_ms;
use crate::error::CoreError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct McpServerRow {
    pub id: String,
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
    pub position: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

pub(crate) fn list_mcp_servers(conn: &Connection) -> Result<Vec<McpServerRow>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, server_url, allow_insecure_http, enabled,
                position, created_at_ms, updated_at_ms
         FROM mcp_servers
         ORDER BY position ASC, created_at_ms ASC",
    )?;

    let rows = stmt
        .query_map([], |row| {
            Ok(McpServerRow {
                id: row.get(0)?,
                display_name: row.get(1)?,
                server_url: row.get(2)?,
                allow_insecure_http: row.get::<_, i64>(3)? != 0,
                enabled: row.get::<_, i64>(4)? != 0,
                position: row.get(5)?,
                created_at_ms: row.get(6)?,
                updated_at_ms: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

pub(crate) fn get_mcp_server(
    conn: &Connection,
    id: &str,
) -> Result<Option<McpServerRow>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, server_url, allow_insecure_http, enabled,
                position, created_at_ms, updated_at_ms
         FROM mcp_servers
         WHERE id = ?1",
    )?;

    let server = stmt
        .query_row([id], |row| {
            Ok(McpServerRow {
                id: row.get(0)?,
                display_name: row.get(1)?,
                server_url: row.get(2)?,
                allow_insecure_http: row.get::<_, i64>(3)? != 0,
                enabled: row.get::<_, i64>(4)? != 0,
                position: row.get(5)?,
                created_at_ms: row.get(6)?,
                updated_at_ms: row.get(7)?,
            })
        })
        .optional()?;

    Ok(server)
}

pub(crate) fn insert_mcp_server(conn: &Connection, row: &McpServerRow) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO mcp_servers(
           id, display_name, server_url, allow_insecure_http, enabled,
           position, created_at_ms, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            row.id,
            row.display_name,
            row.server_url,
            i64::from(row.allow_insecure_http),
            i64::from(row.enabled),
            row.position,
            row.created_at_ms,
            row.updated_at_ms,
        ],
    )?;
    Ok(())
}

pub(crate) fn update_mcp_server(conn: &Connection, row: &McpServerRow) -> Result<(), CoreError> {
    let now = now_ms()?;
    conn.execute(
        "UPDATE mcp_servers
         SET display_name = ?1,
             server_url = ?2,
             allow_insecure_http = ?3,
             enabled = ?4,
             position = ?5,
             updated_at_ms = ?6
         WHERE id = ?7",
        params![
            row.display_name,
            row.server_url,
            i64::from(row.allow_insecure_http),
            i64::from(row.enabled),
            row.position,
            now,
            row.id,
        ],
    )?;
    Ok(())
}

pub(crate) fn delete_mcp_server(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.execute("DELETE FROM mcp_servers WHERE id = ?1", [id])?;
    Ok(())
}

pub(crate) fn next_mcp_server_position(conn: &Connection) -> Result<i64, CoreError> {
    let next: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM mcp_servers",
        [],
        |row| row.get(0),
    )?;
    Ok(next)
}
