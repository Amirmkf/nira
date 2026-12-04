use super::state::{is_enabled, RemoteControlState};
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use log::warn;
use std::path::{Component, Path as StdPath, PathBuf};
use tauri::Manager;

pub(super) async fn remote_page(State(state): State<RemoteControlState>) -> Response {
    if !is_enabled(&state) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    serve_remote_file(&state.web_root, "remote.html")
}

pub(super) async fn remote_asset(
    State(state): State<RemoteControlState>,
    Path(path): Path<String>,
) -> Response {
    if !is_enabled(&state) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    serve_remote_file(&state.web_root, &path)
}

pub(super) fn remote_web_root(app_handle: &tauri::AppHandle) -> PathBuf {
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist");
    }
    app_handle
        .path()
        .resource_dir()
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist"))
        .join("dist")
}

fn resolve_safe_asset_path(web_root: &StdPath, requested: &str) -> Option<PathBuf> {
    if requested.is_empty()
        || requested.contains('\0')
        || requested.contains('\\')
        || requested.starts_with('/')
    {
        return None;
    }

    // `Path::components` silently drops interior `.` components, so check the
    // raw segments before normalizing them.
    if requested.split('/').any(|segment| segment == "." || segment == "..") {
        return None;
    }

    let relative = StdPath::new(requested);
    let mut normalized_rel = PathBuf::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => normalized_rel.push(part),
            _ => return None,
        }
    }
    if normalized_rel.as_os_str().is_empty() {
        return None;
    }

    let canonical_root = std::fs::canonicalize(web_root).ok()?;
    let canonical_target = std::fs::canonicalize(canonical_root.join(&normalized_rel)).ok()?;
    if !canonical_target.starts_with(&canonical_root) || !canonical_target.is_file() {
        return None;
    }
    Some(canonical_target)
}

fn serve_remote_file(web_root: &StdPath, name: &str) -> Response {
    let Some(path) = resolve_safe_asset_path(web_root, name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = std::fs::read(&path) else {
        warn!("remote control: web asset unavailable: {}", path.display());
        return (
            StatusCode::NOT_FOUND,
            "Remote web UI is not available in this build.",
        )
            .into_response();
    };
    let content_type = match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, content_type)], bytes).into_response()
}

#[cfg(test)]
mod tests {
    use super::resolve_safe_asset_path;

    #[test]
    fn rejects_traversal_backslashes_absolute_paths_and_symlinks() {
        let dir = std::env::temp_dir().join(format!("nira-asset-test-{}", uuid::Uuid::new_v4()));
        let assets = dir.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let entry = assets.join("remote.js");
        std::fs::write(&entry, b"console.log(1);").unwrap();

        let outside = std::env::temp_dir().join(format!("nira-outside-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&outside, b"secret").unwrap();

        assert!(resolve_safe_asset_path(&dir, "assets/remote.js").is_some());
        assert!(resolve_safe_asset_path(&dir, "").is_none());
        assert!(resolve_safe_asset_path(&dir, "../outside.txt").is_none());
        assert!(resolve_safe_asset_path(&dir, "assets/../../outside.txt").is_none());
        assert!(resolve_safe_asset_path(&dir, "..\\outside.txt").is_none());
        assert!(resolve_safe_asset_path(&dir, "/etc/passwd").is_none());
        assert!(resolve_safe_asset_path(&dir, "assets/./remote.js").is_none());
        assert!(resolve_safe_asset_path(&dir, "assets/remote.js\0.png").is_none());

        #[cfg(unix)]
        {
            let link = assets.join("escape.txt");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(resolve_safe_asset_path(&dir, "assets/escape.txt").is_none());
        }

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&outside);
    }
}
