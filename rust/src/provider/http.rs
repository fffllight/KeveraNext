use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header};
use rustls::{ClientConfig, RootCertStore};
use serde::Deserialize;

use crate::error::{CoreError, CoreErrorKind};

const MAX_ERROR_BODY_BYTES: usize = 8 * 1024;

pub(super) fn build_http_client() -> Result<Client, CoreError> {
    let root_store = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| CoreError::internal(format!("could not build HTTP client: {error}")))
}

pub(super) async fn decode_http_error(response: reqwest::Response) -> CoreError {
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_owned();
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while body.len() < MAX_ERROR_BODY_BYTES {
        match stream.next().await {
            Some(Ok(bytes)) => {
                let remaining = MAX_ERROR_BODY_BYTES - body.len();
                body.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
            }
            Some(Err(error)) => {
                return CoreError::network(format!(
                    "HTTP {status} error body failed while reading: {error}"
                ));
            }
            None => break,
        }
    }
    let safe_body = String::from_utf8_lossy(&body).replace(['\r', '\n'], " ");
    let message = serde_json::from_slice::<ErrorEnvelope>(&body)
        .ok()
        .and_then(|value| value.error.message)
        .filter(|value| !value.trim().is_empty());
    let debug = format!("HTTP {status}; content-type={content_type}; body={safe_body}");
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CoreError::authentication(
            message.unwrap_or_else(|| "The provider rejected the API credentials.".to_owned()),
            debug,
        ),
        StatusCode::TOO_MANY_REQUESTS => CoreError::rate_limit(
            message.unwrap_or_else(|| "The provider rate limit was reached.".to_owned()),
            debug,
        ),
        _ => CoreError {
            kind: CoreErrorKind::Provider,
            user_message: message
                .unwrap_or_else(|| format!("The model provider returned HTTP {status}.")),
            debug_context: debug,
        },
    }
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorObject,
}

#[derive(Deserialize)]
struct ErrorObject {
    message: Option<String>,
}
