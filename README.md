<div align="center">

<img src="./src-tauri/icons/icon.png" alt="Nira" width="120" />

# Nira

**A modern, cross-platform media player for film, series & everything in between.**

<p>
  🎬 HDR & Dolby Vision &nbsp;·&nbsp; 🎨 Studio Themes & Shaders &nbsp;·&nbsp; 🌐 WebDAV / DLNA / SMB &nbsp;·&nbsp; 📱 Web Remote Controller
</p>

<p>
  <a href="https://github.com/Amirmkf/soia/releases"><img src="https://img.shields.io/badge/⬇%20Download%20Latest%20Release-6366f1?style=for-the-badge" alt="Download Latest Release" /></a>
  <a href="https://github.com/Amirmkf/soia/issues"><img src="https://img.shields.io/badge/🐞%20Report%20a%20Bug-ef4444?style=for-the-badge" alt="Report a Bug" /></a>
</p>

<p>
  <img src="https://img.shields.io/github/v/Amirmkf/soia?style=flat-square&label=Latest%20Release&color=6366f1" alt="Latest Release" />
  <img src="https://img.shields.io/github/stars/Amirmkf/soia?style=flat-square&color=f59e0b" alt="Stars" />
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux-0ea5e9?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Vue%203%20%2B%20mpv-orange?style=flat-square" alt="Built with Tauri, Vue and mpv" />
  <img src="https://img.shields.io/badge/License-GPL--3.0-green?style=flat-square" alt="License" />
</p>

<p><strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ir-FA.md">فارسی</a></p>

</div>

<p align="center">
  <img src="docs/assets/screenshots/home-dock-dark.png" alt="Nira App Preview" width="90%" />
</p>

> **Nira** is a modern cross-platform media player built on **mpv**, **Tauri v2**, and **Vue 3**. It pairs a refined desktop studio interface with hardware-accelerated HDR/Dolby Vision rendering, on-demand local & network media libraries, browser-based multi-device remote control, and live casting.

<details>
  <summary><strong>📑 Table of Contents</strong></summary>

- [Features at a Glance](#features-at-a-glance)
- [Features](#features)
- [Screenshots](#screenshots)
- [Installation](#installation)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [Data Storage & Security](#data-storage--security)
- [Development](#development)
- [FAQ & Troubleshooting](#faq--troubleshooting)
- [License](#license)
- [Acknowledgements](#acknowledgements)

</details>

---

## Features at a Glance

| Category | Highlights |
| :--- | :--- |
| 🎬 **Playback** | HDR & Dolby Vision, Blu-ray/DVD ISO, GLSL shaders, custom `mpv.conf` |
| 🎨 **Customization** | Studio themes, 3 sidebar styles, Light / Dark / Graphite, Compact Mode |
| 🌐 **Streaming** | SMB, WebDAV, DLNA, IPTV (M3U/M3U8), casting to DLNA & Chromecast |
| 📱 **Remote Control** | QR-code pairing, multi-device web controller, network browsing |
| 🔊 **Audio & Online** | `yt-dlp` online streams, audio presets, dual subtitles, track memory |

---

## Features

### 1. High-Fidelity Video, HDR & Disc Playback

- **HDR & Dolby Vision** rendering on macOS and Windows *(Dolby Vision is not currently supported on Linux).*
- **Blu-ray & DVD ISO Support**: Open or drop a local `.iso` image and Nira automatically detects the disc type and launches the longest title.
- **Custom GLSL Shaders**: Configure single or stacked `.glsl` shader chains across **General Mode** and **Anime Mode**, with per-playback toggles and live color adjustments (brightness, contrast, saturation, gamma, hue) plus non-distorting zoom and aspect-ratio crop presets.
- **Custom `mpv.conf`**: Load an external `mpv.conf` file directly from **Settings → Playback**.

### 2. Modular Workspace, Themes & Sidebar Styles

- **Media Library Locations**: Connect local folders, saved network shares, or custom stream/playlist paths in **Home** and scan manually on demand with zero background indexing overhead.
- **Sidebar Themes**: Switch seamlessly between **Docked Studio**, **Classic Floating**, and **Compact Rail** from **Settings → Appearance** or via the quick sidebar toggle.
- **Appearance & Localization**: Choose **System (Auto)**, **Light**, **Dark**, or **Graphite** themes, toggle **Compact Mode**, and switch between **English** and **简体中文**.

### 3. Stream & Cast Across Your Network

- **Network Browser**: Browse and play media directly from **SMB / Samba**, **WebDAV** (with local HTTPS certificate pinning and optional multi-threaded buffering), and **HTTP DLNA** sources, with name/date sorting and unified connection management.
- **Casting (DLNA & Chromecast)**: Cast local files, network shares, or online streams to DLNA media renderers and Chromecast devices with automatic queue advancement.

  > [!IMPORTANT]
  > Keep Nira running while casting — Nira relays the media stream between the source and the receiver.

- **IPTV & Playlists**: Parse **M3U / M3U8** playlists with live stream detection, create and reorder native playlists, and track resume history.
- **Contextual Playlist Sidebar**: When something is playing, the sidebar follows it instead of showing one flat list. **Related** uses a series/season/episode matcher to surface the neighboring episodes of the current show, **Folder** lists the files beside the current one across local, WebDAV, DLNA, and SMB sources, **Favorites** collects everything you starred, and **Playlists** holds your saved lists and the playing queue.
- **Favorites as the Single Source of Truth**: Star media from Home cards, the top bar, the playback context menu, or a sidebar row. Nira writes the star into the protected **Favorites** playlist, re-reads the playlist snapshot, and recreates the Favorites playlist on startup if a database no longer has it, so a star can no longer fail silently.

### 4. Online Video (`yt-dlp`) & Audio Engine

- **Enhanced Online Streams**: Built-in `yt-dlp` integration supporting YouTube playlists as native playlists, configurable **Max Stream Resolution** (up to `4320p`), **Preferred Video Codec** (`Auto`, `H.264`, `H.265`, `AV1`, `VP9`), **Browser Cookies**, and HTTP proxy routing.
- **Audio Effects & Output Control**: Tune playback with **Movies**, **Music**, **Gaming**, or **Custom** presets (Surround, Ambience, Clarity, Bass Boost, and Dynamic Boost) scoped per-media or globally *(requires decoded PCM audio)*, plus audio output device switching and passthrough support.

### 5. Subtitles & Playback Tools

- **Dual Subtitles** for bilingual viewing with independent positioning and customizable font, size, and color styling.
- **Fuzzy Subtitle Matching & Online Search**: Automatically matches sibling subtitle files and searches **OpenSubtitles** (supports `NIRA_OPENSUBTITLES_API_KEY`) and **SubSource** with local result caching.
- **Track & Delay Memory**: Remembers selected audio and subtitle tracks per video (including external tracks) and provides configurable audio/subtitle delay slider ranges.
- **Desktop Polish**: Picture in Picture (**PiP**) on macOS and Windows, smart network buffering with real-time speed telemetry, configurable skip-intro & image display duration, and experimental **Wallpaper Mode** on Windows.

### 6. Browser-Based Remote Controller

Scan a QR code in **Settings** or from the playback context menu to pair a phone, tablet, or desktop browser over your local network. Multiple remote clients can control the same session simultaneously:

- Play, pause, seek, volume, speed, and playlist queue navigation
- Add, browse, and play **WebDAV / SMB / DLNA** network sources
- Switch audio and subtitle tracks and open direct media URLs

#### Under the Hood

The desktop app and web remote are two independent clients powered by the same Rust core services. See the [architecture guide](docs/architecture.md) for client boundaries and contract checks.

Playback goes straight to upstream **libmpv** through Nira's own Rust FFI bindings — there is no wrapper library or separate native helper to build — and the macOS window chrome, Picture in Picture, HDR output, and Now Playing integration are first-party AppKit code.

---

## Screenshots

<p align="center">
  <strong>Home floating sidebar</strong><br>
  <img src="docs/assets/screenshots/home-floating-dark.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Home light mode</strong><br>
  <img src="docs/assets/screenshots/home-dock-light.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Video playback</strong><br>
  <img src="docs/assets/screenshots/video-playback.png" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Web Remote Controller</strong><br>
  <img src="docs/assets/screenshots/remote-controller.webp" alt="Web Remote Controller" width="90%" />
</p>

<p align="center">
  <strong>Shared Backend Architecture</strong><br>
  <img src="docs/assets/diagrams/shared-backend.webp" alt="Shared Backend Architecture" width="90%" />
</p>

---

## Installation

Download installers and portable archives from the [releases page](https://github.com/Amirmkf/soia/releases).

| Platform | Requirement | Download |
| :--- | :--- | :--- |
| 🍎 **macOS** | 13+, Apple silicon & Intel | `.dmg` — drag `Nira.app` into Applications |
| 🪟 **Windows** | x64 & ARM64 | NSIS Setup or Portable archive |
| 🐧 **Linux** | x64 & ARM64 | `.deb`, `.rpm`, AppImage, or `.tar.gz` archive |

> [!NOTE]
> Linux builds target **Wayland** sessions (tested on Ubuntu and Fedora Wayland); pure `X11` sessions are not supported.

### Linux packages (`.deb` / `.rpm`)

Official Linux release packages (`.deb`, `.rpm`, `.AppImage`, and standalone `.tar.gz` archives) bundle **mpv 0.42.0** and **FFmpeg 8** privately under `/usr/lib/nira/` (or `./lib/` in the portable archive), so you do not need matching host `libavformat` SONAMEs or RPM Fusion enabled:

```bash
# Debian / Ubuntu (24.04+ / glibc >= 2.39)
sudo apt install ./Nira-*.deb

# Fedora / RPM-based distros (glibc >= 2.39)
sudo dnf install ./Nira-*.rpm
```

Homebrew cask and winget packages are published for upstream Soia only, so this fork ships GitHub Releases; use the [Development](#development) commands to build the bundles yourself.

---

## Keyboard Shortcuts

| Input | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `Left` / `Right` | Seek backward / forward *(step configurable in Settings)* |
| `Up` / `Down` | Increase / decrease volume by 5% |
| `I` | Toggle playback info overlay |
| `Esc` | Exit fullscreen |
| Double-click video | Toggle fullscreen |
| Middle-click video | Hide or show playback controls *(pointer hover stays suppressed for 3s)* |

---

## Data Storage & Security

Application data lives in your OS's standard Tauri local app data directory:

| File | Contents |
| :--- | :--- |
| `media.db` | Playlists, playlist entries, media library locations, playback history, and installation metadata |
| `state.json` | UI state, theme/sidebar preferences, audio effects, and settings |
| `network_connections.json` | Saved SMB, WebDAV, and DLNA connections *(including TLS certificates for pinned HTTPS servers)* |
| `thumbnails/` | Captured artwork for Now Playing and history |

### Security Architecture

- **🔒 Strict CSP & Safe Rendering**: Tauri enforces a locked Content Security Policy (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`), and dynamic assets such as remote-control QR codes avoid raw HTML injection.
- **🛡️ Validated Native Boundaries**: MPV IPC commands are validated before they reach the player, DLNA and playlist operations are capped by byte size, and browsing path segments that could escape a source root are rejected.
- **🌐 Network & Proxy Hardening**: WebDAV HTTPS connections support certificate pinning to reject unexpected certificate changes, network connection registration blocks cloud metadata endpoints and malformed schemes, and DLNA device description discovery does not follow HTTP redirects.
- **🔑 API Keys & Local Credentials**: Online subtitle provider keys are user-supplied or read via `NIRA_OPENSUBTITLES_API_KEY` rather than hardcoded.

> [!WARNING]
> Saved network share credentials in `network_connections.json` are stored locally as plain text — avoid using sensitive production credentials on shared machines.

---
## Roadmap & What's Next

> Here's what is planned or being worked on next. Priorities may shift — have an idea or want to help? [Open an issue](https://github.com/Amirmkf/soia/issues).

| # | Planned Item | Description |
| :-- | :----------- | :---------- |
| 1 | 🔊 **Improved audio equalizer & reworked modes** | Rebuild the audio engine with a more powerful equalizer and a redesigned mode system (Movies / Music / Gaming / Custom) for finer control over playback sound. |
| 2 | 🎬 **Dolby Vision on Linux** | Bring Dolby Vision playback to Linux — currently available only on macOS and Windows. |
| 3 | 🖥️ **X11 session support** | Full support for X11 sessions alongside Wayland. *(Linux builds currently require Wayland; see [Installation](#installation).)* |
| 4 | 🎨 **More themes & styles** | Additional UI themes and visual styles — including a **Glass** theme and more — beyond the current Light / Dark / Graphite and sidebar styles. |
| 5 | ✨ **Multiple shaders with live switching** | Support for multiple GLSL shaders with an option to switch shaders live, directly during video playback. |
| 6 | ⚙️ **Graphical mpv configuration** | A GUI for managing `mpv.conf` settings — no more hand-editing config files. |
| 7 | ⌨️ **Player-style keyboard shortcut presets** | Keyboard shortcut layouts matching **VLC**, **KMPlayer**, and **PotPlayer**, with a quick option to switch between them. |
| 8 | 🧹 **Optimization & codebase cleanup** | Ongoing performance optimization and code cleanup across the app — a faster, leaner player and an easier codebase to contribute to. |
| 9 | 📱 **More options for the Browser-Based Remote Controller** | Expand the web remote with more controls and settings beyond play/pause, seeking, volume, and track switching. |

> [!NOTE]
> Dolby Vision on Linux and X11 support are larger undertakings and are tracked as long-term goals. Everything else may land incrementally, release by release.

---

## Development

<details>
  <summary><strong>🚀 Development setup, prerequisites &amp; build steps</strong></summary>

### 1. Prerequisites

- **Node.js 22** and **pnpm** *(version pinned in `package.json`)* — enable the pinned version with `corepack enable`
- **Rust** stable toolchain (`rustup`)
- **`dist/`** directory when you run `cargo` directly (`mkdir -p dist`); `pnpm tauri dev` creates it for you
- Platform Tauri v2 build dependencies and the mpv/FFmpeg runtime libraries — install them per platform below before the first `pnpm tauri dev`

### 2. Platform setup (do this once, per machine)

#### macOS (Apple silicon & Intel)

```bash
# Xcode command line tools and the upstream mpv/FFmpeg libraries
xcode-select --install
brew install mpv ffmpeg pkg-config

# Copy Homebrew dylibs + the MoltenVK ICD manifest into src-tauri/libs,
# normalize install names and ad-hoc sign them
pnpm setup:libs
```

Cross-building Intel bundles on Apple silicon needs the extra Rust target:

```bash
rustup target add x86_64-apple-darwin
MPV_TARGET_ARCH=x86_64 pnpm tauri build --target x86_64-apple-darwin --bundles app
```

#### Linux (Wayland)

Ubuntu / Debian — build dependencies plus the tools `pnpm setup:libs` and `pnpm bundle:linux:release` use to compile `libplacebo` + `mpv v0.42.0` against FFmpeg 8 and package `.deb`, `.rpm`, and AppImage:

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file git xz-utils \
    meson ninja-build python3-jinja2 \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libvulkan-dev libshaderc-dev \
    libwayland-dev libx11-dev libxext-dev libxrandr-dev \
    libxpresent-dev libxss-dev libegl-dev libgl-dev \
    libgbm-dev libdrm-dev libdisplay-info-dev libva-dev libvdpau-dev libass-dev \
    libuchardet-dev libzimg-dev liblcms2-dev libbluray-dev \
    libdvdnav-dev libdvdread-dev libpulse-dev libasound2-dev \
    libpipewire-0.3-dev libsmbclient-dev patchelf rpm rpm2cpio \
    cpio libfuse2t64 squashfs-tools xdg-utils desktop-file-utils
```

Use `libfuse2` instead of `libfuse2t64` on releases older than Ubuntu 24.04.

Arch / CachyOS:

```bash
sudo pacman -S --needed base-devel git meson ninja python-jinja pkgconf \
    gtk3 webkit2gtk-4.1 librsvg libayatana-appindicator vulkan-headers \
    shaderc libass uchardet zimg lcms2 libbluray libdvdnav libdvdread \
    smbclient patchelf rpm-tools cpio fuse2 squashfs-tools xdg-utils desktop-file-utils
```

Fedora:

```bash
sudo dnf install gcc gcc-c++ make git meson ninja-build python3-jinja2 \
    pkgconf-pkg-config gtk3-devel webkit2gtk4.1-devel librsvg2-devel \
    libappindicator-gtk3-devel vulkan-loader-devel libshaderc-devel \
    wayland-devel libX11-devel libXext-devel libXrandr-devel libXpresent-devel \
    libXScrnSaver-devel mesa-libEGL-devel mesa-libGL-devel mesa-libgbm-devel \
    libdrm-devel libva-devel libvdpau-devel libass-devel uchardet-devel \
    zimg-devel lcms2-devel libbluray-devel libdvdnav-devel libdvdread-devel \
    pulseaudio-libs-devel alsa-lib-devel pipewire-devel libsmbclient-devel \
    patchelf rpm-build cpio fuse squashfs-tools xdg-utils desktop-file-utils
```

Then prepare the bundled Linux media stack (`src-tauri/libs/mpv`):

```bash
pnpm setup:libs
```

`pnpm setup:libs` downloads FFmpeg 8 GPL-shared, builds static `libplacebo` and `mpv v0.42.0`, and stages the runtime `.so` files into `src-tauri/libs/mpv`. To opt out and link against your distro's `libmpv-dev` / `libav*-dev` packages instead, set `NIRA_USE_SYSTEM_MPV=1`.

The step is repeatable. A stamp file (`src-tauri/libs/mpv/.nira-media-stack.json`) records the pinned mpv, libplacebo and FFmpeg versions. If it matches and the libraries are present, `pnpm setup:libs` skips the download and the build. Downloads are cached in `~/.cache/nira/downloads` (override with `NIRA_CACHE_DIR`). Use `pnpm setup:libs -- --force` to ignore the cache and rebuild.

#### Windows (x64 & ARM64)

- **Visual Studio C++ Build Tools** with the *Desktop development with C++* workload (MSVC, Windows SDK) — needed by `cargo` and to generate mpv import libraries
- **LLVM** (`winget install LLVM.LLVM`) *or* the MSVC `dumpbin.exe`/`lib.exe` used for the same step
- **7-Zip** to extract the downloaded mpv/FFmpeg archives
- WebView2 runtime (preinstalled on Windows 11; the NSIS setup installs it on Windows 10)

```powershell
pnpm install
pnpm setup:libs:win -- --arch x64     # use --arch arm64 on ARM64 hosts
```

`pnpm setup:libs:win` downloads `mpv-dev` and GPL-shared FFmpeg builds and generates the `.lib` import libraries under `src-tauri/libs/mpv`. Tauri downloads the NSIS toolchain itself the first time you run `pnpm bundle:win:release`.

#### Cross-compiling Windows builds from Linux

x64 MSVC builds work from Arch Linux:

```bash
sudo pacman -S --needed clang lld llvm nsis unzip 7zip zip
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
pnpm setup:libs:win -- --target x86_64-pc-windows-msvc

pnpm check:win:cross     # verifies cargo-xwin, the llvm tools, makensis and the runtime libs
pnpm bundle:win:cross    # NSIS installer + portable zip
```

`zip`, `python3` or `bsdtar` is required for the portable archive step.

### 3. Setup & Run

```bash
# Install JS dependencies
pnpm install

# Prepare/verify the mpv + FFmpeg runtime libraries for your platform
pnpm setup:libs          # macOS, Linux
pnpm setup:libs:win      # Windows

# Launch Nira in development mode (Vite on port 3000 + Tauri desktop shell)
pnpm tauri dev
```

For browser UI preview without native playback, run `pnpm dev` and open `/` for the desktop shell or `/remote.html` for the web remote controller.

Optional environment variables: `NIRA_OPENSUBTITLES_API_KEY` for online subtitle search, and `MPV_LOCAL_BUNDLE_DIR` / `MPV_RELEASE_ASSET_URL` to build against a custom mpv bundle instead of the default source.

### 4. Checks & Builds

```bash
# Run version checks, architecture/contract checks, and unit/regression tests
pnpm check:all

# Frontend regressions only (playback flow, sidebar theme, series matcher,
# favorites toggle planner, and security hardening)
pnpm check:frontend-regressions

# Typecheck and build both frontend entry points
pnpm build

# Production platform bundles
pnpm bundle:mac:release
pnpm bundle:linux:release
pnpm bundle:win:release

# Cross-compile Windows NSIS + portable builds from Linux
pnpm check:win:cross
pnpm bundle:win:cross
```

</details>

---

## FAQ & Troubleshooting

<details>
  <summary><strong>macOS says "Nira is damaged and can't be opened"</strong></summary>

Prebuilt macOS releases are not yet signed with an Apple Developer ID certificate, so Gatekeeper may block first launch.

1. Right-click `Nira.app`, click **Open**, and confirm **Open** in the dialog.
2. Or remove the quarantine attribute in Terminal:

   ```bash
   xattr -r -d com.apple.quarantine /Applications/Nira.app
   ```

3. You can also allow the app from **System Settings → Privacy & Security → Open Anyway**.

</details>

<details>
  <summary><strong>Linux build dependencies & system <code>libmpv</code> vs bundled libs</strong></summary>

Install the required Ubuntu/Debian build packages (plus `libmpv-dev libavformat-dev libavcodec-dev libavutil-dev libswscale-dev` if opting into `NIRA_USE_SYSTEM_MPV=1`):

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file git xz-utils \
    meson ninja-build python3-jinja2 \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libsmbclient-dev patchelf rpm rpm2cpio cpio \
    squashfs-tools xdg-utils desktop-file-utils
```

- By default on Linux, `pnpm setup:libs` downloads FFmpeg 8 GPL-shared and builds `libplacebo` + `mpv v0.42.0` into `src-tauri/libs/mpv`, which `.deb`, `.rpm`, `AppImage`, and `.tar.gz` bundles ship privately under `/usr/lib/nira/` (or `./lib/`).
- Set `NIRA_USE_SYSTEM_MPV=1` to skip the bundled media stack and link against system `libmpv-dev` / `libav*-dev` packages via `pkg-config` instead.
- Bundled macOS and Windows runtime libraries are stock upstream mpv builds (Homebrew `mpv` on macOS, the mpv-winbuild releases on Windows), so no modified mpv fork or extra native helper library has to be built.
- To build against a custom or bundled `mpv` directory instead:

  ```bash
  pnpm setup:libs /absolute/path/to/mpv-bundle
  ```

- Or override via `NIRA_MPV_LIB_DIR` / `MPV_RELEASE_ASSET_URL` before running `pnpm setup:libs`.
- If a Linux or Windows bundle script reports a missing runtime manifest, regenerate it on the target platform:

  ```bash
  pnpm sync:runtime:linux
  pnpm sync:runtime:win
  ```

</details>

---

## License

Licensed under the **GNU General Public License v3.0 only** (`GPL-3.0-only`). See [`LICENSE`](LICENSE) for details.

---

## Acknowledgements

Special thanks to:

- **[FengZeng](https://github.com/FengZeng)** and the [Soia](https://github.com/FengZeng/soia) project for the original player engine and architecture
- **[mpv](https://mpv.io)**, **[Tauri](https://tauri.app)**, **[Vue 3](https://vuejs.org)**, and **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** for powering Nira

---

<div align="center">

**If you like Nira, consider giving it a ⭐ on GitHub!**

<p>
  <a href="https://github.com/Amirmkf/soia/releases">⬇️ Download</a> ·
  <a href="https://github.com/Amirmkf/soia/issues">🐞 Report a Bug</a> ·
  <a href="https://github.com/Amirmkf/soia">⭐ Star on GitHub</a>
</p>

</div>
