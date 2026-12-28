//! Rejects requests that other websites can make a browser send to this app.
//!
//! The app has no login, so a loopback bind alone is not enough: a web page can
//! post to `127.0.0.1`, or point its own domain name at it (DNS rebinding).

use std::net::IpAddr;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, header, uri::Authority},
    middleware::Next,
    response::{IntoResponse, Response},
};
use url::Url;

use crate::{error::AppError, state::AppState};

pub async fn check(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let host = request_host(&request);
    match verify(
        host.as_deref(),
        request.headers(),
        &state.config.allowed_hosts,
    ) {
        Ok(()) => next.run(request).await,
        Err(message) => {
            tracing::warn!(host = ?host, origin = ?request.headers().get(header::ORIGIN), "{message}");
            AppError::Forbidden(message.to_string()).into_response()
        }
    }
}

/// HTTP/1.1 sends `Host`; HTTP/2 carries it in the URI.
fn request_host(request: &Request) -> Option<String> {
    match request.headers().get(header::HOST) {
        Some(value) => Some(String::from_utf8_lossy(value.as_bytes()).into_owned()),
        None => request.uri().authority().map(ToString::to_string),
    }
}

fn verify(host: Option<&str>, headers: &HeaderMap, allowed: &[String]) -> Result<(), &'static str> {
    // Browsers always send a host, so a missing one is not a rebinding attempt.
    if let Some(host) = host {
        let name = host
            .parse::<Authority>()
            .map_err(|_| "invalid Host header")?;
        if !host_allowed(name.host(), allowed) {
            return Err("this host name is not allowed; add it to ALLOWED_HOSTS");
        }
    }

    let Some(origin) = headers.get(header::ORIGIN) else {
        return Ok(());
    };
    let origin = origin
        .to_str()
        .ok()
        .and_then(|value| Url::parse(value).ok())
        .ok_or("requests from this origin are not allowed")?;

    if origin_allowed(&origin, host, allowed) {
        Ok(())
    } else {
        Err("requests from this origin are not allowed")
    }
}

/// DNS rebinding needs a domain name, so IP addresses are always safe here.
fn host_allowed(host: &str, allowed: &[String]) -> bool {
    is_loopback(host) || parse_ip(host).is_some() || is_listed(host, allowed)
}

fn origin_allowed(origin: &Url, host: Option<&str>, allowed: &[String]) -> bool {
    let Some(name) = origin.host_str() else {
        return false;
    };
    if is_loopback(name) || is_listed(name, allowed) {
        return true;
    }
    // Same origin, e.g. http://192.168.1.5:8080 talking to itself.
    let authority = match origin.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_string(),
    };
    host.is_some_and(|host| host.eq_ignore_ascii_case(&authority))
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || parse_ip(host).is_some_and(|ip| ip.is_loopback())
}

fn is_listed(host: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|name| name.eq_ignore_ascii_case(host))
}

fn parse_ip(host: &str) -> Option<IpAddr> {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(host: &str, origin: Option<&str>) -> bool {
        let mut headers = HeaderMap::new();
        if let Some(origin) = origin {
            headers.insert(header::ORIGIN, origin.parse().unwrap());
        }
        verify(Some(host), &headers, &["desk.example.ts.net".to_string()]).is_ok()
    }

    #[test]
    fn allows_local_ip_and_listed_hosts() {
        for host in [
            "localhost:8080",
            "127.0.0.1:8080",
            "[::1]:8080",
            "192.168.1.5:8080",
            "Desk.example.ts.net",
        ] {
            assert!(check(host, None), "{host}");
        }
    }

    #[test]
    fn rejects_other_host_names() {
        for host in ["evil.example", "127.evil.example", "localhost.evil.example"] {
            assert!(!check(host, None), "{host}");
        }
    }

    #[test]
    fn allows_own_and_local_origins() {
        assert!(check("127.0.0.1:8080", Some("http://localhost:5173")));
        assert!(check("192.168.1.5:8080", Some("http://192.168.1.5:8080")));
        assert!(check(
            "desk.example.ts.net",
            Some("https://desk.example.ts.net")
        ));
    }

    #[test]
    fn rejects_foreign_origins() {
        for origin in [
            "https://evil.example",
            "http://192.168.1.9",
            "http://192.168.1.5:9999",
            "http://127.evil.example",
            "null",
        ] {
            assert!(!check("192.168.1.5:8080", Some(origin)), "{origin}");
        }
    }
}
