#!/usr/bin/env node
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  cpSync,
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
    "Usage: node ./scripts/package_windows_portable.mjs [--target <triple>] [--no-target] [--profile release|debug] [--out-dir <dir>] [--label <label>] [--arch x64|arm64|x86] [--include-nsis] [--strict-nsis]"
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

function inferArch(targetTriple, explicitArch) {
  const value = (explicitArch || targetTriple || process.arch || "").toLowerCase();
  if (value.includes("arm64") || value.includes("aarch64")) return "arm64";
  if (value.includes("i686") || value.includes("x86") && !value.includes("x86_64")) return "x86";
  if (value.includes("x86_64") || value.includes("x64") || value.includes("amd64")) return "x64";
  return "x64";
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

const profile = readArgValue("--profile") || "release";
if (!["debug", "release"].includes(profile)) {
  console.error(`[ERROR] Unsupported profile: ${profile}`);
  process.exit(1);
}

let targetTriple = readArgValue("--target");
if (!targetTriple && !args.includes("--no-target")) {
  targetTriple = process.env.CARGO_BUILD_TARGET || "";
}

const outDir = resolve(projectRoot, readArgValue("--out-dir") || "release");
const label = readArgValue("--label") || readPackageVersion();
const productName = readProductName();
const arch = inferArch(targetTriple, readArgValue("--arch"));
const includeNsis = args.includes("--include-nsis");
const strictNsis = args.includes("--strict-nsis");

const targetProfileDir = targetTriple
  ? resolve(projectRoot, "src-tauri", "target", targetTriple, profile)
  : resolve(projectRoot, "src-tauri", "target", profile);

if (!existsSync(targetProfileDir)) {
  console.error(`[ERROR] Windows build directory not found: ${targetProfileDir}`);
  process.exit(1);
}

function walkFiles(dir) {
  if (!existsSync(dir)) return [];
  const results = [];
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const fullPath = resolve(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
      } else if (entry.isFile()) {
        results.push(fullPath);
      }
    }
  }
  return results.sort((a, b) => a.localeCompare(b));
}

function exePriority(filePath) {
  const lower = basename(filePath).toLowerCase();
  if (lower === `${productName.toLowerCase()}.exe`) return 0;
  if (lower === "nira.exe") return 1;
  return 2;
}

function findPortableSource() {
  const bundleDir = resolve(targetProfileDir, "bundle");
  const ignoredExePattern = /(setup|installer|uninstall)/i;

  if (existsSync(bundleDir)) {
    const bundleExes = walkFiles(bundleDir).filter(
      (filePath) =>
        filePath.toLowerCase().endsWith(".exe") && !ignoredExePattern.test(basename(filePath))
    );
    bundleExes.sort((a, b) => {
      const diff = exePriority(a) - exePriority(b);
      if (diff !== 0) return diff;
      return a.localeCompare(b);
    });
    if (bundleExes.length > 0) {
      return {
        exePath: bundleExes[0],
        payloadDir: dirname(bundleExes[0]),
        fromBundle: true,
      };
    }
  }

  const rootExes = readdirSync(targetProfileDir, { withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => resolve(targetProfileDir, entry.name))
    .filter(
      (filePath) =>
        filePath.toLowerCase().endsWith(".exe") && !ignoredExePattern.test(basename(filePath))
    )
    .sort((a, b) => {
      const diff = exePriority(a) - exePriority(b);
      if (diff !== 0) return diff;
      return a.localeCompare(b);
    });

  if (rootExes.length === 0) {
    throw new Error(
      `[ERROR] Built Windows executable (${productName}.exe / nira.exe) not found under ${targetProfileDir}`
    );
  }

  return {
    exePath: rootExes[0],
    payloadDir: targetProfileDir,
    fromBundle: false,
  };
}

function hasCommand(command, probeArgs = ["--version"]) {
  const result = spawnSync(command, probeArgs, {
    cwd: projectRoot,
    stdio: "ignore",
    env: process.env,
  });
  return result.error?.code !== "ENOENT" && result.status !== null;
}

function createZipArchive(sourceDir, outputZipPath) {
  rmSync(outputZipPath, { force: true });

  if (process.platform === "win32") {
    const escapedSrc = sourceDir.replace(/'/g, "''");
    const escapedDst = outputZipPath.replace(/'/g, "''");
    const psShell = hasCommand("pwsh", ["-Version"]) ? "pwsh" : "powershell";
    const result = spawnSync(
      psShell,
      [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        `$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory('${escapedSrc}', '${escapedDst}', [System.IO.Compression.CompressionLevel]::Optimal, $false)`,
      ],
      { cwd: sourceDir, stdio: "inherit" }
    );
    if (result.status !== 0) {
      throw new Error(`[ERROR] Failed to create portable zip via PowerShell: ${outputZipPath}`);
    }
    return;
  }

  if (hasCommand("zip", ["-v"])) {
    const result = spawnSync("zip", ["-qr", outputZipPath, "."], {
      cwd: sourceDir,
      stdio: "inherit",
    });
    if (result.status !== 0) {
      throw new Error(`[ERROR] zip failed while creating ${outputZipPath}`);
    }
    return;
  }

  if (hasCommand("python3", ["--version"])) {
    const pyScript = [
      "import os, sys, zipfile",
      "src, dst = sys.argv[1], sys.argv[2]",
      "with zipfile.ZipFile(dst, 'w', zipfile.ZIP_DEFLATED) as zf:",
      "    for root, _, files in os.walk(src):",
      "        for f in sorted(files):",
      "            full = os.path.join(root, f)",
      "            rel = os.path.relpath(full, src).replace(os.sep, '/')",
      "            zf.write(full, rel)",
    ].join("\n");
    const result = spawnSync("python3", ["-c", pyScript, sourceDir, outputZipPath], {
      cwd: projectRoot,
      stdio: "inherit",
    });
    if (result.status !== 0) {
      throw new Error(`[ERROR] python3 zipfile failed while creating ${outputZipPath}`);
    }
    return;
  }

  if (hasCommand("bsdtar", ["--version"])) {
    const entries = readdirSync(sourceDir);
    const result = spawnSync("bsdtar", ["-acf", outputZipPath, ...entries], {
      cwd: sourceDir,
      stdio: "inherit",
    });
    if (result.status !== 0) {
      throw new Error(`[ERROR] bsdtar failed while creating ${outputZipPath}`);
    }
    return;
  }

  throw new Error(
    "[ERROR] No zip archiver found (tried zip, python3, bsdtar).\n" +
      "On Arch Linux: sudo pacman -S --needed zip"
  );
}

function writeSha256File(filePath) {
  const hash = createHash("sha256").update(readFileSync(filePath)).digest("hex");
  const shaPath = `${filePath}.sha256`;
  writeFileSync(shaPath, `${hash}  ${basename(filePath)}\n`, "utf8");
  return shaPath;
}

function copyRuntimeDllsToStaging(stagingDir, payloadDir) {
  const copiedNames = new Set();

  for (const entry of readdirSync(payloadDir, { withFileTypes: true })) {
    if (!entry.isFile()) continue;
    if (!entry.name.toLowerCase().endsWith(".dll")) continue;
    copyFileSync(resolve(payloadDir, entry.name), resolve(stagingDir, entry.name));
    copiedNames.add(entry.name.toLowerCase());
  }

  const manifestPath = resolve(projectRoot, "src-tauri", "libs", "runtime-libs.win32.json");
  if (existsSync(manifestPath)) {
    const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    const entries = Array.isArray(manifest.entries) ? manifest.entries : [];
    for (const relPath of entries) {
      const source = resolve(projectRoot, "src-tauri", relPath);
      if (!existsSync(source)) continue;
      const name = basename(source);
      if (copiedNames.has(name.toLowerCase())) continue;
      copyFileSync(source, resolve(stagingDir, name));
      copiedNames.add(name.toLowerCase());
    }
  }
}

function main() {
  mkdirSync(outDir, { recursive: true });
  const source = findPortableSource();
  const stagingDir = mkdtempSync(resolve(tmpdir(), "nira-win-portable-"));

  try {
    if (source.fromBundle) {
      for (const entry of readdirSync(source.payloadDir, { withFileTypes: true })) {
        const srcEntry = resolve(source.payloadDir, entry.name);
        const dstEntry = resolve(stagingDir, entry.name);
        if (entry.isDirectory()) {
          cpSync(srcEntry, dstEntry, { recursive: true, force: true });
          continue;
        }
        if (/(setup|installer|uninstall)/i.test(entry.name) || entry.name.toLowerCase().endsWith(".msi")) {
          continue;
        }
        copyFileSync(srcEntry, dstEntry);
      }
    } else {
      copyFileSync(source.exePath, resolve(stagingDir, `${productName}.exe`));
    }

    copyRuntimeDllsToStaging(stagingDir, source.payloadDir);

    const distDir = resolve(projectRoot, "dist");
    const stagedDistDir = resolve(stagingDir, "dist");
    if (existsSync(distDir) && !existsSync(stagedDistDir)) {
      cpSync(distDir, stagedDistDir, { recursive: true, force: true });
    }

    writeFileSync(resolve(stagingDir, "marker.dll"), "portable", "utf8");

    const portableZipName = `${productName}-${label}-Windows-${arch}-portable.zip`;
    const portableZipPath = resolve(outDir, portableZipName);
    createZipArchive(stagingDir, portableZipPath);
    const portableShaPath = writeSha256File(portableZipPath);
    console.log(`[INFO] Portable Windows package created: ${portableZipPath}`);
    console.log(`[INFO] Portable SHA-256 written: ${portableShaPath}`);
  } finally {
    rmSync(stagingDir, { recursive: true, force: true });
  }

  if (includeNsis) {
    const nsisDir = resolve(targetProfileDir, "bundle", "nsis");
    const nsisInstallers = existsSync(nsisDir)
      ? readdirSync(nsisDir, { withFileTypes: true })
          .filter((entry) => entry.isFile() && entry.name.toLowerCase().endsWith(".exe"))
          .map((entry) => resolve(nsisDir, entry.name))
          .sort((a, b) => a.localeCompare(b))
      : [];

    if (nsisInstallers.length === 0) {
      if (strictNsis) {
        throw new Error(`[ERROR] No NSIS installer .exe found under: ${nsisDir}`);
      }
      console.warn(`[WARN] No NSIS installer .exe found under: ${nsisDir}`);
    } else if (strictNsis && nsisInstallers.length !== 1) {
      throw new Error(
        `[ERROR] Expected exactly one NSIS installer under ${nsisDir}, found ${nsisInstallers.length}:\n${nsisInstallers.join("\n")}`
      );
    } else {
      const setupSource = nsisInstallers[0];
      const setupTarget = resolve(outDir, `${productName}-${label}-Windows-${arch}-setup.exe`);
      copyFileSync(setupSource, setupTarget);
      const setupShaPath = writeSha256File(setupTarget);
      console.log(`[INFO] Windows NSIS installer copied: ${setupTarget}`);
      console.log(`[INFO] Setup SHA-256 written: ${setupShaPath}`);
    }
  }
}

try {
  main();
} catch (error) {
  console.error(error?.message || String(error));
  process.exit(1);
}
