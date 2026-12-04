#[cfg(target_os = "macos")]
use crate::AppState;
#[cfg(target_os = "macos")]
use std::error::Error;

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::{c_void, CStr};
    use std::io;
    use std::ptr::NonNull;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{mpsc, Mutex};
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
    use tauri::{Emitter, Manager};

    use crate::protocol::{CommandEnvelopeDto, PlaybackCommandDto};
    use block2::ffi as block_ffi;
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_app_kit::NSAutoresizingMaskOptions;
    use objc2_app_kit::NSAppearance;
    use objc2_app_kit::NSAppearanceNameAqua;
    use objc2_app_kit::NSAppearanceNameDarkAqua;
    use objc2_app_kit::NSColor;
    use objc2_app_kit::NSView;
    use objc2_app_kit::NSVisualEffectBlendingMode;
    use objc2_app_kit::NSVisualEffectMaterial;
    use objc2_app_kit::NSVisualEffectState;
    use objc2_app_kit::NSVisualEffectView;
    use objc2_app_kit::NSWindowButton;
    use objc2_app_kit::NSWindowOrderingMode;
    use objc2_app_kit::NSWindowStyleMask;
    use objc2_app_kit::NSWindowTitleVisibility;
    use objc2_app_kit::{
        NSWindowWillEnterFullScreenNotification, NSWindowWillExitFullScreenNotification,
    };
    use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
    use objc2_foundation::{MainThreadMarker, NSNotification, NSNotificationCenter, NSString};

    #[link(name = "MediaPlayer", kind = "framework")]
    unsafe extern "C" {
        static MPMediaItemPropertyTitle: *const AnyObject;
        static MPMediaItemPropertyPlaybackDuration: *const AnyObject;
        static MPMediaItemPropertyArtwork: *const AnyObject;
        static MPNowPlayingInfoPropertyElapsedPlaybackTime: *const AnyObject;
        static MPNowPlayingInfoPropertyPlaybackRate: *const AnyObject;
    }

    pub(crate) struct FullscreenObserversRaw {
        pub(crate) enter_observer: usize,
        pub(crate) exit_observer: usize,
        pub(crate) enter_block: usize,
        pub(crate) exit_block: usize,
    }

    #[derive(Clone, Copy)]
    struct RemoteCommandBindingRaw {
        command_ptr: usize,
        target_token_ptr: usize,
        block_ptr: usize,
    }

    #[derive(Clone, Copy)]
    struct MacPipWindowSnapshot {
        frame: CGRect,
        style_mask: usize,
        level: isize,
        collection_behavior: usize,
        title_visibility: isize,
        titlebar_transparent: bool,
        has_aspect_ratio: bool,
        aspect_ratio: CGSize,
    }

    #[derive(Default)]
    struct MacPipState {
        enabled: bool,
        video_w: f64,
        video_h: f64,
        snapshot: Option<MacPipWindowSnapshot>,
    }

    #[derive(Default)]
    struct NowPlayingArtworkCache {
        artwork_path: Option<String>,
        artwork_obj: usize,
    }

    #[derive(Default)]
    pub(crate) struct PlatformState {
        pub(crate) fullscreen_observers: Mutex<Option<FullscreenObserversRaw>>,
        remote_command_bindings: Mutex<Vec<RemoteCommandBindingRaw>>,
        now_playing_artwork: Mutex<NowPlayingArtworkCache>,
        pip_state: Mutex<MacPipState>,
    }

    const APP_MENU_CHECK_UPDATE_ITEM_ID: &str = "app.check-update";
    const OPEN_SETTINGS_PANEL_EVENT: &str = "nira-open-settings-panel";
    const WINDOW_VIBRANCY_VIEW_IDENTIFIER: &str = "nira-window-vibrancy-background";
    const MAIN_WINDOW_LABEL: &str = "main";
    const PIP_DEFAULT_ASPECT: f64 = 16.0 / 9.0;
    const PIP_MIN_WIDTH: f64 = 300.0;
    const PIP_MAX_WIDTH: f64 = 640.0;
    const PIP_SCREEN_WIDTH_FACTOR: f64 = 0.28;
    const PIP_SCREEN_HEIGHT_FACTOR: f64 = 0.42;
    const PIP_MARGIN: f64 = 20.0;
    const NS_FLOATING_WINDOW_LEVEL: isize = 3;
    const MP_NOW_PLAYING_PLAYBACK_STATE_PLAYING: usize = 1;
    const MP_NOW_PLAYING_PLAYBACK_STATE_PAUSED: usize = 2;
    const MP_NOW_PLAYING_PLAYBACK_STATE_STOPPED: usize = 3;
    const MP_REMOTE_COMMAND_HANDLER_STATUS_SUCCESS: isize = 0;

    static MEDIA_REMOTE_SEQ: AtomicU64 = AtomicU64::new(1);

    struct PendingNowPlayingStatusUpdate {
        scheduled: bool,
        dirty: bool,
    }

    static PENDING_NOW_PLAYING_STATUS_UPDATE: Mutex<PendingNowPlayingStatusUpdate> =
        Mutex::new(PendingNowPlayingStatusUpdate {
            scheduled: false,
            dirty: false,
        });

    struct NowPlayingPayload {
        title: String,
        duration: f64,
        position: f64,
        is_playing: bool,
        artwork_path: Option<String>,
    }

    impl NowPlayingPayload {
        fn from_state(state: &tauri::State<'_, AppState>) -> Result<Self, String> {
            let snapshot = state.now_playing.lock().map_err(|e| e.to_string())?.clone();
            Ok(Self {
                title: snapshot
                    .title
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "Nira".to_string()),
                duration: snapshot.duration.unwrap_or(0.0),
                position: snapshot.position.max(0.0),
                is_playing: snapshot.is_playing,
                artwork_path: snapshot.artwork_path.filter(|value| !value.is_empty()),
            })
        }
    }

    fn run_on_main_thread_async(
        app_handle: &tauri::AppHandle,
        task: impl FnOnce() + Send + 'static,
    ) -> bool {
        app_handle.clone().run_on_main_thread(task).is_ok()
    }

    fn run_on_main_thread_sync<T: Send + 'static>(
        app_handle: &tauri::AppHandle,
        task: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = mpsc::channel::<Result<T, String>>();
        app_handle
            .clone()
            .run_on_main_thread(move || {
                let _ = tx.send(task());
            })
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    unsafe fn objc_retain(obj: *mut AnyObject) -> usize {
        if obj.is_null() {
            return 0;
        }
        let retained: *mut AnyObject = msg_send![obj, retain];
        retained as usize
    }

    unsafe fn objc_release_raw(raw: usize) {
        if raw != 0 {
            let _: () = msg_send![raw as *mut AnyObject, release];
        }
    }

    fn release_block_raw(raw: usize) {
        if raw != 0 {
            unsafe {
                block_ffi::_Block_release(raw as *mut c_void);
            }
        }
    }

    unsafe fn find_window_vibrancy_view(content_view: &NSView) -> Option<Retained<NSView>> {
        let target_identifier = NSString::from_str(WINDOW_VIBRANCY_VIEW_IDENTIFIER);
        let subviews = content_view.subviews();
        let count = subviews.count();

        for index in 0..count {
            let subview = subviews.objectAtIndex(index);
            let identifier: *mut NSString = msg_send![&*subview, identifier];
            if identifier.is_null() {
                continue;
            }

            let matches_identifier: bool =
                msg_send![identifier, isEqualToString: &*target_identifier];
            if matches_identifier {
                return Some(subview);
            }
        }

        None
    }

    unsafe fn configure_window_vibrancy_view(view: &AnyObject, frame: objc2_foundation::NSRect) {
        let _: () = msg_send![view, setFrame: frame];
        let _: () = msg_send![
            view,
            setAutoresizingMask: NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable
        ];
        let _: () = msg_send![
            view,
            setMaterial: NSVisualEffectMaterial::UnderWindowBackground
        ];
        let _: () = msg_send![view, setBlendingMode: NSVisualEffectBlendingMode::BehindWindow];
        let _: () = msg_send![view, setState: NSVisualEffectState::Active];
        let _: () = msg_send![view, setEmphasized: false];
    }

    unsafe fn install_window_vibrancy_background(
        ns_window: &objc2_app_kit::NSWindow,
    ) -> Result<(), String> {
        ns_window.setOpaque(false);
        ns_window.setBackgroundColor(Some(&NSColor::clearColor()));

        let content_view = ns_window
            .contentView()
            .ok_or("Window has no content view for vibrancy background")?;
        let content_bounds = content_view.bounds();
        content_view.setAutoresizesSubviews(true);

        if let Some(existing_view) = find_window_vibrancy_view(&content_view) {
            let existing_object = &*existing_view as *const NSView as *const AnyObject;
            configure_window_vibrancy_view(
                existing_object
                    .as_ref()
                    .ok_or("Invalid existing vibrancy view pointer")?,
                content_bounds,
            );
            return Ok(());
        }

        let mtm = MainThreadMarker::new().ok_or("Vibrancy install is not on main thread")?;
        let vibrancy_view = NSVisualEffectView::new(mtm);
        configure_window_vibrancy_view(&vibrancy_view, content_bounds);

        let identifier = NSString::from_str(WINDOW_VIBRANCY_VIEW_IDENTIFIER);
        let _: () = msg_send![&*vibrancy_view, setIdentifier: &*identifier];
        content_view.addSubview_positioned_relativeTo(
            &vibrancy_view,
            NSWindowOrderingMode::Below,
            None,
        );

        Ok(())
    }

    unsafe fn apply_native_window_theme(
        ns_window: &objc2_app_kit::NSWindow,
        theme: Option<&str>,
    ) {
        let appearance_name = match theme {
            Some("dark") | Some("graphite") => Some(NSAppearanceNameDarkAqua),
            Some("light") => Some(NSAppearanceNameAqua),
            _ => None,
        };
        let appearance = appearance_name.and_then(NSAppearance::appearanceNamed);
        let appearance_ref = appearance.as_deref();
        let _: () = msg_send![ns_window, setAppearance: appearance_ref];
    }

    unsafe fn walk_layer_metal_layers(
        layer: *mut AnyObject,
        metal_class: &AnyClass,
        visitor: &mut impl FnMut(*mut AnyObject),
    ) {
        if layer.is_null() {
            return;
        }
        let is_metal: Bool = msg_send![layer, isKindOfClass: metal_class];
        if is_metal.as_bool() {
            visitor(layer);
        }
        let sublayers: *mut AnyObject = msg_send![layer, sublayers];
        if sublayers.is_null() {
            return;
        }
        let count: usize = msg_send![sublayers, count];
        for idx in 0..count {
            let sublayer: *mut AnyObject = msg_send![sublayers, objectAtIndex: idx];
            walk_layer_metal_layers(sublayer, metal_class, visitor);
        }
    }

    unsafe fn sync_metal_layers_on_ns_view(ns_view: &NSView) {
        let Some(metal_class) = AnyClass::get(c"CAMetalLayer") else {
            return;
        };
        let root_layer: *mut AnyObject = msg_send![ns_view, layer];
        if root_layer.is_null() {
            return;
        }
        let bounds: CGRect = msg_send![ns_view, bounds];
        let backing_scale: CGFloat = match ns_view.window() {
            Some(window) => msg_send![&*window, backingScaleFactor],
            None => 1.0,
        };
        let scale = if backing_scale > 0.0 { backing_scale } else { 1.0 };

        // Resize CAMetalLayer instances attached directly to the video container layer without
        // disturbing WKWebView internal sublayers.
        let sublayers: *mut AnyObject = msg_send![root_layer, sublayers];
        if !sublayers.is_null() {
            let count: usize = msg_send![sublayers, count];
            for idx in 0..count {
                let sublayer: *mut AnyObject = msg_send![sublayers, objectAtIndex: idx];
                if sublayer.is_null() {
                    continue;
                }
                let is_metal: Bool = msg_send![sublayer, isKindOfClass: metal_class];
                if is_metal.as_bool() {
                    let _: () = msg_send![sublayer, setFrame: bounds];
                    let _: () = msg_send![sublayer, setContentsScale: scale];
                }
            }
        }
    }

    unsafe fn set_hdr_on_ns_view(ns_view: &NSView, enabled: bool) {
        let Some(metal_class) = AnyClass::get(c"CAMetalLayer") else {
            return;
        };
        let root_layer: *mut AnyObject = msg_send![ns_view, layer];
        walk_layer_metal_layers(root_layer, metal_class, &mut |metal_layer| {
            let _: () = msg_send![metal_layer, setWantsExtendedDynamicRangeContent: enabled];
        });
    }

    pub(crate) fn sync_mpv_metal_layer_geometry(window: &tauri::WebviewWindow) {
        let app_handle = window.app_handle();
        let window = window.clone();
        let _ = app_handle.run_on_main_thread(move || unsafe {
            let Ok(ns_view_ptr) = window.ns_view() else {
                return;
            };
            if let Some(ns_view) = (ns_view_ptr as *mut NSView).as_ref() {
                sync_metal_layers_on_ns_view(ns_view);
            }
        });
    }

    pub(crate) fn set_mpv_hdr_output(window: &tauri::WebviewWindow, enabled: bool) {
        let app_handle = window.app_handle();
        let window = window.clone();
        let _ = app_handle.run_on_main_thread(move || unsafe {
            let Ok(ns_view_ptr) = window.ns_view() else {
                return;
            };
            if let Some(ns_view) = (ns_view_ptr as *mut NSView).as_ref() {
                set_hdr_on_ns_view(ns_view, enabled);
            }
        });
    }

    unsafe fn create_mp_media_artwork(artwork_path: &str) -> Option<usize> {
        let image_class = AnyClass::get(c"NSImage")?;
        let artwork_class = AnyClass::get(c"MPMediaItemArtwork")?;
        let path_ns = NSString::from_str(artwork_path);

        let image_alloc: *mut AnyObject = msg_send![image_class, alloc];
        let image: *mut AnyObject = msg_send![image_alloc, initWithContentsOfFile: &*path_ns];
        if image.is_null() {
            return None;
        }

        let size: CGSize = msg_send![image, size];
        let bounds_size = CGSize {
            width: if size.width > 0.0 { size.width } else { 512.0 },
            height: if size.height > 0.0 { size.height } else { 512.0 },
        };
        let retained_image = objc_retain(image);
        let _: () = msg_send![image, release];
        if retained_image == 0 {
            return None;
        }

        struct OwnedImage(usize);
        impl Drop for OwnedImage {
            fn drop(&mut self) {
                unsafe { objc_release_raw(self.0) };
            }
        }
        let owned = OwnedImage(retained_image);
        let handler_block = RcBlock::new(move |_requested_size: CGSize| -> *mut AnyObject {
            owned.0 as *mut AnyObject
        });

        let artwork_alloc: *mut AnyObject = msg_send![artwork_class, alloc];
        let artwork: *mut AnyObject = msg_send![
            artwork_alloc,
            initWithBoundsSize: bounds_size,
            requestHandler: &*handler_block
        ];
        if artwork.is_null() {
            return None;
        }
        Some(artwork as usize)
    }

    unsafe fn resolve_cached_artwork(
        app_handle: &tauri::AppHandle,
        artwork_path: Option<&str>,
        allow_create: bool,
    ) -> usize {
        let Some(state) = app_handle.try_state::<PlatformState>() else {
            return 0;
        };
        let Ok(mut cache) = state.now_playing_artwork.lock() else {
            return 0;
        };

        if let Some(requested_path) = artwork_path {
            if cache.artwork_path.as_deref() == Some(requested_path) && cache.artwork_obj != 0 {
                return cache.artwork_obj;
            }
            if allow_create {
                let old_obj = cache.artwork_obj;
                cache.artwork_obj = 0;
                cache.artwork_path = None;
                objc_release_raw(old_obj);
                if let Some(created) = create_mp_media_artwork(requested_path) {
                    cache.artwork_path = Some(requested_path.to_string());
                    cache.artwork_obj = created;
                    return created;
                }
            }
            return 0;
        }

        if allow_create {
            let old_obj = cache.artwork_obj;
            cache.artwork_obj = 0;
            cache.artwork_path = None;
            objc_release_raw(old_obj);
            0
        } else {
            cache.artwork_obj
        }
    }

    unsafe fn update_mp_now_playing_center(
        app_handle: &tauri::AppHandle,
        title: &str,
        duration: f64,
        position: f64,
        is_playing: bool,
        artwork_path: Option<&str>,
        allow_create_artwork: bool,
    ) {
        let Some(center_class) = AnyClass::get(c"MPNowPlayingInfoCenter") else {
            return;
        };
        let Some(dict_class) = AnyClass::get(c"NSMutableDictionary") else {
            return;
        };
        let Some(number_class) = AnyClass::get(c"NSNumber") else {
            return;
        };

        let center: *mut AnyObject = msg_send![center_class, defaultCenter];
        if center.is_null() {
            return;
        }
        let info: *mut AnyObject = msg_send![dict_class, dictionary];
        if info.is_null() {
            return;
        }

        let title_ns = NSString::from_str(title);
        if !MPMediaItemPropertyTitle.is_null() {
            let _: () = msg_send![info, setObject: &*title_ns, forKey: MPMediaItemPropertyTitle];
        }
        if duration.is_finite() && duration > 0.0 && !MPMediaItemPropertyPlaybackDuration.is_null() {
            let num: *mut AnyObject = msg_send![number_class, numberWithDouble: duration];
            let _: () = msg_send![info, setObject: num, forKey: MPMediaItemPropertyPlaybackDuration];
        }
        if position.is_finite() && !MPNowPlayingInfoPropertyElapsedPlaybackTime.is_null() {
            let num: *mut AnyObject = msg_send![number_class, numberWithDouble: position.max(0.0)];
            let _: () = msg_send![
                info,
                setObject: num,
                forKey: MPNowPlayingInfoPropertyElapsedPlaybackTime
            ];
        }
        if !MPNowPlayingInfoPropertyPlaybackRate.is_null() {
            let rate = if is_playing { 1.0_f64 } else { 0.0_f64 };
            let num: *mut AnyObject = msg_send![number_class, numberWithDouble: rate];
            let _: () = msg_send![info, setObject: num, forKey: MPNowPlayingInfoPropertyPlaybackRate];
        }
        if !MPMediaItemPropertyArtwork.is_null() {
            let artwork_raw =
                resolve_cached_artwork(app_handle, artwork_path, allow_create_artwork);
            if artwork_raw != 0 {
                let _: () = msg_send![
                    info,
                    setObject: artwork_raw as *mut AnyObject,
                    forKey: MPMediaItemPropertyArtwork
                ];
            }
        }

        let _: () = msg_send![center, setNowPlayingInfo: info];
        let playback_state = if is_playing {
            MP_NOW_PLAYING_PLAYBACK_STATE_PLAYING
        } else {
            MP_NOW_PLAYING_PLAYBACK_STATE_PAUSED
        };
        let _: () = msg_send![center, setPlaybackState: playback_state];
    }

    fn dispatch_remote_playback_command(app_handle: &tauri::AppHandle, command: PlaybackCommandDto) {
        let app = app_handle.clone();
        tauri::async_runtime::spawn(async move {
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            let seq = MEDIA_REMOTE_SEQ.fetch_add(1, Ordering::Relaxed);
            let session_id = state.playback_state.current().playback_session_id;
            let envelope = CommandEnvelopeDto {
                command_id: format!("macos-media-remote-{seq}"),
                client_id: "macos-media-remote".to_string(),
                playback_session_id: session_id,
                command,
            };
            if crate::core::playback_service::PlaybackService::is_navigation_command(
                &envelope.command,
            ) {
                let _ = crate::commands::navigation::execute_navigation_envelope(
                    &app, &state, envelope,
                )
                .await;
            } else if state
                .playback_service
                .execute(&app, &state, envelope)
                .await
                .is_ok()
            {
                crate::commands::playback::emit_playback_snapshot(
                    &app,
                    &state.playback_state.current(),
                );
            }
        });
    }

    unsafe fn attach_remote_command(
        center: *mut AnyObject,
        selector_name: &std::ffi::CStr,
        bindings: &mut Vec<RemoteCommandBindingRaw>,
        app_handle: &tauri::AppHandle,
        make_command: impl Fn(&tauri::AppHandle, *mut AnyObject) -> Option<PlaybackCommandDto>
            + Send
            + Sync
            + 'static,
    ) {
        let sel = objc2::runtime::Sel::register(selector_name);
        let command: *mut AnyObject = msg_send![center, performSelector: sel];
        if command.is_null() {
            return;
        }
        let _: () = msg_send![command, setEnabled: true];

        let app = app_handle.clone();
        let block = RcBlock::new(move |event: *mut AnyObject| -> isize {
            if let Some(cmd) = make_command(&app, event) {
                dispatch_remote_playback_command(&app, cmd);
            }
            MP_REMOTE_COMMAND_HANDLER_STATUS_SUCCESS
        });

        let target_token: *mut AnyObject = msg_send![command, addTargetWithHandler: &*block];
        let command_retained = objc_retain(command);
        let token_retained = objc_retain(target_token);
        let block_raw = RcBlock::into_raw(block) as usize;
        bindings.push(RemoteCommandBindingRaw {
            command_ptr: command_retained,
            target_token_ptr: token_retained,
            block_ptr: block_raw,
        });
    }

    fn register_media_remote(app_handle: &tauri::AppHandle) {
        let app_handle_cl = app_handle.clone();
        let _ = run_on_main_thread_async(app_handle, move || unsafe {
            let Some(center_class) = AnyClass::get(c"MPRemoteCommandCenter") else {
                return;
            };
            let center: *mut AnyObject = msg_send![center_class, sharedCommandCenter];
            if center.is_null() {
                return;
            }

            let mut bindings = Vec::new();
            attach_remote_command(
                center,
                c"playCommand",
                &mut bindings,
                &app_handle_cl,
                |_, _| Some(PlaybackCommandDto::SetPaused { paused: false }),
            );
            attach_remote_command(
                center,
                c"pauseCommand",
                &mut bindings,
                &app_handle_cl,
                |_, _| Some(PlaybackCommandDto::SetPaused { paused: true }),
            );
            attach_remote_command(
                center,
                c"togglePlayPauseCommand",
                &mut bindings,
                &app_handle_cl,
                |app, _| {
                    let is_playing = app
                        .try_state::<AppState>()
                        .map(|state| state.playback_state.current().is_playing)
                        .unwrap_or(false);
                    Some(PlaybackCommandDto::SetPaused { paused: is_playing })
                },
            );
            attach_remote_command(
                center,
                c"nextTrackCommand",
                &mut bindings,
                &app_handle_cl,
                |_, _| Some(PlaybackCommandDto::Next),
            );
            attach_remote_command(
                center,
                c"previousTrackCommand",
                &mut bindings,
                &app_handle_cl,
                |_, _| Some(PlaybackCommandDto::Previous),
            );
            attach_remote_command(
                center,
                c"changePlaybackPositionCommand",
                &mut bindings,
                &app_handle_cl,
                |_, event| {
                    if event.is_null() {
                        return None;
                    }
                    let position: f64 = msg_send![event, positionTime];
                    if position.is_finite() && position >= 0.0 {
                        Some(PlaybackCommandDto::SeekAbsolute { position })
                    } else {
                        None
                    }
                },
            );

            if let Some(state) = app_handle_cl.try_state::<PlatformState>() {
                if let Ok(mut slot) = state.remote_command_bindings.lock() {
                    for old in slot.drain(..) {
                        if old.command_ptr != 0 && old.target_token_ptr != 0 {
                            let _: () = msg_send![
                                old.command_ptr as *mut AnyObject,
                                removeTarget: old.target_token_ptr as *mut AnyObject
                            ];
                        }
                        objc_release_raw(old.target_token_ptr);
                        objc_release_raw(old.command_ptr);
                        release_block_raw(old.block_ptr);
                    }
                    *slot = bindings;
                }
            }
        });
    }

    pub(crate) fn clear_now_playing_cache(app_handle: &tauri::AppHandle) -> Result<(), String> {
        let app_handle_cl = app_handle.clone();
        run_on_main_thread_sync(app_handle, move || {
            if let Some(state) = app_handle_cl.try_state::<PlatformState>() {
                if let Ok(mut cache) = state.now_playing_artwork.lock() {
                    let old_obj = cache.artwork_obj;
                    cache.artwork_obj = 0;
                    cache.artwork_path = None;
                    unsafe { objc_release_raw(old_obj) };
                }
            }
            Ok(())
        })
    }

    pub(crate) fn apply_now_playing_info(
        app_handle: &tauri::AppHandle,
        state: &tauri::State<'_, AppState>,
    ) -> Result<(), String> {
        let NowPlayingPayload {
            title,
            duration,
            position,
            is_playing,
            artwork_path,
        } = NowPlayingPayload::from_state(state)?;
        let app_handle_cl = app_handle.clone();
        run_on_main_thread_sync(app_handle, move || unsafe {
            update_mp_now_playing_center(
                &app_handle_cl,
                &title,
                duration,
                position,
                is_playing,
                artwork_path.as_deref(),
                true,
            );
            Ok(())
        })
    }

    pub(crate) fn apply_now_playing_status_async(app_handle: &tauri::AppHandle) {
        let should_schedule = {
            let mut pending = PENDING_NOW_PLAYING_STATUS_UPDATE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.dirty = true;
            if pending.scheduled {
                false
            } else {
                pending.scheduled = true;
                true
            }
        };
        if !should_schedule {
            return;
        }

        let state_handle = app_handle.clone();
        let scheduled = run_on_main_thread_async(app_handle, move || {
            loop {
                let should_apply = {
                    let mut pending = PENDING_NOW_PLAYING_STATUS_UPDATE
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if pending.dirty {
                        pending.dirty = false;
                        true
                    } else {
                        pending.scheduled = false;
                        false
                    }
                };
                if !should_apply {
                    return;
                }

                let Some(state) = state_handle.try_state::<AppState>() else {
                    continue;
                };
                let Ok(NowPlayingPayload {
                    title,
                    duration,
                    position,
                    is_playing,
                    artwork_path,
                }) = NowPlayingPayload::from_state(&state) else {
                    continue;
                };
                unsafe {
                    update_mp_now_playing_center(
                        &state_handle,
                        &title,
                        duration,
                        position,
                        is_playing,
                        artwork_path.as_deref(),
                        false,
                    );
                }
            }
        });
        if !scheduled {
            let mut pending = PENDING_NOW_PLAYING_STATUS_UPDATE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.scheduled = false;
            pending.dirty = false;
        }
    }

    pub(crate) fn clear_now_playing_info(app_handle: &tauri::AppHandle) -> Result<(), String> {
        let app_handle_cl = app_handle.clone();
        run_on_main_thread_sync(app_handle, move || unsafe {
            if let Some(center_class) = AnyClass::get(c"MPNowPlayingInfoCenter") {
                let center: *mut AnyObject = msg_send![center_class, defaultCenter];
                if !center.is_null() {
                    let nil_info: *mut AnyObject = std::ptr::null_mut();
                    let _: () = msg_send![center, setNowPlayingInfo: nil_info];
                    let _: () =
                        msg_send![center, setPlaybackState: MP_NOW_PLAYING_PLAYBACK_STATE_STOPPED];
                }
            }
            if let Some(state) = app_handle_cl.try_state::<PlatformState>() {
                if let Ok(mut cache) = state.now_playing_artwork.lock() {
                    let old_obj = cache.artwork_obj;
                    cache.artwork_obj = 0;
                    cache.artwork_path = None;
                    objc_release_raw(old_obj);
                }
            }
            Ok(())
        })
    }

    pub(crate) fn update_native_pip_state(
        app_handle: &tauri::AppHandle,
        _paused: bool,
        video_w: i64,
        video_h: i64,
    ) {
        if video_w <= 0 || video_h <= 0 {
            return;
        }
        let Some(state) = app_handle.try_state::<PlatformState>() else {
            return;
        };
        let should_resize = {
            let Ok(mut pip) = state.pip_state.lock() else {
                return;
            };
            pip.video_w = video_w as f64;
            pip.video_h = video_h as f64;
            pip.enabled
        };
        if !should_resize {
            return;
        }
        let app_handle_cl = app_handle.clone();
        let _ = run_on_main_thread_async(app_handle, move || unsafe {
            let Some(window) = app_handle_cl.get_webview_window(MAIN_WINDOW_LABEL) else {
                return;
            };
            let Ok(ns_win_ptr) = window.ns_window() else {
                return;
            };
            let ns_window = ns_win_ptr as *mut AnyObject;
            if ns_window.is_null() {
                return;
            }
            let aspect = CGSize {
                width: (video_w as f64).max(1.0),
                height: (video_h as f64).max(1.0),
            };
            let _: () = msg_send![ns_window, setContentAspectRatio: aspect];
        });
    }

    pub(crate) fn is_native_pip_enabled(app_handle: &tauri::AppHandle) -> bool {
        app_handle
            .try_state::<PlatformState>()
            .and_then(|state| state.pip_state.lock().ok().map(|pip| pip.enabled))
            .unwrap_or(false)
    }

    pub(crate) fn set_native_pip_enabled(
        app_handle: &tauri::AppHandle,
        enabled: bool,
    ) -> Result<(), String> {
        let app_handle_cl = app_handle.clone();
        run_on_main_thread_sync(app_handle, move || unsafe {
            let window = app_handle_cl
                .get_webview_window(MAIN_WINDOW_LABEL)
                .ok_or_else(|| "Failed to resolve main window for Picture in Picture".to_string())?;
            let state = app_handle_cl
                .try_state::<PlatformState>()
                .ok_or_else(|| "PlatformState is not available".to_string())?;

            let (already_enabled, ratio, prev_snapshot) = {
                let pip = state.pip_state.lock().map_err(|e| e.to_string())?;
                let ratio = if pip.video_w > 0.0 && pip.video_h > 0.0 {
                    (pip.video_w / pip.video_h).max(0.2)
                } else {
                    PIP_DEFAULT_ASPECT
                };
                (pip.enabled, ratio, pip.snapshot)
            };
            if already_enabled == enabled {
                return Ok(());
            }

            let ns_win_ptr = window
                .ns_window()
                .map_err(|e| format!("ns_window error: {e}"))?;
            let ns_window = (ns_win_ptr as *mut objc2_app_kit::NSWindow)
                .as_ref()
                .ok_or("Invalid NSWindow pointer")?;

            if enabled {
                let frame: CGRect = msg_send![ns_window, frame];
                let style_mask: usize = msg_send![ns_window, styleMask];
                let level: isize = msg_send![ns_window, level];
                let collection_behavior: usize = msg_send![ns_window, collectionBehavior];
                let title_visibility: isize = msg_send![ns_window, titleVisibility];
                let titlebar_transparent: bool = msg_send![ns_window, titlebarAppearsTransparent];
                let aspect_ratio: CGSize = msg_send![ns_window, contentAspectRatio];
                let has_aspect_ratio = aspect_ratio.width > 0.0 && aspect_ratio.height > 0.0;

                if window.is_fullscreen().unwrap_or(false) {
                    let _ = window.set_fullscreen(false);
                }

                let screen: *mut AnyObject = msg_send![ns_window, screen];
                let visible_frame: CGRect = if !screen.is_null() {
                    msg_send![screen, visibleFrame]
                } else {
                    CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(1440.0, 900.0))
                };

                let max_w = visible_frame.size.width.max(PIP_MIN_WIDTH);
                let mut width = (visible_frame.size.width * PIP_SCREEN_WIDTH_FACTOR)
                    .clamp(PIP_MIN_WIDTH, PIP_MAX_WIDTH.min(max_w));
                let mut height = (width / ratio).round().max(1.0);
                let max_h = (visible_frame.size.height * PIP_SCREEN_HEIGHT_FACTOR).max(120.0);
                if height > max_h {
                    height = max_h;
                    width = (height * ratio).round().max(1.0);
                }

                let target_x =
                    (visible_frame.origin.x + visible_frame.size.width - width - PIP_MARGIN)
                        .max(visible_frame.origin.x);
                let target_y = (visible_frame.origin.y + PIP_MARGIN).max(visible_frame.origin.y);
                let target_frame = CGRect::new(
                    CGPoint::new(target_x, target_y),
                    CGSize::new(width, height),
                );

                ns_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
                ns_window.setTitlebarAppearsTransparent(true);
                let next_mask = ns_window.styleMask() | NSWindowStyleMask::FullSizeContentView;
                ns_window.setStyleMask(next_mask);
                let _: () = msg_send![ns_window, setLevel: NS_FLOATING_WINDOW_LEVEL];
                // CanJoinAllSpaces (1 << 0) | FullScreenAuxiliary (1 << 8)
                let _: () = msg_send![ns_window, setCollectionBehavior: (1usize << 0) | (1usize << 8)];
                let aspect = CGSize::new(ratio * 100.0, 100.0);
                let _: () = msg_send![ns_window, setContentAspectRatio: aspect];
                let _: () = msg_send![ns_window, setFrame: target_frame, display: true, animate: false];

                let mut pip = state.pip_state.lock().map_err(|e| e.to_string())?;
                pip.snapshot = Some(MacPipWindowSnapshot {
                    frame,
                    style_mask,
                    level,
                    collection_behavior,
                    title_visibility,
                    titlebar_transparent,
                    has_aspect_ratio,
                    aspect_ratio,
                });
                pip.enabled = true;
            } else {
                if let Some(snapshot) = prev_snapshot {
                    let _: () = msg_send![ns_window, setLevel: snapshot.level];
                    let _: () = msg_send![ns_window, setCollectionBehavior: snapshot.collection_behavior];
                    let _: () = msg_send![ns_window, setTitleVisibility: snapshot.title_visibility];
                    let _: () = msg_send![ns_window, setTitlebarAppearsTransparent: snapshot.titlebar_transparent];
                    let _: () = msg_send![ns_window, setStyleMask: snapshot.style_mask];
                    if snapshot.has_aspect_ratio {
                        let _: () = msg_send![ns_window, setContentAspectRatio: snapshot.aspect_ratio];
                    } else {
                        let _: () = msg_send![ns_window, setContentResizeIncrements: CGSize::new(1.0, 1.0)];
                    }
                    let _: () = msg_send![ns_window, setFrame: snapshot.frame, display: true, animate: false];
                } else {
                    let _: () = msg_send![ns_window, setLevel: 0isize];
                }

                let mut pip = state.pip_state.lock().map_err(|e| e.to_string())?;
                pip.enabled = false;
                pip.snapshot = None;
            }

            let _ = app_handle_cl.emit("native-pip-changed", enabled);
            Ok(())
        })
    }

    fn cleanup_fullscreen_observers(state: &PlatformState) {
        if let Ok(mut obs) = state.fullscreen_observers.lock() {
            if let Some(obs) = obs.take() {
                unsafe {
                    let center = NSNotificationCenter::defaultCenter();
                    if obs.enter_observer != 0 {
                        let enter_ptr = obs.enter_observer as *mut AnyObject;
                        center.removeObserver(&*enter_ptr);
                        let _ = Retained::from_raw(enter_ptr);
                    }
                    if obs.exit_observer != 0 {
                        let exit_ptr = obs.exit_observer as *mut AnyObject;
                        center.removeObserver(&*exit_ptr);
                        let _ = Retained::from_raw(exit_ptr);
                    }
                }
                release_block_raw(obs.enter_block);
                release_block_raw(obs.exit_block);
            }
        }
    }

    fn cleanup_remote_command_bindings(state: &PlatformState) {
        if let Ok(mut bindings) = state.remote_command_bindings.lock() {
            for binding in bindings.drain(..) {
                unsafe {
                    if binding.command_ptr != 0 && binding.target_token_ptr != 0 {
                        let _: () = msg_send![
                            binding.command_ptr as *mut AnyObject,
                            removeTarget: binding.target_token_ptr as *mut AnyObject
                        ];
                    }
                    objc_release_raw(binding.target_token_ptr);
                    objc_release_raw(binding.command_ptr);
                }
                release_block_raw(binding.block_ptr);
            }
        }
    }

    fn cleanup_macos_resources(state: &PlatformState) {
        cleanup_fullscreen_observers(state);
        cleanup_remote_command_bindings(state);
    }

    fn normalize_mpv_version(raw: Option<&str>) -> String {
        let Some(value) = raw else {
            return "Unavailable".to_string();
        };
        let trimmed = value.trim();
        let normalized = trimmed.strip_prefix("mpv ").unwrap_or(trimmed);
        if normalized.is_empty() {
            "Unavailable".to_string()
        } else {
            normalized.to_string()
        }
    }

    fn normalize_ffmpeg_version(raw: Option<&str>) -> String {
        let Some(value) = raw else {
            return "Unavailable".to_string();
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            "Unavailable".to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn build_about_credits(mpv_version: Option<&str>, ffmpeg_version: Option<&str>) -> String {
        let mpv = normalize_mpv_version(mpv_version);
        let ffmpeg = normalize_ffmpeg_version(ffmpeg_version);
        format!("mpv: {mpv}\nFFmpeg: {ffmpeg}")
    }

    fn configure_about_menu(
        app: &tauri::App,
        mpv_version: Option<String>,
        ffmpeg_version: Option<String>,
    ) -> Result<(), tauri::Error> {
        let app_handle = app.handle().clone();
        let pkg_info = app_handle.package_info();
        let config = app_handle.config();
        let about_metadata = AboutMetadata {
            name: Some(pkg_info.name.clone()),
            copyright: config.bundle.copyright.clone(),
            credits: Some(build_about_credits(
                mpv_version.as_deref(),
                ffmpeg_version.as_deref(),
            )),
            icon: Some(tauri::include_image!("./icons/128x128@2x.png")),
            ..Default::default()
        };

        let menu = Menu::with_items(
            &app_handle,
            &[
                &Submenu::with_items(
                    &app_handle,
                    pkg_info.name.clone(),
                    true,
                    &[
                        &PredefinedMenuItem::about(&app_handle, None, Some(about_metadata))?,
                        &MenuItem::with_id(
                            &app_handle,
                            APP_MENU_CHECK_UPDATE_ITEM_ID,
                            "Check Update",
                            true,
                            None::<&str>,
                        )?,
                        &PredefinedMenuItem::separator(&app_handle)?,
                        &PredefinedMenuItem::services(&app_handle, None)?,
                        &PredefinedMenuItem::separator(&app_handle)?,
                        &PredefinedMenuItem::hide(&app_handle, None)?,
                        &PredefinedMenuItem::hide_others(&app_handle, None)?,
                        &PredefinedMenuItem::separator(&app_handle)?,
                        &PredefinedMenuItem::quit(&app_handle, None)?,
                    ],
                )?,
                &Submenu::with_items(
                    &app_handle,
                    "File",
                    true,
                    &[&PredefinedMenuItem::close_window(&app_handle, None)?],
                )?,
                &Submenu::with_items(
                    &app_handle,
                    "Edit",
                    true,
                    &[
                        &PredefinedMenuItem::undo(&app_handle, None)?,
                        &PredefinedMenuItem::redo(&app_handle, None)?,
                        &PredefinedMenuItem::separator(&app_handle)?,
                        &PredefinedMenuItem::cut(&app_handle, None)?,
                        &PredefinedMenuItem::copy(&app_handle, None)?,
                        &PredefinedMenuItem::paste(&app_handle, None)?,
                        &PredefinedMenuItem::select_all(&app_handle, None)?,
                    ],
                )?,
                &Submenu::with_items(
                    &app_handle,
                    "View",
                    true,
                    &[&PredefinedMenuItem::fullscreen(&app_handle, None)?],
                )?,
                &Submenu::with_items(
                    &app_handle,
                    "Window",
                    true,
                    &[
                        &PredefinedMenuItem::minimize(&app_handle, None)?,
                        &PredefinedMenuItem::maximize(&app_handle, None)?,
                        &PredefinedMenuItem::separator(&app_handle)?,
                        &PredefinedMenuItem::close_window(&app_handle, None)?,
                    ],
                )?,
            ],
        )?;

        app_handle.on_menu_event(|app, event| {
            if event.id() == APP_MENU_CHECK_UPDATE_ITEM_ID {
                let _ = app.emit(OPEN_SETTINGS_PANEL_EVENT, ());
                crate::check_update::check_update_now(app.clone());
            }
        });

        app_handle.set_menu(menu)?;
        Ok(())
    }

    pub(crate) fn set_window_controls_visible(
        window: tauri::Window,
        visible: bool,
    ) -> Result<(), String> {
        let app_handle = window.app_handle();
        let window_for_thread = window.clone();
        run_on_main_thread_sync(&app_handle, move || unsafe {
            let ns_window = window_for_thread
                .ns_window()
                .map_err(|e| format!("ns_window error: {e}"))?;
            let ns_window = (ns_window as *mut objc2_app_kit::NSWindow)
                .as_ref()
                .ok_or("Invalid NSWindow pointer")?;
            let buttons = [
                NSWindowButton::CloseButton,
                NSWindowButton::MiniaturizeButton,
                NSWindowButton::ZoomButton,
            ];
            for button in buttons {
                if let Some(btn) = ns_window.standardWindowButton(button) {
                    let _: () = msg_send![&*btn, setHidden: !visible];
                }
            }
            Ok(())
        })
    }

    pub(crate) fn apply_window_appearance(
        window: tauri::Window,
        compact_mode: bool,
        corner_radius: Option<f64>,
        theme: Option<String>,
    ) -> Result<(), String> {
        let app_handle = window.app_handle();
        let window_for_thread = window.clone();
        run_on_main_thread_sync(&app_handle, move || unsafe {
            let ns_window = window_for_thread
                .ns_window()
                .map_err(|e| format!("ns_window error: {e}"))?;
            let ns_window = (ns_window as *mut objc2_app_kit::NSWindow)
                .as_ref()
                .ok_or("Invalid NSWindow pointer")?;

            apply_native_window_theme(ns_window, theme.as_deref());

            if compact_mode {
                ns_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
                ns_window.setTitlebarAppearsTransparent(true);
                let mask = ns_window.styleMask() | NSWindowStyleMask::FullSizeContentView;
                ns_window.setStyleMask(mask);
            } else {
                ns_window.setTitleVisibility(NSWindowTitleVisibility::Visible);
                ns_window.setTitlebarAppearsTransparent(false);
                let mask = ns_window.styleMask() & !NSWindowStyleMask::FullSizeContentView;
                ns_window.setStyleMask(mask);
            }

            let ns_view = window_for_thread
                .ns_view()
                .map_err(|e| format!("ns_view error: {e}"))?;
            let ns_view = (ns_view as *mut NSView)
                .as_ref()
                .ok_or("Invalid NSView pointer")?;

            let _: () = msg_send![ns_view, setWantsLayer: true];
            let layer: *mut AnyObject = msg_send![ns_view, layer];
            if layer.is_null() {
                return Ok(());
            }

            let clamped_radius = corner_radius.unwrap_or(0.0).max(0.0);
            let rounded = clamped_radius > 0.0;
            let _: () = msg_send![layer, setCornerRadius: clamped_radius];
            let _: () = msg_send![layer, setMasksToBounds: rounded];
            let _: () = msg_send![layer, setAllowsEdgeAntialiasing: rounded];

            Ok(())
        })
    }

    pub(crate) fn set_window_vibrancy_visible(
        window: tauri::Window,
        visible: bool,
    ) -> Result<(), String> {
        let app_handle = window.app_handle();
        let window_for_thread = window.clone();
        run_on_main_thread_sync(&app_handle, move || unsafe {
            let ns_window = window_for_thread
                .ns_window()
                .map_err(|e| format!("ns_window error: {e}"))?;
            let ns_window = (ns_window as *mut objc2_app_kit::NSWindow)
                .as_ref()
                .ok_or("Invalid NSWindow pointer")?;

            let Some(content_view) = ns_window.contentView() else {
                return Ok(());
            };

            if visible {
                install_window_vibrancy_background(ns_window)?;
            } else if let Some(vibrancy_view) = find_window_vibrancy_view(&content_view) {
                let _: () = msg_send![&*vibrancy_view, removeFromSuperview];
            }

            Ok(())
        })
    }

    pub(crate) fn pick_media_paths_native(
        app_handle: tauri::AppHandle,
    ) -> Result<Vec<String>, String> {
        run_on_main_thread_sync(&app_handle, move || unsafe {
            let panel_class = AnyClass::get(c"NSOpenPanel")
                .ok_or("NSOpenPanel not available")?;
            let panel: *mut AnyObject = msg_send![panel_class, openPanel];

            let _: () = msg_send![panel, setCanChooseFiles: true];
            let _: () = msg_send![panel, setCanChooseDirectories: true];
            let _: () = msg_send![panel, setAllowsMultipleSelection: true];
            let _: () = msg_send![panel, setResolvesAliases: true];

            let response: i64 = msg_send![panel, runModal];
            if response != 1 {
                return Ok(Vec::new());
            }

            let urls: *mut AnyObject = msg_send![panel, URLs];
            if urls.is_null() {
                return Ok(Vec::new());
            }

            let count: usize = msg_send![urls, count];
            let mut selected = Vec::with_capacity(count);
            for index in 0..count {
                let url: *mut AnyObject = msg_send![urls, objectAtIndex: index];
                if url.is_null() {
                    continue;
                }
                let path_ptr: *const std::ffi::c_char = msg_send![url, fileSystemRepresentation];
                if path_ptr.is_null() {
                    continue;
                }
                let path = CStr::from_ptr(path_ptr).to_string_lossy().into_owned();
                if !path.is_empty() {
                    selected.push(path);
                }
            }

            Ok(selected)
        })
    }

    pub(crate) fn setup(app: &mut tauri::App) -> Result<(), Box<dyn Error>> {
        let window = app
            .get_webview_window("main")
            .expect("Failed to get main window");

        {
            let app_state: tauri::State<'_, AppState> = app.state::<AppState>();
            let (about_mpv_version, about_ffmpeg_version) = {
                let mpv_guard = app_state
                    .mpv_player
                    .lock()
                    .map_err(|e| io::Error::other(e.to_string()))?;
                (
                    mpv_guard.get_property_string("mpv-version").ok(),
                    mpv_guard.get_property_string("ffmpeg-version").ok(),
                )
            };

            configure_about_menu(app, about_mpv_version, about_ffmpeg_version)
                .map_err(io::Error::other)?;
        }

        register_media_remote(&app.handle());

        unsafe {
            let app_handle = app.handle().clone();
            let window_label = window.label().to_string();

            let center = NSNotificationCenter::defaultCenter();

            let enter_block = RcBlock::new(move |_notif: NonNull<NSNotification>| {
                let _ = app_handle.emit_to(&window_label, "fullscreen-will-change", "enter");
            });

            let enter_observer = center.addObserverForName_object_queue_usingBlock(
                Some(&NSWindowWillEnterFullScreenNotification),
                None,
                None,
                &enter_block,
            );
            let enter_observer_raw = Retained::into_raw(enter_observer) as *mut AnyObject;
            let enter_block_raw = RcBlock::into_raw(enter_block) as *mut c_void;

            let app_handle = app.handle().clone();
            let window_label = window.label().to_string();

            let center = NSNotificationCenter::defaultCenter();

            let exit_block = RcBlock::new(move |_notif: NonNull<NSNotification>| {
                let _ = app_handle.emit_to(&window_label, "fullscreen-will-change", "exit");
            });

            let exit_observer = center.addObserverForName_object_queue_usingBlock(
                Some(&NSWindowWillExitFullScreenNotification),
                None,
                None,
                &exit_block,
            );
            let exit_observer_raw = Retained::into_raw(exit_observer) as *mut AnyObject;
            let exit_block_raw = RcBlock::into_raw(exit_block) as *mut c_void;

            let app_state: tauri::State<'_, PlatformState> = app.state::<PlatformState>();
            let fullscreen_observers = &app_state.fullscreen_observers;
            if let Ok(mut obs) = fullscreen_observers.lock() {
                *obs = Some(FullscreenObserversRaw {
                    enter_observer: enter_observer_raw as usize,
                    exit_observer: exit_observer_raw as usize,
                    enter_block: enter_block_raw as usize,
                    exit_block: exit_block_raw as usize,
                });
            };
        }

        Ok(())
    }

    pub(crate) fn cleanup_on_window_close(app_handle: &tauri::AppHandle, state: &PlatformState) {
        let _ = clear_now_playing_info(app_handle);
        cleanup_macos_resources(state);
    }
}

#[cfg(target_os = "macos")]
pub(crate) use imp::{
    apply_now_playing_info, apply_now_playing_status_async, apply_window_appearance,
    cleanup_on_window_close, clear_now_playing_cache, clear_now_playing_info,
    is_native_pip_enabled, pick_media_paths_native, set_mpv_hdr_output, set_native_pip_enabled,
    set_window_controls_visible, set_window_vibrancy_visible, setup,
    sync_mpv_metal_layer_geometry, update_native_pip_state, PlatformState,
};

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
pub(crate) struct PlatformState;
