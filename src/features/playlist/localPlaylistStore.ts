import type { PlaylistEntriesPageDto } from "../../core-client/generated/PlaylistEntriesPageDto";
import type { PlaylistEntryDto } from "../../core-client/generated/PlaylistEntryDto";
import type { PlaylistMutationDto } from "../../core-client/generated/PlaylistMutationDto";
import type { PlaylistMutationResultDto } from "../../core-client/generated/PlaylistMutationResultDto";
import type { PlaylistSnapshotDto } from "../../core-client/generated/PlaylistSnapshotDto";
import type { CreatePlaylistDto } from "../../core-client/generated/CreatePlaylistDto";
import type { PlaylistSortModeDto } from "../../core-client/generated/PlaylistSortModeDto";
import type { PlaylistLoopModeDto } from "../../core-client/generated/PlaylistLoopModeDto";
import {
    FAVORITES_PLAYLIST_ID,
    FAVORITES_PLAYLIST_NAME,
} from "../../types/playlist.ts";

export type PlaylistStorageLike = {
    getItem: (key: string) => string | null;
    setItem: (key: string, value: string) => void;
};

type StoredEntry = PlaylistEntryDto;
type StoredPlaylist = {
    id: string;
    name: string;
    createdAt: number;
    revision: number;
    isProtected: boolean;
    entries: StoredEntry[];
};
type StoredState = {
    collectionRevision: number;
    playbackPlaylistId: string | null;
    loopMode: PlaylistLoopModeDto;
    sortMode: PlaylistSortModeDto;
    isLoopOne: boolean;
    playlists: StoredPlaylist[];
};

const createId = (prefix: string): string => {
    if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
        return `${prefix}-${crypto.randomUUID()}`;
    }
    return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
};

const createFavoritesPlaylist = (): StoredPlaylist => ({
    id: FAVORITES_PLAYLIST_ID,
    name: FAVORITES_PLAYLIST_NAME,
    createdAt: 0,
    revision: 1,
    isProtected: true,
    entries: [],
});

const createInitialState = (): StoredState => ({
    collectionRevision: 1,
    playbackPlaylistId: null,
    loopMode: "list",
    sortMode: "added",
    isLoopOne: false,
    playlists: [createFavoritesPlaylist()],
});

const withFavorites = (state: StoredState): StoredState => {
    if (state.playlists.some((playlist) => playlist.id === FAVORITES_PLAYLIST_ID)) {
        return state;
    }
    return { ...state, playlists: [createFavoritesPlaylist(), ...state.playlists] };
};

const normalizeEntry = (entry: PlaylistEntryDto, index: number): PlaylistEntryDto => ({
    id: entry.id || createId("entry"),
    playbackKey: String(entry.playbackKey ?? ""),
    title: entry.title ?? null,
    artworkRef: entry.artworkRef ?? null,
    addedAt: Number.isFinite(entry.addedAt) ? entry.addedAt : Date.now() + index,
    orderIndex: index,
    revision: Number.isFinite(entry.revision) ? entry.revision : 1,
});

const normalizeState = (value: unknown): StoredState => {
    const fallback = createInitialState();
    if (!value || typeof value !== "object") return fallback;
    const candidate = value as Partial<StoredState>;
    if (!Array.isArray(candidate.playlists)) return fallback;
    const playlists = candidate.playlists
        .filter((playlist): playlist is StoredPlaylist => !!playlist && typeof playlist.id === "string")
        .map((playlist) => ({
            id: playlist.id,
            name: typeof playlist.name === "string" && playlist.name.trim()
                ? playlist.name
                : playlist.id === FAVORITES_PLAYLIST_ID
                  ? FAVORITES_PLAYLIST_NAME
                  : "Playlist",
            createdAt: Number.isFinite(playlist.createdAt) ? playlist.createdAt : Date.now(),
            revision: Number.isFinite(playlist.revision) ? playlist.revision : 1,
            isProtected: playlist.id === FAVORITES_PLAYLIST_ID || !!playlist.isProtected,
            entries: Array.isArray(playlist.entries)
                ? playlist.entries.map(normalizeEntry).filter((entry) => entry.playbackKey)
                : [],
        }));
    return withFavorites({
        collectionRevision: Number.isFinite(candidate.collectionRevision)
            ? Number(candidate.collectionRevision)
            : 1,
        playbackPlaylistId:
            typeof candidate.playbackPlaylistId === "string"
                ? candidate.playbackPlaylistId
                : null,
        loopMode: candidate.loopMode === "shuffle" ? "shuffle" : "list",
        sortMode: candidate.sortMode === "added" ? "added" : "name",
        isLoopOne: !!candidate.isLoopOne,
        playlists,
    });
};

const toSummary = (playlist: StoredPlaylist, orderIndex: number) => ({
    id: playlist.id,
    name: playlist.name,
    createdAt: playlist.createdAt,
    orderIndex,
    revision: playlist.revision,
    entryCount: playlist.entries.length,
    isProtected: playlist.isProtected,
});

const toSnapshot = (state: StoredState): PlaylistSnapshotDto => ({
    collectionRevision: state.collectionRevision,
    playlists: state.playlists.map(toSummary),
    playbackPlaylistId: state.playbackPlaylistId,
    loopMode: state.loopMode,
    sortMode: state.sortMode,
    isLoopOne: state.isLoopOne,
});

const toPlaylistDto = (playlist: StoredPlaylist, orderIndex: number) => ({
    summary: toSummary(playlist, orderIndex),
    entries: playlist.entries.map((entry, index) => ({
        ...entry,
        orderIndex: index,
    })),
});

const cloneState = (state: StoredState): StoredState => ({
    ...state,
    playlists: state.playlists.map((playlist) => ({
        ...playlist,
        entries: playlist.entries.map((entry) => ({ ...entry })),
    })),
});

const revisionError = (message: string) => new Error(`Playlist revision conflict: ${message}`);

/**
 * Browser-preview replacement for the Core-owned playlist domain. It keeps the same
 * revision semantics as the desktop adapter so favorites and custom playlists behave
 * identically without a Tauri shell, and persists across reloads.
 */
export const createLocalPlaylistStore = (
    storage: PlaylistStorageLike | null,
    storageKey = "nira.playlists.local.v1",
) => {
    const listeners = new Set<(snapshot: PlaylistSnapshotDto) => void>();
    let state: StoredState = createInitialState();

    if (storage) {
        try {
            const stored = storage.getItem(storageKey);
            if (stored) state = normalizeState(JSON.parse(stored));
        } catch {
            state = createInitialState();
        }
    }

    const persist = () => {
        if (!storage) return;
        try {
            storage.setItem(storageKey, JSON.stringify(state));
        } catch {
            // Ignore quota or privacy-mode failures; the in-memory state stays authoritative.
        }
    };

    const notify = () => {
        const snapshot = toSnapshot(state);
        listeners.forEach((listener) => listener(snapshot));
    };

    const findPlaylist = (playlistId: string) =>
        state.playlists.find((playlist) => playlist.id === playlistId) ?? null;

    const bumpPlaylist = (playlist: StoredPlaylist) => {
        playlist.revision += 1;
        playlist.entries.forEach((entry, index) => {
            entry.orderIndex = index;
            entry.revision = playlist.revision;
        });
    };

    const commit = (mutate: () => StoredPlaylist | null): PlaylistMutationResultDto => {
        const playlist = mutate();
        persist();
        notify();
        const index = playlist
            ? state.playlists.findIndex((item) => item.id === playlist.id)
            : -1;
        return {
            playlist: playlist ? toPlaylistDto(playlist, index) : null,
            collectionRevision: state.collectionRevision,
        };
    };

    const mutate = async (mutation: PlaylistMutationDto): Promise<PlaylistMutationResultDto> => {
        switch (mutation.type) {
            case "addEntries": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.revision !== mutation.expectedPlaylistRevision) {
                    throw revisionError("playlist changed");
                }
                const existing = new Set(
                    playlist.entries.map((entry) => entry.playbackKey.trim()),
                );
                const timestamp = Date.now();
                mutation.entries.forEach((entry, index) => {
                    const playbackKey = entry.playbackKey.trim();
                    if (!playbackKey || existing.has(playbackKey)) return;
                    existing.add(playbackKey);
                    playlist.entries.push({
                        id: createId("entry"),
                        playbackKey,
                        title: entry.title ?? null,
                        artworkRef: entry.artworkRef ?? null,
                        addedAt: timestamp + index,
                        orderIndex: playlist.entries.length,
                        revision: playlist.revision,
                    });
                });
                bumpPlaylist(playlist);
                return commit(() => playlist);
            }
            case "removeEntries": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.revision !== mutation.expectedPlaylistRevision) {
                    throw revisionError("playlist changed");
                }
                const ids = new Set(mutation.entryIds);
                playlist.entries = playlist.entries.filter((entry) => !ids.has(entry.id));
                bumpPlaylist(playlist);
                return commit(() => playlist);
            }
            case "clear": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.revision !== mutation.expectedPlaylistRevision) {
                    throw revisionError("playlist changed");
                }
                playlist.entries = [];
                bumpPlaylist(playlist);
                return commit(() => playlist);
            }
            case "rename": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.revision !== mutation.expectedPlaylistRevision) {
                    throw revisionError("playlist changed");
                }
                playlist.name = mutation.name.trim() || playlist.name;
                bumpPlaylist(playlist);
                return commit(() => playlist);
            }
            case "delete": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.isProtected) throw new Error("Protected playlist cannot be deleted");
                if (
                    playlist.revision !== mutation.expectedPlaylistRevision ||
                    state.collectionRevision !== mutation.expectedCollectionRevision
                ) {
                    throw revisionError("collection changed");
                }
                return commit(() => {
                    state.playlists = state.playlists.filter((item) => item.id !== playlist.id);
                    if (state.playbackPlaylistId === playlist.id) {
                        state.playbackPlaylistId = null;
                    }
                    state.collectionRevision += 1;
                    return null;
                });
            }
            case "moveEntry": {
                const playlist = findPlaylist(mutation.playlistId);
                if (!playlist) throw revisionError("unknown playlist");
                if (playlist.revision !== mutation.expectedPlaylistRevision) {
                    throw revisionError("playlist changed");
                }
                const fromIndex = playlist.entries.findIndex(
                    (entry) => entry.id === mutation.entryId,
                );
                if (fromIndex >= 0) {
                    const [entry] = playlist.entries.splice(fromIndex, 1);
                    const toIndex = Math.max(
                        0,
                        Math.min(mutation.toIndex, playlist.entries.length),
                    );
                    playlist.entries.splice(toIndex, 0, entry);
                }
                bumpPlaylist(playlist);
                return commit(() => playlist);
            }
            case "reorderPlaylists": {
                if (state.collectionRevision !== mutation.expectedCollectionRevision) {
                    throw revisionError("collection changed");
                }
                return commit(() => {
                    const byId = new Map(state.playlists.map((item) => [item.id, item]));
                    const reordered = mutation.playlistIds
                        .map((id) => byId.get(id))
                        .filter((item): item is StoredPlaylist => !!item);
                    state.playlists.forEach((item) => {
                        if (!reordered.includes(item)) reordered.push(item);
                    });
                    state.playlists = reordered;
                    state.collectionRevision += 1;
                    return null;
                });
            }
            case "setPlaybackPlaylist": {
                if (
                    mutation.playlistId !== null &&
                    !findPlaylist(mutation.playlistId)
                ) {
                    throw revisionError("unknown playlist");
                }
                return commit(() => {
                    state.playbackPlaylistId = mutation.playlistId;
                    return null;
                });
            }
            case "setLoopMode":
                return commit(() => {
                    state.loopMode = mutation.loopMode;
                    return null;
                });
            case "setSortMode":
                return commit(() => {
                    state.sortMode = mutation.sortMode;
                    return null;
                });
            case "setLoopOne":
                return commit(() => {
                    state.isLoopOne = mutation.isLoopOne;
                    return null;
                });
            default:
                return { playlist: null, collectionRevision: state.collectionRevision };
        }
    };

    const create = async (request: CreatePlaylistDto): Promise<PlaylistMutationResultDto> => {
        if (request.expectedCollectionRevision !== state.collectionRevision) {
            throw revisionError("collection changed");
        }
        const playlist: StoredPlaylist = {
            id: createId("playlist"),
            name: request.name.trim() || "Playlist",
            createdAt: Date.now(),
            revision: 1,
            isProtected: false,
            entries: [],
        };
        state.playlists.push(playlist);
        state.collectionRevision += 1;
        persist();
        notify();
        return {
            playlist: toPlaylistDto(playlist, state.playlists.length - 1),
            collectionRevision: state.collectionRevision,
        };
    };

    const getEntriesPage = async (request: {
        playlistId: string;
        offset: number;
        limit: number;
    }): Promise<PlaylistEntriesPageDto> => {
        const playlist = findPlaylist(request.playlistId);
        if (!playlist) throw revisionError("unknown playlist");
        const offset = Math.max(0, Math.floor(request.offset));
        const limit = Math.max(0, Math.floor(request.limit));
        return {
            playlistId: playlist.id,
            playlistRevision: playlist.revision,
            total: playlist.entries.length,
            offset,
            entries: playlist.entries.slice(offset, offset + limit).map((entry, index) => ({
                ...entry,
                orderIndex: offset + index,
            })),
        };
    };

    return {
        getSnapshot: async (): Promise<PlaylistSnapshotDto> => toSnapshot(state),
        subscribe: (listener: (snapshot: PlaylistSnapshotDto) => void) => {
            listeners.add(listener);
            return () => {
                listeners.delete(listener);
            };
        },
        getEntriesPage,
        playEntry: async (request: { commandId: string }) => ({
            commandId: request.commandId,
            appliedSnapshotRevision: state.collectionRevision,
        }),
        create,
        mutate,
        /** Test/debug helper: the current in-memory state, detached from listeners. */
        peekState: () => cloneState(state),
    };
};

export type LocalPlaylistStore = ReturnType<typeof createLocalPlaylistStore>;
