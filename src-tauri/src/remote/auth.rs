use super::state::{is_active_session, is_enabled, RemoteControlState};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorResponse {
    error: String,
}

pub(super) struct RemoteError {
    status: StatusCode,
    message: String,
}

impl RemoteError {
    pub(super) fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    pub(super) fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            message: message.into(),
        }
    }
}

impl IntoResponse for RemoteError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: self.message,
            }),
        )
            .into_response()
    }
}

pub(super) fn constant_time_eq(left: &str, right: &str) -> bool {
    let left_bytes = left.as_bytes();
    let right_bytes = right.as_bytes();
    if left_bytes.len() != right_bytes.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in left_bytes.iter().zip(right_bytes.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

pub(super) fn verify_same_origin(headers: &HeaderMap) -> Result<(), RemoteError> {
    let Some(origin_header) = headers.get(header::ORIGIN) else {
        return Ok(());
    };
    let Ok(origin_str) = origin_header.to_str() else {
        return Err(RemoteError::unauthorized("invalid request origin"));
    };
    let Ok(origin_url) = url::Url::parse(origin_str) else {
        return Err(RemoteError::unauthorized("invalid request origin"));
    };
    if !matches!(origin_url.scheme(), "http" | "https") {
        return Err(RemoteError::unauthorized("disallowed request origin"));
    }
    let Some(host_str) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err(RemoteError::unauthorized("missing Host header for cross-origin check"));
    };
    let Ok(host_url) = url::Url::parse(&format!("{}://{host_str}", origin_url.scheme())) else {
        return Err(RemoteError::unauthorized("invalid Host header"));
    };
    if origin_url.host_str() == host_url.host_str()
        && origin_url.port_or_known_default() == host_url.port_or_known_default()
    {
        Ok(())
    } else {
        Err(RemoteError::unauthorized("cross-origin remote control request rejected"))
    }
}

pub(super) fn authorize_headers(
    state: &RemoteControlState,
    headers: &HeaderMap,
) -> Result<(), RemoteError> {
    if !is_enabled(state) {
        return Err(RemoteError::unauthorized("remote control is disabled"));
    }
    verify_same_origin(headers)?;

    let session = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(remote_session_from_cookie);
    if session.is_some_and(|session| is_active_session(state, session)) {
        return Ok(());
    }
    let Some(expected_token) = state.token.as_deref() else {
        return Ok(());
    };

    let provided_token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .or_else(|| {
            headers
                .get("x-nira-remote-token")
                .and_then(|value| value.to_str().ok())
        });

    if provided_token.is_some_and(|token| constant_time_eq(token, expected_token)) {
        Ok(())
    } else {
        Err(RemoteError::unauthorized(
            "missing or invalid remote control token",
        ))
    }
}

pub(super) fn remote_session_from_cookie(cookie: &str) -> Option<&str> {
    cookie
        .split(';')
        .map(str::trim)
        .find_map(|part| part.strip_prefix("nira_remote_session="))
}

#[cfg(test)]
mod tests {
    use super::{constant_time_eq, remote_session_from_cookie, verify_same_origin};
    use axum::http::{header, HeaderMap, HeaderValue};

    #[test]
    fn extracts_remote_session_from_cookie_list() {
        assert_eq!(
            remote_session_from_cookie("theme=dark; nira_remote_session=session-42; other=value"),
            Some("session-42")
        );
        assert_eq!(remote_session_from_cookie("theme=dark"), None);
    }

    #[test]
    fn constant_time_eq_compares_values_accurately() {
        assert!(constant_time_eq("secret-token-123", "secret-token-123"));
        assert!(!constant_time_eq("secret-token-123", "secret-token-124"));
        assert!(!constant_time_eq("short", "longer-token"));
    }

    #[test]
    fn verifies_same_origin_when_origin_header_is_present() {
        let headers = HeaderMap::new();
        assert!(verify_same_origin(&headers).is_ok());

        let mut same = HeaderMap::new();
        same.insert(header::HOST, HeaderValue::from_static("192.168.1.5:17668"));
        same.insert(header::ORIGIN, HeaderValue::from_static("http://192.168.1.5:17668"));
        assert!(verify_same_origin(&same).is_ok());

        let mut foreign = HeaderMap::new();
        foreign.insert(header::HOST, HeaderValue::from_static("192.168.1.5:17668"));
        foreign.insert(header::ORIGIN, HeaderValue::from_static("http://evil.example"));
        assert!(verify_same_origin(&foreign).is_err());

        let mut no_host = HeaderMap::new();
        no_host.insert(header::ORIGIN, HeaderValue::from_static("http://evil.example"));
        assert!(verify_same_origin(&no_host).is_err());
    }
}
