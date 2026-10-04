use super::{
    core::KeveraCore,
    provider_profiles::{ProviderKindView, validate_provider_profile_base_url},
};
use crate::{
    error::CoreError,
    frb_generated::StreamSink,
    moments::{
        domain::MomentPost,
        settings::{BanterLevel, ImageToolPreset, MomentSettings, ProviderPreset},
    },
};
use rusqlite::OptionalExtension;

pub use crate::moments::domain::{
    MomentAuthorView, MomentJobStepView, MomentJobView, MomentPostView, MomentReactionView,
    MomentWatchEvent,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProviderPresetView {
    pub kind: String,
    pub base_url: Option<String>,
    pub api_key: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub profile_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImageToolPresetView {
    pub server_id: String,
    pub tool_name: String,
    pub arguments_json: String,
}

impl TryFrom<ImageToolPresetView> for ImageToolPreset {
    type Error = CoreError;

    fn try_from(view: ImageToolPresetView) -> Result<Self, Self::Error> {
        let preset = Self {
            server_id: view.server_id,
            tool_name: view.tool_name,
            arguments: serde_json::from_str(&view.arguments_json).map_err(|error| {
                CoreError::invalid_input(format!("Image tool arguments are invalid JSON: {error}"))
            })?,
        };
        preset.validate()?;
        Ok(preset)
    }
}

impl From<ImageToolPreset> for ImageToolPresetView {
    fn from(preset: ImageToolPreset) -> Self {
        Self {
            server_id: preset.server_id,
            tool_name: preset.tool_name,
            arguments_json: preset.arguments.to_string(),
        }
    }
}

impl From<ProviderPreset> for ProviderPresetView {
    fn from(p: ProviderPreset) -> Self {
        Self {
            kind: p.kind,
            base_url: p.base_url,
            api_key: p.api_key,
            model: p.model,
            allow_insecure_http: p.allow_insecure_http,
            profile_id: p.profile_id,
        }
    }
}

impl From<ProviderPresetView> for ProviderPreset {
    fn from(p: ProviderPresetView) -> Self {
        Self {
            kind: p.kind,
            base_url: p.base_url,
            api_key: p.api_key,
            model: p.model,
            allow_insecure_http: p.allow_insecure_http,
            profile_id: p.profile_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MomentSettingsView {
    pub model_preset: Option<ProviderPresetView>,
    pub image_tool: Option<ImageToolPresetView>,
    pub post_prompt: String,
    pub comment_prompt: String,
    pub reply_prompt: String,
    pub outreach_prompt: String,
    pub auto_reply: bool,
    pub stagger_enabled: bool,
    pub pull_to_post: bool,
    pub banter_level: String,
    pub concurrency: u32,
    pub user_display_name: String,
}

impl From<MomentSettings> for MomentSettingsView {
    fn from(s: MomentSettings) -> Self {
        Self {
            model_preset: s.model_preset.map(Into::into),
            image_tool: s.image_tool.map(Into::into),
            post_prompt: s.post_prompt,
            comment_prompt: s.comment_prompt,
            reply_prompt: s.reply_prompt,
            outreach_prompt: s.outreach_prompt,
            auto_reply: s.auto_reply,
            stagger_enabled: s.stagger_enabled,
            pull_to_post: s.pull_to_post,
            banter_level: match s.banter_level {
                BanterLevel::Off => "off".to_owned(),
                BanterLevel::Normal => "normal".to_owned(),
                BanterLevel::Lively => "lively".to_owned(),
            },
            concurrency: s.concurrency,
            user_display_name: s.user_display_name,
        }
    }
}

fn validate_moment_provider_preset(preset: &ProviderPreset) -> Result<(), CoreError> {
    let kind = match preset.kind.as_str() {
        "openai_compatible" => ProviderKindView::OpenAiCompatible,
        "gemini" => ProviderKindView::Gemini,
        "claude" => ProviderKindView::Claude,
        other => {
            return Err(CoreError::invalid_input(format!(
                "Unknown provider preset kind: {other}"
            )));
        }
    };
    if let Some(base_url) = &preset.base_url {
        validate_provider_profile_base_url(kind, base_url, preset.allow_insecure_http)?;
    }
    Ok(())
}

impl KeveraCore {
    fn moment_queue_context(&self) -> Result<(MomentSettings, String), CoreError> {
        let settings = {
            let conn = self.inner.storage.lock()?;
            crate::moments::storage::load_settings(&conn)?
        };
        let (_, model) =
            crate::moments::engine::resolve_provider(&self.inner, settings.model_preset.as_ref())?;
        Ok((settings, model))
    }

    pub fn start_moment_runner(&self) {
        self.moment_runner.start();
    }

    pub fn moment_feed(&self) -> Result<Vec<MomentPostView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        let settings = crate::moments::storage::load_settings(&conn)?;
        crate::moments::storage::get_feed(&conn, &settings.user_display_name)
    }

    pub fn watch_moments(&self, sink: StreamSink<MomentWatchEvent>) -> Result<(), CoreError> {
        let (initial_rev, mut rx) = crate::moments::storage::subscribe_watch();
        let _ = sink.add(MomentWatchEvent {
            revision: initial_rev,
        });
        self.inner.async_handle().spawn(async move {
            let mut last_revision = initial_rev;
            loop {
                let event = match rx.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => MomentWatchEvent {
                        revision: crate::moments::storage::current_revision(),
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                };
                if event.revision <= last_revision {
                    continue;
                }
                last_revision = event.revision;
                if sink.add(event).is_err() {
                    break;
                }
            }
        });
        Ok(())
    }

    pub fn compose_user_moment(
        &self,
        body: String,
        image_paths: Vec<String>,
    ) -> Result<MomentPostView, CoreError> {
        let _assets = self.inner.storage.reserve_asset_operation()?;
        let trimmed = body.trim();
        if trimmed.is_empty() && image_paths.is_empty() {
            return Err(CoreError::invalid_input(
                "A Moment needs text or at least one image.",
            ));
        }
        if image_paths.len() > 9 {
            return Err(CoreError::invalid_input(
                "A Moment can contain at most 9 images.",
            ));
        }
        let now = crate::storage::now_ms()?;
        let mut imported = Vec::with_capacity(image_paths.len());
        for path in image_paths {
            match self.inner.storage.asset_store().import_file(
                &path,
                std::path::Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
                crate::asset::AssetOrigin::Upload,
            ) {
                Ok(asset) => imported.push(asset),
                Err(error) => {
                    for asset in &imported {
                        let _ = self
                            .inner
                            .storage
                            .asset_store()
                            .delete_file(&asset.relative_path);
                    }
                    return Err(error);
                }
            }
        }
        let post = MomentPost {
            id: uuid::Uuid::new_v4().to_string(),
            author_character_id: None,
            created_at_ms: now,
            body: trimmed.to_owned(),
            image_prompt: None,
            model: None,
            prompt_version: "moment-v1".to_owned(),
        };
        let persist_result = (|| {
            let conn = self.inner.storage.lock()?;
            let tx = conn.unchecked_transaction()?;
            crate::moments::storage::insert_post_with_assets(&tx, &post, &imported)?;
            tx.commit()?;
            Ok::<(), CoreError>(())
        })();
        if let Err(error) = persist_result {
            for asset in &imported {
                let _ = self
                    .inner
                    .storage
                    .asset_store()
                    .delete_file(&asset.relative_path);
            }
            return Err(error);
        }
        crate::moments::storage::bump_revision();
        let conn = self.inner.storage.lock()?;
        let settings = crate::moments::storage::load_settings(&conn)?;
        crate::moments::storage::get_post_view(&conn, &post.id, &settings.user_display_name)?
            .ok_or_else(|| CoreError::internal("new Moment was not readable after commit"))
    }

    pub fn create_moment_post_job(
        &self,
        character_id: String,
        audience_ids: Vec<String>,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_post_job(
            &conn,
            &character_id,
            &audience_ids,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn invite_moment_reactions(
        &self,
        moment_id: String,
        audience_ids: Vec<String>,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_reactions_job(
            &conn,
            &moment_id,
            &audience_ids,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn add_user_moment_comment(
        &self,
        moment_id: String,
        body: String,
        reply_to_id: Option<String>,
    ) -> Result<MomentReactionView, CoreError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid_input("Comment body cannot be empty."));
        }
        let now = crate::storage::now_ms()?;
        let rx_id = uuid::Uuid::new_v4().to_string();
        let reaction = crate::moments::domain::MomentReaction {
            id: rx_id.clone(),
            moment_id: moment_id.clone(),
            author_character_id: None,
            kind: "comment".to_owned(),
            body: trimmed.to_owned(),
            reply_to_id: reply_to_id.clone(),
            created_at_ms: now,
        };

        let (settings, reply_to_author_name) = {
            let conn = self.inner.storage.lock()?;
            let settings = crate::moments::storage::load_settings(&conn)?;
            let reply_to_author_name = if let Some(target_id) = &reply_to_id {
                let author_char_id = conn
                    .query_row(
                        "SELECT author_character_id FROM moment_reactions
                         WHERE id = ?1 AND moment_id = ?2 AND kind = 'comment'",
                        rusqlite::params![target_id, moment_id],
                        |row| row.get::<_, Option<String>>(0),
                    )
                    .optional()?
                    .ok_or_else(|| {
                        CoreError::invalid_input(
                            "Reply target must be a comment on the same Moment.",
                        )
                    })?;
                match author_char_id {
                    Some(cid) => conn
                        .query_row("SELECT name FROM characters WHERE id = ?1", [cid], |r| {
                            r.get(0)
                        })
                        .optional()?
                        .or_else(|| Some(String::new())),
                    None => Some(settings.user_display_name.clone()),
                }
            } else {
                None
            };
            crate::moments::storage::insert_reaction(&conn, &reaction)?;
            (settings, reply_to_author_name)
        };

        if settings.auto_reply
            && let Ok((_, model)) = crate::moments::engine::resolve_provider(
                &self.inner,
                settings.model_preset.as_ref(),
            )
        {
            let conn = self.inner.storage.lock()?;
            let _ = crate::moments::queue::enqueue_replies_job(
                &conn,
                &moment_id,
                &rx_id,
                reply_to_id.as_deref(),
                &settings,
                &model,
            );
            self.moment_runner.notify();
        }

        Ok(MomentReactionView {
            id: rx_id,
            moment_id,
            author: MomentAuthorView::User {
                name: settings.user_display_name,
            },
            kind: "comment".to_owned(),
            body: trimmed.to_owned(),
            reply_to_id,
            reply_to_author_name,
            created_at_ms: now,
        })
    }

    pub fn toggle_user_moment_like(&self, moment_id: String) -> Result<bool, CoreError> {
        let conn = self.inner.storage.lock()?;
        crate::moments::storage::toggle_user_like(&conn, &moment_id)
    }

    pub fn regenerate_moment_reaction(&self, reaction_id: String) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id =
            crate::moments::queue::enqueue_regenerate_job(&conn, &reaction_id, &settings, &model)?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn start_moment_banter(&self, moment_id: String) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id =
            crate::moments::queue::enqueue_banter_job(&conn, &moment_id, &settings, &model)?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn start_moment_outreach(
        &self,
        moment_id: String,
        character_id: String,
    ) -> Result<String, CoreError> {
        let (settings, model) = self.moment_queue_context()?;
        let conn = self.inner.storage.lock()?;
        let job_id = crate::moments::queue::enqueue_outreach_job(
            &conn,
            &moment_id,
            &character_id,
            &settings,
            &model,
        )?;
        self.moment_runner.notify();
        Ok(job_id)
    }

    pub fn cancel_moment_job(&self, job_id: String) -> Result<bool, CoreError> {
        self.moment_runner.cancel(&job_id)
    }

    pub fn retry_moment_job(&self, job_id: String) -> Result<bool, CoreError> {
        self.moment_runner.retry(&job_id)
    }

    pub fn list_moment_jobs(&self) -> Result<Vec<MomentJobView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        crate::moments::queue::list_jobs(&conn)
    }

    pub fn get_moment_settings(&self) -> Result<MomentSettingsView, CoreError> {
        let conn = self.inner.storage.lock()?;
        let mut settings = crate::moments::storage::load_settings(&conn)?;
        if let Some(preset) = &mut settings.model_preset
            && preset.profile_id.is_none()
            && preset.api_key.is_empty()
            && let Some(key) = self.inner.moments_preset_api_key()
        {
            preset.api_key = key;
        }
        Ok(settings.into())
    }

    pub fn set_moments_preset_api_key(&self, api_key: Option<String>) {
        self.inner.set_moments_preset_api_key(api_key);
    }

    pub fn update_moment_settings(
        &self,
        patch_json: String,
    ) -> Result<MomentSettingsView, CoreError> {
        let conn = self.inner.storage.lock()?;
        let mut settings = crate::moments::storage::load_settings(&conn)?;
        let mut next_preset_api_key = None;

        let value: serde_json::Value = serde_json::from_str(&patch_json).map_err(|error| {
            CoreError::invalid_input(format!("Moment settings patch is invalid JSON: {error}"))
        })?;
        let patch = value.as_object().ok_or_else(|| {
            CoreError::invalid_input("Moment settings patch must be a JSON object.")
        })?;
        let invalid_field = |name: &str| {
            CoreError::invalid_input(format!(
                "Moment setting `{name}` has an invalid type or value."
            ))
        };

        if let Some(value) = patch.get("user_display_name") {
            settings.user_display_name = value
                .as_str()
                .ok_or_else(|| invalid_field("user_display_name"))?
                .to_owned();
        }
        if let Some(value) = patch.get("concurrency") {
            let concurrency = value.as_u64().ok_or_else(|| invalid_field("concurrency"))?;
            settings.concurrency =
                u32::try_from(concurrency).map_err(|_| invalid_field("concurrency"))?;
        }
        if let Some(value) = patch.get("auto_reply") {
            settings.auto_reply = value.as_bool().ok_or_else(|| invalid_field("auto_reply"))?;
        }
        if let Some(value) = patch.get("stagger_enabled") {
            settings.stagger_enabled = value
                .as_bool()
                .ok_or_else(|| invalid_field("stagger_enabled"))?;
        }
        if let Some(value) = patch.get("pull_to_post") {
            settings.pull_to_post = value
                .as_bool()
                .ok_or_else(|| invalid_field("pull_to_post"))?;
        }
        if let Some(value) = patch.get("post_prompt") {
            settings.post_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("post_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("comment_prompt") {
            settings.comment_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("comment_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("reply_prompt") {
            settings.reply_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("reply_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("outreach_prompt") {
            settings.outreach_prompt = value
                .as_str()
                .ok_or_else(|| invalid_field("outreach_prompt"))?
                .to_owned();
        }
        if let Some(value) = patch.get("banter_level") {
            settings.banter_level = match value
                .as_str()
                .ok_or_else(|| invalid_field("banter_level"))?
            {
                "off" => BanterLevel::Off,
                "normal" => BanterLevel::Normal,
                "lively" => BanterLevel::Lively,
                _ => return Err(invalid_field("banter_level")),
            };
        }
        if let Some(preset_value) = patch.get("model_preset") {
            if preset_value.is_null() {
                settings.model_preset = None;
                next_preset_api_key = Some(None);
            } else {
                let preset = serde_json::from_value::<ProviderPreset>(preset_value.clone())
                    .map_err(|error| {
                        CoreError::invalid_input(format!("Moment model preset is invalid: {error}"))
                    })?;
                validate_moment_provider_preset(&preset)?;
                next_preset_api_key =
                    Some((!preset.api_key.trim().is_empty()).then(|| preset.api_key.clone()));
                settings.model_preset = Some(preset);
            }
        }
        if let Some(image_tool) = patch.get("image_tool") {
            if image_tool.is_null() {
                settings.image_tool = None;
            } else {
                let view: ImageToolPresetView = serde_json::from_value(image_tool.clone())
                    .map_err(|error| {
                        CoreError::invalid_input(format!(
                            "Image tool configuration is invalid: {error}"
                        ))
                    })?;
                settings.image_tool = Some(view.try_into()?);
            }
        }

        settings.sanitize();
        if let Some(profile_id) = settings
            .model_preset
            .as_ref()
            .and_then(|preset| preset.profile_id.as_deref())
        {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM provider_models WHERE id = ?1)",
                [profile_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::invalid_input(
                    "The selected Moments provider profile no longer exists.",
                ));
            }
        }
        if let Some(image_tool) = &settings.image_tool {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM mcp_servers WHERE id = ?1)",
                [&image_tool.server_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(CoreError::invalid_input(
                    "The selected Moments MCP server no longer exists.",
                ));
            }
        }
        crate::moments::storage::save_settings(&conn, &settings)?;
        if let Some(api_key) = next_preset_api_key {
            let credentials = settings.model_preset.as_ref().and_then(|preset| {
                preset
                    .profile_id
                    .as_ref()
                    .map(|id| crate::generation::MomentsModelCredentials {
                        model_id: id.clone(),
                        kind: preset.kind.clone(),
                        base_url: preset.base_url.clone().unwrap_or_default(),
                        api_key: api_key.clone().unwrap_or_default(),
                        headers: Vec::new(),
                    })
            });
            self.inner
                .set_moments_preset_api_key(if credentials.is_none() { api_key } else { None });
            *self
                .inner
                .moments_model_credentials
                .lock()
                .map_err(|_| CoreError::internal("Moments credential lock poisoned."))? =
                credentials;
        }
        drop(conn);
        Ok(settings.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::provider_profiles::ProviderProfileInput;

    #[test]
    fn moment_settings_reject_invalid_patches_without_mutation() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let initial = core.get_moment_settings().unwrap();

        for patch in [
            "{".to_owned(),
            "[]".to_owned(),
            serde_json::json!({"auto_reply": "yes"}).to_string(),
            serde_json::json!({"banter_level": "unknown"}).to_string(),
            serde_json::json!({"concurrency": u64::from(u32::MAX) + 1}).to_string(),
            serde_json::json!({"model_preset": {"kind": 3}}).to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "openai_compatible",
                    "base_url": "https://user:secret@example.com/v1",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": null
                }
            })
            .to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "gemini",
                    "base_url": "https://example.com/api?token=secret",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": null
                }
            })
            .to_string(),
            serde_json::json!({
                "model_preset": {
                    "kind": "openai_compatible",
                    "base_url": "https://api.openai.com/v1",
                    "api_key": "secret",
                    "model": "model",
                    "allow_insecure_http": false,
                    "profile_id": "missing-profile"
                }
            })
            .to_string(),
            serde_json::json!({
                "image_tool": {
                    "server_id": "missing-server",
                    "tool_name": "generate_image",
                    "arguments_json": "{\"prompt\":\"{{prompt}}\"}"
                }
            })
            .to_string(),
        ] {
            let error = core.update_moment_settings(patch).unwrap_err();
            assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
            assert_eq!(core.get_moment_settings().unwrap(), initial);
        }

        let updated = core
            .update_moment_settings(
                serde_json::json!({
                    "auto_reply": false,
                    "banter_level": "lively",
                    "concurrency": 9
                })
                .to_string(),
            )
            .unwrap();
        assert!(!updated.auto_reply);
        assert_eq!(updated.banter_level, "lively");
        assert_eq!(
            updated.concurrency,
            crate::moments::settings::MAX_CONCURRENCY
        );
    }

    #[test]
    fn moment_job_with_saved_provider_profile_does_not_reenter_storage_lock() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let profile = core
            .create_provider_profile(ProviderProfileInput {
                display_name: "Moments".to_owned(),
                kind: ProviderKindView::OpenAiCompatible,
                base_url: "https://api.openai.com/v1".to_owned(),
                model: "gpt-5.1".to_owned(),
                allow_insecure_http: false,
                context_window_tokens: None,
                response_reserve_tokens: None,
                reasoning_effort: None,
                use_responses_api: true,
            })
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({
                "model_preset": {
                    "profile_id": profile.id,
                    "kind": "openai_compatible",
                    "base_url": profile.base_url,
                    "api_key": "test-key",
                    "model": profile.model,
                    "allow_insecure_http": false
                }
            })
            .to_string(),
        )
        .unwrap();
        let character = core
            .create_character("Alice".to_owned(), "system".to_owned())
            .unwrap();

        let job_id = core
            .create_moment_post_job(character.id, Vec::new())
            .unwrap();
        assert!(
            core.list_moment_jobs()
                .unwrap()
                .iter()
                .any(|job| job.id == job_id)
        );
    }

    #[test]
    fn user_moment_imports_images_into_canonical_assets() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.png");
        std::fs::write(&source, crate::asset::tests::MIN_PNG).unwrap();
        let core = KeveraCore::open(
            temp.path().join("data").to_string_lossy().into_owned(),
            false,
        )
        .unwrap();

        let post = core
            .compose_user_moment(String::new(), vec![source.to_string_lossy().into_owned()])
            .unwrap();
        assert_eq!(post.images.len(), 1);

        let asset = core
            .get_asset(post.images[0].asset_id.clone())
            .unwrap()
            .expect("Moment image asset exists");
        assert_eq!(asset.mime_type, "image/png");
        assert!(std::path::Path::new(&asset.display_path).is_file());
        let conn = core.inner.storage.lock().unwrap();
        let origin: String = conn
            .query_row(
                "SELECT origin FROM assets WHERE id = ?1",
                [post.images[0].asset_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(origin, "upload");
    }

    #[test]
    fn user_moment_reply_rejects_a_target_from_another_post() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();
        let first = core
            .compose_user_moment("first".to_owned(), Vec::new())
            .unwrap();
        let first_comment = core
            .add_user_moment_comment(first.id, "first comment".to_owned(), None)
            .unwrap();
        let second = core
            .compose_user_moment("second".to_owned(), Vec::new())
            .unwrap();

        let error = core
            .add_user_moment_comment(
                second.id.clone(),
                "cross-post reply".to_owned(),
                Some(first_comment.id),
            )
            .unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        let second_after = core
            .moment_feed()
            .unwrap()
            .into_iter()
            .find(|post| post.id == second.id)
            .unwrap();
        assert!(second_after.comments.is_empty());
    }
}
