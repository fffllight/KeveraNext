use super::core::KeveraCore;
use crate::error::CoreError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormatView {
    Markdown,
    Json,
}

impl From<ExportFormatView> for crate::export::ExportFormat {
    fn from(view: ExportFormatView) -> Self {
        match view {
            ExportFormatView::Markdown => Self::Markdown,
            ExportFormatView::Json => Self::Json,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedExportView {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

impl From<crate::export::PreparedExport> for PreparedExportView {
    fn from(e: crate::export::PreparedExport) -> Self {
        Self {
            local_path: e.local_path,
            suggested_filename: e.suggested_filename,
            mime_type: e.mime_type,
        }
    }
}

pub struct RestoredBackupView {
    pub api_keys_json: Option<String>,
    pub needs_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedBackupView {
    pub local_path: String,
    pub suggested_filename: String,
    pub mime_type: String,
}

impl From<crate::backup::PreparedBackup> for PreparedBackupView {
    fn from(b: crate::backup::PreparedBackup) -> Self {
        Self {
            local_path: b.local_path,
            suggested_filename: b.suggested_filename,
            mime_type: b.mime_type,
        }
    }
}

impl KeveraCore {
    pub fn prepare_conversation_export(
        &self,
        conversation_id: String,
        format: ExportFormatView,
    ) -> Result<PreparedExportView, CoreError> {
        self.inner
            .prepare_conversation_export(&conversation_id, format.into())
            .map(Into::into)
    }

    pub fn prepare_full_backup(
        &self,
        api_keys_json: Option<String>,
    ) -> Result<PreparedBackupView, CoreError> {
        self.inner
            .prepare_full_backup_with_api_keys(api_keys_json.as_deref())
            .map(Into::into)
    }

    pub fn apply_restore(&self, backup_path: String) -> Result<RestoredBackupView, CoreError> {
        let restored = self.inner.restore_backup(&backup_path)?;
        // The restored database can hold pending Moment steps.
        self.moment_runner.notify();
        Ok(RestoredBackupView {
            api_keys_json: restored.api_keys_json,
            needs_restart: restored.reinitialize_error.is_some(),
        })
    }

    pub fn cleanup_prepared_file(&self, local_path: String) -> Result<(), CoreError> {
        self.inner.cleanup_prepared_file(&local_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_restore_does_not_rebind_old_moments_credential() {
        let source_dir = tempfile::tempdir().unwrap();
        let source = KeveraCore::open(source_dir.path().to_str().unwrap().into(), false).unwrap();
        source.update_moment_settings(serde_json::json!({"model_preset": {
            "kind":"openai_compatible", "base_url":"https://restored.example/v1", "model":"test", "api_key":""
        }}).to_string()).unwrap();
        let archive = source.prepare_full_backup(None).unwrap();
        let live_dir = tempfile::tempdir().unwrap();
        let live = KeveraCore::open(live_dir.path().to_str().unwrap().into(), false).unwrap();
        live.set_moments_preset_api_key(Some("audit-placeholder-credential".into()));
        live.apply_restore(archive.local_path).unwrap();
        let restored = live.get_moment_settings().unwrap().model_preset.unwrap();
        assert_eq!(
            restored.base_url.as_deref(),
            Some("https://restored.example/v1")
        );
        assert!(
            restored.api_key.is_empty(),
            "restored provider inherited an unrelated pre-restore credential"
        );
    }
}
