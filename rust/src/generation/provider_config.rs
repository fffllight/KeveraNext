use std::sync::Arc;

use super::CoreInner;
use crate::{
    error::CoreError,
    logging::{LogStore, logged_provider},
    provider::Provider,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Unconfigured,
    OpenAiCompatible,
    Gemini,
    Claude,
    GeminiGenerateContent,
}

impl ProviderKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unconfigured => "unconfigured",
            Self::OpenAiCompatible => "openai_compatible",
            Self::Gemini => "gemini_interactions",
            Self::Claude => "claude_messages",
            Self::GeminiGenerateContent => "gemini_generate_content",
        }
    }
}

pub(crate) struct ActiveProvider {
    pub(crate) instance: Arc<dyn Provider>,
    pub(crate) summary: ProviderSummary,
}

impl ActiveProvider {
    pub(super) fn unconfigured(logs: Arc<LogStore>) -> Self {
        // Unit tests use deterministic generation without network access.
        #[cfg(test)]
        let instance: Arc<dyn Provider> = Arc::new(crate::provider::MockProvider::default());
        #[cfg(not(test))]
        let instance: Arc<dyn Provider> = Arc::new(crate::provider::UnconfiguredProvider);
        Self {
            instance: logged_provider(instance, logs, "unconfigured", "", None),
            summary: ProviderSummary {
                kind: ProviderKind::Unconfigured,
                base_url: None,
                model: String::new(),
            },
        }
    }
}

impl CoreInner {
    pub(super) fn reset_provider_after_restore(&self) -> Result<(), CoreError> {
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
        let mut prompt_budget = self
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))?;
        *provider = ActiveProvider::unconfigured(Arc::clone(&self.logs));
        *prompt_budget = None;
        Ok(())
    }

    #[cfg(test)]
    pub fn provider_summary(&self) -> Result<ProviderSummary, CoreError> {
        self.provider
            .lock()
            .map(|provider| provider.summary.clone())
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))
    }

    pub(crate) fn snapshot_active_provider(
        &self,
    ) -> Result<(Arc<dyn Provider>, ProviderSummary), CoreError> {
        let guard = self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
        Ok((guard.instance.clone(), guard.summary.clone()))
    }

    pub fn clear_active_provider(&self) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        let active = ActiveProvider::unconfigured(Arc::clone(&self.logs));
        let summary = active.summary.clone();
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
        let mut prompt_budget = self
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))?;
        self.storage.clear_active_provider_profile_id()?;
        *provider = active;
        *prompt_budget = None;
        Ok(summary)
    }

    #[cfg(test)]
    pub fn activate_provider_profile(
        &self,
        id: &str,
        api_key: &str,
    ) -> Result<ProviderSummary, CoreError> {
        let profile = self
            .storage
            .get_provider_profile(id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;
        self.activate_model_with_headers(
            id,
            &super::model_tasks::profile_credential_target(&profile)?,
            api_key,
            &[],
        )
    }

    pub(crate) fn activate_model_with_headers(
        &self,
        id: &str,
        credential_target: &str,
        api_key: &str,
        headers: &[crate::api::providers::RequestHeader],
    ) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;

        let profile = self
            .storage
            .get_provider_profile(id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;

        if super::model_tasks::profile_credential_target(&profile)? != credential_target {
            return Err(CoreError::invalid_input("Model credential target changed."));
        }
        let (instance, summary) = self.build_saved_model(id, api_key, headers)?;
        let budget = match (
            profile.context_window_tokens,
            profile.response_reserve_tokens,
        ) {
            (Some(window), Some(reserve)) => {
                let spec = crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: window,
                    response_reserve_tokens: reserve,
                };
                spec.validate()?;
                Some(spec)
            }
            _ => None,
        };

        let mut provider = self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))?;
        let mut prompt_budget = self
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("prompt budget lock poisoned"))?;
        self.storage.set_active_provider_profile_id(id)?;
        *provider = ActiveProvider {
            instance,
            summary: summary.clone(),
        };
        *prompt_budget = budget;

        Ok(summary)
    }

    pub(crate) fn build_saved_model(
        &self,
        id: &str,
        key: &str,
        headers: &[crate::api::providers::RequestHeader],
    ) -> Result<(Arc<dyn Provider>, ProviderSummary), CoreError> {
        let (model, provider) = {
            let conn = self.storage.lock()?;
            let model = crate::api::providers::model(&conn, id)?;
            let provider = crate::api::providers::supplier(&conn, &model.provider_id)?;
            (model, provider)
        };
        let options = crate::api::providers::options(&provider.config, &model.config, headers)?;
        let instance = crate::provider::catalog::build(
            &provider.config,
            &model.config,
            key,
            options,
            self.http.clone(),
        )?;
        let summary = ProviderSummary {
            kind: match provider.config.kind.as_str() {
                "gemini" => {
                    if model.config.protocol == "gemini_generate_content" {
                        ProviderKind::GeminiGenerateContent
                    } else {
                        ProviderKind::Gemini
                    }
                }
                "claude" => ProviderKind::Claude,
                _ => ProviderKind::OpenAiCompatible,
            },
            base_url: Some(crate::provider::catalog::base_url(&provider.config)?.to_string()),
            model: model.config.model.clone(),
        };
        Ok((
            logged_provider(
                instance,
                Arc::clone(&self.logs),
                &model.config.protocol,
                &model.config.model,
                summary.base_url.clone(),
            ),
            summary,
        ))
    }

    #[cfg(test)]
    pub fn delete_provider_profile(&self, id: &str) -> Result<(), CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        let conn = self.storage.lock()?;
        let active_id = crate::storage::provider_profiles::get_active_provider_profile_id(&conn)?;
        if active_id.as_deref() == Some(id) {
            return Err(CoreError::invalid_input(
                "Activate another provider before deleting this one.",
            ));
        }
        let moment_settings = crate::moments::storage::load_settings(&conn)?;
        if moment_settings
            .model_preset
            .as_ref()
            .and_then(|preset| preset.profile_id.as_deref())
            == Some(id)
        {
            return Err(CoreError::invalid_input(
                "Change the Moments provider before deleting this profile.",
            ));
        }
        crate::storage::provider_profiles::delete_provider_profile(&conn, id)?;
        Ok(())
    }
}

/// Direct provider setup for tests; production configures providers through profiles.
#[cfg(test)]
impl CoreInner {
    pub fn configure_open_ai_compatible(
        &self,
        base_url: String,
        api_key: String,
        model: String,
        allow_insecure_http: bool,
    ) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        use crate::provider::{OpenAiCompatibleConfig, OpenAiCompatibleProvider};

        let config = OpenAiCompatibleConfig {
            base_url,
            api_key,
            model,
            allow_insecure_http,
            reasoning_effort: None,
            single_system_message: false,
        };
        let instance = OpenAiCompatibleProvider::new(config.clone(), self.http.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::OpenAiCompatible,
            base_url: Some(config.base_url.trim().trim_end_matches('/').to_owned()),
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: logged_provider(
                    Arc::new(instance),
                    Arc::clone(&self.logs),
                    "openai_compatible",
                    config.model.trim(),
                    Some(config.base_url.trim().trim_end_matches('/').to_owned()),
                ),
                summary: summary.clone(),
            };
        Ok(summary)
    }

    pub fn configure_gemini(
        &self,
        api_key: String,
        model: String,
    ) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        use crate::provider::{GeminiInteractionsConfig, GeminiInteractionsProvider};

        let config = GeminiInteractionsConfig {
            api_key,
            model,
            reasoning_effort: None,
            allow_insecure_http: false,
        };
        let instance = GeminiInteractionsProvider::new(config.clone(), self.http.clone())?;
        let summary = ProviderSummary {
            kind: ProviderKind::Gemini,
            base_url: None,
            model: config.model.trim().to_owned(),
        };
        *self
            .provider
            .lock()
            .map_err(|_| CoreError::internal("provider configuration lock was poisoned"))? =
            ActiveProvider {
                instance: logged_provider(
                    Arc::new(instance),
                    Arc::clone(&self.logs),
                    "gemini_interactions",
                    config.model.trim(),
                    Some(crate::provider::GEMINI_BASE_URL.to_owned()),
                ),
                summary: summary.clone(),
            };
        Ok(summary)
    }
}
