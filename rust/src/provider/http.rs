use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header};
use rustls::{ClientConfig, RootCertStore};
use serde::Deserialize;

use crate::error::CoreError;

// No whole-generation deadline: thinking may be silent for minutes, while any
// received bytes (including SSE comments/heartbeats) reset the read deadline.
#[derive(Clone, Copy)]
struct HttpWaitPolicy {
    connect: Duration,
    read: Duration,
    error_body: Duration,
}

const WAIT_POLICY: HttpWaitPolicy = HttpWaitPolicy {
    connect: Duration::from_secs(15),
    read: Duration::from_secs(10 * 60),
    error_body: Duration::from_secs(30),
};

const MAX_ERROR_BODY_BYTES: usize = 8 * 1024;

pub(super) fn build_http_client() -> Result<Client, CoreError> {
    build_http_client_with_policy(WAIT_POLICY)
}

fn build_http_client_with_policy(policy: HttpWaitPolicy) -> Result<Client, CoreError> {
    let root_store = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .tls_backend_preconfigured(tls)
        .retry(reqwest::retry::never())
        .connect_timeout(policy.connect)
        .read_timeout(policy.read)
        .build()
        .map_err(|error| CoreError::internal(format!("could not build HTTP client: {error}")))
}

pub(super) async fn decode_http_error(response: reqwest::Response) -> CoreError {
    decode_http_error_with_policy(response, WAIT_POLICY).await
}

async fn decode_http_error_with_policy(
    response: reqwest::Response,
    policy: HttpWaitPolicy,
) -> CoreError {
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_owned();
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    let deadline = tokio::time::Instant::now() + policy.error_body;
    while body.len() < MAX_ERROR_BODY_BYTES {
        match tokio::time::timeout_at(deadline, stream.next()).await {
            Err(_) => {
                return CoreError::network(format!("HTTP {status} error body read timed out"));
            }
            Ok(Some(Ok(bytes))) => {
                let remaining = MAX_ERROR_BODY_BYTES - body.len();
                body.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
            }
            Ok(Some(Err(error))) => {
                return CoreError::network(format!(
                    "HTTP {status} error body failed while reading: {error}"
                ));
            }
            Ok(None) => break,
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
        _ => CoreError::provider(format!(
            "{debug}; provider_message={}",
            message.unwrap_or_else(|| format!("HTTP {status}"))
        )),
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const TEST_POLICY: HttpWaitPolicy = HttpWaitPolicy {
        connect: Duration::from_secs(1),
        read: Duration::from_millis(200),
        error_body: Duration::from_millis(80),
    };

    async fn server(
        chunks: Vec<(Duration, &'static str)>,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            for (delay, chunk) in chunks {
                tokio::time::sleep(delay).await;
                if socket.write_all(chunk.as_bytes()).await.is_err() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        });
        (url, task)
    }

    #[tokio::test]
    async fn response_wait_and_stream_idle_are_bounded_but_heartbeats_reset_idle() {
        let client = build_http_client_with_policy(TEST_POLICY).unwrap();
        let (url, task) = server(vec![]).await;
        assert!(client.post(url).send().await.unwrap_err().is_timeout());
        task.abort();
        let mut chunks = vec![(
            Duration::ZERO,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )];
        chunks.extend((0..6).map(|_| (Duration::from_millis(60), ": heartbeat\n\n")));
        let (url, task) = server(chunks).await;
        let mut response = client.post(url).send().await.unwrap();
        let mut received = String::new();
        loop {
            match response.chunk().await {
                Ok(Some(bytes)) => received.push_str(std::str::from_utf8(&bytes).unwrap()),
                Err(error) => {
                    assert!(error.is_timeout());
                    break;
                }
                Ok(None) => panic!("server must stall"),
            }
        }
        assert_eq!(received, ": heartbeat\n\n".repeat(6));
        task.abort();
    }

    #[tokio::test]
    async fn trickling_error_body_has_a_total_read_deadline() {
        let mut chunks = vec![(
            Duration::ZERO,
            "HTTP/1.1 429 Too Many Requests\r\nConnection: close\r\n\r\n",
        )];
        chunks.extend((0..20).map(|_| (Duration::from_millis(20), " ")));
        let (url, task) = server(chunks).await;
        let response = build_http_client_with_policy(TEST_POLICY)
            .unwrap()
            .post(url)
            .send()
            .await
            .unwrap();
        let error = decode_http_error_with_policy(response, TEST_POLICY).await;
        assert_eq!(error.kind, crate::error::CoreErrorKind::Network);
        task.abort();
    }
}
