import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const require = createRequire(import.meta.url);
const moduleCache = new Map<string, { exports: unknown }>();

const loadModule = (file: string): unknown => {
  const cached = moduleCache.get(file);
  if (cached) return cached.exports;
  const module = { exports: {} };
  moduleCache.set(file, module);
  const source = readFileSync(file, "utf8");
  const compiled = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.CommonJS },
  });
  const localRequire = (name: string): unknown => {
    if (name.startsWith(".")) {
      return loadModule(path.resolve(path.dirname(file), `${name}.ts`));
    }
    return require(name);
  };
  new Function("require", "module", "exports", compiled.outputText)(
    localRequire,
    module,
    module.exports,
  );
  return module.exports;
};

const sidebarThemeModule = loadModule(
  fileURLToPath(new URL("../src/constants/sidebarTheme.ts", import.meta.url)),
) as typeof import("../src/constants/sidebarTheme.ts");

const { THEME_SETTING_GROUP_TITLE } = loadModule(
  fileURLToPath(new URL("../src/constants/theme.ts", import.meta.url)),
) as typeof import("../src/constants/theme.ts");

const {
  SIDEBAR_THEME_SETTING_LABEL,
  SIDEBAR_THEME_DOCKED_OPTION,
  SIDEBAR_THEME_FLOATING_OPTION,
  SIDEBAR_THEME_COMPACT_OPTION,
  normalizeSidebarTheme,
  getSidebarThemeOption,
  getNextSidebarTheme,
  extractSidebarThemeFromSettingGroups,
  upsertSidebarThemeInGroups,
} = sidebarThemeModule;

test("normalizes internal keys, display options, and unknown values", () => {
  assert.equal(normalizeSidebarTheme("docked"), "docked");
  assert.equal(normalizeSidebarTheme("floating"), "floating");
  assert.equal(normalizeSidebarTheme("compact"), "compact");
  assert.equal(normalizeSidebarTheme(SIDEBAR_THEME_DOCKED_OPTION), "docked");
  assert.equal(normalizeSidebarTheme(SIDEBAR_THEME_FLOATING_OPTION), "floating");
  assert.equal(normalizeSidebarTheme(SIDEBAR_THEME_COMPACT_OPTION), "compact");
  assert.equal(normalizeSidebarTheme(undefined), "docked");
  assert.equal(normalizeSidebarTheme("unknown"), "docked");

  assert.equal(getSidebarThemeOption("docked"), SIDEBAR_THEME_DOCKED_OPTION);
  assert.equal(getSidebarThemeOption("floating"), SIDEBAR_THEME_FLOATING_OPTION);
  assert.equal(getSidebarThemeOption("compact"), SIDEBAR_THEME_COMPACT_OPTION);
});

test("cycles through Docked Studio -> Classic Floating -> Compact Rail -> Docked Studio", () => {
  const first = getNextSidebarTheme("docked");
  const second = getNextSidebarTheme(first);
  const third = getNextSidebarTheme(second);

  assert.equal(first, "floating");
  assert.equal(second, "compact");
  assert.equal(third, "docked");
});

test("extracts sidebar theme from persisted Appearance setting groups", () => {
  assert.equal(extractSidebarThemeFromSettingGroups(undefined), null);
  assert.equal(extractSidebarThemeFromSettingGroups([]), null);

  assert.equal(
    extractSidebarThemeFromSettingGroups([
      {
        title: THEME_SETTING_GROUP_TITLE,
        items: [
          {
            label: SIDEBAR_THEME_SETTING_LABEL,
            value: SIDEBAR_THEME_FLOATING_OPTION,
          },
        ],
      },
    ]),
    "floating",
  );

  assert.equal(
    extractSidebarThemeFromSettingGroups([
      {
        title: THEME_SETTING_GROUP_TITLE,
        items: [
          {
            label: SIDEBAR_THEME_SETTING_LABEL,
            value: SIDEBAR_THEME_COMPACT_OPTION,
          },
        ],
      },
    ]),
    "compact",
  );
});

test("upserts sidebar theme into existing Appearance group or creates it when missing", () => {
  const created = upsertSidebarThemeInGroups(undefined, "floating");
  assert.equal(created.length, 1);
  assert.equal(created[0].title, THEME_SETTING_GROUP_TITLE);
  assert.deepEqual(created[0].items, [
    {
      label: SIDEBAR_THEME_SETTING_LABEL,
      value: SIDEBAR_THEME_FLOATING_OPTION,
    },
  ]);

  const updated = upsertSidebarThemeInGroups(
    [
      {
        title: THEME_SETTING_GROUP_TITLE,
        items: [
          { label: "THEME_MODE", value: "Dark" },
          {
            label: SIDEBAR_THEME_SETTING_LABEL,
            value: SIDEBAR_THEME_DOCKED_OPTION,
          },
        ],
      },
      {
        title: "Playback",
        items: [{ label: "PLAYBACK_TITLE_MODE", value: "Show" }],
      },
    ],
    "compact",
  );

  assert.equal(updated.length, 2);
  assert.equal(extractSidebarThemeFromSettingGroups(updated), "compact");
  assert.equal(updated[0].items[0].value, "Dark");
  assert.equal(updated[1].items[0].value, "Show");
});
