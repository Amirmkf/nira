#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

LIBS_DIR="$PROJECT_ROOT/src-tauri/libs"
MPV_OUTPUT_DIR="$LIBS_DIR/mpv"
STAMP_FILE="$MPV_OUTPUT_DIR/.nira-media-stack.json"
NIRA_CACHE_DIR="${NIRA_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/nira}"
DOWNLOAD_CACHE_DIR="$NIRA_CACHE_DIR/downloads"
LOCAL_BUNDLE_ARG=""
FORCE_REBUILD="${NIRA_FORCE_REBUILD:-0}"
DEFAULT_MPV_RELEASE_REPO="${DEFAULT_MPV_RELEASE_REPO:-${GITHUB_REPOSITORY:-Amirmkf/nira}}"

NIRA_MPV_VERSION="${NIRA_MPV_VERSION:-v0.42.0}"
NIRA_LIBPLACEBO_VERSION="${NIRA_LIBPLACEBO_VERSION:-v7.387.0}"
FFMPEG_RELEASE_REPO="${FFMPEG_RELEASE_REPO:-BtbN/FFmpeg-Builds}"
FFMPEG_RELEASE_TAG="${FFMPEG_RELEASE_TAG:-latest}"
FFMPEG_BRANCH_PREFIX="${FFMPEG_BRANCH_PREFIX:-n8}"
# FFmpeg 8 ships libavformat major 62. src-tauri/src/ffmpeg/ffi.rs is written for that ABI,
# so a bundle built from a newer FFmpeg branch (master = major 63) must not slip through.
NIRA_FFMPEG_AVFORMAT_MAJOR="${NIRA_FFMPEG_AVFORMAT_MAJOR:-62}"

usage() {
  echo "Usage: $0 [--force] [local-mpv-bundle-dir]"
  echo ""
  echo "  (no args)              download/build the pinned media stack, or skip it when it is already present"
  echo "  local-mpv-bundle-dir   install mpv libs from a local directory"
  echo "  --force, -f            ignore cached downloads and rebuild the stack"
}

for arg in "$@"; do
  case "$arg" in
    --force|-f)
      FORCE_REBUILD=1
      ;;
    --help|-h)
      usage
      exit 0
      ;;
    -*)
      echo "[ERROR] Unsupported argument: $arg"
      usage
      exit 1
      ;;
    *)
      if [[ -n "$LOCAL_BUNDLE_ARG" ]]; then
        echo "[ERROR] Too many arguments."
        usage
        exit 1
      fi
      LOCAL_BUNDLE_ARG="$arg"
      ;;
  esac
done

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "[ERROR] setup_runtime_libs_linux.sh requires a Linux host."
  exit 1
fi

if [[ -n "$LOCAL_BUNDLE_ARG" ]]; then
  MPV_LOCAL_BUNDLE_DIR="$LOCAL_BUNDLE_ARG"
fi

echo "📂 Project Root Directory: $PROJECT_ROOT"
mkdir -p "$LIBS_DIR"

stack_stamp_content() {
  printf '{\n  "mpv": "%s",\n  "libplacebo": "%s",\n  "ffmpegBranch": "%s",\n  "ffmpegAvformatMajor": "%s",\n  "arch": "%s"\n}\n' \
    "$NIRA_MPV_VERSION" "$NIRA_LIBPLACEBO_VERSION" "$FFMPEG_BRANCH_PREFIX" \
    "$NIRA_FFMPEG_AVFORMAT_MAJOR" "$(normalize_linux_arch)"
}

write_stack_stamp() {
  stack_stamp_content > "$STAMP_FILE"
}

read_avformat_major() {
  local lib_dir="$1"
  local soname
  soname="$(readelf -d "$lib_dir/libavformat.so" 2>/dev/null \
    | sed -n 's/.*Library soname: \[\([^]]*\)\].*/\1/p' \
    | head -n 1)"
  printf '%s' "$soname" | sed -n 's/^libavformat\.so\.\([0-9]\+\)$/\1/p'
}

# Reuse the libraries already in src-tauri/libs/mpv when they come from the same
# pinned versions. This avoids a repeated FFmpeg download plus mpv/libplacebo build.
stack_is_up_to_date() {
  local required
  local major

  if [[ "$FORCE_REBUILD" == "1" ]]; then
    return 1
  fi
  if [[ ! -f "$STAMP_FILE" ]]; then
    return 1
  fi
  if [[ "$(cat "$STAMP_FILE")" != "$(stack_stamp_content)" ]]; then
    return 1
  fi
  for required in libmpv.so libavformat.so libavcodec.so libavutil.so libswscale.so; do
    if [[ ! -e "$MPV_OUTPUT_DIR/$required" ]]; then
      return 1
    fi
  done

  major="$(read_avformat_major "$MPV_OUTPUT_DIR")"
  [[ "$major" == "$NIRA_FFMPEG_AVFORMAT_MAJOR" ]]
}

# Download once into the user cache, then reuse the file until --force.
fetch_cached_asset() {
  local url="$1"
  local dest_file="$2"
  local name
  local cached

  name="$(basename "${url%%\?*}")"
  cached="$DOWNLOAD_CACHE_DIR/$name"

  if [[ "$FORCE_REBUILD" != "1" && -s "$cached" ]]; then
    echo "♻️  Using cached download: $cached"
    cp -f "$cached" "$dest_file"
    return
  fi

  mkdir -p "$DOWNLOAD_CACHE_DIR"
  echo "⬇️ Downloading: $name"
  local partial="$dest_file.part"
  rm -f "$partial"
  curl -fL --retry 3 --retry-delay 1 -o "$partial" "$url"
  mv -f "$partial" "$dest_file"
  cp -f "$dest_file" "$cached"
}

normalize_linux_arch() {
  local raw="${MPV_TARGET_ARCH:-$(uname -m)}"
  local lower
  lower="$(printf '%s' "$raw" | tr '[:upper:]' '[:lower:]')"
  case "$lower" in
    arm64|aarch64)
      echo "arm64"
      ;;
    x86_64|amd64|x64|intel)
      echo "x64"
      ;;
    *)
      echo "$lower"
      ;;
  esac
}

fetch_release_json() {
  local api_url="$1"
  local auth_token="${MPV_GITHUB_TOKEN:-${GITHUB_TOKEN:-}}"
  local -a curl_args

  curl_args=(
    -fsSL
    -H "Accept: application/vnd.github+json"
    -H "X-GitHub-Api-Version: 2022-11-28"
  )

  if [[ -n "$auth_token" ]]; then
    curl_args+=(-H "Authorization: Bearer $auth_token")
  fi

  if ! curl "${curl_args[@]}" "$api_url"; then
    echo "[ERROR] Failed to query release metadata: $api_url" >&2
    echo "[ERROR] If this happens in CI, set MPV_GITHUB_TOKEN or GITHUB_TOKEN to avoid anonymous GitHub API limits." >&2
    return 1
  fi
}

select_asset_url() {
  local release_json="$1"
  local explicit_url="${2:-}"
  local asset_urls
  local candidate
  local arch
  local arch_pattern

  if [[ -n "$explicit_url" ]]; then
    echo "$explicit_url"
    return
  fi

  asset_urls="$(printf '%s\n' "$release_json" | awk -F\" '/browser_download_url/ {print $4}')"
  if [[ -z "$asset_urls" ]]; then
    return
  fi

  arch="$(normalize_linux_arch)"
  case "$arch" in
    arm64)
      arch_pattern='(arm64|aarch64)'
      ;;
    x64)
      arch_pattern='(x86_64|amd64|x64|intel|linux64)'
      ;;
    *)
      arch_pattern="(${arch})"
      ;;
  esac

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(linux|gnu|musl).*(tar\.xz|tar\.gz|tgz|zip|so(\..+)?)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(tar\.xz|tar\.gz|tgz|zip|so(\..+)?)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi
}

select_ffmpeg_linux_asset_url() {
  local release_json="$1"
  local arch
  local ffmpeg_arch
  local asset_urls
  local candidate

  if [[ -n "${FFMPEG_RELEASE_ASSET_URL:-}" ]]; then
    echo "$FFMPEG_RELEASE_ASSET_URL"
    return
  fi

  arch="$(normalize_linux_arch)"
  case "$arch" in
    arm64)
      ffmpeg_arch="linuxarm64"
      ;;
    x64)
      ffmpeg_arch="linux64"
      ;;
    *)
      echo "[ERROR] Unsupported Linux architecture for FFmpeg prebuilt download: $arch" >&2
      return 1
      ;;
  esac

  asset_urls="$(printf '%s\n' "$release_json" | awk -F\" '/browser_download_url/ {print $4}')"
  if [[ -z "$asset_urls" ]]; then
    return 1
  fi

  # Prefer pinned FFmpeg branch (e.g. n8.x) GPL-shared archive matching Nira's FFmpeg 8 ABI.
  # BtbN names branch assets `ffmpeg-n8.1-latest-linux64-gpl-shared-8.1.tar.xz`, so the
  # version suffix is optional here. Without it, only the master asset matches and the
  # bundle silently gets a newer, incompatible FFmpeg ABI.
  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -E "ffmpeg-${FFMPEG_BRANCH_PREFIX}[^/]*-${ffmpeg_arch}-gpl-shared(-[0-9][0-9.]*)?\.tar\.xz$" \
    | sort -V \
    | tail -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return 0
  fi

  # Fallback to latest GPL-shared snapshot if branch asset is absent.
  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -E "ffmpeg-master-latest-${ffmpeg_arch}-gpl-shared\.tar\.xz$" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return 0
  fi

  return 1
}

extract_asset() {
  local asset_file="$1"
  local extract_dir="$2"
  local file_name

  file_name="$(basename "$asset_file")"

  case "$file_name" in
    *.tar.xz|*.txz)
      tar -xJf "$asset_file" -C "$extract_dir"
      ;;
    *.tar.gz|*.tgz)
      tar -xzf "$asset_file" -C "$extract_dir"
      ;;
    *.zip)
      unzip -q "$asset_file" -d "$extract_dir"
      ;;
    *.so|*.so.*)
      cp -f "$asset_file" "$extract_dir/"
      ;;
    *)
      echo "[ERROR] Unsupported asset format: $file_name"
      exit 1
      ;;
  esac
}

is_excluded_runtime_so() {
  local so_name="$1"
  case "$so_name" in
    linux-vdso.so*|ld-linux*.so*|\
    libc.so*|libm.so*|libpthread.so*|libdl.so*|librt.so*|libresolv.so*|libutil.so*|libanl.so*|libnsl.so*|\
    libstdc++.so*|libgcc_s.so*|libgomp.so*|\
    libGL*.so*|libEGL*.so*|libGLES*.so*|libGLX*.so*|libGLdispatch.so*|libOpenGL.so*|\
    libgbm.so*|libdrm*.so*|libwayland-*.so*|libvulkan.so*|\
    libX11*.so*|libXext.so*|libXrender.so*|libXrandr.so*|libXinerama.so*|libXfixes.so*|libXi.so*|\
    libXdamage.so*|libXcomposite.so*|libXcursor.so*|libxcb*.so*|libxkbcommon*.so*|libXau.so*|libXdmcp.so*|\
    libpulse*.so*|libpipewire*.so*|libasound.so*|\
    libva.so*|libva-*.so*|libvdpau.so*|\
    libglib-2.0.so*|libgobject-2.0.so*|libgio-2.0.so*|libgmodule-2.0.so*|libdbus-1.so*|\
    libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libfribidi.so*|libexpat.so*|libz.so*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

copy_so_entry_preserving_symlinks() {
  local src_entry="$1"
  local dest_dir="$2"
  local entry_name
  entry_name="$(basename "$src_entry")"

  if is_excluded_runtime_so "$entry_name"; then
    return 0
  fi

  if [[ -L "$src_entry" ]]; then
    local link_target
    link_target="$(readlink "$src_entry")"
    local target_base
    target_base="$(basename "$link_target")"
    if is_excluded_runtime_so "$target_base"; then
      return 0
    fi
    ln -sf "$target_base" "$dest_dir/$entry_name"
  elif [[ -f "$src_entry" ]]; then
    cp -f "$src_entry" "$dest_dir/$entry_name"
    chmod 0755 "$dest_dir/$entry_name"
  fi
}

collect_transitive_runtime_sos() {
  local output_dir="$1"
  local queue_file
  local visited_file
  queue_file="$(mktemp "${TMPDIR:-/tmp}/nira-ldd-queue.XXXXXX")"
  visited_file="$(mktemp "${TMPDIR:-/tmp}/nira-ldd-visited.XXXXXX")"

  find "$output_dir" -maxdepth 1 -type f -name '*.so*' | sort > "$queue_file"

  while [[ -s "$queue_file" ]]; do
    local current
    current="$(head -n 1 "$queue_file")"
    tail -n +2 "$queue_file" > "${queue_file}.next"
    mv "${queue_file}.next" "$queue_file"

    if grep -Fxq "$current" "$visited_file" 2>/dev/null; then
      continue
    fi
    echo "$current" >> "$visited_file"

    while IFS= read -r ldd_line; do
      local dep_name=""
      local dep_path=""

      if [[ "$ldd_line" == *"=> not found"* ]]; then
        dep_name="$(printf '%s' "$ldd_line" | awk '{print $1}')"
        if [[ ! -e "$output_dir/$dep_name" ]] && ! is_excluded_runtime_so "$dep_name"; then
          rm -f "$queue_file" "$visited_file"
          echo "[ERROR] Unresolved shared library dependency '$dep_name' required by $(basename "$current")" >&2
          exit 1
        fi
        continue
      fi

      if [[ "$ldd_line" == *"=> /"* ]]; then
        dep_name="$(printf '%s' "$ldd_line" | awk '{print $1}')"
        dep_path="$(printf '%s' "$ldd_line" | awk '{print $3}')"
      elif [[ "$ldd_line" == /* ]]; then
        dep_path="$(printf '%s' "$ldd_line" | awk '{print $1}')"
        dep_name="$(basename "$dep_path")"
      else
        continue
      fi

      [[ -z "$dep_path" || ! -e "$dep_path" ]] && continue
      if is_excluded_runtime_so "$dep_name"; then
        continue
      fi

      local real_dep
      real_dep="$(readlink -f "$dep_path")"
      local real_name
      real_name="$(basename "$real_dep")"
      if is_excluded_runtime_so "$real_name"; then
        continue
      fi

      if [[ ! -e "$output_dir/$real_name" ]]; then
        cp -f "$real_dep" "$output_dir/$real_name"
        chmod 0755 "$output_dir/$real_name"
        echo "$output_dir/$real_name" >> "$queue_file"
      fi

      if [[ "$dep_name" != "$real_name" && ! -e "$output_dir/$dep_name" ]]; then
        ln -sf "$real_name" "$output_dir/$dep_name"
      fi
    done < <(LD_LIBRARY_PATH="$output_dir:${LD_LIBRARY_PATH:-}" ldd "$current" 2>/dev/null || true)
  done

  rm -f "$queue_file" "$visited_file"
}

patch_origin_rpath_in_dir() {
  local output_dir="$1"
  if ! command -v patchelf >/dev/null 2>&1; then
    echo "[ERROR] patchelf is required to set \$ORIGIN RPATH on bundled Linux libraries." >&2
    exit 1
  fi

  while IFS= read -r so_file; do
    patchelf --set-rpath '$ORIGIN' --force-rpath "$so_file"
  done < <(find "$output_dir" -maxdepth 1 -type f -name '*.so*')
}

audit_staged_runtime_dir() {
  local staging_dir="$1"
  local so_file
  local needed
  local ldd_line

  while IFS= read -r so_file; do
    while IFS= read -r needed; do
      [[ -z "$needed" ]] && continue
      if [[ ! -e "$staging_dir/$needed" ]] && ! is_excluded_runtime_so "$needed"; then
        echo "[ERROR] Staged runtime library $(basename "$so_file") requires '$needed', which is neither staged nor excluded." >&2
        exit 1
      fi
    done < <(readelf -d "$so_file" 2>/dev/null | sed -n 's/.*(NEEDED).*Shared library: \[\([^]]*\)\].*/\1/p')

    while IFS= read -r ldd_line; do
      if [[ "$ldd_line" == *"=> not found"* ]]; then
        echo "[ERROR] Unresolved runtime dependency in staged $(basename "$so_file"): $ldd_line" >&2
        exit 1
      fi
    done < <(LD_LIBRARY_PATH="" ldd "$so_file" 2>/dev/null || true)
  done < <(find "$staging_dir" -maxdepth 1 -type f -name '*.so*')
}

assert_staged_ffmpeg_abi() {
  local staging_dir="$1"
  local soname
  local major

  soname="$(readelf -d "$staging_dir/libavformat.so" 2>/dev/null \
    | sed -n 's/.*Library soname: \[\([^]]*\)\].*/\1/p' \
    | head -n 1)"
  if [[ -z "$soname" ]]; then
    echo "[ERROR] Cannot read the libavformat SONAME from staged runtime libs." >&2
    exit 1
  fi

  major="$(printf '%s' "$soname" | sed -n 's/^libavformat\.so\.\([0-9]\+\)$/\1/p')"
  if [[ -z "$major" ]]; then
    echo "[ERROR] Unexpected libavformat SONAME: $soname" >&2
    exit 1
  fi
  if [[ "$major" != "$NIRA_FFMPEG_AVFORMAT_MAJOR" ]]; then
    echo "[ERROR] Staged FFmpeg has $soname (major $major), but Nira targets FFmpeg 8 (major $NIRA_FFMPEG_AVFORMAT_MAJOR)." >&2
    echo "[ERROR] src-tauri/src/ffmpeg/ffi.rs uses the FFmpeg 8 ABI, so a newer major breaks remux/thumbnails." >&2
    echo "[ERROR] Use the pinned branch (FFMPEG_BRANCH_PREFIX=n8) or point NIRA_FFMPEG_AVFORMAT_MAJOR at the major you compiled the bindings for." >&2
    exit 1
  fi
}

finalize_runtime_dir() {
  local source_dir="$1"
  local output_dir="$2"
  local staging_dir
  staging_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-mpv-stage.XXXXXX")"

  while IFS= read -r entry; do
    copy_so_entry_preserving_symlinks "$entry" "$staging_dir"
  done < <(find "$source_dir" \( -type f -o -type l \) -name '*.so*')

  # Remove broken symlinks whose target was excluded or missing
  while IFS= read -r link_entry; do
    if [[ ! -e "$link_entry" ]]; then
      rm -f "$link_entry"
    fi
  done < <(find "$staging_dir" -maxdepth 1 -type l)

  local so_count
  so_count="$(find "$staging_dir" -maxdepth 1 -type f -name '*.so*' | wc -l | tr -d ' ')"
  if [[ "$so_count" -eq 0 ]]; then
    rm -rf "$staging_dir"
    echo "[ERROR] No usable .so files found after exclusions." >&2
    exit 1
  fi

  collect_transitive_runtime_sos "$staging_dir"

  local root_mpv=""
  for candidate in "libmpv.so.2" "libmpv.so.1"; do
    if [[ -e "$staging_dir/$candidate" ]]; then
      root_mpv="$candidate"
      break
    fi
  done
  if [[ -z "$root_mpv" ]]; then
    local found_mpv
    found_mpv="$(find "$staging_dir" -maxdepth 1 -type f -name 'libmpv.so*' | sort | head -n 1 || true)"
    if [[ -z "$found_mpv" ]]; then
      rm -rf "$staging_dir"
      echo "[ERROR] Cannot find libmpv shared library in staged runtime." >&2
      exit 1
    fi
    root_mpv="$(basename "$found_mpv")"
  fi

  if [[ ! -e "$staging_dir/libmpv.so" ]]; then
    ln -sf "$root_mpv" "$staging_dir/libmpv.so"
  fi

  local ffmpeg_lib
  local ffmpeg_target
  for ffmpeg_lib in avformat avcodec avutil swscale; do
    ffmpeg_target="$(find "$staging_dir" -maxdepth 1 \( -type f -o -type l \) -name "lib${ffmpeg_lib}.so.*" | sort | head -n 1 || true)"
    if [[ -z "$ffmpeg_target" ]]; then
      rm -rf "$staging_dir"
      echo "[ERROR] Missing required FFmpeg runtime library: lib${ffmpeg_lib}.so.*" >&2
      exit 1
    fi
    if [[ ! -e "$staging_dir/lib${ffmpeg_lib}.so" ]]; then
      ln -sf "$(basename "$ffmpeg_target")" "$staging_dir/lib${ffmpeg_lib}.so"
    fi
  done

  assert_staged_ffmpeg_abi "$staging_dir"
  patch_origin_rpath_in_dir "$staging_dir"
  audit_staged_runtime_dir "$staging_dir"

  mkdir -p "$output_dir"
  rm -f "$STAMP_FILE"
  find "$output_dir" -maxdepth 1 \( -type f -o -type l \) -name '*.so*' -delete
  cp -a "$staging_dir"/. "$output_dir"/
  rm -rf "$staging_dir"
}

sync_tauri_linux_manifest() {
  local sync_script="$PROJECT_ROOT/scripts/sync_runtime_libs.mjs"
  if [[ ! -f "$sync_script" ]]; then
    echo "[ERROR] Missing script: $sync_script"
    exit 1
  fi
  if ! command -v node >/dev/null 2>&1; then
    echo "[ERROR] node command not found. Cannot sync Linux runtime manifest."
    exit 1
  fi
  node "$sync_script" --platform linux
}

verify_system_libmpv() {
  if ! command -v pkg-config >/dev/null 2>&1; then
    echo "[ERROR] pkg-config not found and NIRA_USE_SYSTEM_MPV=1 was set."
    exit 1
  fi

  local missing=()
  local pkg
  for pkg in mpv libavformat libavcodec libavutil libswscale; do
    if ! pkg-config --exists "$pkg" 2>/dev/null; then
      missing+=("$pkg")
    fi
  done

  if [[ ${#missing[@]} -gt 0 ]]; then
    echo "[ERROR] Missing system pkg-config packages: ${missing[*]}"
    echo "        Ubuntu/Debian: sudo apt-get install -y libmpv-dev libavformat-dev libavcodec-dev libavutil-dev libswscale-dev libsmbclient-dev pkg-config"
    echo "        Arch/CachyOS : sudo pacman -S mpv ffmpeg smbclient pkgconf"
    echo "        Fedora       : sudo dnf install mpv-libs-devel ffmpeg-free-devel libsmbclient-devel pkgconf-pkg-config"
    exit 1
  fi

  local mpv_ver
  mpv_ver="$(pkg-config --modversion mpv 2>/dev/null || echo unknown)"
  echo "✅ System upstream libmpv ($mpv_ver) and FFmpeg detected via pkg-config."
}

check_build_tools() {
  local missing=()
  local cmd
  for cmd in curl tar xz git meson ninja pkg-config patchelf ldd readelf cc c++ python3; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
      missing+=("$cmd")
    fi
  done

  if command -v python3 >/dev/null 2>&1; then
    if ! python3 -c "import jinja2" >/dev/null 2>&1; then
      missing+=("python3-jinja2")
    fi
  fi

  if [[ ${#missing[@]} -gt 0 ]]; then
    echo "[ERROR] Missing Linux media stack build tools: ${missing[*]}" >&2
    echo "[ERROR] On Ubuntu/Debian install:" >&2
    echo "        sudo apt-get install -y build-essential curl git xz-utils meson ninja-build pkg-config patchelf python3-jinja2 \\" >&2
    echo "          libvulkan-dev libshaderc-dev libwayland-dev libx11-dev libxext-dev libxrandr-dev libxpresent-dev libxss-dev \\" >&2
    echo "          libegl-dev libgl-dev libgbm-dev libdrm-dev libdisplay-info-dev libva-dev libvdpau-dev libass-dev libuchardet-dev libzimg-dev liblcms2-dev \\" >&2
    echo "          libbluray-dev libdvdnav-dev libdvdread-dev libpulse-dev libasound2-dev libpipewire-0.3-dev" >&2
    exit 1
  fi
}

install_mpv_from_local_bundle() {
  local output_dir="$1"
  local local_bundle_dir="${MPV_LOCAL_BUNDLE_DIR:-}"

  if [[ -z "$local_bundle_dir" || ! -d "$local_bundle_dir" ]]; then
    echo "[ERROR] Invalid MPV_LOCAL_BUNDLE_DIR: $local_bundle_dir"
    exit 1
  fi

  echo "📦 Using local mpv bundle: $local_bundle_dir"
  finalize_runtime_dir "$local_bundle_dir" "$output_dir"
  sync_tauri_linux_manifest
  echo "✅ mpv local bundle installed: $output_dir"
}

install_mpv_from_release_asset() {
  local output_dir="$1"
  local release_repo="${MPV_RELEASE_REPO:-$DEFAULT_MPV_RELEASE_REPO}"
  local release_tag="${MPV_RELEASE_TAG:-latest}"
  local explicit_url="${MPV_RELEASE_ASSET_URL:-}"
  local asset_url=""

  if [[ -n "$explicit_url" ]]; then
    asset_url="$explicit_url"
  else
    local release_api_url
    local release_json=""
    if [[ "$release_tag" == "latest" ]]; then
      echo "📥 Resolving latest mpv release asset from ${release_repo}..."
      release_api_url="https://api.github.com/repos/${release_repo}/releases/latest"
      if release_json="$(fetch_release_json "$release_api_url" 2>/dev/null)"; then
        asset_url="$(select_asset_url "$release_json" "")"
      fi
      if [[ -z "$asset_url" ]]; then
        release_api_url="https://api.github.com/repos/${release_repo}/releases/tags/latest"
        if release_json="$(fetch_release_json "$release_api_url" 2>/dev/null)"; then
          asset_url="$(select_asset_url "$release_json" "")"
        fi
      fi
    else
      release_api_url="https://api.github.com/repos/${release_repo}/releases/tags/${release_tag}"
      echo "📥 Resolving mpv release asset from ${release_repo}@${release_tag}..."
      release_json="$(fetch_release_json "$release_api_url")"
      asset_url="$(select_asset_url "$release_json" "")"
    fi
  fi

  if [[ -z "$asset_url" ]]; then
    echo "[ERROR] Cannot find a downloadable Linux asset in ${release_repo} (tag: ${release_tag})."
    exit 1
  fi

  local tmp_dir
  tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-mpv-rel.XXXXXX")"
  trap "rm -rf '$tmp_dir'" RETURN

  local asset_name
  asset_name="$(basename "${asset_url%%\?*}")"
  local asset_file="$tmp_dir/$asset_name"
  local extract_dir="$tmp_dir/extract"
  mkdir -p "$extract_dir"

  echo "⬇️ Downloading asset: $asset_name"
  fetch_cached_asset "$asset_url" "$asset_file"
  extract_asset "$asset_file" "$extract_dir"
  finalize_runtime_dir "$extract_dir" "$output_dir"
  sync_tauri_linux_manifest
  echo "✅ mpv release bundle installed: $output_dir"
}

clone_libplacebo() {
  local dest_dir="$1"
  local version="$2"
  local repo_url="${NIRA_LIBPLACEBO_REPO:-https://github.com/haasn/libplacebo.git}"
  local fallback_url="https://code.videolan.org/videolan/libplacebo.git"

  echo "📥 Cloning libplacebo ($version)..."
  if ! git clone --depth 1 --branch "$version" --recursive "$repo_url" "$dest_dir"; then
    rm -rf "$dest_dir"
    echo "[WARN] Primary libplacebo mirror failed, falling back to upstream VideoLAN repo..."
    git clone --depth 1 --branch "$version" --recursive "$fallback_url" "$dest_dir"
  fi
}

build_bundled_media_stack() {
  local output_dir="$1"
  check_build_tools

  local tmp_dir
  tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-linux-media.XXXXXX")"
  trap "rm -rf '$tmp_dir'" EXIT

  local stage_prefix="$tmp_dir/stage"
  local ffmpeg_dir="$tmp_dir/ffmpeg"
  local placebo_src="$tmp_dir/libplacebo-src"
  local placebo_build="$tmp_dir/libplacebo-build"
  local mpv_src="$tmp_dir/mpv-src"
  local mpv_build="$tmp_dir/mpv-build"
  local collect_dir="$tmp_dir/collect"
  mkdir -p "$stage_prefix" "$ffmpeg_dir" "$collect_dir"

  # 1. Download FFmpeg 8 GPL-shared
  local ffmpeg_url=""
  if [[ -n "${FFMPEG_RELEASE_ASSET_URL:-}" ]]; then
    ffmpeg_url="$FFMPEG_RELEASE_ASSET_URL"
  else
    local ffmpeg_api_url="https://api.github.com/repos/${FFMPEG_RELEASE_REPO}/releases/tags/${FFMPEG_RELEASE_TAG}"
    echo "📥 Resolving FFmpeg 8 GPL-shared archive from ${FFMPEG_RELEASE_REPO}@${FFMPEG_RELEASE_TAG}..."
    local ffmpeg_json
    ffmpeg_json="$(fetch_release_json "$ffmpeg_api_url")"
    ffmpeg_url="$(select_ffmpeg_linux_asset_url "$ffmpeg_json")" || {
      echo "[ERROR] Could not resolve Linux FFmpeg GPL-shared release archive." >&2
      exit 1
    }
  fi

  local ffmpeg_archive="$tmp_dir/$(basename "${ffmpeg_url%%\?*}")"
  fetch_cached_asset "$ffmpeg_url" "$ffmpeg_archive"
  tar -xJf "$ffmpeg_archive" -C "$ffmpeg_dir"

  local ffmpeg_root
  ffmpeg_root="$(find "$ffmpeg_dir" -mindepth 1 -maxdepth 1 -type d | head -n 1 || true)"
  if [[ -z "$ffmpeg_root" || ! -d "$ffmpeg_root/lib" || ! -d "$ffmpeg_root/include" ]]; then
    echo "[ERROR] Unexpected FFmpeg archive layout under: $ffmpeg_dir" >&2
    exit 1
  fi

  if [[ -d "$ffmpeg_root/lib/pkgconfig" ]]; then
    find "$ffmpeg_root/lib/pkgconfig" -maxdepth 1 -type f -name '*.pc' -exec \
      sed -i "s|^prefix=.*|prefix=${ffmpeg_root}|" {} +
  fi

  # 2. Build static libplacebo >= 7.387.0
  clone_libplacebo "$placebo_src" "$NIRA_LIBPLACEBO_VERSION"
  echo "🛠️ Building static libplacebo ($NIRA_LIBPLACEBO_VERSION)..."
  meson setup "$placebo_build" "$placebo_src" \
    --prefix="$stage_prefix" \
    --libdir=lib \
    --buildtype=release \
    -Ddefault_library=static \
    -Dopengl=enabled \
    -Dvulkan=enabled \
    -Dshaderc=auto \
    -Dglslang=auto \
    -Dlcms=auto \
    -Dd3d11=disabled \
    -Ddemos=false \
    -Dtests=false \
    -Dbench=false \
    -Dfuzz=false
  ninja -C "$placebo_build"
  ninja -C "$placebo_build" install

  # 3. Build mpv v0.42.0 linked against staged FFmpeg 8 + static libplacebo
  local mpv_repo="${NIRA_MPV_REPO:-https://github.com/mpv-player/mpv.git}"
  echo "📥 Cloning mpv ($NIRA_MPV_VERSION)..."
  git clone --depth 1 --branch "$NIRA_MPV_VERSION" "$mpv_repo" "$mpv_src"

  local multiarch=""
  multiarch="$(dpkg-architecture -qDEB_HOST_MULTIARCH 2>/dev/null || true)"
  local sys_pc=""
  if [[ -n "$multiarch" ]]; then
    sys_pc="/usr/lib/${multiarch}/pkgconfig:/usr/lib/pkgconfig:/usr/share/pkgconfig"
  else
    sys_pc="/usr/lib/pkgconfig:/usr/share/pkgconfig"
  fi
  # Inherited PKG_CONFIG_PATH (for example a newer Wayland from CI) must come
  # before the system dirs, otherwise the older system .pc files win.
  if [[ -n "${PKG_CONFIG_PATH:-}" ]]; then
    export PKG_CONFIG_PATH="${stage_prefix}/lib/pkgconfig:${ffmpeg_root}/lib/pkgconfig:${PKG_CONFIG_PATH}:${sys_pc}"
  else
    export PKG_CONFIG_PATH="${stage_prefix}/lib/pkgconfig:${ffmpeg_root}/lib/pkgconfig:${sys_pc}"
  fi

  echo "🛠️ Building libmpv ($NIRA_MPV_VERSION)..."
  meson setup "$mpv_build" "$mpv_src" \
    --prefix="$stage_prefix" \
    --libdir=lib \
    --buildtype=release \
    -Dlibmpv=true \
    -Dcplayer=false \
    -Dgpl=true \
    -Dbuild-date=false \
    -Dtests=false \
    -Dmanpage-build=disabled \
    -Dhtml-build=disabled \
    -Dpdf-build=disabled \
    -Dlua=disabled \
    -Djavascript=disabled \
    -Dsdl2-audio=disabled \
    -Dsdl2-video=disabled \
    -Dsdl2-gamepad=disabled \
    -Dsndio=disabled \
    -Djack=disabled \
    -Dopenal=disabled \
    -Dcaca=disabled \
    -Dsixel=disabled \
    -Dlibavdevice=disabled \
    -Drubberband=disabled \
    -Dvapoursynth=disabled \
    -Ddvbin=disabled \
    -Dcdda=disabled \
    -Dwayland=enabled \
    -Dx11=enabled \
    -Degl=enabled \
    -Degl-wayland=enabled \
    -Degl-x11=enabled \
    -Dgl=enabled \
    -Dvulkan=enabled \
    -Dvaapi=enabled \
    -Ddrm=enabled \
    -Dlibbluray=auto \
    -Ddvdnav=auto \
    -Duchardet=auto \
    -Dzimg=auto \
    -Dlcms2=auto \
    -Dpulse=auto \
    -Dpipewire=auto \
    -Dalsa=auto
  ninja -C "$mpv_build"
  ninja -C "$mpv_build" install

  # 4. Collect FFmpeg shared libs + libmpv.so* + non-core transitive deps into src-tauri/libs/mpv
  local ff_lib
  for ff_lib in avformat avcodec avutil swscale swresample avfilter postproc; do
    if compgen -G "$ffmpeg_root/lib/lib${ff_lib}.so*" >/dev/null; then
      cp -a "$ffmpeg_root/lib/lib${ff_lib}".so* "$collect_dir"/
    fi
  done
  cp -a "$stage_prefix/lib"/libmpv.so* "$collect_dir"/

  finalize_runtime_dir "$collect_dir" "$output_dir"
  write_stack_stamp
  sync_tauri_linux_manifest
  echo "✅ Bundled Linux media stack ready ($NIRA_MPV_VERSION + FFmpeg ${FFMPEG_BRANCH_PREFIX}): $output_dir"
}

main() {
  if [[ "${NIRA_USE_SYSTEM_MPV:-0}" == "1" ]]; then
    verify_system_libmpv
    return
  fi

  if [[ -n "${MPV_LOCAL_BUNDLE_DIR:-}" ]]; then
    install_mpv_from_local_bundle "$MPV_OUTPUT_DIR"
    return
  fi

  if [[ -n "${MPV_RELEASE_ASSET_URL:-}" || -n "${MPV_RELEASE_REPO:-}" || -n "${MPV_RELEASE_TAG:-}" ]]; then
    install_mpv_from_release_asset "$MPV_OUTPUT_DIR"
    return
  fi

  if stack_is_up_to_date; then
    echo "[INFO] Linux media stack is already up to date ($NIRA_MPV_VERSION, FFmpeg ${FFMPEG_BRANCH_PREFIX})."
    echo "[INFO] Skipping download and build. Use --force to rebuild."
    sync_tauri_linux_manifest
    return
  fi

  build_bundled_media_stack "$MPV_OUTPUT_DIR"
}

main
