use std::{
    fs::{self, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, RwLock},
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    error::CoreError,
    provider::{
        CanonicalGenerationRequest, CanonicalMessagePart, CanonicalMessageRole, Provider,
        ProviderEvent, ProviderFuture, ProviderStream, TokenUsage,
    },
};

pub(crate) const BUSINESS_KEY_LOGGING: &str = "diagnostics.logging";

const MAX_ACTIVE_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_DETAILS_CHARS: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LogCategory {
    Application,
    Request,
    Context,
}

impl LogCategory {
    pub(crate) const ALL: [Self; 3] = [Self::Application, Self::Request, Self::Context];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Request => "request",
            Self::Context => "context",
        }
    }

    fn file_stem(self) -> &'static str {
        match self {
            Self::Application => "application_logs",
            Self::Request => "request_logs",
            Self::Context => "context_logs",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LoggingSettings {
    pub application_enabled: bool,
    pub request_enabled: bool,
    pub context_enabled: bool,
    pub retention_days: u32,
    pub max_total_size_mb: u32,
}

impl Default for LoggingSettings {
    fn default() -> Self {
        Self {
            application_enabled: true,
            request_enabled: true,
            // Context entries contain private prompt text and therefore require opt-in.
            context_enabled: false,
            retention_days: 7,
            max_total_size_mb: 50,
        }
    }
}

impl LoggingSettings {
    pub(crate) fn validate(&self) -> Result<(), CoreError> {
        if self.retention_days > 365 {
            return Err(CoreError::invalid_input(
                "Log retention must be between 0 and 365 days.",
            ));
        }
        if self.max_total_size_mb > 500 {
            return Err(CoreError::invalid_input(
                "Log storage limit must be between 0 and 500 MB.",
            ));
        }
        Ok(())
    }

    fn enabled(&self, category: LogCategory) -> bool {
        match category {
            LogCategory::Application => self.application_enabled,
            LogCategory::Request => self.request_enabled,
            LogCategory::Context => self.context_enabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LogEntry {
    pub id: String,
    pub category: LogCategory,
    pub timestamp_ms: i64,
    pub level: String,
    pub title: String,
    pub summary: String,
    pub details: Option<String>,
}

pub(crate) struct LogStore {
    logs_dir: PathBuf,
    settings: RwLock<LoggingSettings>,
    write_lock: Mutex<()>,
}

impl LogStore {
    pub(crate) fn new(root_dir: &Path, settings: LoggingSettings) -> Self {
        let store = Self {
            logs_dir: root_dir.join("logs"),
            settings: RwLock::new(settings),
            write_lock: Mutex::new(()),
        };
        let _ = store.cleanup();
        store
    }

    pub(crate) fn settings(&self) -> LoggingSettings {
        self.settings
            .read()
            .map(|settings| settings.clone())
            .unwrap_or_default()
    }

    pub(crate) fn apply_settings(&self, settings: LoggingSettings) -> Result<(), CoreError> {
        settings.validate()?;
        *self.settings.write().map_err(|error| {
            CoreError::internal(format!("logging settings lock poisoned: {error}"))
        })? = settings;
        // Retention is maintenance, not part of the persisted settings transaction.
        let _ = self.cleanup();
        Ok(())
    }

    pub(crate) fn append_application(
        &self,
        level: &str,
        source: &str,
        message: &str,
    ) -> Result<(), CoreError> {
        let summary = message
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .to_owned();
        self.append(LogEntry {
            id: Uuid::new_v4().to_string(),
            category: LogCategory::Application,
            timestamp_ms: now_ms(),
            level: normalize_level(level),
            title: source.to_owned(),
            summary,
            details: Some(message.to_owned()),
        })
    }

    pub(crate) fn append_application_best_effort(&self, level: &str, source: &str, message: &str) {
        let _ = self.append_application(level, source, message);
    }

    fn append(&self, mut entry: LogEntry) -> Result<(), CoreError> {
        if !self.settings().enabled(entry.category) {
            return Ok(());
        }
        entry.title = cap_text(redact_text(&entry.title), 256);
        entry.summary = cap_text(redact_text(&entry.summary), 4 * 1024);
        if let Some(details) = entry.details.take() {
            entry.details = Some(cap_text(redact_text(&details), MAX_DETAILS_CHARS));
        }
        let encoded = serde_json::to_string(&entry)
            .map_err(|error| CoreError::internal(format!("could not encode log entry: {error}")))?;
        let rotated = {
            let _write = self.write_lock.lock().map_err(|error| {
                CoreError::internal(format!("log writer lock poisoned: {error}"))
            })?;
            fs::create_dir_all(&self.logs_dir)?;
            let active_path = self.active_path(entry.category);
            let rotated = active_path
                .metadata()
                .map(|metadata| metadata.len() >= MAX_ACTIVE_FILE_BYTES)
                .unwrap_or(false);
            if rotated {
                let rotated_path = self.logs_dir.join(format!(
                    "{}_{}_{}.jsonl",
                    entry.category.file_stem(),
                    now_ms(),
                    Uuid::new_v4()
                ));
                fs::rename(&active_path, rotated_path)?;
            }
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(active_path)?;
            let mut writer = BufWriter::new(file);
            writer.write_all(encoded.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
            rotated
        };
        if rotated {
            self.cleanup()?;
        }
        Ok(())
    }

    pub(crate) fn list(
        &self,
        category: LogCategory,
        limit: usize,
    ) -> Result<Vec<LogEntry>, CoreError> {
        let limit = limit.clamp(1, 1000);
        let mut entries = Vec::with_capacity(limit.min(100));
        for path in self.log_files(Some(category), true)? {
            let content = match fs::read_to_string(path) {
                Ok(content) => content,
                Err(_) => continue,
            };
            for line in content.lines().rev() {
                let Ok(entry) = serde_json::from_str::<LogEntry>(line) else {
                    continue;
                };
                if entry.category == category {
                    entries.push(entry);
                    if entries.len() == limit {
                        break;
                    }
                }
            }
            if entries.len() == limit {
                break;
            }
        }
        entries.sort_by(|left, right| right.timestamp_ms.cmp(&left.timestamp_ms));
        Ok(entries)
    }

    pub(crate) fn clear(&self, category: Option<LogCategory>) -> Result<(), CoreError> {
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
        for path in self.log_files(category, false)? {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    pub(crate) fn prepare_export(
        &self,
        category: Option<LogCategory>,
    ) -> Result<(String, String), CoreError> {
        let tmp_dir = self
            .logs_dir
            .parent()
            .ok_or_else(|| CoreError::internal("log directory has no parent"))?
            .join("tmp");
        fs::create_dir_all(&tmp_dir)?;
        let category_name = category.map(LogCategory::as_str).unwrap_or("all");
        let suggested_filename = format!("kevera_next_{category_name}_logs.jsonl");
        let output_path = tmp_dir.join(format!("logs_{}.jsonl", Uuid::new_v4()));
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&output_path)?;
        let mut writer = BufWriter::new(file);
        for path in self.log_files(category, false)? {
            let content = match fs::read(path) {
                Ok(content) => content,
                Err(_) => continue,
            };
            writer.write_all(&content)?;
            if !content.ends_with(b"\n") {
                writer.write_all(b"\n")?;
            }
        }
        writer.flush()?;
        Ok((
            output_path.to_string_lossy().into_owned(),
            suggested_filename,
        ))
    }

    fn active_path(&self, category: LogCategory) -> PathBuf {
        self.logs_dir
            .join(format!("{}.jsonl", category.file_stem()))
    }

    fn log_files(
        &self,
        category: Option<LogCategory>,
        newest_first: bool,
    ) -> Result<Vec<PathBuf>, CoreError> {
        if !self.logs_dir.exists() {
            return Ok(Vec::new());
        }
        let stems: Vec<&str> = match category {
            Some(category) => vec![category.file_stem()],
            None => LogCategory::ALL
                .iter()
                .map(|category| category.file_stem())
                .collect(),
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.logs_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".jsonl") && stems.iter().any(|stem| name.starts_with(stem)) {
                files.push(entry.path());
            }
        }
        files.sort_by(|left, right| {
            let left_time = left
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(UNIX_EPOCH);
            let right_time = right
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(UNIX_EPOCH);
            if newest_first {
                right_time.cmp(&left_time)
            } else {
                left_time.cmp(&right_time)
            }
        });
        Ok(files)
    }

    fn cleanup(&self) -> Result<(), CoreError> {
        let settings = self.settings();
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
        let mut files = self.log_files(None, false)?;
        if settings.retention_days > 0 {
            let cutoff = SystemTime::now()
                .checked_sub(Duration::from_secs(
                    u64::from(settings.retention_days) * 24 * 60 * 60,
                ))
                .unwrap_or(UNIX_EPOCH);
            files.retain(|path| {
                let expired = path
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .map(|modified| modified < cutoff)
                    .unwrap_or(false);
                if expired {
                    let _ = fs::remove_file(path);
                    false
                } else {
                    true
                }
            });
        }
        if settings.max_total_size_mb == 0 {
            return Ok(());
        }
        let max_bytes = u64::from(settings.max_total_size_mb) * 1024 * 1024;
        let mut sizes = Vec::new();
        let mut total = 0_u64;
        for path in files {
            if let Ok(metadata) = path.metadata() {
                total = total.saturating_add(metadata.len());
                sizes.push((path, metadata.len()));
            }
        }
        for (path, size) in sizes {
            if total <= max_bytes {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
        Ok(())
    }

    fn begin_request(
        self: &Arc<Self>,
        provider: &str,
        model: &str,
        endpoint_root: Option<&str>,
        request: &CanonicalGenerationRequest,
    ) -> RequestAttempt {
        let request_id = Uuid::new_v4().to_string();
        if self.settings().context_enabled {
            let details = canonical_request_details(&request_id, provider, model, request);
            let _ = self.append(LogEntry {
                id: Uuid::new_v4().to_string(),
                category: LogCategory::Context,
                timestamp_ms: now_ms(),
                level: "info".to_owned(),
                title: "Provider context".to_owned(),
                summary: format!(
                    "{provider} · {model} · {} messages · {} tools",
                    request.messages.len(),
                    request.tool_definitions.len()
                ),
                details: Some(details),
            });
        }
        RequestAttempt {
            store: Arc::clone(self),
            request_id,
            started_at_ms: now_ms(),
            started: Instant::now(),
            provider: provider.to_owned(),
            model: model.to_owned(),
            endpoint_root: endpoint_root.map(redact_text),
            response_message_id: request.response_message_id.clone(),
            message_count: request.messages.len(),
            tool_count: request.tool_definitions.len(),
            continuation_count: request.continuations.len(),
            cancellation: request.cancellation.clone(),
            usage: TokenUsage {
                input_tokens: None,
                output_tokens: None,
                total_tokens: None,
            },
            finished: false,
        }
    }
}

pub(crate) fn logged_provider(
    inner: Arc<dyn Provider>,
    store: Arc<LogStore>,
    provider: impl Into<String>,
    model: impl Into<String>,
    endpoint_root: Option<String>,
) -> Arc<dyn Provider> {
    Arc::new(LoggedProvider {
        inner,
        store,
        provider: provider.into(),
        model: model.into(),
        endpoint_root,
    })
}

struct LoggedProvider {
    inner: Arc<dyn Provider>,
    store: Arc<LogStore>,
    provider: String,
    model: String,
    endpoint_root: Option<String>,
}

impl Provider for LoggedProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        let mut attempt = self.store.begin_request(
            &self.provider,
            &self.model,
            self.endpoint_root.as_deref(),
            &request,
        );
        let future = self.inner.generate(request);
        Box::pin(async move {
            match future.await {
                Ok(stream) => Ok(Box::pin(LoggedProviderStream {
                    inner: stream,
                    attempt: Some(attempt),
                }) as ProviderStream),
                Err(error) => {
                    attempt.finish("failed", Some(&error));
                    Err(error)
                }
            }
        })
    }
}

struct LoggedProviderStream {
    inner: ProviderStream,
    attempt: Option<RequestAttempt>,
}

impl Stream for LoggedProviderStream {
    type Item = ProviderEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let polled = self.inner.as_mut().poll_next(cx);
        match &polled {
            Poll::Ready(Some(event)) => {
                if let Some(attempt) = self.attempt.as_mut() {
                    attempt.observe(event);
                    if attempt.finished {
                        self.attempt.take();
                    }
                }
            }
            Poll::Ready(None) => {
                if let Some(mut attempt) = self.attempt.take() {
                    attempt.finish("interrupted", None);
                }
            }
            Poll::Pending => {}
        }
        polled
    }
}

struct RequestAttempt {
    store: Arc<LogStore>,
    request_id: String,
    started_at_ms: i64,
    started: Instant,
    provider: String,
    model: String,
    endpoint_root: Option<String>,
    response_message_id: String,
    message_count: usize,
    tool_count: usize,
    continuation_count: usize,
    cancellation: Option<CancellationToken>,
    usage: TokenUsage,
    finished: bool,
}

impl RequestAttempt {
    fn observe(&mut self, event: &ProviderEvent) {
        match event {
            ProviderEvent::UsageUpdated(usage) => {
                self.usage = usage.clone();
            }
            ProviderEvent::ToolCallsRequested { .. } => {
                self.finish("tool_calls_requested", None);
            }
            ProviderEvent::Completed { .. } => self.finish("completed", None),
            ProviderEvent::Failed(error) => self.finish("failed", Some(error)),
            ProviderEvent::TextDelta(_) | ProviderEvent::ReasoningDelta(_) => {}
        }
    }

    fn finish(&mut self, outcome: &str, error: Option<&CoreError>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let duration_ms = self.started.elapsed().as_millis().min(i64::MAX as u128) as i64;
        let details = json!({
            "request_id": self.request_id,
            "response_message_id": self.response_message_id,
            "provider": self.provider,
            "model": self.model,
            "endpoint_root": self.endpoint_root,
            "started_at_ms": self.started_at_ms,
            "duration_ms": duration_ms,
            "message_count": self.message_count,
            "tool_definition_count": self.tool_count,
            "continuation_count": self.continuation_count,
            "outcome": outcome,
            "usage": {
                "input_tokens": self.usage.input_tokens,
                "output_tokens": self.usage.output_tokens,
                "total_tokens": self.usage.total_tokens,
            },
            "error": error.map(|error| json!({
                "kind": format!("{:?}", error.kind).to_lowercase(),
                "message": error.user_message,
            })),
        });
        let level = if error.is_some() || outcome == "interrupted" {
            "error"
        } else {
            "info"
        };
        let _ = self.store.append(LogEntry {
            id: self.request_id.clone(),
            category: LogCategory::Request,
            timestamp_ms: now_ms(),
            level: level.to_owned(),
            title: format!("{} request", self.provider),
            summary: format!(
                "{outcome} · {duration_ms} ms · {} messages · {} tools",
                self.message_count, self.tool_count
            ),
            details: serde_json::to_string_pretty(&details).ok(),
        });
    }
}

impl Drop for RequestAttempt {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let outcome = if self
            .cancellation
            .as_ref()
            .map(CancellationToken::is_cancelled)
            .unwrap_or(false)
        {
            "cancelled"
        } else {
            "interrupted"
        };
        self.finish(outcome, None);
    }
}

fn canonical_request_details(
    request_id: &str,
    provider: &str,
    model: &str,
    request: &CanonicalGenerationRequest,
) -> String {
    let messages = request
        .messages
        .iter()
        .map(|message| {
            let role = match message.role {
                CanonicalMessageRole::System => "system",
                CanonicalMessageRole::User => "user",
                CanonicalMessageRole::Assistant => "assistant",
            };
            let parts = message
                .parts
                .iter()
                .map(|part| match part {
                    CanonicalMessagePart::Text(text) => json!({
                        "type": "text",
                        "text": cap_text(redact_text(text), MAX_DETAILS_CHARS),
                    }),
                    CanonicalMessagePart::Image {
                        asset_id,
                        mime_type,
                        width,
                        height,
                    } => json!({
                        "type": "image",
                        "asset_id": asset_id,
                        "mime_type": mime_type,
                        "width": width,
                        "height": height,
                    }),
                    CanonicalMessagePart::ToolCall(call) => {
                        let mut value = serde_json::to_value(call).unwrap_or(Value::Null);
                        redact_json(&mut value, None);
                        json!({"type": "tool_call", "value": value})
                    }
                    CanonicalMessagePart::ToolResult {
                        call_id,
                        name,
                        result,
                    } => {
                        let mut value = serde_json::to_value(result).unwrap_or(Value::Null);
                        redact_json(&mut value, None);
                        json!({
                            "type": "tool_result",
                            "call_id": call_id,
                            "name": name,
                            "value": value,
                        })
                    }
                })
                .collect::<Vec<_>>();
            json!({
                "source_message_id": message.source_message_id,
                "role": role,
                "parts": parts,
            })
        })
        .collect::<Vec<_>>();
    let tools = request
        .tool_definitions
        .iter()
        .map(|tool| {
            let mut value = serde_json::to_value(tool).unwrap_or(Value::Null);
            redact_json(&mut value, None);
            value
        })
        .collect::<Vec<_>>();
    let value = json!({
        "request_id": request_id,
        "provider": provider,
        "model": model,
        "response_message_id": request.response_message_id,
        "messages": messages,
        "tools": tools,
        "continuations": request.continuations.iter().map(|continuation| json!({
            "owner_message_id": continuation.owner_message_id,
            "provider": continuation.provider,
            "model": continuation.model,
            "schema_version": continuation.schema_version,
            "payload": "<opaque continuation omitted>",
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned())
}

fn redact_json(value: &mut Value, key: Option<&str>) {
    if key.map(is_sensitive_name).unwrap_or(false) {
        *value = Value::String("<redacted>".to_owned());
        return;
    }
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                redact_json(child, Some(key));
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_json(item, key);
            }
        }
        Value::String(text) => {
            *text = redact_text(text);
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn is_sensitive_name(name: &str) -> bool {
    let normalized = name.to_ascii_lowercase().replace(['-', '.'], "_");
    normalized == "authorization"
        || normalized == "cookie"
        || normalized == "set_cookie"
        || normalized == "api_key"
        || normalized == "apikey"
        || normalized == "access_token"
        || normalized == "refresh_token"
        || normalized == "password"
        || normalized == "secret"
        || normalized.ends_with("_secret")
        || normalized.ends_with("_token")
}

fn redact_text(input: &str) -> String {
    let mut output = input.to_owned();
    redact_url_userinfo(&mut output);
    redact_url_query_values(&mut output);
    for prefix in ["sk-ant-", "sk-", "AIza", "xai-", "gsk_", "hf_", "AKIA"] {
        let mut start = 0;
        while let Some(relative) = output[start..].find(prefix) {
            let secret_start = start + relative;
            let secret_end = output[secret_start..]
                .char_indices()
                .take_while(|(_, character)| {
                    character.is_ascii_alphanumeric() || matches!(character, '-' | '_')
                })
                .last()
                .map(|(offset, character)| secret_start + offset + character.len_utf8())
                .unwrap_or(secret_start + prefix.len());
            output.replace_range(secret_start..secret_end, "<redacted>");
            start = secret_start + "<redacted>".len();
        }
    }
    output
}

fn redact_url_userinfo(text: &mut String) {
    let mut search_from = 0;
    while let Some(relative_scheme) = text[search_from..].find("://") {
        let scheme_start = search_from + relative_scheme;
        let authority_start = scheme_start + 3;
        let authority_end = text[authority_start..]
            .char_indices()
            .find(|(_, character)| {
                character.is_whitespace() || matches!(character, '/' | '?' | '#' | '"' | '\'')
            })
            .map(|(offset, _)| authority_start + offset)
            .unwrap_or(text.len());
        if let Some(relative_at) = text[authority_start..authority_end].rfind('@') {
            text.replace_range(authority_start..authority_start + relative_at + 1, "");
        }
        search_from = authority_start;
    }
}

fn redact_url_query_values(text: &mut String) {
    const SENSITIVE_QUERY_KEYS: &[&str] = &[
        "key",
        "api_key",
        "apikey",
        "access_token",
        "token",
        "sig",
        "signature",
        "password",
        "x-amz-signature",
        "x-amz-credential",
    ];
    for key in SENSITIVE_QUERY_KEYS {
        for separator in ['?', '&'] {
            let needle = format!("{separator}{key}=");
            let mut search_from = 0;
            loop {
                let lowercase = text[search_from..].to_ascii_lowercase();
                let Some(relative_match) = lowercase.find(&needle) else {
                    break;
                };
                let value_start = search_from + relative_match + needle.len();
                if text[value_start..].starts_with("<redacted>") {
                    search_from = value_start + "<redacted>".len();
                    continue;
                }
                let value_end = text[value_start..]
                    .char_indices()
                    .find(|(_, character)| {
                        character.is_whitespace()
                            || matches!(character, '&' | '#' | '"' | '\'' | '<' | '>')
                    })
                    .map(|(offset, _)| value_start + offset)
                    .unwrap_or(text.len());
                text.replace_range(value_start..value_end, "<redacted>");
                search_from = value_start + "<redacted>".len();
            }
        }
    }
}

fn normalize_level(level: &str) -> String {
    match level.trim().to_ascii_lowercase().as_str() {
        "debug" => "debug",
        "warn" | "warning" => "warning",
        "error" | "fatal" => "error",
        _ => "info",
    }
    .to_owned()
}

fn cap_text(mut text: String, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text;
    }
    let cutoff = text
        .char_indices()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    let dropped = text[cutoff..].chars().count();
    text.truncate(cutoff);
    text.push_str(&format!("\n<truncated {dropped} chars>"));
    text
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{CanonicalMessage, CanonicalMessagePart, MockProvider};
    use futures_util::StreamExt;

    #[test]
    fn defaults_keep_private_context_off() {
        let settings = LoggingSettings::default();
        assert!(settings.application_enabled);
        assert!(settings.request_enabled);
        assert!(!settings.context_enabled);
    }

    #[test]
    fn application_entries_are_persisted_and_redacted() {
        let directory = tempfile::tempdir().unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        store
            .append_application("error", "FlutterError", "failed with sk-secretvalue")
            .unwrap();

        let entries = store.list(LogCategory::Application, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "error");
        assert!(entries[0].summary.contains("<redacted>"));
        assert!(!entries[0].summary.contains("sk-secretvalue"));
    }

    #[test]
    fn every_entry_redacts_url_credentials_and_sensitive_query_values() {
        let directory = tempfile::tempdir().unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        let sensitive =
            "failed at https://alice:s3cret@example.com/v1?api_key=plainsecret&mode=test";
        store
            .append_application("error", "Network", sensitive)
            .unwrap();

        let entries = store.list(LogCategory::Application, 10).unwrap();
        let details = entries[0].details.as_deref().unwrap();
        assert!(details.contains("https://example.com/v1?api_key=<redacted>&mode=test"));
        assert!(!details.contains("alice"));
        assert!(!details.contains("s3cret"));
        assert!(!details.contains("plainsecret"));
        assert_eq!(redact_text(details), details);
    }

    #[test]
    fn context_snapshot_is_opt_in_and_masks_sensitive_tool_values() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(LogStore::new(
            directory.path(),
            LoggingSettings {
                context_enabled: true,
                ..LoggingSettings::default()
            },
        ));
        let request = CanonicalGenerationRequest {
            messages: vec![CanonicalMessage {
                source_message_id: Some("message-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![CanonicalMessagePart::Text("hello".to_owned())],
            }],
            continuations: Vec::new(),
            tool_definitions: vec![crate::tool::ToolDefinition {
                name: "demo".to_owned(),
                description: "demo".to_owned(),
                input_schema: json!({"api_key": "should-not-survive"}),
            }],
            response_message_id: "response-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };

        let mut attempt = store.begin_request("test", "model", None, &request);
        attempt.finish("completed", None);

        let contexts = store.list(LogCategory::Context, 10).unwrap();
        assert_eq!(contexts.len(), 1);
        let details = contexts[0].details.as_deref().unwrap();
        assert!(details.contains("hello"));
        assert!(details.contains("<redacted>"));
        assert!(!details.contains("should-not-survive"));
        assert_eq!(store.list(LogCategory::Request, 10).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn provider_wrapper_records_a_completed_request() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(LogStore::new(directory.path(), LoggingSettings::default()));
        let provider = logged_provider(
            Arc::new(MockProvider::default()),
            Arc::clone(&store),
            "mock",
            "deterministic",
            None,
        );
        let request = CanonicalGenerationRequest {
            messages: vec![CanonicalMessage {
                source_message_id: Some("message-1".to_owned()),
                role: CanonicalMessageRole::User,
                parts: vec![CanonicalMessagePart::Text("hello".to_owned())],
            }],
            continuations: Vec::new(),
            tool_definitions: Vec::new(),
            response_message_id: "response-1".to_owned(),
            asset_resolver: None,
            cancellation: None,
        };

        let mut stream = provider.generate(request).await.unwrap();
        while stream.next().await.is_some() {}

        let entries = store.list(LogCategory::Request, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].summary.starts_with("completed"));
        assert!(
            entries[0]
                .details
                .as_deref()
                .unwrap()
                .contains("\"outcome\": \"completed\"")
        );
    }
}
