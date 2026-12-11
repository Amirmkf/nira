#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { basename, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);
const tauriRuntimeMacConfigPath = resolve(projectRoot, "src-tauri", "tauri.runtime.macos.json");
const tauriRuntimeLinuxConfigPath = resolve(projectRoot, "src-tauri", "tauri.runtime.linux.json");
const runtimeManifestDir = resolve(projectRoot, "src-tauri", "libs");
const mpvRuntimeLibsDir = resolve(runtimeManifestDir, "mpv");

const args = process.argv.slice(2);
const checkOnly = args.includes("--check");
const platformArgIndex = args.findIndex((arg) => arg === "--platform");
const platformArg = platformArgIndex >= 0 ? args[platformArgIndex + 1] : undefined;
const targetArgIndex = args.findIndex((arg) => arg === "--target");
const targetArg = targetArgIndex >= 0 ? args[targetArgIndex + 1] : undefined;
const targetPlatform = platformArg ?? process.platform;

const supportedPlatforms = new Set(["darwin", "linux", "win32"]);
if (!supportedPlatforms.has(targetPlatform)) {
  console.error(`[ERROR] Unsupported platform: ${targetPlatform}`);
  process.exit(1);
}

function resolveTargetTriple(platform) {
  const fromArgs = targetArg && !targetArg.startsWith("-") ? targetArg : "";
  const fromEnv = process.env.TARGET || process.env.CARGO_BUILD_TARGET || "";
  if (fromArgs) return fromArgs;
  if (fromEnv) return fromEnv;

  const arch = (process.env.MPV_TARGET_ARCH || process.arch || "").toLowerCase();
  if (platform === "darwin") {
    if (arch === "arm64" || arch === "aarch64") return "aarch64-apple-darwin";
    return "x86_64-apple-darwin";
  }
  if (platform === "linux") {
    if (arch === "arm64" || arch === "aarch64") return "aarch64-unknown-linux-gnu";
    return "x86_64-unknown-linux-gnu";
  }
  if (platform === "win32") {
    if (arch === "arm64" || arch === "aarch64") return "aarch64-pc-windows-msvc";
    if (arch === "ia32" || arch === "x86" || arch === "i686") return "i686-pc-windows-msvc";
    return "x86_64-pc-windows-msvc";
  }
  return "";
}

const targetTriple = resolveTargetTriple(targetPlatform);

function listMpvEntries(platform) {
  if (!existsSync(mpvRuntimeLibsDir)) {
    throw new Error(`runtime libs directory not found: ${mpvRuntimeLibsDir}`);
  }

  const entries = readdirSync(mpvRuntimeLibsDir, { withFileTypes: true })
      .filter((entry) => entry.isFile() || entry.isSymbolicLink())
      .filter((entry) => {
        if (platform === "darwin") return entry.isFile() && entry.name.endsWith(".dylib");
        if (platform === "linux") {
          if (!/\.so(\..+)?$/.test(entry.name)) return false;
          return !isExcludedLinuxRuntimeLib(entry.name);
        }
        return entry.isFile() && entry.name.toLowerCase().endsWith(".dll");
      })
      .map((entry) => `libs/mpv/${entry.name}`)
      .sort((a, b) => a.localeCompare(b));

  if (entries.length === 0) {
    throw new Error(`no runtime libraries found for ${platform} under: ${mpvRuntimeLibsDir}`);
  }

  return entries;
}

function isExcludedLinuxRuntimeLib(name) {
  return [
    /^linux-vdso\.so(\..+)?$/,
    /^ld-linux.*\.so(\..+)?$/,
    /^lib(?:c|m|pthread|dl|rt|resolv|util|anl|nsl)\.so(\..+)?$/,
    /^lib(?:stdc\+\+|gcc_s|gomp)\.so(\..+)?$/,
    /^libEGL\.so(\..+)?$/,
    /^libGL\.so(\..+)?$/,
    /^libGLX\.so(\..+)?$/,
    /^libGLdispatch\.so(\..+)?$/,
    /^libOpenGL\.so(\..+)?$/,
    /^libGLES.*\.so(\..+)?$/,
    /^libgbm\.so(\..+)?$/,
    /^libdrm.*\.so(\..+)?$/,
    /^libwayland-.*\.so(\..+)?$/,
    /^libvulkan\.so(\..+)?$/,
    /^lib(?:X11|Xext|Xrender|Xrandr|Xinerama|Xfixes|Xi|Xdamage|Xcomposite|Xcursor|xcb|xkbcommon|Xau|Xdmcp).*\.so(\..+)?$/,
    /^libpulse.*\.so(\..+)?$/,
    /^libpipewire.*\.so(\..+)?$/,
    /^libasound\.so(\..+)?$/,
    /^libva(?:-.+)?\.so(\..+)?$/,
    /^libvdpau\.so(\..+)?$/,
    /^lib(?:glib-2\.0|gobject-2\.0|gio-2\.0|gmodule-2\.0|dbus-1)\.so(\..+)?$/,
    /^lib(?:fontconfig|freetype|harfbuzz|fribidi|expat|z)\.so(\..+)?$/,
  ].some((pattern) => pattern.test(name));
}

function listRuntimeEntries(platform) {
  return listMpvEntries(platform).sort((a, b) => a.localeCompare(b));
}

function sameStringArray(a, b) {
  if (a.length !== b.length) return false;
  return a.every((value, index) => value === b[index]);
}

function readElfDynamicOutput(filePath) {
  const result = spawnSync("readelf", ["-d", filePath], { encoding: "utf8" });
  if (result.status !== 0) return "";
  return result.stdout || "";
}

function readElfSoname(filePath) {
  const match = readElfDynamicOutput(filePath).match(
      /\(SONAME\)\s+Library soname:\s+\[([^\]]+)\]/
  );
  return match ? match[1].trim() : "";
}

function readElfNeeded(filePath) {
  const output = readElfDynamicOutput(filePath);
  if (!output) return [];
  const needed = [];
  for (const line of output.split(/\r?\n/)) {
    const match = line.match(/\(NEEDED\)\s+Shared library:\s+\[([^\]]+)\]/);
    if (match && match[1]) {
      needed.push(match[1].trim());
    }
  }
  return needed;
}

function verifyLinuxRuntimeClosure(entries) {
  const probe = spawnSync("readelf", ["--version"], { stdio: "ignore" });
  if (probe.status !== 0) return;

  const stagedNames = new Set(entries.map((entry) => basename(entry)));
  const checkedRealPaths = new Set();

  for (const relativeEntry of entries) {
    const fullPath = resolve(projectRoot, "src-tauri", relativeEntry);
    let realPath;
    try {
      realPath = realpathSync(fullPath);
    } catch {
      continue;
    }
    if (checkedRealPaths.has(realPath)) continue;
    checkedRealPaths.add(realPath);

    for (const needed of readElfNeeded(realPath)) {
      if (isExcludedLinuxRuntimeLib(needed) || stagedNames.has(needed)) {
        continue;
      }
      throw new Error(
          `Linux runtime library '${basename(realPath)}' requires '${needed}', which is not bundled in ${mpvRuntimeLibsDir}. Run: pnpm setup:libs`
      );
    }
  }
}

function warnOnLinuxFfmpegAbiMismatch(entries) {
  const expectedMajor = process.env.NIRA_FFMPEG_AVFORMAT_MAJOR || "62";
  const avformatEntry = entries.find((entry) => {
    const name = basename(entry);
    return /^libavformat\.so\.\d+$/.test(name) || /^libavformat\.so\.\d+\./.test(name);
  });
  if (!avformatEntry) return;

  const fullPath = resolve(projectRoot, "src-tauri", avformatEntry);
  const match = readElfSoname(fullPath).match(/^libavformat\.so\.(\d+)$/);
  if (!match) return;
  if (match[1] === expectedMajor) return;

  console.warn(
      `[WARN] Bundled FFmpeg is libavformat.so.${match[1]}, but src-tauri/src/ffmpeg/ffi.rs targets major ${expectedMajor}.`
  );
  console.warn("[WARN] Remux and thumbnail code may read the wrong struct offsets. Rebuild with: pnpm setup:libs");
}

function buildLinuxBundleFilesMap(entries) {
  const groupsByRealPath = new Map();

  for (const relativeEntry of entries) {
    const name = basename(relativeEntry);
    const fullPath = resolve(projectRoot, "src-tauri", relativeEntry);
    let realPath;
    try {
      realPath = realpathSync(fullPath);
    } catch {
      continue;
    }

    if (!groupsByRealPath.has(realPath)) {
      groupsByRealPath.set(realPath, []);
    }
    groupsByRealPath.get(realPath).push(name);
  }

  const filesMap = {};
  const mappedEntries = [];

  for (const [realPath, names] of groupsByRealPath.entries()) {
    const soname = readElfSoname(realPath);
    let canonicalName = "";
    if (soname && names.includes(soname)) {
      canonicalName = soname;
    } else {
      const versioned = names.filter((n) => /\.so\.\d+/.test(n));
      const pool = versioned.length > 0 ? versioned : names;
      const sorted = [...pool].sort((a, b) => a.length - b.length || a.localeCompare(b));
      canonicalName = sorted[0];
    }

    if (!canonicalName) continue;
    mappedEntries.push([`/usr/lib/nira/${canonicalName}`, `libs/mpv/${canonicalName}`]);
  }

  mappedEntries.sort((a, b) => a[0].localeCompare(b[0]));
  for (const [dest, src] of mappedEntries) {
    filesMap[dest] = src;
  }
  return filesMap;
}

function syncLinuxRuntimeConfig(entries) {
  const filesMap = buildLinuxBundleFilesMap(entries);
  const nextConfig = {
    bundle: {
      linux: {
        deb: {
          files: filesMap,
        },
        rpm: {
          files: filesMap,
        },
      },
    },
  };

  const nextSerialized = `${JSON.stringify(nextConfig, null, 2)}\n`;
  const currentSerialized = existsSync(tauriRuntimeLinuxConfigPath)
      ? readFileSync(tauriRuntimeLinuxConfigPath, "utf8")
      : "";

  const changed = currentSerialized !== nextSerialized;
  if (checkOnly) {
    if (changed) {
      console.error(`[ERROR] Linux runtime Tauri config is out of sync: ${tauriRuntimeLinuxConfigPath}`);
      console.error("[ERROR] Run: pnpm sync:runtime:linux");
      process.exit(1);
    }
    console.log(
        `[INFO] Linux runtime Tauri config in sync (${Object.keys(filesMap).length} files)`
    );
    return;
  }

  if (!changed) {
    console.log(
        `[INFO] Linux runtime Tauri config already in sync (${Object.keys(filesMap).length} files)`
    );
    return;
  }

  writeFileSync(tauriRuntimeLinuxConfigPath, nextSerialized, "utf8");
  console.log(
      `[INFO] Synced Linux runtime Tauri config (${Object.keys(filesMap).length} files): ${tauriRuntimeLinuxConfigPath}`
  );
}

function syncDarwinFrameworks(entries) {
  let current = [];
  if (existsSync(tauriRuntimeMacConfigPath)) {
    const raw = readFileSync(tauriRuntimeMacConfigPath, "utf8");
    const config = JSON.parse(raw);
    current =
        config &&
        config.bundle &&
        config.bundle.macOS &&
        Array.isArray(config.bundle.macOS.frameworks)
            ? [...config.bundle.macOS.frameworks].sort((a, b) => a.localeCompare(b))
            : [];
  }

  const changed = !sameStringArray(current, entries);

  if (checkOnly) {
    if (changed) {
      console.error("[ERROR] tauri macOS runtime config is out of sync.");
      console.error("[ERROR] Run: pnpm setup:libs");
      process.exit(1);
    }
    console.log(`[INFO] macOS runtime config in sync (${entries.length})`);
    return;
  }

  if (!changed) {
    console.log(`[INFO] macOS runtime config already in sync (${entries.length})`);
    return;
  }

  const runtimeConfig = {
    bundle: {
      macOS: {
        frameworks: entries,
      },
    },
  };
  writeFileSync(tauriRuntimeMacConfigPath, `${JSON.stringify(runtimeConfig, null, 2)}\n`, "utf8");
  console.log(
      `[INFO] Synced macOS runtime config (${entries.length}): ${tauriRuntimeMacConfigPath}`
  );
}

function manifestPathFor(platform) {
  return resolve(runtimeManifestDir, `runtime-libs.${platform}.json`);
}

function syncRuntimeManifest(platform, entries) {
  const manifestPath = manifestPathFor(platform);
  const nextManifest = {
    runtimes: ["mpv"],
    platform,
    target: targetTriple,
    entries,
  };

  let currentEntries = [];
  let currentTarget = "";
  if (existsSync(manifestPath)) {
    const raw = readFileSync(manifestPath, "utf8");
    const parsed = JSON.parse(raw);
    currentEntries = Array.isArray(parsed.entries)
        ? [...parsed.entries].sort((a, b) => a.localeCompare(b))
        : [];
    currentTarget = typeof parsed.target === "string" ? parsed.target : "";
  }

  const changed = currentTarget !== targetTriple || !sameStringArray(currentEntries, entries);

  if (checkOnly) {
    if (changed) {
      console.error(`[ERROR] Runtime manifest is out of sync: ${manifestPath}`);
      console.error(
          `[ERROR] Run: node ./scripts/sync_runtime_libs.mjs --platform ${platform} --target ${targetTriple}`
      );
      process.exit(1);
    }
    console.log(`[INFO] Runtime manifest in sync (${platform}, ${entries.length})`);
    return;
  }

  if (!changed) {
    console.log(`[INFO] Runtime manifest already in sync (${platform}, ${entries.length})`);
    return;
  }

  writeFileSync(manifestPath, `${JSON.stringify(nextManifest, null, 2)}\n`, "utf8");
  console.log(`[INFO] Synced runtime manifest: ${manifestPath}`);
}

function main() {
  const entries = listRuntimeEntries(targetPlatform);
  if (targetPlatform === "darwin") {
    syncDarwinFrameworks(entries);
  } else {
    if (targetPlatform === "linux") {
      verifyLinuxRuntimeClosure(entries);
      warnOnLinuxFfmpegAbiMismatch(entries);
    }
    syncRuntimeManifest(targetPlatform, entries);
    if (targetPlatform === "linux") {
      syncLinuxRuntimeConfig(entries);
    }
  }
}

try {
  main();
} catch (error) {
  console.error(`[ERROR] ${error.message}`);
  process.exit(1);
}
