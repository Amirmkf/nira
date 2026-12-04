#!/usr/bin/env node
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { spawnSync } from "node:child_process";
import { basename, dirname, resolve } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);
const runtimeDir = resolve(projectRoot, "src-tauri", "libs", "mpv");
const syncScript = resolve(scriptDir, "sync_runtime_libs.mjs");
const rawArgs = process.argv.slice(2);

const msvcMpvLibraryCandidates = ["mpv.lib", "mpv-2.lib", "libmpv.lib", "libmpv-2.lib"];
const gnuMpvLibraryCandidates = ["libmpv.dll.a", "libmpv-2.dll.a", "mpv.dll.a", "mpv-2.dll.a"];
const ffmpegLibraries = ["avformat", "avcodec", "avutil", "swscale"];
const defaultMpvReleaseRepos = ["shinchiro/mpv-winbuild-cmake", "zhongfly/mpv-winbuild"];
const defaultFfmpegReleaseRepo = "BtbN/FFmpeg-Builds";

function printUsage() {
  console.log(
    "Usage: node ./scripts/setup_runtime_libs_windows.mjs [--arch x64|arm64|x86] [--target <triple>] [local-mpv-bundle-dir-or-archive]"
  );
}

let requestedArch = "";
let requestedTarget = "";
let localBundleArg = "";

for (let i = 0; i < rawArgs.length; i += 1) {
  const arg = rawArgs[i];
  if (arg === "--") {
    continue;
  }
  if (arg === "--help" || arg === "-h") {
    printUsage();
    process.exit(0);
  }
  if (arg === "--arch") {
    const next = rawArgs[i + 1];
    if (!next) {
      console.error("[ERROR] Missing value for --arch");
      process.exit(1);
    }
    requestedArch = next;
    i += 1;
    continue;
  }
  if (arg.startsWith("--arch=")) {
    requestedArch = arg.slice("--arch=".length);
    if (!requestedArch) {
      console.error("[ERROR] Missing value for --arch");
      process.exit(1);
    }
    continue;
  }
  if (arg === "--target") {
    const next = rawArgs[i + 1];
    if (!next) {
      console.error("[ERROR] Missing value for --target");
      process.exit(1);
    }
    requestedTarget = next;
    i += 1;
    continue;
  }
  if (arg.startsWith("--target=")) {
    requestedTarget = arg.slice("--target=".length);
    if (!requestedTarget) {
      console.error("[ERROR] Missing value for --target");
      process.exit(1);
    }
    continue;
  }
  if (arg.startsWith("-")) {
    console.error(`[ERROR] Unsupported argument: ${arg}`);
    printUsage();
    process.exit(1);
  }
  if (localBundleArg) {
    console.error("[ERROR] Too many positional arguments.");
    printUsage();
    process.exit(1);
  }
  localBundleArg = arg;
}

if (localBundleArg) {
  process.env.MPV_LOCAL_BUNDLE_DIR = localBundleArg;
}

function normalizeArch(input) {
  const value = String(input || "").toLowerCase();
  if (["arm64", "aarch64"].includes(value) || value.startsWith("aarch64-")) {
    return {
      name: "arm64",
      pattern: /(arm64|aarch64)/i,
      dlltoolMachine: "arm64",
      msvcMachine: "ARM64",
      targetTriple: "aarch64-pc-windows-msvc",
    };
  }
  if (["x64", "x86_64", "amd64", "win64"].includes(value) || value.startsWith("x86_64-")) {
    return {
      name: "x64",
      pattern: /(x64|x86_64|amd64|win64)/i,
      dlltoolMachine: "i386:x86-64",
      msvcMachine: "X64",
      targetTriple: "x86_64-pc-windows-msvc",
    };
  }
  if (["x86", "ia32", "i686", "win32"].includes(value) || value.startsWith("i686-")) {
    return {
      name: "x86",
      pattern: /(x86|ia32|i686|win32)/i,
      dlltoolMachine: "i386",
      msvcMachine: "X86",
      targetTriple: "i686-pc-windows-msvc",
    };
  }
  return {
    name: value || process.arch,
    pattern: new RegExp(value || process.arch, "i"),
    dlltoolMachine: "i386:x86-64",
    msvcMachine: "X64",
    targetTriple: "x86_64-pc-windows-msvc",
  };
}

const rawTargetOrArch =
  requestedTarget ||
  requestedArch ||
  process.env.MPV_TARGET_ARCH ||
  process.env.CARGO_BUILD_TARGET ||
  process.arch;
const targetArchInfo = normalizeArch(rawTargetOrArch);
const resolvedTargetTriple = requestedTarget || process.env.CARGO_BUILD_TARGET || targetArchInfo.targetTriple;

function hasCommand(command, probeArgs = ["--version"]) {
  const result = spawnSync(command, probeArgs, {
    cwd: projectRoot,
    stdio: "ignore",
    env: process.env,
  });
  return result.error?.code !== "ENOENT" && result.status !== null;
}

function runOrExit(command, args, errorMessage) {
  const result = spawnSync(command, args, {
    cwd: projectRoot,
    stdio: "inherit",
    env: process.env,
  });
  if (result.status !== 0) {
    console.error(errorMessage);
    process.exit(result.status ?? 1);
  }
}

function runOrThrow(command, args, errorMessage) {
  const result = spawnSync(command, args, {
    cwd: projectRoot,
    stdio: "inherit",
    env: process.env,
  });
  if (result.status !== 0) {
    throw new Error(errorMessage);
  }
}

async function fetchReleaseJson(apiUrl) {
  const token = process.env.MPV_GITHUB_TOKEN || process.env.GITHUB_TOKEN || "";
  const headers = {
    Accept: "application/vnd.github+json",
    "User-Agent": "nira-runtime-setup",
    "X-GitHub-Api-Version": "2022-11-28",
  };
  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }

  const response = await fetch(apiUrl, { headers });
  if (!response.ok) {
    throw new Error(
      `Failed to query release metadata (${response.status} ${response.statusText}): ${apiUrl}`
    );
  }
  return response.json();
}

function selectAssetUrl(releaseJson, explicitUrl) {
  if (explicitUrl) {
    return explicitUrl;
  }

  const assets = Array.isArray(releaseJson?.assets) ? releaseJson.assets : [];
  const urls = assets
    .map((asset) => asset?.browser_download_url)
    .filter((url) => typeof url === "string" && url.length > 0);
  if (urls.length === 0) {
    return "";
  }

  const hasSupportedExtension = (url) => /\.(zip|tar\.gz|tgz|tar\.xz|txz|7z|dll)(\?|$)/i.test(url);
  const isWindowsAsset = (url) =>
    /(windows|win32|win64|winarm64|msvc|mingw|mpv-dev)/i.test(url);

  console.log(`[INFO] Selecting Windows libmpv asset for architecture: ${targetArchInfo.name}`);

  // Prefer mpv-dev-* packages (which ship libmpv-2.dll + headers + import defs/libs).
  // For x64, prefer standard non-v3 builds first for broadest CPU compatibility.
  const devUrls = urls.filter(
    (url) => hasSupportedExtension(url) && /(?:^|[\\/])mpv-dev-/i.test(basename(url.split("?")[0]))
  );
  if (devUrls.length > 0) {
    let devCandidate = "";
    if (targetArchInfo.name === "x64") {
      devCandidate =
        devUrls.find((url) => /mpv-dev-x86_64-(?!v3)/i.test(basename(url.split("?")[0]))) ||
        devUrls.find((url) => /mpv-dev-x86_64/i.test(basename(url.split("?")[0]))) ||
        devUrls.find((url) => targetArchInfo.pattern.test(url));
    } else if (targetArchInfo.name === "arm64") {
      devCandidate = devUrls.find((url) => /mpv-dev-(aarch64|arm64)/i.test(url));
    } else if (targetArchInfo.name === "x86") {
      devCandidate = devUrls.find((url) => /mpv-dev-(i686|x86|win32)/i.test(url));
    } else {
      devCandidate = devUrls.find((url) => targetArchInfo.pattern.test(url));
    }
    if (devCandidate) return devCandidate;
  }

  let candidate = urls.find(
    (url) => isWindowsAsset(url) && hasSupportedExtension(url) && targetArchInfo.pattern.test(url)
  );
  if (candidate) return candidate;

  candidate = urls.find(
    (url) => isWindowsAsset(url) && hasSupportedExtension(url) && /universal|all/i.test(url)
  );
  if (candidate) return candidate;

  const available = urls.map((url) => basename(url.split("?")[0])).join(", ");
  throw new Error(
    `[ERROR] No Windows ${targetArchInfo.name} asset found in release. ` +
      `Provide an asset whose name matches ${targetArchInfo.pattern} (or 'universal'/'all'). ` +
      `Available assets: ${available || "(none)"}`
  );
}

function selectFfmpegAssetUrl(releaseJson) {
  const explicitFfmpegUrl = process.env.FFMPEG_RELEASE_ASSET_URL || "";
  if (explicitFfmpegUrl) {
    return explicitFfmpegUrl;
  }

  const assets = Array.isArray(releaseJson?.assets) ? releaseJson.assets : [];
  const urls = assets
    .map((asset) => asset?.browser_download_url)
    .filter((url) => typeof url === "string" && url.length > 0);

  let winArchToken = "";
  if (targetArchInfo.name === "x64") {
    winArchToken = "win64";
  } else if (targetArchInfo.name === "arm64") {
    winArchToken = "winarm64";
  } else {
    throw new Error(
      `[ERROR] Automatic FFmpeg download is unsupported for architecture '${targetArchInfo.name}'. Pass a complete bundle directory or FFMPEG_RELEASE_ASSET_URL.`
    );
  }

  const sharedZips = urls.filter((url) => {
    const fileName = basename(url.split("?")[0]).toLowerCase();
    return fileName.includes(`-${winArchToken}-gpl-shared`) && fileName.endsWith(".zip");
  });

  // src-tauri/src/ffmpeg/ffi.rs targets FFmpeg 8 (libavformat major 62).
  // Prefer highest ffmpeg-n8.x release first, then fall back to ffmpeg-master-latest.
  const n8Matches = sharedZips
    .filter((url) => /ffmpeg-n8(?:\.\d+)?-/i.test(basename(url.split("?")[0])))
    .sort((a, b) => basename(b.split("?")[0]).localeCompare(basename(a.split("?")[0])));
  if (n8Matches.length > 0) {
    return n8Matches[0];
  }

  const masterMatch = sharedZips.find((url) =>
    /ffmpeg-master-latest-/i.test(basename(url.split("?")[0]))
  );
  if (masterMatch) {
    return masterMatch;
  }

  if (sharedZips.length > 0) {
    return sharedZips[0];
  }

  throw new Error(
    `[ERROR] Cannot find a Windows ${winArchToken} GPL-shared FFmpeg zip in ${defaultFfmpegReleaseRepo}.`
  );
}

async function downloadAsset(assetUrl, outputFile) {
  const response = await fetch(assetUrl, {
    headers: { "User-Agent": "nira-runtime-setup" },
  });
  if (!response.ok) {
    throw new Error(`Failed to download asset (${response.status} ${response.statusText}): ${assetUrl}`);
  }
  const body = await response.arrayBuffer();
  writeFileSync(outputFile, Buffer.from(body));
}

function extractZipPosix(assetFile, extractDir) {
  if (hasCommand("unzip", ["-v"])) {
    runOrThrow("unzip", ["-oq", assetFile, "-d", extractDir], `[ERROR] Failed to extract zip via unzip: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("bsdtar", ["--version"])) {
    runOrThrow("bsdtar", ["-xf", assetFile, "-C", extractDir], `[ERROR] Failed to extract zip via bsdtar: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("7z", ["i"])) {
    runOrThrow("7z", ["x", "-y", `-o${extractDir}`, assetFile], `[ERROR] Failed to extract zip via 7z: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("7zz", ["i"])) {
    runOrThrow("7zz", ["x", "-y", `-o${extractDir}`, assetFile], `[ERROR] Failed to extract zip via 7zz: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("python3", ["--version"])) {
    runOrThrow(
      "python3",
      ["-m", "zipfile", "-e", assetFile, extractDir],
      `[ERROR] Failed to extract zip via python3: ${basename(assetFile)}`
    );
    return;
  }
  throw new Error(
    "[ERROR] No zip extractor found on host (tried unzip, bsdtar, 7z, 7zz, python3).\n" +
      "On Arch Linux: sudo pacman -S --needed unzip"
  );
}

function extract7zArchive(assetFile, extractDir) {
  if (process.platform === "win32" || hasCommand("7z", ["i"])) {
    runOrThrow("7z", ["x", "-y", `-o${extractDir}`, assetFile], `[ERROR] Failed to extract 7z asset: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("7zz", ["i"])) {
    runOrThrow("7zz", ["x", "-y", `-o${extractDir}`, assetFile], `[ERROR] Failed to extract 7z asset: ${basename(assetFile)}`);
    return;
  }
  if (hasCommand("bsdtar", ["--version"])) {
    runOrThrow("bsdtar", ["-xf", assetFile, "-C", extractDir], `[ERROR] Failed to extract 7z asset via bsdtar: ${basename(assetFile)}`);
    return;
  }
  throw new Error(
    "[ERROR] No .7z extractor found on host (tried 7z, 7zz, bsdtar).\n" +
      "On Arch Linux: sudo pacman -S --needed 7zip"
  );
}

function extractAsset(assetFile, extractDir) {
  const name = basename(assetFile).toLowerCase();

  if (name.endsWith(".zip")) {
    if (process.platform === "win32") {
      if (hasCommand("7z", ["i"])) {
        runOrThrow(
          "7z",
          ["x", "-y", `-o${extractDir}`, assetFile],
          `[ERROR] Failed to extract zip asset via 7z: ${basename(assetFile)}`
        );
        return;
      }
      if (hasCommand("tar", ["--version"])) {
        runOrThrow(
          "tar",
          ["-xf", assetFile, "-C", extractDir],
          `[ERROR] Failed to extract zip asset via tar: ${basename(assetFile)}`
        );
        return;
      }
      const escapedSrc = assetFile.replace(/'/g, "''");
      const escapedDst = extractDir.replace(/'/g, "''");
      const psShell = hasCommand("pwsh", ["-Version"]) ? "pwsh" : "powershell";
      runOrThrow(
        psShell,
        [
          "-NoProfile",
          "-NonInteractive",
          "-ExecutionPolicy",
          "Bypass",
          "-Command",
          `$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::ExtractToDirectory('${escapedSrc}', '${escapedDst}')`,
        ],
        `[ERROR] Failed to extract zip asset: ${basename(assetFile)}`
      );
      return;
    }
    extractZipPosix(assetFile, extractDir);
    return;
  }

  if (name.endsWith(".tar.gz") || name.endsWith(".tgz")) {
    runOrThrow("tar", ["-xzf", assetFile, "-C", extractDir], "[ERROR] Failed to extract tar.gz asset.");
    return;
  }

  if (name.endsWith(".tar.xz") || name.endsWith(".txz")) {
    runOrThrow("tar", ["-xJf", assetFile, "-C", extractDir], "[ERROR] Failed to extract tar.xz asset.");
    return;
  }

  if (name.endsWith(".7z")) {
    extract7zArchive(assetFile, extractDir);
    return;
  }

  if (name.endsWith(".dll")) {
    copyFileSync(assetFile, resolve(extractDir, basename(assetFile)));
    return;
  }

  throw new Error(`[ERROR] Unsupported asset format: ${basename(assetFile)}`);
}

function listFilesRecursive(dir) {
  const stack = [dir];
  const files = [];

  while (stack.length > 0) {
    const current = stack.pop();
    const entries = readdirSync(current, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = resolve(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
      } else if (entry.isFile()) {
        files.push(fullPath);
      }
    }
  }

  return files.sort((a, b) => a.localeCompare(b));
}

function isRuntimeArtifact(filePath) {
  const lower = basename(filePath).toLowerCase();
  return lower.endsWith(".dll") || lower.endsWith(".lib") || lower.endsWith(".dll.a");
}

function normalizeArtifactFilename(fileName) {
  if (fileName.toLowerCase().endsWith(".dll") && !fileName.endsWith(".dll")) {
    return `${fileName.slice(0, -4)}.dll`;
  }
  if (fileName.toLowerCase().endsWith(".lib") && !fileName.endsWith(".lib")) {
    return `${fileName.slice(0, -4)}.lib`;
  }
  if (fileName.toLowerCase().endsWith(".dll.a") && !fileName.endsWith(".dll.a")) {
    return `${fileName.slice(0, -6)}.dll.a`;
  }
  return fileName;
}

function ensureHasMpvDll(filePaths) {
  const hasMpvDll = filePaths.some((filePath) => {
    const lower = basename(filePath).toLowerCase();
    return lower.endsWith(".dll") && lower.includes("mpv");
  });
  if (!hasMpvDll) {
    throw new Error("[ERROR] Runtime bundle does not contain an mpv DLL.");
  }
}

function findExistingFile(outputDir, candidates) {
  for (const fileName of candidates) {
    const candidate = resolve(outputDir, fileName);
    if (existsSync(candidate)) {
      return candidate;
    }
  }
  return "";
}

function findDllByPatterns(outputDir, patterns) {
  const files = readdirSync(outputDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.toLowerCase().endsWith(".dll"))
    .map((entry) => entry.name)
    .sort((a, b) => a.localeCompare(b));

  for (const pattern of patterns) {
    const matched = files.find((file) => pattern.test(file));
    if (matched) {
      return resolve(outputDir, matched);
    }
  }
  return "";
}

function findMatchingDefFile(defFiles, candidateNames) {
  for (const candidateName of candidateNames) {
    const match = defFiles.find((defPath) => basename(defPath).toLowerCase() === candidateName.toLowerCase());
    if (match) {
      return match;
    }
  }
  return "";
}

function findMsvcTool(toolExeName) {
  if (process.platform !== "win32") return "";
  if (hasCommand(toolExeName, ["/?"])) {
    return toolExeName;
  }

  const programFilesX86 = process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)";
  const vswherePath = resolve(programFilesX86, "Microsoft Visual Studio", "Installer", "vswhere.exe");
  if (!existsSync(vswherePath)) return "";

  const vswhere = spawnSync(
    vswherePath,
    ["-latest", "-products", "*", "-property", "installationPath"],
    { cwd: projectRoot, encoding: "utf8", env: process.env }
  );
  if (vswhere.status !== 0) return "";

  const installRoot = (vswhere.stdout || "").trim().split(/\r?\n/)[0]?.trim();
  if (!installRoot) return "";

  const msvcToolsRoot = resolve(installRoot, "VC", "Tools", "MSVC");
  if (!existsSync(msvcToolsRoot)) return "";

  const versions = readdirSync(msvcToolsRoot, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort((a, b) => b.localeCompare(a));

  const hostDirs = process.arch === "arm64" ? ["Hostarm64", "Hostx64", "Hostx86"] : ["Hostx64", "Hostx86"];
  const targetDirs = [targetArchInfo.msvcMachine.toLowerCase(), "x64", "arm64", "x86"];

  for (const version of versions) {
    for (const hostDir of hostDirs) {
      for (const targetDir of targetDirs) {
        const candidate = resolve(msvcToolsRoot, version, "bin", hostDir, targetDir, toolExeName);
        if (existsSync(candidate)) {
          return candidate;
        }
      }
    }
  }
  return "";
}

function extractCoffExportNamesViaDumpbin(dllPath, dumpbinExe) {
  const result = spawnSync(dumpbinExe, ["/NOLOGO", "/EXPORTS", dllPath], {
    cwd: projectRoot,
    encoding: "utf8",
    env: process.env,
    maxBuffer: 32 * 1024 * 1024,
  });

  if (result.status !== 0) {
    const stderr = (result.stderr || "").trim();
    throw new Error(
      `[ERROR] dumpbin /EXPORTS failed for ${basename(dllPath)}${stderr ? `: ${stderr}` : ""}`
    );
  }

  const exports = [];
  const seen = new Set();
  for (const line of (result.stdout || "").split(/\r?\n/)) {
    const match = line.match(/^\s*\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+([^\s=]+)\s*(?:=.*)?$/);
    if (!match) continue;
    const symbolName = match[1].trim();
    if (!symbolName || symbolName === "[NONAME]" || symbolName === "(0)" || seen.has(symbolName)) {
      continue;
    }
    seen.add(symbolName);
    exports.push(symbolName);
  }

  if (exports.length === 0) {
    throw new Error(`[ERROR] No exported COFF symbols found in ${basename(dllPath)} via dumpbin.`);
  }

  return exports;
}

function extractCoffExportNames(dllPath) {
  if (hasCommand("llvm-readobj", ["--version"])) {
    const result = spawnSync("llvm-readobj", ["--coff-exports", dllPath], {
      cwd: projectRoot,
      encoding: "utf8",
      env: process.env,
      maxBuffer: 32 * 1024 * 1024,
    });

    if (result.status !== 0) {
      const stderr = (result.stderr || "").trim();
      throw new Error(
        `[ERROR] llvm-readobj --coff-exports failed for ${basename(dllPath)}${stderr ? `: ${stderr}` : ""}`
      );
    }

    const exports = [];
    const seen = new Set();
    for (const line of (result.stdout || "").split(/\r?\n/)) {
      const match = line.match(/^\s*Name:\s*(\S+)\s*$/);
      if (!match) continue;
      const symbolName = match[1].trim();
      if (!symbolName || symbolName === "(0)" || seen.has(symbolName)) continue;
      seen.add(symbolName);
      exports.push(symbolName);
    }

    if (exports.length === 0) {
      throw new Error(`[ERROR] No exported COFF symbols found in ${basename(dllPath)}.`);
    }

    return exports;
  }

  const dumpbinExe = findMsvcTool("dumpbin.exe");
  if (dumpbinExe) {
    return extractCoffExportNamesViaDumpbin(dllPath, dumpbinExe);
  }

  throw new Error(
    `[ERROR] Missing llvm-readobj (or MSVC dumpbin.exe) needed to inspect exports from ${basename(dllPath)}.\n` +
      (process.platform === "win32"
        ? "Install Visual Studio C++ Build Tools or LLVM (`winget install LLVM.LLVM`)."
        : "On Arch Linux: sudo pacman -S --needed llvm lld clang")
  );
}

function prepareDefContent(dllBaseName, existingDefPath, dllPath) {
  if (existingDefPath) {
    const raw = readFileSync(existingDefPath, "utf8");
    const lines = raw.split(/\r?\n/);
    let sawLibrary = false;
    const updatedLines = lines.map((line) => {
      if (/^\s*LIBRARY\b/i.test(line)) {
        sawLibrary = true;
        return `LIBRARY "${dllBaseName}"`;
      }
      return line;
    });
    if (!sawLibrary) {
      updatedLines.unshift(`LIBRARY "${dllBaseName}"`);
    }
    return `${updatedLines.join("\n").trimEnd()}\n`;
  }

  const exports = extractCoffExportNames(dllPath);
  return `LIBRARY "${dllBaseName}"\nEXPORTS\n${exports.map((sym) => `  ${sym}`).join("\n")}\n`;
}

function generateMsvcImportLib(dllPath, outLibPath, defPath) {
  const useLlvmDlltool = hasCommand("llvm-dlltool", ["--version"]);
  const msvcLibExe = useLlvmDlltool ? "" : findMsvcTool("lib.exe");
  if (!useLlvmDlltool && !msvcLibExe) {
    throw new Error(
      `[ERROR] Missing llvm-dlltool (or MSVC lib.exe) needed to generate ${basename(outLibPath)}.\n` +
        (process.platform === "win32"
          ? "Install Visual Studio C++ Build Tools or LLVM (`winget install LLVM.LLVM`)."
          : "On Arch Linux: sudo pacman -S --needed llvm lld clang")
    );
  }

  const tempDefDir = mkdtempSync(resolve(tmpdir(), "nira-def-"));
  const tempDefPath = resolve(tempDefDir, `${basename(outLibPath, ".lib")}.def`);

  try {
    const dllBaseName = basename(dllPath);
    const content = prepareDefContent(dllBaseName, defPath, dllPath);
    writeFileSync(tempDefPath, content, "utf8");

    if (useLlvmDlltool) {
      const result = spawnSync(
        "llvm-dlltool",
        ["-m", targetArchInfo.dlltoolMachine, "-d", tempDefPath, "-l", outLibPath],
        {
          cwd: projectRoot,
          stdio: "inherit",
          env: process.env,
        }
      );
      if (result.status !== 0 || !existsSync(outLibPath)) {
        throw new Error(`[ERROR] llvm-dlltool failed to generate ${basename(outLibPath)}`);
      }
    } else {
      const result = spawnSync(
        msvcLibExe,
        [
          "/NOLOGO",
          `/MACHINE:${targetArchInfo.msvcMachine}`,
          `/DEF:${tempDefPath}`,
          `/OUT:${outLibPath}`,
        ],
        {
          cwd: projectRoot,
          stdio: "inherit",
          env: process.env,
        }
      );
      rmSync(outLibPath.replace(/\.lib$/i, ".exp"), { force: true });
      if (result.status !== 0 || !existsSync(outLibPath)) {
        throw new Error(`[ERROR] MSVC lib.exe failed to generate ${basename(outLibPath)}`);
      }
    }
    console.log(`[INFO] Generated MSVC import library: ${basename(outLibPath)} -> ${dllBaseName}`);
  } finally {
    rmSync(tempDefDir, { recursive: true, force: true });
  }
}

function hasFfmpegImportLib(outputDir, name) {
  const candidates = [`${name}.lib`, `lib${name}.dll.a`, `${name}.dll.a`];
  return Boolean(findExistingFile(outputDir, candidates));
}

function ensureWindowsImportLibraries(outputDir, defFiles) {
  const requireMsvcLibs = process.platform !== "win32" || resolvedTargetTriple.endsWith("-msvc");
  const canGenerateMsvcLibs =
    hasCommand("llvm-dlltool", ["--version"]) || Boolean(findMsvcTool("lib.exe"));

  // 1. mpv import library
  const existingMpvMsvc = findExistingFile(outputDir, msvcMpvLibraryCandidates);
  const existingMpvGnu = findExistingFile(outputDir, gnuMpvLibraryCandidates);

  if (!existingMpvMsvc) {
    if (requireMsvcLibs || canGenerateMsvcLibs) {
      const mpvDll = findDllByPatterns(outputDir, [
        /^libmpv-2\.dll$/i,
        /^mpv-2\.dll$/i,
        /^libmpv\.dll$/i,
        /^mpv\.dll$/i,
        /^.*mpv.*\.dll$/i,
      ]);
      if (!mpvDll) {
        throw new Error("[ERROR] Cannot find mpv DLL to generate MSVC import library.");
      }
      const mpvStem = basename(mpvDll, ".dll");
      const outMpvLib = resolve(outputDir, "mpv.lib");
      const mpvDef = findMatchingDefFile(defFiles, [
        `${mpvStem}.def`,
        "mpv.def",
        "libmpv.def",
        "libmpv-2.def",
        "mpv-2.def",
      ]);
      generateMsvcImportLib(mpvDll, outMpvLib, mpvDef);
    } else if (!existingMpvGnu) {
      throw new Error(
        "[ERROR] Missing Windows import library (.lib/.dll.a). Provide mpv.lib or libmpv.dll.a together with mpv DLLs."
      );
    }
  }

  // 2. FFmpeg import libraries expected by src-tauri/build.rs
  for (const name of ffmpegLibraries) {
    const msvcLibPath = resolve(outputDir, `${name}.lib`);
    if (existsSync(msvcLibPath)) {
      continue;
    }

    const hasAnyImport = hasFfmpegImportLib(outputDir, name);
    if (!requireMsvcLibs && hasAnyImport) {
      continue;
    }

    const dllPath = findDllByPatterns(outputDir, [
      new RegExp(`^${name}-\\d+\\.dll$`, "i"),
      new RegExp(`^lib${name}-\\d+\\.dll$`, "i"),
      new RegExp(`^${name}\\.dll$`, "i"),
      new RegExp(`^lib${name}\\.dll$`, "i"),
      new RegExp(`^(?:lib)?${name}.*\\.dll$`, "i"),
    ]);

    if (dllPath && (requireMsvcLibs || canGenerateMsvcLibs || !hasAnyImport)) {
      const dllStem = basename(dllPath, ".dll");
      const matchingDef = findMatchingDefFile(defFiles, [
        `${dllStem}.def`,
        `${name}.def`,
        `lib${name}.def`,
      ]);
      generateMsvcImportLib(dllPath, msvcLibPath, matchingDef);
      continue;
    }

    if (!hasAnyImport) {
      throw new Error(
        `[ERROR] Missing FFmpeg library '${name}' (${name}.lib / ${name}-*.dll) under: ${outputDir}\n` +
          `Nira links FFmpeg libraries (${ffmpegLibraries.join(", ")}) directly on Windows.\n` +
          `Ensure your Windows mpv/FFmpeg bundle includes FFmpeg DLLs (e.g. avformat-*.dll, avcodec-*.dll, avutil-*.dll, swscale-*.dll).`
      );
    }
  }
}

function copyArtifactsToRuntimeDir(sourceDir, outputDir) {
  mkdirSync(outputDir, { recursive: true });

  const sourceReal = realpathSync(sourceDir);
  const outputReal = realpathSync(outputDir);
  const useStaging = sourceReal === outputReal;
  const stagingDir = useStaging ? mkdtempSync(resolve(tmpdir(), "nira-mpv-stage-")) : "";
  const effectiveSource = useStaging ? stagingDir : sourceDir;

  try {
    const allSourceFiles = listFilesRecursive(sourceDir);
    const sourceArtifacts = allSourceFiles.filter(isRuntimeArtifact);
    const sourceDefFiles = allSourceFiles.filter((filePath) =>
      basename(filePath).toLowerCase().endsWith(".def")
    );

    if (sourceArtifacts.length === 0) {
      throw new Error("[ERROR] Runtime bundle has no DLL/LIB artifacts.");
    }

    if (useStaging) {
      for (const sourcePath of [...sourceArtifacts, ...sourceDefFiles]) {
        copyFileSync(sourcePath, resolve(stagingDir, basename(sourcePath)));
      }
    }

    const effectiveFiles = listFilesRecursive(effectiveSource);
    const artifacts = effectiveFiles.filter(isRuntimeArtifact);
    const defFiles = effectiveFiles.filter((filePath) =>
      basename(filePath).toLowerCase().endsWith(".def")
    );
    ensureHasMpvDll(artifacts);

    const existing = readdirSync(outputDir, { withFileTypes: true });
    for (const entry of existing) {
      if (!entry.isFile()) continue;
      const lower = entry.name.toLowerCase();
      if (lower.endsWith(".dll") || lower.endsWith(".lib") || lower.endsWith(".dll.a")) {
        rmSync(resolve(outputDir, entry.name));
      }
    }

    const seenNames = new Set();
    let copied = 0;
    for (const sourcePath of artifacts) {
      const targetName = normalizeArtifactFilename(basename(sourcePath));
      const dedupeKey = targetName.toLowerCase();
      if (seenNames.has(dedupeKey)) {
        console.warn(`[WARN] Duplicate runtime artifact ignored: ${targetName}`);
        continue;
      }
      seenNames.add(dedupeKey);
      copyFileSync(sourcePath, resolve(outputDir, targetName));
      copied += 1;
    }

    if (copied === 0) {
      throw new Error("[ERROR] No runtime artifacts copied.");
    }

    ensureWindowsImportLibraries(outputDir, defFiles);
    console.log(`[INFO] Installed runtime artifacts: ${copied} -> ${outputDir}`);
  } finally {
    if (stagingDir) {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  }
}

function hasAllFfmpegDlls(searchDir) {
  const files = listFilesRecursive(searchDir)
    .map((filePath) => basename(filePath).toLowerCase())
    .filter((name) => name.endsWith(".dll"));

  return ffmpegLibraries.every((libName) =>
    files.some((fileName) => new RegExp(`^(?:lib)?${libName}(?:-\\d+)?\\.dll$`, "i").test(fileName))
  );
}

async function resolveDefaultMpvReleaseAssetUrl() {
  const releaseRepo = process.env.MPV_RELEASE_REPO || "";
  const releaseTag = process.env.MPV_RELEASE_TAG || "";
  const reposToTry = releaseRepo ? [releaseRepo] : defaultMpvReleaseRepos;
  const failures = [];

  for (const repo of reposToTry) {
    const releaseApiUrl = releaseTag
      ? `https://api.github.com/repos/${repo}/releases/tags/${releaseTag}`
      : `https://api.github.com/repos/${repo}/releases/latest`;
    console.log(
      `[INFO] Resolving latest Windows libmpv asset from ${repo}${releaseTag ? `@${releaseTag}` : ""}...`
    );
    try {
      const releaseJson = await fetchReleaseJson(releaseApiUrl);
      const url = selectAssetUrl(releaseJson, "");
      if (url) {
        return url;
      }
      failures.push(`${repo}: no matching Windows ${targetArchInfo.name} asset`);
    } catch (error) {
      failures.push(`${repo}: ${error.message || String(error)}`);
    }
  }

  throw new Error(
    `[ERROR] Could not resolve Windows libmpv release asset.\n${failures.map((f) => `  - ${f}`).join("\n")}\n` +
      "You can also pass a local bundle or override via MPV_RELEASE_ASSET_URL=<url>."
  );
}

async function resolveDefaultFfmpegReleaseAssetUrl() {
  const explicitUrl = process.env.FFMPEG_RELEASE_ASSET_URL || "";
  if (explicitUrl) {
    return explicitUrl;
  }

  const releaseRepo = process.env.FFMPEG_RELEASE_REPO || defaultFfmpegReleaseRepo;
  const releaseTag = process.env.FFMPEG_RELEASE_TAG || "latest";
  const releaseApiUrl =
    releaseTag === "latest"
      ? `https://api.github.com/repos/${releaseRepo}/releases/tags/latest`
      : `https://api.github.com/repos/${releaseRepo}/releases/tags/${releaseTag}`;

  console.log(`[INFO] Resolving latest Windows FFmpeg 8 shared asset from ${releaseRepo}@${releaseTag}...`);
  try {
    const releaseJson = await fetchReleaseJson(releaseApiUrl);
    return selectFfmpegAssetUrl(releaseJson);
  } catch (error) {
    if (releaseTag === "latest") {
      const fallbackApiUrl = `https://api.github.com/repos/${releaseRepo}/releases/latest`;
      const releaseJson = await fetchReleaseJson(fallbackApiUrl);
      return selectFfmpegAssetUrl(releaseJson);
    }
    throw error;
  }
}

async function fetchAndExtractFfmpegInto(extractDir, tmpRoot) {
  const ffmpegUrl = await resolveDefaultFfmpegReleaseAssetUrl();
  const ffmpegAssetName = basename(ffmpegUrl.split("?")[0]);
  const ffmpegAssetFile = resolve(tmpRoot, ffmpegAssetName);
  const ffmpegExtractDir = resolve(extractDir, "ffmpeg");
  mkdirSync(ffmpegExtractDir, { recursive: true });

  console.log(`[INFO] Downloading FFmpeg asset: ${ffmpegAssetName}`);
  await downloadAsset(ffmpegUrl, ffmpegAssetFile);

  console.log("[INFO] Extracting FFmpeg asset...");
  extractAsset(ffmpegAssetFile, ffmpegExtractDir);
}

async function ensureFfmpegPresentAndInstall(sourceDir, outputDir) {
  if (hasAllFfmpegDlls(sourceDir) || process.env.MPV_SKIP_FFMPEG_FETCH === "1") {
    copyArtifactsToRuntimeDir(sourceDir, outputDir);
    return;
  }

  const tmpRoot = mkdtempSync(resolve(tmpdir(), "nira-ffmpeg-win-"));
  const combinedDir = resolve(tmpRoot, "combined");
  mkdirSync(combinedDir, { recursive: true });

  try {
    console.log(
      "[INFO] Standalone FFmpeg DLLs not found in mpv bundle; downloading latest Windows FFmpeg 8 shared build..."
    );
    await fetchAndExtractFfmpegInto(combinedDir, tmpRoot);

    const existingArtifacts = listFilesRecursive(sourceDir).filter((filePath) => {
      const lower = basename(filePath).toLowerCase();
      return isRuntimeArtifact(filePath) || lower.endsWith(".def");
    });
    const mpvSubDir = resolve(combinedDir, "mpv");
    mkdirSync(mpvSubDir, { recursive: true });
    for (const filePath of existingArtifacts) {
      copyFileSync(filePath, resolve(mpvSubDir, basename(filePath)));
    }

    copyArtifactsToRuntimeDir(combinedDir, outputDir);
  } finally {
    rmSync(tmpRoot, { recursive: true, force: true });
  }
}

async function installFromLocalBundle(outputDir) {
  const localBundlePath = process.env.MPV_LOCAL_BUNDLE_DIR || "";
  if (!localBundlePath) {
    throw new Error("[ERROR] MPV_LOCAL_BUNDLE_DIR is empty.");
  }
  if (!existsSync(localBundlePath)) {
    throw new Error(`[ERROR] Local mpv bundle does not exist: ${localBundlePath}`);
  }

  const stat = statSync(localBundlePath);
  if (stat.isDirectory()) {
    console.log(`[INFO] Using local mpv bundle directory: ${localBundlePath}`);
    await ensureFfmpegPresentAndInstall(localBundlePath, outputDir);
    return;
  }

  if (stat.isFile()) {
    const tmpRoot = mkdtempSync(resolve(tmpdir(), "nira-mpv-local-"));
    const extractDir = resolve(tmpRoot, "extract");
    mkdirSync(extractDir, { recursive: true });
    try {
      console.log(`[INFO] Extracting local mpv bundle archive: ${localBundlePath}`);
      extractAsset(localBundlePath, extractDir);
      await ensureFfmpegPresentAndInstall(extractDir, outputDir);
    } finally {
      rmSync(tmpRoot, { recursive: true, force: true });
    }
    return;
  }

  throw new Error(`[ERROR] Unsupported local mpv bundle path: ${localBundlePath}`);
}

function findLinkedLocalBundle() {
  const nodeModulesDir = resolve(projectRoot, "node_modules");
  if (!existsSync(nodeModulesDir)) return "";

  const candidates = readdirSync(nodeModulesDir, { withFileTypes: true })
    .filter((entry) => entry.name.toLowerCase().startsWith("libmpv-win"))
    .map((entry) => resolve(nodeModulesDir, entry.name))
    .filter((candidate) => {
      try {
        if (!statSync(candidate).isDirectory()) return false;
        const files = listFilesRecursive(candidate);
        return files.some(
          (filePath) =>
            /\.dll$/i.test(filePath) &&
            /(?:^|[\\/])(?:lib)?mpv[^\\/]*\.dll$/i.test(filePath)
        );
      } catch {
        return false;
      }
    })
    .sort((a, b) => a.localeCompare(b));

  return candidates[0] || "";
}

async function installFromRelease(outputDir) {
  const explicitAssetUrl = process.env.MPV_RELEASE_ASSET_URL || "";
  const assetUrl = explicitAssetUrl || (await resolveDefaultMpvReleaseAssetUrl());

  const tmpRoot = mkdtempSync(resolve(tmpdir(), "nira-mpv-"));
  const extractDir = resolve(tmpRoot, "extract");
  const mpvExtractDir = resolve(extractDir, "mpv");
  mkdirSync(mpvExtractDir, { recursive: true });

  try {
    const assetName = basename(assetUrl.split("?")[0]);
    const assetFile = resolve(tmpRoot, assetName);

    console.log(`[INFO] Downloading libmpv asset: ${assetName}`);
    await downloadAsset(assetUrl, assetFile);

    console.log("[INFO] Extracting libmpv asset...");
    extractAsset(assetFile, mpvExtractDir);

    if (!hasAllFfmpegDlls(mpvExtractDir) && process.env.MPV_SKIP_FFMPEG_FETCH !== "1") {
      await fetchAndExtractFfmpegInto(extractDir, tmpRoot);
    }

    console.log(`[INFO] Installing runtime artifacts to: ${outputDir}`);
    copyArtifactsToRuntimeDir(extractDir, outputDir);
  } finally {
    rmSync(tmpRoot, { recursive: true, force: true });
  }
}

function syncRuntimeManifest() {
  if (!existsSync(syncScript)) {
    console.error(`[ERROR] Missing script: ${syncScript}`);
    process.exit(1);
  }
  runOrExit(
    process.execPath,
    [syncScript, "--platform", "win32", "--target", resolvedTargetTriple],
    "[ERROR] Failed to sync runtime manifest for win32."
  );
}

async function main() {
  mkdirSync(runtimeDir, { recursive: true });

  if (!process.env.MPV_LOCAL_BUNDLE_DIR) {
    const linkedBundle = findLinkedLocalBundle();
    if (linkedBundle) {
      process.env.MPV_LOCAL_BUNDLE_DIR = linkedBundle;
      console.log(`[INFO] Using linked local mpv bundle: ${linkedBundle}`);
    }
  }

  if (process.env.MPV_LOCAL_BUNDLE_DIR) {
    await installFromLocalBundle(runtimeDir);
  } else {
    await installFromRelease(runtimeDir);
  }

  syncRuntimeManifest();
  console.log(`[INFO] Windows runtime setup completed (${resolvedTargetTriple}): ${runtimeDir}`);
}

main().catch((error) => {
  console.error(error.message || String(error));
  process.exit(1);
});
