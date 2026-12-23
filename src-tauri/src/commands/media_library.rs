use crate::media_extensions::playable_media_kind;
use crate::network::service::{browse_connection, protocol_from_connection, BrowseProtocol};
use crate::store::media_db;
use crate::store::media_library_store::{
    self, MediaLibraryItemRecord, MediaLocationRecord, NewMediaLocationInput, ScannedMediaItem,
    UpdateMediaLocationInput,
};
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use tauri::Emitter;

const MEDIA_LIBRARY_SCAN_PROGRESS_EVENT: &str = "media-library-scan-progress";
const MAX_LOCAL_SCAN_DEPTH: usize = 24;
const MAX_NETWORK_SCAN_DEPTH: usize = 16;
const MAX_ITEMS_PER_LOCATION: usize = 10_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaLibraryScanProgress {
    pub location_id: String,
    pub status: String,
    pub scanned_folders: usize,
    pub found_items: usize,
    pub error: Option<String>,
}

fn emit_scan_progress(
    app: &tauri::AppHandle,
    location_id: &str,
    status: &str,
    scanned_folders: usize,
    found_items: usize,
    error: Option<String>,
) {
    let payload = MediaLibraryScanProgress {
        location_id: location_id.to_string(),
        status: status.to_string(),
        scanned_folders,
        found_items,
        error,
    };
    let _ = app.emit(MEDIA_LIBRARY_SCAN_PROGRESS_EVENT, payload);
}

fn title_from_file_name(file_name: &str) -> String {
    let trimmed = file_name.trim();
    if trimmed.is_empty() {
        return "Media".to_string();
    }
    Path::new(trimmed)
    .file_stem()
    .and_then(|stem| stem.to_str())
    .map(str::trim)
    .filter(|stem| !stem.is_empty())
    .map(ToString::to_string)
    .unwrap_or_else(|| trimmed.to_string())
}

fn file_name_from_any_path(raw: &str) -> String {
    let without_query = raw.split(['?', '#']).next().unwrap_or(raw);
    let candidate = without_query
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(without_query)
        .trim();
    if candidate.is_empty() {
        raw.trim().to_string()
    } else {
        candidate.to_string()
    }
}

fn extension_from_any_path(raw: &str) -> String {
    let without_query = raw.split(['?', '#']).next().unwrap_or(raw);
    Path::new(without_query)
    .extension()
    .and_then(|ext| ext.to_str())
    .map(|ext| ext.trim().to_ascii_lowercase())
    .unwrap_or_default()
}

fn modified_millis_from_metadata(metadata: &std::fs::Metadata) -> Option<i64> {
    metadata
    .modified()
    .ok()
    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
    .and_then(|duration| i64::try_from(duration.as_millis()).ok())
}

fn parse_network_timestamp(value: Option<&str>) -> Option<i64> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(raw) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(secs) = raw.parse::<i64>() {
        return if secs > 10_000_000_000 {
            Some(secs)
        } else {
            Some(secs * 1000)
        };
    }
    None
}

fn is_hidden_or_ignored_dir_name(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("@eaDir")
}

fn join_relative_folder(parent: &str, segment: &str) -> String {
    let clean_segment = segment.trim().trim_matches(['/', '\\']);
    if clean_segment.is_empty() {
        return parent.to_string();
    }
    if parent.is_empty() {
        clean_segment.to_string()
    } else {
        format!("{parent}/{clean_segment}")
    }
}

fn scan_local_directory_blocking(
    app: &tauri::AppHandle,
    location: &MediaLocationRecord,
    root: &Path,
) -> Result<Vec<ScannedMediaItem>, String> {
    if !root.exists() {
        return Err(format!("Folder does not exist: {}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("Path is not a folder: {}", root.display()));
    }

    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    let mut stack: Vec<(PathBuf, String, usize)> = Vec::new();
    stack.push((root.to_path_buf(), String::new(), 0));

    let mut items: Vec<ScannedMediaItem> = Vec::new();
    let mut scanned_folders: usize = 0;

    while let Some((dir_path, relative_folder, depth)) = stack.pop() {
        let canonical = std::fs::canonicalize(&dir_path).unwrap_or_else(|_| dir_path.clone());
        if !visited_dirs.insert(canonical) {
            continue;
        }
        scanned_folders += 1;

        let Ok(entries) = std::fs::read_dir(&dir_path) else {
            continue;
        };

        let mut subdir_batch: Vec<(PathBuf, String, usize)> = Vec::new();
        for entry in entries.flatten() {
            if items.len() >= MAX_ITEMS_PER_LOCATION {
                break;
            }
            let file_name_os = entry.file_name();
            let file_name = file_name_os.to_string_lossy().into_owned();
            if is_hidden_or_ignored_dir_name(&file_name) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let entry_path = entry.path();
            if file_type.is_dir() {
                if location.recursive && depth < MAX_LOCAL_SCAN_DEPTH {
                    let next_relative = join_relative_folder(&relative_folder, &file_name);
                    subdir_batch.push((entry_path, next_relative, depth + 1));
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let ext = entry_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let Some(media_kind) = playable_media_kind(&ext) else {
                continue;
            };
            let metadata = entry.metadata().ok();
            let size_bytes = metadata
                .as_ref()
                .and_then(|meta| i64::try_from(meta.len()).ok());
            let modified_at = metadata.as_ref().and_then(modified_millis_from_metadata);
            let full_path = entry_path.to_string_lossy().into_owned();
            items.push(ScannedMediaItem {
                playback_key: full_path.clone(),
                display_path: full_path,
                title: title_from_file_name(&file_name),
                file_name,
                relative_folder: relative_folder.clone(),
                extension: ext,
                media_kind: media_kind.to_string(),
                size_bytes,
                modified_at,
            });
        }

        subdir_batch.reverse();
        stack.extend(subdir_batch);

        if scanned_folders == 1 || scanned_folders % 8 == 0 {
            emit_scan_progress(
                app,
                &location.id,
                "scanning",
                scanned_folders,
                items.len(),
                None,
            );
        }

        if items.len() >= MAX_ITEMS_PER_LOCATION {
            break;
        }
    }

    Ok(items)
}

fn parse_pls_entries(content: &str, base_dir: Option<&Path>, base_url: Option<&url::Url>) -> Vec<(String, Option<String>)> {
    use std::collections::BTreeMap;
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut titles: BTreeMap<String, String> = BTreeMap::new();

    for line in content.lines() {
        let trimmed = line.trim();
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let value_trimmed = value.trim();
        if value_trimmed.is_empty() {
            continue;
        }
        if let Some(index) = key_lower.strip_prefix("file") {
            files.insert(index.to_string(), value_trimmed.to_string());
        } else if let Some(index) = key_lower.strip_prefix("title") {
            titles.insert(index.to_string(), value_trimmed.to_string());
        }
    }

    files
    .into_iter()
    .filter_map(|(index, raw_path)| {
        let resolved = if url::Url::parse(&raw_path).is_ok() || Path::new(&raw_path).is_absolute() {
            raw_path
        } else if let Some(dir) = base_dir {
            dir.join(&raw_path).to_string_lossy().into_owned()
        } else if let Some(remote) = base_url {
            remote.join(&raw_path).map(|u| u.to_string()).unwrap_or(raw_path)
        } else {
            raw_path
        };
        let title = titles.get(&index).cloned();
        if resolved.trim().is_empty() {
            None
        } else {
            Some((resolved, title))
        }
    })
    .collect()
}

fn scan_custom_path_blocking(
    app: &tauri::AppHandle,
    location: &MediaLocationRecord,
) -> Result<Vec<ScannedMediaItem>, String> {
    let raw = location.path_or_url.trim();
    if raw.is_empty() {
        return Err("Custom path or playlist is empty".to_string());
    }

    if let Some(playlist_id) = raw.strip_prefix("playlist:") {
        let playlist_id = playlist_id.trim();
        if playlist_id.is_empty() {
            return Err("Invalid saved playlist reference".to_string());
        }
        let conn = media_db::open_db(app)?;
        let mut stmt = conn
            .prepare(
                "SELECT path, title, added_at
                 FROM playlist_entries
                 WHERE playlist_id = ?1
                 ORDER BY order_index ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![playlist_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut items = Vec::new();
        for row in rows {
            let (entry_path, title, added_at) = row.map_err(|e| e.to_string())?;
            let file_name = file_name_from_any_path(&entry_path);
            let ext = extension_from_any_path(&entry_path);
            let media_kind = playable_media_kind(&ext).unwrap_or("stream").to_string();
            let resolved_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| title_from_file_name(&file_name));
            items.push(ScannedMediaItem {
                playback_key: entry_path.clone(),
                display_path: entry_path,
                title: resolved_title,
                file_name,
                relative_folder: String::new(),
                extension: ext,
                media_kind,
                size_bytes: None,
                modified_at: Some(added_at),
            });
        }
        return Ok(items);
    }

    if let Ok(parsed_url) = url::Url::parse(raw) {
        let scheme = parsed_url.scheme().to_ascii_lowercase();
        let lower_path = parsed_url.path().to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https") && lower_path.ends_with(".pls") {
            crate::network::tls::ensure_rustls_crypto_provider();
            let client = crate::network::proxy::configure_blocking_client_builder(
                app,
                reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)),
            )?
                .build()
                .map_err(|e| e.to_string())?;
            let response = client.get(parsed_url.clone()).send().map_err(|e| e.to_string())?;
            if !response.status().is_success() {
                return Err(format!("Playlist request failed: {}", response.status()));
            }
            let content = response.text().map_err(|e| e.to_string())?;
            let parsed_entries = parse_pls_entries(&content, None, Some(&parsed_url));
            return Ok(parsed_entries
                      .into_iter()
                      .map(|(entry_path, title)| {
                          let file_name = file_name_from_any_path(&entry_path);
                          let ext = extension_from_any_path(&entry_path);
                          let media_kind = playable_media_kind(&ext).unwrap_or("stream").to_string();
                          ScannedMediaItem {
                              playback_key: entry_path.clone(),
                              display_path: entry_path,
                              title: title
                              .filter(|s| !s.trim().is_empty())
                              .unwrap_or_else(|| title_from_file_name(&file_name)),
                              file_name,
                              relative_folder: String::new(),
                              extension: ext,
                              media_kind,
                              size_bytes: None,
                              modified_at: None,
                          }
                      })
                      .collect());
        }

        if matches!(scheme.as_str(), "http" | "https")
            && (lower_path.ends_with(".m3u") || lower_path.ends_with(".m3u8"))
        {
            if let Ok(parsed) = crate::commands::playback::parse_playlist_source_inner(app, raw) {
                if !parsed.metadata.has_hls_tags && !parsed.entries.is_empty() {
                    return Ok(parsed
                              .entries
                              .into_iter()
                              .take(MAX_ITEMS_PER_LOCATION)
                              .map(|entry| {
                                  let file_name = file_name_from_any_path(&entry.path);
                                  let ext = extension_from_any_path(&entry.path);
                                  let media_kind = playable_media_kind(&ext).unwrap_or("stream").to_string();
                                  ScannedMediaItem {
                                      playback_key: entry.path.clone(),
                                      display_path: entry.path,
                                      title: entry
                                      .title
                                      .filter(|s| !s.trim().is_empty())
                                      .unwrap_or_else(|| title_from_file_name(&file_name)),
                                      file_name,
                                      relative_folder: String::new(),
                                      extension: ext,
                                      media_kind,
                                      size_bytes: None,
                                      modified_at: None,
                                  }
                              })
                              .collect());
                }
            }
        }

        let file_name = file_name_from_any_path(raw);
        let ext = extension_from_any_path(raw);
        let media_kind = playable_media_kind(&ext).unwrap_or("stream").to_string();
        return Ok(vec![ScannedMediaItem {
            playback_key: raw.to_string(),
            display_path: raw.to_string(),
            title: location.label.clone(),
            file_name,
            relative_folder: String::new(),
            extension: ext,
            media_kind,
            size_bytes: None,
            modified_at: None,
        }]);
    }

    let path = PathBuf::from(raw);
    if path.is_dir() {
        return scan_local_directory_blocking(app, location, &path);
    }
    if !path.is_file() {
        return Err(format!("Path does not exist: {}", path.display()));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "pls" {
        let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let base_dir = path.parent();
        let parsed_entries = parse_pls_entries(&content, base_dir, None);
        return Ok(parsed_entries
                  .into_iter()
                  .take(MAX_ITEMS_PER_LOCATION)
                  .map(|(entry_path, title)| {
                      let file_name = file_name_from_any_path(&entry_path);
                      let entry_ext = extension_from_any_path(&entry_path);
                      let media_kind = playable_media_kind(&entry_ext).unwrap_or("stream").to_string();
                      ScannedMediaItem {
                          playback_key: entry_path.clone(),
                          display_path: entry_path,
                          title: title
                          .filter(|s| !s.trim().is_empty())
                          .unwrap_or_else(|| title_from_file_name(&file_name)),
                          file_name,
                          relative_folder: String::new(),
                          extension: entry_ext,
                          media_kind,
                          size_bytes: None,
                          modified_at: None,
                      }
                  })
                  .collect());
    }
    if ext == "m3u" || ext == "m3u8" {
        let parsed = crate::commands::playback::parse_playlist_source_inner(app, raw)?;
        return Ok(parsed
                  .entries
                  .into_iter()
                  .take(MAX_ITEMS_PER_LOCATION)
                  .map(|entry| {
                      let file_name = file_name_from_any_path(&entry.path);
                      let entry_ext = extension_from_any_path(&entry.path);
                      let media_kind = playable_media_kind(&entry_ext).unwrap_or("stream").to_string();
                      ScannedMediaItem {
                          playback_key: entry.path.clone(),
                          display_path: entry.path,
                          title: entry
                          .title
                          .filter(|s| !s.trim().is_empty())
                          .unwrap_or_else(|| title_from_file_name(&file_name)),
                          file_name,
                          relative_folder: String::new(),
                          extension: entry_ext,
                          media_kind,
                          size_bytes: None,
                          modified_at: None,
                      }
                  })
                  .collect());
    }

    let Some(media_kind) = playable_media_kind(&ext) else {
        return Err(format!("Unsupported media or playlist file: {}", path.display()));
    };
    let metadata = std::fs::metadata(&path).ok();
    let size_bytes = metadata
        .as_ref()
        .and_then(|meta| i64::try_from(meta.len()).ok());
    let modified_at = metadata.as_ref().and_then(modified_millis_from_metadata);
    let file_name = file_name_from_any_path(raw);
    Ok(vec![ScannedMediaItem {
        playback_key: raw.to_string(),
        display_path: raw.to_string(),
        title: title_from_file_name(&file_name),
        file_name,
        relative_folder: String::new(),
        extension: ext,
        media_kind: media_kind.to_string(),
        size_bytes,
        modified_at,
    }])
}

fn initial_network_browse_path(
    protocol: BrowseProtocol,
    default_path: &str,
    subpath: Option<&str>,
) -> String {
    let raw = subpath
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_path.trim());

    match protocol {
        BrowseProtocol::Dlna => {
            let trimmed = raw.trim_start_matches('/');
            if trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            }
        }
        BrowseProtocol::Webdav | BrowseProtocol::Smb => {
            if raw.is_empty() {
                "/".to_string()
            } else if raw.starts_with('/') {
                raw.to_string()
            } else {
                format!("/{raw}")
            }
        }
    }
}

async fn scan_network_share(
    app: &tauri::AppHandle,
    location: &MediaLocationRecord,
) -> Result<Vec<ScannedMediaItem>, String> {
    let connection_id = location
        .connection_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing network connection ID".to_string())?;
    let connection =
        crate::store::network_connection_store::find_network_connection(app, connection_id)?;
    let protocol = protocol_from_connection(&connection)?;
    let start_path = initial_network_browse_path(
        protocol,
        &connection.default_path,
        location.subpath.as_deref(),
    );

    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, String, usize)> = VecDeque::new();
    queue.push_back((start_path, String::new(), 0));

    let mut items: Vec<ScannedMediaItem> = Vec::new();
    let mut scanned_folders: usize = 0;

    while let Some((current_path, relative_folder, depth)) = queue.pop_front() {
        if !visited_dirs.insert(current_path.clone()) {
            continue;
        }
        scanned_folders += 1;

        let browse_result = browse_connection(app, &connection, &current_path, protocol).await?;
        for entry in browse_result.entries {
            if items.len() >= MAX_ITEMS_PER_LOCATION {
                break;
            }
            if entry.entry_type == "dir" {
                if is_hidden_or_ignored_dir_name(&entry.name) {
                    continue;
                }
                if location.recursive && depth < MAX_NETWORK_SCAN_DEPTH {
                    let next_relative = join_relative_folder(&relative_folder, &entry.name);
                    queue.push_back((entry.path, next_relative, depth + 1));
                }
                continue;
            }

            let Some(playback_key) = entry.playback_key.filter(|k| !k.trim().is_empty()) else {
                continue;
            };
            let ext = extension_from_any_path(&entry.path)
                .trim()
                .to_string();
            let resolved_ext = if ext.is_empty() {
                extension_from_any_path(&entry.name)
            } else {
                ext
            };
            let media_kind = if !resolved_ext.is_empty() {
                let Some(kind) = playable_media_kind(&resolved_ext) else {
                    continue;
                };
                kind.to_string()
            } else if protocol == BrowseProtocol::Dlna {
                "video".to_string()
            } else {
                continue;
            };

            let display_path = if protocol == BrowseProtocol::Dlna {
                if relative_folder.is_empty() {
                    format!("{}/{}", connection.label, entry.name)
                } else {
                    format!("{}/{relative_folder}/{}", connection.label, entry.name)
                }
            } else {
                format!("{}{}", connection.label, entry.path)
            };

            items.push(ScannedMediaItem {
                playback_key,
                display_path,
                title: title_from_file_name(&entry.name),
                file_name: entry.name,
                relative_folder: relative_folder.clone(),
                extension: resolved_ext,
                media_kind,
                size_bytes: entry.size.and_then(|s| i64::try_from(s).ok()),
                modified_at: parse_network_timestamp(entry.modified_at.as_deref()),
            });
        }

        emit_scan_progress(
            app,
            &location.id,
            "scanning",
            scanned_folders,
            items.len(),
            None,
        );

        if items.len() >= MAX_ITEMS_PER_LOCATION {
            break;
        }
    }

    Ok(items)
}

async fn scan_single_location(
    app: &tauri::AppHandle,
    location: &MediaLocationRecord,
) -> Result<MediaLocationRecord, String> {
    emit_scan_progress(app, &location.id, "scanning", 0, 0, None);

    let scan_result: Result<Vec<ScannedMediaItem>, String> = match location.source_type.as_str() {
        "local_folder" => {
            let app_clone = app.clone();
            let loc_clone = location.clone();
            tokio::task::spawn_blocking(move || {
                scan_local_directory_blocking(
                    &app_clone,
                    &loc_clone,
                    Path::new(&loc_clone.path_or_url),
                )
            })
            .await
            .map_err(|e| e.to_string())?
        }
        "custom_path" => {
            let app_clone = app.clone();
            let loc_clone = location.clone();
            tokio::task::spawn_blocking(move || scan_custom_path_blocking(&app_clone, &loc_clone))
            .await
            .map_err(|e| e.to_string())?
        }
        "network_share" => scan_network_share(app, location).await,
        other => Err(format!("Unsupported media location source type: {other}")),
    };

    match scan_result {
        Ok(items) => {
            let count = items.len();
            let updated = media_library_store::replace_location_items(
                app,
                &location.id,
                &location.source_type,
                items,
                media_db::now_millis(),
            )?;
            emit_scan_progress(app, &location.id, "completed", 1, count, None);
            Ok(updated)
        }
        Err(error) => {
            let updated = media_library_store::mark_location_scan_error(app, &location.id, &error)?;
            emit_scan_progress(app, &location.id, "error", 0, 0, Some(error));
            Ok(updated)
        }
    }
}

#[tauri::command]
pub(crate) fn list_media_locations(
    app: tauri::AppHandle,
) -> Result<Vec<MediaLocationRecord>, String> {
    media_library_store::list_media_locations(&app)
}

#[tauri::command]
pub(crate) fn add_media_location(
    app: tauri::AppHandle,
    input: NewMediaLocationInput,
) -> Result<MediaLocationRecord, String> {
    media_library_store::add_media_location(&app, input)
}

#[tauri::command]
pub(crate) fn update_media_location(
    app: tauri::AppHandle,
    input: UpdateMediaLocationInput,
) -> Result<MediaLocationRecord, String> {
    media_library_store::update_media_location(&app, input)
}

#[tauri::command]
pub(crate) fn remove_media_location(
    app: tauri::AppHandle,
    location_id: String,
) -> Result<(), String> {
    media_library_store::remove_media_location(&app, &location_id)
}

#[tauri::command]
pub(crate) fn list_media_library_items(
    app: tauri::AppHandle,
) -> Result<Vec<MediaLibraryItemRecord>, String> {
    media_library_store::list_media_library_items(&app)
}

#[tauri::command]
pub(crate) async fn scan_media_location(
    app: tauri::AppHandle,
    location_id: String,
) -> Result<MediaLocationRecord, String> {
    let location = media_library_store::get_media_location(&app, location_id.trim())?
        .ok_or_else(|| format!("Media location not found: {location_id}"))?;
    scan_single_location(&app, &location).await
}

#[tauri::command]
pub(crate) async fn scan_all_media_locations(
    app: tauri::AppHandle,
) -> Result<Vec<MediaLocationRecord>, String> {
    let locations = media_library_store::list_media_locations(&app)?;
    let mut results = Vec::with_capacity(locations.len());
    for location in locations {
        if !location.enabled {
            results.push(location);
            continue;
        }
        results.push(scan_single_location(&app, &location).await?);
    }
    Ok(results)
}

#[tauri::command]
pub(crate) fn filter_directory_paths(paths: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut dirs = Vec::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = Path::new(trimmed);
        if path.is_dir() && seen.insert(trimmed.to_string()) {
            dirs.push(trimmed.to_string());
        }
    }
    dirs
}

const MAX_THUMBNAIL_KEY_LEN: usize = 4096;
const MAX_CACHED_THUMBNAIL_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CONCURRENT_THUMBNAIL_JOBS: usize = 3;
const LOCAL_THUMBNAIL_TIMEOUT_SECS: u64 = 8;
const NETWORK_THUMBNAIL_TIMEOUT_SECS: u64 = 12;

fn thumbnail_extraction_semaphore() -> &'static std::sync::Arc<tokio::sync::Semaphore> {
    static SEMAPHORE: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> =
        std::sync::OnceLock::new();
    SEMAPHORE.get_or_init(|| {
        std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_THUMBNAIL_JOBS))
    })
}

fn fnv1a_64(seed: u64, parts: &[&[u8]]) -> u64 {
    const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
    let mut hash = seed;
    for part in parts {
        for &byte in *part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    hash
}

fn compute_thumbnail_cache_file_name(playback_key: &str, modified_at: Option<i64>) -> String {
    let modified_bytes = modified_at.unwrap_or(-1).to_le_bytes();
    let sep = [0xFFu8];
    let hi = fnv1a_64(
        0xCBF2_9CE4_8422_2325,
        &[playback_key.as_bytes(), &sep, &modified_bytes],
    );
    let lo = fnv1a_64(
        0xAF63_BD4C_8601_B7DF,
        &[&modified_bytes, &sep, playback_key.as_bytes()],
    );
    format!("thumb_{hi:016x}{lo:016x}.png")
}

fn has_expected_image_magic(bytes: &[u8], mime: &str) -> bool {
    match mime {
        "image/png" => bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8]),
        _ => false,
    }
}

fn read_cached_thumbnail_data_url(
    thumbnails_dir: &Path,
    file_name: &str,
    mime: &str,
) -> Option<String> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return None;
    }
    let canonical_dir = std::fs::canonicalize(thumbnails_dir).ok()?;
    let candidate = canonical_dir.join(file_name);
    let meta = std::fs::symlink_metadata(&candidate).ok()?;
    if meta.file_type().is_symlink()
        || !meta.is_file()
        || meta.len() == 0
        || meta.len() > MAX_CACHED_THUMBNAIL_BYTES
    {
        return None;
    }
    let canonical_file = std::fs::canonicalize(&candidate).ok()?;
    if canonical_file.parent() != Some(canonical_dir.as_path()) {
        return None;
    }
    let bytes = std::fs::read(&canonical_file).ok()?;
    if bytes.is_empty()
        || (bytes.len() as u64) > MAX_CACHED_THUMBNAIL_BYTES
        || !has_expected_image_magic(&bytes, mime)
    {
        return None;
    }
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn write_cached_thumbnail_file(
    thumbnails_dir: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    if bytes.is_empty() || (bytes.len() as u64) > MAX_CACHED_THUMBNAIL_BYTES {
        return Err("Thumbnail size exceeds cache bounds".to_string());
    }
    let canonical_dir = std::fs::canonicalize(thumbnails_dir).map_err(|e| e.to_string())?;
    let target = canonical_dir.join(file_name);
    let tmp_name = format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4().simple());
    let tmp_path = canonical_dir.join(tmp_name);
    if let Err(err) = std::fs::write(&tmp_path, bytes) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    if let Err(err) = std::fs::rename(&tmp_path, &target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    Ok(())
}

fn is_safe_thumbnail_http_url(raw: &str, allow_loopback: bool) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    match parsed.host() {
        Some(url::Host::Domain(domain)) => {
            let lower = domain.trim().to_ascii_lowercase();
            if lower.is_empty()
                || lower == "metadata.google.internal"
                || lower == "metadata.goog"
                || (!allow_loopback && lower == "localhost")
            {
                return false;
            }
            true
        }
        Some(url::Host::Ipv4(ip)) => {
            !ip.is_unspecified()
            && !ip.is_link_local()
            && (allow_loopback || !ip.is_loopback())
        }
        Some(url::Host::Ipv6(ip)) => {
            let segments = ip.segments();
            let is_unique_link_local = (segments[0] & 0xFFC0) == 0xFE80;
            let mapped_v4_restricted = ip.to_ipv4_mapped().is_some_and(|v4| {
                v4.is_unspecified() || v4.is_link_local() || (!allow_loopback && v4.is_loopback())
            });
            !ip.is_unspecified()
            && !is_unique_link_local
            && !mapped_v4_restricted
            && (allow_loopback || !ip.is_loopback())
        }
        None => false,
    }
}

async fn resolve_thumbnail_source(
    app: &tauri::AppHandle,
    playback_key: &str,
) -> Result<Option<(crate::ffmpeg::thumbnail::ThumbnailSource, bool)>, String> {
    use crate::ffmpeg::thumbnail::ThumbnailSource;
    use crate::playback_source::resolve::{self as playback_resolve, ResolvedPlaybackSourceResult};

    match playback_resolve::resolve(app, playback_key).await? {
        ResolvedPlaybackSourceResult::Local { file_path, .. } => {
            let Some(local_path) = crate::playback_source::resolve_local_media_path(&file_path)
                else {
                    return Ok(None);
                };
            if local_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
            {
                return Ok(None);
            }
            Ok(Some((ThumbnailSource::File(local_path), false)))
        }
        ResolvedPlaybackSourceResult::Webdav {
            connection_id,
            file_path,
            ..
        } => {
            let mut connection = crate::store::network_connection_store::find_network_connection(
                app,
                &connection_id,
            )?;
            let base_url = url::Url::parse(&crate::network::protocols::normalize_http_base_url(
                &connection.base_url,
            ))
                .map_err(|error| format!("Invalid WebDAV URL: {error}"))?;
            connection =
                crate::network::tls::ensure_connection_certificate(app, &connection, &base_url)
                .await?;
            let playback_url = crate::network::service::resolve_network_playback_url(
                &connection,
                Some("webdav"),
                &file_path,
            )?;
            if !is_safe_thumbnail_http_url(&playback_url, false) {
                return Ok(None);
            }
            let username = connection.username.trim();
            let options = crate::media_gateway::HttpSourceOptions {
                basic_auth: (!username.is_empty()).then(|| (username.to_owned(), connection.password)),
                tls_certificate: connection.tls_certificate_der,
                ..Default::default()
            };
            let Some(loopback_url) = crate::mpv::rewrite_webdav_stream_url(&playback_url, options) else {
                return Ok(None);
            };
            let avio = crate::media_gateway::create_ffmpeg_avio_input(
                app.clone(),
                &loopback_url,
                &[],
                None,
                crate::media_gateway::new_download_speed_meter(),
            )?;
            Ok(Some((ThumbnailSource::CustomAvio(avio), true)))
        }
        ResolvedPlaybackSourceResult::Smb {
            connection_id,
            file_path,
            ..
        } => {
            let connection = crate::store::network_connection_store::find_network_connection(
                app,
                &connection_id,
            )?;
            let playback_url = crate::network::service::resolve_network_playback_url(
                &connection,
                Some("smb"),
                &file_path,
            )?;
            let open_url = crate::network::protocols::smb::playback_open_url(&connection, &playback_url)?;
            let Some(loopback_url) = crate::media_gateway::create_loopback_smb_media_url(&open_url)
                else {
                    return Ok(None);
                };
            let avio = crate::media_gateway::create_ffmpeg_avio_input(
                app.clone(),
                &loopback_url,
                &[],
                None,
                crate::media_gateway::new_download_speed_meter(),
            )?;
            Ok(Some((ThumbnailSource::CustomAvio(avio), true)))
        }
        ResolvedPlaybackSourceResult::Dlna { resource_url, .. } => {
            if !is_safe_thumbnail_http_url(&resource_url, false) {
                return Ok(None);
            }
            let avio = crate::media_gateway::create_ffmpeg_avio_input(
                app.clone(),
                &resource_url,
                &[],
                None,
                crate::media_gateway::new_download_speed_meter(),
            )?;
            Ok(Some((ThumbnailSource::CustomAvio(avio), true)))
        }
        ResolvedPlaybackSourceResult::DirectSmb { .. } => Ok(None),
    }
}

#[tauri::command]
pub(crate) async fn get_media_thumbnail(
    app: tauri::AppHandle,
    playback_key: String,
    modified_at: Option<i64>,
    media_kind: Option<String>,
) -> Result<Option<String>, String> {
    let trimmed_key = playback_key.trim();
    if trimmed_key.is_empty()
        || trimmed_key.len() > MAX_THUMBNAIL_KEY_LEN
        || trimmed_key.bytes().any(|b| b == 0)
    {
        return Ok(None);
    }

    if matches!(
        media_kind.as_deref().map(str::trim),
        Some(kind) if kind.eq_ignore_ascii_case("audio")
    ) {
        return Ok(None);
    }

    let ext = extension_from_any_path(trimmed_key);
    if playable_media_kind(&ext) == Some("audio") || ext == "iso" {
        return Ok(None);
    }

    let thumbnails_dir = crate::store::storage_paths::thumbnails_dir(&app)?;
    let cache_file_name = compute_thumbnail_cache_file_name(trimmed_key, modified_at);

    if let Some(cached) = read_cached_thumbnail_data_url(&thumbnails_dir, &cache_file_name, "image/png") {
        return Ok(Some(cached));
    }

    let artwork_file_name = crate::build_artwork_file_name(trimmed_key);
    if let Some(artwork) =
        read_cached_thumbnail_data_url(&thumbnails_dir, &artwork_file_name, "image/jpeg")
    {
        return Ok(Some(artwork));
    }

    if matches!(
        media_kind.as_deref().map(str::trim),
        Some(kind) if kind.eq_ignore_ascii_case("stream")
    ) {
        return Ok(None);
    }

    let Ok(_permit) = thumbnail_extraction_semaphore().clone().acquire_owned().await else {
        return Ok(None);
    };

    if let Some(cached) = read_cached_thumbnail_data_url(&thumbnails_dir, &cache_file_name, "image/png") {
        return Ok(Some(cached));
    }

    let source_opt = match resolve_thumbnail_source(&app, trimmed_key).await {
        Ok(value) => value,
        Err(error) => {
            log::debug!("thumbnail source resolution skipped for {trimmed_key}: {error}");
            return Ok(None);
        }
    };
    let Some((source, is_network)) = source_opt else {
        return Ok(None);
    };

    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancelled_for_worker = cancelled.clone();
    let timeout_secs = if is_network {
        NETWORK_THUMBNAIL_TIMEOUT_SECS
    } else {
        LOCAL_THUMBNAIL_TIMEOUT_SECS
    };

    let worker = tauri::async_runtime::spawn_blocking(move || {
        crate::ffmpeg::thumbnail::extract_video_thumbnail_png(source, cancelled_for_worker)
    });

    let extracted = match tokio::time::timeout(Duration::from_secs(timeout_secs), worker).await {
        Ok(Ok(Ok(bytes))) => bytes,
        Ok(Ok(Err(error))) => {
            log::debug!("thumbnail extraction failed for {trimmed_key}: {error}");
            return Ok(None);
        }
        Ok(Err(join_error)) => {
            log::debug!("thumbnail worker join failed: {join_error}");
            return Ok(None);
        }
        Err(_) => {
            cancelled.store(true, std::sync::atomic::Ordering::Release);
            log::debug!("thumbnail extraction timed out after {timeout_secs}s");
            return Ok(None);
        }
    };

    if extracted.is_empty() || (extracted.len() as u64) > MAX_CACHED_THUMBNAIL_BYTES {
        return Ok(None);
    }

    if let Err(error) = write_cached_thumbnail_file(&thumbnails_dir, &cache_file_name, &extracted) {
        log::debug!("failed to cache extracted thumbnail: {error}");
    }

    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&extracted);
    Ok(Some(format!("data:image/png;base64,{encoded}")))
}

#[cfg(test)]
mod thumbnail_cache_tests {
    use super::{compute_thumbnail_cache_file_name, is_safe_thumbnail_http_url};

    #[test]
    fn thumbnail_cache_name_changes_with_key_or_modified_timestamp() {
        let a = compute_thumbnail_cache_file_name("/Movies/ep1.mkv", Some(100));
        let b = compute_thumbnail_cache_file_name("/Movies/ep1.mkv", Some(200));
        let c = compute_thumbnail_cache_file_name("/Movies/ep2.mkv", Some(100));
        assert!(a.starts_with("thumb_") && a.ends_with(".png"));
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(
            a,
            compute_thumbnail_cache_file_name("/Movies/ep1.mkv", Some(100))
        );
    }

    #[test]
    fn rejects_metadata_and_unspecified_thumbnail_urls() {
        assert!(!is_safe_thumbnail_http_url("http://169.254.169.254/latest", false));
        assert!(!is_safe_thumbnail_http_url("http://0.0.0.0/media.mkv", false));
        assert!(!is_safe_thumbnail_http_url("file:///etc/passwd", false));
        assert!(is_safe_thumbnail_http_url("http://192.168.1.25:8200/media/1.mp4", false));
    }
}
