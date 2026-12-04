use log::error;
use std::sync::OnceLock;

const MEDIA_EXTENSIONS_JSON: &str = include_str!("../../src/constants/mediaExtensions.json");

static MEDIA_EXTENSIONS: OnceLock<Vec<(String, String)>> = OnceLock::new();
static ALL_EXTENSIONS: OnceLock<Vec<String>> = OnceLock::new();
#[cfg(target_os = "macos")]
static MEDIA_ASSOCIATION_EXTENSIONS: OnceLock<Vec<String>> = OnceLock::new();

#[derive(serde::Deserialize)]
struct MediaExtensionEntry {
    ext: String,
    kind: String,
}

fn parse_media_extension_entries() -> Vec<(String, String)> {
    match serde_json::from_str::<Vec<MediaExtensionEntry>>(MEDIA_EXTENSIONS_JSON) {
        Ok(values) => values
            .into_iter()
            .filter_map(|value| {
                let ext = value.ext.trim().to_ascii_lowercase();
                let kind = value.kind.trim().to_ascii_lowercase();
                if ext.is_empty() {
                    None
                } else {
                    Some((ext, kind))
                }
            })
            .collect(),
        Err(error) => {
            error!("Failed to parse media extensions JSON: {error}");
            Vec::new()
        }
    }
}

fn extension_entries() -> &'static [(String, String)] {
    MEDIA_EXTENSIONS
        .get_or_init(parse_media_extension_entries)
        .as_slice()
}

pub(crate) fn all() -> &'static [String] {
    ALL_EXTENSIONS
        .get_or_init(|| {
            extension_entries()
                .iter()
                .map(|(ext, _)| ext.clone())
                .collect()
        })
        .as_slice()
}

#[cfg(target_os = "macos")]
pub(crate) fn media_association_extensions() -> &'static [String] {
    MEDIA_ASSOCIATION_EXTENSIONS
        .get_or_init(|| {
            extension_entries()
                .iter()
                .filter(|(_, kind)| {
                    !kind.eq_ignore_ascii_case("image") && !kind.eq_ignore_ascii_case("disc")
                })
                .map(|(ext, _)| ext.clone())
                .collect()
        })
        .as_slice()
}

pub(crate) fn contains_extension(extension: &str) -> bool {
    let normalized = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    all().iter().any(|candidate| candidate == &normalized)
}

pub(crate) fn playable_media_kind(extension: &str) -> Option<&'static str> {
    let normalized = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return None;
    }
    for (ext, kind) in extension_entries() {
        if ext == &normalized {
            return match kind.as_str() {
                "video" => Some("video"),
                "audio" => Some("audio"),
                _ => None,
            };
        }
    }
    None
}
