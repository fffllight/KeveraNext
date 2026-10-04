use super::core::KeveraCore;
use crate::{
    error::CoreError,
    generation::{ProviderKind, ProviderSummary},
};

pub(super) fn validate_provider_profile_base_url(
    kind: ProviderKindView,
    base_url: &str,
    allow_insecure_http: bool,
) -> Result<(), CoreError> {
    let base_url = base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return if kind == ProviderKindView::Gemini {
            Ok(())
        } else {
            Err(CoreError::invalid_input("Base URL is required."))
        };
    }
    let parsed = reqwest::Url::parse(base_url)
        .map_err(|e| CoreError::invalid_input(format!("Provider base URL is invalid: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CoreError::invalid_input(
            "Provider base URL must be an HTTP(S) API root without a query or fragment.",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::invalid_input(
            "Provider base URL cannot contain credentials.",
        ));
    }
    if parsed.scheme() == "http" && !allow_insecure_http {
        return Err(CoreError::invalid_input(
            "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly if this is an intentional local/LAN endpoint.",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKindView {
    Unconfigured,
    OpenAiCompatible,
    Gemini,
    Claude,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummaryView {
    pub kind: ProviderKindView,
    pub base_url: Option<String>,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderProfileView {
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub favorite: Option<bool>,
    pub id: String,
    pub display_name: String,
    pub kind: ProviderKindView,
    pub base_url: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub is_active: bool,
    pub position: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub reasoning_effort: Option<String>,
    pub use_responses_api: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderProfileInput {
    pub display_name: String,
    pub kind: ProviderKindView,
    pub base_url: String,
    pub model: String,
    pub allow_insecure_http: bool,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub reasoning_effort: Option<String>,
    pub use_responses_api: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderTestResult {
    pub ok: bool,
    pub latency_ms: i64,
    pub code: String,
}

impl From<ProviderSummary> for ProviderSummaryView {
    fn from(value: ProviderSummary) -> Self {
        Self {
            kind: match value.kind {
                ProviderKind::Unconfigured => ProviderKindView::Unconfigured,
                ProviderKind::OpenAiCompatible => ProviderKindView::OpenAiCompatible,
                ProviderKind::Gemini | ProviderKind::GeminiGenerateContent => {
                    ProviderKindView::Gemini
                }
                ProviderKind::Claude => ProviderKindView::Claude,
            },
            base_url: value.base_url,
            model: value.model,
        }
    }
}

impl KeveraCore {
    #[cfg(test)]
    pub fn provider_summary(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.provider_summary().map(Into::into)
    }

    pub fn clear_active_provider(&self) -> Result<ProviderSummaryView, CoreError> {
        self.inner.clear_active_provider().map(Into::into)
    }

    pub fn list_provider_profiles(&self) -> Result<Vec<ProviderProfileView>, CoreError> {
        let rows = self.inner.storage.list_provider_profiles()?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        rows.into_iter()
            .map(|row| {
                let is_active = active_id.as_deref() == Some(&row.id);
                let kind = match row.kind.as_str() {
                    "openai_compatible" => ProviderKindView::OpenAiCompatible,
                    "gemini" => ProviderKindView::Gemini,
                    "claude" => ProviderKindView::Claude,
                    _ => ProviderKindView::Unconfigured,
                };
                let conn = self.inner.storage.lock()?;
                let metadata = crate::api::providers::model(&conn, &row.id)?;
                let supplier = crate::api::providers::supplier(&conn, &metadata.provider_id)?;
                Ok(ProviderProfileView {
                    provider_id: Some(metadata.provider_id),
                    provider_name: Some(supplier.config.display_name),
                    favorite: Some(metadata.config.favorite),
                    id: row.id,
                    display_name: row.display_name,
                    kind,
                    base_url: row.base_url,
                    model: row.model,
                    allow_insecure_http: row.allow_insecure_http,
                    context_window_tokens: row.context_window_tokens,
                    response_reserve_tokens: row.response_reserve_tokens,
                    is_active,
                    position: row.position,
                    created_at_ms: row.created_at_ms,
                    updated_at_ms: row.updated_at_ms,
                    reasoning_effort: row.reasoning_effort,
                    use_responses_api: row.use_responses_api,
                })
            })
            .collect()
    }

    pub fn create_provider_profile(
        &self,
        input: ProviderProfileInput,
    ) -> Result<ProviderProfileView, CoreError> {
        let kind_str = match input.kind {
            ProviderKindView::OpenAiCompatible => "openai_compatible",
            ProviderKindView::Gemini => "gemini",
            ProviderKindView::Claude => "claude",
            ProviderKindView::Unconfigured => {
                return Err(CoreError::invalid_input(
                    "Select a provider type before saving a profile.",
                ));
            }
        };
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.model.trim().is_empty() {
            return Err(CoreError::invalid_input("Model is required."));
        }
        validate_provider_profile_base_url(input.kind, &input.base_url, input.allow_insecure_http)?;
        if input.use_responses_api && input.kind != ProviderKindView::OpenAiCompatible {
            return Err(CoreError::invalid_input(
                "Responses API is only supported for OpenAI Compatible provider.",
            ));
        }
        let reasoning_effort = match input.reasoning_effort.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                let parsed = crate::provider::ReasoningEffort::parse(s).ok_or_else(|| {
                    CoreError::invalid_input(format!(
                        "Invalid reasoning effort '{s}'. Valid options: off, auto, minimal, low, medium, high, xhigh, max."
                    ))
                })?;
                Some(parsed.wire_name().to_ascii_lowercase())
            }
            _ => None,
        };
        match (input.context_window_tokens, input.response_reserve_tokens) {
            (Some(w), Some(r)) => {
                crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: w,
                    response_reserve_tokens: r,
                }
                .validate()?;
            }
            (None, None) => {}
            _ => {
                return Err(CoreError::invalid_input(
                    "Both context window and response reserve must be set together, or both unset.",
                ));
            }
        }

        let now = crate::storage::now_ms()?;
        let position = self.inner.storage.next_provider_profile_position()?;
        let id = uuid::Uuid::new_v4().to_string();
        let row = crate::storage::provider_profiles::ProviderProfileRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            kind: kind_str.to_owned(),
            base_url: input.base_url.trim().to_owned(),
            model: input.model.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            context_window_tokens: input.context_window_tokens,
            response_reserve_tokens: input.response_reserve_tokens,
            position,
            created_at_ms: now,
            updated_at_ms: now,
            reasoning_effort: reasoning_effort.clone(),
            use_responses_api: if input.kind == ProviderKindView::OpenAiCompatible {
                input.use_responses_api
            } else {
                false
            },
        };
        self.inner.storage.insert_provider_profile(&row)?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        Ok(ProviderProfileView {
            provider_id: Some(id.clone()),
            provider_name: Some(row.display_name.clone()),
            favorite: Some(false),
            id,
            display_name: row.display_name,
            kind: input.kind,
            base_url: row.base_url,
            model: row.model,
            allow_insecure_http: row.allow_insecure_http,
            context_window_tokens: row.context_window_tokens,
            response_reserve_tokens: row.response_reserve_tokens,
            is_active: active_id.as_deref() == Some(&row.id),
            position: row.position,
            created_at_ms: row.created_at_ms,
            updated_at_ms: row.updated_at_ms,
            reasoning_effort: row.reasoning_effort,
            use_responses_api: row.use_responses_api,
        })
    }

    #[cfg(test)]
    pub fn update_provider_profile(
        &self,
        id: String,
        input: ProviderProfileInput,
    ) -> Result<ProviderProfileView, CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        {
            let conn = self.inner.storage.lock()?;
            let target = crate::api::providers::model(&conn, &id)?;
            if let Some(active) =
                crate::storage::provider_profiles::get_active_provider_profile_id(&conn)?
                && crate::api::providers::model(&conn, &active)?.provider_id == target.provider_id
            {
                return Err(CoreError::invalid_input(
                    "Use the model editor to update an active provider.",
                ));
            }
        }
        let kind_str = match input.kind {
            ProviderKindView::OpenAiCompatible => "openai_compatible",
            ProviderKindView::Gemini => "gemini",
            ProviderKindView::Claude => "claude",
            ProviderKindView::Unconfigured => {
                return Err(CoreError::invalid_input(
                    "Select a provider type before saving a profile.",
                ));
            }
        };
        if input.display_name.trim().is_empty() {
            return Err(CoreError::invalid_input("Display name is required."));
        }
        if input.model.trim().is_empty() {
            return Err(CoreError::invalid_input("Model is required."));
        }
        validate_provider_profile_base_url(input.kind, &input.base_url, input.allow_insecure_http)?;
        if input.use_responses_api && input.kind != ProviderKindView::OpenAiCompatible {
            return Err(CoreError::invalid_input(
                "Responses API is only supported for OpenAI Compatible provider.",
            ));
        }
        let reasoning_effort = match input.reasoning_effort.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                let parsed = crate::provider::ReasoningEffort::parse(s).ok_or_else(|| {
                    CoreError::invalid_input(format!(
                        "Invalid reasoning effort '{s}'. Valid options: off, auto, minimal, low, medium, high, xhigh, max."
                    ))
                })?;
                Some(parsed.wire_name().to_ascii_lowercase())
            }
            _ => None,
        };
        match (input.context_window_tokens, input.response_reserve_tokens) {
            (Some(w), Some(r)) => {
                crate::prompt::budget::PromptBudgetSpec {
                    context_window_tokens: w,
                    response_reserve_tokens: r,
                }
                .validate()?;
            }
            (None, None) => {}
            _ => {
                return Err(CoreError::invalid_input(
                    "Both context window and response reserve must be set together, or both unset.",
                ));
            }
        }

        let existing = self
            .inner
            .storage
            .get_provider_profile(&id)?
            .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;

        let now = crate::storage::now_ms()?;
        let row = crate::storage::provider_profiles::ProviderProfileRow {
            id: id.clone(),
            display_name: input.display_name.trim().to_owned(),
            kind: kind_str.to_owned(),
            base_url: input.base_url.trim().to_owned(),
            model: input.model.trim().to_owned(),
            allow_insecure_http: input.allow_insecure_http,
            context_window_tokens: input.context_window_tokens,
            response_reserve_tokens: input.response_reserve_tokens,
            position: existing.position,
            created_at_ms: existing.created_at_ms,
            updated_at_ms: now,
            reasoning_effort,
            use_responses_api: if input.kind == ProviderKindView::OpenAiCompatible {
                input.use_responses_api
            } else {
                false
            },
        };
        self.inner.storage.update_provider_profile(&row)?;
        let active_id = self.inner.storage.get_active_provider_profile_id()?;
        Ok(ProviderProfileView {
            provider_id: Some(id.clone()),
            provider_name: Some(row.display_name.clone()),
            favorite: Some(false),
            id,
            display_name: row.display_name,
            kind: input.kind,
            base_url: row.base_url,
            model: row.model,
            allow_insecure_http: row.allow_insecure_http,
            context_window_tokens: row.context_window_tokens,
            response_reserve_tokens: row.response_reserve_tokens,
            is_active: active_id.as_deref() == Some(&row.id),
            position: row.position,
            created_at_ms: row.created_at_ms,
            updated_at_ms: now,
            reasoning_effort: row.reasoning_effort,
            use_responses_api: row.use_responses_api,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_profile_bound_to_moments_cannot_be_deleted() {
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

        let error = core.delete_models(vec![profile.id.clone()]).unwrap_err();

        assert_eq!(error.kind, crate::error::CoreErrorKind::InvalidInput);
        assert!(
            core.list_provider_profiles()
                .unwrap()
                .iter()
                .any(|candidate| candidate.id == profile.id)
        );
    }

    #[test]
    fn provider_profile_api_validation_and_fields() {
        let temp = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(temp.path().to_str().unwrap().to_owned(), false).unwrap();

        // 1. Invalid reasoning effort is rejected
        let input_invalid_effort = ProviderProfileInput {
            display_name: "Test".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("hyperdrive".to_owned()),
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_invalid_effort)
            .unwrap_err();
        assert!(err.debug_context.contains("Invalid reasoning effort"));

        // 2. Responses API for non-OpenAI provider is rejected
        let input_gemini_responses = ProviderProfileInput {
            display_name: "Gemini".to_owned(),
            kind: ProviderKindView::Gemini,
            base_url: "".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: true,
        };
        let err = core
            .create_provider_profile(input_gemini_responses)
            .unwrap_err();
        assert!(
            err.debug_context
                .contains("Responses API is only supported for OpenAI")
        );

        // 3. Gemini insecure HTTP without allow_insecure_http is rejected
        let input_gemini_insecure = ProviderProfileInput {
            display_name: "Gemini Insecure".to_owned(),
            kind: ProviderKindView::Gemini,
            base_url: "http://192.168.1.10:8080".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_gemini_insecure)
            .unwrap_err();
        assert!(err.debug_context.contains("uses unencrypted HTTP"));

        // Credentials must never be accepted as part of a persisted base URL.
        let input_with_url_credentials = ProviderProfileInput {
            display_name: "Credential URL".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://user:secret@example.com/v1".to_owned(),
            model: "gpt-4o".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: None,
            use_responses_api: false,
        };
        let err = core
            .create_provider_profile(input_with_url_credentials)
            .unwrap_err();
        assert!(err.debug_context.contains("credentials"));

        // 4. Valid OpenAI profile with effort and responses api succeeds
        let input_valid_openai = ProviderProfileInput {
            display_name: "OpenAI Responses".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("HIGH".to_owned()),
            use_responses_api: true,
        };
        let view = core.create_provider_profile(input_valid_openai).unwrap();
        assert_eq!(view.reasoning_effort, Some("high".to_owned()));
        assert!(view.use_responses_api);

        // 5. Update profile updates effort and responses api
        let update_input = ProviderProfileInput {
            display_name: "OpenAI Chat".to_owned(),
            kind: ProviderKindView::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-5.1".to_owned(),
            allow_insecure_http: false,
            context_window_tokens: None,
            response_reserve_tokens: None,
            reasoning_effort: Some("off".to_owned()),
            use_responses_api: false,
        };
        let updated = core
            .update_provider_profile(view.id.clone(), update_input)
            .unwrap();
        assert_eq!(updated.reasoning_effort, Some("off".to_owned()));
        assert!(!updated.use_responses_api);
    }
}
