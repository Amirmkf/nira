use log::{info, warn};
use serde::Serialize;
#[cfg(target_os = "linux")]
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const UPDATE_AVAILABLE_EVENT: &str = "nira-update-available";
const UPDATE_NOTE_PROMPT_EVENT: &str = "nira-update-note-prompt";
static HAS_AVAILABLE_UPDATE: AtomicBool = AtomicBool::new(false);
static UPDATE_NOTE_PROMPT_LOCK: Mutex<()> = Mutex::new(());
static PENDING_UPDATE_NOTE_PROMPT: Mutex<Option<UpdateNotePrompt>> = Mutex::new(None);
const UPDATE_NOTE_PROMPTED_VERSION_KEY: &str = "update_note_prompted_version_v1";
const UPDATE_LAST_CHECKED_AT_MS_KEY: &str = "update_last_checked_at_ms_v1";
const UPDATE_LAST_CHECKED_VERSION_KEY: &str = "update_last_checked_version_v1";
// Slightly shorter than the 60-minute poll interval in app_bootstrap.rs so request latency does not skip a poll tick.
const UPDATE_CHECK_MIN_INTERVAL_MS: i64 = 55 * 60 * 1000;
const UPDATE_INSTALL_MODE_NONE: &str = "none";
const UPDATE_INSTALL_MODE_EMBEDDED: &str = "embedded";
#[cfg(target_os = "linux")]
const UPDATE_INSTALL_MODE_LINUX_PORTABLE: &str = "linux-portable";
#[cfg(target_os = "linux")]
const UPDATE_INSTALL_MODE_LINUX_PACMAN: &str = "linux-pacman";
#[cfg(target_os = "windows")]
const WINDOWS_PORTABLE_MARKER_FILE: &str = "marker.dll";
#[cfg(target_os = "windows")]
const WINDOWS_UNINSTALLER_FILE: &str = "uninstall.exe";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateNotePrompt {
    pub version: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", content = "data")]
pub(crate) enum UpdateDownloadEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
}

#[tauri::command]
pub(crate) fn has_available_update() -> bool {
    HAS_AVAILABLE_UPDATE.load(Ordering::Relaxed)
}

#[tauri::command]
pub(crate) fn should_use_embedded_update_install() -> bool {
    get_update_install_mode() != UPDATE_INSTALL_MODE_NONE
}

#[tauri::command]
pub(crate) fn get_update_install_mode() -> String {
    #[cfg(target_os = "linux")]
    {
        linux_install_mode().to_string()
    }

    #[cfg(target_os = "windows")]
    {
        if is_windows_setup_install() {
            UPDATE_INSTALL_MODE_EMBEDDED.to_string()
        } else {
            UPDATE_INSTALL_MODE_NONE.to_string()
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        UPDATE_INSTALL_MODE_EMBEDDED.to_string()
    }
}

#[tauri::command]
pub(crate) fn consume_pending_update_note_prompt() -> Option<UpdateNotePrompt> {
    match PENDING_UPDATE_NOTE_PROMPT.lock() {
        Ok(mut prompt) => prompt.take(),
        Err(err) => {
            warn!("pending update note prompt lock is poisoned: {err}");
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn is_windows_setup_install() -> bool {
    let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.to_path_buf()))
    else {
        return true;
    };
    let marker_exists = exe_dir.join(WINDOWS_PORTABLE_MARKER_FILE).is_file();
    let uninstall_exists = exe_dir.join(WINDOWS_UNINSTALLER_FILE).is_file();
    let is_portable = marker_exists && !uninstall_exists;
    !is_portable
}

fn set_update_available_state(available: bool) {
    HAS_AVAILABLE_UPDATE.store(available, Ordering::Relaxed);
}

#[cfg(target_os = "linux")]
fn command_available(command: &str) -> bool {
    std::process::Command::new(command)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn linux_install_mode() -> &'static str {
    // AppImages set APPIMAGE and must keep using the plugin's in-place AppImage install.
    if std::env::var_os("APPIMAGE").is_some() {
        return UPDATE_INSTALL_MODE_EMBEDDED;
    }
    match tauri::utils::platform::bundle_type() {
        Some(tauri::utils::config::BundleType::AppImage) => UPDATE_INSTALL_MODE_EMBEDDED,
        Some(tauri::utils::config::BundleType::Deb) => {
            if command_available("dpkg") {
                UPDATE_INSTALL_MODE_EMBEDDED
            } else {
                UPDATE_INSTALL_MODE_LINUX_PORTABLE
            }
        }
        Some(tauri::utils::config::BundleType::Rpm) => {
            if command_available("rpm") {
                UPDATE_INSTALL_MODE_EMBEDDED
            } else {
                UPDATE_INSTALL_MODE_LINUX_PORTABLE
            }
        }
        Some(tauri::utils::config::BundleType::Pacman) => UPDATE_INSTALL_MODE_LINUX_PACMAN,
        _ => UPDATE_INSTALL_MODE_LINUX_PORTABLE,
    }
}

#[cfg(target_os = "linux")]
fn linux_update_arch() -> &'static str {
    if cfg!(target_arch = "x86") {
        "i686"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "arm") {
        "armv7"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "riscv64") {
        "riscv64"
    } else {
        "unknown"
    }
}

#[cfg(target_os = "linux")]
fn linux_update_target(mode: &str) -> String {
    let arch = linux_update_arch();
    if mode == UPDATE_INSTALL_MODE_LINUX_PACMAN {
        format!("linux-{arch}-pacman")
    } else {
        format!("linux-{arch}")
    }
}

#[cfg(target_os = "linux")]
fn read_graphical_password() -> Option<String> {
    let zenity = std::process::Command::new("zenity")
        .args([
            "--password",
            "--title=Authentication Required",
            "--text=Enter your password to install the update:",
        ])
        .output();
    if let Ok(output) = zenity {
        if output.status.success() {
            let password = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !password.is_empty() {
                return Some(password);
            }
        }
    }

    let kdialog = std::process::Command::new("kdialog")
        .args(["--password", "Enter your password to install the update:"])
        .output();
    if let Ok(output) = kdialog {
        if output.status.success() {
            let password = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !password.is_empty() {
                return Some(password);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn run_sudo_with_password(password: &str, command: &str, args: &[&str]) -> Result<bool, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("sudo")
        .arg("-S")
        .arg(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("Could not start sudo: {err}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{password}");
    }
    let status = child
        .wait()
        .map_err(|err| format!("Could not wait for sudo: {err}"))?;
    Ok(status.success())
}

#[cfg(target_os = "linux")]
fn install_linux_pacman_update(bytes: &[u8]) -> Result<(), String> {
    let temp_dir = tempfile::Builder::new()
        .prefix("nira-pacman-update-")
        .tempdir()
        .map_err(|err| format!("Could not create a temporary folder: {err}"))?;
    let package_path = temp_dir.path().join("nira-update.pkg.tar.zst");
    std::fs::write(&package_path, bytes)
        .map_err(|err| format!("Could not save the update package: {err}"))?;
    let package_arg = package_path.to_string_lossy().to_string();

    if let Ok(status) = std::process::Command::new("pkexec")
        .arg("pacman")
        .arg("-U")
        .arg("--noconfirm")
        .arg(&package_path)
        .status()
    {
        if status.success() {
            return Ok(());
        }
    }

    if let Some(password) = read_graphical_password() {
        if run_sudo_with_password(
            &password,
            "pacman",
            &["-U", "--noconfirm", package_arg.as_str()],
        )? {
            return Ok(());
        }
    }

    let status = std::process::Command::new("sudo")
        .arg("pacman")
        .arg("-U")
        .arg("--noconfirm")
        .arg(&package_path)
        .status()
        .map_err(|err| format!("Could not start pacman: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not install the update with pacman. Run pacman -U on the downloaded package, or install the update manually.".to_string())
    }
}

#[cfg(target_os = "linux")]
fn install_linux_portable_update(bytes: &[u8]) -> Result<(), String> {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    let exe = std::env::current_exe()
        .map_err(|err| format!("Could not find the Nira executable: {err}"))?;
    let exe_dir = exe
        .parent()
        .ok_or_else(|| "Could not find the Nira install folder.".to_string())?
        .to_path_buf();
    let binary_name = exe
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "Could not resolve the Nira executable name.".to_string())?
        .to_string();

    let staging = tempfile::Builder::new()
        .prefix(".nira-update-")
        .tempdir_in(&exe_dir)
        .map_err(|err| {
            format!(
                "Could not write to the Nira install folder ({}): {err}",
                exe_dir.display()
            )
        })?;

    let decoder = flate2::read::GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|err| format!("The update archive is not valid: {err}"))?;
    let mut has_binary = false;
    for entry in entries {
        let mut entry = entry.map_err(|err| format!("The update archive is not valid: {err}"))?;
        let path = entry
            .path()
            .map_err(|err| format!("The update archive is not valid: {err}"))?
            .into_owned();
        let mut components = path.components();
        // The portable archive wraps every file in one top-level release folder.
        if components.next().is_none() {
            continue;
        }
        let mut relative = PathBuf::new();
        for component in components {
            match component {
                Component::Normal(part) => relative.push(part),
                _ => return Err("The update archive contains an unsafe path.".to_string()),
            }
        }
        if relative.as_os_str().is_empty() {
            continue;
        }
        let destination = staging.path().join(&relative);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("Could not unpack the update: {err}"))?;
        }
        entry
            .unpack(&destination)
            .map_err(|err| format!("Could not unpack the update: {err}"))?;
        if relative == Path::new(&binary_name) {
            has_binary = true;
        }
    }
    if !has_binary {
        return Err(format!(
            "The update archive does not contain {binary_name}."
        ));
    }

    let staged_binary = staging.path().join(&binary_name);
    let mut permissions = std::fs::metadata(&staged_binary)
        .map_err(|err| format!("Could not unpack the update: {err}"))?
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&staged_binary, permissions)
        .map_err(|err| format!("Could not unpack the update: {err}"))?;

    let backup = tempfile::Builder::new()
        .prefix(".nira-update-backup-")
        .tempdir_in(&exe_dir)
        .map_err(|err| {
            format!(
                "Could not write to the Nira install folder ({}): {err}",
                exe_dir.display()
            )
        })?;
    let mut moved: Vec<OsString> = Vec::new();
    let mut backed_up: Vec<OsString> = Vec::new();
    let swap_result = (|| -> Result<(), String> {
        let staged_entries = std::fs::read_dir(staging.path())
            .map_err(|err| format!("Could not read the unpacked update: {err}"))?;
        for entry in staged_entries {
            let entry =
                entry.map_err(|err| format!("Could not read the unpacked update: {err}"))?;
            let name = entry.file_name();
            let source = entry.path();
            let target = exe_dir.join(&name);
            if std::fs::symlink_metadata(&target).is_ok() {
                let existing_backup = backup.path().join(&name);
                std::fs::rename(&target, &existing_backup)
                    .map_err(|err| format!("Could not replace {}: {err}", target.display()))?;
                backed_up.push(name.clone());
            }
            std::fs::rename(&source, &target)
                .map_err(|err| format!("Could not replace {}: {err}", target.display()))?;
            moved.push(name);
        }
        Ok(())
    })();

    if let Err(err) = swap_result {
        for name in &moved {
            let target = exe_dir.join(name);
            if target.is_dir() {
                let _ = std::fs::remove_dir_all(&target);
            } else {
                let _ = std::fs::remove_file(&target);
            }
        }
        for name in &backed_up {
            let _ = std::fs::rename(backup.path().join(name), exe_dir.join(name));
        }
        return Err(err);
    }

    drop(backup);
    info!("portable update installed to {}", exe_dir.display());
    Ok(())
}

#[tauri::command]
pub(crate) async fn download_and_install_linux_update(
    app_handle: tauri::AppHandle,
    on_event: tauri::ipc::Channel<UpdateDownloadEvent>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use tauri_plugin_updater::UpdaterExt;

        let mode = linux_install_mode();
        if mode != UPDATE_INSTALL_MODE_LINUX_PORTABLE && mode != UPDATE_INSTALL_MODE_LINUX_PACMAN {
            return Err("This update method is not available on this system.".to_string());
        }
        let target = linux_update_target(mode);
        let updater = app_handle
            .updater_builder()
            .target(target)
            .build()
            .map_err(|err| format!("Could not start the updater: {err}"))?;
        let update = updater
            .check()
            .await
            .map_err(|err| format!("Could not check for updates: {err}"))?
            .ok_or_else(|| "No update is available.".to_string())?;

        let mut first_chunk = true;
        let bytes = update
            .download(
                |chunk_length, content_length| {
                    if first_chunk {
                        first_chunk = false;
                        let _ = on_event.send(UpdateDownloadEvent::Started { content_length });
                    }
                    let _ = on_event.send(UpdateDownloadEvent::Progress { chunk_length });
                },
                || {
                    let _ = on_event.send(UpdateDownloadEvent::Finished);
                },
            )
            .await
            .map_err(|err| format!("Update download failed: {err}"))?;

        tauri::async_runtime::spawn_blocking(move || {
            if mode == UPDATE_INSTALL_MODE_LINUX_PACMAN {
                install_linux_pacman_update(&bytes)
            } else {
                install_linux_portable_update(&bytes)
            }
        })
        .await
        .map_err(|err| format!("Update install task failed: {err}"))?
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app_handle, on_event);
        Err("This update method is only available on Linux.".to_string())
    }
}

fn read_uuid_update_data_object(
    app_handle: &tauri::AppHandle,
    context: &str,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let state = match crate::store::installation_store::get_installation_state(app_handle) {
        Ok(state) => state,
        Err(err) => {
            warn!("failed to read installation state for {context}: {err}");
            return None;
        }
    };
    Some(
        state
            .uuid_update_data
            .as_object()
            .cloned()
            .unwrap_or_default(),
    )
}

fn persist_uuid_update_data_object(
    app_handle: &tauri::AppHandle,
    data: serde_json::Map<String, serde_json::Value>,
    context: &str,
) {
    if let Err(err) = crate::store::installation_store::update_uuid_update_data(
        app_handle,
        serde_json::Value::Object(data),
    ) {
        warn!("failed to persist {context}: {err}");
    }
}

fn update_note_prompted_version(app_handle: &tauri::AppHandle) -> Option<String> {
    let state = crate::store::installation_store::get_installation_state(app_handle).ok()?;
    state
        .uuid_update_data
        .get(UPDATE_NOTE_PROMPTED_VERSION_KEY)
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn mark_update_note_prompted(app_handle: &tauri::AppHandle, version: &str) {
    let mut data = match read_uuid_update_data_object(app_handle, "update note prompt state") {
        Some(data) => data,
        None => return,
    };
    data.insert(
        UPDATE_NOTE_PROMPTED_VERSION_KEY.to_string(),
        serde_json::Value::String(version.to_string()),
    );
    persist_uuid_update_data_object(app_handle, data, "update note prompt state");
}

fn update_last_checked_state(app_handle: &tauri::AppHandle) -> (Option<i64>, Option<String>) {
    let Ok(state) = crate::store::installation_store::get_installation_state(app_handle) else {
        return (None, None);
    };
    let checked_at_ms = state
        .uuid_update_data
        .get(UPDATE_LAST_CHECKED_AT_MS_KEY)
        .and_then(|value| value.as_i64());
    let checked_version = state
        .uuid_update_data
        .get(UPDATE_LAST_CHECKED_VERSION_KEY)
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    (checked_at_ms, checked_version)
}

fn mark_update_check_completed(app_handle: &tauri::AppHandle, version: &str, now_ms: i64) {
    let mut data = match read_uuid_update_data_object(app_handle, "update check state") {
        Some(data) => data,
        None => return,
    };
    data.insert(
        UPDATE_LAST_CHECKED_AT_MS_KEY.to_string(),
        serde_json::Value::Number(serde_json::Number::from(now_ms)),
    );
    data.insert(
        UPDATE_LAST_CHECKED_VERSION_KEY.to_string(),
        serde_json::Value::String(version.to_string()),
    );
    persist_uuid_update_data_object(app_handle, data, "update check state");
}

fn should_run_update_check(
    last_checked_at_ms: Option<i64>,
    last_checked_version: Option<&str>,
    current_version: &str,
    now_ms: i64,
    min_interval_ms: i64,
) -> bool {
    if last_checked_version != Some(current_version) {
        return true;
    }
    let Some(last_checked_at_ms) = last_checked_at_ms else {
        return true;
    };
    if now_ms < last_checked_at_ms {
        return true;
    }
    now_ms.saturating_sub(last_checked_at_ms) >= min_interval_ms
}

fn run_scheduled_update_check(app_handle: &tauri::AppHandle) {
    let current_version = env!("CARGO_PKG_VERSION");
    let now_ms = crate::store::media_db::now_millis();
    let (last_checked_at_ms, last_checked_version) = update_last_checked_state(app_handle);

    if should_run_update_check(
        last_checked_at_ms,
        last_checked_version.as_deref(),
        current_version,
        now_ms,
        UPDATE_CHECK_MIN_INTERVAL_MS,
    ) {
        #[cfg(desktop)]
        {
            let app_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                run_tauri_updater_check(app_handle).await;
            });
        }
    }
}

#[cfg(desktop)]
fn update_note_from_raw_json(update: &tauri_plugin_updater::Update) -> Option<String> {
    update
        .raw_json
        .get("notes")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(desktop)]
fn available_update_note(update: &tauri_plugin_updater::Update) -> Option<String> {
    let note = update
        .body
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| update_note_from_raw_json(update))?;

    has_detailed_update_note(&note).then_some(note)
}

#[cfg(any(desktop, test))]
fn has_detailed_update_note(note: &str) -> bool {
    note.lines().filter(|line| !line.trim().is_empty()).count() > 1
}

#[cfg(desktop)]
fn maybe_show_update_note_prompt(
    app_handle: &tauri::AppHandle,
    update: &tauri_plugin_updater::Update,
) {
    let version = update.version.trim();
    if version.is_empty() {
        return;
    }

    let Some(note) = available_update_note(update) else {
        return;
    };

    let _prompt_lock = match UPDATE_NOTE_PROMPT_LOCK.lock() {
        Ok(lock) => lock,
        Err(err) => {
            warn!("update note prompt lock is poisoned: {err}");
            return;
        }
    };
    if update_note_prompted_version(app_handle).as_deref() == Some(version) {
        return;
    }

    mark_update_note_prompted(app_handle, version);

    use tauri::Emitter;

    let prompt = UpdateNotePrompt {
        version: version.to_string(),
        note,
    };
    match PENDING_UPDATE_NOTE_PROMPT.lock() {
        Ok(mut pending_prompt) => {
            *pending_prompt = Some(prompt.clone());
        }
        Err(err) => {
            warn!("pending update note prompt lock is poisoned: {err}");
        }
    }
    let _ = app_handle.emit(UPDATE_NOTE_PROMPT_EVENT, prompt);
}

pub(crate) fn check_update(app_handle: tauri::AppHandle) {
    run_scheduled_update_check(&app_handle);
}

#[cfg(target_os = "macos")]
pub(crate) fn check_update_now(app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        run_tauri_updater_check(app_handle).await;
    });
}

#[cfg(desktop)]
async fn run_tauri_updater_check(app_handle: tauri::AppHandle) {
    use tauri::Emitter;
    use tauri_plugin_updater::UpdaterExt;

    let updater = match app_handle.updater_builder().build() {
        Ok(updater) => updater,
        Err(tauri_plugin_updater::Error::EmptyEndpoints) => {
            info!("tauri updater skipped: no endpoints configured");
            return;
        }
        Err(err) => {
            warn!("failed to build tauri updater: {err}");
            return;
        }
    };

    match updater.check().await {
        Ok(Some(update)) => {
            set_update_available_state(true);
            let _ = app_handle.emit(UPDATE_AVAILABLE_EVENT, true);
            maybe_show_update_note_prompt(&app_handle, &update);
            info!(
                "tauri updater found an available update: {}",
                update.version
            );
        }
        Ok(None) => {
            set_update_available_state(false);
            mark_update_check_completed(
                &app_handle,
                env!("CARGO_PKG_VERSION"),
                crate::store::media_db::now_millis(),
            );
            if let Err(err) =
                crate::store::installation_store::mark_daily_update_check_success(&app_handle)
            {
                warn!("failed to persist last_update_checked_date_utc: {err}");
            }
            let _ = app_handle.emit(UPDATE_AVAILABLE_EVENT, false);
            info!("tauri updater: no update available");
        }
        Err(err) => {
            warn!("tauri updater check failed: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{has_detailed_update_note, should_run_update_check, UPDATE_CHECK_MIN_INTERVAL_MS};

    #[test]
    fn recognizes_multiline_release_notes_only() {
        assert!(!has_detailed_update_note("Single line"));
        assert!(has_detailed_update_note("Header\n- Fix bug"));
    }

    #[test]
    fn reruns_check_when_version_changes_or_interval_elapses() {
        let base_ms = 1_700_000_000_000;
        assert!(should_run_update_check(
            None,
            None,
            "1.1.31",
            base_ms,
            UPDATE_CHECK_MIN_INTERVAL_MS
        ));
        assert!(should_run_update_check(
            Some(base_ms),
            Some("1.1.36"),
            "1.1.31",
            base_ms + 1_000,
            UPDATE_CHECK_MIN_INTERVAL_MS
        ));
        assert!(!should_run_update_check(
            Some(base_ms),
            Some("1.1.31"),
            "1.1.31",
            base_ms + UPDATE_CHECK_MIN_INTERVAL_MS - 1,
            UPDATE_CHECK_MIN_INTERVAL_MS
        ));
        assert!(should_run_update_check(
            Some(base_ms),
            Some("1.1.31"),
            "1.1.31",
            base_ms + UPDATE_CHECK_MIN_INTERVAL_MS,
            UPDATE_CHECK_MIN_INTERVAL_MS
        ));
        assert!(should_run_update_check(
            Some(base_ms + 10_000),
            Some("1.1.31"),
            "1.1.31",
            base_ms,
            UPDATE_CHECK_MIN_INTERVAL_MS
        ));
    }
}
