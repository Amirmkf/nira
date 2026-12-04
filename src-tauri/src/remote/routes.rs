use super::auth::{authorize_headers, constant_time_eq, verify_same_origin, RemoteError};
use super::state::RemoteControlState;
use crate::{json_value_to_string, mpv_command_checked, AppState};
use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tauri::Manager;

const MAX_FAILED_PAIR_ATTEMPTS: u8 = 5;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PairRequest {
    pair_code: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum CommandRequest {
    Object { args: Vec<serde_json::Value> },
    Array(Vec<serde_json::Value>),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    ok: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandResponse {
    ok: bool,
}

pub(super) async fn health() -> Response {
    Json(HealthResponse { ok: true }).into_response()
}

pub(super) async fn pair(
    State(state): State<RemoteControlState>,
    headers: HeaderMap,
    Json(payload): Json<PairRequest>,
) -> Result<Response, RemoteError> {
    verify_same_origin(&headers)?;
    let session = {
        let mut runtime = state
            .runtime
            .lock()
            .map_err(|error| RemoteError::unauthorized(error.to_string()))?;
        if !runtime.enabled {
            return Err(RemoteError::unauthorized("remote control is disabled"));
        }
        let now = Instant::now();
        let matches_active = match runtime.pair_code.as_ref() {
            Some((code, expires_at)) if *expires_at > now => {
                constant_time_eq(code, payload.pair_code.trim())
            }
            Some(_) => {
                runtime.pair_code = None;
                runtime.failed_pair_attempts = 0;
                false
            }
            None => false,
        };
        if !matches_active {
            if runtime.pair_code.is_some() {
                runtime.failed_pair_attempts = runtime.failed_pair_attempts.saturating_add(1);
                if runtime.failed_pair_attempts >= MAX_FAILED_PAIR_ATTEMPTS {
                    runtime.pair_code = None;
                    runtime.failed_pair_attempts = 0;
                }
            }
            return Err(RemoteError::unauthorized("invalid or expired pairing code"));
        }
        runtime.pair_code = None;
        runtime.failed_pair_attempts = 0;
        let session = uuid::Uuid::new_v4().to_string();
        runtime
            .sessions
            .insert(session.clone(), super::state::new_paired_session());
        session
    };
    let cookie = format!(
        "nira_remote_session={session}; HttpOnly; SameSite=Strict; Path=/; Max-Age=86400"
    );
    Ok(([(header::SET_COOKIE, cookie)], Json(CommandResponse { ok: true })).into_response())
}

pub(super) async fn options_handler() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn mpv_command(
    State(state): State<RemoteControlState>,
    headers: HeaderMap,
    payload: Result<Json<CommandRequest>, JsonRejection>,
) -> Result<Response, RemoteError> {
    authorize_headers(&state, &headers)?;
    let Json(command_request) =
        payload.map_err(|error| RemoteError::bad_request(format!("invalid JSON: {error}")))?;
    execute_mpv_command(&state.app_handle, command_request).map_err(RemoteError::bad_request)?;
    Ok(Json(CommandResponse { ok: true }).into_response())
}

fn validate_remote_mpv_command(args: &[&str]) -> Result<(), String> {
    if args.is_empty() || args.iter().any(|arg| arg.bytes().any(|b| matches!(b, b'\0' | b'\r' | b'\n'))) {
        return Err("mpv command contains invalid arguments".to_string());
    }
    match args[0] {
        "set" => {
            if args.len() != 3 {
                return Err("mpv 'set' requires 2 arguments".to_string());
            }
            match args[1] {
                "pause"
                | "mute"
                | "volume"
                | "speed"
                | "loop-file"
                | "video-zoom"
                | "video-aspect-override"
                | "sid"
                | "aid"
                | "secondary-sid" => Ok(()),
                other => Err(format!("disallowed remote mpv property: {other}")),
            }
        }
        "cycle" => {
            if args.len() == 2 && matches!(args[1], "pause" | "mute" | "loop-file") {
                Ok(())
            } else {
                Err("disallowed remote mpv 'cycle' property".to_string())
            }
        }
        "seek" => {
            if args.len() == 2 || (args.len() == 3 && matches!(args[2], "relative" | "absolute" | "relative+exact" | "absolute+exact")) {
                let seconds: f64 = args[1]
                    .trim()
                    .parse()
                    .map_err(|_| "seek value must be numeric".to_string())?;
                if seconds.is_finite() {
                    Ok(())
                } else {
                    Err("seek value must be finite".to_string())
                }
            } else {
                Err("invalid remote mpv 'seek' arguments".to_string())
            }
        }
        "stop" | "playlist-next" | "playlist-prev" => {
            if args.len() == 1 {
                Ok(())
            } else {
                Err("command does not accept extra arguments".to_string())
            }
        }
        other => Err(format!("disallowed remote mpv command: {other}")),
    }
}

fn execute_mpv_command(
    app_handle: &tauri::AppHandle,
    command_request: CommandRequest,
) -> Result<(), String> {
    let args = match command_request {
        CommandRequest::Object { args } => args,
        CommandRequest::Array(args) => args,
    };
    if args.is_empty() {
        return Err("mpv command args cannot be empty".to_string());
    }

    let args_owned: Vec<String> = args
        .into_iter()
        .map(json_value_to_string)
        .collect::<Result<Vec<_>, _>>()?;
    let args_str: Vec<&str> = args_owned.iter().map(String::as_str).collect();
    validate_remote_mpv_command(&args_str)?;
    let state: tauri::State<'_, AppState> = app_handle.state();
    let mpv_guard = state.mpv_player.lock().map_err(|error| error.to_string())?;
    mpv_command_checked(&mpv_guard, &args_str)
}

#[cfg(test)]
mod tests {
    use super::validate_remote_mpv_command;

    #[test]
    fn remote_mpv_command_allowlist_blocks_dangerous_commands() {
        assert!(validate_remote_mpv_command(&["cycle", "pause"]).is_ok());
        assert!(validate_remote_mpv_command(&["seek", "10", "relative"]).is_ok());
        assert!(validate_remote_mpv_command(&["set", "volume", "50"]).is_ok());
        assert!(validate_remote_mpv_command(&["stop"]).is_ok());

        assert!(validate_remote_mpv_command(&["run", "/bin/sh", "-c", "whoami"]).is_err());
        assert!(validate_remote_mpv_command(&["subprocess", "id"]).is_err());
        assert!(validate_remote_mpv_command(&["loadfile", "/etc/passwd"]).is_err());
        assert!(validate_remote_mpv_command(&["dump-cache", "0", "1", "/tmp/out"]).is_err());
        assert!(validate_remote_mpv_command(&["set", "log-file", "/tmp/log"]).is_err());
        assert!(validate_remote_mpv_command(&["load-script", "/tmp/evil.lua"]).is_err());
    }
}
