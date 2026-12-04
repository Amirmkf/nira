<!-- coderabbit-ai-generated:v1 -->

# Nira architecture

Nira is a Vue desktop player and a Vue browser remote backed by one Rust process. Desktop code uses Tauri IPC and events. The browser remote uses a WebSocket connection to the same running app. Both use Rust services for shared playback and playlist operations.

```mermaid
flowchart LR
    Desktop["Desktop Vue app"] -->|Tauri IPC and events| Commands["Rust commands"]
    Browser["Vue browser remote"] -->|WebSocket| Remote["Rust remote server"]
    Commands --> Core["Rust playback and playlist services"]
    Remote --> Core
    Core --> Mpv["libmpv"]
    Core --> Store["SQLite and app state"]
```

## Where changes belong

- **Rust services** in `src-tauri/src/core/` own shared playback and playlist decisions. Keep decisions that must be consistent between desktop and remote here. Native playback integration is in `src-tauri/src/mpv/`; persistence lives in `src-tauri/src/store/`.
- **Playback engine** in `src-tauri/src/mpv/` binds upstream `libmpv` directly with hand-written FFI, alongside the event loop, HDR output, external tracks, and ISO handling. macOS window chrome, Picture in Picture, HDR output, and Now Playing are first-party AppKit code in `src-tauri/src/platform/macos.rs`; there is no separate native helper library to build or ship.
- **Transports** live in `src-tauri/src/commands/` for Tauri and `src-tauri/src/remote/` for the web remote. In TypeScript, `src/core-client/` contains the client interfaces and concrete adapters. Wire concrete clients at a client entry point or in its composition code; pass interfaces to feature logic.
- **Shared frontend logic** in `src/features/` consumes client interfaces and protocol types. Desktop playlist state uses `DesktopPlaylistEditor` for reads, playback, and mutations. The remote uses a narrower playlist interface. Keep native windows, dialogs, and rendering in desktop code.
- **Protocol types** originate in `src-tauri/protocol/`. Regenerate TypeScript with `cargo run --locked --manifest-path src-tauri/protocol/Cargo.toml --bin generate_protocol_types` after changing the Rust definitions. CI checks the generated files in `src/core-client/generated/`.

Runtime libraries are stock upstream mpv builds: Homebrew `mpv` on macOS, the distro `libmpv` on Linux, and the mpv-winbuild releases on Windows. Pass a local bundle to `pnpm setup:libs`, or set `MPV_LOCAL_BUNDLE_DIR` / `MPV_RELEASE_ASSET_URL`, to use a different build.

Run `pnpm check:all` for the adapter boundary, client contracts, and frontend behavior checks. Run `pnpm build` to build both Vue entry points. `pnpm dev` shows the desktop shell at `/` and the remote shell at `/remote.html`; actual playback and remote pairing require the native app.

## Where to simplify next

- The desktop shell and playback composable coordinate startup, rendering, and playback events. Extract one responsibility at a time. Prioritize keeping the snapshot and native event ordering behavior covered while moving state transitions out of UI wiring.
- The Rust media gateway combines request handling, source routing, and streaming. Keep its existing registry and backend boundaries and separate request handling by source where the existing tests can verify unchanged streaming and range behavior.
