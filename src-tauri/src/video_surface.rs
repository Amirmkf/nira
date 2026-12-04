use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::error::Error;
use std::ffi::c_void;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SurfaceError {
    MissingWindowHandle(String),
    MissingWaylandDisplay,
    NullHandle(&'static str),
    UnsupportedHandle(String),
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingWindowHandle(err) => {
                write!(f, "Failed to acquire native window handle: {err}")
            }
            Self::MissingWaylandDisplay => {
                write!(f, "Wayland window handle has no associated wl_display")
            }
            Self::NullHandle(kind) => {
                write!(f, "Resolved null/zero native render target for {kind}")
            }
            Self::UnsupportedHandle(kind) => {
                write!(f, "Unsupported raw window handle for video surface: {kind}")
            }
        }
    }
}

impl Error for SurfaceError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum X11HandleKind {
    Xlib,
    Xcb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeRenderTarget {
    X11 {
        window_id: usize,
        display: Option<*const c_void>,
        kind: X11HandleKind,
    },
    Wayland {
        surface: *const c_void,
        display: *const c_void,
    },
    Win32 {
        hwnd: isize,
    },
    WinRt {
        core_window: *const c_void,
    },
    AppKit {
        ns_view: *const c_void,
    },
    UiKit {
        ui_view: *const c_void,
    },
    AndroidNdk {
        a_native_window: *const c_void,
    },
}

// Raw display/view pointers are extracted on the GUI thread and only forwarded to the native
// video backend constructor during initialization.
unsafe impl Send for NativeRenderTarget {}

#[derive(Clone, Copy)]
pub(crate) struct ExtractedDisplayHandles {
    x11_display: Option<*const c_void>,
    wayland_display: Option<*const c_void>,
}

impl NativeRenderTarget {
    pub(crate) fn from_webview_window(window: &tauri::WebviewWindow) -> Result<Self, SurfaceError> {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;
            if let Ok(gtk_window) = window.gtk_window() {
                if !gtk_window.is_realized() {
                    gtk_window.realize();
                }
            }
        }

        let extracted_display = match window.display_handle().ok().map(|h| h.as_raw()) {
            Some(RawDisplayHandle::Wayland(raw)) => ExtractedDisplayHandles {
                x11_display: None,
                wayland_display: Some(raw.display.as_ptr().cast_const()),
            },
            Some(RawDisplayHandle::Xlib(raw)) => ExtractedDisplayHandles {
                x11_display: raw.display.map(|ptr| ptr.as_ptr().cast_const()),
                wayland_display: None,
            },
            _ => ExtractedDisplayHandles {
                x11_display: None,
                wayland_display: None,
            },
        };

        let handle = window
            .window_handle()
            .map_err(|e| SurfaceError::MissingWindowHandle(e.to_string()))?;

        Self::from_raw_handles_with_display(handle.as_raw(), extracted_display)
    }

    pub(crate) fn from_raw_handles(
        raw_window: RawWindowHandle,
        wayland_display: Option<*const c_void>,
    ) -> Result<Self, SurfaceError> {
        Self::from_raw_handles_with_display(
            raw_window,
            ExtractedDisplayHandles {
                x11_display: None,
                wayland_display,
            },
        )
    }

    fn from_raw_handles_with_display(
        raw_window: RawWindowHandle,
        displays: ExtractedDisplayHandles,
    ) -> Result<Self, SurfaceError> {
        match raw_window {
            RawWindowHandle::Xlib(raw) => {
                if raw.window == 0 {
                    return Err(SurfaceError::NullHandle("Xlib"));
                }
                Ok(Self::X11 {
                    window_id: raw.window as usize,
                    display: displays.x11_display,
                    kind: X11HandleKind::Xlib,
                })
            }
            RawWindowHandle::Xcb(raw) => Ok(Self::X11 {
                window_id: raw.window.get() as usize,
                display: displays.x11_display,
                kind: X11HandleKind::Xcb,
            }),
            RawWindowHandle::Wayland(raw) => {
                let surface = raw.surface.as_ptr().cast_const();
                if surface.is_null() {
                    return Err(SurfaceError::NullHandle("Wayland surface"));
                }
                let display = displays
                    .wayland_display
                    .filter(|ptr| !ptr.is_null())
                    .ok_or(SurfaceError::MissingWaylandDisplay)?;
                Ok(Self::Wayland { surface, display })
            }
            RawWindowHandle::Win32(raw) => Ok(Self::Win32 {
                hwnd: raw.hwnd.get(),
            }),
            RawWindowHandle::WinRt(raw) => {
                let core_window = raw.core_window.as_ptr().cast_const();
                if core_window.is_null() {
                    return Err(SurfaceError::NullHandle("WinRT CoreWindow"));
                }
                Ok(Self::WinRt { core_window })
            }
            RawWindowHandle::AppKit(raw) => {
                let ns_view = raw.ns_view.as_ptr().cast_const();
                if ns_view.is_null() {
                    return Err(SurfaceError::NullHandle("AppKit NSView"));
                }
                Ok(Self::AppKit { ns_view })
            }
            RawWindowHandle::UiKit(raw) => {
                let ui_view = raw.ui_view.as_ptr().cast_const();
                if ui_view.is_null() {
                    return Err(SurfaceError::NullHandle("UiKit UIView"));
                }
                Ok(Self::UiKit { ui_view })
            }
            RawWindowHandle::AndroidNdk(raw) => {
                let a_native_window = raw.a_native_window.as_ptr().cast_const();
                if a_native_window.is_null() {
                    return Err(SurfaceError::NullHandle("Android ANativeWindow"));
                }
                Ok(Self::AndroidNdk { a_native_window })
            }
            unsupported => Err(SurfaceError::UnsupportedHandle(format!("{unsupported:?}"))),
        }
    }

    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::X11 {
                kind: X11HandleKind::Xlib,
                ..
            } => "X11 (Xlib)",
            Self::X11 {
                kind: X11HandleKind::Xcb,
                ..
            } => "X11 (Xcb)",
            Self::Wayland { .. } => "Wayland",
            Self::Win32 { .. } => "Win32",
            Self::WinRt { .. } => "WinRT",
            Self::AppKit { .. } => "AppKit",
            Self::UiKit { .. } => "UiKit",
            Self::AndroidNdk { .. } => "AndroidNdk",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpstreamRenderMode {
    LinuxGlRenderContext,
    Win32Wid,
    AppKitWid,
    AndroidWid,
}

pub(crate) fn select_upstream_render_mode(target: NativeRenderTarget) -> UpstreamRenderMode {
    match target {
        NativeRenderTarget::X11 { .. } | NativeRenderTarget::Wayland { .. } => {
            UpstreamRenderMode::LinuxGlRenderContext
        }
        NativeRenderTarget::Win32 { .. } | NativeRenderTarget::WinRt { .. } => {
            UpstreamRenderMode::Win32Wid
        }
        NativeRenderTarget::AppKit { .. } | NativeRenderTarget::UiKit { .. } => {
            UpstreamRenderMode::AppKitWid
        }
        NativeRenderTarget::AndroidNdk { .. } => UpstreamRenderMode::AndroidWid,
    }
}

pub(crate) struct NativeVideoSurface {
    imp: PlatformVideoSurface,
}

unsafe impl Send for NativeVideoSurface {}
unsafe impl Sync for NativeVideoSurface {}

impl NativeVideoSurface {
    pub(crate) fn create(
        target: NativeRenderTarget,
        app_handle: &tauri::AppHandle,
        initial_width: u32,
        initial_height: u32,
    ) -> Result<Self, String> {
        let mode = select_upstream_render_mode(target);
        match (mode, target) {
            (
                UpstreamRenderMode::LinuxGlRenderContext,
                NativeRenderTarget::X11 { display, .. },
            ) => {
                #[cfg(target_os = "linux")]
                {
                    let _ = (initial_width, initial_height);
                    let surface = linux_gl::LinuxGlSurface::create(
                        app_handle,
                        linux_gl::LinuxDisplayBackend::X11(display),
                    )?;
                    return Ok(Self {
                        imp: PlatformVideoSurface::LinuxGl(surface),
                    });
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = (display, app_handle, initial_width, initial_height);
                    Err("X11/GTK GL video surface is only supported on Linux".to_string())
                }
            }
            (
                UpstreamRenderMode::LinuxGlRenderContext,
                NativeRenderTarget::Wayland { display, .. },
            ) => {
                #[cfg(target_os = "linux")]
                {
                    let _ = (initial_width, initial_height);
                    let surface = linux_gl::LinuxGlSurface::create(
                        app_handle,
                        linux_gl::LinuxDisplayBackend::Wayland(display),
                    )?;
                    return Ok(Self {
                        imp: PlatformVideoSurface::LinuxGl(surface),
                    });
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = (display, app_handle, initial_width, initial_height);
                    Err("Wayland/GTK GL video surface is only supported on Linux".to_string())
                }
            }
            (UpstreamRenderMode::Win32Wid, NativeRenderTarget::Win32 { hwnd }) => {
                #[cfg(target_os = "windows")]
                {
                    let surface = win32::Win32ChildSurface::create(
                        hwnd,
                        app_handle,
                        initial_width,
                        initial_height,
                    )?;
                    return Ok(Self {
                        imp: PlatformVideoSurface::Win32(surface),
                    });
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (hwnd, initial_width, initial_height);
                    Err("Win32 video surface is only supported on Windows".to_string())
                }
            }
            (UpstreamRenderMode::AppKitWid, NativeRenderTarget::AppKit { ns_view }) => {
                #[cfg(target_os = "macos")]
                {
                    let _ = (app_handle, initial_width, initial_height);
                    return Ok(Self {
                        imp: PlatformVideoSurface::AppKit(appkit::AppKitSurface::create(ns_view)),
                    });
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = (ns_view, app_handle, initial_width, initial_height);
                    Err("AppKit video surface is only supported on macOS".to_string())
                }
            }
            (UpstreamRenderMode::AndroidWid, NativeRenderTarget::AndroidNdk { a_native_window }) => {
                let _ = (app_handle, initial_width, initial_height);
                Ok(Self {
                    imp: PlatformVideoSurface::DirectWid(a_native_window as usize as i64),
                })
            }
            (_, other) => {
                let _ = (app_handle, initial_width, initial_height);
                Err(format!(
                    "Unsupported native video surface target: {}",
                    other.describe()
                ))
            }
        }
    }

    pub(crate) fn attach_mpv_context(&self, mpv_ctx: *mut c_void) -> Result<(), String> {
        match &self.imp {
            #[cfg(target_os = "linux")]
            PlatformVideoSurface::LinuxGl(surface) => surface.attach_mpv_context(mpv_ctx),
            _ => {
                let _ = mpv_ctx;
                Ok(())
            }
        }
    }

    pub(crate) fn release_mpv_context(&self) {
        #[cfg(target_os = "linux")]
        if let PlatformVideoSurface::LinuxGl(surface) = &self.imp {
            surface.release_mpv_context();
        }
    }

    pub(crate) fn mpv_wid(&self) -> Option<i64> {
        match &self.imp {
            #[cfg(target_os = "linux")]
            PlatformVideoSurface::LinuxGl(_) => None,
            #[cfg(target_os = "windows")]
            PlatformVideoSurface::Win32(surface) => Some(surface.child_hwnd as i64),
            #[cfg(target_os = "macos")]
            PlatformVideoSurface::AppKit(surface) => Some(surface.view_ptr as i64),
            PlatformVideoSurface::DirectWid(wid) => Some(*wid),
        }
    }

    pub(crate) fn recommended_vo_options(&self) -> &'static [(&'static str, &'static str)] {
        match &self.imp {
            #[cfg(target_os = "linux")]
            PlatformVideoSurface::LinuxGl(_) => &[("vo", "libmpv")],
            #[cfg(target_os = "windows")]
            PlatformVideoSurface::Win32(_) => &[("vo", "gpu")],
            #[cfg(target_os = "macos")]
            PlatformVideoSurface::AppKit(_) => &[("vo", "gpu-next")],
            PlatformVideoSurface::DirectWid(_) => &[("vo", "gpu"), ("gpu-context", "android")],
        }
    }

    pub(crate) fn resize(&self, width: u32, height: u32) {
        match &self.imp {
            #[cfg(target_os = "linux")]
            PlatformVideoSurface::LinuxGl(surface) => {
                let _ = (width, height);
                surface.queue_render();
            }
            #[cfg(target_os = "windows")]
            PlatformVideoSurface::Win32(surface) => surface.resize(width, height),
            #[cfg(target_os = "macos")]
            PlatformVideoSurface::AppKit(_) => {
                let _ = (width, height);
            }
            PlatformVideoSurface::DirectWid(_) => {
                let _ = (width, height);
            }
        }
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        match &self.imp {
            #[cfg(target_os = "linux")]
            PlatformVideoSurface::LinuxGl(surface) => surface.set_visible(visible),
            #[cfg(target_os = "windows")]
            PlatformVideoSurface::Win32(surface) => surface.set_visible(visible),
            #[cfg(target_os = "macos")]
            PlatformVideoSurface::AppKit(_) => {
                let _ = visible;
            }
            PlatformVideoSurface::DirectWid(_) => {
                let _ = visible;
            }
        }
    }
}

enum PlatformVideoSurface {
    #[cfg(target_os = "linux")]
    LinuxGl(linux_gl::LinuxGlSurface),
    #[cfg(target_os = "windows")]
    Win32(win32::Win32ChildSurface),
    #[cfg(target_os = "macos")]
    AppKit(appkit::AppKitSurface),
    DirectWid(i64),
}

#[cfg(target_os = "linux")]
mod linux_gl {
    use crate::mpv::ffi::{
        mpv_opengl_fbo, mpv_opengl_init_params, mpv_render_context, mpv_render_context_create,
        mpv_render_context_free, mpv_render_context_render, mpv_render_context_set_update_callback,
        mpv_render_context_update, mpv_render_param, mpv_render_param_type,
        MPV_RENDER_API_TYPE_OPENGL,
    };
    use gtk::glib;
    use gtk::prelude::*;
    use log::{error, warn};
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use tauri::Manager;

    const GL_COLOR_BUFFER_BIT: u32 = 0x0000_4000;
    const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;

    type EglGetProcAddressFn = unsafe extern "C" fn(name: *const c_char) -> *mut c_void;
    type GlGetIntegervFn = unsafe extern "C" fn(pname: u32, data: *mut c_int);
    type GlClearColorFn = unsafe extern "C" fn(red: f32, green: f32, blue: f32, alpha: f32);
    type GlClearFn = unsafe extern "C" fn(mask: u32);

    fn load_egl_get_proc_address() -> Option<EglGetProcAddressFn> {
        static EGL_FN: OnceLock<Option<EglGetProcAddressFn>> = OnceLock::new();

        *EGL_FN.get_or_init(|| unsafe {
            let handle = libc::dlopen(
                b"libEGL.so.1\0".as_ptr().cast(),
                libc::RTLD_LAZY | libc::RTLD_LOCAL,
            );

            if handle.is_null() {
                error!("Failed to load libEGL.so.1");
                return None;
            }

            let sym = libc::dlsym(handle, b"eglGetProcAddress\0".as_ptr().cast());

            if sym.is_null() {
                error!("Failed to resolve eglGetProcAddress from libEGL");
                return None;
            }

            Some(std::mem::transmute::<*mut c_void, EglGetProcAddressFn>(sym))
        })
    }

    unsafe extern "C" fn mpv_get_proc_address(
        _ctx: *mut c_void,
        name: *const c_char,
    ) -> *mut c_void {
        if name.is_null() {
            return std::ptr::null_mut();
        }

        if let Some(get_proc) = load_egl_get_proc_address() {
            let ptr = get_proc(name);
            if !ptr.is_null() {
                return ptr;
            }
        }

        libc::dlsym(libc::RTLD_DEFAULT, name)
    }

    fn resolve_gl_fn(name: &'static [u8]) -> *mut c_void {
        unsafe { mpv_get_proc_address(std::ptr::null_mut(), name.as_ptr().cast()) }
    }

    fn current_fbo_id() -> c_int {
        static FN_PTR: OnceLock<Option<GlGetIntegervFn>> = OnceLock::new();
        let func = *FN_PTR.get_or_init(|| {
            let ptr = resolve_gl_fn(b"glGetIntegerv\0");
            (!ptr.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, GlGetIntegervFn>(ptr) })
        });
        let Some(gl_get_integerv) = func else {
            return 0;
        };
        let mut fbo: c_int = 0;
        unsafe {
            gl_get_integerv(GL_FRAMEBUFFER_BINDING, &mut fbo);
        }
        fbo
    }

    fn clear_gl_black() {
        static CLEAR_COLOR_PTR: OnceLock<Option<GlClearColorFn>> = OnceLock::new();
        static CLEAR_PTR: OnceLock<Option<GlClearFn>> = OnceLock::new();
        let clear_color = *CLEAR_COLOR_PTR.get_or_init(|| {
            let ptr = resolve_gl_fn(b"glClearColor\0");
            (!ptr.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, GlClearColorFn>(ptr) })
        });
        let clear = *CLEAR_PTR.get_or_init(|| {
            let ptr = resolve_gl_fn(b"glClear\0");
            (!ptr.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, GlClearFn>(ptr) })
        });
        if let (Some(clear_color), Some(clear)) = (clear_color, clear) {
            unsafe {
                clear_color(0.0, 0.0, 0.0, 1.0);
                clear(GL_COLOR_BUFFER_BIT);
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(super) enum LinuxDisplayBackend {
        X11(Option<*const c_void>),
        Wayland(*const c_void),
    }

    struct RenderUpdateContext {
        gl_area: glib::SendWeakRef<gtk::GLArea>,
        alive: Arc<AtomicBool>,
    }

    unsafe extern "C" fn on_mpv_render_update(cb_ctx: *mut c_void) {
        if cb_ctx.is_null() {
            return;
        }
        let ctx = &*(cb_ctx as *const RenderUpdateContext);
        if !ctx.alive.load(Ordering::Acquire) {
            return;
        }
        let weak_area = ctx.gl_area.clone();
        glib::MainContext::default().invoke(move || {
            if let Some(area) = weak_area.upgrade() {
                area.queue_render();
            }
        });
    }

    struct LinuxRenderInner {
        display_backend: LinuxDisplayBackend,
        mpv_ctx: *mut c_void,
        render_ctx: *mut mpv_render_context,
        update_ctx: *mut RenderUpdateContext,
        update_alive: Arc<AtomicBool>,
    }

    unsafe impl Send for LinuxRenderInner {}
    unsafe impl Sync for LinuxRenderInner {}

    impl LinuxRenderInner {
        fn ensure_render_context(&mut self, gl_area: &gtk::GLArea) -> Result<(), String> {
            if !self.render_ctx.is_null() || self.mpv_ctx.is_null() {
                return Ok(());
            }
            if load_egl_get_proc_address().is_none() {
                return Err("eglGetProcAddress is unavailable".to_string());
            }

            let mut gl_init_params = mpv_opengl_init_params {
                get_proc_address: Some(mpv_get_proc_address),
                get_proc_address_ctx: std::ptr::null_mut(),
            };

            let mut params = vec![
                mpv_render_param {
                    r#type: mpv_render_param_type::MPV_RENDER_PARAM_API_TYPE,
                    data: MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void,
                },
                mpv_render_param {
                    r#type: mpv_render_param_type::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                    data: (&mut gl_init_params as *mut mpv_opengl_init_params).cast(),
                },
            ];

            match self.display_backend {
                LinuxDisplayBackend::X11(Some(display)) if !display.is_null() => {
                    params.push(mpv_render_param {
                        r#type: mpv_render_param_type::MPV_RENDER_PARAM_X11_DISPLAY,
                        data: display.cast_mut(),
                    });
                }
                LinuxDisplayBackend::Wayland(display) if !display.is_null() => {
                    params.push(mpv_render_param {
                        r#type: mpv_render_param_type::MPV_RENDER_PARAM_WL_DISPLAY,
                        data: display.cast_mut(),
                    });
                }
                _ => {}
            }

            params.push(mpv_render_param {
                r#type: mpv_render_param_type::MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            });

            let mut render_ctx: *mut mpv_render_context = std::ptr::null_mut();
            let err = unsafe {
                mpv_render_context_create(&mut render_ctx, self.mpv_ctx, params.as_mut_ptr())
            };
            if err < 0 || render_ctx.is_null() {
                return Err(format!(
                    "Failed to create mpv OpenGL render context (error code: {err})"
                ));
            }

            self.update_alive.store(true, Ordering::Release);
            let update_ctx = Box::into_raw(Box::new(RenderUpdateContext {
                gl_area: gl_area.downgrade().into(),
                alive: self.update_alive.clone(),
            }));
            unsafe {
                mpv_render_context_set_update_callback(
                    render_ctx,
                    Some(on_mpv_render_update),
                    update_ctx.cast(),
                );
            }

            self.render_ctx = render_ctx;
            self.update_ctx = update_ctx;
            Ok(())
        }

        fn free_render_context(&mut self) {
            self.update_alive.store(false, Ordering::Release);
            let render_ctx = std::mem::replace(&mut self.render_ctx, std::ptr::null_mut());
            let update_ctx = std::mem::replace(&mut self.update_ctx, std::ptr::null_mut());
            if !render_ctx.is_null() {
                unsafe {
                    mpv_render_context_set_update_callback(render_ctx, None, std::ptr::null_mut());
                    mpv_render_context_free(render_ctx);
                }
            }
            if !update_ctx.is_null() {
                unsafe {
                    drop(Box::from_raw(update_ctx));
                }
            }
        }
    }

    fn disconnect_undecorated_resize_handlers(vbox: &gtk::Box) {
        use gtk::glib::translate::IntoGlib;
        use std::os::raw::c_uint;

        type GSignalLookupFn =
            unsafe extern "C" fn(name: *const c_char, itype: glib::ffi::GType) -> c_uint;
        type GSignalHandlersDisconnectMatchedFn = unsafe extern "C" fn(
            instance: *mut c_void,
            mask: c_uint,
            signal_id: c_uint,
            detail: u32,
            closure: *mut c_void,
            func: *mut c_void,
            data: *mut c_void,
        ) -> c_uint;

        const G_SIGNAL_MATCH_ID: c_uint = 1;

        let lookup_ptr =
            unsafe { libc::dlsym(libc::RTLD_DEFAULT, b"g_signal_lookup\0".as_ptr().cast()) };
        let disconnect_ptr = unsafe {
            libc::dlsym(
                libc::RTLD_DEFAULT,
                b"g_signal_handlers_disconnect_matched\0".as_ptr().cast(),
            )
        };
        if lookup_ptr.is_null() || disconnect_ptr.is_null() {
            warn!("Failed to resolve GObject signal helpers for GTK overlay setup");
            return;
        }

        let g_signal_lookup: GSignalLookupFn = unsafe { std::mem::transmute(lookup_ptr) };
        let g_signal_handlers_disconnect_matched: GSignalHandlersDisconnectMatchedFn =
            unsafe { std::mem::transmute(disconnect_ptr) };

        for child in vbox.children() {
            let gtype = child.type_().into_glib();
            let instance = child.as_ptr().cast::<c_void>();
            for signal_name in [
                b"button-press-event\0".as_slice(),
                b"motion-notify-event\0".as_slice(),
                b"leave-notify-event\0".as_slice(),
            ] {
                let signal_id = unsafe { g_signal_lookup(signal_name.as_ptr().cast(), gtype) };
                if signal_id != 0 {
                    unsafe {
                        g_signal_handlers_disconnect_matched(
                            instance,
                            G_SIGNAL_MATCH_ID,
                            signal_id,
                            0,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        );
                    }
                }
            }
        }
    }

    pub(super) struct LinuxGlSurface {
        gl_area_weak: Mutex<glib::SendWeakRef<gtk::GLArea>>,
        visible: Arc<AtomicBool>,
        inner: Arc<Mutex<LinuxRenderInner>>,
    }

    impl LinuxGlSurface {
        pub(super) fn create(
            app_handle: &tauri::AppHandle,
            display_backend: LinuxDisplayBackend,
        ) -> Result<Self, String> {
            let window = app_handle
                .get_webview_window("main")
                .ok_or_else(|| "Main webview window unavailable for GTK video surface".to_string())?;
            let gtk_window = window
                .gtk_window()
                .map_err(|err| format!("Failed to acquire GTK window: {err}"))?;
            let vbox = window
                .default_vbox()
                .map_err(|err| format!("Failed to acquire GTK default vbox: {err}"))?;

            let gl_area = gtk::GLArea::new();
            gl_area.set_auto_render(false);
            gl_area.set_has_alpha(false);
            gl_area.set_has_depth_buffer(false);
            gl_area.set_has_stencil_buffer(false);
            gl_area.set_hexpand(true);
            gl_area.set_vexpand(true);

            vbox.set_hexpand(true);
            vbox.set_vexpand(true);
            vbox.set_halign(gtk::Align::Fill);
            vbox.set_valign(gtk::Align::Fill);

            let overlay = gtk::Overlay::new();
            overlay.set_hexpand(true);
            overlay.set_vexpand(true);

            // tauri-runtime-wry attaches undecorated resize signal handlers on the WebView that
            // assume `webview.parent().parent()` is `gtk::Window`. Reparenting `vbox` inside
            // `GtkOverlay` violates that assumption and panics on click; Nira handles edge
            // resizing via `WindowResizeRegions.vue` (`startResizeDragging`).
            disconnect_undecorated_resize_handlers(&vbox);

            if vbox.parent().as_ref() == Some(gtk_window.upcast_ref::<gtk::Widget>()) {
                gtk_window.remove(&vbox);
            }
            overlay.add(&gl_area);
            overlay.add_overlay(&vbox);
            overlay.set_overlay_pass_through(&vbox, false);
            gtk_window.add(&overlay);

            gl_area.show();
            vbox.show();
            overlay.show();

            let visible = Arc::new(AtomicBool::new(false));
            let inner = Arc::new(Mutex::new(LinuxRenderInner {
                display_backend,
                mpv_ctx: std::ptr::null_mut(),
                render_ctx: std::ptr::null_mut(),
                update_ctx: std::ptr::null_mut(),
                update_alive: Arc::new(AtomicBool::new(false)),
            }));

            {
                let inner_realize = inner.clone();
                gl_area.connect_realize(move |area| {
                    area.make_current();
                    if let Some(err) = area.error() {
                        error!("GtkGLArea realization error: {err}");
                        return;
                    }
                    if let Ok(mut guard) = inner_realize.lock() {
                        if let Err(err) = guard.ensure_render_context(area) {
                            error!("{err}");
                        }
                    }
                });
            }

            {
                let inner_render = inner.clone();
                let visible_render = visible.clone();
                gl_area.connect_render(move |area, _gl_context| {
                    if let Some(err) = area.error() {
                        warn!("GtkGLArea render error: {err}");
                        return glib::Propagation::Stop;
                    }
                    let Ok(mut guard) = inner_render.lock() else {
                        return glib::Propagation::Stop;
                    };
                    if guard.render_ctx.is_null() && !guard.mpv_ctx.is_null() {
                        if let Err(err) = guard.ensure_render_context(area) {
                            error!("{err}");
                            clear_gl_black();
                            return glib::Propagation::Stop;
                        }
                    }

                    let render_ctx = guard.render_ctx;
                    if !visible_render.load(Ordering::Acquire) || render_ctx.is_null() {
                        clear_gl_black();
                        return glib::Propagation::Stop;
                    }

                    unsafe {
                        mpv_render_context_update(render_ctx);
                    }

                    let scale = area.scale_factor().max(1);
                    let width = area.allocated_width().max(1).saturating_mul(scale);
                    let height = area.allocated_height().max(1).saturating_mul(scale);
                    let mut fbo_param = mpv_opengl_fbo {
                        fbo: current_fbo_id(),
                        w: width,
                        h: height,
                        internal_format: 0,
                    };
                    let mut flip_y: c_int = 1;
                    let mut params = [
                        mpv_render_param {
                            r#type: mpv_render_param_type::MPV_RENDER_PARAM_OPENGL_FBO,
                            data: (&mut fbo_param as *mut mpv_opengl_fbo).cast(),
                        },
                        mpv_render_param {
                            r#type: mpv_render_param_type::MPV_RENDER_PARAM_FLIP_Y,
                            data: (&mut flip_y as *mut c_int).cast(),
                        },
                        mpv_render_param {
                            r#type: mpv_render_param_type::MPV_RENDER_PARAM_INVALID,
                            data: std::ptr::null_mut(),
                        },
                    ];

                    let render_err =
                        unsafe { mpv_render_context_render(render_ctx, params.as_mut_ptr()) };
                    if render_err < 0 {
                        warn!("mpv_render_context_render failed (error code: {render_err})");
                    }
                    glib::Propagation::Stop
                });
            }

            {
                let inner_unrealize = inner.clone();
                gl_area.connect_unrealize(move |area| {
                    area.make_current();
                    if let Ok(mut guard) = inner_unrealize.lock() {
                        guard.free_render_context();
                    }
                });
            }

            Ok(Self {
                gl_area_weak: Mutex::new(gl_area.downgrade().into()),
                visible,
                inner,
            })
        }

        pub(super) fn attach_mpv_context(&self, mpv_ctx: *mut c_void) -> Result<(), String> {
            let area = self.upgrade_gl_area();
            let mut guard = self
                .inner
                .lock()
                .map_err(|err| format!("Failed to lock Linux GL surface state: {err}"))?;
            guard.mpv_ctx = mpv_ctx;
            if let Some(area) = area.filter(|area| area.is_realized()) {
                area.make_current();
                if let Some(err) = area.error() {
                    return Err(format!("GtkGLArea context error: {err}"));
                }
                guard.ensure_render_context(&area)?;
            }
            Ok(())
        }

        pub(super) fn release_mpv_context(&self) {
            if glib::MainContext::default().is_owner() {
                self.release_on_main_thread();
                return;
            }
            let weak = self
                .gl_area_weak
                .lock()
                .ok()
                .map(|guard| guard.clone());
            let inner = self.inner.clone();
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            glib::MainContext::default().invoke(move || {
                if let Some(area) = weak.and_then(|w| w.upgrade()) {
                    if area.is_realized() {
                        area.make_current();
                    }
                }
                if let Ok(mut guard) = inner.lock() {
                    guard.free_render_context();
                    guard.mpv_ctx = std::ptr::null_mut();
                }
                let _ = tx.send(());
            });
            let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
        }

        fn release_on_main_thread(&self) {
            if let Some(area) = self.upgrade_gl_area() {
                if area.is_realized() {
                    area.make_current();
                }
            }
            if let Ok(mut guard) = self.inner.lock() {
                guard.free_render_context();
                guard.mpv_ctx = std::ptr::null_mut();
            }
        }

        pub(super) fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            self.queue_render();
        }

        pub(super) fn queue_render(&self) {
            if glib::MainContext::default().is_owner() {
                if let Some(area) = self.upgrade_gl_area() {
                    area.queue_render();
                }
                return;
            }
            let Ok(weak) = self.gl_area_weak.lock().map(|guard| guard.clone()) else {
                return;
            };
            glib::MainContext::default().invoke(move || {
                if let Some(area) = weak.upgrade() {
                    area.queue_render();
                }
            });
        }

        fn upgrade_gl_area(&self) -> Option<gtk::GLArea> {
            self.gl_area_weak
                .lock()
                .ok()
                .and_then(|guard| guard.upgrade())
        }
    }

    impl Drop for LinuxGlSurface {
        fn drop(&mut self) {
            self.release_mpv_context();
        }
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Once};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
        RegisterClassExW, SetWindowLongPtrW, SetWindowPos, CS_HREDRAW, CS_OWNDC, CS_VREDRAW,
        GWL_STYLE, HTTRANSPARENT, HWND_BOTTOM, MA_NOACTIVATE, SWP_HIDEWINDOW, SWP_NOACTIVATE,
        SWP_SHOWWINDOW, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
    };

    const VIDEO_SURFACE_CLASS_NAME: &str = "NiraWin32VideoSurface";

    pub(super) struct Win32ChildSurface {
        pub(super) child_hwnd: isize,
        parent_hwnd: isize,
        app_handle: tauri::AppHandle,
        ui_thread_id: std::thread::ThreadId,
        visible: Arc<AtomicBool>,
        alive: Arc<AtomicBool>,
    }

    fn to_wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain(Some(0)).collect()
    }

    unsafe extern "system" fn video_surface_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn ensure_video_surface_class_registered() {
        static REGISTER_ONCE: Once = Once::new();
        REGISTER_ONCE.call_once(|| {
            let class_name = to_wide(VIDEO_SURFACE_CLASS_NAME);
            unsafe {
                let hinstance = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW | CS_OWNDC,
                    lpfnWndProc: Some(video_surface_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: CreateSolidBrush(0),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                    hIconSm: std::ptr::null_mut(),
                };
                RegisterClassExW(&wc);
            }
        });
    }

    fn ensure_parent_clips_children(parent_hwnd: isize) {
        if parent_hwnd == 0 {
            return;
        }
        unsafe {
            let hwnd = parent_hwnd as HWND;
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let clip_children = WS_CLIPCHILDREN as isize;
            if (style & clip_children) == 0 {
                SetWindowLongPtrW(hwnd, GWL_STYLE, style | clip_children);
            }
        }
    }

    fn query_surface_bounds(
        parent_hwnd: isize,
        fallback_width: u32,
        fallback_height: u32,
    ) -> (i32, i32) {
        let mut rect = RECT::default();
        if parent_hwnd != 0 && unsafe { GetClientRect(parent_hwnd as HWND, &mut rect) } != 0 {
            let width = rect.right.saturating_sub(rect.left);
            let height = rect.bottom.saturating_sub(rect.top);
            if width > 0 && height > 0 {
                return (width, height);
            }
        }
        (
            i32::try_from(fallback_width.max(1)).unwrap_or(i32::MAX),
            i32::try_from(fallback_height.max(1)).unwrap_or(i32::MAX),
        )
    }

    fn sync_surface_geometry_and_visibility(
        parent_hwnd: isize,
        child_hwnd: isize,
        visible: bool,
        fallback_width: u32,
        fallback_height: u32,
    ) {
        if child_hwnd == 0 {
            return;
        }
        ensure_parent_clips_children(parent_hwnd);
        let (width, height) = query_surface_bounds(parent_hwnd, fallback_width, fallback_height);
        let flags = SWP_NOACTIVATE | if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        unsafe {
            SetWindowPos(
                child_hwnd as HWND,
                HWND_BOTTOM,
                0,
                0,
                width,
                height,
                flags,
            );
        }
    }

    impl Win32ChildSurface {
        pub(super) fn create(
            parent_hwnd: isize,
            app_handle: &tauri::AppHandle,
            initial_width: u32,
            initial_height: u32,
        ) -> Result<Self, String> {
            ensure_video_surface_class_registered();
            ensure_parent_clips_children(parent_hwnd);

            let class_name = to_wide(VIDEO_SURFACE_CLASS_NAME);
            let title = to_wide("");
            let (width, height) = query_surface_bounds(parent_hwnd, initial_width, initial_height);

            // Omit WS_CLIPSIBLINGS: WebView2 (Chrome_WidgetWin_0) covers the client area
            // above this surface, so WS_CLIPSIBLINGS would clip the video surface to empty.
            let hwnd = unsafe {
                let hinstance = GetModuleHandleW(std::ptr::null());
                CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_CHILD | WS_CLIPCHILDREN,
                    0,
                    0,
                    width,
                    height,
                    parent_hwnd as HWND,
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                return Err("Failed to create Win32 child video window".to_string());
            }

            let child_hwnd = hwnd as isize;
            sync_surface_geometry_and_visibility(
                parent_hwnd,
                child_hwnd,
                false,
                initial_width,
                initial_height,
            );

            Ok(Self {
                child_hwnd,
                parent_hwnd,
                app_handle: app_handle.clone(),
                ui_thread_id: std::thread::current().id(),
                visible: Arc::new(AtomicBool::new(false)),
                alive: Arc::new(AtomicBool::new(true)),
            })
        }

        pub(super) fn resize(&self, width: u32, height: u32) {
            self.dispatch_sync(width, height);
        }

        pub(super) fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            self.dispatch_sync(1, 1);
        }

        fn dispatch_sync(&self, fallback_width: u32, fallback_height: u32) {
            if !self.alive.load(Ordering::Acquire) || self.child_hwnd == 0 {
                return;
            }
            if std::thread::current().id() == self.ui_thread_id {
                sync_surface_geometry_and_visibility(
                    self.parent_hwnd,
                    self.child_hwnd,
                    self.visible.load(Ordering::Acquire),
                    fallback_width,
                    fallback_height,
                );
                return;
            }
            let parent_hwnd = self.parent_hwnd;
            let child_hwnd = self.child_hwnd;
            let visible = self.visible.clone();
            let alive = self.alive.clone();
            let _ = self.app_handle.run_on_main_thread(move || {
                if alive.load(Ordering::Acquire) {
                    sync_surface_geometry_and_visibility(
                        parent_hwnd,
                        child_hwnd,
                        visible.load(Ordering::Acquire),
                        fallback_width,
                        fallback_height,
                    );
                }
            });
        }
    }

    impl Drop for Win32ChildSurface {
        fn drop(&mut self) {
            self.alive.store(false, Ordering::Release);
            let child_hwnd = self.child_hwnd;
            if child_hwnd == 0 {
                return;
            }
            if std::thread::current().id() == self.ui_thread_id {
                unsafe {
                    DestroyWindow(child_hwnd as HWND);
                }
            } else {
                let _ = self.app_handle.run_on_main_thread(move || unsafe {
                    DestroyWindow(child_hwnd as HWND);
                });
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod appkit {
    use std::ffi::c_void;

    pub(super) struct AppKitSurface {
        pub(super) view_ptr: isize,
    }

    impl AppKitSurface {
        pub(super) fn create(ns_view: *const c_void) -> Self {
            Self {
                view_ptr: ns_view as isize,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        select_upstream_render_mode, NativeRenderTarget, SurfaceError, UpstreamRenderMode,
        X11HandleKind,
    };
    use raw_window_handle::{RawWindowHandle, WaylandWindowHandle, XlibWindowHandle};
    use std::ffi::c_void;
    use std::ptr::NonNull;

    #[test]
    fn selects_linux_gl_render_context_for_x11_handle() {
        let target = NativeRenderTarget::X11 {
            window_id: 0x1234,
            display: None,
            kind: X11HandleKind::Xlib,
        };
        assert_eq!(
            select_upstream_render_mode(target),
            UpstreamRenderMode::LinuxGlRenderContext
        );
    }

    #[test]
    fn selects_linux_gl_render_context_for_wayland_handle() {
        let target = NativeRenderTarget::Wayland {
            surface: 0x1 as *const c_void,
            display: 0x2 as *const c_void,
        };
        assert_eq!(
            select_upstream_render_mode(target),
            UpstreamRenderMode::LinuxGlRenderContext
        );
    }

    #[test]
    fn rejects_zero_xlib_window_id() {
        let handle = RawWindowHandle::Xlib(XlibWindowHandle::new(0));
        assert_eq!(
            NativeRenderTarget::from_raw_handles(handle, None),
            Err(SurfaceError::NullHandle("Xlib"))
        );
    }

    #[test]
    fn rejects_wayland_surface_without_display() {
        let surface = NonNull::new(0x1234 as *mut c_void).expect("non-null test pointer");
        let handle = RawWindowHandle::Wayland(WaylandWindowHandle::new(surface));
        assert_eq!(
            NativeRenderTarget::from_raw_handles(handle, None),
            Err(SurfaceError::MissingWaylandDisplay)
        );
    }

    #[test]
    fn selects_win32_wid_mode() {
        let target = NativeRenderTarget::Win32 { hwnd: 99 };
        assert_eq!(select_upstream_render_mode(target), UpstreamRenderMode::Win32Wid);
    }
}
