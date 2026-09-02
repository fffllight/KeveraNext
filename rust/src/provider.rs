use std::{pin::Pin, time::Duration};

use futures_util::{Stream, stream};
use tokio_util::sync::CancellationToken;

use crate::error::CoreError;

pub(crate) struct CanonicalGenerationRequest {
    pub user_text: String,
}

pub(crate) enum ProviderEvent {
    TextDelta(String),
    ReasoningDelta(String),
    Completed,
    Failed(CoreError),
}

pub(crate) trait Provider: Send + Sync {
    fn generate(
        &self,
        request: CanonicalGenerationRequest,
        cancellation: CancellationToken,
    ) -> Pin<Box<dyn Stream<Item = ProviderEvent> + Send>>;
}

#[derive(Default)]
pub(crate) struct MockProvider {}

impl Provider for MockProvider {
    fn generate(
        &self,
        request: CanonicalGenerationRequest,
        cancellation: CancellationToken,
    ) -> Pin<Box<dyn Stream<Item = ProviderEvent> + Send>> {
        let mut events = Vec::new();
        #[cfg(test)]
        if request.user_text == "/eof" {
            return Box::pin(stream::empty());
        }
        if request.user_text.trim_start().starts_with("/fail") {
            events.push(ProviderEvent::Failed(CoreError::provider(
                "mock provider failure requested by test input",
            )));
        } else {
            let response_input = request
                .user_text
                .strip_prefix("/reason")
                .map(str::trim)
                .unwrap_or(request.user_text.as_str());
            if request.user_text.starts_with("/reason") {
                events.push(ProviderEvent::ReasoningDelta(
                    "Mock native reasoning. ".to_owned(),
                ));
            }
            let response = format!("Mock response: {response_input}");
            for delta in response.split_inclusive(' ') {
                events.push(ProviderEvent::TextDelta(delta.to_owned()));
            }
            events.push(ProviderEvent::Completed);
        }

        Box::pin(stream::unfold(
            (events.into_iter(), cancellation),
            |(mut events, cancellation)| async move {
                if cancellation.is_cancelled() {
                    return None;
                }
                let event = events.next()?;
                tokio::time::sleep(Duration::from_millis(18)).await;
                (!cancellation.is_cancelled()).then_some((event, (events, cancellation)))
            },
        ))
    }
}
