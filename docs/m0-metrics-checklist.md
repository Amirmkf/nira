# M0 Metrics Checklist & Commands

Use this checklist to capture the repeatable M0 baseline before starting M1 and to re-measure progress at later milestones (especially M3 and M5).

## One-Command Automated Snapshot

```bash
# Full human-readable M0 report (module LOC, Rust dependency counts, unwrap/expect list)
node ./scripts/collect_m0_metrics.mjs

# Production unwrap/expect list only (omits #[cfg(test)] lines in the itemized list)
node ./scripts/collect_m0_metrics.mjs --production-only

# Machine-readable JSON snapshot for before/after milestone diffs
node ./scripts/collect_m0_metrics.mjs --json > /tmp/nira-m0-metrics.json
```

---

## Standalone CLI Metric Commands

### 1. Lines of Code per Module

**Rust modules (`src-tauri/src` + `src-tauri/protocol/src`)**
```bash
# Per-module Rust LOC summary
for d in src-tauri/src/*/ src-tauri/protocol/src/; do
  lines=$(find "$d" -name '*.rs' -print0 | xargs -0 cat | wc -l)
  files=$(find "$d" -name '*.rs' | wc -l)
  printf "%-30s %6d lines (%d files)\n" "$d" "$lines" "$files"
done | sort -k2 -nr

# Top-level Rust files directly under src-tauri/src/*.rs
wc -l src-tauri/src/*.rs | sort -nr

# Total Rust LOC
find src-tauri/src src-tauri/protocol/src -name '*.rs' -print0 | xargs -0 cat | wc -l
```

**Frontend modules (`src/`)**
```bash
# Per-module Frontend LOC summary (.ts, .vue, .css)
for d in src/*/; do
  lines=$(find "$d" \( -name '*.ts' -o -name '*.vue' -o -name '*.css' \) -print0 | xargs -0 cat | wc -l)
  files=$(find "$d" \( -name '*.ts' -o -name '*.vue' -o -name '*.css' \) | wc -l)
  printf "%-25s %6d lines (%d files)\n" "$d" "$lines" "$files"
done | sort -k2 -nr

# Top-level frontend files under src/
wc -l src/*.ts src/*.vue src/*.css 2>/dev/null | sort -nr

# Total Frontend LOC
find src \( -name '*.ts' -o -name '*.vue' -o -name '*.css' \) -print0 | xargs -0 cat | wc -l
```

---

### 2. Current Rust Dependency Count

**Manifest-declared direct dependencies (works without Cargo/network):**
```bash
node ./scripts/collect_m0_metrics.mjs --json | node -e '
  const fs = require("fs");
  const d = JSON.parse(fs.readFileSync(0, "utf8")).rustDependencies;
  console.log({
    declaredEntriesTotal: d.declaredEntriesTotal,
    uniqueDeclaredCrates: d.uniqueDeclaredCrates,
    uniqueExternalCrates: d.uniqueExternalCrates,
    duplicatesWithinManifest: d.duplicatesWithinManifest
  });
'
```

**Resolved direct + transitive crates (requires `cargo` + `src-tauri/Cargo.lock` or crate cache):**
```bash
# Total resolved external crates (requires cargo + jq or python3)
cargo metadata --format-version 1 --manifest-path src-tauri/Cargo.toml \
  | python3 -c '
import json, sys
m = json.load(sys.stdin)
ws = set(m["workspace_members"])
ext = [p for p in m["packages"] if p["id"] not in ws]
print("Workspace crates:", len(ws))
print("Resolved external packages:", len(ext))
'

# Full dependency tree & duplicate crate version check
cargo tree --manifest-path src-tauri/Cargo.toml
cargo tree --manifest-path src-tauri/Cargo.toml --duplicates
```

---

### 3. Existing `.unwrap()` / `.expect()` (and `unsafe`) Instances

**All `.unwrap(` and `.expect(` occurrences with file & line numbers:**
```bash
grep -rnE '\.(unwrap|expect)\s*\(' src-tauri/src src-tauri/protocol/src
```

**Production-only vs `#[cfg(test)]` split (recommended for M0/M5 tracking):**
```bash
# Uses brace-depth tracking around #[cfg(test)] to isolate production instances
node ./scripts/collect_m0_metrics.mjs --production-only
```

**Per-file counts of `.unwrap(`, `.expect(`, and `unsafe`:**
```bash
grep -rnEc '\.unwrap\s*\(' src-tauri/src src-tauri/protocol/src | awk -F: '$2>0' | sort -t: -k2 -nr
grep -rnEc '\.expect\s*\(' src-tauri/src src-tauri/protocol/src | awk -F: '$2>0' | sort -t: -k2 -nr
grep -rnEc '\bunsafe\b' src-tauri/src src-tauri/protocol/src | awk -F: '$2>0' | sort -t: -k2 -nr
```

---

## M0 Sign-off Checklist

- [ ] Recorded Rust and Frontend LOC per module and top oversized files (`>500` lines).
- [ ] Recorded direct `Cargo.toml` dependency count (flagging duplicates) and, on a Rust-capable host, `cargo metadata` / `cargo tree --duplicates` resolved count.
- [ ] Recorded full `file:line` list of production `.unwrap()` / `.expect()` instances (plus `#[cfg(test)]` totals).
- [ ] Saved JSON baseline snapshot (`node ./scripts/collect_m0_metrics.mjs --json`) before M1 changes begin.
