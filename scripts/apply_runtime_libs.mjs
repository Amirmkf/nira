#!/usr/bin/env node
import {
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readlinkSync,
  rmSync,
  symlinkSync,
} from "node:fs";
import { dirname, basename, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const filename = fileURLToPath(import.meta.url);
const scriptDir = dirname(filename);
const projectRoot = dirname(scriptDir);

const args = process.argv.slice(2);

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

function platformFromTargetTriple(targetTriple) {
  const lower = String(targetTriple || "").toLowerCase();
  if (!lower) return "";
  if (lower.includes("windows")) return "win32";
  if (lower.includes("apple-darwin")) return "darwin";
  if (lower.includes("android")) return "android";
  if (lower.includes("linux")) return "linux";
  return "";
}

const targetArg = readArgValue("--target");
const targetTriple = targetArg || process.env.CARGO_BUILD_TARGET || "";
const platformArg = readArgValue("--platform");
const platform = platformArg || platformFromTargetTriple(targetTriple) || process.platform;
const mode = readArgValue("--mode") || "dev";
const profile = readArgValue("--profile") || "debug";

if (!["linux", "win32"].includes(platform)) {
  console.log(`[INFO] apply_runtime_libs skipped for platform: ${platform}`);
  process.exit(0);
}

if (!["dev", "bundle"].includes(mode)) {
  console.error(`[ERROR] Unsupported mode: ${mode}`);
  process.exit(1);
}

if (!["debug", "release"].includes(profile)) {
  console.error(`[ERROR] Unsupported profile: ${profile}`);
  process.exit(1);
}

const manifestPath = resolve(projectRoot, "src-tauri", "libs", `runtime-libs.${platform}.json`);
if (!existsSync(manifestPath)) {
  console.error(`[ERROR] Runtime manifest not found: ${manifestPath}`);
  console.error(
      `[ERROR] Generate it with: node ./scripts/sync_runtime_libs.mjs --platform ${platform}${
          targetTriple ? ` --target ${targetTriple}` : ""
      }`
  );
  process.exit(1);
}

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const entries = Array.isArray(manifest.entries) ? manifest.entries : [];
if (entries.length === 0) {
  console.error(`[ERROR] Runtime manifest has no entries: ${manifestPath}`);
  process.exit(1);
}

const effectiveProfile = mode === "dev" ? "debug" : profile;
const destinationDir = targetTriple
    ? resolve(projectRoot, "src-tauri", "target", targetTriple, effectiveProfile)
    : resolve(projectRoot, "src-tauri", "target", effectiveProfile);

mkdirSync(destinationDir, { recursive: true });

let copied = 0;
for (const relativePath of entries) {
  const source = resolve(projectRoot, "src-tauri", relativePath);
  let stats;
  try {
    stats = lstatSync(source);
  } catch {
    console.error(`[ERROR] Missing runtime lib referenced in manifest: ${relativePath}`);
    process.exit(1);
  }

  const target = resolve(destinationDir, basename(relativePath));
  rmSync(target, { force: true });
  if (stats.isSymbolicLink()) {
    symlinkSync(readlinkSync(source), target);
  } else {
    copyFileSync(source, target);
  }
  copied += 1;
}

console.log(
    `[INFO] Applied runtime libs (${platform}, ${mode}, ${effectiveProfile}${
        targetTriple ? `, ${targetTriple}` : ""
    }): ${copied} -> ${destinationDir}`
);
