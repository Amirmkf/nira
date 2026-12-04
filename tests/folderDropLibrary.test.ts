import assert from "node:assert/strict";
import test from "node:test";
import {
    extractFolderDisplayName,
    normalizeFolderPath,
    planFolderLocationAdditions,
    routeWindowDragDropPayload,
} from "../src/utils/folderDrop.ts";

test("normalizeFolderPath trims whitespace and trailing separators while preserving drive and posix roots", () => {
    assert.equal(normalizeFolderPath("  /Users/alex/Movies/  "), "/Users/alex/Movies");
    assert.equal(normalizeFolderPath("D:\\Media\\Shows\\\\"), "D:\\Media\\Shows");
    assert.equal(normalizeFolderPath("/"), "/");
    assert.equal(normalizeFolderPath("C:\\"), "C:\\");
    assert.equal(normalizeFolderPath("C:/"), "C:/");
    assert.equal(normalizeFolderPath("   "), "");
});

test("extractFolderDisplayName returns readable folder names across POSIX and Windows paths", () => {
    assert.equal(extractFolderDisplayName("/Users/alex/Movies/Sci-Fi/"), "Sci-Fi");
    assert.equal(extractFolderDisplayName("D:\\Videos\\Anime"), "Anime");
    assert.equal(extractFolderDisplayName("/"), "/");
    assert.equal(extractFolderDisplayName("C:\\"), "C:");
    assert.equal(extractFolderDisplayName(""), "Folder");
});

test("planFolderLocationAdditions deduplicates against existing local folders and within the same drop batch", () => {
    const plan = planFolderLocationAdditions(
        [
            "/Users/alex/Movies/",
            "/Users/alex/Series",
            "/Users/alex/Series/",
            "/Users/alex/Concerts",
            "https://example.com/playlist.m3u8",
        ],
        [
            { sourceType: "local_folder", pathOrUrl: "/Users/alex/Movies" },
            { sourceType: "network_share", pathOrUrl: "/Users/alex/Concerts" },
            { sourceType: "custom_path", pathOrUrl: "https://example.com/playlist.m3u8" },
        ],
    );

    assert.deepEqual(plan.duplicatePaths, [
        "/Users/alex/Movies",
        "/Users/alex/Series",
    ]);
    assert.deepEqual(plan.toAdd, [
        { pathOrUrl: "/Users/alex/Series", label: "Series" },
        { pathOrUrl: "/Users/alex/Concerts", label: "Concerts" },
        { pathOrUrl: "https://example.com/playlist.m3u8", label: "playlist.m3u8" },
    ]);
});

test("routeWindowDragDropPayload isolates modal folder drops from global playback drop handling", () => {
    const hoverEvents: boolean[] = [];
    const modalDrops: string[][] = [];
    const playbackDrops: string[][] = [];

    routeWindowDragDropPayload(
        { type: "enter", paths: ["/tmp/Movies"] },
        {
            isModalDropActive: true,
            onModalHover: (active) => hoverEvents.push(active),
            onModalDrop: (paths) => modalDrops.push(paths),
            filterMediaPaths: (paths) => paths,
            onPlaybackDrop: (paths) => playbackDrops.push(paths),
        },
    );
    routeWindowDragDropPayload(
        { type: "drop", paths: ["/tmp/Movies", "/tmp/Shows"] },
        {
            isModalDropActive: true,
            onModalHover: (active) => hoverEvents.push(active),
            onModalDrop: (paths) => modalDrops.push(paths),
            filterMediaPaths: (paths) => paths,
            onPlaybackDrop: (paths) => playbackDrops.push(paths),
        },
    );

    assert.deepEqual(hoverEvents, [true, false]);
    assert.deepEqual(modalDrops, [["/tmp/Movies", "/tmp/Shows"]]);
    assert.deepEqual(playbackDrops, []);

    routeWindowDragDropPayload(
        { type: "drop", paths: ["/tmp/clip.mp4", "/tmp/notes.txt"] },
        {
            isModalDropActive: false,
            onModalHover: (active) => hoverEvents.push(active),
            onModalDrop: (paths) => modalDrops.push(paths),
            filterMediaPaths: (paths) => paths.filter((p) => p.endsWith(".mp4")),
            onPlaybackDrop: (paths) => playbackDrops.push(paths),
        },
    );

    assert.deepEqual(playbackDrops, [["/tmp/clip.mp4"]]);
});
