<div align="center">

<img src="./src-tauri/icons/icon.png" alt="Nira" width="120" />

# Nira

**一款现代、跨平台的媒体播放器，适用于电影、剧集以及介于两者之间的一切内容。**

<p>
    🎬 HDR 与杜比视界 &nbsp;·&nbsp; 🎨 工作室主题与着色器 &nbsp;·&nbsp; 🌐 WebDAV / DLNA / SMB &nbsp;·&nbsp; 📱 网页遥控器
</p>

<p>
    <a href="https://github.com/Amirmkf/nira/releases"><img src="https://img.shields.io/badge/⬇%20Download%20Latest%20Release-6366f1?style=for-the-badge" alt="下载最新版本" /></a>
    <a href="https://github.com/Amirmkf/nira/issues"><img src="https://img.shields.io/badge/🐞%20Report%20a%20Bug-ef4444?style=for-the-badge" alt="报告 Bug" /></a>
</p>

<p>
    <img src="https://img.shields.io/github/v/release/Amirmkf/nira?style=flat-square&label=Latest%20Release&color=6366f1" alt="最新版本" />
    <img src="https://img.shields.io/github/stars/Amirmkf/nira?style=flat-square&color=f59e0b" alt="Stars" />
    <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux-0ea5e9?style=flat-square" alt="平台" />
    <img src="https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Vue%203%20%2B%20mpv-orange?style=flat-square" alt="基于 Tauri、Vue 和 mpv 构建" />
    <img src="https://img.shields.io/badge/License-GPL--3.0-green?style=flat-square" alt="许可证" />
</p>

<p><strong>简体中文</strong> · <a href="README.md">English</a> · <a href="README.ir-FA.md">فارسی</a></p>

</div>

<p align="center">
    <img src="docs/assets/screenshots/home-dock-dark.png" alt="Nira 应用预览" width="90%" />
</p>

> **Nira** 是一款基于 **mpv**、**Tauri v2** 和 **Vue 3** 构建的现代跨平台媒体播放器。它将精致的桌面工作室界面与硬件加速的 HDR/杜比视界渲染、按需本地与网络媒体库、基于浏览器的多设备远程控制以及实时投屏相结合。

<details>
    <summary><strong>📑 目录</strong></summary>

- [功能一览](#功能一览)
- [功能特性](#功能特性)
- [截图](#截图)
- [安装](#安装)
- [键盘快捷键](#键盘快捷键)
- [数据存储与安全](#数据存储与安全)
- [开发](#开发)
- [常见问题与故障排查](#常见问题与故障排查)
- [许可证](#许可证)
- [致谢](#致谢)

</details>

---

## 功能一览

| 类别 | 亮点 |
| :--- | :--- |
| 🎬 **播放** | HDR 与杜比视界、Blu-ray/DVD ISO、GLSL 着色器、自定义 `mpv.conf` |
| 🎨 **自定义** | 工作室主题、3 种侧边栏样式、浅色 / 深色 / 石墨色、紧凑模式 |
| 🌐 **串流** | SMB、WebDAV、DLNA、IPTV (M3U/M3U8)、投屏至 DLNA 与 Chromecast |
| 📱 **远程控制** | 二维码配对、多设备网页控制器、网络浏览 |
| 🔊 **音频与在线** | `yt-dlp` 在线串流、音频预设、双字幕、音轨记忆 |

---

## 功能特性

### 1. 高保真视频、HDR 与光盘播放

- **HDR 与杜比视界**渲染，支持 macOS 和 Windows *（Linux 目前不支持杜比视界）。*
- **Blu-ray 与 DVD ISO 支持**：打开或拖放本地 `.iso` 镜像，Nira 会自动检测光盘类型并启动最长片长标题。
- **自定义 GLSL 着色器**：在 **通用模式** 和 **动画模式** 中配置单个或堆叠的 `.glsl` 着色器链，支持逐次播放开关和实时色彩调整（亮度、对比度、饱和度、伽马、色调）以及无变形缩放和宽高比裁剪预设。
- **自定义 `mpv.conf`**：直接在 **设置 → 播放** 中加载外部 `mpv.conf` 文件。

### 2. 模块化工作区、主题与侧边栏样式

- **媒体库位置**：在 **主页** 中连接本地文件夹、已保存的网络共享或自定义串流/播放列表路径，并按需手动扫描，零后台索引开销。
- **侧边栏主题**：从 **设置 → 外观** 中或通过快速侧边栏切换，在 **停靠式工作室**、**经典浮动** 和 **紧凑栏** 之间无缝切换。
- **外观与本地化**：选择 **系统（自动）**、**浅色**、**深色** 或 **石墨色** 主题，切换 **紧凑模式**，并在 **English** 和 **简体中文** 之间切换。

### 3. 在网络中串流与投屏

- **网络浏览器**：直接从 **SMB / Samba**、**WebDAV**（支持本地 HTTPS 证书固定和可选多线程缓冲）和 **HTTP DLNA** 源浏览和播放媒体，支持按名称/日期排序和统一连接管理。
- **投屏（DLNA 与 Chromecast）**：将本地文件、网络共享或在线串流投屏至 DLNA 媒体渲染器和 Chromecast 设备，并自动推进队列。

  > [!IMPORTANT]
  > 投屏时请保持 Nira 运行 — Nira 会在源端和接收端之间中转媒体流。

- **IPTV 与播放列表**：解析 **M3U / M3U8** 播放列表并检测实时流，创建和重新排序原生播放列表，并跟踪续播历史。
- **上下文播放列表侧边栏**：播放时，侧边栏会跟随当前内容，而不是显示单一平铺列表。**相关** 使用剧集/季/集匹配器展示当前剧集的相邻剧集，**文件夹** 列出当前文件旁边的其他文件（支持本地、WebDAV、DLNA 和 SMB 源），**收藏** 汇总所有已加星标的内容，**播放列表** 保存您的列表和播放队列。
- **收藏作为唯一事实来源**：可从主页卡片、顶栏、播放上下文菜单或侧边栏行中为媒体加星标。Nira 会将星标写入受保护的 **收藏** 播放列表，重新读取播放列表快照，并在启动时如果数据库中不再存在该播放列表则重新创建，确保星标不会静默失效。

### 4. 在线视频（`yt-dlp`）与音频引擎

- **增强型在线串流**：内置 `yt-dlp` 集成，支持将 YouTube 播放列表作为原生播放列表，可配置 **最大串流分辨率**（最高 `4320p`）、**首选视频编码**（`Auto`、`H.264`、`H.265`、`AV1`、`VP9`）、**浏览器 Cookie** 和 HTTP 代理路由。
- **音频效果与输出控制**：使用 **电影**、**音乐**、**游戏** 或 **自定义** 预设（环绕、氛围、清晰度、低音增强和动态增强）微调播放效果，可按媒体或全局设置*（需要解码后的 PCM 音频）*，并支持音频输出设备切换和直通。

### 5. 字幕与播放工具

- **双字幕**，适用于双语观看，支持独立定位以及可自定义的字体、大小和颜色样式。
- **模糊字幕匹配与在线搜索**：自动匹配同目录字幕文件，并搜索 **OpenSubtitles**（支持 `NIRA_OPENSUBTITLES_API_KEY`）和 **SubSource**，并本地缓存结果。
- **音轨与延迟记忆**：记住每个视频选择的音频和字幕轨道（包括外部轨道），并提供可配置的音频/字幕延迟滑块范围。
- **桌面优化**：macOS 和 Windows 上的画中画（**PiP**）、带实时速度遥测的智能网络缓冲、可配置的跳过片头与图像显示时长，以及 Windows 上的实验性 **壁纸模式**。

### 6. 基于浏览器的远程控制器

在 **设置** 中或从播放上下文菜单扫描二维码，即可通过本地网络将手机、平板或桌面浏览器配对。多个远程客户端可同时控制同一会话：

- 播放、暂停、进度跳转、音量、速度和播放列表队列导航
- 添加、浏览和播放 **WebDAV / SMB / DLNA** 网络源
- 切换音频和字幕轨道并打开直接媒体 URL

#### 底层原理

桌面应用和网页遥控器是两个独立的客户端，由相同的 Rust 核心服务驱动。查看[架构指南](docs/architecture.md)了解客户端边界和契约检查。

播放直接通过 Nira 自有的 Rust FFI 绑定进入上游 **libmpv** — 无需构建包装库或单独的原生辅助程序 — macOS 窗口边框、画中画、HDR 输出和 Now Playing 集成均为第一方 AppKit 代码。

---

## 截图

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
    <strong>网页遥控器</strong><br>
    <img src="docs/assets/screenshots/remote-controller.webp" alt="网页遥控器" width="90%" />
</p>

<p align="center">
    <strong>共享后端架构</strong><br>
    <img src="docs/assets/diagrams/shared-backend.webp" alt="共享后端架构" width="90%" />
</p>

---

## 安装

从[发布页面](https://github.com/Amirmkf/nira/releases)下载安装程序和便携存档。

| 平台 | 要求 | 下载 |
| :--- | :--- | :--- |
| 🍎 **macOS** | 13+，Apple silicon 与 Intel | `.dmg` — 将 `Nira.app` 拖入 Applications 文件夹 |
| 🪟 **Windows** | x64 与 ARM64 | NSIS 安装程序或便携存档 |
| 🐧 **Linux** | x64 与 ARM64 | `.deb`、`.rpm` 或 AppImage |

> [!NOTE]
> Linux 构建面向 **Wayland** 会话（已在 Ubuntu 和 Fedora Wayland 上测试）；不支持纯 `X11` 会话。

### Linux 软件包（`.deb` / `.rpm`）

两个包都声明了运行时库依赖，包管理器会自动安装 — 请使用 `apt`/`dnf` 安装，而不是只会报告缺依赖的 `dpkg -i`/`rpm -i`：

| 软件包 | 声明的依赖 |
| :--- | :--- |
| `.deb` | `libmpv2`、`libavformat60`、`libavcodec60`、`libavutil58`、`libswscale7` |
| `.rpm` | `mpv-libs`、`ffmpeg-libs` *（均来自 RPM Fusion）* |

```bash
# Debian / Ubuntu — apt 会解析依赖
sudo apt install ./Nira-*.deb

# Fedora — 先启用 RPM Fusion（mpv-libs 与 ffmpeg-libs 位于其中），再安装；
# --allowerasing 会用完整版替换 Fedora 的 ffmpeg-free 库
sudo dnf install \
  https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm \
  https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm
sudo dnf install --allowerasing ./Nira-*.rpm
```

> [!NOTE]
> `.deb` 中的依赖名是 FFmpeg 6 / `libmpv2` 的 soname，可在 Ubuntu 24.04+ 与 Debian 13 上解析。若发行版仍提供 FFmpeg 5（Ubuntu 22.04、Debian 12），`apt` 会报告 `libavformat60` 等依赖无法满足 — 请改为在该发行版上从源码构建（参见[开发](#开发)）。

Homebrew cask 和 winget 包仅为上游 Nira 发布，因此本 Fork 仅提供 GitHub Releases；使用[开发](#开发)命令自行构建安装包。

---

## 键盘快捷键

| 输入 | 操作 |
| :--- | :--- |
| `Space` | 播放 / 暂停 |
| `Left` / `Right` | 向后 / 向前跳转*（步长可在设置中配置）* |
| `Up` / `Down` | 音量增加 / 减少 5% |
| `I` | 切换播放信息叠加层 |
| `Esc` | 退出全屏 |
| 双击视频 | 切换全屏 |
| 中键点击视频 | 隐藏或显示播放控制*（悬停指针将在 3 秒内保持抑制）* |

---

## 数据存储与安全

应用数据位于操作系统标准的 Tauri 本地应用数据目录中：

| 文件 | 内容 |
| :--- | :--- |
| `media.db` | 播放列表、播放列表条目、媒体库位置、播放历史和安装元数据 |
| `state.json` | UI 状态、主题/侧边栏偏好、音频效果和设置 |
| `network_connections.json` | 已保存的 SMB、WebDAV 和 DLNA 连接*（包括固定 HTTPS 服务器的 TLS 证书）* |
| `thumbnails/` | 为 Now Playing 和历史记录捕获的封面图 |

### 安全架构

- **🔒 严格 CSP 与安全渲染**：Tauri 强制执行锁定的内容安全策略（`default-src 'self'`、`object-src 'none'`、`frame-ancestors 'none'`），动态资源如遥控器二维码避免原始 HTML 注入。
- **🛡️ 已验证的原生边界**：MPV IPC 命令在到达播放器前经过验证，DLNA 和播放列表操作受字节大小限制，任何可能逃逸源根目录的浏览路径段都会被拒绝。
- **🌐 网络与代理加固**：WebDAV HTTPS 连接支持证书固定以拒绝意外的证书变更，网络连接注册会阻止云元数据端点和格式错误的 scheme，DLNA 设备描述发现不会跟随 HTTP 重定向。
- **🔑 API 密钥与本地凭证**：在线字幕提供商密钥由用户提供或通过 `NIRA_OPENSUBTITLES_API_KEY` 读取，而非硬编码。

> [!WARNING]
> `network_connections.json` 中保存的网络共享凭证以明文形式本地存储 — 请避免在共享机器上使用敏感的生产凭证。

---
## 路线图与后续计划

> 以下是计划或正在进行的工作。优先级可能会调整 — 有想法或想帮忙？[提交 Issue](https://github.com/Amirmkf/nira/issues)。

| # | 计划项 | 描述 |
| :-- | :----------- | :---------- |
| 1 | 🔊 **改进的音频均衡器与重构模式** | 使用更强大的均衡器和重新设计的模式系统（电影 / 音乐 / 游戏 / 自定义）重建音频引擎，实现对播放声音的精细控制。 |
| 2 | 🎬 **Linux 上的杜比视界** | 为 Linux 带来杜比视界播放 — 目前仅在 macOS 和 Windows 上可用。 |
| 3 | 🖥️ **X11 会话支持** | 在 Wayland 基础上全面支持 X11 会话。*（Linux 构建目前需要 Wayland；参见[安装](#安装)。）* |
| 4 | 🎨 **更多主题与样式** | 除当前的浅色 / 深色 / 石墨色和侧边栏样式外，提供更多 UI 主题和视觉样式 — 包括 **玻璃** 主题等。 |
| 5 | ✨ **多着色器与实时切换** | 支持多个 GLSL 着色器，并可在视频播放期间直接实时切换着色器。 |
| 6 | ⚙️ **图形化 mpv 配置** | 用于管理 `mpv.conf` 设置的 GUI — 无需再手动编辑配置文件。 |
| 7 | ⌨️ **播放器风格键盘快捷键预设** | 匹配 **VLC**、**KMPlayer** 和 **PotPlayer** 的键盘快捷键布局，并可快速切换。 |
| 8 | 🧹 **优化与代码清理** | 持续进行性能优化和代码清理 — 更快、更精简的播放器，以及更易于贡献的代码库。 |
| 9 | 📱 **浏览器遥控器的更多选项** | 扩展网页遥控器，除播放/暂停、跳转、音量和轨道切换外提供更多控制和设置。 |

> [!NOTE]
> Linux 上的杜比视界和 X11 支持是更庞大的工程，作为长期目标跟踪。其他所有内容可能会逐步、逐版本落地。

---

## 开发

<details>
    <summary><strong>🚀 开发环境、先决条件与构建步骤</strong></summary>

### 1. 先决条件

- **Node.js 22** 和 **pnpm** *（版本已在 `package.json` 中固定）* — 使用 `corepack enable` 启用固定版本
- **Rust** 稳定工具链（`rustup`）
- 直接运行 `cargo` 时需要的 **`dist/`** 目录（`mkdir -p dist`）；`pnpm tauri dev` 会自动创建
- 平台 Tauri v2 构建依赖与 mpv/FFmpeg 运行时库 — 首次运行 `pnpm tauri dev` 前，请按下面的平台说明安装

### 2. 平台准备（每台机器只需一次）

#### macOS（Apple silicon 与 Intel）

```bash
# Xcode 命令行工具以及上游 mpv/FFmpeg 库
xcode-select --install
brew install mpv ffmpeg pkg-config

# 将 Homebrew 的 dylib 与 MoltenVK ICD 清单复制到 src-tauri/libs，
# 规范化 install name 并进行 ad-hoc 签名
pnpm setup:libs
```

在 Apple silicon 上交叉构建 Intel 包还需要额外的 Rust target：

```bash
rustup target add x86_64-apple-darwin
MPV_TARGET_ARCH=x86_64 pnpm tauri build --target x86_64-apple-darwin --bundles app
```

#### Linux（Wayland）

Ubuntu / Debian — 开发头文件，以及 `pnpm bundle:linux:release` 构建 `.deb`、`.rpm` 和 AppImage 所需的工具：

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libmpv-dev \
    libavformat-dev libavcodec-dev libavutil-dev libswscale-dev \
    libsmbclient-dev patchelf rpm libfuse2t64 squashfs-tools \
    xdg-utils desktop-file-utils
```

Ubuntu 24.04 之前的版本请把 `libfuse2t64` 换成 `libfuse2`。

Arch / CachyOS：

```bash
sudo pacman -S --needed base-devel pkgconf gtk3 webkit2gtk-4.1 librsvg \
    libayatana-appindicator mpv ffmpeg smbclient patchelf rpm fuse2 \
    squashfs-tools xdg-utils desktop-file-utils
```

Fedora：

```bash
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config gtk3-devel webkit2gtk4.1-devel \
    librsvg2-devel libappindicator-gtk3-devel mpv-libs-devel ffmpeg-free-devel \
    libsmbclient-devel patchelf rpm fuse squashfs-tools xdg-utils desktop-file-utils
```

然后校验运行时库：

```bash
pnpm setup:libs
```

`pnpm setup:libs` 会通过 `pkg-config` 查找 `mpv`、`libavformat`、`libavcodec`、`libavutil` 和 `libswscale` 并链接发行版提供的库；`NIRA_USE_SYSTEM_MPV=1` 可显式跳过捆绑库步骤。

#### Windows（x64 与 ARM64）

- **Visual Studio C++ Build Tools**，勾选 *使用 C++ 的桌面开发* 工作负载（MSVC、Windows SDK）— `cargo` 及生成 mpv 导入库时必需
- **LLVM**（`winget install LLVM.LLVM`）*或* 用于同一步骤的 MSVC `dumpbin.exe`/`lib.exe`
- **7-Zip**，用于解压下载的 mpv/FFmpeg 压缩包
- WebView2 运行时（Windows 11 已内置；Windows 10 上由 NSIS 安装程序安装）

```powershell
pnpm install
pnpm setup:libs:win -- --arch x64     # ARM64 主机使用 --arch arm64
```

`pnpm setup:libs:win` 会下载 `mpv-dev` 与 GPL-shared 版 FFmpeg 构建，并在 `src-tauri/libs/mpv` 下生成 `.lib` 导入库。首次运行 `pnpm bundle:win:release` 时 Tauri 会自动下载 NSIS 工具链。

#### 从 Linux 交叉编译 Windows 构建

x64 MSVC 构建可在 Arch Linux 上完成：

```bash
sudo pacman -S --needed clang lld llvm nsis unzip 7zip zip
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
pnpm setup:libs:win -- --target x86_64-pc-windows-msvc

pnpm check:win:cross     # 校验 cargo-xwin、llvm 工具、makensis 与运行时库
pnpm bundle:win:cross    # NSIS 安装程序 + 便携 zip
```

便携包步骤需要 `zip`、`python3` 或 `bsdtar`。

### 3. 设置与运行

```bash
# 安装 JS 依赖
pnpm install

# 准备/校验当前平台的 mpv + FFmpeg 运行时库
pnpm setup:libs          # macOS、Linux
pnpm setup:libs:win      # Windows

# 以开发模式启动 Nira（Vite 端口 3000 + Tauri 桌面外壳）
pnpm tauri dev
```

如需在无原生播放的情况下预览浏览器 UI，运行 `pnpm dev`，打开 `/` 查看桌面外壳，或打开 `/remote.html` 查看网页遥控器。

可选环境变量：`NIRA_OPENSUBTITLES_API_KEY` 用于在线字幕搜索；`MPV_LOCAL_BUNDLE_DIR` / `MPV_RELEASE_ASSET_URL` 可用自定义 mpv 捆绑包替代默认来源。

### 4. 检查与构建

```bash
# 运行版本检查、架构/契约检查以及单元/回归测试
pnpm check:all

# 仅前端回归（播放流程、侧边栏主题、剧集匹配器、
# 收藏切换规划器和安全加固）
pnpm check:frontend-regressions

# 类型检查并构建两个前端入口
pnpm build

# 生产平台安装包
pnpm bundle:mac:release
pnpm bundle:linux:release
pnpm bundle:win:release

# 从 Linux 交叉编译 Windows NSIS + 便携构建
pnpm check:win:cross
pnpm bundle:win:cross
```

</details>

---

## 常见问题与故障排查

<details>
    <summary><strong>macOS 提示 "Nira 已损坏，无法打开"</strong></summary>

预构建的 macOS 版本尚未使用 Apple Developer ID 证书签名，因此 Gatekeeper 可能会阻止首次启动。

1. 右键点击 `Nira.app`，点击 **打开**，并在对话框中确认 **打开**。
2. 或在终端中移除隔离属性：

   ```bash
   xattr -r -d com.apple.quarantine /Applications/Nira.app
   ```

3. 您也可以从 **系统设置 → 隐私与安全 → 打开 Anyway** 中允许该应用。

</details>

<details>
    <summary><strong>Linux 构建依赖与系统 <code>libmpv</code> 与捆绑库</strong></summary>

安装所需的 Ubuntu/Debian 开发包：

```bash
sudo apt update
sudo apt install -y \
    build-essential curl wget file \
    libssl-dev libglib2.0-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev pkg-config \
    libwebkit2gtk-4.1-dev libmpv-dev \
    libavformat-dev libavcodec-dev libavutil-dev libswscale-dev \
    libsmbclient-dev patchelf squashfs-tools xdg-utils desktop-file-utils
```

- 当系统安装了 `libmpv` 和 FFmpeg 开发包时（可通过 `pkg-config` 检测），Nira 会在 Linux 上自动使用它们（`NIRA_USE_SYSTEM_MPV=1` 可跳过捆绑运行时库步骤）。
- 捆绑的 macOS 和 Windows 运行时库为上游 mpv 原版构建（macOS 上的 Homebrew `mpv`、Windows 上的 mpv-winbuild 发布版），因此无需构建修改过的 mpv 分支或额外的原生辅助库。
- 如需改用自定义或捆绑的 `mpv` 目录构建：

  ```bash
  pnpm setup:libs /absolute/path/to/mpv-bundle
  ```

- 或在运行 `pnpm setup:libs` 之前通过 `NIRA_MPV_LIB_DIR` / `MPV_RELEASE_ASSET_URL` 覆盖。
- 如果 Linux 或 Windows 打包脚本报告缺少运行时清单，请在目标平台重新生成：

  ```bash
  pnpm sync:runtime:linux
  pnpm sync:runtime:win
  ```

</details>

---

## 许可证

根据 **GNU 通用公共许可证 v3.0 仅限**（`GPL-3.0-only`）授权。详情见 [`LICENSE`](LICENSE)。

---

## 致谢

特别感谢：

- **[FengZeng](https://github.com/FengZeng)** 和 [Soia](https://github.com/FengZeng/soia) 项目提供的原始播放器引擎和架构
- **[mpv](https://mpv.io)**、**[Tauri](https://tauri.app)**、**[Vue 3](https://vuejs.org)** 和 **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** 为 Nira 提供动力

---

<div align="center">

**如果您喜欢 Nira，欢迎在 GitHub 上给它一颗 ⭐！**

<p>
    <a href="https://github.com/Amirmkf/nira/releases">⬇️ 下载</a> ·
    <a href="https://github.com/Amirmkf/nira/issues">🐞 报告 Bug</a> ·
    <a href="https://github.com/Amirmkf/nira">⭐ 在 GitHub 上加星</a>
</p>

</div>
