use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::settings::ProviderPreset;
use crate::{
    error::CoreError,
    generation::CoreInner,
    logging::logged_provider,
    provider::{
        CanonicalGenerationRequest, CanonicalMessage, CanonicalMessagePart, CanonicalMessageRole,
        GeminiInteractionsConfig, GeminiInteractionsProvider, OpenAiCompatibleConfig,
        OpenAiCompatibleProvider, Provider, ProviderEvent,
    },
};

pub(crate) async fn complete_once(
    provider: Arc<dyn Provider>,
    system: String,
    user: String,
    token: Option<CancellationToken>,
) -> Result<String, CoreError> {
    if let Some(t) = &token
        && t.is_cancelled()
    {
        return Err(CoreError::cancelled());
    }

    let messages = vec![
        CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::System,
            parts: vec![CanonicalMessagePart::Text(system)],
        },
        CanonicalMessage {
            name: None,
            source_message_id: None,
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Text(user)],
        },
    ];

    let request = CanonicalGenerationRequest {
        sampling: None,
        messages,
        continuations: Vec::new(),
        tool_definitions: Vec::new(),
        response_message_id: Uuid::new_v4().to_string(),
        asset_resolver: None,
        cancellation: token.clone(),
    };

    let mut stream = if let Some(t) = &token {
        tokio::select! {
            biased;
            _ = t.cancelled() => return Err(CoreError::cancelled()),
            result = provider.generate(request) => result?,
        }
    } else {
        provider.generate(request).await?
    };
    let mut buffer = String::new();
    let mut completed = false;

    loop {
        let event = if let Some(t) = &token {
            tokio::select! {
                _ = t.cancelled() => {
                    return Err(CoreError::cancelled());
                }
                item = stream.next() => item,
            }
        } else {
            stream.next().await
        };

        let Some(event) = event else {
            break;
        };

        match event {
            ProviderEvent::TextDelta(delta) => {
                buffer.push_str(&delta);
            }
            ProviderEvent::ReasoningDelta(_) | ProviderEvent::UsageUpdated(_) => {}
            ProviderEvent::ToolCallsRequested { .. } => {
                return Err(CoreError::protocol(
                    "Moments lane does not permit tool calls",
                ));
            }
            ProviderEvent::Completed { .. } => {
                completed = true;
                break;
            }
            ProviderEvent::Failed(err) => {
                return Err(err);
            }
        }
    }

    if completed {
        Ok(buffer)
    } else {
        Err(CoreError::protocol(
            "Provider stream terminated without a completion event",
        ))
    }
}

pub(crate) fn resolve_provider(
    core: &Arc<CoreInner>,
    preset: Option<&ProviderPreset>,
) -> Result<(Arc<dyn Provider>, String), CoreError> {
    if let Some(preset) = preset {
        if let Some(profile_id) = &preset.profile_id {
            // Keep the checked credential target stable until the provider is built.
            let _activity = core.reserve_background_operation()?.ok_or_else(|| {
                CoreError::runtime_busy("Provider configuration is being updated.")
            })?;
            let profile = core
                .storage
                .get_provider_profile(profile_id)?
                .ok_or_else(|| CoreError::not_found("Provider profile not found."))?;
            let credentials = core
                .moments_model_credentials
                .lock()
                .map_err(|_| CoreError::internal("Moments credential lock poisoned."))?
                .as_ref()
                .filter(|record| {
                    record.model_id == profile.id
                        && record.kind == profile.kind
                        && record.base_url == profile.base_url
                })
                .cloned()
                .ok_or_else(|| {
                    CoreError::invalid_input("Moments credentials need to be refreshed.")
                })?;
            let (provider, summary) =
                core.build_saved_model(&profile.id, &credentials.api_key, &credentials.headers)?;
            return Ok((provider, summary.model));
        }

        let api_key = if !preset.api_key.is_empty() {
            preset.api_key.clone()
        } else {
            core.moments_preset_api_key().unwrap_or_default()
        };

        let model = preset.model.trim().to_owned();
        match preset.kind.as_str() {
            "openai_compatible" => {
                let config = OpenAiCompatibleConfig {
                    base_url: preset
                        .base_url
                        .clone()
                        .unwrap_or_else(|| "https://api.openai.com/v1".to_owned()),
                    api_key,
                    model: model.clone(),
                    allow_insecure_http: preset.allow_insecure_http,
                    reasoning_effort: None,
                    single_system_message: false,
                };
                let provider = OpenAiCompatibleProvider::new(config, core.http.clone())?;
                Ok((
                    logged_provider(
                        Arc::new(provider),
                        Arc::clone(&core.logs),
                        "openai_compatible",
                        model.clone(),
                        preset
                            .base_url
                            .as_deref()
                            .map(str::trim)
                            .filter(|url| !url.is_empty())
                            .map(|url| url.trim_end_matches('/').to_owned())
                            .or_else(|| Some("https://api.openai.com/v1".to_owned())),
                    ),
                    model,
                ))
            }
            "gemini" => {
                let config = GeminiInteractionsConfig {
                    api_key,
                    model: model.clone(),
                    reasoning_effort: None,
                    allow_insecure_http: preset.allow_insecure_http,
                };
                let provider = match &preset.base_url {
                    Some(url) if !url.trim().is_empty() => {
                        GeminiInteractionsProvider::new_with_base_url(
                            config,
                            url,
                            core.http.clone(),
                        )?
                    }
                    _ => GeminiInteractionsProvider::new(config, core.http.clone())?,
                };
                Ok((
                    logged_provider(
                        Arc::new(provider),
                        Arc::clone(&core.logs),
                        "gemini_interactions",
                        model.clone(),
                        preset
                            .base_url
                            .as_deref()
                            .map(str::trim)
                            .filter(|url| !url.is_empty())
                            .map(|url| url.trim_end_matches('/').to_owned())
                            .or_else(|| Some(crate::provider::GEMINI_BASE_URL.to_owned())),
                    ),
                    model,
                ))
            }
            other => Err(CoreError::invalid_input(format!(
                "Unknown provider preset kind: {other}"
            ))),
        }
    } else {
        let (provider, summary) = core.snapshot_active_provider()?;
        Ok((provider, summary.model))
    }
}

pub struct ConcurrencyGate {
    running: AtomicUsize,
}

pub struct ConcurrencyPermit {
    gate: Arc<ConcurrencyGate>,
}

impl Default for ConcurrencyGate {
    fn default() -> Self {
        Self::new()
    }
}

impl ConcurrencyGate {
    pub const fn new() -> Self {
        Self {
            running: AtomicUsize::new(0),
        }
    }

    #[cfg(test)]
    pub fn running_count(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    pub fn try_acquire(self: &Arc<Self>, limit: usize) -> Option<ConcurrencyPermit> {
        let mut current = self.running.load(Ordering::SeqCst);
        loop {
            if current >= limit {
                return None;
            }
            match self.running.compare_exchange_weak(
                current,
                current + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => {
                    return Some(ConcurrencyPermit {
                        gate: Arc::clone(self),
                    });
                }
                Err(actual) => current = actual,
            }
        }
    }
}

impl Drop for ConcurrencyPermit {
    fn drop(&mut self) {
        self.gate.running.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod regression_cancellation {
    use super::*;
    struct WaitingProvider(Arc<tokio::sync::Notify>);
    impl Provider for WaitingProvider {
        fn generate(&self, _: CanonicalGenerationRequest) -> crate::provider::ProviderFuture {
            let started = Arc::clone(&self.0);
            Box::pin(async move {
                started.notify_one();
                std::future::pending().await
            })
        }
    }
    #[tokio::test]
    async fn regression_cancel_during_provider_request() {
        let token = CancellationToken::new();
        let started = Arc::new(tokio::sync::Notify::new());
        let provider = Arc::new(WaitingProvider(Arc::clone(&started)));
        let worker_token = token.clone();
        let task = tokio::spawn(async move {
            complete_once(provider, "sys".into(), "user".into(), Some(worker_token)).await
        });
        started.notified().await;
        token.cancel();
        let outcome = tokio::time::timeout(std::time::Duration::from_millis(150), task).await;
        assert_eq!(
            outcome
                .expect("cancel did not interrupt Provider::generate")
                .unwrap()
                .unwrap_err()
                .kind,
            crate::error::CoreErrorKind::Cancelled
        );
    }
}
