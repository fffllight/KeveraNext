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
#[cfg(test)]
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

use crate::tool::{
    Tool, ToolDefinition, ToolError, ToolExecution, ToolFuture, ToolResult, ToolRuntime,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct McpConfig {
    pub enabled: bool,
    pub server_url: String,
    pub allow_insecure_http: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum McpConnectionState {
    Disabled,
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct McpStatus {
    pub config: McpConfig,
    pub state: McpConnectionState,
    pub tool_count: usize,
    pub protocol_version: Option<String>,
    pub error: Option<String>,
}

type McpService = RunningService<RoleClient, ClientInfo>;

struct McpConnection {
    service: McpService,
}

#[cfg(test)]
struct McpState {
    config: McpConfig,
    connection_state: McpConnectionState,
    connection: Option<McpConnection>,
    tool_count: usize,
    protocol_version: Option<String>,
    error: Option<String>,
}

#[cfg(test)]
impl McpState {
    fn new(config: McpConfig) -> Self {
        let connection_state = if config.enabled {
            McpConnectionState::Disconnected
        } else {
            McpConnectionState::Disabled
        };
        Self {
            config,
            connection_state,
            connection: None,
            tool_count: 0,
            protocol_version: None,
            error: None,
        }
    }

    fn status(&self) -> McpStatus {
        McpStatus {
            config: self.config.clone(),
            state: self.connection_state,
            tool_count: self.tool_count,
            protocol_version: self.protocol_version.clone(),
            error: self.error.clone(),
        }
    }

    fn clear_connection(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.service.cancellation_token().cancel();
        }
        self.tool_count = 0;
        self.protocol_version = None;
    }
}

#[cfg(test)]
pub(crate) struct McpClient {
    state: AsyncMutex<McpState>,
}

#[cfg(test)]
impl McpClient {
    pub(crate) fn new(config: McpConfig) -> Self {
        Self {
            state: AsyncMutex::new(McpState::new(config)),
        }
    }

    pub(crate) async fn status(&self) -> McpStatus {
        self.state.lock().await.status()
    }

    pub(crate) async fn connect(
        &self,
        runtime: &ToolRuntime,
        asset_store: &crate::asset::AssetStore,
    ) -> Result<McpStatus, ToolError> {
        let mut state = self.state.lock().await;
        if !state.config.enabled {
            return Err(ToolError::invalid_arguments(
                "Enable MCP before connecting.",
                "MCP connect requested while disabled",
            ));
        }
        validate_server_url(&state.config.server_url, state.config.allow_insecure_http)?;
        state.clear_connection();
        runtime.clear_dynamic()?;
        state.connection_state = McpConnectionState::Connecting;
        state.error = None;

        let result = match tokio::time::timeout(
            CONNECT_TIMEOUT,
            establish_connection(state.config.server_url.clone(), asset_store),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(ToolError::execution(
                "MCP connection timed out.",
                format!("MCP connect and tools/list exceeded {CONNECT_TIMEOUT:?}"),
            )),
        }
        .and_then(|(connection, tools, protocol_version)| {
            let tool_count = tools.len();
            runtime.replace_dynamic(tools)?;
            Ok((connection, protocol_version, tool_count))
        });

        match result {
            Ok((connection, protocol_version, tool_count)) => {
                state.connection_state = McpConnectionState::Connected;
                state.connection = Some(connection);
                state.protocol_version = Some(protocol_version);
                state.tool_count = tool_count;
                state.error = None;
                Ok(state.status())
            }
            Err(error) => {
                state.connection_state = McpConnectionState::Error;
                state.error = Some(error.message.clone());
                Err(error)
            }
        }
    }

    pub(crate) async fn disconnect(&self, runtime: &ToolRuntime) -> Result<McpStatus, ToolError> {
        let mut state = self.state.lock().await;
        state.clear_connection();
        runtime.clear_dynamic()?;
        state.connection_state = if state.config.enabled {
            McpConnectionState::Disconnected
        } else {
            McpConnectionState::Disabled
        };
        state.error = None;
        Ok(state.status())
    }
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
        let (server_url, connection_revision) = {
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
            validate_server_url(&session.row.server_url, session.row.allow_insecure_http)?;
            session.clear_connection();
            session.state = McpConnectionState::Connecting;
            session.error = None;
            let server_url = session.row.server_url.clone();
            let connection_revision = session.connection_revision;

            let remaining_tools = connected_tools(&sessions, Some(id));
            if let Err(error) = runtime.replace_dynamic_from_sources(remaining_tools) {
                if let Some(session) = sessions.get_mut(id) {
                    session.state = McpConnectionState::Error;
                    session.error = Some(error.message.clone());
                }
                return Err(error);
            }
            (server_url, connection_revision)
        };

        let result =
            match tokio::time::timeout(CONNECT_TIMEOUT, establish_connection(server_url, assets))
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
                    let url_changed = session.row.server_url != row.server_url;
                    let enabled_changed = session.row.enabled != row.enabled;
                    let disabled = !row.enabled;
                    session.row = row.clone();
                    if disabled || url_changed || enabled_changed {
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
    asset_store: &crate::asset::AssetStore,
) -> Result<(McpConnection, Vec<Arc<dyn Tool>>, String), ToolError> {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(server_url),
    );
    let service = ClientInfo::default()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                legacy_version: Some(ProtocolVersion::V_2025_11_25),
            },
        )
        .await
        .map_err(|error| {
            ToolError::execution(
                "Could not connect to the MCP server.",
                format!("rmcp lifecycle failed: {error}"),
            )
        })?;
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
            Arc::new(McpRemoteTool {
                definition: ToolDefinition {
                    name: tool.name.into_owned(),
                    description: tool.description.map(Cow::into_owned).unwrap_or_default(),
                    input_schema: Value::Object((*tool.input_schema).clone()),
                },
                peer: peer.clone(),
                asset_store: asset_store.clone(),
            }) as Arc<dyn Tool>
        })
        .collect();
    Ok((McpConnection { service }, tools, protocol_version))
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
    peer: Peer<RoleClient>,
    asset_store: crate::asset::AssetStore,
}

impl Tool for McpRemoteTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn execute(&self, input: Value, cancellation: CancellationToken) -> ToolFuture {
        let name = self.definition.name.clone();
        let peer = self.peer.clone();
        let asset_store = self.asset_store.clone();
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
            map_call_response(&name, response, &asset_store)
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
pub(crate) mod tests {
    use std::{borrow::Cow, sync::Arc};

    use axum::Router;
    use rmcp::{
        ErrorData as McpError, RoleServer, ServerHandler,
        model::{
            CallToolResult, CreateTaskResult, DiscoverResult, ErrorCode, InputRequiredResult,
            ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerInfo, Task,
            TaskStatus, Tool as McpTool,
        },
        service::RequestContext,
        transport::streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
        },
    };
    use tokio::sync::Notify;

    use super::*;

    #[derive(Clone)]
    struct TestMcpHandler {
        legacy: bool,
        delay_started: Arc<Notify>,
    }

    impl TestMcpHandler {
        fn tool(name: &'static str) -> McpTool {
            McpTool::new(
                name,
                format!("Test tool {name}"),
                serde_json::json!({
                    "type": "object",
                    "properties": {"text": {"type": "string"}}
                })
                .as_object()
                .unwrap()
                .clone(),
            )
        }
    }

    impl ServerHandler for TestMcpHandler {
        fn get_info(&self) -> ServerInfo {
            ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
        }

        fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
            if self.legacy {
                Cow::Borrowed(ProtocolVersion::KNOWN_VERSIONS)
            } else {
                Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
            }
        }

        async fn discover(
            &self,
            _context: RequestContext<RoleServer>,
        ) -> Result<DiscoverResult, McpError> {
            if self.legacy {
                Err(McpError::new(
                    ErrorCode::METHOD_NOT_FOUND,
                    "Method not found",
                    None,
                ))
            } else {
                Ok(DiscoverResult::from_server_info(
                    vec![ProtocolVersion::V_2026_07_28],
                    self.get_info(),
                ))
            }
        }

        async fn list_tools(
            &self,
            request: Option<PaginatedRequestParams>,
            _context: RequestContext<RoleServer>,
        ) -> Result<ListToolsResult, McpError> {
            if request.and_then(|request| request.cursor).is_none() {
                let mut result = ListToolsResult::with_all_items(vec![Self::tool("echo")]);
                result.next_cursor = Some("page-2".to_owned());
                Ok(result)
            } else {
                Ok(ListToolsResult::with_all_items(vec![
                    Self::tool("structured"),
                    Self::tool("tool_error"),
                    Self::tool("delay"),
                    Self::tool("protocol_error"),
                ]))
            }
        }

        async fn call_tool(
            &self,
            request: CallToolRequestParams,
            context: RequestContext<RoleServer>,
        ) -> Result<CallToolResponse, McpError> {
            match request.name.as_ref() {
                "echo" => {
                    let text = request
                        .arguments
                        .as_ref()
                        .and_then(|arguments| arguments.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
                }
                "structured" => Ok(CallToolResult::structured(json!({"answer": 42})).into()),
                "tool_error" => {
                    Ok(CallToolResult::error(vec![ContentBlock::text("invalid query")]).into())
                }
                "delay" => {
                    self.delay_started.notify_one();
                    context.ct.cancelled().await;
                    Ok(CallToolResult::success(vec![ContentBlock::text("cancelled")]).into())
                }
                "protocol_error" => Err(McpError::internal_error(
                    "test transport/protocol failure",
                    None,
                )),
                _ => Err(McpError::invalid_params("unknown test tool", None)),
            }
        }
    }

    pub(crate) struct TestServer {
        pub(crate) url: String,
        cancellation: CancellationToken,
        pub(crate) delay_started: Arc<Notify>,
        task: Option<tokio::task::JoinHandle<()>>,
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.cancellation.cancel();
        }
    }

    impl TestServer {
        async fn shutdown(mut self) {
            self.cancellation.cancel();
            if let Some(task) = self.task.take() {
                task.await.unwrap();
            }
        }
    }

    pub(crate) async fn spawn_server(legacy: bool) -> TestServer {
        let cancellation = CancellationToken::new();
        let delay_started = Arc::new(Notify::new());
        let handler = TestMcpHandler {
            legacy,
            delay_started: Arc::clone(&delay_started),
        };
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(legacy)
            .with_json_response(true)
            .with_cancellation_token(cancellation.child_token());
        let service: StreamableHttpService<TestMcpHandler, LocalSessionManager> =
            StreamableHttpService::new(move || Ok(handler.clone()), Default::default(), config);
        let router = Router::new().nest_service("/mcp", service);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn({
            let cancellation = cancellation.clone();
            async move {
                let _ = axum::serve(listener, router)
                    .with_graceful_shutdown(async move { cancellation.cancelled_owned().await })
                    .await;
            }
        });
        TestServer {
            url: format!("http://{address}/mcp"),
            cancellation,
            delay_started,
            task: Some(task),
        }
    }

    fn tool_call(name: &str, arguments: Value) -> crate::tool::ToolCall {
        crate::tool::ToolCall {
            id: format!("call-{name}"),
            name: name.to_owned(),
            arguments,
        }
    }

    #[test]
    fn server_url_accepts_only_http_and_https() {
        assert!(validate_server_url("http://10.0.2.2:8000/mcp", false).is_err());
        assert!(validate_server_url("http://10.0.2.2:8000/mcp", true).is_ok());
        assert!(validate_server_url("https://example.com/mcp", false).is_ok());
        assert!(validate_server_url("file:///tmp/mcp", true).is_err());
        assert!(validate_server_url("javascript:alert(1)", true).is_err());
        assert!(validate_server_url("https://secret@example.com/mcp", false).is_err());
        assert!(validate_server_url("https://example.com/mcp?token=secret", false).is_err());
        assert!(validate_server_url("https://example.com/mcp#secret", false).is_err());
    }

    #[test]
    fn input_required_and_task_results_fail_explicitly() {
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        let input_error = map_call_response(
            "interactive",
            CallToolResponse::InputRequired(InputRequiredResult::new(
                None,
                Some("state".to_owned()),
            )),
            &store,
        )
        .unwrap_err();
        assert!(input_error.message.contains("interactive input"));

        let task_error = map_call_response(
            "background",
            CallToolResponse::Task(CreateTaskResult::new(Task::new(
                "task-1",
                TaskStatus::Working,
                "2026-09-02T00:00:00Z",
                "2026-09-02T00:00:00Z",
            ))),
            &store,
        )
        .unwrap_err();
        assert!(task_error.message.contains("long-running task"));
    }

    #[tokio::test]
    async fn modern_connect_paginates_maps_results_and_disconnects_atomically() {
        let server = spawn_server(false).await;
        let runtime = ToolRuntime::empty();
        let client = McpClient::new(McpConfig {
            enabled: true,
            server_url: server.url.clone(),
            allow_insecure_http: true,
        });
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();

        let status = client.connect(&runtime, &store).await.unwrap();
        assert_eq!(status.state, McpConnectionState::Connected);
        assert_eq!(status.protocol_version.as_deref(), Some("2026-07-28"));
        assert_eq!(status.tool_count, 5);
        assert_eq!(runtime.definitions().len(), 5);

        assert_eq!(
            runtime
                .execute(
                    &tool_call("structured", json!({})),
                    CancellationToken::new(),
                )
                .await
                .unwrap(),
            ToolExecution::Result(ToolResult::Success {
                output: json!({"answer": 42}),
                attachments: Vec::new(),
            })
        );
        assert_eq!(
            runtime
                .execute(
                    &tool_call("echo", json!({"text": "hello"})),
                    CancellationToken::new(),
                )
                .await
                .unwrap(),
            ToolExecution::Result(ToolResult::Success {
                output: json!({
                    "content": [{"type": "text", "text": "hello"}]
                }),
                attachments: Vec::new(),
            })
        );
        assert!(matches!(
            runtime
                .execute(
                    &tool_call("tool_error", json!({})),
                    CancellationToken::new(),
                )
                .await,
            Ok(ToolExecution::Result(ToolResult::Failure {
                error: ToolError { message, .. }
            })) if message == "invalid query"
        ));

        let status = client.disconnect(&runtime).await.unwrap();
        assert_eq!(status.state, McpConnectionState::Disconnected);
        assert!(runtime.definitions().is_empty());

        let status = client.connect(&runtime, &store).await.unwrap();
        assert_eq!(status.state, McpConnectionState::Connected);
        assert_eq!(status.tool_count, 5);
        assert_eq!(runtime.definitions().len(), 5);
    }

    #[tokio::test]
    async fn auto_lifecycle_falls_back_to_legacy_initialize() {
        let server = spawn_server(true).await;
        let runtime = ToolRuntime::empty();
        let client = McpClient::new(McpConfig {
            enabled: true,
            server_url: server.url.clone(),
            allow_insecure_http: true,
        });
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();

        let status = client.connect(&runtime, &store).await.unwrap();
        assert_eq!(status.protocol_version.as_deref(), Some("2025-11-25"));
        assert_eq!(status.tool_count, 5);
    }

    #[tokio::test]
    async fn collision_rejects_the_entire_remote_snapshot() {
        let server = spawn_server(false).await;
        let runtime = ToolRuntime::with_echo();
        let client = McpClient::new(McpConfig {
            enabled: true,
            server_url: server.url.clone(),
            allow_insecure_http: true,
        });
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();

        let error = client.connect(&runtime, &store).await.unwrap_err();
        assert!(error.message.contains("Duplicate tool name"));
        assert_eq!(runtime.definitions().len(), 1);
        assert_eq!(runtime.definitions()[0].name, "echo");
        assert_eq!(client.status().await.state, McpConnectionState::Error);
    }

    #[tokio::test]
    async fn transport_failure_is_a_fatal_tool_error() {
        let server = spawn_server(false).await;
        let runtime = ToolRuntime::empty();
        let client = McpClient::new(McpConfig {
            enabled: true,
            server_url: server.url.clone(),
            allow_insecure_http: true,
        });
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        client.connect(&runtime, &store).await.unwrap();
        server.shutdown().await;

        let error = runtime
            .execute(
                &tool_call("echo", json!({"text": "unreachable"})),
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.kind, crate::tool::ToolErrorKind::Execution);
        assert_eq!(error.message, "Could not execute the MCP tool.");
        assert!(
            error
                .debug_context
                .contains("rmcp tools/call failed for echo")
        );
    }

    #[tokio::test]
    async fn cancellation_stops_waiting_and_sends_the_sdk_cancel_signal() {
        let server = spawn_server(false).await;
        let runtime = Arc::new(ToolRuntime::empty());
        let client = McpClient::new(McpConfig {
            enabled: true,
            server_url: server.url.clone(),
            allow_insecure_http: true,
        });
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        client.connect(&runtime, &store).await.unwrap();
        let cancellation = CancellationToken::new();
        let task_runtime = Arc::clone(&runtime);
        let task_cancellation = cancellation.clone();
        let task = tokio::spawn(async move {
            task_runtime
                .execute(&tool_call("delay", json!({})), task_cancellation)
                .await
        });
        server.delay_started.notified().await;
        cancellation.cancel();
        assert_eq!(task.await.unwrap().unwrap(), ToolExecution::Cancelled);
    }

    const TEST_PNG_BYTES: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn mcp_image_content_materializes_to_generated_asset() {
        use base64::Engine;
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(TEST_PNG_BYTES);
        let call_result =
            CallToolResult::success(vec![ContentBlock::image(b64.clone(), "image/png")]);

        let execution = map_call_result(call_result, &store).unwrap();
        match execution {
            ToolExecution::Result(ToolResult::Success {
                output,
                attachments,
            }) => {
                assert_eq!(attachments.len(), 1);
                assert_eq!(attachments[0].mime_type, "image/png");
                assert_eq!(attachments[0].width, 1);
                assert_eq!(attachments[0].height, 1);

                // Verify file exists in assets_dir
                let asset_file = store
                    .assets_dir()
                    .join(format!("{}.png", attachments[0].attachment_id));
                assert!(asset_file.exists());

                // Verify output JSON contains summary and not raw base64
                let output_str = output.to_string();
                assert!(!output_str.contains(&b64));
                assert!(output_str.contains(&format!(
                    "[generated image: {}]",
                    attachments[0].attachment_id
                )));
            }
            other => panic!("expected ToolResult::Success, got {:?}", other),
        }
    }

    #[test]
    fn structured_mcp_result_still_materializes_image_attachments() {
        use base64::Engine;
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        let image = base64::engine::general_purpose::STANDARD.encode(TEST_PNG_BYTES);
        let mut call_result = CallToolResult::structured(json!({"answer": 42}));
        call_result.content = vec![ContentBlock::image(image, "image/png")];

        let execution = map_call_result(call_result, &store).unwrap();
        match execution {
            ToolExecution::Result(ToolResult::Success {
                output,
                attachments,
            }) => {
                assert_eq!(attachments.len(), 1);
                assert_eq!(output["structured_content"], json!({"answer": 42}));
                assert!(
                    output["content"][0]["text"]
                        .as_str()
                        .unwrap()
                        .contains(&attachments[0].attachment_id)
                );
            }
            other => panic!("expected ToolResult::Success, got {other:?}"),
        }
        assert_eq!(std::fs::read_dir(store.assets_dir()).unwrap().count(), 1);
    }

    #[test]
    fn failed_mcp_result_and_partial_decode_leave_no_asset_files() {
        use base64::Engine;
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        let image = base64::engine::general_purpose::STANDARD.encode(TEST_PNG_BYTES);

        let failed = CallToolResult::error(vec![ContentBlock::image(image.clone(), "image/png")]);
        assert!(matches!(
            map_call_result(failed, &store).unwrap(),
            ToolExecution::Result(ToolResult::Failure { .. })
        ));
        assert_eq!(std::fs::read_dir(store.assets_dir()).unwrap().count(), 0);

        let partial = CallToolResult::success(vec![
            ContentBlock::image(image, "image/png"),
            ContentBlock::image("not-base64", "image/png"),
        ]);
        assert!(map_call_result(partial, &store).is_err());
        assert_eq!(std::fs::read_dir(store.assets_dir()).unwrap().count(), 0);
    }

    #[test]
    fn mcp_invalid_image_bytes_fail_with_execution_error() {
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        // Invalid base64
        let bad_b64 =
            CallToolResult::success(vec![ContentBlock::image("invalid-base64!!", "image/png")]);
        let err = map_call_result(bad_b64, &store).unwrap_err();
        assert_eq!(err.kind, crate::tool::ToolErrorKind::Execution);

        // Valid base64 but invalid image bytes
        use base64::Engine;
        let non_image_b64 = base64::engine::general_purpose::STANDARD.encode(b"not an image");
        let bad_image =
            CallToolResult::success(vec![ContentBlock::image(non_image_b64, "image/png")]);
        let err = map_call_result(bad_image, &store).unwrap_err();
        assert_eq!(err.kind, crate::tool::ToolErrorKind::Execution);
    }

    #[test]
    fn mcp_audio_resource_still_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let store = crate::asset::AssetStore::new(temp.path()).unwrap();
        let audio = CallToolResult::success(vec![ContentBlock::audio("c29tZQ==", "audio/wav")]);
        let err = map_call_result(audio, &store).unwrap_err();
        assert_eq!(err.kind, crate::tool::ToolErrorKind::Execution);
        assert_eq!(
            err.message,
            "This MCP tool returned unsupported non-text content."
        );
        assert_eq!(
            err.debug_context,
            "MCP Audio, Resource, and ResourceLink content require the future artifact pipeline"
        );
    }

    #[derive(Clone)]
    struct CustomMcpHandler {
        tool_names: Vec<&'static str>,
    }

    impl ServerHandler for CustomMcpHandler {
        fn get_info(&self) -> ServerInfo {
            ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
        }

        fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
            Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
        }

        async fn list_tools(
            &self,
            _request: Option<PaginatedRequestParams>,
            _context: RequestContext<RoleServer>,
        ) -> Result<ListToolsResult, McpError> {
            let tools = self
                .tool_names
                .iter()
                .map(|name| TestMcpHandler::tool(name))
                .collect();
            Ok(ListToolsResult::with_all_items(tools))
        }

        async fn call_tool(
            &self,
            _request: CallToolRequestParams,
            _context: RequestContext<RoleServer>,
        ) -> Result<CallToolResponse, McpError> {
            Ok(CallToolResult::success(vec![ContentBlock::text("ok")]).into())
        }
    }

    pub(crate) async fn spawn_custom_server(tools: Vec<&'static str>) -> TestServer {
        let cancellation = CancellationToken::new();
        let delay_started = Arc::new(Notify::new());
        let handler = CustomMcpHandler { tool_names: tools };
        let config = StreamableHttpServerConfig::default()
            .with_json_response(true)
            .with_cancellation_token(cancellation.child_token());
        let service: StreamableHttpService<CustomMcpHandler, LocalSessionManager> =
            StreamableHttpService::new(move || Ok(handler.clone()), Default::default(), config);
        let router = Router::new().nest_service("/mcp", service);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn({
            let cancellation = cancellation.clone();
            async move {
                let _ = axum::serve(listener, router)
                    .with_graceful_shutdown(async move { cancellation.cancelled_owned().await })
                    .await;
            }
        });
        TestServer {
            url: format!("http://{address}/mcp"),
            cancellation,
            delay_started,
            task: Some(task),
        }
    }

    async fn spawn_hanging_server() -> TestServer {
        let cancellation = CancellationToken::new();
        let delay_started = Arc::new(Notify::new());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn({
            let cancellation = cancellation.clone();
            let delay_started = Arc::clone(&delay_started);
            async move {
                if let Ok((stream, _)) = listener.accept().await {
                    delay_started.notify_one();
                    cancellation.cancelled().await;
                    drop(stream);
                }
            }
        });
        TestServer {
            url: format!("http://{address}/mcp"),
            cancellation,
            delay_started,
            task: Some(task),
        }
    }

    #[tokio::test]
    async fn two_servers_connect_aggregates_all_tools() {
        let server1 = spawn_custom_server(vec!["s1_tool_a", "s1_tool_b"]).await;
        let server2 = spawn_custom_server(vec!["s2_tool_x", "s2_tool_y", "s2_tool_z"]).await;

        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let temp = tempfile::tempdir().unwrap();
        let assets = crate::asset::AssetStore::new(temp.path()).unwrap();

        let row1 = crate::storage::mcp_servers::McpServerRow {
            id: "s1".to_owned(),
            display_name: "Server 1".to_owned(),
            server_url: server1.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        let row2 = crate::storage::mcp_servers::McpServerRow {
            id: "s2".to_owned(),
            display_name: "Server 2".to_owned(),
            server_url: server2.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
        };
        manager
            .apply_config_change("s1", Some(&row1), &runtime)
            .await;
        manager
            .apply_config_change("s2", Some(&row2), &runtime)
            .await;

        let res1 = manager
            .connect_server("s1", &runtime, &assets)
            .await
            .unwrap();
        assert_eq!(res1.state, McpConnectionState::Connected);
        assert_eq!(res1.tool_count, 2);

        let res2 = manager
            .connect_server("s2", &runtime, &assets)
            .await
            .unwrap();
        assert_eq!(res2.state, McpConnectionState::Connected);
        assert_eq!(res2.tool_count, 3);

        assert_eq!(runtime.definitions().len(), 5);
        let statuses = manager.list_status().await;
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].tool_count, 2);
        assert_eq!(statuses[1].tool_count, 3);
    }

    #[tokio::test]
    async fn reconnect_replaces_its_own_tools_without_a_false_collision() {
        let server = spawn_custom_server(vec!["stable_tool"]).await;
        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let temp = tempfile::tempdir().unwrap();
        let assets = crate::asset::AssetStore::new(temp.path()).unwrap();
        let row = crate::storage::mcp_servers::McpServerRow {
            id: "server".to_owned(),
            display_name: "Server".to_owned(),
            server_url: server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        manager
            .apply_config_change("server", Some(&row), &runtime)
            .await;

        manager
            .connect_server("server", &runtime, &assets)
            .await
            .unwrap();
        manager
            .connect_server("server", &runtime, &assets)
            .await
            .unwrap();

        assert_eq!(runtime.definitions().len(), 1);
        assert_eq!(runtime.definitions()[0].name, "stable_tool");

        server.shutdown().await;
        assert!(
            manager
                .connect_server("server", &runtime, &assets)
                .await
                .is_err()
        );
        assert!(runtime.definitions().is_empty());
    }

    #[tokio::test]
    async fn slow_connection_does_not_block_status_reads() {
        let server = spawn_hanging_server().await;
        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let temp = tempfile::tempdir().unwrap();
        let assets = crate::asset::AssetStore::new(temp.path()).unwrap();
        let row = crate::storage::mcp_servers::McpServerRow {
            id: "slow".to_owned(),
            display_name: "Slow".to_owned(),
            server_url: server.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        manager
            .apply_config_change("slow", Some(&row), &runtime)
            .await;

        {
            let connect = manager.connect_server("slow", &runtime, &assets);
            tokio::pin!(connect);
            let read_status = async {
                server.delay_started.notified().await;
                tokio::time::timeout(Duration::from_millis(500), manager.get_status("slow"))
                    .await
                    .expect("status read must not wait for the network timeout")
                    .unwrap()
            };
            tokio::pin!(read_status);
            let status = tokio::select! {
                result = &mut connect => panic!("slow connection unexpectedly finished: {result:?}"),
                status = &mut read_status => status,
            };
            assert_eq!(status.state, McpConnectionState::Connecting);
        }

        server.shutdown().await;
    }

    #[tokio::test]
    async fn tool_name_conflict_rejects_second_server_and_preserves_first() {
        let server1 = spawn_custom_server(vec!["conflict_tool", "s1_unique"]).await;
        let server2 = spawn_custom_server(vec!["conflict_tool", "s2_unique"]).await;

        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let temp = tempfile::tempdir().unwrap();
        let assets = crate::asset::AssetStore::new(temp.path()).unwrap();

        let row1 = crate::storage::mcp_servers::McpServerRow {
            id: "s1".to_owned(),
            display_name: "Server 1".to_owned(),
            server_url: server1.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        let row2 = crate::storage::mcp_servers::McpServerRow {
            id: "s2".to_owned(),
            display_name: "Server 2".to_owned(),
            server_url: server2.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
        };
        manager
            .apply_config_change("s1", Some(&row1), &runtime)
            .await;
        manager
            .apply_config_change("s2", Some(&row2), &runtime)
            .await;

        let res1 = manager
            .connect_server("s1", &runtime, &assets)
            .await
            .unwrap();
        assert_eq!(res1.state, McpConnectionState::Connected);
        assert_eq!(runtime.definitions().len(), 2);

        let res2 = manager.connect_server("s2", &runtime, &assets).await;
        assert!(res2.is_err());
        let err2 = res2.unwrap_err();
        assert!(err2.message.contains("Duplicate tool name: conflict_tool"));

        let status2 = manager.get_status("s2").await.unwrap();
        assert_eq!(status2.state, McpConnectionState::Error);
        assert!(
            status2
                .error
                .unwrap()
                .contains("Duplicate tool name: conflict_tool")
        );

        // Server 1 tools in runtime remain intact
        assert_eq!(runtime.definitions().len(), 2);
    }

    #[tokio::test]
    async fn failed_server_isolation_does_not_affect_healthy_server() {
        let server_healthy = spawn_custom_server(vec!["healthy_tool"]).await;

        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let temp = tempfile::tempdir().unwrap();
        let assets = crate::asset::AssetStore::new(temp.path()).unwrap();

        let row_dead = crate::storage::mcp_servers::McpServerRow {
            id: "dead".to_owned(),
            display_name: "Dead Server".to_owned(),
            server_url: "http://127.0.0.1:9/mcp".to_owned(),
            allow_insecure_http: true,
            enabled: true,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        let row_healthy = crate::storage::mcp_servers::McpServerRow {
            id: "healthy".to_owned(),
            display_name: "Healthy Server".to_owned(),
            server_url: server_healthy.url.clone(),
            allow_insecure_http: true,
            enabled: true,
            position: 1,
            created_at_ms: 2000,
            updated_at_ms: 2000,
        };
        manager
            .apply_config_change("dead", Some(&row_dead), &runtime)
            .await;
        manager
            .apply_config_change("healthy", Some(&row_healthy), &runtime)
            .await;

        let dead_res = manager.connect_server("dead", &runtime, &assets).await;
        assert!(dead_res.is_err());
        let dead_status = manager.get_status("dead").await.unwrap();
        assert_eq!(dead_status.state, McpConnectionState::Error);

        let healthy_res = manager
            .connect_server("healthy", &runtime, &assets)
            .await
            .unwrap();
        assert_eq!(healthy_res.state, McpConnectionState::Connected);
        assert_eq!(healthy_res.tool_count, 1);
        assert_eq!(runtime.definitions().len(), 1);
    }

    #[tokio::test]
    async fn sync_from_storage_loads_multiple_servers() {
        let temp = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(temp.path()).unwrap();

        for i in 0..3 {
            let row = crate::storage::mcp_servers::McpServerRow {
                id: format!("srv-{i}"),
                display_name: format!("Server {i}"),
                server_url: format!("https://example{i}.com/mcp"),
                allow_insecure_http: false,
                enabled: i != 2,
                position: i,
                created_at_ms: 1000 + i,
                updated_at_ms: 1000 + i,
            };
            storage.insert_mcp_server(&row).unwrap();
        }

        let manager = McpManager::new();
        manager.sync_from_storage(&storage).unwrap();

        let list = manager.list_status().await;
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].state, McpConnectionState::Disconnected);
        assert_eq!(list[1].state, McpConnectionState::Disconnected);
        assert_eq!(list[2].state, McpConnectionState::Disabled);
    }

    #[tokio::test]
    async fn reenabling_same_url_transitions_from_disabled_to_disconnected() {
        let manager = McpManager::new();
        let runtime = ToolRuntime::empty();
        let mut row = crate::storage::mcp_servers::McpServerRow {
            id: "server".to_owned(),
            display_name: "Server".to_owned(),
            server_url: "https://example.com/mcp".to_owned(),
            allow_insecure_http: false,
            enabled: false,
            position: 0,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        manager
            .apply_config_change("server", Some(&row), &runtime)
            .await;
        assert_eq!(
            manager.get_status("server").await.unwrap().state,
            McpConnectionState::Disabled
        );

        row.enabled = true;
        row.updated_at_ms += 1;
        manager
            .apply_config_change("server", Some(&row), &runtime)
            .await;
        assert_eq!(
            manager.get_status("server").await.unwrap().state,
            McpConnectionState::Disconnected
        );
    }
}
