import assert from "node:assert/strict";
import test from "node:test";
import {
    findFavoriteEntry,
    isFavoritedPath,
    normalizeFavoriteKey,
    planFavoriteToggle,
} from "../src/features/playlist/favorites.ts";
import { createLocalPlaylistStore } from "../src/features/playlist/localPlaylistStore.ts";
import type { PlaylistEntry } from "../src/types/playlist.ts";

const entry = (overrides: Partial<PlaylistEntry> & { path: string }): PlaylistEntry => ({
    addedAt: 1,
    ...overrides,
});

const createMemoryStorage = () => {
    const values = new Map<string, string>();
    return {
        getItem: (key: string) => values.get(key) ?? null,
        setItem: (key: string, value: string) => {
            values.set(key, value);
        },
    };
};

test("normalizeFavoriteKey and lookups ignore surrounding whitespace", () => {
    assert.equal(normalizeFavoriteKey("  /media/a.mkv  "), "/media/a.mkv");
    const entries = [entry({ path: "/media/a.mkv", coreEntryId: "core-a" })];
    assert.equal(isFavoritedPath(entries, " /media/a.mkv "), true);
    assert.equal(isFavoritedPath(entries, "/media/b.mkv"), false);
    assert.equal(findFavoriteEntry(entries, "  /media/a.mkv")?.coreEntryId, "core-a");
});

test("planFavoriteToggle adds missing entries and removes existing ones", () => {
    assert.deepEqual(planFavoriteToggle([], { path: " /media/a.mkv ", title: " A " }), {
        type: "add",
        path: "/media/a.mkv",
        title: "A",
        artworkRef: null,
    });

    const entries = [entry({ path: "/media/a.mkv", coreEntryId: "core-a" })];
    assert.deepEqual(planFavoriteToggle(entries, { path: "/media/a.mkv" }), {
        type: "remove",
        path: "/media/a.mkv",
        entryId: "core-a",
    });
    assert.equal(planFavoriteToggle(entries, { path: "   " }).type, "none");
});

test("toggling the same item twice round-trips through the Favorites collection", async () => {
    const storage = createMemoryStorage();
    const store = createLocalPlaylistStore(storage);

    const readEntries = async (): Promise<PlaylistEntry[]> => {
        const page = await store.getEntriesPage({
            playlistId: "favorites",
            offset: 0,
            limit: 50,
        });
        return page.entries.map((item) => ({
            coreEntryId: item.id,
            path: item.playbackKey,
            title: item.title ?? undefined,
            addedAt: item.addedAt,
        }));
    };

    const toggle = async (path: string) => {
        const snapshot = await store.getSnapshot();
        const favorites = snapshot.playlists.find((item) => item.id === "favorites");
        assert.ok(favorites);
        const plan = planFavoriteToggle(await readEntries(), { path });
        if (plan.type === "add") {
            await store.mutate({
                type: "addEntries",
                playlistId: "favorites",
                entries: [{
                    playbackKey: plan.path,
                    title: plan.title,
                    artworkRef: plan.artworkRef,
                }],
                expectedPlaylistRevision: favorites.revision,
            });
            return;
        }
        assert.ok(plan.type === "remove" && plan.entryId);
        await store.mutate({
            type: "removeEntries",
            playlistId: "favorites",
            entryIds: [plan.entryId],
            expectedPlaylistRevision: favorites.revision,
        });
    };

    await toggle("/media/a.mkv");
    await toggle("/media/b.mkv");
    assert.deepEqual(
        (await readEntries()).map((item) => item.path),
        ["/media/a.mkv", "/media/b.mkv"],
    );

    await toggle(" /media/a.mkv ");
    assert.deepEqual(
        (await readEntries()).map((item) => item.path),
        ["/media/b.mkv"],
    );

    await toggle("/media/b.mkv");
    assert.deepEqual(await readEntries(), []);
});

test("favorites persist across a reload of the local store", async () => {
    const storage = createMemoryStorage();
    const store = createLocalPlaylistStore(storage);
    const snapshot = await store.getSnapshot();
    const favorites = snapshot.playlists.find((item) => item.id === "favorites");
    assert.ok(favorites);

    await store.mutate({
        type: "addEntries",
        playlistId: "favorites",
        entries: [{ playbackKey: "/media/persisted.mkv", title: "Persisted", artworkRef: null }],
        expectedPlaylistRevision: favorites.revision,
    });

    const reloaded = createLocalPlaylistStore(storage);
    const reloadedSnapshot = await reloaded.getSnapshot();
    assert.equal(
        reloadedSnapshot.playlists.find((item) => item.id === "favorites")?.entryCount,
        1,
    );
    const page = await reloaded.getEntriesPage({
        playlistId: "favorites",
        offset: 0,
        limit: 10,
    });
    assert.equal(page.entries[0]?.playbackKey, "/media/persisted.mkv");
    assert.equal(page.entries[0]?.title, "Persisted");
});
