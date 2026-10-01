mod diagnostics;

use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, BufWriter, Write},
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

pub(crate) struct LogPage {
    pub entries: Vec<LogEntry>,
    pub next_cursor: Option<String>,
    pub warnings: Vec<String>,
}

pub(crate) struct LogStore {
    logs_dir: PathBuf,
    settings: RwLock<LoggingSettings>,
    write_lock: Mutex<()>,
    last_write_error: RwLock<Option<String>>,
}

impl LogStore {
    pub(crate) fn install_diagnostics(self: &Arc<Self>) -> Result<(), CoreError> {
        diagnostics::install(self)
    }

    pub(crate) fn append_emergency(&self, source: &str, message: &str) -> Result<(), CoreError> {
        if self
            .settings
            .try_read()
            .map(|s| !s.application_enabled)
            .unwrap_or(false)
        {
            return Ok(());
        }
        self.commit_external_entry(LogEntry {
            id: Uuid::new_v4().to_string(),
            category: LogCategory::Application,
            timestamp_ms: now_ms(),
            level: "error".into(),
            title: source.into(),
            summary: message.lines().next().unwrap_or_default().into(),
            details: Some(message.into()),
        })
    }

    // Atomic files also permit replaying the native crash journal idempotently.
    fn commit_external_entry(&self, mut entry: LogEntry) -> Result<(), CoreError> {
        Uuid::parse_str(&entry.id)
            .map_err(|_| CoreError::invalid_input("Invalid native log ID."))?;
        entry.category = LogCategory::Application;
        entry.level = normalize_level(&entry.level);
        entry.title = cap_text(redact_text(&entry.title), 256);
        entry.summary = cap_text(redact_text(&entry.summary), 4096);
        entry.details = entry.details.map(|text| redact_text(&text));
        fs::create_dir_all(&self.logs_dir)?;
        let path = self
            .logs_dir
            .join(format!("application_logs_external_{}.jsonl", entry.id));
        if path.exists() {
            return Ok(());
        }
        let temp = self.logs_dir.join(format!(".pending_{}", entry.id));
        let result = (|| -> Result<(), CoreError> {
            let mut file = fs::File::create(&temp)?;
            serde_json::to_writer(&mut file, &entry).map_err(|error| {
                CoreError::internal(format!("could not encode external log: {error}"))
            })?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            fs::rename(&temp, path)?;
            fs::File::open(&self.logs_dir)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    pub(crate) fn import_native_logs(&self, directory: &Path) -> Result<(), CoreError> {
        let _write = self
            .write_lock
            .lock()
            .map_err(|_| CoreError::internal("log writer lock poisoned"))?;
        for file in fs::read_dir(directory)? {
            let file = file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let path = file.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let entry: LogEntry =
                serde_json::from_reader(fs::File::open(&path)?).map_err(|error| {
                    CoreError::storage(format!("could not read native diagnostic record: {error}"))
                })?;
            if path.file_stem().and_then(|s| s.to_str()) != Some(entry.id.as_str()) {
                return Err(CoreError::invalid_input(
                    "Native log filename does not match its ID.",
                ));
            }
            // Capture was enabled when the native record was created. Disabling
            // capture must not erase already recorded history waiting for import.
            self.commit_external_entry(entry)?;
            fs::remove_file(path)?;
        }
        drop(_write);
        self.cleanup()
    }

    pub(crate) fn new(root_dir: &Path, settings: LoggingSettings) -> Self {
        let store = Self {
            logs_dir: root_dir.join("logs"),
            settings: RwLock::new(settings),
            write_lock: Mutex::new(()),
            last_write_error: RwLock::new(None),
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

    fn append(&self, entry: LogEntry) -> Result<(), CoreError> {
        let result = self.append_inner(entry);
        if let Err(error) = &result {
            let detail = redact_text(&error.debug_context);
            if let Ok(mut last) = self.last_write_error.write() {
                *last = Some(detail.clone());
            }
            // Do not recurse through tracing when the log device itself failed.
            eprintln!("Kevera log write failed: {detail}");
        }
        result
    }

    pub(crate) fn append_core_error(&self, source: &str, error: &CoreError) {
        let message = format!("{:?}: {}\n{}", error.kind, error.code, error.debug_context);
        self.append_application_best_effort(
            if error.is_cancelled() {
                "info"
            } else {
                "error"
            },
            source,
            &message,
        );
    }

    fn append_inner(&self, mut entry: LogEntry) -> Result<(), CoreError> {
        if !self.settings().enabled(entry.category) {
            return Ok(());
        }
        entry.title = cap_text(redact_text(&entry.title), 256);
        entry.summary = cap_text(redact_text(&entry.summary), 4 * 1024);
        if let Some(details) = entry.details.take() {
            entry.details = Some(redact_text(&details));
        }
        let encoded = serde_json::to_string(&entry)
            .map_err(|error| CoreError::internal(format!("could not encode log entry: {error}")))?;
        {
            let _write = if entry.category == LogCategory::Application {
                match self.write_lock.try_lock() {
                    Ok(guard) => guard,
                    // Synchronous Flutter error capture must not wait for a large
                    // history scan/export. A separate atomic record is safe here.
                    Err(std::sync::TryLockError::WouldBlock) => {
                        return self.commit_external_entry(entry);
                    }
                    Err(error) => {
                        return Err(CoreError::internal(format!(
                            "log writer lock poisoned: {error}"
                        )));
                    }
                }
            } else {
                self.write_lock.lock().map_err(|error| {
                    CoreError::internal(format!("log writer lock poisoned: {error}"))
                })?
            };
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
                .open(&active_path)?;
            let needs_separator = active_path.metadata()?.len() > 0 && {
                use std::io::{Read, Seek, SeekFrom};
                let mut tail = fs::File::open(&active_path)?;
                tail.seek(SeekFrom::End(-1))?;
                let mut byte = [0];
                tail.read_exact(&mut byte)?;
                byte[0] != b'\n'
            };
            let mut writer = BufWriter::new(file);
            if needs_separator {
                writer.write_all(b"\n")?;
            }
            writer.write_all(encoded.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
            writer.get_ref().sync_data()?;
            fs::File::open(&self.logs_dir)?.sync_all()?;
        }
        if entry.category == LogCategory::Application {
            if let Ok(_write) = self.write_lock.try_lock() {
                self.cleanup_locked()?;
            }
        } else {
            self.cleanup()?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn list(
        &self,
        category: LogCategory,
        limit: usize,
    ) -> Result<Vec<LogEntry>, CoreError> {
        self.list_page(category, limit, None)
            .map(|page| page.entries)
    }

    pub(crate) fn list_page(
        &self,
        category: LogCategory,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<LogPage, CoreError> {
        let before: Option<(i64, String)> = cursor
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| CoreError::invalid_input("Invalid log page cursor."))?;
        let limit = limit.clamp(1, 1000);
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
        // Bound memory to one page even when retention is unlimited.
        let mut entries = std::collections::BTreeMap::new();
        let mut warnings = Vec::new();
        if let Some(error) = self
            .last_write_error
            .read()
            .ok()
            .and_then(|last| last.clone())
        {
            warnings.push(format!("Some logs could not be saved: {error}"));
        }
        for path in self.log_files(Some(category))? {
            let reader = BufReader::new(fs::File::open(&path)?);
            for (index, line) in reader.split(b'\n').enumerate() {
                let line = line?;
                if line.is_empty() {
                    continue;
                }
                let entry: LogEntry = match serde_json::from_slice(&line) {
                    Ok(entry) => entry,
                    Err(_) => {
                        warnings.push(format!(
                            "Damaged record in {} at line {}. Export retains the raw record.",
                            path.file_name().unwrap_or_default().to_string_lossy(),
                            index + 1
                        ));
                        continue;
                    }
                };
                let key = (entry.timestamp_ms, entry.id.clone());
                if entry.category != category
                    || before.as_ref().is_some_and(|before| &key >= before)
                {
                    continue;
                }
                entries.insert(key, entry);
                if entries.len() > limit + 1 {
                    entries.pop_first();
                }
            }
        }
        let has_more = entries.len() > limit;
        if has_more {
            entries.pop_first();
        }
        let next_cursor = if has_more {
            entries
                .first_key_value()
                .map(|(key, _)| serde_json::to_string(key))
                .transpose()
                .map_err(|error| {
                    CoreError::internal(format!("could not encode log cursor: {error}"))
                })?
        } else {
            None
        };
        Ok(LogPage {
            entries: entries.into_values().rev().collect(),
            next_cursor,
            warnings,
        })
    }

    pub(crate) fn clear(&self, category: Option<LogCategory>) -> Result<(), CoreError> {
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
        for path in self.log_files(category)? {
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
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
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
        let result = (|| -> Result<(), CoreError> {
            let mut writer = BufWriter::new(file);
            for path in self.log_files(category)? {
                use std::io::{Read, Seek, SeekFrom};
                let mut source = fs::File::open(path)?;
                let bytes = std::io::copy(&mut source, &mut writer)?;
                if bytes > 0 {
                    source.seek(SeekFrom::End(-1))?;
                    let mut byte = [0];
                    source.read_exact(&mut byte)?;
                    if byte[0] != b'\n' {
                        writer.write_all(b"\n")?;
                    }
                }
            }
            writer.flush()?;
            writer.get_ref().sync_data()?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&output_path);
            return Err(error);
        }
        Ok((
            output_path.to_string_lossy().into_owned(),
            suggested_filename,
        ))
    }

    fn active_path(&self, category: LogCategory) -> PathBuf {
        self.logs_dir
            .join(format!("{}.jsonl", category.file_stem()))
    }

    fn log_files(&self, category: Option<LogCategory>) -> Result<Vec<PathBuf>, CoreError> {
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
            left_time.cmp(&right_time)
        });
        Ok(files)
    }

    fn cleanup(&self) -> Result<(), CoreError> {
        let _write = self
            .write_lock
            .lock()
            .map_err(|error| CoreError::internal(format!("log writer lock poisoned: {error}")))?;
        self.cleanup_locked()
    }

    fn cleanup_locked(&self) -> Result<(), CoreError> {
        let settings = self.settings();
        let mut files = self.log_files(None)?;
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
        let _ = self.append(LogEntry {
            id: format!("{request_id}-started"),
            category: LogCategory::Request,
            timestamp_ms: now_ms(),
            level: "info".to_owned(),
            title: format!("{provider} request started"),
            summary: format!(
                "started · {model} · {} messages · {} tools",
                request.messages.len(),
                request.tool_definitions.len()
            ),
            details: Some(
                json!({
                    "request_id": request_id,
                    "response_message_id": request.response_message_id,
                    "provider": provider,
                    "model": model,
                    "endpoint_root": endpoint_root.map(redact_text),
                    "outcome": "started",
                })
                .to_string(),
            ),
        });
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
        let outcome = if error.is_some_and(CoreError::is_cancelled)
            || (outcome == "interrupted"
                && self
                    .cancellation
                    .as_ref()
                    .is_some_and(CancellationToken::is_cancelled))
        {
            "cancelled"
        } else {
            outcome
        };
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
                "code": error.code,
                "debug_context": error.debug_context,
            })),
        });
        let level = if outcome != "cancelled" && (error.is_some() || outcome == "interrupted") {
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
                        "text": redact_text(text),
                    }),
                    CanonicalMessagePart::Reasoning(text) => json!({
                        "type": "reasoning",
                        "text": redact_text(text),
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
            let mut value = json!({
                "source_message_id": message.source_message_id,
                "role": role,
                "parts": parts,
            });
            if let Some(name) = &message.name {
                value["name"] = json!(redact_text(name));
            }
            value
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
        || normalized == "token"
        || normalized == "x_api_key"
        || normalized == "b64_json"
        || normalized == "data_base64"
        || normalized == "image_base64"
        || normalized.ends_with("_secret")
        || normalized.ends_with("_token")
}

fn redact_text(input: &str) -> String {
    if let Ok(mut value @ (Value::Object(_) | Value::Array(_))) =
        serde_json::from_str::<Value>(input)
    {
        redact_json(&mut value, None);
        if let Ok(encoded) = serde_json::to_string_pretty(&value) {
            return encoded;
        }
    }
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
    static AUTH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+").expect("static auth regex")
    });
    static SECRET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)(\b(?:authorization|cookie|set[-_]cookie|(?:x[-_])?api[-_]?key|access[-_]token|refresh[-_]token|password|secret|token|[a-z0-9_-]+[-_](?:token|secret))["']?\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;}&<>]+)"#).expect("static secret regex")
    });
    static COOKIE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?im)^([ \t]*(?:cookie|set-cookie)[ \t]*:[ \t]*)[^\r\n]*")
            .expect("static cookie regex")
    });
    static DATA_URL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)(data:[^;,\s]+;base64,)[a-z0-9+/=]+")
            .expect("static data URL regex")
    });
    output = COOKIE.replace_all(&output, "$1<redacted>").into_owned();
    output = DATA_URL
        .replace_all(&output, "$1<binary omitted>")
        .into_owned();
    output = AUTH.replace_all(&output, "$1 <redacted>").into_owned();
    SECRET
        .replace_all(&output, |captures: &regex::Captures<'_>| {
            let value = &captures[2];
            let replacement = if value.starts_with('"') {
                "\"<redacted>\""
            } else if value.starts_with('\'') {
                "'<redacted>'"
            } else {
                "<redacted>"
            };
            format!("{}{replacement}", &captures[1])
        })
        .into_owned()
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
    fn committed_restore_reports_reinitialization_and_blocks_generation_on_log_lock_failure() {
        let directory = tempfile::tempdir().unwrap();
        let core = crate::generation::CoreInner::new(
            crate::storage::Storage::open(directory.path()).unwrap(),
        )
        .unwrap();
        core.storage.create_conversation("restored").unwrap();
        let backup = core.prepare_full_backup().unwrap();
        core.storage.create_conversation("discarded").unwrap();
        let logs = Arc::clone(&core.logs);
        assert!(
            std::thread::spawn(move || {
                let _settings = logs.settings.write().unwrap();
                panic!("injected logging lock failure");
            })
            .join()
            .is_err()
        );
        let error = core.apply_restore(&backup.local_path).unwrap_err();
        assert_eq!(error.code, "restore_committed_reinitialize");
        assert_eq!(core.storage.list_conversations().unwrap().len(), 1);
        assert_eq!(
            core.provider_summary().unwrap().kind,
            crate::generation::ProviderKind::Unconfigured
        );
        assert_eq!(
            core.clear_active_provider().unwrap_err().code,
            "restore_committed_reinitialize"
        );
        drop(core);
        let reopened = crate::generation::CoreInner::new(
            crate::storage::Storage::open(directory.path()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            reopened.storage.list_conversations().unwrap()[0].title,
            "restored"
        );
        reopened.clear_active_provider().unwrap();
    }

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
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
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
        assert_eq!(store.list(LogCategory::Request, 10).unwrap().len(), 2);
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
            sampling: None,
            messages: vec![CanonicalMessage {
                name: None,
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
        assert_eq!(entries.len(), 2);
        assert!(
            entries
                .iter()
                .any(|entry| entry.summary.starts_with("started"))
        );
        let entries: Vec<_> = entries
            .iter()
            .filter(|entry| entry.summary.starts_with("completed"))
            .collect();
        assert_eq!(entries.len(), 1);
        assert!(
            entries[0]
                .details
                .as_deref()
                .unwrap()
                .contains("\"outcome\": \"completed\"")
        );
    }

    fn diagnostic_request() -> CanonicalGenerationRequest {
        CanonicalGenerationRequest {
            sampling: None,
            messages: vec![],
            continuations: vec![],
            tool_definitions: vec![],
            response_message_id: "response-test".into(),
            asset_resolver: None,
            cancellation: None,
        }
    }

    #[test]
    fn preserves_large_application_and_context_details_after_reopen_and_export() {
        let directory = tempfile::tempdir().unwrap();
        let settings = LoggingSettings {
            context_enabled: true,
            ..LoggingSettings::default()
        };
        let store = Arc::new(LogStore::new(directory.path(), settings.clone()));
        let body = format!("{}\nLAST FRAME", "诊断".repeat(300_000));
        store
            .append_application("error", "FlutterError", &body)
            .unwrap();
        let mut request = diagnostic_request();
        request.messages.push(CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Text(body.clone())],
        });
        store
            .begin_request("test", "model", None, &request)
            .finish("completed", None);
        drop(store);
        let reopened = LogStore::new(directory.path(), settings);
        assert_eq!(
            reopened.list(LogCategory::Application, 10).unwrap()[0]
                .details
                .as_deref(),
            Some(body.as_str())
        );
        let context = reopened.list(LogCategory::Context, 10).unwrap().remove(0);
        let parsed: Value = serde_json::from_str(context.details.as_ref().unwrap()).unwrap();
        assert_eq!(parsed["messages"][0]["parts"][0]["text"], body);
        let (path, _) = reopened.prepare_export(None).unwrap();
        let exported = fs::read_to_string(path).unwrap();
        let records: Vec<LogEntry> = exported
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 4);
        assert!(records.iter().all(|entry| {
            entry
                .details
                .as_ref()
                .is_none_or(|details| !details.contains("<truncated"))
        }));
        assert!(
            records
                .iter()
                .any(|entry| entry.details.as_deref() == Some(body.as_str()))
        );
    }

    #[test]
    fn pages_past_300_entries_without_duplicates_when_new_records_arrive() {
        let directory = tempfile::tempdir().unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        // Identical timestamps exercise the ID tie-breaker rather than wall clock luck.
        for index in 0..305 {
            store
                .append(LogEntry {
                    id: format!("entry-{index:04}"),
                    category: LogCategory::Application,
                    timestamp_ms: 100,
                    level: "info".into(),
                    title: "test".into(),
                    summary: index.to_string(),
                    details: None,
                })
                .unwrap();
        }
        let LogPage {
            entries: first,
            next_cursor: mut cursor,
            warnings,
        } = store
            .list_page(LogCategory::Application, 100, None)
            .unwrap();
        assert_eq!(first.len(), 100);
        assert!(warnings.is_empty());
        store
            .append_application("error", "new", "new entry")
            .unwrap();
        let mut ids: Vec<_> = first.into_iter().map(|entry| entry.id).collect();
        while let Some(current) = cursor {
            let LogPage {
                entries: page,
                next_cursor: next,
                ..
            } = store
                .list_page(LogCategory::Application, 100, Some(&current))
                .unwrap();
            ids.extend(page.into_iter().map(|entry| entry.id));
            cursor = next;
        }
        assert_eq!(ids.len(), 305);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 305);
        assert_eq!(ids[0], "entry-0000");
        assert!(
            store
                .list_page(LogCategory::Application, 100, Some("broken cursor"))
                .is_err()
        );
    }

    #[test]
    fn failed_and_cancelled_requests_keep_causes_and_correct_outcomes() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(LogStore::new(directory.path(), LoggingSettings::default()));
        let mut attempt = store.begin_request("test", "model", None, &diagnostic_request());
        assert_eq!(store.list(LogCategory::Request, 10).unwrap().len(), 1);
        let error = CoreError::network(
            "connection reset by peer; Authorization: Bearer arbitraryCredential",
        );
        attempt.finish("failed", Some(&error));
        let entries = store.list(LogCategory::Request, 10).unwrap();
        let failure = entries
            .iter()
            .find(|entry| entry.summary.starts_with("failed"))
            .unwrap();
        let details: Value = serde_json::from_str(failure.details.as_ref().unwrap()).unwrap();
        assert!(
            details["error"]["debug_context"]
                .as_str()
                .unwrap()
                .contains("connection reset by peer")
        );
        assert!(
            !failure
                .details
                .as_ref()
                .unwrap()
                .contains("arbitraryCredential")
        );
        store
            .begin_request("test", "model", None, &diagnostic_request())
            .finish("failed", Some(&CoreError::cancelled()));
        let entries = store.list(LogCategory::Request, 10).unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.level == "info" && entry.summary.starts_with("cancelled"))
        );
    }

    #[test]
    fn interrupted_tail_is_reported_without_hiding_good_records() {
        let directory = tempfile::tempdir().unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        store
            .append_application("error", "before", "before crash")
            .unwrap();
        let path = store.active_path(LogCategory::Application);
        OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"{\"incomplete\":")
            .unwrap();
        store
            .append_application("error", "after", "after restart")
            .unwrap();
        let LogPage {
            entries, warnings, ..
        } = store
            .list_page(LogCategory::Application, 100, None)
            .unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(warnings.len(), 1);
        let (path, _) = store.prepare_export(None).unwrap();
        let raw = fs::read_to_string(path).unwrap();
        assert!(raw.contains("incomplete"));
        assert!(raw.contains("after restart"));
    }

    #[test]
    fn native_recovery_is_durable_idempotent_and_keeps_pending_on_failure() {
        let directory = tempfile::tempdir().unwrap();
        let native = directory.path().join("native");
        fs::create_dir(&native).unwrap();
        let id = Uuid::new_v4().to_string();
        let pending = native.join(format!("{id}.json"));
        let entry = LogEntry {
            id,
            category: LogCategory::Application,
            timestamp_ms: now_ms(),
            level: "error".into(),
            title: "Android crash".into(),
            summary: "fatal".into(),
            details: Some("java failure\nCaused by: sk-secret\nFINAL STACK FRAME".into()),
        };
        let bytes = serde_json::to_vec(&entry).unwrap();
        fs::write(&pending, &bytes).unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        fs::write(directory.path().join("logs"), "blocked directory").unwrap();
        assert!(store.import_native_logs(&native).is_err());
        assert!(pending.exists());
        fs::remove_file(directory.path().join("logs")).unwrap();
        store
            .apply_settings(LoggingSettings {
                application_enabled: false,
                ..LoggingSettings::default()
            })
            .unwrap();
        store.import_native_logs(&native).unwrap();
        store
            .append_application("error", "disabled", "must not be captured")
            .unwrap();
        assert!(!pending.exists());
        fs::write(&pending, &bytes).unwrap(); // Simulate a crash after commit but before deletion.
        store.import_native_logs(&native).unwrap();
        drop(store);
        let reopened = LogStore::new(directory.path(), LoggingSettings::default());
        let entries = reopened.list(LogCategory::Application, 10).unwrap();
        assert_eq!(entries.len(), 1);
        let text = entries[0].details.as_ref().unwrap();
        assert!(text.contains("FINAL STACK FRAME"));
        assert!(!text.contains("sk-secret"));
    }

    #[test]
    fn write_failures_remain_visible_and_emergency_record_avoids_writer_deadlock() {
        let directory = tempfile::tempdir().unwrap();
        let store = LogStore::new(directory.path(), LoggingSettings::default());
        fs::write(directory.path().join("logs"), "blocked directory").unwrap();
        assert!(
            store
                .append_application("error", "test", "cannot write")
                .is_err()
        );
        fs::remove_file(directory.path().join("logs")).unwrap();
        {
            let _held = store.write_lock.lock().unwrap();
            store
                .append_emergency("Rust panic", "panic source\nLAST STACK FRAME")
                .unwrap();
            store
                .append_application(
                    "error",
                    "FlutterError",
                    "captured while export holds the writer",
                )
                .unwrap();
        }
        let LogPage {
            entries, warnings, ..
        } = store
            .list_page(LogCategory::Application, 100, None)
            .unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn redacts_plain_credentials_and_structured_error_context_without_losing_other_fields() {
        let raw = "password=plainPassword Authorization: Bearer unknownCredential\napi_key='quotedCredential'\nCookie: first=sessionOne; second=sessionTwo\nX-API-Key: customHeaderSecret\ndata:image/png;base64,cHJpdmF0ZQ==";
        let text = redact_text(raw);
        for secret in [
            "plainPassword",
            "unknownCredential",
            "quotedCredential",
            "sessionOne",
            "sessionTwo",
            "customHeaderSecret",
            "cHJpdmF0ZQ==",
        ] {
            assert!(!text.contains(secret));
        }
        let structured =
            json!({"error": {"debug_context": raw}, "request_id": "r-1", "api_key": "privateKey"})
                .to_string();
        let redacted = redact_text(&structured);
        let decoded: Value = serde_json::from_str(&redacted).unwrap();
        assert_eq!(decoded["request_id"], "r-1");
        assert_eq!(decoded["api_key"], "<redacted>");
        assert!(!redacted.contains("unknownCredential"));
        assert_eq!(redact_text(&redacted), redacted);
    }

    #[test]
    fn concurrent_export_never_contains_partial_records_and_final_export_is_complete() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(LogStore::new(directory.path(), LoggingSettings::default()));
        store
            .append_application("info", "initial", "first")
            .unwrap();
        let writer_store = Arc::clone(&store);
        let writer = std::thread::spawn(move || {
            let body = "frame\n".repeat(100_000);
            for index in 0..12 {
                writer_store
                    .append_application("error", &format!("error-{index}"), &body)
                    .unwrap();
            }
        });
        for _ in 0..3 {
            let (path, _) = store
                .prepare_export(Some(LogCategory::Application))
                .unwrap();
            for line in BufReader::new(fs::File::open(path).unwrap()).lines() {
                let entry: LogEntry = serde_json::from_str(&line.unwrap()).unwrap();
                assert!(
                    entry
                        .details
                        .as_ref()
                        .is_some_and(|body| body == "first" || body.ends_with("frame\n"))
                );
            }
        }
        writer.join().unwrap();
        let (path, _) = store
            .prepare_export(Some(LogCategory::Application))
            .unwrap();
        assert_eq!(
            BufReader::new(fs::File::open(path).unwrap())
                .lines()
                .count(),
            13
        );
    }
}
