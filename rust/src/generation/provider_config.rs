use std::sync::Arc;

use super::CoreInner;
use crate::{
    error::CoreError,
    logging::{LogStore, logged_provider},
    provider::{
        GeminiInteractionsConfig, GeminiInteractionsProvider, MockProvider, OpenAiCompatibleConfig,
        OpenAiCompatibleProvider, OpenAiResponsesProvider, Provider, ReasoningEffort,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Mock,
    OpenAiCompatible,
    Gemini,
}

pub(super) struct ActiveProvider {
    pub(super) instance: Arc<dyn Provider>,
    pub(super) summary: ProviderSummary,
}

pub(crate) fn build_provider_from_profile(
    profile: &crate::storage::provider_profiles::ProviderProfileRow,
    api_key: &str,
    logs: Arc<LogStore>,
) -> Result<(Arc<dyn Provider>, ProviderSummary), CoreError> {
    match profile.kind.as_str() {
        "openai_compatible" => {
            let config = OpenAiCompatibleConfig {
                base_url: profile.base_url.clone(),
                api_key: api_key.to_owned(),
                model: profile.model.clone(),
                allow_insecure_http: profile.allow_insecure_http,
                reasoning_effort: profile
                    .reasoning_effort
                    .as_deref()
                    .and_then(ReasoningEffort::parse),
            };
            let (instance, protocol): (Arc<dyn Provider>, &str) = if profile.use_responses_api {
                (
                    Arc::new(OpenAiResponsesProvider::new(config.clone())?),
                    "openai_responses",
                )
            } else {
                (
                    Arc::new(OpenAiCompatibleProvider::new(config.clone())?),
                    "openai_compatible",
                )
            };
            let instance = logged_provider(
                instance,
                logs,
                protocol,
                config.model.trim(),
                Some(config.base_url.trim().trim_end_matches('/').to_owned()),
            );
            let summary = ProviderSummary {
                kind: ProviderKind::OpenAiCompatible,
                base_url: Some(config.base_url.trim().trim_end_matches('/').to_owned()),
                model: config.model.trim().to_owned(),
            };
            Ok((instance, summary))
        }
        "gemini" => {
            let config = GeminiInteractionsConfig {
                api_key: api_key.to_owned(),
                model: profile.model.clone(),
                reasoning_effort: profile
                    .reasoning_effort
                    .as_deref()
                    .and_then(ReasoningEffort::parse),
                allow_insecure_http: profile.allow_insecure_http,
            };
            let instance = if profile.base_url.trim().is_empty() {
                GeminiInteractionsProvider::new(config.clone())?
            } else {
                GeminiInteractionsProvider::new_with_base_url(config.clone(), &profile.base_url)?
            };
            let summary = ProviderSummary {
                kind: ProviderKind::Gemini,
                base_url: (!profile.base_url.trim().is_empty())
                    .then(|| profile.base_url.trim().trim_end_matches('/').to_owned()),
                model: config.model.trim().to_owned(),
            };
            Ok((
                logged_provider(
                    Arc::new(instance),
                    logs,
                    "gemini_interactions",
                    config.model.trim(),
                    Some(
                        if profile.base_url.trim().is_empty() {
                            crate::provider::GEMINI_BASE_URL
                        } else {
                            profile.base_url.trim().trim_end_matches('/')
                        }
                        .to_owned(),
                    ),
                ),
                summary,
            ))
        }
        other => Err(CoreError::invalid_input(format!(
            "Unknown provider kind: {other}"
        ))),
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
        *provider = ActiveProvider {
            instance: logged_provider(
                Arc::new(MockProvider::default()),
                Arc::clone(&self.logs),
                "mock",
                "deterministic",
                None,
            ),
            summary: ProviderSummary {
                kind: ProviderKind::Mock,
                base_url: None,
                model: "deterministic".to_owned(),
            },
        };
        *prompt_budget = None;
        Ok(())
    }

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

    pub fn use_mock_provider(&self) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        let active = ActiveProvider {
            instance: logged_provider(
                Arc::new(MockProvider::default()),
                Arc::clone(&self.logs),
                "mock",
                "deterministic",
                None,
            ),
            summary: ProviderSummary {
                kind: ProviderKind::Mock,
                base_url: None,
                model: "deterministic".to_owned(),
            },
        };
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

    pub fn activate_provider_profile(
        &self,
        id: &str,
        api_key: &str,
    ) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation().map_err(|error| {
            if error.kind == crate::error::CoreErrorKind::ConversationBusy {
                CoreError::invalid_input("Cannot switch providers while a generation is active.")
            } else {
                error
            }
        })?;

        let profile = self
            .storage
            .get_provider_profile(id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;

        let (instance, summary) =
            build_provider_from_profile(&profile, api_key, Arc::clone(&self.logs))?;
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

    pub fn configure_open_ai_compatible(
        &self,
        base_url: String,
        api_key: String,
        model: String,
        allow_insecure_http: bool,
    ) -> Result<ProviderSummary, CoreError> {
        let _reservation = self.reserve_provider_mutation()?;
        let config = OpenAiCompatibleConfig {
            base_url,
            api_key,
            model,
            allow_insecure_http,
            reasoning_effort: None,
        };
        let instance = OpenAiCompatibleProvider::new(config.clone())?;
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
        let config = GeminiInteractionsConfig {
            api_key,
            model,
            reasoning_effort: None,
            allow_insecure_http: false,
        };
        let instance = GeminiInteractionsProvider::new(config.clone())?;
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
