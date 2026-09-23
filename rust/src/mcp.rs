use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
    time::Duration,
};

use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{
        CallToolRequest, CallToolRequestParams, CallToolResponse, ClientInfo, ClientRequest,
        ContentBlock, ProtocolVersion, ServerResult,
    },
    service::{Peer, PeerRequestOptions, RoleClient, RunningService},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::tool::{
    Tool, ToolDefinition, ToolError, ToolExecution, ToolFuture, ToolResult, ToolRuntime,
};

mod image_links;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum McpConnectionState {
    Disabled,
    Disconnected,
    Connecting,
    Connected,
    Error,
}

type McpService = RunningService<RoleClient, ClientInfo>;

struct McpConnection {
    service: McpService,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct McpServerStatus {
    pub server_id: String,
    pub display_name: String,
    pub server_url: String,
    pub allow_insecure_http: bool,
    pub enabled: bool,
    pub position: i64,
    pub state: McpConnectionState,
    pub tool_count: usize,
    pub protocol_version: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

struct McpServerSession {
    row: crate::storage::mcp_servers::McpServerRow,
    state: McpConnectionState,
    connection: Option<McpConnection>,
    tools: Vec<Arc<dyn Tool>>,
    protocol_version: Option<String>,
    error: Option<String>,
    connection_revision: u64,
}

impl McpServerSession {
    fn new(row: crate::storage::mcp_servers::McpServerRow) -> Self {
        let state = if row.enabled {
            McpConnectionState::Disconnected
        } else {
            McpConnectionState::Disabled
        };
        Self {
            row,
            state,
            connection: None,
            tools: Vec::new(),
            protocol_version: None,
            error: None,
            connection_revision: 0,
        }
    }

    fn clear_connection(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.service.cancellation_token().cancel();
        }
        self.tools.clear();
        self.protocol_version = None;
        self.connection_revision = self.connection_revision.wrapping_add(1);
    }

    fn status(&self) -> McpServerStatus {
        McpServerStatus {
            server_id: self.row.id.clone(),
            display_name: self.row.display_name.clone(),
            server_url: self.row.server_url.clone(),
            allow_insecure_http: self.row.allow_insecure_http,
            enabled: self.row.enabled,
            position: self.row.position,
            state: self.state,
            tool_count: self.tools.len(),
            protocol_version: self.protocol_version.clone(),
            error: self.error.clone(),
            created_at_ms: self.row.created_at_ms,
            updated_at_ms: self.row.updated_at_ms,
        }
    }
}

pub(crate) struct McpManager {
    sessions: Mutex<std::collections::HashMap<String, McpServerSession>>,
}

fn connected_tools(
    sessions: &std::collections::HashMap<String, McpServerSession>,
    excluded_server_id: Option<&str>,
) -> Vec<(String, Arc<dyn Tool>)> {
    let mut connected: Vec<_> = sessions
        .iter()
        .filter(|(id, session)| {
            excluded_server_id != Some(id.as_str())
                && session.state == McpConnectionState::Connected
        })
        .collect();
    connected.sort_by_key(|(_, session)| session.row.position);
    connected
        .into_iter()
        .flat_map(|(id, session)| {
            session
                .tools
                .iter()
                .cloned()
                .map(|tool| (id.clone(), tool))
                .collect::<Vec<_>>()
        })
        .collect()
}

impl McpManager {
    pub(crate) fn new() -> Self {
        Self {
            sessions: Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub(crate) fn sync_from_storage(
        &self,
        storage: &crate::storage::Storage,
    ) -> Result<(), crate::error::CoreError> {
        let rows = storage.list_mcp_servers()?;
        let mut map = self.sessions.lock().map_err(|error| {
            crate::error::CoreError::internal(format!("mcp manager lock poisoned: {error}"))
        })?;
        for session in map.values_mut() {
            session.clear_connection();
        }
        map.clear();
        for row in rows {
            map.insert(row.id.clone(), McpServerSession::new(row));
        }
        Ok(())
    }

    pub(crate) fn sync_from_rows_and_runtime(
        &self,
        rows: Vec<crate::storage::mcp_servers::McpServerRow>,
        runtime: &ToolRuntime,
    ) -> Result<(), crate::error::CoreError> {
        let mut map = self.sessions.lock().map_err(|error| {
            crate::error::CoreError::internal(format!("mcp manager lock poisoned: {error}"))
        })?;
        runtime
            .replace_dynamic(Vec::new())
            .map_err(|error| crate::error::CoreError::tool(error.message, error.debug_context))?;
        for session in map.values_mut() {
            session.clear_connection();
        }
        map.clear();
        for row in rows {
            map.insert(row.id.clone(), McpServerSession::new(row));
        }
        Ok(())
    }

    pub(crate) async fn list_status(&self) -> Vec<McpServerStatus> {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut list: Vec<_> = sessions.values().map(|s| s.status()).collect();
        list.sort_by_key(|s| (s.position, s.created_at_ms));
        list
    }

    pub(crate) async fn get_status(&self, id: &str) -> Option<McpServerStatus> {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        sessions.get(id).map(|s| s.status())
    }

    pub(crate) async fn connect_server(
        &self,
        id: &str,
        runtime: &ToolRuntime,
        assets: &crate::asset::AssetStore,
    ) -> Result<McpServerStatus, ToolError> {
        let (server_url, allow_insecure_http, connection_revision) = {
            let mut sessions = self.sessions.lock().map_err(|error| {
                ToolError::execution(
                    "MCP runtime is unavailable.",
                    format!("mcp manager lock poisoned: {error}"),
                )
            })?;
            let session = sessions.get_mut(id).ok_or_else(|| {
                ToolError::invalid_arguments(
                    "MCP server not found.",
                    format!("no server with id {id}"),
                )
            })?;

            if !session.row.enabled {
                return Err(ToolError::invalid_arguments(
                    "Enable MCP before connecting.",
                    "MCP connect requested while disabled",
                ));
            }
            // Reusing a live connection preserves requests queued at the server.
            if session.state == McpConnectionState::Connected
                && session.connection.as_ref().is_some_and(|connection| {
                    !connection.service.is_closed()
                        && !connection.service.peer().is_transport_closed()
                })
            {
                return Ok(session.status());
            }
            validate_server_url(&session.row.server_url, session.row.allow_insecure_http)?;
            session.clear_connection();
            session.state = McpConnectionState::Connecting;
            session.error = None;
            let server_url = session.row.server_url.clone();
            let allow_insecure_http = session.row.allow_insecure_http;
            let connection_revision = session.connection_revision;

            let remaining_tools = connected_tools(&sessions, Some(id));
            if let Err(error) = runtime.replace_dynamic_from_sources(remaining_tools) {
                if let Some(session) = sessions.get_mut(id) {
                    session.state = McpConnectionState::Error;
                    session.error = Some(error.message.clone());
                }
                return Err(error);
            }
            (server_url, allow_insecure_http, connection_revision)
        };

        let result = match tokio::time::timeout(
            CONNECT_TIMEOUT,
            establish_connection(server_url, allow_insecure_http, assets),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(ToolError::execution(
                "MCP connection timed out.",
                format!("MCP connect and tools/list exceeded {CONNECT_TIMEOUT:?}"),
            )),
        };

        let mut sessions = self.sessions.lock().map_err(|error| {
            ToolError::execution(
                "MCP runtime is unavailable.",
                format!("mcp manager lock poisoned: {error}"),
            )
        })?;
        let is_current_attempt = sessions.get(id).is_some_and(|session| {
            session.connection_revision == connection_revision
                && session.state == McpConnectionState::Connecting
        });
        if !is_current_attempt {
            if let Ok((connection, _, _)) = result {
                connection.service.cancellation_token().cancel();
            }
            return Err(ToolError::execution(
                "MCP connection attempt was superseded.",
                format!("stale connection result for server {id}"),
            ));
        }

        match result {
            Ok((connection, tools, protocol_version)) => {
                let mut replacement = connected_tools(&sessions, Some(id));
                replacement.extend(tools.iter().cloned().map(|tool| (id.to_owned(), tool)));
                if let Err(error) = runtime.replace_dynamic_from_sources(replacement) {
                    connection.service.cancellation_token().cancel();
                    let session = sessions.get_mut(id).ok_or_else(|| {
                        ToolError::execution(
                            "MCP server disappeared during connection.",
                            format!("server {id} missing while applying tool registry"),
                        )
                    })?;
                    session.state = McpConnectionState::Error;
                    session.error = Some(error.message.clone());
                    return Err(error);
                }

                let session = sessions.get_mut(id).ok_or_else(|| {
                    ToolError::execution(
                        "MCP server disappeared during connection.",
                        format!("server {id} missing while storing connection"),
                    )
                })?;
                session.connection = Some(connection);
                session.tools = tools;
                session.protocol_version = Some(protocol_version);
                session.state = McpConnectionState::Connected;
                session.error = None;
                Ok(session.status())
            }
            Err(error) => {
                let session = sessions.get_mut(id).ok_or_else(|| {
                    ToolError::execution(
                        "MCP server disappeared during connection.",
                        format!("server {id} missing while storing connection error"),
                    )
                })?;
                session.state = McpConnectionState::Error;
                session.error = Some(error.message.clone());
                Err(error)
            }
        }
    }

    pub(crate) async fn disconnect_server(
        &self,
        id: &str,
        runtime: &ToolRuntime,
    ) -> Result<McpServerStatus, ToolError> {
        let mut sessions = self.sessions.lock().map_err(|error| {
            ToolError::execution(
                "MCP runtime is unavailable.",
                format!("mcp manager lock poisoned: {error}"),
            )
        })?;
        let session = sessions.get_mut(id).ok_or_else(|| {
            ToolError::invalid_arguments("MCP server not found.", format!("no server with id {id}"))
        })?;

        session.clear_connection();
        session.state = if session.row.enabled {
            McpConnectionState::Disconnected
        } else {
            McpConnectionState::Disabled
        };
        session.error = None;
        let status = session.status();

        runtime.replace_dynamic_from_sources(connected_tools(&sessions, None))?;

        Ok(status)
    }

    pub(crate) async fn apply_config_change(
        &self,
        id: &str,
        row: Option<&crate::storage::mcp_servers::McpServerRow>,
        runtime: &ToolRuntime,
    ) {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match row {
            None => {
                if let Some(mut session) = sessions.remove(id) {
                    session.clear_connection();
                    let _ = runtime.replace_dynamic_from_sources(connected_tools(&sessions, None));
                }
            }
            Some(row) => {
                if let Some(session) = sessions.get_mut(id) {
                    let transport_changed = session.row.server_url != row.server_url
                        || session.row.allow_insecure_http != row.allow_insecure_http;
                    let enabled_changed = session.row.enabled != row.enabled;
                    let disabled = !row.enabled;
                    session.row = row.clone();
                    if disabled || transport_changed || enabled_changed {
                        session.clear_connection();
                        session.state = if row.enabled {
                            McpConnectionState::Disconnected
                        } else {
                            McpConnectionState::Disabled
                        };
                        session.error = None;
                        let _ = runtime
                            .replace_dynamic_from_sources(connected_tools(&sessions, Some(id)));
                    }
                } else {
                    sessions.insert(id.to_owned(), McpServerSession::new(row.clone()));
                }
            }
        }
    }
}

async fn establish_connection(
    server_url: String,
    allow_insecure_http: bool,
    asset_store: &crate::asset::AssetStore,
) -> Result<(McpConnection, Vec<Arc<dyn Tool>>, String), ToolError> {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(server_url.clone()),
    );
    let auto_result = ClientInfo::default()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                legacy_version: Some(ProtocolVersion::V_2025_11_25),
            },
        )
        .await;

    let service = match auto_result {
        Ok(service) => service,
        Err(auto_error) => {
            tracing::info!(
                "MCP Auto lifecycle failed ({auto_error}), falling back to Initialize lifecycle"
            );
            let fallback_transport = StreamableHttpClientTransport::from_config(
                StreamableHttpClientTransportConfig::with_uri(server_url),
            );
            ClientInfo::default()
                .serve_with_lifecycle(fallback_transport, ClientLifecycleMode::Initialize)
                .await
                .map_err(|error| {
                    ToolError::execution(
                        "Could not connect to the MCP server.",
                        format!("rmcp lifecycle failed: {error} (auto error: {auto_error})"),
                    )
                })?
        }
    };
    let protocol_version = service
        .peer_info()
        .map(|info| info.protocol_version.to_string())
        .unwrap_or_else(|| "unknown".to_owned());
    let tools = service.list_all_tools().await.map_err(|error| {
        ToolError::execution(
            "Could not list MCP tools.",
            format!("rmcp tools/list failed: {error}"),
        )
    })?;
    let peer = service.peer().clone();
    let tools = tools
        .into_iter()
        .map(|tool| {
            let original_name = tool.name.into_owned();
            Arc::new(McpRemoteTool {
                definition: ToolDefinition {
                    name: provider_safe_tool_name(&original_name),
                    description: tool.description.map(Cow::into_owned).unwrap_or_default(),
                    input_schema: Value::Object((*tool.input_schema).clone()),
                },
                original_name,
                peer: peer.clone(),
                asset_store: asset_store.clone(),
                allow_insecure_http,
            }) as Arc<dyn Tool>
        })
        .collect();
    Ok((McpConnection { service }, tools, protocol_version))
}

fn provider_safe_tool_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if safe.is_empty() {
        "_".to_owned()
    } else {
        safe
    }
}

pub(crate) fn validate_server_url(
    server_url: &str,
    allow_insecure_http: bool,
) -> Result<(), ToolError> {
    let url = reqwest::Url::parse(server_url.trim()).map_err(|error| {
        ToolError::invalid_arguments(
            "MCP server URL is invalid.",
            format!("could not parse MCP server URL: {error}"),
        )
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ToolError::invalid_arguments(
            "MCP server URL must use HTTP or HTTPS.",
            format!("unsupported MCP URL scheme: {}", url.scheme()),
        ));
    }
    if url.scheme() == "http" && !allow_insecure_http {
        return Err(ToolError::invalid_arguments(
            "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
            "MCP server URL used unencrypted HTTP without explicit opt-in",
        ));
    }
    if url.host_str().is_none() {
        return Err(ToolError::invalid_arguments(
            "MCP server URL must include a host.",
            "MCP server URL had no host",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ToolError::invalid_arguments(
            "MCP server URL cannot contain credentials.",
            "MCP server URL included userinfo that would be persisted as ordinary configuration",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(ToolError::invalid_arguments(
            "MCP server URL cannot contain query parameters or fragments.",
            "MCP server URL included query or fragment data that would be persisted as ordinary configuration",
        ));
    }
    Ok(())
}

struct McpRemoteTool {
    definition: ToolDefinition,
    original_name: String,
    peer: Peer<RoleClient>,
    asset_store: crate::asset::AssetStore,
    allow_insecure_http: bool,
}

impl Tool for McpRemoteTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn execute(&self, input: Value, cancellation: CancellationToken) -> ToolFuture {
        let name = self.original_name.clone();
        let peer = self.peer.clone();
        let asset_store = self.asset_store.clone();
        let allow_insecure_http = self.allow_insecure_http;
        Box::pin(async move {
            let arguments = input.as_object().cloned().ok_or_else(|| {
                ToolError::invalid_arguments(
                    "MCP tool arguments must be a JSON object.",
                    format!("MCP tool {name} received non-object arguments"),
                )
            })?;
            let request = ClientRequest::CallToolRequest(CallToolRequest::new(
                CallToolRequestParams::new(name.clone()).with_arguments(arguments),
            ));
            let mut handle = peer
                .send_cancellable_request(request, PeerRequestOptions::no_options())
                .await
                .map_err(|error| mcp_call_error(&name, error))?;
            let response = tokio::select! {
                biased;
                () = cancellation.cancelled() => {
                    let _ = handle.cancel(Some("Kevera generation cancelled".to_owned())).await;
                    return Ok(ToolExecution::Cancelled);
                }
                response = &mut handle.rx => response
                    .map_err(|_| ToolError::execution(
                        "MCP tool connection closed.",
                        format!("rmcp response channel closed while calling {name}"),
                    ))?
                    .map_err(|error| mcp_call_error(&name, error))?,
            };
            let response = match response {
                ServerResult::CallToolResult(result) => CallToolResponse::Complete(result),
                ServerResult::InputRequiredResult(result) => {
                    CallToolResponse::InputRequired(result)
                }
                ServerResult::CreateTaskResult(result) => CallToolResponse::Task(result),
                _ => {
                    return Err(ToolError::execution(
                        "MCP server returned an unexpected response.",
                        format!("unexpected rmcp response while calling {name}"),
                    ));
                }
            };
            let execution = map_call_response(&name, response, &asset_store)?;
            image_links::materialize(execution, &asset_store, allow_insecure_http, cancellation)
                .await
        })
    }
}

fn map_call_response(
    name: &str,
    response: CallToolResponse,
    asset_store: &crate::asset::AssetStore,
) -> Result<ToolExecution, ToolError> {
    match response {
        CallToolResponse::Complete(result) => map_call_result(result, asset_store),
        CallToolResponse::InputRequired(_) => Err(ToolError::execution(
            "This MCP tool requires an unsupported interactive input round.",
            format!("MCP tool {name} returned input_required"),
        )),
        CallToolResponse::Task(_) => Err(ToolError::execution(
            "This MCP tool returned an unsupported long-running task.",
            format!("MCP tool {name} returned a task result"),
        )),
        _ => Err(ToolError::execution(
            "This MCP tool returned an unsupported result type.",
            format!("MCP tool {name} returned an unknown CallToolResponse variant"),
        )),
    }
}

fn map_call_result(
    result: rmcp::model::CallToolResult,
    asset_store: &crate::asset::AssetStore,
) -> Result<ToolExecution, ToolError> {
    for block in &result.content {
        match block {
            ContentBlock::Text(_) | ContentBlock::Image(_) => {}
            ContentBlock::Audio(_) | ContentBlock::Resource(_) | ContentBlock::ResourceLink(_) => {
                return Err(ToolError::execution(
                    "This MCP tool returned unsupported non-text content.",
                    "MCP Audio, Resource, and ResourceLink content require the future artifact pipeline",
                ));
            }
            _ => {
                return Err(ToolError::execution(
                    "This MCP tool returned an unsupported content type.",
                    "MCP CallToolResult contained an unknown ContentBlock variant",
                ));
            }
        }
    }

    let is_error = result.is_error.unwrap_or(false);
    let structured_content = result.structured_content;
    let mut materialized = MaterializedAttachmentGuard::new(asset_store);
    let mut content = Vec::with_capacity(result.content.len());
    for block in result.content {
        match block {
            ContentBlock::Text(text) => {
                let duplicates_structured = structured_content.as_ref().is_some_and(|structured| {
                    serde_json::from_str::<Value>(&text.text).ok().as_ref() == Some(structured)
                });
                if !duplicates_structured {
                    content.push(json!({"type": "text", "text": text.text}));
                }
            }
            ContentBlock::Image(image) if !is_error => {
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(image.data.trim())
                    .map_err(|e| {
                        ToolError::execution(
                            "Failed to decode MCP image content base64.",
                            format!("base64 decode failed: {e}"),
                        )
                    })?;
                let attachment = crate::asset::materialize_image_bytes(asset_store, &bytes)
                    .map_err(|e| {
                        ToolError::execution(
                            "Failed to materialize MCP image content.",
                            e.debug_context,
                        )
                    })?;
                content.push(json!({
                    "type": "text",
                    "text": format!("[generated image: {}]", attachment.attachment_id),
                }));
                materialized.push(attachment);
            }
            ContentBlock::Image(_) => {}
            _ => unreachable!("unsupported MCP content was rejected before materialization"),
        }
    }
    let output = match structured_content {
        Some(structured_content) if content.is_empty() => structured_content,
        Some(structured_content) => json!({
            "structured_content": structured_content,
            "content": content,
        }),
        None => json!({"content": content}),
    };

    if is_error {
        let message = tool_failure_message(&output);
        Ok(ToolExecution::Result(ToolResult::Failure {
            error: ToolError::execution(message, "MCP tools/call returned isError=true"),
        }))
    } else {
        Ok(ToolExecution::Result(ToolResult::Success {
            output,
            attachments: materialized.release(),
        }))
    }
}

struct MaterializedAttachmentGuard<'a> {
    asset_store: &'a crate::asset::AssetStore,
    attachments: Vec<crate::tool::ToolAttachment>,
    released: bool,
}

impl<'a> MaterializedAttachmentGuard<'a> {
    fn new(asset_store: &'a crate::asset::AssetStore) -> Self {
        Self {
            asset_store,
            attachments: Vec::new(),
            released: false,
        }
    }

    fn push(&mut self, attachment: crate::tool::ToolAttachment) {
        self.attachments.push(attachment);
    }

    fn release(mut self) -> Vec<crate::tool::ToolAttachment> {
        self.released = true;
        std::mem::take(&mut self.attachments)
    }
}

impl Drop for MaterializedAttachmentGuard<'_> {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        for attachment in &self.attachments {
            let relative_path = crate::asset::tool_attachment_relative_path(attachment);
            let _ = self.asset_store.delete_file(&relative_path);
        }
    }
}

fn tool_failure_message(output: &Value) -> String {
    if let Some(content) = output.get("content").and_then(Value::as_array) {
        let text = content
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n");
        if !text.is_empty() {
            return text;
        }
    }
    format!("MCP tool reported failure: {output}")
}

fn mcp_call_error(name: &str, error: impl std::fmt::Display) -> ToolError {
    ToolError::execution(
        "Could not execute the MCP tool.",
        format!("rmcp tools/call failed for {name}: {error}"),
    )
}

#[cfg(test)]
pub(crate) mod tests;
