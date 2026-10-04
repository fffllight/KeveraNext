use super::{
    GeminiInteractionsConfig, GeminiInteractionsProvider, OpenAiCompatibleConfig,
    OpenAiCompatibleProvider, OpenAiResponsesProvider, Provider, ReasoningEffort,
    request_options::RequestOptions,
};
use crate::{
    api::providers::{DiscoveredModel, ModelInput, RequestHeader, SupplierInput},
    error::CoreError,
};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use std::{collections::HashSet, sync::Arc};

pub(crate) fn base_url(input: &SupplierInput) -> Result<Url, CoreError> {
    let raw = if input.base_url.trim().is_empty() {
        match input.kind.as_str() {
            "gemini" => "https://generativelanguage.googleapis.com",
            "claude" => "https://api.anthropic.com/v1",
            _ => "https://api.openai.com/v1",
        }
    } else {
        input.base_url.trim().trim_end_matches('/')
    };
    let url = Url::parse(raw).map_err(|_| CoreError::invalid_input("Invalid provider URL."))?;
    if url.scheme() == "http" && !input.allow_insecure_http {
        return Err(CoreError::invalid_input(
            "This endpoint uses unencrypted HTTP. Enable insecure HTTP explicitly.",
        ));
    }
    if !matches!(url.scheme(), "https" | "http")
        || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || (url.scheme() == "http" && !input.allow_insecure_http)
    {
        return Err(CoreError::invalid_input(
            "Use an HTTPS API root without embedded credentials, query or fragment; HTTP requires explicit opt-in.",
        ));
    }
    Ok(url)
}

pub(crate) fn build(
    p: &SupplierInput,
    m: &ModelInput,
    key: &str,
    options: RequestOptions,
    client: Client,
) -> Result<Arc<dyn Provider>, CoreError> {
    let base = base_url(p)?.as_str().trim_end_matches('/').to_owned();
    let effort = m
        .reasoning_effort
        .as_deref()
        .and_then(ReasoningEffort::parse);
    match m.protocol.as_str() {
        "openai_compatible" | "openai_responses" => {
            let config = OpenAiCompatibleConfig {
                base_url: base,
                api_key: key.into(),
                model: m.model.clone(),
                allow_insecure_http: p.allow_insecure_http,
                reasoning_effort: effort,
                // The compatibility toggle targets Chat Completions templates; the
                // Responses adapter already lifts system text into `instructions`.
                single_system_message: m.single_system_message && m.protocol == "openai_compatible",
            };
            if m.protocol == "openai_responses" {
                Ok(Arc::new(
                    OpenAiResponsesProvider::new(config, client)?.with_options(options),
                ))
            } else {
                Ok(Arc::new(
                    OpenAiCompatibleProvider::new(config, client)?.with_options(options),
                ))
            }
        }
        "gemini_interactions" => Ok(Arc::new(
            GeminiInteractionsProvider::new_with_base_url(
                GeminiInteractionsConfig {
                    api_key: key.into(),
                    model: m.model.clone(),
                    reasoning_effort: effort,
                    allow_insecure_http: p.allow_insecure_http,
                },
                &base,
                client,
            )?
            .with_options(options),
        )),
        "claude_messages" | "gemini_generate_content" => Ok(Arc::new(
            super::native::NativeProvider::new(p, m, key, options, client)?,
        )),
        _ => Err(CoreError::invalid_input("Unknown model protocol.")),
    }
}

pub(crate) async fn discover(
    input: SupplierInput,
    key: String,
    headers: Vec<RequestHeader>,
    client: Client,
) -> Result<Vec<DiscoveredModel>, CoreError> {
    let base = base_url(&input)?;
    let root = base.as_str().trim_end_matches('/');
    let path = if input.kind == "gemini" {
        format!("{root}/v1beta/models")
    } else {
        format!("{root}/models")
    };
    let options = RequestOptions::default().with_headers(
        &headers
            .into_iter()
            .map(|h| (h.name, h.value))
            .collect::<Vec<_>>(),
    )?;
    let mut next: Option<String> = None;
    let mut pages = HashSet::new();
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    let mut total_bytes = 0usize;
    loop {
        let mut url =
            Url::parse(&path).map_err(|_| CoreError::invalid_input("Invalid model list URL."))?;
        if let Some(token) = &next {
            url.query_pairs_mut().append_pair(
                if input.kind == "gemini" {
                    "pageToken"
                } else {
                    "after_id"
                },
                token,
            );
        }
        let mut request = client
            .get(url)
            .headers(options.headers.clone())
            .timeout(std::time::Duration::from_secs(30));
        request = match input.kind.as_str() {
            "gemini" => request.header("x-goog-api-key", &key),
            "claude" => {
                let request = request.header("x-api-key", &key);
                if options.headers.contains_key("anthropic-version") {
                    request
                } else {
                    request.header("anthropic-version", "2023-06-01")
                }
            }
            _ => request.bearer_auth(&key),
        };
        let response = request
            .send()
            .await
            .map_err(|_| CoreError::network("Could not fetch model list."))?;
        if !response.status().is_success() {
            return Err(super::request_options::redact_error(
                &options.headers,
                super::http::decode_http_error(response).await,
            ));
        }
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| CoreError::network("Model list was interrupted."))?;
            total_bytes = total_bytes.saturating_add(chunk.len());
            if total_bytes > 8 * 1024 * 1024 {
                return Err(CoreError::protocol("Model list exceeded size limit."));
            }
            bytes.extend_from_slice(&chunk);
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| CoreError::protocol("Invalid model list JSON."))?;
        let entries = value
            .get(if input.kind == "gemini" {
                "models"
            } else {
                "data"
            })
            .and_then(|v| v.as_array())
            .ok_or_else(|| CoreError::protocol("Model list is missing its models array."))?;
        for entry in entries {
            let id = entry
                .get(if input.kind == "gemini" { "name" } else { "id" })
                .and_then(|v| v.as_str())
                .ok_or_else(|| CoreError::protocol("Model list entry has no ID."))?;
            let id = if input.kind == "gemini" {
                id.strip_prefix("models/").unwrap_or(id)
            } else {
                id
            };
            if !id.is_empty() && seen.insert(id.to_owned()) {
                result.push(DiscoveredModel {
                    id: id.into(),
                    display_name: entry
                        .get("display_name")
                        .or_else(|| entry.get("displayName"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(id)
                        .into(),
                });
            }
        }
        next = if input.kind == "gemini" {
            value
                .get("nextPageToken")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        } else if value.get("has_more").and_then(|v| v.as_bool()) == Some(true) {
            Some(
                value
                    .get("last_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| CoreError::protocol("Missing model pagination cursor."))?
                    .into(),
            )
        } else {
            None
        };
        let Some(token) = &next else { break };
        if token.is_empty() {
            break;
        }
        if !pages.insert(token.clone()) || pages.len() > 100 {
            return Err(CoreError::protocol(
                "Model list pagination did not terminate.",
            ));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    #[tokio::test]
    async fn model_discovery_paginates_and_deduplicates_without_mutation() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for page in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = vec![0; 8192];
                let count = socket.read(&mut bytes).await.unwrap();
                let request = String::from_utf8_lossy(&bytes[..count]);
                assert!(request.contains("x-api-key: key"));
                if page == 1 {
                    assert!(request.contains("after_id=first"));
                }
                let body = if page == 0 {
                    r#"{"data":[{"id":"first"}],"has_more":true,"last_id":"first"}"#
                } else {
                    r#"{"data":[{"id":"first"},{"id":"second","display_name":"Second"}],"has_more":false}"#
                };
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
        });
        let result = discover(
            SupplierInput {
                display_name: "Local".into(),
                kind: "claude".into(),
                base_url: format!("http://{address}/v1"),
                allow_insecure_http: true,
                custom_body: "{}".into(),
            },
            "key".into(),
            vec![],
            crate::provider::build_http_client().unwrap(),
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[1].display_name, "Second");
    }

    #[tokio::test]
    async fn providers_sharing_a_client_reuse_its_connection() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            for _ in 0..2 {
                let mut bytes = vec![0; 8192];
                let count = socket.read(&mut bytes).await.unwrap();
                assert!(count > 0, "the second request must reuse this connection");
                let body = r#"{"data":[{"id":"only"}],"has_more":false}"#;
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
            tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept())
                .await
                .is_err()
        });
        let client = crate::provider::build_http_client().unwrap();
        for _ in 0..2 {
            discover(
                SupplierInput {
                    display_name: "Local".into(),
                    kind: "claude".into(),
                    base_url: format!("http://{address}/v1"),
                    allow_insecure_http: true,
                    custom_body: "{}".into(),
                },
                "key".into(),
                vec![],
                client.clone(),
            )
            .await
            .unwrap();
        }
        assert!(server.await.unwrap(), "no second connection may be opened");
    }
}
