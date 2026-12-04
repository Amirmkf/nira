import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { readdir, readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = new Set(process.argv.slice(2));
const jsonOutput = args.has("--json");
const prodOnly = args.has("--production-only");

const walkFiles = async (relativeDir, extensions) => {
  const absDir = path.join(projectRoot, relativeDir);
  if (!existsSync(absDir)) return [];
  const entries = await readdir(absDir, { withFileTypes: true });
  const nested = await Promise.all(
    entries.map(async (entry) => {
      const relPath = path.posix.join(relativeDir.replace(/\\/g, "/"), entry.name);
      if (entry.isDirectory()) {
        if (entry.name === "node_modules" || entry.name === "target" || entry.name === "dist") {
          return [];
        }
        return walkFiles(relPath, extensions);
      }
      return extensions.has(path.extname(entry.name)) ? [relPath] : [];
    }),
  );
  return nested.flat().sort();
};

const countLines = (content) => {
  if (content.length === 0) return 0;
  return content.split("\n").length - (content.endsWith("\n") ? 1 : 0);
};

const groupRustModule = (relPath) => {
  if (relPath.startsWith("src-tauri/protocol/")) {
    return "protocol";
  }
  const underSrc = relPath.replace(/^src-tauri\/src\//, "");
  const parts = underSrc.split("/");
  return parts.length > 1 ? parts[0] : "(root)";
};

const groupFrontendModule = (relPath) => {
  const underSrc = relPath.replace(/^src\//, "");
  const parts = underSrc.split("/");
  return parts.length > 1 ? parts[0] : "(root)";
};

const parseCargoTomlDeps = async (relTomlPath) => {
  const absPath = path.join(projectRoot, relTomlPath);
  if (!existsSync(absPath)) return [];
  const content = await readFile(absPath, "utf8");
  const lines = content.split(/\r?\n/);

  let currentSection = null;
  let braceDepth = 0;
  const entries = [];

  for (let i = 0; i < lines.length; i += 1) {
    const rawLine = lines[i];
    const withoutComment = rawLine.replace(/\s+#.*$/, "").trim();
    if (!withoutComment) continue;

    if (braceDepth === 0 && withoutComment.startsWith("[") && withoutComment.endsWith("]")) {
      const header = withoutComment.slice(1, -1).trim();
      if (
        header === "dependencies" ||
        header === "build-dependencies" ||
        header === "dev-dependencies" ||
        /^target\..+\.(dependencies|build-dependencies|dev-dependencies)$/.test(header)
      ) {
        currentSection = header;
      } else {
        currentSection = null;
      }
      continue;
    }

    if (!currentSection) continue;

    const eqIndex = withoutComment.indexOf("=");
    if (braceDepth === 0 && eqIndex > 0) {
      const name = withoutComment.slice(0, eqIndex).trim().replace(/^["']|["']$/g, "");
      const rhs = withoutComment.slice(eqIndex + 1).trim();
      entries.push({
        manifest: relTomlPath,
        section: currentSection,
        name,
        line: i + 1,
        spec: rhs,
      });
    }

    for (const ch of withoutComment) {
      if (ch === "{") braceDepth += 1;
      else if (ch === "}") braceDepth = Math.max(0, braceDepth - 1);
    }
  }

  return entries;
};

const getCargoMetadataSummary = () => {
  const which = spawnSync("cargo", ["--version"], {
    cwd: projectRoot,
    encoding: "utf8",
  });
  if (which.error || which.status !== 0) {
    return {
      available: false,
      cargoVersion: null,
      lockfilePresent: existsSync(path.join(projectRoot, "src-tauri/Cargo.lock")),
      note: "cargo is not available in this environment; transitive dependency count skipped",
    };
  }

  const lockfilePresent = existsSync(path.join(projectRoot, "src-tauri/Cargo.lock"));
  const cmdArgs = ["metadata", "--format-version", "1", "--manifest-path", "src-tauri/Cargo.toml"];
  if (lockfilePresent) {
    cmdArgs.push("--locked");
  }

  const res = spawnSync("cargo", cmdArgs, {
    cwd: projectRoot,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });

  if (res.status !== 0) {
    return {
      available: true,
      cargoVersion: which.stdout.trim(),
      lockfilePresent,
      resolvedPackages: null,
      note: `cargo metadata failed (exit ${res.status}): ${(res.stderr || "").trim().split("\n")[0]}`,
    };
  }

  const metadata = JSON.parse(res.stdout);
  const workspaceIds = new Set(metadata.workspace_members || []);
  const externalPackages = (metadata.packages || []).filter((pkg) => !workspaceIds.has(pkg.id));
  return {
    available: true,
    cargoVersion: which.stdout.trim(),
    lockfilePresent,
    workspacePackages: workspaceIds.size,
    resolvedExternalPackages: externalPackages.length,
    note: null,
  };
};

const scanRustSafetyAndPanics = (relPath, content) => {
  const lines = content.split(/\r?\n/);
  const matches = [];

  let braceDepth = 0;
  let pendingCfgTest = false;
  let inCfgTestBlock = false;
  let cfgTestStartDepth = 0;
  let inBlockComment = false;

  for (let i = 0; i < lines.length; i += 1) {
    const rawLine = lines[i];
    const lineNum = i + 1;

    // Strip comments and string literals lightly for brace/token analysis
    let code = "";
    let idx = 0;
    while (idx < rawLine.length) {
      if (inBlockComment) {
        const end = rawLine.indexOf("*/", idx);
        if (end === -1) {
          idx = rawLine.length;
        } else {
          inBlockComment = false;
          idx = end + 2;
        }
        continue;
      }
      if (rawLine[idx] === "/" && rawLine[idx + 1] === "/") {
        break;
      }
      if (rawLine[idx] === "/" && rawLine[idx + 1] === "*") {
        inBlockComment = true;
        idx += 2;
        continue;
      }
      if (rawLine[idx] === '"') {
        code += '"';
        idx += 1;
        while (idx < rawLine.length) {
          if (rawLine[idx] === "\\") {
            idx += 2;
            continue;
          }
          if (rawLine[idx] === '"') {
            code += '"';
            idx += 1;
            break;
          }
          idx += 1;
        }
        continue;
      }
      code += rawLine[idx];
      idx += 1;
    }

    const trimmedCode = code.trim();
    if (!inCfgTestBlock && /#\[\s*cfg\s*\(\s*test\s*\)\s*\]/.test(trimmedCode)) {
      pendingCfgTest = true;
    }

    const scope = inCfgTestBlock || pendingCfgTest ? "test" : "production";

    const hasUnwrap = /\.unwrap\s*\(/.test(code);
    const hasExpect = /\.expect\s*\(/.test(code);
    const hasUnsafe = /\bunsafe\b/.test(code);

    if (hasUnwrap) {
      matches.push({ kind: "unwrap", scope, file: relPath, line: lineNum, text: rawLine.trim() });
    }
    if (hasExpect) {
      matches.push({ kind: "expect", scope, file: relPath, line: lineNum, text: rawLine.trim() });
    }
    if (hasUnsafe) {
      matches.push({ kind: "unsafe", scope, file: relPath, line: lineNum, text: rawLine.trim() });
    }

    for (const ch of code) {
      if (ch === "{") {
        if (pendingCfgTest && !inCfgTestBlock) {
          inCfgTestBlock = true;
          cfgTestStartDepth = braceDepth;
          pendingCfgTest = false;
        }
        braceDepth += 1;
      } else if (ch === "}") {
        braceDepth = Math.max(0, braceDepth - 1);
        if (inCfgTestBlock && braceDepth <= cfgTestStartDepth) {
          inCfgTestBlock = false;
        }
      }
    }

    // Attribute on a single statement without `{` (rare) resets on `;`
    if (pendingCfgTest && !inCfgTestBlock && trimmedCode.endsWith(";")) {
      pendingCfgTest = false;
    }
  }

  return matches;
};

const summarizeModules = (fileMetrics, groupFn) => {
  const byModule = new Map();
  let totalLines = 0;

  for (const item of fileMetrics) {
    const mod = groupFn(item.file);
    totalLines += item.lines;
    const current = byModule.get(mod) || { module: mod, files: 0, lines: 0 };
    current.files += 1;
    current.lines += item.lines;
    byModule.set(mod, current);
  }

  const modules = Array.from(byModule.values()).sort((a, b) => b.lines - a.lines);
  return {
    totalFiles: fileMetrics.length,
    totalLines,
    modules,
  };
};

const main = async () => {
  const rustFiles = [
    ...(await walkFiles("src-tauri/src", new Set([".rs"]))),
    ...(await walkFiles("src-tauri/protocol/src", new Set([".rs"]))),
  ];
  const frontendFiles = await walkFiles("src", new Set([".ts", ".vue", ".css"]));

  const rustMetrics = [];
  const allMatches = [];

  for (const file of rustFiles) {
    const content = await readFile(path.join(projectRoot, file), "utf8");
    rustMetrics.push({ file, lines: countLines(content) });
    allMatches.push(...scanRustSafetyAndPanics(file, content));
  }

  const frontendMetrics = [];
  for (const file of frontendFiles) {
    const content = await readFile(path.join(projectRoot, file), "utf8");
    frontendMetrics.push({ file, lines: countLines(content) });
  }

  const rustByModule = summarizeModules(rustMetrics, groupRustModule);
  const frontendByModule = summarizeModules(frontendMetrics, groupFrontendModule);

  const declaredDeps = [
    ...(await parseCargoTomlDeps("src-tauri/Cargo.toml")),
    ...(await parseCargoTomlDeps("src-tauri/protocol/Cargo.toml")),
  ];

  const uniqueDepNames = new Set(declaredDeps.map((d) => d.name));
  const externalUniqueDeps = new Set(
    declaredDeps.filter((d) => d.name !== "nira-protocol").map((d) => d.name),
  );

  const seenManifestSectionName = new Map();
  const duplicateDeps = [];
  for (const dep of declaredDeps) {
    const key = `${dep.manifest}:${dep.name}`;
    const prev = seenManifestSectionName.get(key);
    if (prev) {
      duplicateDeps.push({
        name: dep.name,
        manifest: dep.manifest,
        first: `${prev.section} (line ${prev.line})`,
        second: `${dep.section} (line ${dep.line})`,
      });
    } else {
      seenManifestSectionName.set(key, dep);
    }
  }

  const cargoMeta = getCargoMetadataSummary();

  const filterKind = (kind, scope) =>
    allMatches.filter((m) => m.kind === kind && (!scope || m.scope === scope));

  const report = {
    generatedAt: new Date().toISOString(),
    loc: {
      rust: rustByModule,
      frontend: frontendByModule,
      largestRustFiles: [...rustMetrics].sort((a, b) => b.lines - a.lines).slice(0, 15),
      largestFrontendFiles: [...frontendMetrics].sort((a, b) => b.lines - a.lines).slice(0, 15),
    },
    rustDependencies: {
      declaredEntriesTotal: declaredDeps.length,
      uniqueDeclaredCrates: uniqueDepNames.size,
      uniqueExternalCrates: externalUniqueDeps.size,
      duplicatesWithinManifest: duplicateDeps,
      cargoMetadata: cargoMeta,
      declaredEntries: declaredDeps,
    },
    rustChecks: {
      summary: {
        production: {
          unwrap: filterKind("unwrap", "production").length,
          expect: filterKind("expect", "production").length,
          unsafe: filterKind("unsafe", "production").length,
        },
        test: {
          unwrap: filterKind("unwrap", "test").length,
          expect: filterKind("expect", "test").length,
          unsafe: filterKind("unsafe", "test").length,
        },
      },
      unwrapInstances: prodOnly
        ? filterKind("unwrap", "production")
        : filterKind("unwrap"),
      expectInstances: prodOnly
        ? filterKind("expect", "production")
        : filterKind("expect"),
    },
  };

  if (jsonOutput) {
    process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
    return;
  }

  console.log("=== NIRA M0 METRICS BASELINE ===");
  console.log(`Generated: ${report.generatedAt}\n`);

  console.log("--- 1. Lines of Code per Module ---");
  console.log(
    `Rust total: ${rustByModule.totalLines} lines across ${rustByModule.totalFiles} files`,
  );
  for (const mod of rustByModule.modules) {
    console.log(
      `  ${mod.module.padEnd(18)} ${String(mod.lines).padStart(6)} lines (${mod.files} files)`,
    );
  }

  console.log(
    `\nFrontend total: ${frontendByModule.totalLines} lines across ${frontendByModule.totalFiles} files`,
  );
  for (const mod of frontendByModule.modules) {
    console.log(
      `  ${mod.module.padEnd(18)} ${String(mod.lines).padStart(6)} lines (${mod.files} files)`,
    );
  }

  console.log("\n--- 2. Current Rust Dependency Count ---");
  console.log(
    `Declared Cargo.toml entries (main + protocol): ${report.rustDependencies.declaredEntriesTotal}`,
  );
  console.log(
    `Unique declared crates: ${report.rustDependencies.uniqueDeclaredCrates} (${report.rustDependencies.uniqueExternalCrates} external + workspace)`,
  );
  if (duplicateDeps.length > 0) {
    console.log("Duplicate crate entries within same manifest:");
    for (const dup of duplicateDeps) {
      console.log(`  - ${dup.name} in ${dup.manifest}: ${dup.first} AND ${dup.second}`);
    }
  }
  if (cargoMeta.available && cargoMeta.resolvedExternalPackages !== null && cargoMeta.resolvedExternalPackages !== undefined) {
    console.log(
      `Cargo metadata (${cargoMeta.cargoVersion}, lockfile=${cargoMeta.lockfilePresent}): ${cargoMeta.resolvedExternalPackages} resolved external packages`,
    );
  } else {
    console.log(`Cargo metadata: ${cargoMeta.note}`);
  }

  console.log("\n--- 3. Existing unwrap() / expect() / unsafe Summary ---");
  console.log(
    `Production: unwrap=${report.rustChecks.summary.production.unwrap}, expect=${report.rustChecks.summary.production.expect}, unsafe=${report.rustChecks.summary.production.unsafe}`,
  );
  console.log(
    `#[cfg(test)]: unwrap=${report.rustChecks.summary.test.unwrap}, expect=${report.rustChecks.summary.test.expect}, unsafe=${report.rustChecks.summary.test.unsafe}`,
  );

  const printInstanceGroup = (title, items) => {
    console.log(`\n${title} (${items.length}):`);
    if (items.length === 0) {
      console.log("  (none)");
      return;
    }
    for (const item of items) {
      console.log(`  [${item.scope}] ${item.file}:${item.line}: ${item.text}`);
    }
  };

  printInstanceGroup("unwrap() instances", report.rustChecks.unwrapInstances);
  printInstanceGroup("expect() instances", report.rustChecks.expectInstances);
};

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
