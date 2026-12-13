#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

LIBS_DIR="$PROJECT_ROOT/src-tauri/libs"
VULKAN_ICD_MANIFEST_NAME="MoltenVK_icd.json"
DEFAULT_MPV_RELEASE_REPO="${DEFAULT_MPV_RELEASE_REPO:-${GITHUB_REPOSITORY:-Amirmkf/nira}}"
LOCAL_BUNDLE_ARG="${1:-}"

if [[ $# -gt 1 ]]; then
  echo "[ERROR] Too many arguments."
  echo "Usage: $0 [local-mpv-bundle-dir]"
  exit 1
fi

if [[ -n "$LOCAL_BUNDLE_ARG" ]]; then
  MPV_LOCAL_BUNDLE_DIR="$LOCAL_BUNDLE_ARG"
fi

echo "📂 Project Root Directory: $PROJECT_ROOT"
mkdir -p "$LIBS_DIR"

is_system_dep() {
  local dep="$1"
  [[ "$dep" == /System/* || "$dep" == /usr/lib/* ]]
}

deps_of() {
  local file="$1"
  otool -L "$file" | tail -n +2 | awk '{print $1}'
}

run_install_name_tool() {
  if ! install_name_tool "$@" >/dev/null 2>&1; then
    install_name_tool "$@"
    return 1
  fi
}

add_rpath_if_missing() {
  local file="$1"
  local rpath_value="$2"
  local existing
  existing="$(otool -l "$file" | awk '/cmd LC_RPATH/{getline; getline; print $2}')"
  if ! grep -Fqx "$rpath_value" <<<"$existing"; then
    chmod u+w "$file"
    run_install_name_tool -add_rpath "$rpath_value" "$file"
  fi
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

resolve_target_arch_info() {
  local raw_target_arch="${MPV_TARGET_ARCH:-}"
  local arch

  if [[ -n "$raw_target_arch" ]]; then
    arch="$(printf '%s' "$raw_target_arch" | tr '[:upper:]' '[:lower:]')"
  else
    arch="$(uname -m)"
  fi

  case "$arch" in
    arm64|aarch64)
      echo "arm64"
      ;;
    x86_64|amd64|x64|intel)
      echo "x86_64"
      ;;
    *)
      echo "$arch"
      ;;
  esac
}

select_asset_url() {
  local release_json="$1"
  local explicit_url="${2:-}"
  local asset_urls
  local candidate
  local arch
  local arch_pattern
  local opposite_pattern=""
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
  arch="$(resolve_target_arch_info)"

  case "$arch" in
    arm64)
      arch_pattern='(arm64|aarch64)'
      opposite_pattern='(x86_64|amd64|x64|intel)'
      ;;
    x86_64)
      arch_pattern='(x86_64|amd64|x64|intel)'
      opposite_pattern='(arm64|aarch64)'
      ;;
    *)
      arch_pattern="(${arch})"
      ;;
  esac

  if [[ -n "$raw_target_arch" ]]; then
    echo "🧭 Selecting macOS asset for architecture: $arch (from MPV_TARGET_ARCH=$raw_target_arch)" >&2
  else
    echo "🧭 Selecting macOS asset for architecture: $arch (from uname -m)" >&2
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(mpv|ffmpeg|runtime|libs|bundle)' \
    | grep -Ei '(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$' \
    | grep -Ei "$arch_pattern" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei "${arch_pattern}.*(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Ei '(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$' \
    | grep -Ei 'universal' \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  candidate="$(printf '%s\n' "$asset_urls" \
    | grep -Eiv '(linux|win32|win64|windows|android|ios)' \
    | grep -Ei "${arch_pattern}.*(tar\.gz|tgz|zip|dylib)$" \
    | head -n 1 || true)"
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi

  if [[ -n "$opposite_pattern" ]]; then
    candidate="$(printf '%s\n' "$asset_urls" \
      | grep -Ei '(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$' \
      | grep -Eiv "$opposite_pattern" \
      | head -n 1 || true)"
  else
    candidate="$(printf '%s\n' "$asset_urls" \
      | grep -Ei '(darwin|macos|osx).*(tar\.gz|tgz|zip|dylib)$' \
      | head -n 1 || true)"
  fi
  if [[ -n "$candidate" ]]; then
    echo "$candidate"
    return
  fi
}

select_latest_release_tag_and_asset() {
  local releases_json="$1"
  local target_arch
  target_arch="$(resolve_target_arch_info)"

  if command -v node >/dev/null 2>&1; then
    printf '%s' "$releases_json" | node -e '
      const fs = require("node:fs");
      const targetArch = process.argv[1];
      const raw = fs.readFileSync(0, "utf8");
      if (!raw.trim()) process.exit(0);
      const parsed = JSON.parse(raw);
      const releases = (Array.isArray(parsed) ? parsed : [parsed]).filter((r) => r && !r.draft);
      const archRe = targetArch === "arm64"
        ? /(arm64|aarch64)/i
        : targetArch === "x86_64"
          ? /(x86_64|amd64|x64|intel)/i
          : new RegExp(targetArch, "i");
      const oppRe = targetArch === "arm64"
        ? /(x86_64|amd64|x64|intel)/i
        : targetArch === "x86_64"
          ? /(arm64|aarch64)/i
          : null;
      const darwinArchive = /(darwin|macos|osx).*\.(tar\.gz|tgz|zip|dylib)$/i;
      const bundleHint = /(mpv|ffmpeg|runtime|libs|bundle)/i;
      const archiveExt = /\.(tar\.gz|tgz|zip|dylib)$/i;
      const otherOs = /(linux|win32|win64|windows|android|ios)/i;

      function pickUrl(urls) {
        return (
          urls.find((u) => bundleHint.test(u) && darwinArchive.test(u) && archRe.test(u)) ||
          urls.find((u) => darwinArchive.test(u) && archRe.test(u)) ||
          urls.find((u) => archRe.test(u) && darwinArchive.test(u)) ||
          urls.find((u) => darwinArchive.test(u) && /universal/i.test(u)) ||
          urls.find((u) => !otherOs.test(u) && archRe.test(u) && archiveExt.test(u)) ||
          urls.find((u) => darwinArchive.test(u) && (!oppRe || !oppRe.test(u))) ||
          ""
        );
      }

      for (const rel of releases) {
        const urls = Array.isArray(rel.assets)
          ? rel.assets.map((a) => a && a.browser_download_url).filter(Boolean)
          : [];
        const match = pickUrl(urls);
        if (match) {
          process.stdout.write(`${rel.tag_name || ""}\t${match}`);
          process.exit(0);
        }
      }
    ' "$target_arch"
    return
  fi

  local fallback_url
  fallback_url="$(select_asset_url "$releases_json" "")"
  if [[ -n "$fallback_url" ]]; then
    printf '\t%s' "$fallback_url"
  fi
}

version_greater_than() {
  local lhs="$1"
  local rhs="$2"

  awk -v lhs="$lhs" -v rhs="$rhs" '
    function parse(v, arr, i, n) {
      n = split(v, arr, /\./)
      for (i = n + 1; i <= 4; i++) {
        arr[i] = 0
      }
    }

    BEGIN {
      parse(lhs, L)
      parse(rhs, R)
      for (i = 1; i <= 4; i++) {
        if ((L[i] + 0) > (R[i] + 0)) {
          exit 0
        }
        if ((L[i] + 0) < (R[i] + 0)) {
          exit 1
        }
      }
      exit 1
    }
  '
}

extract_dylib_minos() {
  local dylib="$1"
  local minos

  minos="$(otool -l "$dylib" | awk '
    /LC_BUILD_VERSION/ { in_build = 1; next }
    in_build && /minos/ { print $2; exit }
  ')"
  if [[ -n "$minos" ]]; then
    echo "$minos"
    return
  fi

  minos="$(otool -l "$dylib" | awk '
    /LC_VERSION_MIN_MACOSX/ { in_legacy = 1; next }
    in_legacy && /version/ { print $2; exit }
  ')"
  echo "$minos"
}

validate_dylib_minos() {
  local output_dir="$1"
  local strict_mode="${2:-1}"
  local requested_target="${MACOSX_DEPLOYMENT_TARGET:-}"
  local has_failure=0

  if [[ -z "$requested_target" ]]; then
    return
  fi

  echo "🔎 Validating dylib minOS against MACOSX_DEPLOYMENT_TARGET=$requested_target"

  while IFS= read -r dylib; do
    local minos
    minos="$(extract_dylib_minos "$dylib")"
    [[ -z "$minos" ]] && continue
    if version_greater_than "$minos" "$requested_target"; then
      if [[ "$strict_mode" == "1" || "${NIRA_STRICT_MACOS_MINOS:-0}" == "1" ]]; then
        echo "[ERROR] $(basename "$dylib") requires macOS $minos, but target is $requested_target."
        has_failure=1
      else
        echo "[WARN] $(basename "$dylib") requires macOS $minos (MACOSX_DEPLOYMENT_TARGET=$requested_target)."
      fi
    fi
  done < <(find "$output_dir" -maxdepth 1 -type f -name '*.dylib' | sort)

  if [[ "$has_failure" -eq 1 ]]; then
    echo "[ERROR] Runtime libs are incompatible with target macOS $requested_target."
    echo "[ERROR] Rebuild mpv libs with a lower deployment target or use a compatible release asset."
    exit 1
  fi
}

resolve_requested_lipo_arch() {
  local raw="${MPV_TARGET_ARCH:-$(uname -m)}"
  case "$(printf '%s' "$raw" | tr '[:upper:]' '[:lower:]')" in
    arm64|aarch64)
      echo "arm64"
      ;;
    x86_64|amd64|x64|intel)
      echo "x86_64"
      ;;
    *)
      echo "$raw"
      ;;
  esac
}

validate_dylib_arch() {
  local output_dir="$1"
  local expected_arch

  if ! command -v lipo >/dev/null 2>&1; then
    return
  fi

  expected_arch="$(resolve_requested_lipo_arch)"
  echo "🔎 Validating dylib Mach-O architecture slice: $expected_arch"

  while IFS= read -r dylib; do
    local archs
    archs="$(lipo -archs "$dylib" 2>/dev/null || true)"
    if [[ -z "$archs" ]]; then
      echo "[ERROR] Unable to inspect Mach-O architectures for $(basename "$dylib")." >&2
      exit 1
    fi
    if ! printf '%s\n' "$archs" | tr ' ' '\n' | grep -Fxq "$expected_arch"; then
      echo "[ERROR] $(basename "$dylib") only has architecture(s) [$archs], missing required '$expected_arch'." >&2
      exit 1
    fi
  done < <(find "$output_dir" -maxdepth 1 -type f -name '*.dylib' | sort)
}

validate_required_media_dylibs() {
  local output_dir="$1"
  local missing=()
  local lib

  if [[ ! -f "$output_dir/libmpv.2.dylib" && ! -f "$output_dir/libmpv.dylib" ]]; then
    missing+=("libmpv")
  fi

  for lib in avformat avcodec avutil swscale; do
    if ! find "$output_dir" -maxdepth 1 \( -type f -o -type l \) -name "lib${lib}*.dylib" | grep -q .; then
      missing+=("lib${lib}")
    fi
  done

  if [[ ${#missing[@]} -gt 0 ]]; then
    echo "[ERROR] Bundle under $output_dir is missing required media libraries: ${missing[*]}" >&2
    echo "[ERROR] Nira links against libmpv and FFmpeg shared libraries (avformat, avcodec, avutil, swscale)." >&2
    exit 1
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
    *.dylib)
      cp -f "$asset_file" "$extract_dir/"
      ;;
    *)
      echo "[ERROR] Unsupported asset format: $file_name"
      exit 1
      ;;
  esac
}

copy_dylibs_to_dir() {
  local extract_dir="$1"
  local output_dir="$2"
  local canonical_name="$3"
  local link_name="$4"
  local source_dir="$extract_dir"
  local source_real
  local output_real
  local staging_dir=""
  local dylib_count
  local root_lib

  mkdir -p "$output_dir"

  source_real="$(cd "$extract_dir" && pwd -P)"
  output_real="$(cd "$output_dir" && pwd -P)"

  # If source and destination are the same directory, stage first to avoid
  # deleting source dylibs before copying.
  if [[ "$source_real" == "$output_real" ]]; then
    staging_dir="$(mktemp -d "${TMPDIR:-/tmp}/nira-mpv-stage.XXXXXX")"
    while IFS= read -r dylib; do
      cp -fL "$dylib" "$staging_dir/$(basename "$dylib")"
    done < <(find -L "$extract_dir" -type f -name '*.dylib')
    source_dir="$staging_dir"
  fi

  dylib_count="$(find -L "$source_dir" -type f -name '*.dylib' | wc -l | tr -d ' ')"
  if [[ "$dylib_count" -eq 0 ]]; then
    echo "[ERROR] Release asset does not contain any .dylib files."
    rm -rf "$staging_dir" 2>/dev/null || true
    exit 1
  fi

  find "$output_dir" -maxdepth 1 \( -type f -o -type l \) -name '*.dylib' -delete

  while IFS= read -r dylib; do
    local dylib_name
    dylib_name="$(basename "$dylib")"
    if [[ "$dylib_name" == "$link_name" ]] && find -L "$source_dir" -type f -name "$canonical_name" | grep -q .; then
      continue
    fi
    cp -fL "$dylib" "$output_dir/$dylib_name"
  done < <(find -L "$source_dir" -type f -name '*.dylib')

  root_lib="$output_dir/$canonical_name"
  if [[ ! -f "$root_lib" ]]; then
    root_lib="$(find "$output_dir" -maxdepth 1 -type f -name 'libmpv*.dylib' | sort | head -n 1 || true)"
    if [[ -z "$root_lib" ]]; then
      echo "[ERROR] Cannot find expected $canonical_name or libmpv*.dylib in source asset."
      rm -rf "$staging_dir" 2>/dev/null || true
      exit 1
    fi
    cp -f "$root_lib" "$output_dir/$canonical_name"
  fi

  if [[ ! -e "$output_dir/$link_name" ]]; then
    ln -sf "$canonical_name" "$output_dir/$link_name"
  fi

  rm -rf "$staging_dir" 2>/dev/null || true
}

resolve_runtime_dir_from_dylibs() {
  local source_dir="$1"
  local runtime_dylib=""

  runtime_dylib="$(find -H "$source_dir" -type f -name '*.dylib' | head -n 1 || true)"
  if [[ -z "$runtime_dylib" ]]; then
    echo "$source_dir"
    return
  fi

  dirname "$runtime_dylib"
}

copy_vulkan_icd_manifest_to_dir() {
  local source_dir="$1"
  local output_dir="$2"
  local source_manifest=""

  if [[ ! -f "$output_dir/libvulkan.1.dylib" && ! -f "$output_dir/libvulkan.dylib" && ! -f "$output_dir/libMoltenVK.dylib" ]]; then
    rm -f "$output_dir/$VULKAN_ICD_MANIFEST_NAME"
    return
  fi

  source_manifest="$(find -L "$source_dir" -type f -name "$VULKAN_ICD_MANIFEST_NAME" | head -n 1 || true)"
  if [[ -z "$source_manifest" ]]; then
    echo "[ERROR] Cannot find $VULKAN_ICD_MANIFEST_NAME in: $source_dir"
    exit 1
  fi

  cp -fL "$source_manifest" "$output_dir/$VULKAN_ICD_MANIFEST_NAME"
  echo "🧩 Installed Vulkan ICD manifest: $output_dir/$VULKAN_ICD_MANIFEST_NAME"
}

rewrite_vulkan_icd_library_path() {
  local manifest_path="$1"
  local library_path="$2"
  local tmp_manifest
  local api_version

  if [[ ! -f "$manifest_path" ]]; then
    echo "[ERROR] Vulkan ICD manifest not found: $manifest_path"
    exit 1
  fi

  api_version="$(awk -F\" '/"api_version"/ { print $4; exit }' "$manifest_path")"
  if [[ -z "$api_version" ]]; then
    api_version="1.0.0"
  fi

  tmp_manifest="$(mktemp "${TMPDIR:-/tmp}/nira-moltenvk-icd.XXXXXX")"
  cat > "$tmp_manifest" <<EOF
{
    "file_format_version": "1.0.0",
    "ICD": {
        "library_path": "$library_path",
        "api_version": "$api_version",
        "is_portability_driver": true
    }
}
EOF

  cp -f "$tmp_manifest" "$manifest_path"
  rm -f "$tmp_manifest"
}

validate_vulkan_runtime_files() {
  local output_dir="$1"

  if [[ ! -f "$output_dir/libvulkan.1.dylib" ]]; then
    return
  fi

  if [[ ! -f "$output_dir/libMoltenVK.dylib" ]]; then
    echo "[ERROR] Missing libMoltenVK.dylib in runtime libs: $output_dir"
    exit 1
  fi

  if [[ ! -f "$output_dir/$VULKAN_ICD_MANIFEST_NAME" ]]; then
    echo "[ERROR] Missing $VULKAN_ICD_MANIFEST_NAME in runtime libs: $output_dir"
    exit 1
  fi
}

sync_dev_frameworks() {
  local source_dir="$1"
  local dev_frameworks_dir="$PROJECT_ROOT/src-tauri/target/Frameworks"
  local dev_icd_dir="$dev_frameworks_dir/vulkan/icd.d"
  local source_manifest="$source_dir/$VULKAN_ICD_MANIFEST_NAME"

  mkdir -p "$dev_frameworks_dir"
  find "$dev_frameworks_dir" -maxdepth 1 -type f -name '*.dylib' -delete

  while IFS= read -r dylib; do
    cp -f "$dylib" "$dev_frameworks_dir/$(basename "$dylib")"
  done < <(find "$source_dir" -maxdepth 1 -type f -name '*.dylib')

  if [[ -e "$source_dir/libmpv.dylib" ]]; then
    rm -f "$dev_frameworks_dir/libmpv.dylib"
    ln -sf "libmpv.2.dylib" "$dev_frameworks_dir/libmpv.dylib"
  fi

  if [[ -f "$source_manifest" ]]; then
    mkdir -p "$dev_icd_dir"
    cp -f "$source_manifest" "$dev_icd_dir/$VULKAN_ICD_MANIFEST_NAME"
    rewrite_vulkan_icd_library_path \
      "$dev_icd_dir/$VULKAN_ICD_MANIFEST_NAME" \
      "../../../libMoltenVK.dylib"
    echo "🔄 Synced Vulkan ICD manifest to dev frameworks: $dev_icd_dir/$VULKAN_ICD_MANIFEST_NAME"
  else
    rm -f "$dev_icd_dir/$VULKAN_ICD_MANIFEST_NAME" 2>/dev/null || true
  fi

  echo "🔄 Synced dylibs to dev frameworks: $dev_frameworks_dir"
}

ad_hoc_sign_dylibs_if_macos() {
  local target_dir="$1"

  if [[ "$(uname -s)" != "Darwin" ]]; then
    return
  fi

  if ! command -v codesign >/dev/null 2>&1; then
    return
  fi

  echo "🔏 Ad-hoc signing dylibs: $target_dir"
  while IFS= read -r dylib; do
    if ! codesign --force --sign - --timestamp=none "$dylib" >/dev/null 2>&1; then
      echo "[ERROR] Failed to ad-hoc sign: $dylib"
      codesign --force --sign - --timestamp=none "$dylib"
      exit 1
    fi
  done < <(find "$target_dir" -maxdepth 1 -type f -name '*.dylib' | sort)
}

sync_tauri_macos_frameworks() {
  local sync_script="$PROJECT_ROOT/scripts/sync_runtime_libs.mjs"
  if [[ ! -f "$sync_script" ]]; then
    echo "[ERROR] Missing script: $sync_script"
    exit 1
  fi

  if ! command -v node >/dev/null 2>&1; then
    echo "[ERROR] node command not found. Cannot sync tauri macOS frameworks."
    exit 1
  fi

  node "$sync_script" --platform darwin
}

normalize_and_validate_dylibs() {
  local output_dir="$1"
  local unresolved_file
  local has_unresolved=0

  unresolved_file="$(mktemp "${TMPDIR:-/tmp}/nira-mpv-unresolved.XXXXXX")"
  trap "rm -f '$unresolved_file'" RETURN

  while IFS= read -r current; do
    [[ -z "$current" ]] && continue
    chmod u+w "$current"
    add_rpath_if_missing "$current" "@loader_path"
    run_install_name_tool -id "@rpath/$(basename "$current")" "$current"

    while IFS= read -r dep; do
      [[ -z "$dep" ]] && continue
      if is_system_dep "$dep"; then
        continue
      fi

      dep_base="$(basename "$dep")"
      dep_target="$output_dir/$dep_base"
      new_ref="@rpath/$dep_base"

      if [[ -f "$dep_target" ]]; then
        if [[ "$dep" != "$new_ref" ]]; then
          run_install_name_tool -change "$dep" "$new_ref" "$current"
        fi
      else
        has_unresolved=1
        printf '%s: %s\n' "$(basename "$current")" "$dep" >> "$unresolved_file"
      fi
    done < <(deps_of "$current")
  done < <(find "$output_dir" -maxdepth 1 -type f -name '*.dylib' | sort)

  if [[ "$has_unresolved" -eq 1 ]]; then
    echo "[ERROR] Found unresolved dylib dependencies in $output_dir:"
    sort -u "$unresolved_file" | sed 's/^/  - /'
    echo "[ERROR] Ensure MPV_LOCAL_BUNDLE_DIR includes all non-system dylibs."
    exit 1
  fi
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
  copy_dylibs_to_dir "$local_bundle_dir" "$output_dir" "libmpv.2.dylib" "libmpv.dylib"
  validate_required_media_dylibs "$output_dir"
  validate_dylib_arch "$output_dir"
  copy_vulkan_icd_manifest_to_dir "$local_bundle_dir" "$output_dir"
  validate_vulkan_runtime_files "$output_dir"
  validate_dylib_minos "$output_dir"
  echo "🔧 Normalizing dylib install names for dev runtime..."
  normalize_and_validate_dylibs "$output_dir"
  sync_tauri_macos_frameworks
  sync_dev_frameworks "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$PROJECT_ROOT/src-tauri/target/Frameworks"
  echo "✅ mpv local bundle installed: $output_dir"
}

resolve_homebrew_dep() {
  local loader="$1"
  local dep="$2"
  local brew_lib_dir="$3"
  local dep_base
  local candidate
  local rel

  dep_base="$(basename "$dep")"
  if [[ "$dep" != @* && -f "$dep" ]]; then
    echo "$dep"
    return 0
  fi

  if [[ "$dep" == @loader_path/* ]]; then
    rel="${dep#@loader_path/}"
    candidate="$(dirname "$loader")/$rel"
    if [[ -f "$candidate" ]]; then
      echo "$candidate"
      return 0
    fi
  fi

  for search_dir in "$(dirname "$loader")" "$brew_lib_dir" /opt/homebrew/lib /usr/local/lib; do
    [[ -d "$search_dir" ]] || continue
    candidate="$search_dir/$dep_base"
    if [[ -f "$candidate" ]]; then
      echo "$candidate"
      return 0
    fi
  done

  return 1
}

install_mpv_from_homebrew() {
  local output_dir="$1"
  local requested_arch="${MPV_TARGET_ARCH:-}"
  local host_arch
  host_arch="$(uname -m)"

  if [[ -n "$requested_arch" ]]; then
    local norm_req
    case "$(printf '%s' "$requested_arch" | tr '[:upper:]' '[:lower:]')" in
      arm64|aarch64) norm_req="arm64" ;;
      x86_64|amd64|x64|intel) norm_req="x86_64" ;;
      *) norm_req="$requested_arch" ;;
    esac
    if [[ "$norm_req" != "$host_arch" ]]; then
      echo "[ERROR] Requested MPV_TARGET_ARCH=$requested_arch does not match host architecture ($host_arch)."
      echo "[ERROR] Provide a prebuilt bundle via MPV_LOCAL_BUNDLE_DIR or MPV_RELEASE_ASSET_URL, or build natively on $norm_req."
      exit 1
    fi
  fi

  if ! command -v brew >/dev/null 2>&1; then
    echo "[ERROR] Homebrew is not installed and no MPV_LOCAL_BUNDLE_DIR / MPV_RELEASE_ASSET_URL was provided."
    echo "[ERROR] Install Homebrew and run: brew install mpv ffmpeg pkg-config"
    exit 1
  fi

  local mpv_prefix
  mpv_prefix="$(brew --prefix mpv 2>/dev/null || true)"
  if [[ -z "$mpv_prefix" || ! -d "$mpv_prefix/lib" ]]; then
    echo "[ERROR] Homebrew formula 'mpv' is not installed."
    echo "[ERROR] Run: brew install mpv ffmpeg pkg-config"
    exit 1
  fi

  local brew_lib_dir
  brew_lib_dir="$(brew --prefix)/lib"

  local root_mpv=""
  for candidate in "$mpv_prefix/lib/libmpv.2.dylib" "$mpv_prefix/lib/libmpv.dylib"; do
    if [[ -f "$candidate" ]]; then
      root_mpv="$candidate"
      break
    fi
  done
  if [[ -z "$root_mpv" ]]; then
    echo "[ERROR] Could not locate libmpv dylib under: $mpv_prefix/lib"
    exit 1
  fi

  local tmp_stage
  tmp_stage="$(mktemp -d "${TMPDIR:-/tmp}/nira-brew-mpv.XXXXXX")"
  trap "rm -rf '$tmp_stage'" RETURN

  local -a queue=()
  local -a seen=()
  queue+=("$(basename "$root_mpv")|$root_mpv")

  local ffmpeg_prefix
  ffmpeg_prefix="$(brew --prefix ffmpeg 2>/dev/null || true)"
  if [[ -n "$ffmpeg_prefix" && -d "$ffmpeg_prefix/lib" ]]; then
    local ff_lib
    for ff_name in libavformat libavcodec libavutil libswscale; do
      ff_lib="$(find -H "$ffmpeg_prefix/lib" -maxdepth 1 \( -type f -o -type l \) -name "${ff_name}.*.dylib" | sort | head -n 1 || true)"
      if [[ -n "$ff_lib" ]]; then
        queue+=("$(basename "$ff_lib")|$ff_lib")
      fi
    done
  fi

  local brew_prefix
  brew_prefix="$(brew --prefix 2>/dev/null || true)"
  local moltenvk_prefix
  moltenvk_prefix="$(brew --prefix molten-vk 2>/dev/null || true)"
  local moltenvk_dylib=""
  for candidate in \
    "${moltenvk_prefix:+$moltenvk_prefix/lib/libMoltenVK.dylib}" \
    "$brew_lib_dir/libMoltenVK.dylib" \
    "/opt/homebrew/lib/libMoltenVK.dylib" \
    "/usr/local/lib/libMoltenVK.dylib"; do
    if [[ -n "$candidate" && -f "$candidate" ]]; then
      moltenvk_dylib="$candidate"
      break
    fi
  done

  while [[ ${#queue[@]} -gt 0 ]]; do
    local item="${queue[0]}"
    queue=("${queue[@]:1}")
    local dest_name="${item%%|*}"
    local src_path="${item#*|}"
    local already=0
    local s
    for s in "${seen[@]+"${seen[@]}"}"; do
      if [[ "$s" == "$dest_name" ]]; then
        already=1
        break
      fi
    done
    [[ "$already" -eq 1 ]] && continue
    seen+=("$dest_name")

    local staged_file="$tmp_stage/$dest_name"
    cp -fL "$src_path" "$staged_file"

    if [[ "$dest_name" == libvulkan*.dylib && -n "$moltenvk_dylib" ]]; then
      queue+=("libMoltenVK.dylib|$moltenvk_dylib")
    fi

    while IFS= read -r dep; do
      [[ -z "$dep" ]] && continue
      if is_system_dep "$dep"; then
        continue
      fi
      local dep_base
      dep_base="$(basename "$dep")"
      [[ "$dep_base" == "$dest_name" ]] && continue
      if resolved_dep="$(resolve_homebrew_dep "$src_path" "$dep" "$brew_lib_dir")"; then
        queue+=("$dep_base|$resolved_dep")
      fi
    done < <(deps_of "$src_path")
  done

  local brew_icd=""
  for candidate in \
    "${moltenvk_prefix:+$moltenvk_prefix/share/vulkan/icd.d/$VULKAN_ICD_MANIFEST_NAME}" \
    "${moltenvk_prefix:+$moltenvk_prefix/etc/vulkan/icd.d/$VULKAN_ICD_MANIFEST_NAME}" \
    "${brew_prefix:+$brew_prefix/share/vulkan/icd.d/$VULKAN_ICD_MANIFEST_NAME}" \
    "${brew_prefix:+$brew_prefix/etc/vulkan/icd.d/$VULKAN_ICD_MANIFEST_NAME}"; do
    if [[ -n "$candidate" && -f "$candidate" ]]; then
      brew_icd="$candidate"
      break
    fi
  done
  if [[ -z "$brew_icd" && -n "$moltenvk_prefix" && -e "$moltenvk_prefix" ]]; then
    brew_icd="$(find -L "$moltenvk_prefix" -type f -name "$VULKAN_ICD_MANIFEST_NAME" 2>/dev/null | head -n 1 || true)"
  fi
  if [[ -n "$brew_icd" ]]; then
    cp -fL "$brew_icd" "$tmp_stage/$VULKAN_ICD_MANIFEST_NAME"
  fi

  echo "📦 Collecting upstream Homebrew mpv runtime dylibs from: $mpv_prefix"
  copy_dylibs_to_dir "$tmp_stage" "$output_dir" "libmpv.2.dylib" "libmpv.dylib"
  validate_required_media_dylibs "$output_dir"
  validate_dylib_arch "$output_dir"
  copy_vulkan_icd_manifest_to_dir "$tmp_stage" "$output_dir"
  validate_vulkan_runtime_files "$output_dir"
  validate_dylib_minos "$output_dir" "0"
  echo "🔧 Normalizing dylib install names for dev runtime..."
  normalize_and_validate_dylibs "$output_dir"
  sync_tauri_macos_frameworks
  sync_dev_frameworks "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$PROJECT_ROOT/src-tauri/target/Frameworks"
  echo "✅ Homebrew upstream mpv runtime ready: $output_dir"
}

download_mpv() {
  local output_dir="$LIBS_DIR/mpv"
  local release_repo="${MPV_RELEASE_REPO:-}"
  local release_tag="${MPV_RELEASE_TAG:-}"
  local explicit_url="${MPV_RELEASE_ASSET_URL:-}"
  local requested_arch
  local host_arch
  local is_cross_arch=0
  local release_api_url
  local release_json
  local resolved_pair=""
  local resolved_tag=""
  local asset_url=""
  local tmp_dir
  local asset_name
  local asset_file
  local extract_dir

  if [[ -n "${MPV_LOCAL_BUNDLE_DIR:-}" ]]; then
    install_mpv_from_local_bundle "$output_dir"
    return
  fi

  requested_arch="$(resolve_target_arch_info)"
  host_arch="$(uname -m)"
  if [[ -n "${MPV_TARGET_ARCH:-}" && "$requested_arch" != "$host_arch" ]]; then
    is_cross_arch=1
  fi

  if [[ -z "$explicit_url" && -z "$release_repo" && -z "$release_tag" && "$is_cross_arch" -eq 0 ]]; then
    install_mpv_from_homebrew "$output_dir"
    return
  fi

  release_repo="${release_repo:-$DEFAULT_MPV_RELEASE_REPO}"
  release_tag="${release_tag:-latest}"

  if [[ -n "$explicit_url" ]]; then
    asset_url="$explicit_url"
  else
    if [[ "$release_tag" == "latest" ]]; then
      echo "📥 Resolving latest mpv release asset from ${release_repo}..."
      release_api_url="https://api.github.com/repos/${release_repo}/releases/latest"
      if release_json="$(fetch_release_json "$release_api_url" 2>/dev/null)"; then
        resolved_pair="$(select_latest_release_tag_and_asset "$release_json")"
      fi

      if [[ -z "${resolved_pair#*$'\t'}" ]]; then
        release_api_url="https://api.github.com/repos/${release_repo}/releases/tags/latest"
        if release_json="$(fetch_release_json "$release_api_url" 2>/dev/null)"; then
          resolved_pair="$(select_latest_release_tag_and_asset "$release_json")"
        fi
      fi

      if [[ -z "${resolved_pair#*$'\t'}" ]]; then
        release_api_url="https://api.github.com/repos/${release_repo}/releases?per_page=15"
        release_json="$(fetch_release_json "$release_api_url")"
        resolved_pair="$(select_latest_release_tag_and_asset "$release_json")"
      fi

      resolved_tag="${resolved_pair%%$'\t'*}"
      asset_url="${resolved_pair#*$'\t'}"
      if [[ -n "$resolved_tag" ]]; then
        release_tag="$resolved_tag"
        echo "🏷️  Resolved release tag: $release_tag"
      fi
    else
      echo "📥 Resolving mpv release asset from ${release_repo}@${release_tag}..."
      release_api_url="https://api.github.com/repos/${release_repo}/releases/tags/${release_tag}"
      release_json="$(fetch_release_json "$release_api_url")"
      resolved_pair="$(select_latest_release_tag_and_asset "$release_json")"
      asset_url="${resolved_pair#*$'\t'}"
      if [[ -z "$asset_url" ]]; then
        asset_url="$(select_asset_url "$release_json" "")"
      fi
    fi
  fi

  if [[ -z "$asset_url" ]]; then
    echo "[ERROR] Cannot find a downloadable macOS ($requested_arch) asset in ${release_repo} (tag: ${release_tag})."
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

  echo "🧩 Installing dylibs to $output_dir"
  copy_dylibs_to_dir "$extract_dir" "$output_dir" "libmpv.2.dylib" "libmpv.dylib"
  validate_required_media_dylibs "$output_dir"
  validate_dylib_arch "$output_dir"
  copy_vulkan_icd_manifest_to_dir "$extract_dir" "$output_dir"
  validate_vulkan_runtime_files "$output_dir"
  validate_dylib_minos "$output_dir"
  echo "🔧 Normalizing dylib install names for dev runtime..."
  normalize_and_validate_dylibs "$output_dir"
  sync_tauri_macos_frameworks
  sync_dev_frameworks "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$output_dir"
  ad_hoc_sign_dylibs_if_macos "$PROJECT_ROOT/src-tauri/target/Frameworks"
  echo "✅ mpv completed: $output_dir"
}

download_all() {
  download_mpv
}

download_all
