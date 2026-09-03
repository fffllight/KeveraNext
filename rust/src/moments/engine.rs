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
            source_message_id: None,
            role: CanonicalMessageRole::System,
            parts: vec![CanonicalMessagePart::Text(system)],
        },
        CanonicalMessage {
            source_message_id: None,
            role: CanonicalMessageRole::User,
            parts: vec![CanonicalMessagePart::Text(user)],
        },
    ];

    let request = CanonicalGenerationRequest {
        messages,
        continuations: Vec::new(),
        tool_definitions: Vec::new(),
        response_message_id: Uuid::new_v4().to_string(),
        asset_resolver: None,
        cancellation: token.clone(),
    };

    let mut stream = provider.generate(request).await?;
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

    if completed || !buffer.trim().is_empty() {
        Ok(buffer)
    } else {
        Err(CoreError::protocol(
            "Provider stream terminated without completing or returning text",
        ))
    }
}

pub(crate) fn resolve_provider(
    core: &Arc<CoreInner>,
    preset: Option<&ProviderPreset>,
) -> Result<(Arc<dyn Provider>, String), CoreError> {
    if let Some(preset) = preset {
        let (kind, base_url, model, allow_insecure_http) =
            if let Some(profile_id) = &preset.profile_id {
                if let Ok(Some(profile)) = core.storage.get_provider_profile(profile_id) {
                    (
                        profile.kind,
                        if profile.base_url.trim().is_empty() {
                            None
                        } else {
                            Some(profile.base_url)
                        },
                        profile.model.trim().to_owned(),
                        profile.allow_insecure_http,
                    )
                } else {
                    (
                        preset.kind.clone(),
                        preset.base_url.clone(),
                        preset.model.trim().to_owned(),
                        preset.allow_insecure_http,
                    )
                }
            } else {
                (
                    preset.kind.clone(),
                    preset.base_url.clone(),
                    preset.model.trim().to_owned(),
                    preset.allow_insecure_http,
                )
            };

        let api_key = if !preset.api_key.is_empty() {
            preset.api_key.clone()
        } else {
            core.moments_preset_api_key().unwrap_or_default()
        };
        match kind.as_str() {
            "openai_compatible" => {
                let config = OpenAiCompatibleConfig {
                    base_url: base_url.unwrap_or_else(|| "https://api.openai.com/v1".to_owned()),
                    api_key,
                    model: model.clone(),
                    allow_insecure_http,
                    reasoning_effort: None,
                };
                let provider = OpenAiCompatibleProvider::new(config)?;
                Ok((Arc::new(provider), model))
            }
            "gemini" => {
                let config = GeminiInteractionsConfig {
                    api_key,
                    model: model.clone(),
                    reasoning_effort: None,
                    allow_insecure_http,
                };
                let provider = match &base_url {
                    Some(url) if !url.trim().is_empty() => {
                        GeminiInteractionsProvider::new_with_base_url(config, url)?
                    }
                    _ => GeminiInteractionsProvider::new(config)?,
                };
                Ok((Arc::new(provider), model))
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
