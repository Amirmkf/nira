import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

const rootDir = path.resolve(import.meta.dirname, "..");

const collectFiles = (dir: string): string[] => {
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    const files: string[] = [];
    for (const entry of entries) {
        const fullPath = path.join(dir, entry.name);
        if (entry.isDirectory()) {
            files.push(...collectFiles(fullPath));
        } else if (entry.isFile()) {
            files.push(fullPath);
        }
    }
    return files;
};

test("frontend and app configs contain zero legacy Vespera or Soia references", () => {
    const legacyPattern = /vespera|soia/i;
    const targets = [
        path.join(rootDir, "index.html"),
        path.join(rootDir, "remote.html"),
        path.join(rootDir, "package.json"),
        path.join(rootDir, "src-tauri/Cargo.toml"),
        path.join(rootDir, "src-tauri/tauri.conf.json"),
        path.join(rootDir, "src-tauri/tauri.linux.conf.json"),
        path.join(rootDir, "src-tauri/tauri.windows.conf.json"),
        ...collectFiles(path.join(rootDir, "src")),
    ];

    for (const filePath of targets) {
        const content = fs.readFileSync(filePath, "utf8");
        assert.equal(
            legacyPattern.test(content),
            false,
            `Legacy brand reference found in ${path.relative(rootDir, filePath)}`,
        );
    }
});

test("Nira branding, contracts, CSS tokens, and N monograms are consistent", () => {
    const indexHtml = fs.readFileSync(path.join(rootDir, "index.html"), "utf8");
    assert.ok(indexHtml.includes("<title>Nira</title>"));

    const remoteHtml = fs.readFileSync(path.join(rootDir, "remote.html"), "utf8");
    assert.ok(remoteHtml.includes("<title>Nira Remote</title>"));

    const tauriConf = JSON.parse(
        fs.readFileSync(path.join(rootDir, "src-tauri/tauri.conf.json"), "utf8"),
    ) as { productName?: string; identifier?: string };
    assert.equal(tauriConf.productName, "Nira");
    assert.equal(tauriConf.identifier, "com.nira.player");

    const appThemeCss = fs.readFileSync(
        path.join(rootDir, "src/styles/app-theme.css"),
        "utf8",
    );
    assert.ok(appThemeCss.includes("--nira-gold:"));

    const appShellCss = fs.readFileSync(
        path.join(rootDir, "src/styles/app-shell.css"),
        "utf8",
    );
    assert.ok(appShellCss.includes(".nira-container"));

    const audioEffects = fs.readFileSync(
        path.join(rootDir, "src/composables/useAudioEffects.ts"),
        "utf8",
    );
    assert.ok(audioEffects.includes('"@nira_audio_effects"'));

    const playbackDisplay = fs.readFileSync(
        path.join(rootDir, "src/utils/playbackDisplay.ts"),
        "utf8",
    );
    assert.ok(playbackDisplay.includes('"nira-webdav://"'));

    const startupBindings = fs.readFileSync(
        path.join(rootDir, "src/composables/useAppStartupBindings.ts"),
        "utf8",
    );
    assert.ok(startupBindings.includes('"nira-frontend-ready"'));

    const mediaAssoc = fs.readFileSync(
        path.join(rootDir, "src/composables/settings-sections/mediaAssociationSection.ts"),
        "utf8",
    );
    assert.ok(mediaAssoc.includes('"set_media_association_to_nira"'));

    const sideNav = fs.readFileSync(
        path.join(rootDir, "src/components/SideActionsNav.vue"),
        "utf8",
    );
    assert.ok(sideNav.includes('d="M9.5 19.25V8.75L18.5 19.25V8.75"'));
    assert.ok(sideNav.includes('<span class="side-actions__wordmark-title">Nira</span>'));

    const homePanel = fs.readFileSync(
        path.join(rootDir, "src/panels/HomePanel.vue"),
        "utf8",
    );
    assert.ok(homePanel.includes('d="M13 27V13L27 27V13"'));

    const remoteApp = fs.readFileSync(
        path.join(rootDir, "src/remote/RemoteApp.vue"),
        "utf8",
    );
    assert.ok(remoteApp.includes('d="M10.5 22V10L21.5 22V10"'));
    assert.ok(remoteApp.includes("NIRA"));
});
