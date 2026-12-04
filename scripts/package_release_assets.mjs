#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { basename, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);
const args = process.argv.slice(2);

function printUsage() {
  console.log(
    "Usage: node ./scripts/package_release_assets.mjs --platform linux|darwin --arch <arch> --label <label> [--out-dir <dir>] [--profile release|debug] [--target <triple>]"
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

function readPackageVersion() {
  const pkgPath = resolve(projectRoot, "package.json");
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  return typeof pkg.version === "string" && pkg.version.trim() ? pkg.version.trim() : "0.0.0";
}

function readProductName() {
  const tauriConfPath = resolve(projectRoot, "src-tauri", "tauri.conf.json");
  try {
    const conf = JSON.parse(readFileSync(tauriConfPath, "utf8"));
    if (typeof conf.productName === "string" && conf.productName.trim()) {
      return conf.productName.trim();
    }
  } catch {
    // Fall back to Nira if tauri.conf.json cannot be parsed.
  }
  return "Nira";
}

function findMacosAppBundle(macosBundleDir, productName) {
  const expectedName = `${productName}.app`;
  const expectedPath = resolve(macosBundleDir, expectedName);
  if (existsSync(expectedPath)) {
    return { appBundleName: expectedName, appBundlePath: expectedPath };
  }

  if (existsSync(macosBundleDir)) {
    const appBundles = readdirSync(macosBundleDir, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() && entry.name.endsWith(".app"))
      .map((entry) => entry.name)
      .sort((a, b) => a.localeCompare(b));
    if (appBundles.length === 1) {
      return {
        appBundleName: appBundles[0],
        appBundlePath: resolve(macosBundleDir, appBundles[0]),
      };
    }
  }

  throw new Error(`[ERROR] Expected macOS app bundle not found: ${expectedPath}`);
}

function writeSha256File(filePath) {
  const hash = createHash("sha256").update(readFileSync(filePath)).digest("hex");
  const shaPath = `${filePath}.sha256`;
  writeFileSync(shaPath, `${hash}  ${basename(filePath)}\n`, "utf8");
  return shaPath;
}

function findSingleFile(dir, predicate, description) {
  if (!existsSync(dir)) {
    throw new Error(`[ERROR] Missing bundle directory for ${description}: ${dir}`);
  }
  const matches = readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && predicate(entry.name))
    .map((entry) => resolve(dir, entry.name))
    .sort((a, b) => a.localeCompare(b));

  if (matches.length !== 1) {
    const list = matches.length > 0 ? `\n${matches.join("\n")}` : "";
    throw new Error(
      `[ERROR] Expected exactly one ${description} in ${dir}, found ${matches.length}.${list}`
    );
  }
  return matches[0];
}

const platform = (readArgValue("--platform") || process.platform).toLowerCase();
const arch = readArgValue("--arch");
const label = readArgValue("--label") || readPackageVersion();
const productName = readProductName();
const outDir = resolve(projectRoot, readArgValue("--out-dir") || "release");
const profile = readArgValue("--profile") || "release";
const targetTriple = readArgValue("--target");

if (!["linux", "darwin"].includes(platform)) {
  console.error(`[ERROR] Unsupported platform '${platform}'. Use linux or darwin.`);
  process.exit(1);
}

if (!arch) {
  console.error("[ERROR] --arch is required (e.g. x64 or arm64).");
  process.exit(1);
}

if (!["debug", "release"].includes(profile)) {
  console.error(`[ERROR] Unsupported profile: ${profile}`);
  process.exit(1);
}

const bundleRoot = targetTriple
  ? resolve(projectRoot, "src-tauri", "target", targetTriple, profile, "bundle")
  : resolve(projectRoot, "src-tauri", "target", profile, "bundle");

mkdirSync(outDir, { recursive: true });

try {
  if (platform === "linux") {
    const debSource = findSingleFile(
      resolve(bundleRoot, "deb"),
      (name) => name.endsWith(".deb"),
      ".deb package"
    );
    const debTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.deb`);
    copyFileSync(debSource, debTarget);
    writeSha256File(debTarget);
    console.log(`[INFO] Packaged Linux DEB: ${debTarget}`);

    const appImageSource = findSingleFile(
      resolve(bundleRoot, "appimage"),
      (name) => name.endsWith(".AppImage") || name.endsWith(".appimage"),
      "AppImage"
    );
    const appImageTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.AppImage`);
    copyFileSync(appImageSource, appImageTarget);
    writeSha256File(appImageTarget);
    console.log(`[INFO] Packaged Linux AppImage: ${appImageTarget}`);
  } else if (platform === "darwin") {
    const dmgSource = findSingleFile(
      resolve(bundleRoot, "dmg"),
      (name) => name.endsWith(".dmg"),
      ".dmg bundle"
    );
    const dmgTarget = resolve(outDir, `${productName}-${label}-macOS-${arch}.dmg`);
    copyFileSync(dmgSource, dmgTarget);
    writeSha256File(dmgTarget);
    console.log(`[INFO] Packaged macOS DMG: ${dmgTarget}`);

    const macosBundleDir = resolve(bundleRoot, "macos");
    const { appBundleName } = findMacosAppBundle(macosBundleDir, productName);
    const appTarTarget = resolve(outDir, `${productName}-${label}-macOS-${arch}.app.tar.gz`);
    const tarResult = spawnSync("tar", ["-C", macosBundleDir, "-czf", appTarTarget, appBundleName], {
      cwd: projectRoot,
      stdio: "inherit",
    });
    if (tarResult.status !== 0 || !existsSync(appTarTarget)) {
      throw new Error(`[ERROR] Failed to create macOS app tarball: ${appTarTarget}`);
    }
    writeSha256File(appTarTarget);
    console.log(`[INFO] Packaged macOS app tarball: ${appTarTarget}`);
  }
} catch (error) {
  console.error(error?.message || String(error));
  process.exit(1);
}
