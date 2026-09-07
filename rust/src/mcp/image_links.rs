use std::time::Duration;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::MaterializedAttachmentGuard;
use crate::{
    asset::{AssetStore, MAX_IMAGE_BYTES, materialize_image_bytes},
    tool::{ToolError, ToolExecution, ToolResult},
};

// Some image tools return JSON in TextContent instead of structuredContent.
// Only explicit image fields are references; arbitrary prose URLs are not.
fn collect_urls(value: &Value, urls: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            let is_image = fields
                .get("mime_type")
                .and_then(Value::as_str)
                .is_none_or(|mime| mime.starts_with("image/"));
            for (key, value) in fields {
                match key.as_str() {
                    "asset_url" | "image_url" if is_image => {
                        if let Some(url) =
                            value.as_str().map(str::trim).filter(|url| !url.is_empty())
                            && !urls.iter().any(|existing| existing == url)
                        {
                            urls.push(url.to_owned());
                        }
                    }
                    "text" => {
                        if let Some(text) = value.as_str()
                            && let Ok(json) = serde_json::from_str::<Value>(text)
                        {
                            collect_urls(&json, urls);
                        }
                    }
                    _ => collect_urls(value, urls),
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                collect_urls(value, urls);
            }
        }
        _ => {}
    }
}

fn download_error(error: reqwest::Error) -> ToolError {
    ToolError::execution(
        "Could not download MCP image.",
        error.without_url().to_string(),
    )
}

pub(super) async fn materialize(
    execution: ToolExecution,
    store: &AssetStore,
    allow_insecure_http: bool,
    cancellation: CancellationToken,
) -> Result<ToolExecution, ToolError> {
    let ToolExecution::Result(ToolResult::Success {
        output,
        attachments,
    }) = execution
    else {
        return Ok(execution);
    };
    let mut materialized = MaterializedAttachmentGuard::new(store);
    for attachment in attachments {
        materialized.push(attachment);
    }
    let mut urls = Vec::new();
    collect_urls(&output, &mut urls);
    let download = async {
        if urls.is_empty() {
            return Ok(());
        }
        let tls = rustls::ClientConfig::builder()
            .with_root_certificates(rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            })
            .with_no_client_auth();
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .https_only(!allow_insecure_http)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(download_error)?;
        for raw_url in urls {
            let url = reqwest::Url::parse(&raw_url).map_err(|_| {
                ToolError::invalid_arguments(
                    "Invalid MCP image URL.",
                    "Image URL must be absolute HTTP or HTTPS.",
                )
            })?;
            if !matches!(url.scheme(), "http" | "https")
                || (url.scheme() == "http" && !allow_insecure_http)
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err(ToolError::invalid_arguments(
                    "MCP image URL is not allowed.",
                    "Image download requires HTTP opt-in and must not contain URL credentials.",
                ));
            }
            let mut response = client.get(url).send().await.map_err(download_error)?;
            if !response.status().is_success() {
                return Err(ToolError::execution(
                    "Could not download MCP image.",
                    format!("Image endpoint returned HTTP {}.", response.status()),
                ));
            }
            if response
                .content_length()
                .is_some_and(|length| length > MAX_IMAGE_BYTES)
            {
                return Err(ToolError::execution(
                    "MCP image exceeds the size limit.",
                    "Image Content-Length exceeds MAX_IMAGE_BYTES.",
                ));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(download_error)? {
                if bytes.len() as u64 + chunk.len() as u64 > MAX_IMAGE_BYTES {
                    return Err(ToolError::execution(
                        "MCP image exceeds the size limit.",
                        "Image response body exceeds MAX_IMAGE_BYTES.",
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            materialized.push(materialize_image_bytes(store, &bytes).map_err(|error| {
                ToolError::execution("Could not materialize MCP image.", error.debug_context)
            })?);
        }
        Ok::<(), ToolError>(())
    };
    tokio::select! {
        biased;
        () = cancellation.cancelled() => return Ok(ToolExecution::Cancelled),
        result = download => result?,
    }
    Ok(ToolExecution::Result(ToolResult::Success {
        output,
        attachments: materialized.release(),
    }))
}
