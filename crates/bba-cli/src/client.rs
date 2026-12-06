//! Reusable HTTP/1.1+HTTP/2 client built directly on `hyper` + `hyper-util` with
//! explicit deadlines and bounded response reads before allocation.

use bba_proto::ApiErrorBody;
use http::{Method, Request, StatusCode};
use http_body_util::{BodyExt as _, Full};
use hyper::body::Bytes;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::time::Duration;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Returns true only for exact loopback HTTP targets (`127.0.0.1`, `[::1]`, `localhost`).
/// Non-loopback `http://` URLs are refused to prevent cleartext credential leakage.
fn is_loopback_http_url(base_url: &str) -> bool {
    let lower = base_url.trim().to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if authority.starts_with('[') {
        authority == "[::1]" || authority.starts_with("[::1]:")
    } else {
        let host = authority.split(':').next().unwrap_or("");
        host == "127.0.0.1" || host == "localhost"
    }
}

pub struct BbaHttpClient {
    base_url: String,
    client: Client<HttpConnector, Full<Bytes>>,
    timeout: Duration,
}

impl BbaHttpClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        let mut connector = HttpConnector::new();
        connector.set_connect_timeout(Some(Duration::from_secs(5)));
        let client = Client::builder(TokioExecutor::new()).build(connector);
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client,
            timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    fn validate_transport_policy(&self) -> Result<(), String> {
        let lower = self.base_url.to_ascii_lowercase();
        if lower.starts_with("http://") && !is_loopback_http_url(&self.base_url) {
            return Err(format!(
                "refusing plaintext http:// for non-loopback server `{}` (TLS 1.3 https:// required for remote servers)",
                self.base_url
            ));
        }
        if lower.starts_with("https://") {
            return Err(
                "https:// PQ TLS 1.3 client connector is not yet configured in this build; use local loopback http://127.0.0.1"
                    .to_string(),
            );
        }
        Ok(())
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path_and_query: &str,
        bearer: Option<&str>,
    ) -> Result<T, String> {
        self.request_json::<(), T>(Method::GET, path_and_query, None, bearer)
            .await
    }

    pub async fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path_and_query: &str,
        body: &B,
        bearer: Option<&str>,
    ) -> Result<T, String> {
        self.request_json(Method::POST, path_and_query, Some(body), bearer)
            .await
    }

    pub async fn put_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path_and_query: &str,
        body: &B,
        bearer: Option<&str>,
    ) -> Result<T, String> {
        self.request_json(Method::PUT, path_and_query, Some(body), bearer)
            .await
    }

    pub async fn delete_json<T: DeserializeOwned>(
        &self,
        path_and_query: &str,
        bearer: Option<&str>,
    ) -> Result<T, String> {
        self.request_json::<(), T>(Method::DELETE, path_and_query, None, bearer)
            .await
    }

    async fn request_json<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path_and_query: &str,
        body: Option<&B>,
        bearer: Option<&str>,
    ) -> Result<T, String> {
        self.validate_transport_policy()?;
        let url = format!("{}{}", self.base_url, path_and_query);
        let payload = match body {
            Some(b) => serde_json::to_vec(b).map_err(|e| format!("encode request JSON: {e}"))?,
            None => Vec::new(),
        };

        let mut builder = Request::builder()
            .method(method)
            .uri(&url)
            .header("accept", "application/json");
        if body.is_some() {
            builder = builder.header("content-type", "application/json");
        }
        if let Some(tok) = bearer {
            builder = builder.header("authorization", format!("Bearer {tok}"));
        }
        let req = builder
            .body(Full::new(Bytes::from(payload)))
            .map_err(|e| format!("build HTTP request: {e}"))?;

        let resp = tokio::time::timeout(self.timeout, self.client.request(req))
            .await
            .map_err(|_| format!("HTTP request timed out after {}s", self.timeout.as_secs()))?
            .map_err(|e| format!("HTTP transport error ({url}): {e}"))?;

        let status = resp.status();
        let bytes = read_bounded_body(resp.into_body(), self.timeout).await?;

        if !status.is_success() {
            if let Ok(err) = serde_json::from_slice::<ApiErrorBody>(&bytes) {
                let mut msg = format!(
                    "HTTP {} [{:?}]: {}",
                    status.as_u16(),
                    err.code,
                    err.message
                );
                if let Some(hint) = err.hint {
                    msg.push_str(&format!(" (hint: {hint})"));
                }
                return Err(msg);
            }
            return Err(format!(
                "HTTP {}: {}",
                status.as_u16(),
                String::from_utf8_lossy(&bytes)
            ));
        }

        if status == StatusCode::NO_CONTENT {
            return serde_json::from_str("null").map_err(|e| e.to_string());
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("decode response JSON: {e}"))
    }
}

async fn read_bounded_body(
    mut body: hyper::body::Incoming,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + timeout;
    while let Some(frame_res) = tokio::time::timeout_at(deadline, body.frame())
        .await
        .map_err(|_| "timed out reading HTTP response body".to_string())?
    {
        let frame = frame_res.map_err(|e| format!("read response frame: {e}"))?;
        if let Some(chunk) = frame.data_ref() {
            if out.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(format!(
                    "HTTP response exceeded maximum safe limit ({MAX_RESPONSE_BYTES} bytes)"
                ));
            }
            out.extend_from_slice(chunk);
        }
    }
    Ok(out)
}

/// Minimal percent-encoding for URL query values without adding external crates.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}
