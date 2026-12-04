use serde::Serialize;

use super::adjacency::{is_media_path, normalize_dlna_object_id, sorted_file_entries};
use super::key::{
    create_dlna_playback_key, create_smb_playback_key, create_webdav_playback_key,
    parse_playback_source, path_parent, path_stem, resolve_local_media_path,
    PlaybackSource,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderMediaFileResult {
    playback_key: String,
    title: String,
    file_name: String,
}

impl FolderMediaFileResult {
    fn new(playback_key: String, file_name: String) -> Self {
        let title = path_stem(&file_name);
        Self {
            playback_key,
            title,
            file_name,
        }
    }
}

/// Builds a key that orders names numerically (`Ep 2` before `Ep 10`).
fn natural_sort_key(value: &str) -> String {
    fn flush_digits(digits: &mut String, key: &mut String) {
        if digits.is_empty() {
            return;
        }
        let trimmed = digits.trim_start_matches('0');
        let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
        key.push('\u{0}');
        key.push_str(&format!("{:09}", trimmed.len()));
        key.push_str(trimmed);
        digits.clear();
    }

    let mut key = String::with_capacity(value.len() * 2);
    let mut digits = String::new();
    for character in value.to_lowercase().chars() {
        if character.is_ascii_digit() {
            digits.push(character);
            continue;
        }
        flush_digits(&mut digits, &mut key);
        key.push(character);
    }
    flush_digits(&mut digits, &mut key);
    key
}

fn sort_files(files: &mut [FolderMediaFileResult]) {
    files.sort_by_cached_key(|file| natural_sort_key(&file.file_name));
}

fn local_folder_files(path: &str) -> Vec<FolderMediaFileResult> {
    let Some(local_path) = resolve_local_media_path(path) else {
        return Vec::new();
    };
    if !local_path.is_file() {
        return Vec::new();
    }
    let Some(parent) = local_path.parent() else {
        return Vec::new();
    };
    let mut files = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|entry_path| {
            entry_path.is_file() && is_media_path(&entry_path.to_string_lossy())
        })
        .filter_map(|entry_path| {
            let file_name = entry_path.file_name()?.to_string_lossy().into_owned();
            Some(FolderMediaFileResult::new(
                entry_path.to_string_lossy().into_owned(),
                file_name,
            ))
        })
        .collect::<Vec<_>>();
    sort_files(&mut files);
    files
}

async fn network_folder_files(
    app: &tauri::AppHandle,
    connection_id: &str,
    protocol: crate::network::service::BrowseProtocol,
    parent_path: &str,
) -> Result<Vec<FolderMediaFileResult>, String> {
    let connection =
        crate::store::network_connection_store::find_network_connection(app, connection_id)?;
    let result =
        crate::network::service::browse_connection(app, &connection, parent_path, protocol).await?;
    let mut files = sorted_file_entries(result.entries, protocol)
        .into_iter()
        .filter_map(|entry| {
            let file_name = if entry.name.trim().is_empty() {
                super::key::path_file_name(&entry.path)
            } else {
                entry.name.clone()
            };
            if file_name.trim().is_empty() {
                return None;
            }
            let playback_key = match protocol {
                crate::network::service::BrowseProtocol::Webdav => {
                    create_webdav_playback_key(connection_id, &entry.path)
                }
                crate::network::service::BrowseProtocol::Dlna => {
                    create_dlna_playback_key(connection_id, &entry.path, Some(parent_path))
                }
                crate::network::service::BrowseProtocol::Smb => {
                    create_smb_playback_key(connection_id, &entry.path)
                }
            };
            Some(FolderMediaFileResult::new(playback_key, file_name))
        })
        .collect::<Vec<_>>();
    sort_files(&mut files);
    Ok(files)
}

/// Lists every playable media file in the parent folder of the given playback
/// source, across local files and WebDAV / DLNA / SMB connections.
pub(crate) async fn list_folder(
    app: &tauri::AppHandle,
    playback_key: &str,
) -> Result<Vec<FolderMediaFileResult>, String> {
    match parse_playback_source(playback_key) {
        PlaybackSource::Local { path } => Ok(local_folder_files(&path)),
        PlaybackSource::Webdav {
            connection_id,
            file_path,
        } => {
            let Some(parent_path) = path_parent(&file_path) else {
                return Ok(Vec::new());
            };
            network_folder_files(
                app,
                &connection_id,
                crate::network::service::BrowseProtocol::Webdav,
                &parent_path,
            )
            .await
        }
        PlaybackSource::Dlna {
            connection_id,
            parent_path,
            ..
        } => {
            let Some(parent_path) = parent_path else {
                return Ok(Vec::new());
            };
            let parent_path = normalize_dlna_object_id(&parent_path);
            network_folder_files(
                app,
                &connection_id,
                crate::network::service::BrowseProtocol::Dlna,
                &parent_path,
            )
            .await
        }
        PlaybackSource::Smb {
            connection_id: Some(connection_id),
            file_path: Some(file_path),
        } => {
            let Some(parent_path) = path_parent(&file_path) else {
                return Ok(Vec::new());
            };
            network_folder_files(
                app,
                &connection_id,
                crate::network::service::BrowseProtocol::Smb,
                &parent_path,
            )
            .await
        }
        PlaybackSource::Smb { .. } | PlaybackSource::DirectSmbUrl => Ok(Vec::new()),
    }
}

#[tauri::command]
pub(crate) async fn list_playback_source_folder(
    app: tauri::AppHandle,
    playback_key: String,
) -> Result<Vec<FolderMediaFileResult>, String> {
    list_folder(&app, &playback_key).await
}
