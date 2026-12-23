#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);
const args = process.argv.slice(2);

function printUsage() {
  console.log(
      "Usage: node ./scripts/package_arch_pkg.mjs [--deb <path>] [--arch x64|arm64] [--label <label>] [--out-dir <dir>] [--profile release|debug] [--target <triple>]"
  );
}

if (args.includes("--help") || args.includes("-h")) {
  printUsage();
  process.exit(0);
}

function readArgValue(flag) {
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === flag) {
      return args[i + 1] ?? "";
    }
    if (arg.startsWith(`${flag}=`)) {
      return arg.slice(flag.length + 1);
    }
  }
  return "";
}

function readJson(relativePath) {
  try {
    return JSON.parse(readFileSync(resolve(projectRoot, relativePath), "utf8"));
  } catch {
    return {};
  }
}

const packageJson = readJson("package.json");
const tauriConf = readJson("src-tauri/tauri.conf.json");

function readProductName() {
  if (typeof tauriConf.productName === "string" && tauriConf.productName.trim()) {
    return tauriConf.productName.trim();
  }
  return "Nira";
}

function readPackageVersion() {
  if (typeof packageJson.version === "string" && packageJson.version.trim()) {
    return packageJson.version.trim();
  }
  return "0.0.0";
}

function runOrThrowOnce(command, commandArgs, cwd) {
  const result = spawnSync(command, commandArgs, { cwd, encoding: "utf8" });
  if (result.status !== 0) {
    const output = [result.stdout ?? "", result.stderr ?? ""].join("\n").trim();
    throw new Error(
        `[ERROR] Command failed (${command} ${commandArgs.join(" ")}):\n${output}`
    );
  }
  return result.stdout ?? "";
}

function hasCommand(command) {
  return spawnSync(command, ["--version"], { stdio: "ignore" }).status === 0;
}

function writeSha256File(filePath) {
  const hash = createHash("sha256").update(readFileSync(filePath)).digest("hex");
  writeFileSync(`${filePath}.sha256`, `${hash}  ${basename(filePath)}\n`, "utf8");
}

function normalizeArch(rawArch) {
  const value = String(rawArch || "").toLowerCase();
  if (["x64", "x86_64", "amd64"].includes(value)) return "x86_64";
  if (["arm64", "aarch64"].includes(value)) return "aarch64";
  if (process.arch === "arm64") return "aarch64";
  return "x86_64";
}

function normalizeReleaseArch(rawArch) {
  const value = String(rawArch || "").toLowerCase();
  if (["arm64", "aarch64"].includes(value)) return "arm64";
  return "x64";
}

// Debian dependency names differ from pacman package names. Only the names
// below are translated; anything else is reported and left out so that
// `pacman -U` does not fail on an unknown dependency.
const DEB_TO_ARCH_DEPENDS = new Map([
  ["libc6", "glibc"],
  ["libc6.1", "glibc"],
  ["libgcc-s1", "gcc-libs"],
  ["libgcc1", "gcc-libs"],
  ["libstdc++6", "gcc-libs"],
  ["libgtk-3-0", "gtk3"],
  ["libgtk-3-0t64", "gtk3"],
  ["libwebkit2gtk-4.1-0", "webkit2gtk-4.1"],
  ["libjavascriptcoregtk-4.1-0", "webkit2gtk-4.1"],
  ["libwebkit2gtk-4.0-37", "webkit2gtk"],
  ["libayatana-appindicator3-1", "libayatana-appindicator"],
  ["libappindicator3-1", "libappindicator-gtk3"],
  ["librsvg2-2", "librsvg"],
  ["libssl3", "openssl"],
  ["libssl3t64", "openssl"],
  ["libasound2", "alsa-lib"],
  ["libasound2t64", "alsa-lib"],
  ["libx11-6", "libx11"],
  ["libxdo3", "xdotool"],
  ["libnss3", "nss"],
  ["libxss1", "libxss"],
  ["libxtst6", "libxtst"],
  ["libxrandr2", "libxrandr"],
  ["libxi6", "libxi"],
  ["libxcursor1", "libxcursor"],
  ["libxinerama1", "libxinerama"],
  ["libxcomposite1", "libxcomposite"],
  ["libxdamage1", "libxdamage"],
  ["libxfixes3", "libxfixes"],
  ["libxext6", "libxext"],
  ["libexpat1", "expat"],
  ["libgbm1", "mesa"],
  ["libdrm2", "libdrm"],
  ["libwayland-client0", "wayland"],
  ["libwayland-cursor0", "wayland"],
  ["libwayland-egl1", "wayland"],
  ["libegl1", "libglvnd"],
  ["libgl1", "libglvnd"],
  ["libcairo2", "cairo"],
  ["libfontconfig1", "fontconfig"],
  ["libfreetype6", "freetype2"],
  ["libglib2.0-0", "glib2"],
  ["libglib2.0-0t64", "glib2"],
  ["libpango-1.0-0", "pango"],
  ["libdbus-1-3", "dbus"],
  ["libcups2", "libcups"],
  ["libcups2t64", "libcups"],
  ["libavahi-client3", "avahi"],
  ["libpulse0", "libpulse"],
  ["zlib1g", "zlib"],
  ["libharfbuzz0b", "harfbuzz"],
  ["libpangoft2-1.0-0", "pango"],
  ["libpangocairo-1.0-0", "pango"],
  ["libxkbcommon0", "libxkbcommon"],
  ["libsoup-3.0-0", "libsoup3"],
  ["libgstreamer1.0-0", "gstreamer"],
  ["libgstreamer-plugins-base1.0-0", "gst-plugins-base"],
  ["libvulkan1", "vulkan-icd-loader"],
  ["libpipewire-0.3-0", "pipewire"],
  ["libva2", "libva"],
  ["libvdpau1", "libvdpau"],
]);

const BUNDLED_MEDIA_DEPEND = /^(libmpv|libavformat|libavcodec|libavutil|libswscale|libswresample|libavfilter|libpostproc|libavdevice|libplacebo)/i;

function parseDebControl(text) {
  const fields = new Map();
  let current = "";
  for (const line of text.split(/\r?\n/)) {
    if (!line.trim()) continue;
    if (/^[ \t]/.test(line) && current) {
      fields.set(current, `${fields.get(current)}\n${line.trim()}`);
      continue;
    }
    const index = line.indexOf(":");
    if (index < 0) continue;
    current = line.slice(0, index).trim();
    fields.set(current, line.slice(index + 1).trim());
  }
  return fields;
}

function toArchDepends(rawDepends) {
  const depends = [];
  const unmapped = [];
  for (const item of rawDepends.split(",")) {
    const alternative = item.split("|")[0].replace(/\(.*?\)/g, "").trim();
    if (!alternative || alternative.includes("$")) continue;
    if (BUNDLED_MEDIA_DEPEND.test(alternative)) continue;
    const archName = DEB_TO_ARCH_DEPENDS.get(alternative);
    if (!archName) {
      unmapped.push(alternative);
      continue;
    }
    if (!depends.includes(archName)) depends.push(archName);
  }
  return { depends, unmapped };
}

function findSingleFile(dir, suffix, description) {
  if (!existsSync(dir)) {
    throw new Error(`[ERROR] Missing ${description} directory: ${dir}`);
  }
  const matches = readdirSync(dir, { withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith(suffix))
      .map((entry) => resolve(dir, entry.name))
      .sort((a, b) => a.localeCompare(b));
  if (matches.length !== 1) {
    throw new Error(
        `[ERROR] Expected exactly one ${description} in ${dir}, found ${matches.length}.`
    );
  }
  return matches[0];
}

function extractDeb(debPath, workDir) {
  const debDir = resolve(workDir, "deb");
  mkdirSync(debDir, { recursive: true });
  if (!hasCommand("ar")) {
    throw new Error("[ERROR] The 'ar' command is required to unpack the .deb package.");
  }
  runOrThrowOnce("ar", ["x", debPath], debDir);

  const entries = readdirSync(debDir);
  const dataArchive = entries.find((name) => name.startsWith("data.tar"));
  const controlArchive = entries.find((name) => name.startsWith("control.tar"));
  if (!dataArchive || !controlArchive) {
    throw new Error(`[ERROR] Unexpected .deb layout: ${debPath}`);
  }

  const controlRoot = resolve(workDir, "control");
  const dataRoot = resolve(workDir, "pkgroot");
  mkdirSync(controlRoot, { recursive: true });
  mkdirSync(dataRoot, { recursive: true });
  runOrThrowOnce("tar", ["-xf", resolve(debDir, controlArchive), "-C", controlRoot], undefined);
  runOrThrowOnce("tar", ["-xf", resolve(debDir, dataArchive), "-C", dataRoot], undefined);
  rmSync(debDir, { recursive: true, force: true });

  return { controlRoot, dataRoot };
}

const DEB_BUNDLE_TYPE_MARKER = "__TAURI_BUNDLE_TYPE_VAR_DEB";
const PACMAN_BUNDLE_TYPE_MARKER = "__TAURI_BUNDLE_TYPE_VAR_PAC";

function patchBundleTypeToPacman(binaryPath) {
  const binary = readFileSync(binaryPath);
  const from = Buffer.from(DEB_BUNDLE_TYPE_MARKER, "utf8");
  const to = Buffer.from(PACMAN_BUNDLE_TYPE_MARKER, "utf8");
  let replaced = 0;
  let index = binary.indexOf(from);
  while (index !== -1) {
    to.copy(binary, index);
    replaced += 1;
    index = binary.indexOf(from, index + 1);
  }
  if (replaced === 0) {
    if (!binary.includes(Buffer.from(PACMAN_BUNDLE_TYPE_MARKER, "utf8"))) {
      console.warn(
          "[WARN] Could not mark the Arch package binary as a pacman bundle; in-app updates will use the portable archive instead."
      );
    }
    return;
  }
  writeFileSync(binaryPath, binary);
  console.log(`[INFO] Marked Arch package binary as a pacman bundle (${replaced} marker).`);
}

function directorySizeKb(dirPath) {
  const out = runOrThrowOnce("du", ["-sk", dirPath], undefined).trim();
  const kb = out.split(/\s+/)[0];
  return /^\d+$/.test(kb) ? kb : "0";
}

function writePkgInfo({ dataRoot, control, pkgName, pkgVersion, arch }) {
  const { depends, unmapped } = toArchDepends(control.get("Depends") || "");
  const description =
      (control.get("Description") || "").split("\n")[0].trim() || `${pkgName} application`;
  const lines = [
    "# Generated by scripts/package_arch_pkg.mjs",
    `pkgname = ${pkgName}`,
    `pkgbase = ${pkgName}`,
    `pkgver = ${pkgVersion}-1`,
    `pkgdesc = ${description}`,
  ];

  const homepage = (control.get("Homepage") || "").trim();
  if (/^https?:\/\//.test(homepage)) {
    lines.push(`url = ${homepage}`);
  }

  lines.push(
      `builddate = ${Math.floor(Date.now() / 1000)}`,
      `packager = ${readProductName()}`,
      `size = ${directorySizeKb(dataRoot)}`,
      `arch = ${arch}`,
      `license = ${(control.get("License") || "GPL-3.0-only").trim()}`,
  );

  for (const dep of depends) {
    lines.push(`depend = ${dep}`);
  }
  for (const dep of unmapped) {
    lines.push(`# unmapped debian dependency: ${dep}`);
  }

  writeFileSync(resolve(dataRoot, ".PKGINFO"), `${lines.join("\n")}\n`, "utf8");

  if (unmapped.length > 0) {
    console.warn(
        `[WARN] No pacman package name for these Debian dependencies: ${unmapped.join(", ")}`
    );
  }
  return depends;
}

function writeMtree(dataRoot) {
  if (!hasCommand("bsdtar")) {
    console.warn("[WARN] 'bsdtar' not found; writing the package without .MTREE.");
    return "";
  }
  runOrThrowOnce(
      "bsdtar",
      [
        "-czf",
        ".MTREE",
        "--format=mtree",
        "--options=!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link",
        ".PKGINFO",
        "usr",
      ],
      dataRoot
  );
  return ".MTREE";
}

function compressWithTar(archivePath, dataRoot, extraEntries) {
  const entries = [".PKGINFO", ...extraEntries, "usr"];
  const direct = spawnSync("tar", ["-c", "--zstd", "-f", archivePath, ...entries], {
    cwd: dataRoot,
    encoding: "utf8",
  });
  if (direct.status === 0 && existsSync(archivePath)) {
    return;
  }

  rmSync(archivePath, { force: true });
  if (!hasCommand("zstd")) {
    throw new Error(
        "[ERROR] Neither 'tar --zstd' nor the 'zstd' command is available to create a .pkg.tar.zst archive."
    );
  }
  const streamed = spawnSync(
      "bash",
      [
        "-c",
        'set -o pipefail; tar -cf - "$@" | zstd -q -19 --threads=0 -o "$OUT"',
        "_",
        ...entries,
      ],
      { cwd: dataRoot, encoding: "utf8", env: { ...process.env, OUT: archivePath } }
  );
  if (streamed.status !== 0 || !existsSync(archivePath)) {
    const output = [streamed.stdout ?? "", streamed.stderr ?? ""].join("\n").trim();
    throw new Error(`[ERROR] Failed to create .pkg.tar.zst archive:\n${output}`);
  }
}

const debArg = readArgValue("--deb");
const arch = normalizeArch(readArgValue("--arch"));
const releaseArch = normalizeReleaseArch(readArgValue("--arch"));
const label = readArgValue("--label") || readPackageVersion();
const outDir = resolve(projectRoot, readArgValue("--out-dir") || "release");
const profile = readArgValue("--profile") || "release";
const targetTriple = readArgValue("--target");
const productName = readProductName();
const pkgName = productName.toLowerCase();
const pkgVersion = readPackageVersion();

const bundleRoot = targetTriple
    ? resolve(projectRoot, "src-tauri", "target", targetTriple, profile, "bundle")
    : resolve(projectRoot, "src-tauri", "target", profile, "bundle");

const debPath = debArg
    ? resolve(projectRoot, debArg)
    : findSingleFile(resolve(bundleRoot, "deb"), ".deb", ".deb package");

if (!existsSync(debPath)) {
  console.error(`[ERROR] .deb package not found: ${debPath}`);
  process.exit(1);
}

mkdirSync(outDir, { recursive: true });

try {
  const workDir = mkdtempSync(resolve(tmpdir(), "nira-arch-pkg-"));
  try {
    const { controlRoot, dataRoot } = extractDeb(debPath, workDir);

    const controlPath = resolve(controlRoot, "control");
    const control = existsSync(controlPath)
        ? parseDebControl(readFileSync(controlPath, "utf8"))
        : new Map();

    const binaryPath = resolve(dataRoot, "usr", "bin", pkgName);
    if (!existsSync(binaryPath)) {
      throw new Error(`[ERROR] ${debPath} does not contain usr/bin/${pkgName}.`);
    }
    chmodSync(binaryPath, 0o755);
    patchBundleTypeToPacman(binaryPath);

    writePkgInfo({ dataRoot, control, pkgName, pkgVersion, arch });
    const mtree = writeMtree(dataRoot);

    const archivePath = resolve(
        outDir,
        `${productName}-${label}-Linux-${releaseArch}-wayland.pkg.tar.zst`
    );
    rmSync(archivePath, { force: true });
    compressWithTar(archivePath, dataRoot, mtree ? [mtree] : []);

    writeSha256File(archivePath);
    console.log(`[INFO] Packaged Arch Linux package: ${archivePath}`);
    console.log(`[INFO] Install it with: sudo pacman -U ./${basename(archivePath)}`);
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
} catch (error) {
  console.error(error?.message || String(error));
  process.exit(1);
}
