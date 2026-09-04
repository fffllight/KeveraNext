use crate::error::CoreError;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;

/// Request overrides are applied only inside protocol adapters.
#[derive(Clone, Default)]
pub(crate) struct RequestOptions {
    pub body: serde_json::Map<String, Value>,
    pub headers: HeaderMap,
    pub vision: Option<bool>,
    pub tools: Option<bool>,
}

impl std::fmt::Debug for RequestOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestOptions").finish_non_exhaustive()
    }
}

pub(crate) fn parse_body(raw: &str) -> Result<serde_json::Map<String, Value>, CoreError> {
    let value: Value = serde_json::from_str(if raw.trim().is_empty() { "{}" } else { raw })
        .map_err(|_| CoreError::invalid_input("Request body must be a JSON object."))?;
    let object = value
        .as_object()
        .ok_or_else(|| CoreError::invalid_input("Request body must be a JSON object."))?;
    for key in object.keys() {
        if matches!(
            key.as_str(),
            "model"
                | "instructions"
                | "messages"
                | "input"
                | "contents"
                | "system"
                | "system_instruction"
                | "systemInstruction"
                | "stream"
                | "store"
                | "tools"
                | "tool_choice"
                | "toolConfig"
                | "previous_response_id"
                | "previous_interaction_id"
                | "conversation"
                | "candidateCount"
                | "n"
        ) {
            return Err(CoreError::invalid_input(format!(
                "Request field '{key}' is managed by Kevera."
            )));
        }
    }
    if object
        .get("generationConfig")
        .and_then(|v| v.get("candidateCount"))
        .is_some()
    {
        return Err(CoreError::invalid_input(
            "candidateCount is managed by Kevera.",
        ));
    }
    Ok(object.clone())
}

pub(crate) fn merge(target: &mut Value, overlay: Value) {
    match (target, overlay) {
        (Value::Object(target), Value::Object(overlay)) => {
            for (key, value) in overlay {
                merge(target.entry(key).or_insert(Value::Null), value);
            }
        }
        (target, value) => *target = value,
    }
}

impl RequestOptions {
    pub fn apply<T: serde::Serialize>(&self, body: T) -> Result<Value, CoreError> {
        let mut value = serde_json::to_value(body)
            .map_err(|_| CoreError::internal("Could not serialize provider request."))?;
        merge(&mut value, Value::Object(self.body.clone()));
        Ok(value)
    }

    pub fn with_headers(mut self, headers: &[(String, String)]) -> Result<Self, CoreError> {
        for (name, value) in headers {
            let name = HeaderName::from_bytes(name.trim().as_bytes())
                .map_err(|_| CoreError::invalid_input("Invalid request header name."))?;
            if matches!(
                name.as_str(),
                "authorization"
                    | "x-api-key"
                    | "x-goog-api-key"
                    | "host"
                    | "content-length"
                    | "transfer-encoding"
                    | "content-type"
                    | "accept"
                    | "cookie"
                    | "proxy-authorization"
            ) {
                return Err(CoreError::invalid_input(
                    "Authentication and transport headers are managed by Kevera.",
                ));
            }
            let mut value = HeaderValue::from_str(value)
                .map_err(|_| CoreError::invalid_input("Invalid request header value."))?;
            value.set_sensitive(true);
            self.headers.insert(name, value);
        }
        Ok(self)
    }

    pub fn validate_request(
        &self,
        request: &super::CanonicalGenerationRequest,
    ) -> Result<(), CoreError> {
        if self.vision == Some(false)
            && request.messages.iter().any(|m| {
                m.parts
                    .iter()
                    .any(|p| matches!(p, super::CanonicalMessagePart::Image { .. }))
            })
        {
            return Err(CoreError::invalid_input(
                "This model has image input disabled.",
            ));
        }
        if self.tools == Some(false) && !request.tool_definitions.is_empty() {
            return Err(CoreError::invalid_input(
                "This model has tool calling disabled. Disable tools or select another model.",
            ));
        }
        Ok(())
    }
}

pub(super) fn redact_error(headers: &HeaderMap, mut error: CoreError) -> CoreError {
    for value in headers.values() {
        let value = String::from_utf8_lossy(value.as_bytes());
        if value.is_empty() {
            continue;
        }
        for target in [&mut error.user_message, &mut error.debug_context] {
            *target = target.replace(value.as_ref(), "[redacted]");
            if let Ok(encoded) = serde_json::to_string(value.as_ref()) {
                *target = target.replace(&encoded[1..encoded.len() - 1], "[redacted]");
            }
        }
    }
    error
}

pub(super) fn redact_event(
    headers: &HeaderMap,
    event: super::ProviderEvent,
) -> super::ProviderEvent {
    match event {
        super::ProviderEvent::Failed(error) => {
            super::ProviderEvent::Failed(redact_error(headers, error))
        }
        event => event,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn recursive_model_overrides_replace_arrays_and_preserve_defaults() {
        let mut body = json!({"generationConfig":{"temperature":0.7,"stopSequences":["a"]}});
        merge(
            &mut body,
            json!({"generationConfig":{"stopSequences":["b"]}}),
        );
        assert_eq!(
            body,
            json!({"generationConfig":{"temperature":0.7,"stopSequences":["b"]}})
        );
        assert!(parse_body(r#"{"messages":[]}"#).is_err());
        assert!(parse_body(r#"{"generationConfig":{"candidateCount":2}}"#).is_err());
    }
    #[test]
    fn headers_are_case_insensitive_and_credentials_are_protected() {
        let options = RequestOptions::default()
            .with_headers(&[
                ("X-Test".into(), "one".into()),
                ("x-test".into(), "two".into()),
            ])
            .unwrap();
        assert_eq!(options.headers["x-test"], "two");
        assert!(
            RequestOptions::default()
                .with_headers(&[("Authorization".into(), "secret".into())])
                .is_err()
        );
        assert!(!format!("{options:?}").contains("two"));
    }
    #[test]
    fn reflected_header_values_are_removed_from_provider_errors() {
        let options = RequestOptions::default()
            .with_headers(&[("x-custom".into(), "private-value".into())])
            .unwrap();
        let error = redact_error(
            &options.headers,
            CoreError::protocol("Rejected private-value"),
        );
        assert!(!format!("{error:?}").contains("private-value"));
    }
}
