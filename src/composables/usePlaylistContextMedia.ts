import { computed, ref, watch, type Ref } from "vue";
import type { HistoryEntry } from "../types/history";
import type { MediaLibraryItem } from "../types/mediaLibrary";
import { normalizePlaybackKey } from "../utils/playbackDisplay";
import {
    collectKnownSiblingFiles,
    listPlaybackSourceFolder,
    playbackFileName,
    playbackFolderName,
    type FolderMediaFile,
} from "../utils/playbackFolder";
import { findRelatedMedia } from "../utils/seriesMatching";

export type PlaylistContextEntry = {
    path: string;
    title?: string;
    playedRatio: number;
    cue?: string | null;
};

type UsePlaylistContextMediaOptions = {
    currentPath: Readonly<Ref<string>>;
    historyEntries: Readonly<Ref<HistoryEntry[]>>;
    libraryItems: Readonly<Ref<MediaLibraryItem[]>>;
};

const ratioByPathFromHistory = (entries: HistoryEntry[]) => {
    const ratios = new Map<string, number>();
    entries.forEach((entry) => {
        const duration = entry.duration;
        const position = entry.lastPosition;
        if (!Number.isFinite(duration) || duration <= 0) {
            ratios.set(normalizePlaybackKey(entry.path), 0);
            return;
        }
        const ratio = Math.max(0, Math.min(1, position / duration));
        ratios.set(normalizePlaybackKey(entry.path), ratio);
    });
    return ratios;
};

/**
 * Loads the playable videos that share the active playback source's folder and
 * derives the series/season ordered Related view from them. Stale reads are dropped
 * when the playing video changes mid-request.
 */
export const usePlaylistContextMedia = ({
    currentPath,
    historyEntries,
    libraryItems,
}: UsePlaylistContextMediaOptions) => {
    const folderFiles = ref<FolderMediaFile[]>([]);
    const isLoadingFolder = ref(false);
    const folderError = ref(false);
    let loadGeneration = 0;
    let disposed = false;

    const folderName = computed(() =>
        currentPath.value.trim() ? playbackFolderName(currentPath.value) : "",
    );

    const load = async () => {
        const key = currentPath.value.trim();
        const generation = ++loadGeneration;
        folderFiles.value = [];
        folderError.value = false;
        if (!key) {
            isLoadingFolder.value = false;
            return;
        }
        isLoadingFolder.value = true;
        try {
            const files = await listPlaybackSourceFolder(key);
            if (generation !== loadGeneration || disposed) return;
            const usable = files.length
                ? files
                : collectKnownSiblingFiles(
                      key,
                      libraryItems.value,
                      historyEntries.value,
                  );
            folderFiles.value = usable;
        } catch {
            if (generation !== loadGeneration || disposed) return;
            folderError.value = true;
            folderFiles.value = collectKnownSiblingFiles(
                key,
                libraryItems.value,
                historyEntries.value,
            );
        } finally {
            if (generation === loadGeneration) isLoadingFolder.value = false;
        }
    };

    watch(
        [() => currentPath.value, () => libraryItems.value.length],
        () => {
            void load();
        },
        { immediate: true },
    );

    const ratios = computed(() => ratioByPathFromHistory(historyEntries.value));

    const getRatio = (path: string) =>
        ratios.value.get(normalizePlaybackKey(path)) ?? 0;

    const folderEntries = computed<PlaylistContextEntry[]>(() =>
        folderFiles.value.map((file) => ({
            path: file.playbackKey,
            title: file.title?.trim() || playbackFileName(file.playbackKey),
            playedRatio: getRatio(file.playbackKey),
        })),
    );

    const relatedEntries = computed<PlaylistContextEntry[]>(() => {
        const key = currentPath.value.trim();
        if (!key) return [];
        const matches = findRelatedMedia(
            { path: key },
            folderFiles.value.map((file) => ({
                path: file.playbackKey,
                title: file.title,
            })),
            { folderName: folderName.value },
        );
        return matches.map((match) => ({
            path: match.path,
            title: match.title?.trim() || playbackFileName(match.path),
            playedRatio: getRatio(match.path),
            cue: match.cue,
        }));
    });

    const hasRelatedMatches = computed(
        () =>
            relatedEntries.value.filter((entry) => entry.cue !== "Playing now").length >
            0,
    );

    watch(
        () => currentPath.value,
        (value) => {
            if (!value.trim()) {
                loadGeneration += 1;
                folderFiles.value = [];
                isLoadingFolder.value = false;
                folderError.value = false;
            }
        },
    );

    const dispose = () => {
        disposed = true;
        loadGeneration += 1;
    };

    return {
        folderEntries,
        relatedEntries,
        hasRelatedMatches,
        folderName,
        folderItems: folderFiles,
        isLoadingFolder,
        folderError,
        reloadFolder: load,
        dispose,
    };
};
