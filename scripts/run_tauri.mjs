#!/usr/bin/env node
import {
  accessSync,
  chmodSync,
  constants,
  existsSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import { delimiter, dirname, resolve } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);
const syncScript = resolve(scriptDir, "sync_runtime_libs.mjs");
const applyScript = resolve(scriptDir, "apply_runtime_libs.mjs");
const tauriRuntimeMacConfigPath = resolve(projectRoot, "src-tauri", "tauri.runtime.macos.json");
const tauriRuntimeLinuxConfigPath = resolve(
    projectRoot,
    "src-tauri",
    "tauri.runtime.linux.json"
);
const tauriSystemMpvLinuxConfigPath = resolve(
    projectRoot,
    "src-tauri",
    "tauri.system-mpv.linux.json"
);
const runtimeLibsDir = resolve(projectRoot, "src-tauri", "libs");
const mpvRuntimeLibsDir = resolve(runtimeLibsDir, "mpv");
const devFrameworksDir = resolve(projectRoot, "src-tauri", "target", "Frameworks");
const devVulkanIcdPath = resolve(
    projectRoot,
    "src-tauri",
    "target",
    "Frameworks",
    "vulkan",
    "icd.d",
    "MoltenVK_icd.json"
);
const libsVulkanIcdPath = resolve(projectRoot, "src-tauri", "libs", "mpv", "MoltenVK_icd.json");

const rawArgs = process.argv.slice(2);
if (rawArgs[0] === "--") {
  rawArgs.shift();
}
const checkEnvOnly = rawArgs.includes("--check-env");
const tauriArgs = rawArgs.filter((arg) => arg !== "--check-env");
const tauriSubcommand = tauriArgs.find((arg) => arg === "dev" || arg === "build") ?? "";
const isDevOrBuild = tauriSubcommand === "dev" || tauriSubcommand === "build";
const isDev = tauriSubcommand === "dev";
const skipApplyRuntimeLibs = process.env.NIRA_SKIP_APPLY_RUNTIME_LIBS === "1";

function readArgValue(args, flags) {
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (flags.includes(arg)) {
      return args[i + 1] ?? "";
    }
    for (const flag of flags) {
      if (arg.startsWith(`${flag}=`)) {
        return arg.slice(flag.length + 1);
      }
    }
  }
  return "";
}

function hasFlag(args, flags) {
  return args.some((arg) => {
    if (flags.includes(arg)) return true;
    return flags.some((flag) => arg.startsWith(`${flag}=`));
  });
}

function platformFromTargetTriple(triple) {
  const lower = String(triple || "").toLowerCase();
  if (!lower) return "";
  if (lower.includes("windows")) return "win32";
  if (lower.includes("apple-darwin")) return "darwin";
  if (lower.includes("android")) return "android";
  if (lower.includes("linux")) return "linux";
  return "";
}

function defaultWindowsTripleForHost() {
  if (process.arch === "arm64") return "aarch64-pc-windows-msvc";
  if (process.arch === "ia32") return "i686-pc-windows-msvc";
  return "x86_64-pc-windows-msvc";
}

const explicitTargetTriple = readArgValue(tauriArgs, ["--target", "-t"]);
const targetTriple = explicitTargetTriple || process.env.CARGO_BUILD_TARGET || "";
const targetPlatform = platformFromTargetTriple(targetTriple) || process.platform;
const resolvedWindowsTriple =
    targetPlatform === "win32" ? targetTriple || defaultWindowsTripleForHost() : "";
const isCrossCompilingWindows = targetPlatform === "win32" && process.platform !== "win32";
const isMsvcWindowsTarget =
    targetPlatform === "win32" &&
    (!resolvedWindowsTriple || resolvedWindowsTriple.endsWith("-msvc"));

function isNsisBundleRequested() {
  if (targetPlatform !== "win32") return false;
  if (checkEnvOnly) return true;
  if (tauriSubcommand !== "build") return false;
  if (tauriArgs.includes("--no-bundle")) return false;

  const bundlesArg = readArgValue(tauriArgs, ["--bundles", "-b"]);
  if (!bundlesArg) return true;
  const parts = bundlesArg
      .split(",")
      .map((item) => item.trim().toLowerCase())
      .filter(Boolean);
  return parts.includes("nsis") || parts.includes("all");
}

function findExecutableOnPath(command, envObj = process.env) {
  const pathKey =
      Object.keys(envObj).find((k) => k.toLowerCase() === "path") ?? "PATH";
  const pathEntries = (envObj[pathKey] || "").split(delimiter).filter(Boolean);
  const exts =
      process.platform === "win32"
          ? (envObj.PATHEXT || ".EXE;.CMD;.BAT;.COM").split(";").filter(Boolean)
          : [""];

  for (const dir of pathEntries) {
    for (const ext of exts) {
      const candidate = resolve(dir, `${command}${ext}`);
      if (!existsSync(candidate)) continue;
      if (process.platform === "win32") return candidate;
      try {
        accessSync(candidate, constants.X_OK);
        return candidate;
      } catch {
        // Ignore non-executable file and keep scanning PATH.
      }
    }
  }
  return "";
}

function runNodeScript(commandArgs) {
  return spawnSync(process.execPath, commandArgs, {
    cwd: projectRoot,
    stdio: "inherit",
  });
}

function runNodeScriptOrExit(commandArgs) {
  const result = runNodeScript(commandArgs);
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}

function hasExecutableOnPath(command, probeArgs = ["--version"]) {
  if (!findExecutableOnPath(command)) {
    return false;
  }
  const result = spawnSync(command, probeArgs, {
    cwd: projectRoot,
    stdio: "ignore",
    env: process.env,
  });
  return result.status === 0;
}

function hasCargoSubcommand(subcommand) {
  if (!findExecutableOnPath("cargo")) {
    return false;
  }
  const result = spawnSync("cargo", [subcommand, "--version"], {
    cwd: projectRoot,
    stdio: "ignore",
    env: process.env,
  });
  return result.status === 0;
}

function isRustupTargetInstalled(triple) {
  if (!findExecutableOnPath("rustup")) {
    return { checked: false, installed: false };
  }
  const result = spawnSync("rustup", ["target", "list", "--installed"], {
    cwd: projectRoot,
    encoding: "utf8",
    env: process.env,
  });
  if (result.status !== 0) {
    return { checked: false, installed: false };
  }
  const installedTargets = (result.stdout || "")
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
  return { checked: true, installed: installedTargets.includes(triple) };
}

function probeMakensisConfig() {
  const makensisPath = findExecutableOnPath("makensis");
  if (!makensisPath) {
    return {
      found: false,
      path: "",
      needsX86TargetOverride: false,
      supportsX86Unicode: false,
    };
  }

  const hdr = spawnSync(makensisPath, ["-HDRINFO"], {
    cwd: projectRoot,
    encoding: "utf8",
    env: process.env,
  });
  const hdrText = `${hdr.stdout || ""}\n${hdr.stderr || ""}`;
  const defaultsToAmd64 = /NSIS_CPU=amd64/i.test(hdrText);

  let supportsX86Unicode = true;
  if (defaultsToAmd64) {
    const x86Probe = spawnSync(makensisPath, ["-X", "Target x86-unicode", "-HDRINFO"], {
      cwd: projectRoot,
      encoding: "utf8",
      env: process.env,
    });
    supportsX86Unicode = x86Probe.status === 0;
  }

  return {
    found: true,
    path: makensisPath,
    needsX86TargetOverride: defaultsToAmd64,
    supportsX86Unicode,
  };
}

function shellSingleQuote(value) {
  return `'${String(value).replace(/'/g, "'\\''")}'`;
}

function createMakensisWrapperDir(realMakensisPath) {
  const wrapperDir = mkdtempSync(resolve(tmpdir(), "nira-nsis-shim-"));
  const wrapperPath = resolve(wrapperDir, "makensis");
  const scriptContent = [
    "#!/bin/sh",
    `exec ${shellSingleQuote(realMakensisPath)} -X "Target x86-unicode" "$@"`,
    "",
  ].join("\n");
  writeFileSync(wrapperPath, scriptContent, "utf8");
  chmodSync(wrapperPath, 0o755);
  return wrapperDir;
}

function inspectWindowsRuntimeLibs() {
  if (!existsSync(mpvRuntimeLibsDir)) {
    return { ok: false, reason: `Missing ${mpvRuntimeLibsDir}` };
  }
  const mpvLibs = ["mpv.lib", "mpv-2.lib", "libmpv.lib", "libmpv-2.lib"];
  const hasMpvLib = mpvLibs.some((name) => existsSync(resolve(mpvRuntimeLibsDir, name)));
  const missingFfmpeg = ["avformat", "avcodec", "avutil", "swscale"].filter(
      (name) => !existsSync(resolve(mpvRuntimeLibsDir, `${name}.lib`))
  );
  if (!hasMpvLib || missingFfmpeg.length > 0) {
    const missing = [
      ...(hasMpvLib ? [] : ["mpv.lib"]),
      ...missingFfmpeg.map((name) => `${name}.lib`),
    ];
    return {
      ok: false,
      reason: `Missing MSVC import libraries under ${mpvRuntimeLibsDir}: ${missing.join(", ")}`,
    };
  }
  return { ok: true, reason: "" };
}

function runWindowsCrossPreflight({ checkOnly = false } = {}) {
  const errors = [];
  const infos = [];
  const wantsNsis = isNsisBundleRequested();
  let makensisProbe = null;

  if (!hasExecutableOnPath("cargo")) {
    errors.push("Missing `cargo` on PATH (install Rust via https://rustup.rs/).");
  } else {
    infos.push("cargo: OK");
  }

  const rustupStatus = isRustupTargetInstalled(resolvedWindowsTriple);
  if (!rustupStatus.checked) {
    errors.push(
        `Cannot verify Rust target '${resolvedWindowsTriple}' (missing \`rustup\`). Run: rustup target add ${resolvedWindowsTriple}`
    );
  } else if (!rustupStatus.installed) {
    errors.push(
        `Missing Rust target '${resolvedWindowsTriple}'. Install with: rustup target add ${resolvedWindowsTriple}`
    );
  } else {
    infos.push(`rustup target (${resolvedWindowsTriple}): OK`);
  }

  if (isMsvcWindowsTarget) {
    if (!hasCargoSubcommand("xwin") && !findExecutableOnPath("cargo-xwin")) {
      errors.push(
          "Missing `cargo-xwin` for MSVC cross-compilation. Install with: cargo install --locked cargo-xwin"
      );
    } else {
      infos.push("cargo-xwin: OK");
    }

    for (const llvmTool of ["clang", "lld-link", "llvm-rc", "llvm-dlltool", "llvm-readobj"]) {
      if (!findExecutableOnPath(llvmTool)) {
        errors.push(
            `Missing \`${llvmTool}\` (install on Arch Linux: sudo pacman -S --needed clang lld llvm)`
        );
      } else {
        infos.push(`${llvmTool}: OK`);
      }
    }
  }

  if (wantsNsis) {
    makensisProbe = probeMakensisConfig();
    if (!makensisProbe.found) {
      errors.push("Missing `makensis` for NSIS installer bundling (Arch Linux: sudo pacman -S --needed nsis).");
    } else if (makensisProbe.needsX86TargetOverride && !makensisProbe.supportsX86Unicode) {
      errors.push(
          "Arch `makensis` defaults to NSIS_CPU=amd64 and `Target x86-unicode` is unavailable; check your `nsis` package."
      );
    } else if (makensisProbe.needsX86TargetOverride) {
      infos.push(
          `makensis (${makensisProbe.path}): defaults to amd64; Target x86-unicode shim enabled`
      );
    } else {
      infos.push(`makensis (${makensisProbe.path}): OK`);
    }
  }

  if (checkOnly) {
    const runtimeCheck = inspectWindowsRuntimeLibs();
    if (!runtimeCheck.ok) {
      errors.push(
          `${runtimeCheck.reason}. Prepare Windows runtime libs with: pnpm setup:libs:win`
      );
    } else {
      const syncResult = runNodeScript([
        syncScript,
        "--platform",
        "win32",
        "--target",
        resolvedWindowsTriple,
        "--check",
      ]);
      if (syncResult.status !== 0) {
        errors.push(
            `Windows runtime manifest out of sync. Run: node ./scripts/sync_runtime_libs.mjs --platform win32 --target ${resolvedWindowsTriple}`
        );
      } else {
        infos.push(`Windows runtime libs (${resolvedWindowsTriple}): OK`);
      }
    }

    for (const line of infos) {
      console.log(`[OK] ${line}`);
    }
    if (errors.length > 0) {
      console.error("\n[ERROR] Windows cross-compilation preflight failed:");
      for (const err of errors) {
        console.error(`  - ${err}`);
      }
      console.error("\nArch Linux setup summary:");
      console.error("  1. sudo pacman -S --needed clang lld llvm nsis unzip 7zip");
      console.error(`  2. rustup target add ${resolvedWindowsTriple}`);
      console.error("  3. cargo install --locked cargo-xwin");
      console.error("  4. pnpm setup:libs:win");
      process.exit(1);
    }
    console.log(`\n[INFO] Windows cross-compilation environment ready (${resolvedWindowsTriple}).`);
    process.exit(0);
  }

  if (errors.length > 0) {
    console.error("[ERROR] Windows cross-compilation preflight failed:");
    for (const err of errors) {
      console.error(`[ERROR]   - ${err}`);
    }
    console.error("[ERROR] Arch Linux prerequisites:");
    console.error("[ERROR]   sudo pacman -S --needed clang lld llvm nsis unzip 7zip");
    console.error(`[ERROR]   rustup target add ${resolvedWindowsTriple}`);
    console.error("[ERROR]   cargo install --locked cargo-xwin");
    process.exit(1);
  }

  return makensisProbe;
}

if (checkEnvOnly) {
  if (targetPlatform === "win32" && process.platform !== "win32") {
    runWindowsCrossPreflight({ checkOnly: true });
  } else {
    if (!hasExecutableOnPath("cargo")) {
      console.error("[ERROR] Missing required command: cargo");
      process.exit(1);
    }
    console.log(`[OK] Native environment check passed (${targetPlatform}).`);
    process.exit(0);
  }
}

function hasUserConfigArg(args) {
  return hasFlag(args, ["-c", "--config"]);
}

let makensisProbeResult = null;
if (isCrossCompilingWindows && isDevOrBuild) {
  makensisProbeResult = runWindowsCrossPreflight({ checkOnly: false });
}

function hasBundledLinuxRuntimeLibs(dir) {
  if (!existsSync(dir)) return false;
  return ["libmpv.so", "libmpv.so.2", "libmpv.so.1"].some((name) =>
      existsSync(resolve(dir, name))
  );
}

const useSystemMpv =
    process.env.NIRA_USE_SYSTEM_MPV === "1" ||
    (targetPlatform === "linux" &&
        process.platform === "linux" &&
        !hasBundledLinuxRuntimeLibs(mpvRuntimeLibsDir));

if (isDevOrBuild) {
  if (!hasExecutableOnPath("cargo")) {
    console.error("[ERROR] Missing required command: cargo");
    console.error("[ERROR] Install Rust toolchain and ensure cargo is in PATH.");
    console.error("[ERROR] Recommended: https://rustup.rs/");
    process.exit(1);
  }

  if (useSystemMpv) {
    console.log("[INFO] Using system libmpv (skipping bundled runtime lib sync/apply)");
  } else if (targetPlatform === "darwin") {
    runNodeScriptOrExit([syncScript, "--platform", "darwin", "--check"]);
  } else if (targetPlatform === "linux" || targetPlatform === "win32") {
    if (targetPlatform === "win32" && !existsSync(mpvRuntimeLibsDir)) {
      console.error(`[ERROR] Missing Windows runtime libs directory: ${mpvRuntimeLibsDir}`);
      console.error("[ERROR] Run: pnpm setup:libs:win");
      process.exit(1);
    }

    if (targetPlatform === "linux" && !existsSync(tauriRuntimeLinuxConfigPath)) {
      runNodeScriptOrExit([syncScript, "--platform", "linux"]);
    }

    const syncArgs = [syncScript, "--platform", targetPlatform, "--check"];
    if (resolvedWindowsTriple || targetTriple) {
      syncArgs.push("--target", resolvedWindowsTriple || targetTriple);
    }
    runNodeScriptOrExit(syncArgs);

    if (!skipApplyRuntimeLibs) {
      if (tauriSubcommand === "dev") {
        const applyArgs = [
          applyScript,
          "--platform",
          targetPlatform,
          "--mode",
          "dev",
          "--profile",
          "debug",
        ];
        if (resolvedWindowsTriple || targetTriple) {
          applyArgs.push("--target", resolvedWindowsTriple || targetTriple);
        }
        runNodeScriptOrExit(applyArgs);
      } else if (tauriSubcommand === "build") {
        const profile = tauriArgs.includes("--debug") ? "debug" : "release";
        const applyArgs = [
          applyScript,
          "--platform",
          targetPlatform,
          "--mode",
          "bundle",
          "--profile",
          profile,
        ];
        if (resolvedWindowsTriple || targetTriple) {
          applyArgs.push("--target", resolvedWindowsTriple || targetTriple);
        }
        runNodeScriptOrExit(applyArgs);
      }
    } else {
      console.log("[INFO] Skip apply_runtime_libs because NIRA_SKIP_APPLY_RUNTIME_LIBS=1");
    }
  }
}

if (
    isDevOrBuild &&
    targetPlatform === "darwin" &&
    process.platform === "darwin" &&
    !useSystemMpv &&
    !hasUserConfigArg(tauriArgs)
) {
  if (!existsSync(tauriRuntimeMacConfigPath)) {
    console.error(`[ERROR] Missing macOS runtime config: ${tauriRuntimeMacConfigPath}`);
    console.error("[ERROR] Run: pnpm setup:libs");
    process.exit(1);
  }
  tauriArgs.push("--config", tauriRuntimeMacConfigPath);
} else if (
    tauriSubcommand === "build" &&
    targetPlatform === "linux" &&
    process.platform === "linux" &&
    !hasUserConfigArg(tauriArgs)
) {
  if (useSystemMpv && existsSync(tauriSystemMpvLinuxConfigPath)) {
    tauriArgs.push("--config", tauriSystemMpvLinuxConfigPath);
  } else if (!useSystemMpv) {
    if (!existsSync(tauriRuntimeLinuxConfigPath)) {
      console.error(`[ERROR] Missing Linux runtime config: ${tauriRuntimeLinuxConfigPath}`);
      console.error("[ERROR] Run: pnpm sync:runtime:linux");
      process.exit(1);
    }
    tauriArgs.push("--config", tauriRuntimeLinuxConfigPath);
  }
}

if (isCrossCompilingWindows && tauriSubcommand === "build") {
  if (!hasFlag(tauriArgs, ["--target", "-t"]) && resolvedWindowsTriple) {
    tauriArgs.push("--target", resolvedWindowsTriple);
  }
  if (isMsvcWindowsTarget && !hasFlag(tauriArgs, ["--runner", "-r"])) {
    tauriArgs.push("--runner", "cargo-xwin");
  }
}

const tauriCmd = "tauri";
const childEnv = { ...process.env };

function resolveEnvKey(envKey) {
  if (process.platform !== "win32") {
    return envKey;
  }
  const found = Object.keys(childEnv).find((key) => key.toLowerCase() === envKey.toLowerCase());
  return found ?? envKey;
}

function prependEnvPath(envKey, extraPaths) {
  const resolvedKey = resolveEnvKey(envKey);
  const existing = childEnv[resolvedKey] ?? "";
  const merged = [...extraPaths, ...existing.split(delimiter).filter(Boolean)];
  const deduped = [...new Set(merged)];
  childEnv[resolvedKey] = deduped.join(delimiter);

  if (process.platform === "win32" && resolvedKey.toLowerCase() === "path") {
    for (const key of Object.keys(childEnv)) {
      if (key !== resolvedKey && key.toLowerCase() === "path") {
        delete childEnv[key];
      }
    }
  }
}

let tempWrapperDir = "";
function cleanupTempWrapper() {
  if (!tempWrapperDir) return;
  try {
    rmSync(tempWrapperDir, { recursive: true, force: true });
  } catch {
    // Ignore cleanup errors on shutdown.
  }
  tempWrapperDir = "";
}

if (
    process.platform === "linux" &&
    isCrossCompilingWindows &&
    makensisProbeResult?.needsX86TargetOverride &&
    makensisProbeResult?.path
) {
  tempWrapperDir = createMakensisWrapperDir(makensisProbeResult.path);
  prependEnvPath("PATH", [tempWrapperDir]);
  console.log(
      "[INFO] Injected temporary `makensis -X \"Target x86-unicode\"` shim for Arch NSIS build."
  );
}

if (isDevOrBuild && existsSync(runtimeLibsDir)) {
  if (isDev && targetPlatform === "darwin" && process.platform === "darwin") {
    const extra = [runtimeLibsDir];
    if (existsSync(mpvRuntimeLibsDir)) {
      extra.push(mpvRuntimeLibsDir);
    }
    if (existsSync(devFrameworksDir)) {
      extra.push(devFrameworksDir);
    }
    prependEnvPath("DYLD_FALLBACK_LIBRARY_PATH", extra);

    const vulkanIcdCandidates = [];
    if (existsSync(devVulkanIcdPath)) {
      vulkanIcdCandidates.push(devVulkanIcdPath);
    }
    if (existsSync(libsVulkanIcdPath)) {
      vulkanIcdCandidates.push(libsVulkanIcdPath);
    }

    if (vulkanIcdCandidates.length > 0) {
      const dedupedIcdList = [...new Set(vulkanIcdCandidates)].join(delimiter);
      const vkDriverFiles = childEnv.VK_DRIVER_FILES;
      const vkIcdFilenames = childEnv.VK_ICD_FILENAMES;
      childEnv.VK_DRIVER_FILES = vkDriverFiles
          ? `${dedupedIcdList}${delimiter}${vkDriverFiles}`
          : dedupedIcdList;
      childEnv.VK_ICD_FILENAMES = vkIcdFilenames
          ? `${dedupedIcdList}${delimiter}${vkIcdFilenames}`
          : dedupedIcdList;
    }
  } else if (targetPlatform === "linux" && process.platform === "linux" && !useSystemMpv) {
    const profile = tauriSubcommand === "build" && !tauriArgs.includes("--debug") ? "release" : "debug";
    const profileDir = targetTriple
        ? resolve(projectRoot, "src-tauri", "target", targetTriple, profile)
        : resolve(projectRoot, "src-tauri", "target", profile);
    const extra = [profileDir, runtimeLibsDir];
    if (existsSync(mpvRuntimeLibsDir)) {
      extra.push(mpvRuntimeLibsDir);
    }
    prependEnvPath("LD_LIBRARY_PATH", extra);
  } else if (isDev && targetPlatform === "win32" && process.platform === "win32") {
    const extra = [runtimeLibsDir];
    if (existsSync(mpvRuntimeLibsDir)) {
      extra.push(mpvRuntimeLibsDir);
    }
    prependEnvPath("PATH", extra);
  }
}

for (const sig of ["SIGINT", "SIGTERM"]) {
  process.on(sig, () => {
    cleanupTempWrapper();
    process.exit(1);
  });
}

const child =
    process.platform === "win32"
        ? spawn("cmd.exe", ["/d", "/s", "/c", tauriCmd, ...tauriArgs], {
          env: childEnv,
          stdio: "inherit",
        })
        : spawn(tauriCmd, tauriArgs, {
          env: childEnv,
          stdio: "inherit",
        });

child.on("error", (error) => {
  cleanupTempWrapper();
  console.error(`[ERROR] Failed to run ${tauriCmd}: ${error.message}`);
  process.exit(1);
});

child.on("exit", (code, signal) => {
  cleanupTempWrapper();
  if (signal) {
    process.kill(process.pid, signal);
    return;
  }

  process.exit(code ?? 1);
});
