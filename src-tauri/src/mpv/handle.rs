use super::event_loop::mpv_event_loop;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use super::ffi::ensure_numeric_locale_for_mpv;
use super::ffi::{
    mpv_command, mpv_create, mpv_create_client, mpv_destroy, mpv_format, mpv_free,
    mpv_get_property_string, mpv_initialize, mpv_load_config_file, mpv_set_option,
    mpv_set_option_string, mpv_terminate_destroy, resolve_linked_library_path,
};
use crate::video_surface::NativeVideoSurface;
use log::{info, warn};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tauri::AppHandle;

const MPV_INITIAL_OPTIONS: &[(&str, &str)] = &[
    ("ytdl", "no"),
    ("osc", "no"),
    ("keepaspect-window", "no"),
];

pub struct MpvHandle {
    ctx: AtomicPtr<c_void>,
    is_playing: Arc<AtomicBool>,
    is_rendering: Arc<AtomicBool>,
    eof_reached: Arc<AtomicBool>,
    app_handle: AppHandle,
    event_loop_stop: Arc<AtomicBool>,
    event_loop_handle: Mutex<Option<JoinHandle<()>>>,
    video_surface: NativeVideoSurface,
}

unsafe impl Send for MpvHandle {}
unsafe impl Sync for MpvHandle {}

fn release_mpv_context(ctx: &AtomicPtr<c_void>, terminate: bool) {
    let ctx = ctx.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if ctx.is_null() {
        return;
    }
    info!("Freeing MPV player handle...");
    unsafe {
        if terminate {
            mpv_terminate_destroy(ctx);
        } else {
            mpv_destroy(ctx);
        }
    }
}

fn set_mpv_string_option(ctx: *mut c_void, name: &str, value: &str) {
    let Ok(c_name) = CString::new(name) else {
        return;
    };
    let Ok(c_value) = CString::new(value) else {
        return;
    };
    let result = unsafe { mpv_set_option_string(ctx, c_name.as_ptr(), c_value.as_ptr()) };
    if result < 0 {
        warn!("Failed to set initial mpv option {name}={value}: {result}");
    }
}

fn set_mpv_initial_options(
    ctx: *mut c_void,
    audio_settings: &crate::audio_output::AudioSettings,
    vo_options: &[(&str, &str)],
) {
    let audio_options = crate::audio_output::build_mpv_options(audio_settings);
    let audio_exclusive = if audio_options.audio_exclusive {
        "yes"
    } else {
        "no"
    };
    for &(name, value) in vo_options {
        set_mpv_string_option(ctx, name, value);
    }
    let mut options = MPV_INITIAL_OPTIONS.to_vec();
    options.extend([
        ("audio-fallback-to-null", "yes"),
        ("audio-spdif", audio_options.audio_spdif.as_str()),
        ("audio-device", audio_options.audio_device.as_str()),
        ("audio-exclusive", audio_exclusive),
        ("audio-channels", audio_options.audio_channels),
    ]);
    for (name, value) in options {
        set_mpv_string_option(ctx, name, value);
    }
}

fn log_runtime_library_diagnostics() {
    let mpv_path = resolve_linked_library_path(mpv_create as *const c_void)
        .unwrap_or_else(|| "<unresolved>".to_string());
    info!("Runtime library path: upstream libmpv => {}", mpv_path);
}

impl MpvHandle {
    fn ctx_ptr(&self) -> *mut c_void {
        self.ctx.load(Ordering::Acquire)
    }

    pub(crate) fn new(
        render_target: crate::video_surface::NativeRenderTarget,
        app_handle: AppHandle,
        audio_settings: crate::audio_output::AudioSettings,
        mpv_config_path: Option<PathBuf>,
        initial_width: u32,
        initial_height: u32,
    ) -> Result<Self, String> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        ensure_numeric_locale_for_mpv();
        log_runtime_library_diagnostics();

        let video_surface = NativeVideoSurface::create(
            render_target,
            &app_handle,
            initial_width,
            initial_height,
        )?;

        let ctx = unsafe { mpv_create() };
        if ctx.is_null() {
            return Err(
                "Failed to create MPV context. Verify upstream libmpv is installed and LC_NUMERIC is C."
                    .to_string(),
            );
        }

        if let Some(config_path) = mpv_config_path.filter(|path| path.is_file()) {
            match CString::new(config_path.to_string_lossy().as_bytes()) {
                Ok(path) => {
                    let result = unsafe { mpv_load_config_file(ctx, path.as_ptr()) };
                    if result < 0 {
                        warn!("Failed to load mpv config file {}: {result}", config_path.display());
                    } else {
                        info!("Loaded mpv config file: {}", config_path.display());
                    }
                }
                Err(_) => warn!("Ignoring mpv config path containing a null byte"),
            }
        }

        // Configure vo defaults, owned playback options, and native wid BEFORE mpv_initialize().
        set_mpv_initial_options(
            ctx,
            &audio_settings,
            video_surface.recommended_vo_options(),
        );

        if let Some(mut wid) = video_surface.mpv_wid() {
            let wid_result = unsafe {
                mpv_set_option(
                    ctx,
                    b"wid\0".as_ptr().cast(),
                    mpv_format::MPV_FORMAT_INT64,
                    &mut wid as *mut i64 as *mut c_void,
                )
            };
            if wid_result < 0 {
                warn!("Failed to configure mpv wid option ({wid}): {wid_result}");
            }
        }

        let init_result = unsafe { mpv_initialize(ctx) };
        if init_result < 0 {
            unsafe { mpv_destroy(ctx) };
            return Err(format!(
                "Initialize MPV context failed (error code: {})",
                init_result
            ));
        }

        if let Err(error) = video_surface.attach_mpv_context(ctx) {
            video_surface.release_mpv_context();
            unsafe { mpv_terminate_destroy(ctx) };
            return Err(error);
        }

        if let Err(error) = crate::media_gateway::start_loopback_listener(app_handle.clone()) {
            log::warn!("media gateway: failed to start loopback listener: {error}");
        }

        Ok(MpvHandle {
            ctx: AtomicPtr::new(ctx),
            is_playing: Arc::new(AtomicBool::new(false)),
            is_rendering: Arc::new(AtomicBool::new(false)),
            eof_reached: Arc::new(AtomicBool::new(false)),
            app_handle,
            event_loop_stop: Arc::new(AtomicBool::new(false)),
            event_loop_handle: Mutex::new(None),
            video_surface,
        })
    }

    pub fn create_client(&self, name: &str) -> Result<*mut c_void, String> {
        let c_name = CString::new(name).expect("Option name contains null byte");
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return Err("MPV context is not initialized".to_string());
        }
        let client_ctx = unsafe { mpv_create_client(ctx, c_name.as_ptr()) };
        if client_ctx.is_null() {
            Err("Failed to create MPV client handle".to_string())
        } else {
            Ok(client_ctx)
        }
    }

    pub fn should_ignore_resize(&self) -> bool {
        !self.is_rendering.load(Ordering::Acquire)
    }

    pub fn has_loaded_media(&self) -> bool {
        self.is_rendering.load(Ordering::Acquire)
    }

    pub fn render_target_resize(&mut self, width: u32, height: u32) {
        self.video_surface.resize(width, height);
    }

    pub fn set_render_target_visible(&self, visible: bool) {
        self.video_surface.set_visible(visible);
    }

    pub fn command(&self, args: &[&str]) -> c_int {
        let mut c_strings = Vec::with_capacity(args.len());
        for &arg in args {
            let Ok(c_str) = CString::new(arg) else {
                return -1;
            };
            c_strings.push(c_str);
        }

        let mut raw_args: Vec<*const c_char> =
            c_strings.iter().map(|c_str| c_str.as_ptr()).collect();
        raw_args.push(std::ptr::null());

        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return -1;
        }
        unsafe { mpv_command(ctx, raw_args.as_ptr()) }
    }

    pub fn set_option_int(&self, name: &str, value: i64) -> c_int {
        let Ok(c_name) = CString::new(name) else {
            return -1;
        };
        let mut val = value;
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return -1;
        }
        unsafe {
            mpv_set_option(
                ctx,
                c_name.as_ptr(),
                mpv_format::MPV_FORMAT_INT64,
                &mut val as *mut i64 as *mut c_void,
            )
        }
    }

    pub fn set_option_double(&self, name: &str, value: f64) -> c_int {
        let Ok(c_name) = CString::new(name) else {
            return -1;
        };
        let mut val = value;
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return -1;
        }
        unsafe {
            mpv_set_option(
                ctx,
                c_name.as_ptr(),
                mpv_format::MPV_FORMAT_DOUBLE,
                &mut val as *mut f64 as *mut c_void,
            )
        }
    }

    pub fn set_option_flag(&self, name: &str, value: bool) -> c_int {
        let Ok(c_name) = CString::new(name) else {
            return -1;
        };
        let mut val: c_int = if value { 1 } else { 0 };
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return -1;
        }
        unsafe {
            mpv_set_option(
                ctx,
                c_name.as_ptr(),
                mpv_format::MPV_FORMAT_FLAG,
                &mut val as *mut c_int as *mut c_void,
            )
        }
    }

    pub fn set_option_string(&self, name: &str, value: &str) -> i32 {
        let (Ok(c_name), Ok(c_value)) = (CString::new(name), CString::new(value)) else {
            return -1;
        };
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return -1;
        }
        unsafe { mpv_set_option_string(ctx, c_name.as_ptr(), c_value.as_ptr()) as i32 }
    }

    pub fn get_property_string(&self, name: &str) -> Result<String, String> {
        let c_name = CString::new(name).map_err(|_| "Invalid property name".to_string())?;
        let ctx = self.ctx_ptr();
        if ctx.is_null() {
            return Err("MPV context is not initialized".to_string());
        }

        unsafe {
            let value_ptr = mpv_get_property_string(ctx, c_name.as_ptr());
            if value_ptr.is_null() {
                return Err(format!("Failed to get MPV property: {name}"));
            }
            let value = CStr::from_ptr(value_ptr).to_string_lossy().into_owned();
            mpv_free(value_ptr as *mut c_void);
            Ok(value)
        }
    }

    pub fn start_event_listener(&self) {
        self.stop_event_listener();
        self.event_loop_stop.store(false, Ordering::SeqCst);
        self.eof_reached.store(false, Ordering::SeqCst);
        let app_handle_clone = self.app_handle.clone();
        let stop_flag = self.event_loop_stop.clone();
        let is_playing = self.is_playing.clone();
        let is_rendering = self.is_rendering.clone();
        let eof_reached = self.eof_reached.clone();
        let handle = std::thread::spawn(move || {
            mpv_event_loop(
                app_handle_clone,
                stop_flag,
                is_playing,
                is_rendering,
                eof_reached,
            )
        });
        if let Ok(mut guard) = self.event_loop_handle.lock() {
            *guard = Some(handle);
        }
    }

    pub fn stop_event_listener(&self) {
        self.event_loop_stop.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.event_loop_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
        self.eof_reached.store(false, Ordering::SeqCst);
    }

    pub fn restart_event_listener(&self) {
        self.start_event_listener();
    }

    pub fn eof_reached(&self) -> bool {
        self.eof_reached.load(Ordering::Acquire)
    }

    pub fn terminate(&self) {
        self.stop_event_listener();
        self.video_surface.release_mpv_context();
        release_mpv_context(&self.ctx, true);
    }
}

impl Drop for MpvHandle {
    fn drop(&mut self) {
        self.stop_event_listener();
        self.video_surface.release_mpv_context();
        release_mpv_context(&self.ctx, false);
    }
}
