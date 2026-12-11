#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  rmSync,
  statSync,
  symlinkSync,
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
      "Usage: node ./scripts/package_release_assets.mjs --platform linux|darwin --arch <arch> --label <label> [--out-dir <dir>] [--profile release|debug] [--target <triple>]"
  );
  console.log(
      "Linux output: .deb, .pkg.tar.zst (Arch), .rpm, .AppImage and a .tar.gz archive."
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

function runCommandOrThrow(command, cmdArgs, cwd) {
  const result = spawnSync(command, cmdArgs, { cwd, encoding: "utf8" });
  if (result.status !== 0) {
    const output = [result.stdout ?? "", result.stderr ?? ""].join("\n").trim();
    throw new Error(
        `[ERROR] Command failed (${command} ${cmdArgs.join(" ")})${output ? `:\n${output}` : ""}`
    );
  }
  return result.stdout ?? "";
}

function hasBundledLinuxRuntimeLibs() {
  if (process.env.NIRA_USE_SYSTEM_MPV === "1") return false;
  const mpvDir = resolve(projectRoot, "src-tauri", "libs", "mpv");
  if (!existsSync(mpvDir)) return false;
  return ["libmpv.so", "libmpv.so.2", "libmpv.so.1"].some((name) =>
      existsSync(resolve(mpvDir, name))
  );
}

function readSystemMpvRpmDepends() {
  const confPath = resolve(projectRoot, "src-tauri", "tauri.system-mpv.linux.json");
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

function readExpectedBundledLinuxLibPaths() {
  const confPath = resolve(projectRoot, "src-tauri", "tauri.runtime.linux.json");
  if (!existsSync(confPath)) return [];
  try {
    const conf = JSON.parse(readFileSync(confPath, "utf8"));
    const files = conf?.bundle?.linux?.deb?.files;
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

function verifyDebPackage(debPath, expectBundledMedia) {
  if (!expectBundledMedia || !hasCommand("dpkg-deb", ["--version"])) {
    return;
  }

  const contents = runCommandOrThrow("dpkg-deb", ["-c", debPath]);
  const debPaths = extractDebFilePaths(contents);
  const hasPrivateMpv = [...debPaths].some((filePath) =>
      /^\/usr\/lib\/nira\/libmpv\.so(\.\d+)?$/.test(filePath)
  );
  const hasPrivateAvformat = [...debPaths].some((filePath) =>
      /^\/usr\/lib\/nira\/libavformat\.so\.\d+$/.test(filePath)
  );
  const hasLeakedSystemLib = [...debPaths].some((filePath) =>
      /^\/usr\/lib(?:64)?\/(?:libmpv|libavformat|libavcodec|libavutil|libswscale)\.so/.test(
          filePath
      )
  );

  if (!hasPrivateMpv || !hasPrivateAvformat) {
    throw new Error(
        `[ERROR] ${basename(debPath)} is missing bundled media libraries under /usr/lib/nira/.`
    );
  }
  for (const expectedPath of readExpectedBundledLinuxLibPaths()) {
    const normalized = expectedPath.startsWith("/") ? expectedPath : `/${expectedPath}`;
    if (!debPaths.has(normalized)) {
      throw new Error(
          `[ERROR] ${basename(debPath)} is missing bundled runtime library: ${expectedPath}`
      );
    }
  }
  if (hasLeakedSystemLib) {
    throw new Error(
        `[ERROR] ${basename(debPath)} leaked media libraries into shared /usr/lib/ instead of /usr/lib/nira/.`
    );
  }

  const dependsOut = runCommandOrThrow("dpkg-deb", ["-f", debPath, "Depends"]);
  if (/\b(libmpv\d*|libavformat\d*|libavcodec\d*|libavutil\d*|libswscale\d*)\b/i.test(dependsOut)) {
    throw new Error(
        `[ERROR] ${basename(debPath)} still declares system media dependencies in Depends: ${dependsOut.trim()}`
    );
  }

  console.log(`[INFO] DEB bundled media layout & Depends verified: ${basename(debPath)}`);
}

function verifyRpmPackage(rpmPath, expectBundledMedia) {
  if (!hasCommand("rpm", ["--version"])) {
    if (expectBundledMedia) {
      console.warn(
          `[WARN] Skipping RPM inspection for ${basename(rpmPath)} because 'rpm' CLI is not installed.`
      );
      return;
    }
    throw new Error(
        "[ERROR] The 'rpm' CLI is required to verify the RPM package (install the 'rpm' package)."
    );
  }

  const rawRequires = runCommandOrThrow("rpm", ["-qpR", rpmPath]);
  const requires = rawRequires
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0);

  if (!expectBundledMedia) {
    const expected = readSystemMpvRpmDepends();
    const reqNames = new Set(requires.map((line) => line.split(/\s+/)[0].toLowerCase()));
    const missing = expected.filter((dep) => !reqNames.has(dep.toLowerCase()));
    if (missing.length > 0) {
      throw new Error(
          `[ERROR] ${basename(rpmPath)} is missing required system dependencies: ${missing.join(", ")}`
      );
    }
    console.log(`[INFO] RPM system Requires verified (${expected.length}): ${expected.join(", ")}`);
    return;
  }

  const filesOut = runCommandOrThrow("rpm", ["-qpl", rpmPath]);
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

  if (!hasPrivateMpv || !hasPrivateAvformat) {
    throw new Error(
        `[ERROR] ${basename(rpmPath)} is missing bundled media libraries under /usr/lib/nira/.`
    );
  }
  for (const expectedPath of readExpectedBundledLinuxLibPaths()) {
    if (!fileLines.has(expectedPath)) {
      throw new Error(
          `[ERROR] ${basename(rpmPath)} is missing bundled runtime library: ${expectedPath}`
      );
    }
  }
  if (hasLeakedSystemLib) {
    throw new Error(
        `[ERROR] ${basename(rpmPath)} leaked media libraries into shared /usr/lib/.`
    );
  }

  const forbiddenRequire = requires.find((req) =>
      /^(?:mpv-libs|ffmpeg-libs|libmpv\.so|libavformat\.so|libavcodec\.so|libavutil\.so|libswscale\.so)/i.test(
          req
      )
  );
  if (forbiddenRequire) {
    throw new Error(
        `[ERROR] ${basename(rpmPath)} still requires unbundled media dependency: ${forbiddenRequire}`
    );
  }

  console.log(`[INFO] RPM bundled media layout & Requires verified: ${basename(rpmPath)}`);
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

function packageLinuxStandaloneArchive(binarySource, outDir, archiveBaseName, expectBundledMedia) {
  const archivePath = resolve(outDir, `${archiveBaseName}.tar.gz`);
  const tempRoot = mkdtempSync(resolve(tmpdir(), "nira-linux-tar-"));
  const stagingRoot = resolve(tempRoot, archiveBaseName);
  mkdirSync(stagingRoot, { recursive: true });

  try {
    const targetBinName = basename(binarySource);
    const stagedBinary = resolve(stagingRoot, targetBinName);
    copyFileSync(binarySource, stagedBinary);
    chmodSync(stagedBinary, 0o755);

    if (expectBundledMedia) {
      const manifestPath = resolve(projectRoot, "src-tauri", "libs", "runtime-libs.linux.json");
      if (!existsSync(manifestPath)) {
        throw new Error(`[ERROR] Runtime manifest not found: ${manifestPath}`);
      }
      const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
      const entries = Array.isArray(manifest.entries) ? manifest.entries : [];
      const stagedLibDir = resolve(stagingRoot, "lib");
      mkdirSync(stagedLibDir, { recursive: true });

      for (const relativeEntry of entries) {
        const source = resolve(projectRoot, "src-tauri", relativeEntry);
        const stats = lstatSync(source);
        const dest = resolve(stagedLibDir, basename(relativeEntry));
        rmSync(dest, { force: true });
        if (stats.isSymbolicLink()) {
          symlinkSync(basename(readlinkSync(source)), dest);
        } else {
          copyFileSync(source, dest);
          chmodSync(dest, 0o755);
        }
      }

      if (hasCommand("patchelf", ["--version"])) {
        runCommandOrThrow("patchelf", [
          "--set-rpath",
          "$ORIGIN/../lib/nira:$ORIGIN/lib:$ORIGIN",
          "--force-rpath",
          stagedBinary,
        ]);
      }
    }

    runCommandOrThrow("tar", [
      "-czf",
      archivePath,
      "--numeric-owner",
      "--owner=0",
      "--group=0",
      "-C",
      tempRoot,
      archiveBaseName,
    ]);
    writeSha256File(archivePath);
    console.log(`[INFO] Packaged Linux standalone archive: ${archivePath}`);
    return archivePath;
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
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
    const expectBundledMedia = hasBundledLinuxRuntimeLibs();

    const debSource = findSingleFile(
        resolve(bundleRoot, "deb"),
        (name) => name.endsWith(".deb"),
        ".deb package"
    );
    const debTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.deb`);
    copyFileSync(debSource, debTarget);
    verifyDebPackage(debTarget, expectBundledMedia);
    writeSha256File(debTarget);
    console.log(`[INFO] Packaged Linux DEB: ${debTarget}`);

    const archPkgArgs = [
      resolve(scriptDir, "package_arch_pkg.mjs"),
      "--deb",
      debTarget,
      "--arch",
      arch,
      "--label",
      label,
      "--out-dir",
      outDir,
    ];
    if (targetTriple) {
      archPkgArgs.push("--target", targetTriple);
      archPkgArgs.push("--profile", profile);
    }
    runCommandOrThrow(process.execPath, archPkgArgs, projectRoot);

    const rpmSource = findSingleFile(
        resolve(bundleRoot, "rpm"),
        (name) => name.endsWith(".rpm"),
        ".rpm package"
    );
    const rpmTarget = resolve(outDir, `${productName}-${label}-Linux-${arch}-wayland.rpm`);
    copyFileSync(rpmSource, rpmTarget);
    verifyRpmPackage(rpmTarget, expectBundledMedia);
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
    const archiveBaseName = `${productName}-${label}-Linux-${arch}-wayland`;
    packageLinuxStandaloneArchive(binarySource, outDir, archiveBaseName, expectBundledMedia);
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
