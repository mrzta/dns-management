use serde_json::Value;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const API: &str = "https://api.cloudflare.com/client/v4/";
const MAX_BODY: u64 = 64 * 1024 * 1024;

pub struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub body: Option<&'a Value>,
}

pub struct Response {
    pub status: u16,
    pub retry_after: Option<u64>,
    pub body: String,
}

pub trait Transport: Send + Sync {
    fn send(&self, request: &Request) -> Result<Response, String>;
}

/// Windows' own TLS and trusted certificates.
#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn tls() -> TlsConfig {
    TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()
}

/// Android offers its own only to Java code, and a snap has none of its own, so this brings Mozilla's list of trusted certificates.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn tls() -> TlsConfig {
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::WebPki).unversioned_rustls_crypto_provider(provider).build()
}

/// The only code that holds the key. It can only talk to Cloudflare's API host.
pub struct Https {
    agent: ureq::Agent,
    auth: Vec<(&'static str, String)>,
}

impl Https {
    pub fn new(key: &str, email: Option<&str>) -> Self {
        let auth = match email {
            Some(email) => vec![("X-Auth-Key", key.into()), ("X-Auth-Email", email.into())],
            None => vec![("Authorization", format!("Bearer {key}"))],
        };
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(tls())
            .http_status_as_error(false)
            .max_redirects(0) // never forward the key to another host
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .into();
        Self { agent, auth }
    }
}

/// Used when showing local copies without a connection.
pub struct Offline;

impl Transport for Offline {
    fn send(&self, _: &Request) -> Result<Response, String> {
        Err("viewing the offline copy".into())
    }
}

impl Transport for Https {
    fn send(&self, request: &Request) -> Result<Response, String> {
        let mut builder = ureq::http::Request::builder()
            .method(request.method)
            .uri(format!("{API}{}", request.path));
        for (name, value) in &self.auth {
            builder = builder.header(*name, value);
        }
        let sent = match request.body {
            Some(body) => builder
                .header("Content-Type", "application/json")
                .body(body.to_string())
                .map_err(|e| e.to_string())
                .and_then(|r| self.agent.run(r).map_err(|e| e.to_string())),
            None => builder
                .body(())
                .map_err(|e| e.to_string())
                .and_then(|r| self.agent.run(r).map_err(|e| e.to_string())),
        };
        let mut response = sent?;
        Ok(Response {
            status: response.status().as_u16(),
            retry_after: response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse().ok()),
            body: response
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_to_string()
                .map_err(|e| e.to_string())?,
        })
    }
}
