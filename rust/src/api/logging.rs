use crate::{
    api::{backup::PreparedExportView, core::KeveraCore},
    error::CoreError,
    logging::{BUSINESS_KEY_LOGGING, LogCategory, LogEntry, LoggingSettings},
    moments::storage::save_business_setting,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogCategoryView {
    Application,
    Request,
    Context,
}

impl From<LogCategoryView> for LogCategory {
    fn from(category: LogCategoryView) -> Self {
        match category {
            LogCategoryView::Application => Self::Application,
            LogCategoryView::Request => Self::Request,
            LogCategoryView::Context => Self::Context,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggingSettingsView {
    pub application_enabled: bool,
    pub request_enabled: bool,
    pub context_enabled: bool,
    pub retention_days: u32,
    pub max_total_size_mb: u32,
}

impl From<LoggingSettings> for LoggingSettingsView {
    fn from(settings: LoggingSettings) -> Self {
        Self {
            application_enabled: settings.application_enabled,
            request_enabled: settings.request_enabled,
            context_enabled: settings.context_enabled,
            retention_days: settings.retention_days,
            max_total_size_mb: settings.max_total_size_mb,
        }
    }
}

impl From<LoggingSettingsView> for LoggingSettings {
    fn from(settings: LoggingSettingsView) -> Self {
        Self {
            application_enabled: settings.application_enabled,
            request_enabled: settings.request_enabled,
            context_enabled: settings.context_enabled,
            retention_days: settings.retention_days,
            max_total_size_mb: settings.max_total_size_mb,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntryView {
    pub id: String,
    pub timestamp_ms: i64,
    pub level: String,
    pub title: String,
    pub summary: String,
    pub details: Option<String>,
}

impl From<LogEntry> for LogEntryView {
    fn from(entry: LogEntry) -> Self {
        Self {
            id: entry.id,
            timestamp_ms: entry.timestamp_ms,
            level: entry.level,
            title: entry.title,
            summary: entry.summary,
            details: entry.details,
        }
    }
}

pub fn get_logging_settings(core: &KeveraCore) -> LoggingSettingsView {
    core.core_inner().logs.settings().into()
}

pub fn set_logging_settings(
    core: &KeveraCore,
    settings: LoggingSettingsView,
) -> Result<(), CoreError> {
    let settings: LoggingSettings = settings.into();
    settings.validate()?;
    let encoded = serde_json::to_string(&settings).map_err(|error| {
        CoreError::internal(format!("failed to serialize logging settings: {error}"))
    })?;
    {
        let connection = core.core_inner().storage.lock()?;
        save_business_setting(&connection, BUSINESS_KEY_LOGGING, &encoded)?;
    }
    core.core_inner().logs.apply_settings(settings)
}

#[derive(Clone, Debug)]
pub struct LogPageView {
    pub entries: Vec<LogEntryView>,
    pub next_cursor: Option<String>,
    pub warnings: Vec<String>,
}

pub fn list_log_entries(
    core: &KeveraCore,
    category: LogCategoryView,
    limit: Option<u32>,
    cursor: Option<String>,
) -> Result<LogPageView, CoreError> {
    let page = core.core_inner().logs.list_page(
        category.into(),
        limit.unwrap_or(100) as usize,
        cursor.as_deref(),
    )?;
    Ok(LogPageView {
        entries: page.entries.into_iter().map(Into::into).collect(),
        next_cursor: page.next_cursor,
        warnings: page.warnings,
    })
}

pub fn clear_logs(core: &KeveraCore, category: Option<LogCategoryView>) -> Result<(), CoreError> {
    core.core_inner().logs.clear(category.map(Into::into))
}

pub fn prepare_log_export(
    core: &KeveraCore,
    category: Option<LogCategoryView>,
) -> Result<PreparedExportView, CoreError> {
    let (local_path, suggested_filename) = core
        .core_inner()
        .logs
        .prepare_export(category.map(Into::into))?;
    Ok(PreparedExportView {
        local_path,
        suggested_filename,
        mime_type: "application/x-ndjson".to_owned(),
    })
}

#[flutter_rust_bridge::frb(sync)]
pub fn append_application_log(
    core: &KeveraCore,
    level: String,
    source: String,
    message: String,
) -> Result<(), CoreError> {
    core.core_inner()
        .logs
        .append_application(&level, &source, &message)
}

#[flutter_rust_bridge::frb(sync)]
pub fn install_rust_diagnostics(core: &KeveraCore) -> Result<(), CoreError> {
    core.core_inner().logs.install_diagnostics()
}

pub fn import_native_logs(core: &KeveraCore, directory: String) -> Result<(), CoreError> {
    core.core_inner()
        .logs
        .import_native_logs(std::path::Path::new(&directory))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_business_storage() {
        let directory = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), true).unwrap();
        let settings = LoggingSettingsView {
            application_enabled: false,
            request_enabled: true,
            context_enabled: true,
            retention_days: 14,
            max_total_size_mb: 100,
        };

        set_logging_settings(&core, settings.clone()).unwrap();
        assert_eq!(get_logging_settings(&core), settings);

        drop(core);
        let reopened =
            KeveraCore::open(directory.path().to_string_lossy().into_owned(), true).unwrap();
        assert_eq!(get_logging_settings(&reopened), settings);
    }

    #[test]
    fn export_and_clear_use_the_prepared_file_boundary() {
        let directory = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(directory.path().to_string_lossy().into_owned(), true).unwrap();
        append_application_log(
            &core,
            "error".to_owned(),
            "FlutterError".to_owned(),
            "render failed".to_owned(),
        )
        .unwrap();

        let prepared = prepare_log_export(&core, Some(LogCategoryView::Application)).unwrap();
        let exported = std::fs::read_to_string(&prepared.local_path).unwrap();
        assert!(exported.contains("FlutterError"));
        assert!(exported.contains("render failed"));

        core.cleanup_prepared_file(prepared.local_path.clone())
            .unwrap();
        assert!(!std::path::Path::new(&prepared.local_path).exists());

        clear_logs(&core, Some(LogCategoryView::Application)).unwrap();
        assert!(
            list_log_entries(&core, LogCategoryView::Application, None, None)
                .unwrap()
                .entries
                .is_empty()
        );
    }
}
