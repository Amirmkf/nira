use log::{info, warn};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const UPDATE_AVAILABLE_EVENT: &str = "nira-update-available";
const UPDATE_NOTE_PROMPT_EVENT: &str = "nira-update-note-prompt";
static HAS_AVAILABLE_UPDATE: AtomicBool = AtomicBool::new(false);
static UPDATE_NOTE_PROMPT_LOCK: Mutex<()> = Mutex::new(());
static PENDING_UPDATE_NOTE_PROMPT: Mutex<Option<UpdateNotePrompt>> = Mutex::new(None);
const UPDATE_NOTE_PROMPTED_VERSION_KEY: &str = "update_note_prompted_version_v1";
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

#[tauri::command]
pub(crate) fn has_available_update() -> bool {
    HAS_AVAILABLE_UPDATE.load(Ordering::Relaxed)
}

#[tauri::command]
pub(crate) fn should_use_embedded_update_install() -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        true
    }

    #[cfg(target_os = "windows")]
    {
        is_windows_setup_install()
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

fn run_daily_update_check(app_handle: &tauri::AppHandle) {
    match crate::store::installation_store::mark_daily_update_check(app_handle) {
        Ok(result) if result.should_run => {
            #[cfg(desktop)]
            {
                set_update_available_state(false);
                let app_handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_tauri_updater_check(app_handle).await;
                });
            }
        }
        Ok(_) => {}
        Err(err) => {
            warn!("mark_daily_update_check failed: {err}");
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
    run_daily_update_check(&app_handle);
}

#[cfg(target_os = "macos")]
pub(crate) fn check_update_now(app_handle: tauri::AppHandle) {
    set_update_available_state(false);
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
    use super::has_detailed_update_note;

    #[test]
    fn recognizes_multiline_release_notes_only() {
        assert!(!has_detailed_update_note("Single line"));
        assert!(has_detailed_update_note("Header\n- Fix bug"));
    }
}
