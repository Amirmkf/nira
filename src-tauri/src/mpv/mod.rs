mod disc_image;
mod event_loop;
mod external_tracks;
pub(crate) mod ffi;
mod handle;
mod hdr_output;
mod series_match;
mod ytdlp;

pub(crate) use disc_image::{disc_image_protocol, probe_remote_disc_image, DiscImageProbe};
pub(crate) use handle::MpvHandle;
pub(crate) use ytdlp::{try_resolve as try_resolve_with_ytdlp, ResolvedMpvMedia};

use crate::media_gateway::HttpSourceOptions;

pub(crate) const USE_WEBDAV_STREAM_PROXY: bool = true;

// mpv 0.38.0 (libmpv client API 2.3) inserted the optional `index` parameter before `options` in `loadfile`.
const MPV_API_VERSION_LOADFILE_INSERT_INDEX: u64 = (2 << 16) | 3;

pub(crate) fn loadfile_supports_insert_index() -> bool {
    (unsafe { ffi::mpv_client_api_version() } as u64) >= MPV_API_VERSION_LOADFILE_INSERT_INDEX
}

pub(crate) fn rewrite_webdav_stream_url(url: &str, options: HttpSourceOptions) -> Option<String> {
    if USE_WEBDAV_STREAM_PROXY {
        crate::media_gateway::create_loopback_http_media_url_with_options(url, options)
    } else {
        crate::media_gateway::create_loopback_http_media_url_with_options(url, options)
    }
}

pub(crate) fn rewrite_network_stream_url(protocol: &str, url: &str) -> Option<String> {
    let protocol = protocol.trim().to_ascii_lowercase();
    match protocol.as_str() {
        "webdav" => rewrite_webdav_stream_url(url, HttpSourceOptions::default()),
        "smb" | "samba" => crate::media_gateway::create_loopback_smb_media_url(url),
        _ => crate::media_gateway::create_loopback_http_media_url(url)
            .or_else(|| crate::media_gateway::create_loopback_https_media_url(url))
            .or_else(|| crate::media_gateway::create_loopback_smb_media_url(url)),
    }
}

#[cfg(target_os = "android")]
pub(crate) fn register_java_vm(vm: *mut std::ffi::c_void) -> Result<(), String> {
    let ret = unsafe { ffi::av_jni_set_java_vm(vm, std::ptr::null_mut()) };
    if ret < 0 {
        Err(format!("av_jni_set_java_vm failed with error code: {ret}"))
    } else {
        Ok(())
    }
}
