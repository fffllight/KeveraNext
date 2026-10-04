use crate::{
    error::CoreError,
    generation::CoreInner,
    moments::{
        queue::MomentRunner,
        storage::{load_business_setting, save_business_setting},
    },
    storage::Storage,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// "adaptive" | "balanced"
    pub refresh_rate_mode: String,
    /// "system" | "light" | "dark"
    pub theme_mode: String,
    /// "system" | "zh_Hans" | "en"
    pub locale: String,
    pub markdown_user: bool,
    pub markdown_reasoning: bool,
    pub markdown_assistant: bool,
    pub auto_collapse_code_block: bool,
    pub auto_collapse_code_block_lines: i64,
    pub code_block_wrap: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            refresh_rate_mode: "adaptive".to_string(),
            theme_mode: "system".to_string(),
            locale: "system".to_string(),
            markdown_user: true,
            markdown_assistant: true,
            // KeveraNext 现状：reasoning 正文是纯文本，故默认 false 保持现状
            markdown_reasoning: false,
            auto_collapse_code_block: false,
            auto_collapse_code_block_lines: 2,
            code_block_wrap: false,
        }
    }
}

const BUSINESS_KEY_DISPLAY: &str = "ui.display";

#[flutter_rust_bridge::frb(opaque)]
pub struct KeveraCore {
    pub(crate) inner: Arc<CoreInner>,
    pub(super) moment_runner: Arc<MomentRunner>,
}

impl KeveraCore {
    pub(crate) fn core_inner(&self) -> &CoreInner {
        &self.inner
    }

    pub fn open(data_directory: String, enable_debug_tools: bool) -> Result<Self, CoreError> {
        let path = PathBuf::from(data_directory);
        if path.as_os_str().is_empty() {
            return Err(CoreError::invalid_input("Data directory cannot be empty."));
        }
        let inner = Arc::new(CoreInner::new_with_debug_tools(
            Storage::open(path)?,
            enable_debug_tools,
        )?);
        let moment_runner = Arc::new(MomentRunner::new(Arc::clone(&inner)));
        Ok(Self {
            inner,
            moment_runner,
        })
    }

    pub fn get_display_settings(&self) -> Result<DisplaySettings, CoreError> {
        let conn = self.inner.storage.lock()?;
        match load_business_setting(&conn, BUSINESS_KEY_DISPLAY)? {
            Some(raw) => serde_json::from_str(&raw)
                .map_err(|e| CoreError::internal(format!("failed to parse display settings: {e}"))),
            // 无记录 → 默认值（首次启动）
            None => Ok(DisplaySettings::default()),
        }
    }

    pub fn set_display_settings(&self, settings: DisplaySettings) -> Result<(), CoreError> {
        if !matches!(settings.refresh_rate_mode.as_str(), "adaptive" | "balanced") {
            return Err(CoreError::invalid_input("Invalid refresh rate mode."));
        }
        let conn = self.inner.storage.lock()?;
        let json = serde_json::to_string(&settings).map_err(|e| {
            CoreError::internal(format!("failed to serialize display settings: {e}"))
        })?;
        save_business_setting(&conn, BUSINESS_KEY_DISPLAY, &json)
    }
}

impl Drop for KeveraCore {
    fn drop(&mut self) {
        self.moment_runner.stop();
    }
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_settings_default_on_fresh_open() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let s = core.get_display_settings().unwrap();
        assert_eq!(s, DisplaySettings::default());
        assert_eq!(s.theme_mode, "system");
        assert_eq!(s.locale, "system");
        assert_eq!(s.refresh_rate_mode, "adaptive");
    }

    #[test]
    fn display_settings_roundtrip_and_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().to_str().unwrap().to_owned();
        let core = KeveraCore::open(path.clone(), false).unwrap();
        let mut s = core.get_display_settings().unwrap();
        s.theme_mode = "dark".into();
        s.locale = "zh_Hans".into();
        s.refresh_rate_mode = "balanced".into();
        s.auto_collapse_code_block = true;
        core.set_display_settings(s.clone()).unwrap();
        assert_eq!(core.get_display_settings().unwrap(), s);
        drop(core);
        let core = KeveraCore::open(path, false).unwrap();
        assert_eq!(core.get_display_settings().unwrap().theme_mode, "dark");
        assert_eq!(core.get_display_settings().unwrap().locale, "zh_Hans");
        assert_eq!(
            core.get_display_settings().unwrap().refresh_rate_mode,
            "balanced"
        );
        assert!(
            core.get_display_settings()
                .unwrap()
                .auto_collapse_code_block
        );
    }

    #[test]
    fn display_settings_reject_invalid_refresh_mode() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let mut settings = core.get_display_settings().unwrap();
        settings.refresh_rate_mode = "maximum".into();
        assert!(core.set_display_settings(settings).is_err());
        assert_eq!(
            core.get_display_settings().unwrap().refresh_rate_mode,
            "adaptive"
        );
    }

    #[test]
    fn display_settings_partial_json_fills_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        {
            let conn = core.inner.storage.lock().unwrap();
            save_business_setting(&conn, BUSINESS_KEY_DISPLAY, r#"{"theme_mode":"dark"}"#).unwrap();
        }
        let s = core.get_display_settings().unwrap();
        assert_eq!(s.theme_mode, "dark");
        assert_eq!(s.locale, "system");
        assert_eq!(s.refresh_rate_mode, "adaptive");
        assert!(s.markdown_user);
        assert_eq!(s.auto_collapse_code_block_lines, 2);
    }
}
