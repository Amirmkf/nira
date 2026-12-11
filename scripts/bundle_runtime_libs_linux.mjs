#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readSync,
  closeSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, basename, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);

const args = process.argv.slice(2);
const profileArgIndex = args.findIndex((arg) => arg === "--profile");
const strict = args.includes("--strict");
const profile = profileArgIndex >= 0 ? args[profileArgIndex + 1] : "release";

if (!["debug", "release"].includes(profile)) {
  console.error(`[ERROR] Unsupported profile: ${profile}`);
  process.exit(1);
}

const manifestPath = resolve(projectRoot, "src-tauri", "libs", "runtime-libs.linux.json");
const tauriRuntimeLinuxConfigPath = resolve(projectRoot, "src-tauri", "tauri.runtime.linux.json");
const mpvLibsDir = resolve(projectRoot, "src-tauri", "libs", "mpv");
const bundleRoot = resolve(projectRoot, "src-tauri", "target", profile, "bundle");

const BIN_RPATH = "$ORIGIN/../lib/nira:$ORIGIN/lib:$ORIGIN";
const LIB_RPATH = "$ORIGIN";

function hasBundledLinuxRuntimeLibs(dir) {
  if (!existsSync(dir)) return false;
  return ["libmpv.so", "libmpv.so.2", "libmpv.so.1"].some((name) =>
      existsSync(resolve(dir, name))
  );
}

if (process.env.NIRA_USE_SYSTEM_MPV === "1" || !hasBundledLinuxRuntimeLibs(mpvLibsDir)) {
  console.log("[INFO] Using system libmpv; skipping bundled Linux runtime libs step.");
  process.exit(0);
}

if (!existsSync(manifestPath)) {
  console.error(`[ERROR] Runtime manifest not found: ${manifestPath}`);
  console.error("[ERROR] Generate it on Linux with: pnpm sync:runtime:linux");
  process.exit(1);
}

if (!existsSync(bundleRoot)) {
  console.error(`[ERROR] Bundle output directory not found: ${bundleRoot}`);
  process.exit(1);
}

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const entries = Array.isArray(manifest.entries) ? manifest.entries : [];
if (entries.length === 0) {
  console.error(`[ERROR] Runtime manifest has no entries: ${manifestPath}`);
  process.exit(1);
}

const sources = entries.map((relativeEntry) => {
  const source = resolve(projectRoot, "src-tauri", relativeEntry);
  try {
    lstatSync(source);
  } catch {
    console.error(`[ERROR] Missing runtime lib referenced in manifest: ${relativeEntry}`);
    process.exit(1);
  }
  return source;
});

const bundledLibNames = new Set(sources.map((src) => basename(src)));
const bundledSonameStems = new Set(
    [...bundledLibNames]
        .map((name) => {
          const idx = name.indexOf(".so");
          return idx > 0 ? name.slice(0, idx) : name;
        })
        .filter(Boolean)
);

function runOrThrow(command, commandArgs, cwd) {
  const result = spawnSync(command, commandArgs, { cwd, stdio: "pipe", encoding: "utf8" });
  if (result.status === 0) {
    return result.stdout ?? "";
  }

  const output = [result.stdout ?? "", result.stderr ?? ""].join("\n").trim();
  const suffix = output ? `\n${output}` : "";
  throw new Error(`Command failed: ${command} ${commandArgs.join(" ")}${suffix}`);
}

function hasCommand(command, checkArgs = ["--version"]) {
  const result = spawnSync(command, checkArgs, { stdio: "ignore" });
  return result.status === 0;
}

function hasExecutable(command) {
  const result = spawnSync("sh", ["-c", 'command -v "$1" >/dev/null 2>&1', "_", command], {
    stdio: "ignore",
  });
  return result.status === 0;
}

function walkTree(rootDir, onDirectory, onFile) {
  const queue = [rootDir];
  while (queue.length > 0) {
    const current = queue.pop();
    if (!current || !existsSync(current)) continue;

    const children = readdirSync(current, { withFileTypes: true });
    for (const child of children) {
      const fullPath = resolve(current, child.name);
      if (child.isDirectory()) {
        if (onDirectory) onDirectory(fullPath);
        queue.push(fullPath);
        continue;
      }
      if ((child.isFile() || child.isSymbolicLink()) && onFile) {
        onFile(fullPath, child);
      }
    }
  }
}

function isElfRegularFile(filePath) {
  let stats;
  try {
    stats = lstatSync(filePath);
  } catch {
    return false;
  }
  if (!stats.isFile() || stats.isSymbolicLink()) return false;
  const fd = openSync(filePath, "r");
  try {
    const header = Buffer.alloc(4);
    const bytesRead = readSync(fd, header, 0, 4, 0);
    return (
        bytesRead === 4 &&
        header[0] === 0x7f &&
        header[1] === 0x45 &&
        header[2] === 0x4c &&
        header[3] === 0x46
    );
  } finally {
    closeSync(fd);
  }
}

function patchElfRpathInDir(dirPath, rpathValue) {
  if (!existsSync(dirPath)) return 0;
  if (!hasCommand("patchelf", ["--version"])) {
    throw new Error("patchelf is required to patch ELF RPATH in Linux packages.");
  }
  let patched = 0;
  for (const entry of readdirSync(dirPath, { withFileTypes: true })) {
    if (!entry.isFile() || entry.isSymbolicLink()) continue;
    const fullPath = resolve(dirPath, entry.name);
    if (!isElfRegularFile(fullPath)) continue;
    runOrThrow("patchelf", ["--set-rpath", rpathValue, "--force-rpath", fullPath], undefined);
    patched += 1;
  }
  return patched;
}

function isExcludedRuntimeSharedObject(name) {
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

function removeExcludedRuntimeLibsFromDir(dirPath) {
  if (!existsSync(dirPath)) {
    return 0;
  }

  let removed = 0;
  for (const entry of readdirSync(dirPath, { withFileTypes: true })) {
    if (!entry.isFile() && !entry.isSymbolicLink()) continue;
    if (!isExcludedRuntimeSharedObject(entry.name)) continue;
    rmSync(resolve(dirPath, entry.name), { force: true });
    removed += 1;
  }

  return removed;
}

function removeSharedMediaLibsFromDir(dirPath) {
  if (!existsSync(dirPath)) return 0;
  let removed = 0;
  for (const entry of readdirSync(dirPath, { withFileTypes: true })) {
    if (!entry.isFile() && !entry.isSymbolicLink()) continue;
    if (!/\.so(\..+)?$/.test(entry.name)) continue;
    if (
        bundledLibNames.has(entry.name) ||
        [...bundledSonameStems].some(
            (stem) => entry.name === `${stem}.so` || entry.name.startsWith(`${stem}.so.`)
        )
    ) {
      rmSync(resolve(dirPath, entry.name), { force: true });
      removed += 1;
    }
  }
  return removed;
}

function removeRuntimeLibsFromUsrBin(rootDir) {
  const usrBinDir = resolve(rootDir, "usr", "bin");
  if (!existsSync(usrBinDir)) {
    return 0;
  }

  let removed = 0;
  for (const entry of readdirSync(usrBinDir, { withFileTypes: true })) {
    if (!entry.isFile() && !entry.isSymbolicLink()) continue;
    if (!/\.so(\..+)?$/.test(entry.name)) continue;
    rmSync(resolve(usrBinDir, entry.name), { force: true });
    removed += 1;
  }
  return removed;
}

function copyPreservingSymlink(source, target) {
  const stats = lstatSync(source);
  rmSync(target, { force: true });
  if (stats.isSymbolicLink()) {
    symlinkSync(basename(readlinkSync(source)), target);
  } else {
    copyFileSync(source, target);
    chmodSync(target, 0o755);
  }
}

function copyRuntimeLibsToDir(targetDir, runtimeLibSources) {
  mkdirSync(targetDir, { recursive: true });
  const removedExcluded = removeExcludedRuntimeLibsFromDir(targetDir);
  let copied = 0;
  for (const source of runtimeLibSources) {
    const target = resolve(targetDir, basename(source));
    copyPreservingSymlink(source, target);
    copied += 1;
  }
  return { copied, removedExcluded };
}

function collectAppDirLibTargets() {
  const targetDirs = new Set();
  walkTree(
      bundleRoot,
      (fullPath) => {
        const rel = relative(bundleRoot, fullPath).split(sep).join("/");
        if (rel.includes(".AppDir/usr/lib") && (rel.endsWith("/usr/lib") || rel.endsWith("/usr/lib64"))) {
          targetDirs.add(fullPath);
        }
      },
      null
  );
  return targetDirs;
}

function collectFilesByExt(ext) {
  const files = [];
  walkTree(bundleRoot, null, (fullPath) => {
    if (fullPath.endsWith(ext)) {
      files.push(fullPath);
    }
  });
  return files.sort((a, b) => a.localeCompare(b));
}

function detectArchiveKind(archiveName) {
  if (archiveName.endsWith(".tar.xz")) return "xz";
  if (archiveName.endsWith(".tar.gz")) return "gz";
  if (archiveName.endsWith(".tar.bz2")) return "bz2";
  if (archiveName.endsWith(".tar.zst")) return "zst";
  if (archiveName.endsWith(".tar")) return "plain";
  throw new Error(`Unsupported tar archive format: ${archiveName}`);
}

function rebuildTarArchive(rootDir, archivePath, kind) {
  const ownershipArgs = ["--numeric-owner", "--owner=0", "--group=0"];
  const argsByKind = {
    xz: ["-cJf", archivePath, ...ownershipArgs, "-C", rootDir, "."],
    gz: ["-czf", archivePath, ...ownershipArgs, "-C", rootDir, "."],
    bz2: ["-cjf", archivePath, ...ownershipArgs, "-C", rootDir, "."],
    zst: ["-c", "--zstd", "-f", archivePath, ...ownershipArgs, "-C", rootDir, "."],
    plain: ["-cf", archivePath, ...ownershipArgs, "-C", rootDir, "."],
  };

  const tarArgs = argsByKind[kind];
  if (!tarArgs) {
    throw new Error(`Unsupported tar archive kind: ${kind}`);
  }
  runOrThrow("tar", tarArgs, undefined);
}

function isBundledDebDependency(depToken) {
  const pkgName = depToken.trim().split(/\s+/)[0].toLowerCase();
  if (!pkgName) return false;
  if (pkgName.startsWith("libmpv")) return true;
  if (
      /^lib(?:avformat|avcodec|avutil|swscale|swresample|libavfilter|avfilter|postproc|avdevice|placebo)/.test(
          pkgName
      )
  ) {
    return true;
  }
  for (const stem of bundledSonameStems) {
    const normalizedStem = stem.toLowerCase();
    if (pkgName === normalizedStem || pkgName.startsWith(normalizedStem)) {
      return true;
    }
  }
  return false;
}

function filterDebControlFile(controlPath, dataRoot) {
  if (!existsSync(controlPath)) return;
  const raw = readFileSync(controlPath, "utf8");
  const lines = raw.split(/\r?\n/);
  const updatedLines = [];

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (line.startsWith("Depends:")) {
      let combined = line.slice("Depends:".length);
      while (i + 1 < lines.length && /^[ \t]/.test(lines[i + 1])) {
        i += 1;
        combined += ` ${lines[i].trim()}`;
      }
      const kept = combined
          .split(",")
          .map((item) => item.trim())
          .filter((item) => item.length > 0 && !isBundledDebDependency(item));
      if (kept.length > 0) {
        updatedLines.push(`Depends: ${kept.join(", ")}`);
      }
      continue;
    }

    if (line.startsWith("Installed-Size:")) {
      const duOut = runOrThrow("du", ["-sk", dataRoot], undefined).trim();
      const kb = duOut.split(/\s+/)[0];
      if (/^\d+$/.test(kb)) {
        updatedLines.push(`Installed-Size: ${kb}`);
        continue;
      }
    }

    updatedLines.push(line);
  }

  writeFileSync(controlPath, `${updatedLines.join("\n").replace(/\n+$/, "")}\n`, "utf8");
}

function expectedBundledLinuxLibPaths() {
  if (!existsSync(tauriRuntimeLinuxConfigPath)) return [];
  try {
    const parsed = JSON.parse(readFileSync(tauriRuntimeLinuxConfigPath, "utf8"));
    const files = parsed?.bundle?.linux?.deb?.files;
    if (!files || typeof files !== "object") return [];
    return Object.keys(files);
  } catch {
    return [];
  }
}

function extractDebFilePaths(dpkgDebContents) {
  const paths = new Set();
  for (const line of dpkgDebContents.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const match = trimmed.match(/\s(\.\/[^\s]+|\/[^\s]+)(?:\s+->\s+.*)?$/);
    if (!match) continue;
    const rawPath = match[1].replace(/^\./, "");
    paths.add(rawPath.startsWith("/") ? rawPath : `/${rawPath}`);
  }
  return paths;
}

function isDebAlreadyBundled(debPath) {
  if (!hasCommand("dpkg-deb", ["--version"])) {
    return false;
  }
  try {
    const contents = runOrThrow("dpkg-deb", ["-c", debPath], undefined);
    const debPaths = extractDebFilePaths(contents);
    const hasPrivateLib = [...debPaths].some((filePath) =>
        /^\/usr\/lib\/nira\/libmpv\.so(\.\d+)?$/.test(filePath)
    );
    const hasLeakedSystemLib = [...debPaths].some((filePath) =>
        /^\/usr\/lib(?:64)?\/(?:libmpv|libavformat|libavcodec|libavutil|libswscale)\.so/.test(
            filePath
        )
    );
    if (!hasPrivateLib || hasLeakedSystemLib) return false;
    for (const expectedPath of expectedBundledLinuxLibPaths()) {
      const normalized = expectedPath.startsWith("/") ? expectedPath : `/${expectedPath}`;
      if (!debPaths.has(normalized)) {
        return false;
      }
    }
    const dependsOut = runOrThrow("dpkg-deb", ["-f", debPath, "Depends"], undefined);
    if (/\b(libmpv\d*|libavformat\d*|libavcodec\d*|libavutil\d*|libswscale\d*)\b/i.test(dependsOut)) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

function patchDebPackage(debPath, runtimeLibSources) {
  if (isDebAlreadyBundled(debPath)) {
    console.log(`[INFO] DEB already contains /usr/lib/nira media libs: ${basename(debPath)}`);
    return { copied: 0, removedFromUsrBin: 0, removedExcluded: 0 };
  }

  const tempRoot = mkdtempSync(resolve(tmpdir(), "nira-deb-bundle-"));
  try {
    runOrThrow("ar", ["x", debPath], tempRoot);

    const extracted = readdirSync(tempRoot, { withFileTypes: true })
        .filter((entry) => entry.isFile())
        .map((entry) => entry.name);

    const dataArchiveName = extracted.find((name) => name.startsWith("data.tar"));
    const controlArchiveName = extracted.find((name) => name.startsWith("control.tar"));
    if (!dataArchiveName || !controlArchiveName || !extracted.includes("debian-binary")) {
      throw new Error(`Invalid deb layout while patching: ${debPath}`);
    }

    const dataArchivePath = resolve(tempRoot, dataArchiveName);
    const controlArchivePath = resolve(tempRoot, controlArchiveName);
    const dataRoot = resolve(tempRoot, "data-root");
    const controlRoot = resolve(tempRoot, "control-root");
    mkdirSync(dataRoot, { recursive: true });
    mkdirSync(controlRoot, { recursive: true });

    runOrThrow("tar", ["-xf", dataArchivePath, "-C", dataRoot], undefined);
    runOrThrow("tar", ["-xf", controlArchivePath, "-C", controlRoot], undefined);

    const removedFromUsrBin = removeRuntimeLibsFromUsrBin(dataRoot);
    removeSharedMediaLibsFromDir(resolve(dataRoot, "usr", "lib"));
    removeSharedMediaLibsFromDir(resolve(dataRoot, "usr", "lib64"));

    const privateLibDir = resolve(dataRoot, "usr", "lib", "nira");
    const copyResult = copyRuntimeLibsToDir(privateLibDir, runtimeLibSources);

    patchElfRpathInDir(resolve(dataRoot, "usr", "bin"), BIN_RPATH);
    patchElfRpathInDir(privateLibDir, LIB_RPATH);

    filterDebControlFile(resolve(controlRoot, "control"), dataRoot);

    rebuildTarArchive(dataRoot, dataArchivePath, detectArchiveKind(dataArchiveName));
    rebuildTarArchive(controlRoot, controlArchivePath, detectArchiveKind(controlArchiveName));

    const rebuiltDebPath = resolve(tempRoot, "rebuilt.deb");
    runOrThrow(
        "ar",
        ["rcs", rebuiltDebPath, "debian-binary", controlArchiveName, dataArchiveName],
        tempRoot
    );
    copyFileSync(rebuiltDebPath, debPath);

    return {
      copied: copyResult.copied,
      removedFromUsrBin,
      removedExcluded: copyResult.removedExcluded,
    };
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

function isBundledRpmRequire(reqLine) {
  const trimmed = reqLine.trim();
  if (!trimmed) return true;
  if (trimmed.startsWith("rpmlib(")) return true;

  const token = trimmed.split(/\s+/)[0];
  const baseToken = token.replace(/\([^)]*\)$/, "").toLowerCase();

  if (baseToken === "mpv-libs" || baseToken === "ffmpeg-libs") {
    return true;
  }
  if (bundledLibNames.has(token.replace(/\([^)]*\)$/, ""))) {
    return true;
  }
  for (const stem of bundledSonameStems) {
    const lowerStem = stem.toLowerCase();
    if (baseToken === `${lowerStem}.so` || baseToken.startsWith(`${lowerStem}.so.`)) {
      return true;
    }
  }
  return false;
}

function escapeRpmSpecPath(absRoot, fullPath) {
  const rel = `/${relative(absRoot, fullPath).split(sep).join("/")}`;
  return `"${rel.replace(/"/g, '\\"')}"`;
}

function collectRpmFilesLines(rpmRoot) {
  const lines = [];
  if (existsSync(resolve(rpmRoot, "usr", "lib", "nira"))) {
    lines.push('%dir "/usr/lib/nira"');
  }

  const queue = [rpmRoot];
  while (queue.length > 0) {
    const current = queue.pop();
    if (!current) continue;
    const entries = readdirSync(current, { withFileTypes: true }).sort((a, b) =>
        a.name.localeCompare(b.name)
    );
    for (const entry of entries) {
      const fullPath = resolve(current, entry.name);
      if (entry.isDirectory()) {
        queue.push(fullPath);
        continue;
      }
      if (entry.isFile() || entry.isSymbolicLink()) {
        lines.push(escapeRpmSpecPath(rpmRoot, fullPath));
      }
    }
  }

  return lines.sort((a, b) => a.localeCompare(b));
}

function queryRpmTag(rpmPath, tag) {
  const out = runOrThrow("rpm", ["-qp", "--qf", `%{${tag}}`, rpmPath], undefined);
  return out === "(none)" ? "" : out;
}

function isRpmAlreadyBundled(rpmPath) {
  if (!hasCommand("rpm", ["--version"])) {
    return existsSync(tauriRuntimeLinuxConfigPath);
  }
  try {
    const filesOut = runOrThrow("rpm", ["-qpl", rpmPath], undefined);
    const fileLines = new Set(filesOut.split(/\r?\n/).map((line) => line.trim()));
    const hasPrivateMpv = [...fileLines].some((line) =>
        /^\/usr\/lib\/nira\/libmpv\.so(\.\d+)?$/.test(line)
    );
    const hasPrivateAvformat = [...fileLines].some((line) =>
        /^\/usr\/lib\/nira\/libavformat\.so\.\d+$/.test(line)
    );
    const hasLeakedSystemLib = [...fileLines].some((line) =>
        /^\/usr\/lib(?:64)?\/(?:libmpv|libavformat|libavcodec|libavutil|libswscale)\.so/.test(line)
    );
    if (!hasPrivateMpv || !hasPrivateAvformat || hasLeakedSystemLib) {
      return false;
    }
    for (const expectedPath of expectedBundledLinuxLibPaths()) {
      if (!fileLines.has(expectedPath)) {
        return false;
      }
    }
    const rawRequires = runOrThrow("rpm", ["-qpR", rpmPath], undefined);
    const hasForbiddenRequire = rawRequires
        .split(/\r?\n/)
        .some((line) =>
            /^(?:mpv-libs|ffmpeg-libs|libmpv\.so|libavformat\.so|libavcodec\.so|libavutil\.so|libswscale\.so)/i.test(
                line.trim()
            )
        );
    return !hasForbiddenRequire;
  } catch {
    return false;
  }
}

function patchRpmPackage(rpmPath, runtimeLibSources) {
  if (isRpmAlreadyBundled(rpmPath)) {
    console.log(`[INFO] RPM already contains /usr/lib/nira media libs: ${basename(rpmPath)}`);
    return { copied: 0, removedFromUsrBin: 0, removedExcluded: 0 };
  }

  if (!hasCommand("rpm", ["--version"]) || !hasCommand("rpmbuild", ["--version"])) {
    throw new Error(
        "'rpm' and 'rpmbuild' are required only when repacking an RPM built without src-tauri/tauri.runtime.linux.json. Run via `pnpm bundle:linux:release` or install `rpm` (`rpm-tools` on Arch)."
    );
  }
  // rpm2cpio has no --version flag, so probe PATH instead of running it.
  if (!hasExecutable("rpm2cpio")) {
    throw new Error("'rpm2cpio' is required to repack .rpm packages.");
  }

  const tempRoot = mkdtempSync(resolve(tmpdir(), "nira-rpm-bundle-"));
  const rpmRoot = resolve(tempRoot, "buildroot");
  const rpmOutDir = resolve(tempRoot, "rpms");
  mkdirSync(rpmRoot, { recursive: true });
  mkdirSync(rpmOutDir, { recursive: true });

  try {
    const extractResult = spawnSync(
        "bash",
        ["-c", 'set -euo pipefail; rpm2cpio "$1" | cpio -idmu --quiet --no-absolute-filenames', "_", rpmPath],
        { cwd: rpmRoot, stdio: "pipe", encoding: "utf8" }
    );
    if (extractResult.status !== 0) {
      throw new Error(
          `Failed to extract RPM payload (${rpmPath}): ${extractResult.stderr || extractResult.stdout}`
      );
    }

    const removedFromUsrBin = removeRuntimeLibsFromUsrBin(rpmRoot);
    removeSharedMediaLibsFromDir(resolve(rpmRoot, "usr", "lib"));
    removeSharedMediaLibsFromDir(resolve(rpmRoot, "usr", "lib64"));

    const privateLibDir = resolve(rpmRoot, "usr", "lib", "nira");
    const copyResult = copyRuntimeLibsToDir(privateLibDir, runtimeLibSources);

    patchElfRpathInDir(resolve(rpmRoot, "usr", "bin"), BIN_RPATH);
    patchElfRpathInDir(privateLibDir, LIB_RPATH);

    const name = queryRpmTag(rpmPath, "NAME") || "nira";
    const version = queryRpmTag(rpmPath, "VERSION") || "1.0.0";
    const release = queryRpmTag(rpmPath, "RELEASE") || "1";
    const summary = queryRpmTag(rpmPath, "SUMMARY") || "Nira media player";
    const license = queryRpmTag(rpmPath, "LICENSE") || "GPL-3.0-only";
    const url = queryRpmTag(rpmPath, "URL");
    const arch = queryRpmTag(rpmPath, "ARCH") || "x86_64";
    const description = queryRpmTag(rpmPath, "DESCRIPTION") || summary;

    const prein = queryRpmTag(rpmPath, "PREIN");
    const postin = queryRpmTag(rpmPath, "POSTIN");
    const preun = queryRpmTag(rpmPath, "PREUN");
    const postun = queryRpmTag(rpmPath, "POSTUN");

    const rawRequires = runOrThrow("rpm", ["-qpR", rpmPath], undefined);
    const keptRequires = [
      ...new Set(
          rawRequires
              .split(/\r?\n/)
              .map((line) => line.trim())
              .filter((line) => line.length > 0 && !isBundledRpmRequire(line))
      ),
    ];

    const specLines = [
      "AutoReqProv: no",
      "%global __strip /bin/true",
      "%global _build_id_links none",
      "%global _binary_payload w9.gzdio",
      "",
      `Name: ${name}`,
      `Version: ${version}`,
      `Release: ${release}`,
      `Summary: ${summary}`,
      `License: ${license}`,
    ];
    if (url) {
      specLines.push(`URL: ${url}`);
    }
    for (const req of keptRequires) {
      specLines.push(`Requires: ${req}`);
    }
    specLines.push("", "%description", description, "");

    if (prein.trim()) {
      specLines.push("%pre", prein.trimEnd(), "");
    }
    if (postin.trim()) {
      specLines.push("%post", postin.trimEnd(), "");
    }
    if (preun.trim()) {
      specLines.push("%preun", preun.trimEnd(), "");
    }
    if (postun.trim()) {
      specLines.push("%postun", postun.trimEnd(), "");
    }

    specLines.push("%files", ...collectRpmFilesLines(rpmRoot), "");

    const specPath = resolve(tempRoot, "nira-repack.spec");
    writeFileSync(specPath, specLines.join("\n"), "utf8");

    runOrThrow(
        "rpmbuild",
        [
          "-bb",
          "--target",
          arch,
          "--define",
          `_rpmdir ${rpmOutDir}`,
          "--buildroot",
          rpmRoot,
          specPath,
        ],
        tempRoot
    );

    const rebuiltRpms = [];
    walkTree(rpmOutDir, null, (fullPath) => {
      if (fullPath.endsWith(".rpm")) {
        rebuiltRpms.push(fullPath);
      }
    });
    if (rebuiltRpms.length !== 1) {
      throw new Error(`Expected 1 rebuilt RPM under ${rpmOutDir}, found ${rebuiltRpms.length}`);
    }

    copyFileSync(rebuiltRpms[0], rpmPath);

    return {
      copied: copyResult.copied,
      removedFromUsrBin,
      removedExcluded: copyResult.removedExcluded,
    };
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

function main() {
  const appDirLibTargets = collectAppDirLibTargets();
  const debFiles = collectFilesByExt(".deb");
  const rpmFiles = collectFilesByExt(".rpm");

  if (appDirLibTargets.size === 0 && debFiles.length === 0 && rpmFiles.length === 0) {
    const message = `[WARN] No Linux bundle targets found under: ${bundleRoot}`;
    if (strict) {
      console.error(message.replace("[WARN]", "[ERROR]"));
      process.exit(1);
    }
    console.warn(message);
    process.exit(0);
  }

  let copied = 0;
  let removedExcluded = 0;
  let removedFromUsrBin = 0;

  for (const targetDir of appDirLibTargets) {
    const copyResult = copyRuntimeLibsToDir(targetDir, sources);
    patchElfRpathInDir(targetDir, LIB_RPATH);
    copied += copyResult.copied;
    removedExcluded += copyResult.removedExcluded;
  }

  for (const debPath of debFiles) {
    const result = patchDebPackage(debPath, sources);
    copied += result.copied;
    removedFromUsrBin += result.removedFromUsrBin;
    removedExcluded += result.removedExcluded;
  }

  for (const rpmPath of rpmFiles) {
    const result = patchRpmPackage(rpmPath, sources);
    copied += result.copied;
    removedFromUsrBin += result.removedFromUsrBin;
    removedExcluded += result.removedExcluded;
  }

  console.log(
      `[INFO] Linux bundle runtime libs applied: ${sources.length} libs, appdir-libs=${appDirLibTargets.size}, deb=${debFiles.length}, rpm=${rpmFiles.length}, removed-usr-bin-libs=${removedFromUsrBin}, removed-excluded=${removedExcluded}, copies=${copied}`
  );
}

try {
  main();
} catch (error) {
  const message = error instanceof Error ? error.message : String(error);
  console.error(`[ERROR] ${message}`);
  process.exit(1);
}
