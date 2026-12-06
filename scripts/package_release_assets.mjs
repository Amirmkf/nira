#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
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

function hasCommand(command, versionArgs) {
  const result = spawnSync(command, versionArgs, { stdio: "ignore" });
  return result.status === 0;
}

function readRpmDepends() {
  const confPath = resolve(projectRoot, "src-tauri", "tauri.conf.json");
  try {
    const conf = JSON.parse(readFileSync(confPath, "utf8"));
    const depends = conf?.bundle?.linux?.rpm?.depends;
    if (!Array.isArray(depends)) return [];
    return depends
      .filter((dep) => typeof dep === "string" && dep.trim().length > 0)
      .map((dep) => dep.trim());
  } catch {
    return [];
  }
}

function verifyRpmRequires(rpmPath) {
  const expected = readRpmDepends();
  if (expected.length === 0) {
    throw new Error(
      `[ERROR] No bundle.linux.rpm.depends configured in src-tauri/tauri.conf.json; refusing to publish ${basename(
        rpmPath
      )} without runtime dependencies.`
    );
  }

  if (!hasCommand("rpm", ["--version"])) {
    throw new Error(
      "[ERROR] The 'rpm' CLI is required to verify the RPM Requires list (install the 'rpm' package)."
    );
  }

  const result = spawnSync("rpm", ["-qpR", rpmPath], { encoding: "utf8" });
  if (result.status !== 0) {
    const output = [result.stdout ?? "", result.stderr ?? ""].join("\n").trim();
    throw new Error(
      `[ERROR] Failed to read the Requires list of ${rpmPath}${output ? `:\n${output}` : ""}`
    );
  }

  const requires = new Set(
    (result.stdout ?? "")
      .split("\n")
      .map((line) => line.trim())
      .filter((line) => line.length > 0)
      // Compare package names only: "mpv-libs >= 0.37" must satisfy "mpv-libs".
      .map((line) => line.split(/\s+/)[0].toLowerCase())
  );

  const missing = expected.filter((dep) => !requires.has(dep.toLowerCase()));
  if (missing.length > 0) {
    throw new Error(
      `[ERROR] ${basename(rpmPath)} is missing required dependencies: ${missing.join(", ")}\n` +
        "Fix the bundle.linux.rpm.depends list in src-tauri/tauri.conf.json and rebuild."
    );
  }

  console.log(`[INFO] RPM Requires verified (${expected.length}): ${expected.join(", ")}`);
}

function findLinuxBinary(profileDir, productName) {
  const candidates = [...new Set(["nira", productName.toLowerCase(), productName])];
  for (const name of candidates) {
    const candidate = resolve(profileDir, name);
    if (!existsSync(candidate)) continue;
    let stats;
    try {
      stats = statSync(candidate);
    } catch {
      continue;
    }
    if (stats.isFile()) return candidate;
  }

  throw new Error(
    `[ERROR] Standalone Linux executable not found in ${profileDir} (looked for ${candidates.join(
      ", "
    )}).`
  );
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

    const rpmSource = findSingleFile(
      resolve(bundleRoot, "rpm"),
      (name) => name.endsWith(".rpm"),
      ".rpm package"
    );
    const rpmTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.rpm`);
    copyFileSync(rpmSource, rpmTarget);
    verifyRpmRequires(rpmTarget);
    writeSha256File(rpmTarget);
    console.log(`[INFO] Packaged Linux RPM: ${rpmTarget}`);

    const appImageSource = findSingleFile(
      resolve(bundleRoot, "appimage"),
      (name) => name.endsWith(".AppImage") || name.endsWith(".appimage"),
      "AppImage"
    );
    const appImageTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.AppImage`);
    copyFileSync(appImageSource, appImageTarget);
    writeSha256File(appImageTarget);
    console.log(`[INFO] Packaged Linux AppImage: ${appImageTarget}`);

    const profileDir = targetTriple
      ? resolve(projectRoot, "src-tauri", "target", targetTriple, profile)
      : resolve(projectRoot, "src-tauri", "target", profile);
    const binarySource = findLinuxBinary(profileDir, productName);
    const binaryTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.bin`);
    copyFileSync(binarySource, binaryTarget);
    chmodSync(binaryTarget, 0o755);
    writeSha256File(binaryTarget);
    console.log(`[INFO] Packaged Linux binary: ${binaryTarget}`);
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
