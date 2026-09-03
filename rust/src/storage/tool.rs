use rusqlite::{OptionalExtension, params};

use super::Storage;
use crate::{error::CoreError, mcp::McpConfig};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutationImpact {
    pub has_tool_activity: bool,
}

impl Storage {
    pub(crate) fn load_mcp_config(&self) -> Result<McpConfig, CoreError> {
        self.lock()?
            .query_row(
                "SELECT enabled, server_url, allow_insecure_http FROM mcp_config WHERE id = 1",
                [],
                |row| {
                    Ok(McpConfig {
                        enabled: row.get::<_, i64>(0)? != 0,
                        server_url: row.get(1)?,
                        allow_insecure_http: row.get::<_, i64>(2)? != 0,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub(crate) fn save_mcp_config(&self, config: &McpConfig) -> Result<(), CoreError> {
        self.lock()?.execute(
            "UPDATE mcp_config SET enabled = ?1, server_url = ?2, allow_insecure_http = ?3 WHERE id = 1",
            params![
                i64::from(config.enabled),
                config.server_url,
                i64::from(config.allow_insecure_http)
            ],
        )?;
        Ok(())
    }

    pub fn inspect_mutation_impact(
        &self,
        conversation_id: &str,
        from_message_id: Option<&str>,
    ) -> Result<MutationImpact, CoreError> {
        let connection = self.lock()?;
        let has_tool_activity: bool = match from_message_id {
            None => connection.query_row(
                "SELECT EXISTS(
                   SELECT 1 FROM tool_runs
                   JOIN generations ON generations.id = tool_runs.generation_id
                   WHERE generations.conversation_id = ?1
                 )",
                [conversation_id],
                |row| row.get(0),
            )?,
            Some(msg_id) => {
                let position: i64 = connection
                    .query_row(
                        "SELECT position FROM messages WHERE id = ?1 AND conversation_id = ?2",
                        params![msg_id, conversation_id],
                        |row| row.get(0),
                    )
                    .optional()?
                    .ok_or_else(|| CoreError::invalid_input("Target message does not exist."))?;

                connection.query_row(
                    "SELECT EXISTS(
                       SELECT 1 FROM tool_runs
                       JOIN generations ON generations.id = tool_runs.generation_id
                       WHERE generations.conversation_id = ?1
                         AND (
                           generations.user_message_id IN (
                             SELECT id FROM messages WHERE conversation_id = ?1 AND position >= ?2
                           )
                           OR generations.assistant_message_id IN (
                             SELECT id FROM messages WHERE conversation_id = ?1 AND position >= ?2
                           )
                         )
                     )",
                    params![conversation_id, position],
                    |row| row.get(0),
                )?
            }
        };
        Ok(MutationImpact { has_tool_activity })
    }
}
