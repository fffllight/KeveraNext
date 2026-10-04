use super::core::KeveraCore;
use crate::error::CoreError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpToolView {
    pub name: String,
    pub description: String,
    pub input_schema_json: String,
    pub suggested_arguments_json: String,
}

fn suggest_image_arguments(schema: &serde_json::Value) -> serde_json::Value {
    const PROMPT_KEYS: &[&str] = &[
        "prompt",
        "positive_prompt",
        "description",
        "text",
        "query",
        "input",
    ];
    let properties = schema
        .get("properties")
        .and_then(serde_json::Value::as_object);
    let prompt_key = properties
        .and_then(|properties| {
            PROMPT_KEYS
                .iter()
                .find(|key| properties.contains_key(**key))
                .copied()
                .or_else(|| {
                    schema
                        .get("required")
                        .and_then(serde_json::Value::as_array)
                        .and_then(|required| {
                            required
                                .iter()
                                .filter_map(serde_json::Value::as_str)
                                .find(|key| {
                                    properties
                                        .get(*key)
                                        .and_then(|value| value.get("type"))
                                        .and_then(serde_json::Value::as_str)
                                        == Some("string")
                                })
                        })
                })
        })
        .unwrap_or("prompt");
    serde_json::json!({prompt_key: crate::moments::settings::IMAGE_PROMPT_PLACEHOLDER})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpConnectionStateView {
    Disabled,
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerView {
    pub id: String,
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
    pub position: i64,
    pub state: McpConnectionStateView,
    pub tool_count: u32,
    pub protocol_version: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerInput {
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
}

impl From<crate::mcp::McpServerStatus> for McpServerView {
    fn from(value: crate::mcp::McpServerStatus) -> Self {
        Self {
            id: value.server_id,
            display_name: value.display_name,
            server_url: value.server_url,
            allow_insecure_http: value.allow_insecure_http,
            enabled: value.enabled,
            position: value.position,
            state: match value.state {
                crate::mcp::McpConnectionState::Disabled => McpConnectionStateView::Disabled,
                crate::mcp::McpConnectionState::Disconnected => {
                    McpConnectionStateView::Disconnected
                }
                crate::mcp::McpConnectionState::Connecting => McpConnectionStateView::Connecting,
                crate::mcp::McpConnectionState::Connected => McpConnectionStateView::Connected,
                crate::mcp::McpConnectionState::Error => McpConnectionStateView::Error,
            },
            tool_count: value.tool_count.try_into().unwrap_or(u32::MAX),
            protocol_version: value.protocol_version,
            error: value.error,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl KeveraCore {
    pub async fn list_mcp_servers(&self) -> Vec<McpServerView> {
        let statuses = self.inner.list_mcp_servers().await;
        statuses.into_iter().map(Into::into).collect()
    }

    pub async fn create_mcp_server(
        &self,
        input: McpServerInput,
    ) -> Result<McpServerView, CoreError> {
        let _guard = self.inner.reserve_background_operation()?.ok_or_else(|| {
            CoreError::runtime_busy("Core configuration is currently being updated.")
        })?;
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.server_url.trim().is_empty() {
            return Err(CoreError::invalid_input("Server URL is required."));
        }
        crate::mcp::validate_server_url(&input.server_url, input.allow_insecure_http)
            .map_err(|e| CoreError::invalid_input(e.message))?;

        let now = crate::storage::now_ms()?;
        let position = self.inner.storage.next_mcp_server_position()?;
        let id = uuid::Uuid::new_v4().to_string();
        let row = crate::storage::mcp_servers::McpServerRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            server_url: input.server_url.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            enabled: input.enabled,
            position,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.inner.storage.insert_mcp_server(&row)?;
        self.inner
            .mcp_manager
            .apply_config_change(&id, Some(&row), &self.inner.tool_runtime)
            .await;

        if input.enabled {
            let _ = self
                .inner
                .mcp_manager
                .connect_server(
                    &id,
                    &self.inner.tool_runtime,
                    self.inner.storage.asset_store(),
                )
                .await;
        }

        let status = self
            .inner
            .mcp_manager
            .get_status(&id)
            .await
            .ok_or_else(|| CoreError::internal("Failed to retrieve created MCP server status."))?;
        Ok(status.into())
    }

    pub async fn update_mcp_server(
        &self,
        id: String,
        input: McpServerInput,
    ) -> Result<McpServerView, CoreError> {
        let _guard = self.inner.reserve_tool_runtime_mutation()?;
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.server_url.trim().is_empty() {
            return Err(CoreError::invalid_input("Server URL is required."));
        }
        crate::mcp::validate_server_url(&input.server_url, input.allow_insecure_http)
            .map_err(|e| CoreError::invalid_input(e.message))?;

        let existing = self
            .inner
            .storage
            .get_mcp_server(&id)?
            .ok_or_else(|| CoreError::not_found("MCP server not found."))?;

        let now = crate::storage::now_ms()?;
        let row = crate::storage::mcp_servers::McpServerRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            server_url: input.server_url.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            enabled: input.enabled,
            position: existing.position,
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now,
        };
        self.inner.storage.update_mcp_server(&row)?;
        self.inner
            .mcp_manager
            .apply_config_change(&id, Some(&row), &self.inner.tool_runtime)
            .await;

        let status = self
            .inner
            .mcp_manager
            .get_status(&id)
            .await
            .ok_or_else(|| CoreError::internal("Failed to retrieve updated MCP server status."))?;
        Ok(status.into())
    }

    pub async fn delete_mcp_server(&self, id: String) -> Result<Vec<McpServerView>, CoreError> {
        let _guard = self.inner.reserve_tool_runtime_mutation()?;
        {
            let conn = self.inner.storage.lock()?;
            let moment_settings = crate::moments::storage::load_settings(&conn)?;
            if moment_settings
                .image_tool
                .as_ref()
                .is_some_and(|preset| preset.server_id == id)
            {
                return Err(CoreError::invalid_input(
                    "Change the Moments image tool before deleting this MCP server.",
                ));
            }
            crate::storage::mcp_servers::delete_mcp_server(&conn, &id)?;
        }
        self.inner
            .mcp_manager
            .apply_config_change(&id, None, &self.inner.tool_runtime)
            .await;
        Ok(self.list_mcp_servers().await)
    }

    pub async fn connect_enabled_mcp_servers(&self) {
        self.inner.connect_enabled_mcp_servers().await;
    }

    pub async fn connect_mcp_server(&self, id: String) -> Result<McpServerView, CoreError> {
        self.inner.connect_mcp_server(&id).await.map(Into::into)
    }

    pub async fn disconnect_mcp_server(&self, id: String) -> Result<McpServerView, CoreError> {
        self.inner.disconnect_mcp_server(&id).await.map(Into::into)
    }

    pub fn list_mcp_server_tools(&self, id: String) -> Vec<McpToolView> {
        self.inner
            .tool_runtime
            .definitions_from(&id)
            .into_iter()
            .map(|definition| McpToolView {
                name: definition.name,
                description: definition.description,
                input_schema_json: definition.input_schema.to_string(),
                suggested_arguments_json: suggest_image_arguments(&definition.input_schema)
                    .to_string(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mcp_server_bound_to_moments_cannot_be_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let server = core
            .create_mcp_server(McpServerInput {
                display_name: "Images".to_owned(),
                server_url: "https://example.com/mcp".to_owned(),
                allow_insecure_http: false,
                enabled: false,
            })
            .await
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({
                "image_tool": {
                    "server_id": server.id,
                    "tool_name": "generate_image",
                    "arguments_json": "{\"prompt\":\"{{prompt}}\"}"
                }
            })
            .to_string(),
        )
        .unwrap();

        let error = core.delete_mcp_server(server.id.clone()).await.unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        assert!(
            core.list_mcp_servers()
                .await
                .iter()
                .any(|candidate| candidate.id == server.id)
        );
    }
}
