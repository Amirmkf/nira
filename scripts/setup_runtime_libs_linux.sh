#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

LIBS_DIR="$PROJECT_ROOT/src-tauri/libs"
LOCAL_BUNDLE_ARG="${1:-}"

if [[ $# -gt 1 ]]; then
  echo "[ERROR] Too many arguments."
  echo "Usage: $0 [local-mpv-bundle-dir]"
  exit 1
fi

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "[ERROR] setup_runtime_libs_linux.sh requires a Linux host."
  exit 1
fi

if [[ -n "$LOCAL_BUNDLE_ARG" ]]; then
  MPV_LOCAL_BUNDLE_DIR="$LOCAL_BUNDLE_ARG"
fi

echo "📂 Project Root Directory: $PROJECT_ROOT"
mkdir -p "$LIBS_DIR"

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
  local raw_target_arch

  if [[ -n "$explicit_url" ]]; then
    echo "$explicit_url"
    return
  fi

  asset_urls="$(printf '%s\n' "$release_json" | awk -F\" '/browser_download_url/ {print $4}')"
  if [[ -z "$asset_urls" ]]; then
    return
  fi

  raw_target_arch="${MPV_TARGET_ARCH:-}"
  if [[ -n "$raw_target_arch" ]]; then
    arch="$(printf '%s' "$raw_target_arch" | tr '[:upper:]' '[:lower:]')"
  else
    arch="$(uname -m)"
  fi

  case "$arch" in
    arm64|aarch64)
      arch='arm64'
      arch_pattern='(arm64|aarch64)'
      ;;
    x86_64|amd64|x64|intel)
      arch='x86_64'
      arch_pattern='(x86_64|amd64|x64|intel)'
      ;;
    *)
      arch_pattern="(${arch})"
      ;;
  esac

  if [[ -n "$raw_target_arch" ]]; then
    echo "🧭 Selecting Linux asset for architecture: $arch (from MPV_TARGET_ARCH=$raw_target_arch)" >&2
  else
    echo "🧭 Selecting Linux asset for architecture: $arch (from uname -m)" >&2
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(linux|gnu|musl).*(tar\.gz|tgz|zip|so(\..+)?)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(linux|gnu|musl).*(tar\.gz|tgz|zip|so(\..+)?)$' \
    | grep -Ei 'universal|all' \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(linux|gnu|musl).*(tar\.gz|tgz|zip|so(\..+)?)$' \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(tar\.gz|tgz|zip|so(\..+)?)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(tar\.gz|tgz|zip|so(\..+)?)$' \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi
}

extract_asset() {
  local asset_file="$1"
  local extract_dir="$2"
  local file_name

  file_name="$(basename "$asset_file")"

  case "$file_name" in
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

copy_shared_objects_to_dir() {
  local extract_dir="$1"
  local output_dir="$2"
  local canonical_name="$3"
  local link_name="$4"
  local source_dir="$extract_dir"
  local source_real
  local output_real
  local staging_dir=""
  local so_count
  local root_lib

  mkdir -p "$output_dir"

  source_real="$(cd "$extract_dir" && pwd -P)"
  output_real="$(cd "$output_dir" && pwd -P)"

  if [[ "$source_real" == "$output_real" ]]; then
    staging_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-mpv-stage.XXXXXX")"
    while IFS= read -r so_file; do
      local so_name
      so_name="$(basename "$so_file")"
      if is_excluded_runtime_so "$so_name"; then
        continue
      fi
      cp -f "$so_file" "$staging_dir/$(basename "$so_file")"
    done < <(find "$extract_dir" -type f -name '*.so*')
    source_dir="$staging_dir"
  fi

  so_count="$(
    find "$source_dir" -type f -name '*.so*' \
      | while IFS= read -r so_file; do
          so_name="$(basename "$so_file")"
          if is_excluded_runtime_so "$so_name"; then
            continue
          fi
          echo "$so_file"
        done \
      | wc -l \
      | tr -d ' '
  )"
  if [[ "$so_count" -eq 0 ]]; then
    echo "[ERROR] Release asset does not contain usable .so files after exclusions."
    rm -rf "$staging_dir" 2>/dev/null || true
    exit 1
  fi

  find "$output_dir" -maxdepth 1 \( -type f -o -type l \) -name '*.so*' -delete

  while IFS= read -r so_file; do
    so_name="$(basename "$so_file")"
    if is_excluded_runtime_so "$so_name"; then
      continue
    fi
    cp -f "$so_file" "$output_dir/$(basename "$so_file")"
  done < <(find "$source_dir" -type f -name '*.so*')

  root_lib="$output_dir/$canonical_name"
  if [[ ! -f "$root_lib" ]]; then
    root_lib="$(find "$output_dir" -maxdepth 1 -type f -name 'libmpv.so*' | head -n 1 || true)"
    if [[ -z "$root_lib" ]]; then
      echo "[ERROR] Cannot find expected shared library in source asset."
      rm -rf "$staging_dir" 2>/dev/null || true
      exit 1
    fi
    cp -f "$root_lib" "$output_dir/$canonical_name"
  fi

  ln -sf "$canonical_name" "$output_dir/$link_name"

  # The Rust FFI links against the conventional development names (-lavformat,
  # -lavcodec, ...), while release bundles usually contain only versioned
  # runtime files such as libavformat.so.62.12.100. Add local linker aliases
  # without changing the versioned files used at runtime.
  local ffmpeg_lib
  local ffmpeg_target
  for ffmpeg_lib in avformat avcodec avutil swscale; do
    ffmpeg_target="$(find "$output_dir" -maxdepth 1 -type f -name "lib${ffmpeg_lib}.so.*" | sort | head -n 1 || true)"
    if [[ -n "$ffmpeg_target" && ! -e "$output_dir/lib${ffmpeg_lib}.so" ]]; then
      ln -sf "$(basename "$ffmpeg_target")" "$output_dir/lib${ffmpeg_lib}.so"
    fi
  done

  rm -rf "$staging_dir" 2>/dev/null || true
}

resolve_runtime_dir_from_shared_objects() {
  local source_dir="$1"
  local runtime_so=""

  runtime_so="$(find "$source_dir" -type f -name '*.so*' | head -n 1 || true)"
  if [[ -z "$runtime_so" ]]; then
    echo "$source_dir"
    return
  fi

  dirname "$runtime_so"
}

is_excluded_runtime_so() {
  local so_name="$1"
  case "$so_name" in
    libEGL.so*|libGL.so*|libGLX.so*|libGLdispatch.so*|libGLES*.so*|libgbm.so*|libdrm.so*|libwayland*.so*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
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

install_mpv_from_local_bundle() {
  local output_dir="$1"
  local local_bundle_dir="${MPV_LOCAL_BUNDLE_DIR:-}"

  if [[ -z "$local_bundle_dir" ]]; then
    echo "[ERROR] MPV_LOCAL_BUNDLE_DIR is empty."
    exit 1
  fi
  if [[ ! -d "$local_bundle_dir" ]]; then
    echo "[ERROR] MPV_LOCAL_BUNDLE_DIR does not exist: $local_bundle_dir"
    exit 1
  fi

  echo "📦 Using local mpv bundle: $local_bundle_dir"
  copy_shared_objects_to_dir "$local_bundle_dir" "$output_dir" "libmpv.so.2" "libmpv.so"
  sync_tauri_linux_manifest
  echo "✅ mpv local bundle installed: $output_dir"
}

verify_system_libmpv() {
  if ! command -v pkg-config >/dev/null 2>&1; then
    echo "[ERROR] pkg-config not found and no MPV_LOCAL_BUNDLE_DIR or MPV_RELEASE_ASSET_URL was provided."
    echo "[ERROR] Install pkg-config along with libmpv and FFmpeg development packages."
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
    echo "[ERROR] Install upstream packages for your distro:"
    echo "        Ubuntu/Debian: sudo apt-get install -y libmpv-dev libavformat-dev libavcodec-dev libavutil-dev libswscale-dev libsmbclient-dev pkg-config"
    echo "        Arch/CachyOS : sudo pacman -S mpv ffmpeg smbclient pkgconf"
    echo "        Fedora       : sudo dnf install mpv-libs-devel ffmpeg-free-devel libsmbclient-devel pkgconf-pkg-config"
    echo "[ERROR] Or pass a local bundle directory: pnpm setup:libs /path/to/mpv-bundle"
    exit 1
  fi

  local mpv_ver
  mpv_ver="$(pkg-config --modversion mpv 2>/dev/null || echo unknown)"
  echo "✅ System upstream libmpv ($mpv_ver) and FFmpeg detected via pkg-config; no bundled download needed."
}

download_mpv() {
  local output_dir="$LIBS_DIR/mpv"
  local release_repo="${MPV_RELEASE_REPO:-}"
  local release_tag="${MPV_RELEASE_TAG:-}"
  local explicit_url="${MPV_RELEASE_ASSET_URL:-}"
  local release_api_url
  local release_json
  local asset_url
  local tmp_dir
  local asset_name
  local asset_file
  local extract_dir

  if [[ -n "${MPV_LOCAL_BUNDLE_DIR:-}" ]]; then
    install_mpv_from_local_bundle "$output_dir"
    return
  fi

  if [[ -z "$explicit_url" && ( -z "$release_repo" || -z "$release_tag" ) ]]; then
    verify_system_libmpv
    return
  fi

  if [[ -n "$explicit_url" ]]; then
    asset_url="$explicit_url"
  else
    release_api_url="https://api.github.com/repos/${release_repo}/releases/tags/${release_tag}"
    echo "📥 Resolving mpv release asset from ${release_repo}@${release_tag}..."
    release_json="$(fetch_release_json "$release_api_url")"
    asset_url="$(select_asset_url "$release_json" "")"
  fi

  if [[ -z "$asset_url" ]]; then
    echo "[ERROR] Cannot find a downloadable Linux asset in release ${release_tag}."
    echo "You can override via MPV_RELEASE_ASSET_URL=<direct-download-url> pnpm setup:libs"
    exit 1
  fi

  tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-mpv.XXXXXX")"
  trap "rm -rf '$tmp_dir'" EXIT

  asset_name="$(basename "${asset_url%%\?*}")"
  asset_file="$tmp_dir/$asset_name"
  extract_dir="$tmp_dir/extract"

  mkdir -p "$extract_dir"

  echo "⬇️ Downloading asset: $asset_name"
  curl -fL --retry 3 --retry-delay 1 -o "$asset_file" "$asset_url"

  echo "📦 Extracting asset..."
  extract_asset "$asset_file" "$extract_dir"

  echo "🧩 Installing shared objects to $output_dir"
  copy_shared_objects_to_dir "$extract_dir" "$output_dir" "libmpv.so.2" "libmpv.so"
  sync_tauri_linux_manifest
  echo "✅ mpv completed: $output_dir"
}

download_all() {
  download_mpv
}

download_all
