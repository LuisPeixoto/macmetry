//! Sending metrics to an OpenTelemetry collector: one POST to the address the person typed, and nowhere else.

use crate::secrets::parse_header;
use crate::{FleetError, Result};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(10);
const MAX_ADDRESS: usize = 500;

/// The address to post to. It must be HTTPS unless it is this Mac, so a key never crosses a network in the clear.
/// A collector's base address gets the path of metrics added.
pub fn otlp_url(address: &str) -> Result<String> {
    let bad = |why: &str| FleetError::Keys(why.to_string());
    let address = address.trim();
    if address.len() > MAX_ADDRESS || address.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(bad("That is not an address."));
    }
    let (secure, rest) = match (address.strip_prefix("https://"), address.strip_prefix("http://")) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => return Err(bad("Start the address with https://.")),
    };
    let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    // `user@host` would send a password in the address, and hides which host is really called.
    if authority.is_empty() || authority.contains(['@', '?', '#', '\\']) {
        return Err(bad("That is not an address."));
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']').ok_or_else(|| bad("That is not an address."))?;
            if !after.is_empty() && !after.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok()) {
                return Err(bad("That is not an address."));
            }
            host
        }
        None => authority.split(':').next().unwrap_or_default(),
    };
    if !secure && !matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return Err(bad("Use https://; only this Mac can be reached without it."));
    }
    let path = path.trim_end_matches('/');
    let path = if path.is_empty() { "/v1/metrics" } else { path };
    Ok(format!("{}://{authority}{path}", if secure { "https" } else { "http" }))
}

/// Posts one OTLP/HTTP body in JSON. A redirect is an error: the header must not follow it elsewhere.
pub fn otlp_send(address: &str, header: Option<&str>, body: &[u8]) -> Result<()> {
    let url = otlp_url(address)?;
    let agent =
        ureq::Agent::config_builder().timeout_global(Some(PATIENCE)).max_redirects(0).proxy(None).build().new_agent();
    let mut request = agent.post(&url).header("Content-Type", "application/json");
    if let Some((name, value)) = header.and_then(parse_header) {
        request = request.header(name, value);
    }
    match request.send(body) {
        Ok(response) if response.status().is_success() => Ok(()),
        Ok(response) => Err(FleetError::Keys(format!("The collector answered {}.", response.status().as_u16()))),
        Err(ureq::Error::StatusCode(code)) => Err(FleetError::Keys(format!("The collector answered {code}."))),
        // Without the library's text, which can repeat the address and what was sent.
        Err(_) => Err(FleetError::Keys("The collector could not be reached.".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn only_https_or_this_mac() {
        assert_eq!(otlp_url(" https://otel.example.com ").unwrap(), "https://otel.example.com/v1/metrics");
        assert_eq!(otlp_url("https://x.example/custom/v1/metrics").unwrap(), "https://x.example/custom/v1/metrics");
        assert_eq!(otlp_url("http://localhost:4318/").unwrap(), "http://localhost:4318/v1/metrics");
        assert_eq!(otlp_url("http://[::1]:4318").unwrap(), "http://[::1]:4318/v1/metrics");
        for bad in [
            "http://otel.example.com",
            "http://localhost.evil.example",
            "http://127.0.0.1@evil.example",
            "https://user:pass@x.example",
            "ftp://localhost",
            "localhost:4318",
            "https://",
            "https://a b",
            "http://[::1]evil.example",
            "http://[::1",
        ] {
            assert!(otlp_url(bad).is_err(), "{bad}");
        }
    }

    /// A collector on this Mac that answers once with `status` and hands back what it got.
    fn collector(status: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let got = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut seen = Vec::new();
            let mut chunk = [0u8; 4096];
            while !String::from_utf8_lossy(&seen).ends_with("{}") {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&chunk[..n]);
            }
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            String::from_utf8_lossy(&seen).into_owned()
        });
        (address, got)
    }

    #[test]
    fn posts_the_body_with_the_header() {
        let (address, got) = collector("200 OK");
        otlp_send(&address, Some("Authorization: Bearer k"), b"{}").unwrap();
        let request = got.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post /v1/metrics http/1.1"), "{request}");
        assert!(request.contains("authorization: bearer k") && request.contains("content-type: application/json"));
    }

    #[test]
    fn a_refusal_and_a_redirect_are_errors() {
        for status in ["500 Internal Server Error", "302 Found\r\nLocation: http://example.com/"] {
            let (address, got) = collector(status);
            assert!(otlp_send(&address, None, b"{}").is_err(), "{status}");
            got.join().unwrap();
        }
        assert!(otlp_send("http://127.0.0.1:1", None, b"{}").is_err());
    }
}
