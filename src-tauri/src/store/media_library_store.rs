use crate::store::media_db;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaLocationRecord {
    pub id: String,
    pub source_type: String,
    pub label: String,
    pub path_or_url: String,
    pub connection_id: Option<String>,
    pub subpath: Option<String>,
    pub recursive: bool,
    pub enabled: bool,
    pub last_scanned_at: Option<i64>,
    pub last_item_count: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaLibraryItemRecord {
    pub id: String,
    pub location_id: String,
    pub playback_key: String,
    pub display_path: String,
    pub title: String,
    pub file_name: String,
    pub relative_folder: String,
    pub extension: String,
    pub media_kind: String,
    pub source_type: String,
    pub size_bytes: Option<i64>,
    pub modified_at: Option<i64>,
    pub indexed_at: i64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMediaLocationInput {
    pub source_type: String,
    pub label: Option<String>,
    pub path_or_url: String,
    pub connection_id: Option<String>,
    pub subpath: Option<String>,
    pub recursive: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMediaLocationInput {
    pub id: String,
    pub label: Option<String>,
    pub path_or_url: Option<String>,
    pub subpath: Option<String>,
    pub recursive: Option<bool>,
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct ScannedMediaItem {
    pub playback_key: String,
    pub display_path: String,
    pub title: String,
    pub file_name: String,
    pub relative_folder: String,
    pub extension: String,
    pub media_kind: String,
    pub size_bytes: Option<i64>,
    pub modified_at: Option<i64>,
}

fn validate_source_type(source_type: &str) -> Result<String, String> {
    let normalized = source_type.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "local_folder" | "network_share" | "custom_path" => Ok(normalized),
        _ => Err(format!("Unsupported media location source type: {source_type}")),
    }
}

fn clean_optional_string(value: Option<String>) -> Option<String> {
    value
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
}

fn default_label_for_input(source_type: &str, path_or_url: &str, subpath: Option<&str>) -> String {
    if source_type == "network_share" {
        if let Some(sub) = subpath.map(str::trim).filter(|s| !s.is_empty() && *s != "/") {
            return sub.rsplit('/').next().unwrap_or(sub).to_string();
        }
    }
    let trimmed = path_or_url.trim().trim_end_matches(['/', '\\']);
    if trimmed.starts_with("playlist:") {
        return trimmed.trim_start_matches("playlist:").to_string();
    }
    if let Some(segment) = trimmed.rsplit(['/', '\\']).next().filter(|s| !s.is_empty()) {
        return segment.to_string();
    }
    if trimmed.is_empty() {
        "Media Location".to_string()
    } else {
        trimmed.to_string()
    }
}

fn map_location_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaLocationRecord> {
    Ok(MediaLocationRecord {
        id: row.get(0)?,
        source_type: row.get(1)?,
        label: row.get(2)?,
        path_or_url: row.get(3)?,
        connection_id: row.get(4)?,
        subpath: row.get(5)?,
        recursive: row.get::<_, i64>(6)? != 0,
        enabled: row.get::<_, i64>(7)? != 0,
        last_scanned_at: row.get(8)?,
        last_item_count: row.get(9)?,
        last_error: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

fn map_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaLibraryItemRecord> {
    Ok(MediaLibraryItemRecord {
        id: row.get(0)?,
        location_id: row.get(1)?,
        playback_key: row.get(2)?,
        display_path: row.get(3)?,
        title: row.get(4)?,
        file_name: row.get(5)?,
        relative_folder: row.get(6)?,
        extension: row.get(7)?,
        media_kind: row.get(8)?,
        source_type: row.get(9)?,
        size_bytes: row.get(10)?,
        modified_at: row.get(11)?,
        indexed_at: row.get(12)?,
    })
}

pub fn list_media_locations(app: &tauri::AppHandle) -> Result<Vec<MediaLocationRecord>, String> {
    let conn = media_db::open_db(app)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                 id, source_type, label, path_or_url, connection_id, subpath,
                 recursive, enabled, last_scanned_at, last_item_count, last_error,
                 created_at, updated_at
             FROM media_locations
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_location_row)
        .map_err(|e| e.to_string())?;
    let mut locations = Vec::new();
    for row in rows {
        locations.push(row.map_err(|e| e.to_string())?);
    }
    Ok(locations)
}

pub fn get_media_location(
    app: &tauri::AppHandle,
    location_id: &str,
) -> Result<Option<MediaLocationRecord>, String> {
    let conn = media_db::open_db(app)?;
    conn.query_row(
        "SELECT
             id, source_type, label, path_or_url, connection_id, subpath,
             recursive, enabled, last_scanned_at, last_item_count, last_error,
             created_at, updated_at
         FROM media_locations
         WHERE id = ?1",
        params![location_id],
        map_location_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn add_media_location(
    app: &tauri::AppHandle,
    input: NewMediaLocationInput,
) -> Result<MediaLocationRecord, String> {
    let source_type = validate_source_type(&input.source_type)?;
    let path_or_url = input.path_or_url.trim().to_string();
    if path_or_url.is_empty() {
        return Err("Location path or URL is required".to_string());
    }
    let connection_id = clean_optional_string(input.connection_id);
    if source_type == "network_share" && connection_id.is_none() {
        return Err("Network connection is required for a network share location".to_string());
    }
    let subpath = clean_optional_string(input.subpath);
    let label = clean_optional_string(input.label)
        .unwrap_or_else(|| default_label_for_input(&source_type, &path_or_url, subpath.as_deref()));
    let recursive = input.recursive.unwrap_or(true);
    let now = media_db::now_millis();
    let id = media_db::new_uuid();

    let conn = media_db::open_db(app)?;
    conn.execute(
        "INSERT INTO media_locations (
             id, source_type, label, path_or_url, connection_id, subpath,
             recursive, enabled, last_scanned_at, last_item_count, last_error,
             created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, NULL, 0, NULL, ?8, ?8)",
        params![
            id,
            source_type,
            label,
            path_or_url,
            connection_id,
            subpath,
            i64::from(recursive),
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    get_media_location(app, &id)?
        .ok_or_else(|| "Failed to read newly created media location".to_string())
}

pub fn update_media_location(
    app: &tauri::AppHandle,
    input: UpdateMediaLocationInput,
) -> Result<MediaLocationRecord, String> {
    let existing = get_media_location(app, input.id.trim())?
        .ok_or_else(|| format!("Media location not found: {}", input.id))?;
    let label = clean_optional_string(input.label).unwrap_or(existing.label);
    let path_or_url = input
        .path_or_url
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or(existing.path_or_url);
    let subpath = match input.subpath {
        Some(value) => clean_optional_string(Some(value)),
        None => existing.subpath,
    };
    let recursive = input.recursive.unwrap_or(existing.recursive);
    let enabled = input.enabled.unwrap_or(existing.enabled);
    let now = media_db::now_millis();

    let conn = media_db::open_db(app)?;
    conn.execute(
        "UPDATE media_locations
         SET label = ?2,
             path_or_url = ?3,
             subpath = ?4,
             recursive = ?5,
             enabled = ?6,
             updated_at = ?7
         WHERE id = ?1",
        params![
            existing.id,
            label,
            path_or_url,
            subpath,
            i64::from(recursive),
            i64::from(enabled),
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    get_media_location(app, &existing.id)?
        .ok_or_else(|| "Failed to read updated media location".to_string())
}

pub fn remove_media_location(app: &tauri::AppHandle, location_id: &str) -> Result<(), String> {
    let conn = media_db::open_db(app)?;
    conn.execute(
        "DELETE FROM media_locations WHERE id = ?1",
        params![location_id.trim()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_media_library_items(
    app: &tauri::AppHandle,
) -> Result<Vec<MediaLibraryItemRecord>, String> {
    let conn = media_db::open_db(app)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                 items.id, items.location_id, items.playback_key, items.display_path,
                 items.title, items.file_name, items.relative_folder, items.extension,
                 items.media_kind, items.source_type, items.size_bytes,
                 items.modified_at, items.indexed_at
             FROM media_library_items items
             INNER JOIN media_locations locs ON locs.id = items.location_id
             WHERE locs.enabled = 1
             ORDER BY COALESCE(items.modified_at, items.indexed_at) DESC, items.indexed_at DESC, items.title COLLATE NOCASE ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_item_row).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|e| e.to_string())?);
    }
    Ok(items)
}

pub fn replace_location_items(
    app: &tauri::AppHandle,
    location_id: &str,
    source_type: &str,
    items: Vec<ScannedMediaItem>,
    scanned_at: i64,
) -> Result<MediaLocationRecord, String> {
    let mut conn = media_db::open_db(app)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "DELETE FROM media_library_items WHERE location_id = ?1",
        params![location_id],
    )
    .map_err(|e| e.to_string())?;

    let mut seen_keys = HashSet::with_capacity(items.len());
    let mut inserted_count: i64 = 0;

    {
        let mut insert_stmt = tx
            .prepare(
                "INSERT INTO media_library_items (
                     id, location_id, playback_key, display_path, title, file_name,
                     relative_folder, extension, media_kind, source_type,
                     size_bytes, modified_at, indexed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )
            .map_err(|e| e.to_string())?;

        for item in items {
            if item.playback_key.trim().is_empty() || !seen_keys.insert(item.playback_key.clone()) {
                continue;
            }
            insert_stmt
                .execute(params![
                    media_db::new_uuid(),
                    location_id,
                    item.playback_key,
                    item.display_path,
                    item.title,
                    item.file_name,
                    item.relative_folder,
                    item.extension,
                    item.media_kind,
                    source_type,
                    item.size_bytes,
                    item.modified_at,
                    scanned_at,
                ])
                .map_err(|e| e.to_string())?;
            inserted_count += 1;
        }
    }

    tx.execute(
        "UPDATE media_locations
         SET last_scanned_at = ?2,
             last_item_count = ?3,
             last_error = NULL,
             updated_at = ?2
         WHERE id = ?1",
        params![location_id, scanned_at, inserted_count],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;

    get_media_location(app, location_id)?
        .ok_or_else(|| format!("Media location not found after scan: {location_id}"))
}

pub fn mark_location_scan_error(
    app: &tauri::AppHandle,
    location_id: &str,
    error_message: &str,
) -> Result<MediaLocationRecord, String> {
    let conn = media_db::open_db(app)?;
    let now = media_db::now_millis();
    conn.execute(
        "UPDATE media_locations
         SET last_error = ?2,
             updated_at = ?3
         WHERE id = ?1",
        params![location_id, error_message.trim(), now],
    )
    .map_err(|e| e.to_string())?;

    get_media_location(app, location_id)?
        .ok_or_else(|| format!("Media location not found: {location_id}"))
}
