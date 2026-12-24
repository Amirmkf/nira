<script setup lang="ts">
import { computed, type Directive, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import MediaLocationsModal from "../components/MediaLocationsModal.vue";
import {
    getHomeViewScrollKey,
    useBrowseLocationState,
} from "../composables/useBrowseLocationState";
import { useHomeTour } from "../composables/useHomeTour";
import { useMediaLibrary } from "../composables/useMediaLibrary";
import {
    useMediaThumbnails,
    type ThumbnailRequest,
} from "../composables/useMediaThumbnails";
import { settingsLocale, translateSettingsText } from "../i18n";
import type { HistoryEntry } from "../types/history";
import type { MediaLibraryItem, MediaLocation } from "../types/mediaLibrary";
import { formatMonthDay } from "../utils/formatMonthDay";
import { formatTime } from "../utils/formatTime";
import { getPathDisplayName } from "../utils/getPathDisplayName";
import {
    getPlaybackDisplayNamePath,
    getPlaybackProtocolId,
} from "../utils/playbackDisplay";

const isAndroidPlatform =
    typeof navigator !== "undefined" && /\bandroid\b/i.test(navigator.userAgent);

const props = defineProps<{
    isFileLoaded: boolean;
    hover: boolean;
    history: HistoryEntry[];
    favoritePaths: string[];
}>();

const emit = defineEmits<{
    (e: "open-file-picker"): void;
    (e: "update:hover", value: boolean): void;
    (e: "play-history", entry: HistoryEntry): void;
    (e: "play-library-item", item: MediaLibraryItem): void;
    (e: "play-folder", paths: string[]): void;
    (e: "toggle-favorite", item: MediaLibraryItem): void;
}>();

const tr = (text: string): string =>
    translateSettingsText(settingsLocale.value, text);

const {
    locations,
    items,
    isLoading,
    hasInitialized,
    isScanningAny,
    scanProgressByLocation,
    isScanningLocation,
    ensureLoaded,
    scanLocation,
    scanAllLocations,
} = useMediaLibrary();

const browseLocation = useBrowseLocationState();
const homeTour = useHomeTour();
const savedHomeState = browseLocation.getHomeState();

const panelEl = ref<HTMLElement | null>(null);
const activeTab = ref<"recent" | "folders">(savedHomeState.activeTab);
const sourceFilter = ref<
    "all" | "local_folder" | "network_share" | "custom_path"
    >(savedHomeState.sourceFilter);
const searchQuery = ref(savedHomeState.searchQuery);
const selectedLocationId = ref<string | null>(savedHomeState.selectedLocationId);
const currentRelativeFolder = ref(savedHomeState.currentRelativeFolder);
const isManageModalOpen = ref(false);

const onOpenHomeGuide = () => {
    if (props.isFileLoaded || isManageModalOpen.value) return;
    homeTour.startTour(locations.value.length > 0);
};

watch(isManageModalOpen, (open) => {
    if (open) {
        homeTour.cancelPendingAutoStart();
        if (homeTour.isActive.value) {
            homeTour.dismissTour(false);
        }
    }
});
const favoriteKeySet = computed(
    () => new Set(props.favoritePaths.map((path) => path.trim())),
);
const isFavoritedItem = (item: MediaLibraryItem) =>
    favoriteKeySet.value.has(item.playbackKey.trim());

const currentViewScrollKey = () =>
    getHomeViewScrollKey(
        activeTab.value,
        selectedLocationId.value,
        currentRelativeFolder.value,
    );

let restoreScrollRafId: number | null = null;
let pendingScrollRestore = true;
let isRestoringScroll = false;

const cancelPendingScrollRestore = () => {
    if (restoreScrollRafId !== null && typeof window !== "undefined") {
        window.cancelAnimationFrame(restoreScrollRafId);
        restoreScrollRafId = null;
    }
};

const saveCurrentHomeState = (immediate = false) => {
    const viewKey = currentViewScrollKey();
    browseLocation.updateHomeState(
        {
            activeTab: activeTab.value,
            sourceFilter: sourceFilter.value,
            searchQuery: searchQuery.value,
            selectedLocationId: selectedLocationId.value,
            currentRelativeFolder: currentRelativeFolder.value,
            renderLimit: renderLimit.value,
        },
        immediate,
    );
    if (panelEl.value && !isRestoringScroll) {
        browseLocation.setHomeScrollTop(viewKey, panelEl.value.scrollTop, immediate);
    }
};

const onPanelScroll = () => {
    if (!panelEl.value || isRestoringScroll || isLoading.value) return;
    browseLocation.setHomeScrollTop(currentViewScrollKey(), panelEl.value.scrollTop);
};

const restoreScrollForCurrentView = () => {
    if (!panelEl.value || isLoading.value || !pendingScrollRestore) return;
    const targetTop = browseLocation.getHomeScrollTop(currentViewScrollKey());
    cancelPendingScrollRestore();
    isRestoringScroll = true;
    void nextTick(() => {
        if (typeof window === "undefined") {
            if (panelEl.value) panelEl.value.scrollTop = targetTop;
            isRestoringScroll = false;
            pendingScrollRestore = false;
            return;
        }
        restoreScrollRafId = window.requestAnimationFrame(() => {
            restoreScrollRafId = null;
            if (panelEl.value) {
                panelEl.value.scrollTop = targetTop;
            }
            isRestoringScroll = false;
            pendingScrollRestore = false;
        });
    });
};

const onPlayHistoryEntry = (entry: HistoryEntry) => {
    saveCurrentHomeState(true);
    emit("play-history", entry);
};

const onPlayLibraryItemClick = (item: MediaLibraryItem) => {
    saveCurrentHomeState(true);
    emit("play-library-item", item);
};

const scheduleHomeTourIfReady = () => {
    homeTour.scheduleAutoStart(
        () => locations.value.length > 0,
        () =>
            !props.isFileLoaded &&
            !isManageModalOpen.value &&
            !isLoading.value &&
            !document.hidden,
    );
};

onMounted(() => {
    void ensureLoaded().then(() => {
        if (!isLoading.value) {
            restoreScrollForCurrentView();
            scheduleHomeTourIfReady();
        }
    });
    if (!isLoading.value && hasInitialized.value) {
        restoreScrollForCurrentView();
        scheduleHomeTourIfReady();
    }
});

watch(isLoading, (loading) => {
    if (!loading) {
        restoreScrollForCurrentView();
        scheduleHomeTourIfReady();
    }
});

watch(locations, (nextLocations) => {
    if (!hasInitialized.value) return;
    if (
        selectedLocationId.value &&
        !nextLocations.some((loc) => loc.id === selectedLocationId.value)
    ) {
        selectedLocationId.value = null;
        currentRelativeFolder.value = "";
    }
});

watch(
    [activeTab, selectedLocationId, currentRelativeFolder],
    ([nextTab, nextLoc, nextFolder], [prevTab, prevLoc, prevFolder]) => {
        if (panelEl.value && !isRestoringScroll) {
            const prevKey = getHomeViewScrollKey(prevTab, prevLoc, prevFolder);
            browseLocation.setHomeScrollTop(prevKey, panelEl.value.scrollTop);
        }
        browseLocation.updateHomeState({
            activeTab: nextTab,
            selectedLocationId: nextLoc,
            currentRelativeFolder: nextFolder,
        });
        pendingScrollRestore = true;
        restoreScrollForCurrentView();
    },
);

watch([sourceFilter, searchQuery], ([nextFilter, nextQuery]) => {
    browseLocation.updateHomeState({
        sourceFilter: nextFilter,
        searchQuery: nextQuery,
    });
});

const locationById = computed(() => {
    const map = new Map<string, MediaLocation>();
    for (const loc of locations.value) {
        map.set(loc.id, loc);
    }
    return map;
});

const normalizedQuery = computed(() => searchQuery.value.trim().toLowerCase());

interface PosterTheme {
    bgStyle: string;
    accentColor: string;
    monogram: string;
}

const POSTER_PALETTES = [
    ["#18181d", "#0c0c10", "#fafafa"],
    ["#1c1d22", "#101116", "#e4e4e7"],
    ["#17181c", "#0b0b0f", "#f4f4f5"],
    ["#1f2026", "#121318", "#d4d4d8"],
    ["#15161a", "#09090c", "#fafafa"],
    ["#1b1d24", "#0f1015", "#e4e4e7"],
] as const;

const hashSeed = (input: string): number => {
    let hash = 2166136261;
    for (let i = 0; i < input.length; i += 1) {
        hash ^= input.charCodeAt(i);
        hash = Math.imul(hash, 16777619);
    }
    return hash >>> 0;
};

const getPosterTheme = (
    seed: string,
    title: string,
    kind: MediaLibraryItem["mediaKind"] | "history",
): PosterTheme => {
    const hash = hashSeed(seed || title);
    const palette = POSTER_PALETTES[hash % POSTER_PALETTES.length];
    const angle = 135 + (hash % 30);
    const cleanTitle = title.trim();
    const firstWord = cleanTitle.split(/[\s._-]+/).find(Boolean) ?? "V";
    const monogram =
        kind === "audio"
        ? "AUD"
        : kind === "stream"
        ? "LIVE"
        : firstWord.slice(0, 2).toUpperCase();
    return {
        bgStyle: `linear-gradient(${angle}deg, ${palette[0]} 0%, ${palette[1]} 100%)`,
        accentColor: palette[2],
        monogram,
    };
};

const getHistoryEntryProtocolLabel = (path: string): string => {
    const protocolId = getPlaybackProtocolId(path);
    if (protocolId === "webdav") return "WebDAV";
    if (protocolId === "dlna") return "DLNA";
    if (protocolId === "smb") return "SMB";
    if (protocolId === "local") return tr("Local");
    return protocolId.toUpperCase();
};

const spotlightEntry = computed(() => {
    const candidate =
        props.history.find((entry) => {
            if (entry.isLivePlayback) return false;
            const duration = Number.isFinite(entry.duration) ? entry.duration : 0;
            if (!Number.isFinite(entry.lastPosition) || entry.lastPosition <= 5) {
                return false;
            }
            if (duration > 0 && (entry.lastPosition / duration) * 100 >= 96) {
                return false;
            }
            return true;
        }) ?? props.history[0] ?? null;

    if (!candidate) return null;

    const title =
        candidate.title?.trim() ||
        getPathDisplayName(
            getPlaybackDisplayNamePath(candidate.path),
            candidate.path,
        );
    const duration = Number.isFinite(candidate.duration) ? candidate.duration : 0;
    const position = Number.isFinite(candidate.lastPosition) ? candidate.lastPosition : 0;
    const progressPercent =
        candidate.isLivePlayback
        ? 0
        : duration > 0
        ? Math.max(0, Math.min(100, (position / duration) * 100))
        : 0;
    const timePart = candidate.isLivePlayback
        ? tr("Live")
        : duration > 0
        ? `${formatTime(position)} / ${formatTime(duration)}`
        : formatTime(position);
    const metaSegments = [
        timePart,
        getHistoryEntryProtocolLabel(candidate.path),
    ];
    if (progressPercent > 0 && duration > 0) {
        metaSegments.push(`${Math.round(progressPercent)}%`);
    }

    return {
        entry: candidate,
        title,
        progressPercent,
        metaLine: metaSegments.join(" · "),
        poster: getPosterTheme(candidate.path, title, candidate.isLivePlayback ? "stream" : "history"),
    };
});

const continueWatchingItems = computed(() => {
    const result: Array<{
        entry: HistoryEntry;
        title: string;
        progressPercent: number;
        metaLine: string;
        poster: PosterTheme;
    }> = [];

    for (const entry of props.history) {
        if (entry.isLivePlayback) continue;
        if (!Number.isFinite(entry.lastPosition) || entry.lastPosition <= 5) {
            continue;
        }
        const duration = Number.isFinite(entry.duration) ? entry.duration : 0;
        const progressPercent =
            duration > 0
            ? Math.max(
                0,
                Math.min(100, (entry.lastPosition / duration) * 100),
            )
            : 0;
        if (duration > 0 && progressPercent >= 96) {
            continue;
        }

        const title =
            entry.title?.trim() ||
            getPathDisplayName(
                getPlaybackDisplayNamePath(entry.path),
                entry.path,
            );

        const protocolId = getPlaybackProtocolId(entry.path);
        const protocolLabel =
            protocolId === "webdav"
            ? "WebDAV"
            : protocolId === "dlna"
            ? "DLNA"
            : protocolId === "smb"
            ? "SMB"
            : protocolId === "local"
            ? tr("Local")
            : protocolId.toUpperCase();

        const positionText = formatTime(entry.lastPosition);
        const timePart =
            duration > 0
            ? `${positionText} / ${formatTime(duration)}`
            : positionText;
        const metaLine = `${timePart} · ${protocolLabel}`;

        result.push({
            entry,
            title,
            progressPercent,
            metaLine,
            poster: getPosterTheme(entry.path, title, "history"),
        });
        if (result.length >= 12) break;
    }

    return result;
});

const filteredItems = computed(() => {
    const query = normalizedQuery.value;
    const filter = sourceFilter.value;
    return items.value.filter((item) => {
        if (filter !== "all" && item.sourceType !== filter) {
            return false;
        }
        if (!query) return true;
        const locLabel = locationById.value.get(item.locationId)?.label ?? "";
        return (
            item.title.toLowerCase().includes(query) ||
            item.fileName.toLowerCase().includes(query) ||
            item.relativeFolder.toLowerCase().includes(query) ||
            locLabel.toLowerCase().includes(query)
        );
    });
});

const renderLimit = ref(savedHomeState.renderLimit);
const mountedCardIds = ref<Set<string>>(new Set());

watch([sourceFilter, searchQuery], () => {
    renderLimit.value = 60;
    mountedCardIds.value = new Set();
    browseLocation.updateHomeState({ renderLimit: 60 });
});

watch(renderLimit, (nextLimit) => {
    browseLocation.updateHomeState({ renderLimit: nextLimit });
});

const visibleFilteredItems = computed(() =>
    filteredItems.value.slice(0, renderLimit.value),
                                     );

const hasMoreFilteredItems = computed(
    () => renderLimit.value < filteredItems.value.length,
);

const selectedLocation = computed(
    () =>
        (selectedLocationId.value
         ? locationById.value.get(selectedLocationId.value)
         : null) ?? null,
);

const rootLocationsFiltered = computed(() => {
    const query = normalizedQuery.value;
    const filter = sourceFilter.value;
    return locations.value.filter((loc) => {
        if (!loc.enabled) return false;
        if (filter !== "all" && loc.sourceType !== filter) return false;
        if (!query) return true;
        return (
            loc.label.toLowerCase().includes(query) ||
            loc.pathOrUrl.toLowerCase().includes(query)
        );
    });
});

const locationScopedItems = computed(() => {
    if (activeTab.value !== "folders") return [];
    if (!selectedLocationId.value) return [];
    const query = normalizedQuery.value;
    return items.value.filter((item) => {
        if (item.locationId !== selectedLocationId.value) return false;
        if (!query) return true;
        return (
            item.title.toLowerCase().includes(query) ||
            item.fileName.toLowerCase().includes(query) ||
            item.relativeFolder.toLowerCase().includes(query)
        );
    });
});

const currentFolderChildren = computed(() => {
    if (activeTab.value !== "folders") {
        return { subfolders: [], files: [] };
    }
    if (!selectedLocationId.value) {
        return {
            subfolders: [] as Array<{
                name: string;
                fullRelativePath: string;
                itemCount: number;
            }>,
            files: [] as MediaLibraryItem[],
        };
    }

    const prefix = currentRelativeFolder.value;
    const folderCounts = new Map<string, number>();
    const files: MediaLibraryItem[] = [];

    for (const item of locationScopedItems.value) {
        const rel = item.relativeFolder;
        if (rel === prefix) {
            files.push(item);
            continue;
        }
        if (!prefix) {
            if (rel) {
                const topSegment = rel.split("/")[0];
                if (topSegment) {
                    folderCounts.set(
                        topSegment,
                        (folderCounts.get(topSegment) ?? 0) + 1,
                    );
                }
            }
            continue;
        }
        if (rel.startsWith(`${prefix}/`)) {
            const remainder = rel.slice(prefix.length + 1);
            const nextSegment = remainder.split("/")[0];
            if (nextSegment) {
                folderCounts.set(
                    nextSegment,
                    (folderCounts.get(nextSegment) ?? 0) + 1,
                );
            }
        }
    }

    const subfolders = Array.from(folderCounts.entries())
        .map(([name, itemCount]) => ({
            name,
            fullRelativePath: prefix ? `${prefix}/${name}` : name,
            itemCount,
        }))
        .sort((a, b) =>
            a.name.localeCompare(b.name, undefined, {
                numeric: true,
                sensitivity: "base",
            }),
             );

    files.sort((a, b) =>
        a.title.localeCompare(b.title, undefined, {
            numeric: true,
            sensitivity: "base",
        }),
              );

    return { subfolders, files };
});

const currentFolderPlayablePaths = computed(() => {
    if (activeTab.value !== "folders") return [];
    if (!selectedLocationId.value) return [];
    const prefix = currentRelativeFolder.value;
    const matching = locationScopedItems.value
        .filter((item) => {
            if (!prefix) return true;
            return (
                item.relativeFolder === prefix ||
                item.relativeFolder.startsWith(`${prefix}/`)
            );
        })
        .sort((a, b) => {
            const folderCmp = a.relativeFolder.localeCompare(
                b.relativeFolder,
                undefined,
                { numeric: true, sensitivity: "base" },
            );
            if (folderCmp !== 0) return folderCmp;
            return a.fileName.localeCompare(b.fileName, undefined, {
                numeric: true,
                sensitivity: "base",
            });
        });
    return matching.map((item) => item.playbackKey);
});

const folderBreadcrumbs = computed(() => {
    if (!currentRelativeFolder.value) return [];
    const segments = currentRelativeFolder.value.split("/").filter(Boolean);
    return segments.map((segment, index) => ({
        label: segment,
        path: segments.slice(0, index + 1).join("/"),
    }));
});

const formatFileSize = (sizeBytes: number | null): string => {
    if (sizeBytes === null || !Number.isFinite(sizeBytes) || sizeBytes <= 0) {
        return "";
    }
    if (sizeBytes < 1024) return `${sizeBytes} B`;
    const kb = sizeBytes / 1024;
    if (kb < 1024) return `${kb.toFixed(0)} KB`;
    const mb = kb / 1024;
    if (mb < 1024) return `${mb.toFixed(1)} MB`;
    const gb = mb / 1024;
    return `${gb.toFixed(2)} GB`;
};

const getSourceShortLabel = (
    sourceType: MediaLocation["sourceType"],
): string => {
    if (sourceType === "local_folder") return tr("Local");
    if (sourceType === "network_share") return tr("Network");
    return tr("Playlist");
};

const getMediaKindLabel = (kind: MediaLibraryItem["mediaKind"]): string => {
    if (kind === "audio") return tr("Audio");
    if (kind === "stream") return tr("Stream");
    return tr("Video");
};

const getItemMetaLine = (item: MediaLibraryItem): string => {
    const parts = [
        getMediaKindLabel(item.mediaKind),
        getSourceShortLabel(item.sourceType),
    ];
    if (item.extension) {
        parts.push(item.extension.toUpperCase());
    }
    const sizeText = formatFileSize(item.sizeBytes);
    if (sizeText) {
        parts.push(sizeText);
    }
    return parts.join(" · ");
};

const getItemFolderLabel = (item: MediaLibraryItem): string => {
    const rootLabel = locationById.value.get(item.locationId)?.label ?? "";
    if (rootLabel && item.relativeFolder) {
        return `${rootLabel} / ${item.relativeFolder}`;
    }
    return rootLabel || item.relativeFolder || item.displayPath;
};

const getLocationMetaLine = (loc: MediaLocation): string => {
    const parts = [getSourceShortLabel(loc.sourceType)];
    if (isScanningLocation(loc.id)) {
        const progress = scanProgressByLocation.value[loc.id];
        parts.push(
            progress && progress.status === "scanning"
            ? `${tr("Scanning…")} ${progress.foundItems}`
            : tr("Scanning…"),
        );
    } else {
        parts.push(
            `${loc.lastItemCount} ${tr(loc.lastItemCount === 1 ? "item" : "items")}`,
        );
        if (loc.lastScannedAt) {
            parts.push(`${tr("Scanned")} ${formatMonthDay(loc.lastScannedAt)}`);
        }
    }
    return parts.join(" · ");
};

const openLocationFolder = (locationId: string) => {
    selectedLocationId.value = locationId;
    currentRelativeFolder.value = "";
};

const resetFilters = () => {
    searchQuery.value = "";
    sourceFilter.value = "all";
};

const onPlayCurrentFolder = () => {
    const paths = currentFolderPlayablePaths.value;
    if (!paths.length) return;
    saveCurrentHomeState(true);
    emit("play-folder", paths);
};

const onFavoriteItem = (item: MediaLibraryItem) => {
    emit("toggle-favorite", item);
};

const {
    requestThumbnail,
    getThumbnailUrl,
    markThumbnailFailed,
} = useMediaThumbnails();

const libraryItemByKey = computed(() => {
    const map = new Map<string, MediaLibraryItem>();
    for (const item of items.value) {
        const key = item.playbackKey.trim();
        if (key && !map.has(key)) {
            map.set(key, item);
        }
    }
    return map;
});

const getHistoryModifiedAt = (path: string): number | null =>
    libraryItemByKey.value.get(path.trim())?.modifiedAt ?? null;

const getHistoryThumbnail = (path: string): string | null =>
    getThumbnailUrl(path, getHistoryModifiedAt(path));

const getLibraryItemThumbnail = (item: MediaLibraryItem): string | null =>
    getThumbnailUrl(item.playbackKey, item.modifiedAt);

const onThumbnailError = (playbackKey: string, modifiedAt?: number | null) => {
    markThumbnailFailed(playbackKey, modifiedAt);
};

const spotlightThumbnail = computed(() =>
    spotlightEntry.value
    ? getHistoryThumbnail(spotlightEntry.value.entry.path)
    : null,
                                   );

watch(
    [spotlightEntry, continueWatchingItems, libraryItemByKey],
    ([spotlight, cwItems]) => {
        if (spotlight) {
            requestThumbnail(
                {
                    playbackKey: spotlight.entry.path,
                    modifiedAt: getHistoryModifiedAt(spotlight.entry.path),
                    mediaKind: spotlight.entry.isLivePlayback ? "stream" : null,
                },
                "high",
            );
        }
        for (const cwItem of cwItems) {
            requestThumbnail(
                {
                    playbackKey: cwItem.entry.path,
                    modifiedAt: getHistoryModifiedAt(cwItem.entry.path),
                    mediaKind: cwItem.entry.isLivePlayback ? "stream" : null,
                },
                "high",
            );
        }
    },
    { immediate: true },
);

const observedThumbRequests = new WeakMap<Element, ThumbnailRequest>();
const thumbObserver =
    typeof IntersectionObserver !== "undefined"
    ? new IntersectionObserver(
        (entries, observer) => {
            for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                const req = observedThumbRequests.get(entry.target);
                if (req) {
                    requestThumbnail(req, "normal");
                }
                observer.unobserve(entry.target);
                observedThumbRequests.delete(entry.target);
            }
        },
        { rootMargin: "240px 0px" },
    )
    : null;

const vThumbObserve: Directive<HTMLElement, ThumbnailRequest | null> = {
    mounted(el, binding) {
        const req = binding.value;
        if (!req || req.mediaKind === "audio") return;
        if (!thumbObserver) {
            requestThumbnail(req, "normal");
            return;
        }
        observedThumbRequests.set(el, req);
        thumbObserver.observe(el);
    },
    updated(el, binding) {
        const req = binding.value;
        if (!req || req.mediaKind === "audio") {
            thumbObserver?.unobserve(el);
            observedThumbRequests.delete(el);
            return;
        }
        const prev = observedThumbRequests.get(el);
        if (
            prev &&
            prev.playbackKey === req.playbackKey &&
            prev.modifiedAt === req.modifiedAt
        ) {
            return;
        }
        if (!thumbObserver) {
            requestThumbnail(req, "normal");
            return;
        }
        observedThumbRequests.set(el, req);
        thumbObserver.observe(el);
    },
    unmounted(el) {
        thumbObserver?.unobserve(el);
        observedThumbRequests.delete(el);
    },
};

const observedCardMounts = new WeakMap<Element, string>();
const cardMountObserver =
    typeof IntersectionObserver !== "undefined"
    ? new IntersectionObserver(
        (entries, observer) => {
            for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                const id = observedCardMounts.get(entry.target);
                if (id) {
                    const next = new Set(mountedCardIds.value);
                    next.add(id);
                    mountedCardIds.value = next;
                }
                observer.unobserve(entry.target);
                observedCardMounts.delete(entry.target);
            }
        },
        { rootMargin: "200px 0px" },
    )
    : null;

const vCardMount: Directive<HTMLElement, string | null> = {
    mounted(el, binding) {
        const id = binding.value;
        if (!id) return;
        if (!cardMountObserver) {
            const next = new Set(mountedCardIds.value);
            next.add(id);
            mountedCardIds.value = next;
            return;
        }
        observedCardMounts.set(el, id);
        cardMountObserver.observe(el);
    },
    updated(el, binding) {
        const id = binding.value;
        if (!id) {
            cardMountObserver?.unobserve(el);
            observedCardMounts.delete(el);
            return;
        }
        if (mountedCardIds.value.has(id)) {
            cardMountObserver?.unobserve(el);
            observedCardMounts.delete(el);
            return;
        }
        const prev = observedCardMounts.get(el);
        if (prev === id) return;
        if (prev) {
            cardMountObserver?.unobserve(el);
            observedCardMounts.delete(el);
        }
        if (!cardMountObserver) {
            const next = new Set(mountedCardIds.value);
            next.add(id);
            mountedCardIds.value = next;
            return;
        }
        observedCardMounts.set(el, id);
        cardMountObserver.observe(el);
    },
    unmounted(el) {
        cardMountObserver?.unobserve(el);
        observedCardMounts.delete(el);
    },
};

const loadMoreObserver =
    typeof IntersectionObserver !== "undefined"
    ? new IntersectionObserver(
        (entries) => {
            for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                if (hasMoreFilteredItems.value) {
                    renderLimit.value = Math.min(
                        renderLimit.value + 60,
                        filteredItems.value.length,
                    );
                }
            }
        },
        { rootMargin: "400px 0px" },
    )
    : null;

const vLoadMoreSentinel: Directive<HTMLElement, null> = {
    mounted(el) {
        if (!loadMoreObserver) {
            renderLimit.value = filteredItems.value.length;
            return;
        }
        loadMoreObserver.observe(el);
    },
    unmounted(el) {
        loadMoreObserver?.unobserve(el);
    },
};

onBeforeUnmount(() => {
    homeTour.cancelPendingAutoStart();
    if (homeTour.isActive.value) {
        homeTour.dismissTour(false);
    }
    saveCurrentHomeState(true);
    cancelPendingScrollRestore();
    thumbObserver?.disconnect();
    cardMountObserver?.disconnect();
    loadMoreObserver?.disconnect();
});

const hasLocations = computed(() => locations.value.length > 0);
const sourceFilterOptions: Array<{
    id: "all" | "local_folder" | "network_share" | "custom_path";
    label: string;
}> = [
    { id: "all", label: "All" },
    { id: "local_folder", label: "Local" },
    { id: "network_share", label: "Network" },
    { id: "custom_path", label: "Playlists" },
];
</script>

<template>
    <div
        ref="panelEl"
        class="home-panel panel"
        @scroll.passive="onPanelScroll"
        @mouseenter="emit('update:hover', true)"
        @mouseleave="emit('update:hover', false)"
        >
        <header class="home-header">
            <div class="home-header__title-group">
                <div class="home-header__heading-col">
                    <h1 class="panel__title home-header__title">
                        {{ tr("Home") }}
                    </h1>
                    <span v-if="hasLocations" class="home-header__stats">
                        {{ locations.length }}
                        {{ tr(locations.length === 1 ? "location" : "locations") }}
                        ·
                        {{ items.length }}
                        {{ tr(items.length === 1 ? "item" : "items") }}
                    </span>
                </div>
            </div>

            <div class="home-header__actions">
                <div v-if="hasLocations" class="home-header__search-wrap">
                    <svg
                        class="home-header__search-icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true"
                        >
                        <circle cx="11" cy="11" r="7" />
                        <path d="M21 21l-4.35-4.35" />
                    </svg>
                    <input
                        v-model="searchQuery"
                        class="panel__input home-header__search-input"
                        type="search"
                        :placeholder="tr('Search library...')"
                        :aria-label="tr('Search library...')"
                        />
                </div>

                <button
                    class="panel__action panel__action--ghost home-header__btn"
                    type="button"
                    data-tour-target="home-manage-locations"
                    @click="isManageModalOpen = true"
                    >
                    {{ tr("Manage Locations") }}
                </button>

                <button
                    v-if="hasLocations"
                    class="panel__action panel__action--ghost home-header__btn"
                    type="button"
                    :disabled="isScanningAny"
                    @click="scanAllLocations"
                    >
                    {{ isScanningAny ? tr("Scanning…") : tr("Rescan") }}
                </button>

                <button
                    class="panel__action panel__action--accent home-header__btn"
                    type="button"
                    data-tour-target="home-choose-files"
                    @click="emit('open-file-picker')"
                    >
                    {{ tr("Choose Files") }}
                </button>

                <button
                    class="panel__action panel__action--ghost home-header__guide-btn"
                    type="button"
                    :title="tr('Home guide')"
                    :aria-label="tr('Open Home guide')"
                    @click="onOpenHomeGuide"
                    >
                    <svg
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.9"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true"
                        >
                        <circle cx="12" cy="12" r="9" />
                        <path d="M9.6 9.4a2.5 2.5 0 0 1 4.8.9c0 1.7-2.4 2.1-2.4 3.6" />
                        <circle cx="12" cy="17" r="0.6" fill="currentColor" stroke="none" />
                    </svg>
                </button>
            </div>
        </header>

        <section v-if="spotlightEntry" class="home-spotlight">
            <div class="home-spotlight__card">
                <div class="home-spotlight__body">
                    <div class="home-spotlight__eyebrow">
                        <span
                            v-if="spotlightEntry.entry.isLivePlayback"
                            class="home-spotlight__live-dot"
                            aria-hidden="true"
                            ></span>
                        <span>{{ tr("Resume Playback") }}</span>
                    </div>
                    <h2 class="home-spotlight__title" :title="spotlightEntry.title">
                        {{ spotlightEntry.title }}
                    </h2>
                    <div class="home-spotlight__meta">
                        {{ spotlightEntry.metaLine }}
                    </div>
                    <div
                        v-if="spotlightEntry.progressPercent > 0"
                        class="home-spotlight__progress"
                        aria-hidden="true"
                        >
                        <div
                            class="home-spotlight__progress-bar"
                            :style="{ width: `${spotlightEntry.progressPercent}%` }"
                            ></div>
                    </div>
                    <div class="home-spotlight__actions">
                        <button
                            type="button"
                            class="panel__action panel__action--accent home-spotlight__btn"
                            @click="onPlayHistoryEntry(spotlightEntry.entry)"
                            >
                            <svg
                                class="home-spotlight__btn-icon"
                                viewBox="0 0 24 24"
                                fill="currentColor"
                                aria-hidden="true"
                                >
                                <path d="M8 5.5v13l10.5-6.5z" />
                            </svg>
                            <span>{{ tr("Resume") }}</span>
                        </button>
                        <button
                            type="button"
                            class="panel__action panel__action--ghost home-spotlight__btn"
                            @click="emit('open-file-picker')"
                            >
                            {{ tr("Choose Files") }}
                        </button>
                    </div>
                </div>
                <button
                    type="button"
                    class="home-spotlight__frame"
                    :style="{ background: spotlightEntry.poster.bgStyle }"
                    :aria-label="tr('Resume')"
                    @click="onPlayHistoryEntry(spotlightEntry.entry)"
                    >
                    <img
                        v-if="spotlightThumbnail"
                        :src="spotlightThumbnail"
                        alt=""
                        class="home-spotlight__thumb"
                        decoding="async"
                        @error="
                        onThumbnailError(
                            spotlightEntry.entry.path,
                            getHistoryModifiedAt(spotlightEntry.entry.path),
                        )
                        "
                        />
                    <div
                        v-if="!spotlightThumbnail"
                        class="home-cw__artwork-grid"
                        aria-hidden="true"
                        ></div>
                    <span
                        v-if="!spotlightThumbnail"
                        class="home-spotlight__monogram"
                        aria-hidden="true"
                        >
                        {{ spotlightEntry.poster.monogram }}
                    </span>
                    <div class="home-spotlight__scrim" aria-hidden="true"></div>
                    <span class="home-spotlight__play-circle" aria-hidden="true">
                        <svg viewBox="0 0 24 24" fill="currentColor">
                            <path d="M8 5.5v13l10.5-6.5z" />
                        </svg>
                    </span>
                </button>
            </div>
        </section>

        <section v-if="continueWatchingItems.length" class="home-section">
            <div class="home-section__head">
                <h2 class="home-section__title">
                    {{ tr("Continue Watching") }}
                </h2>
                <span class="home-section__count">
                    {{ continueWatchingItems.length }}
                </span>
            </div>

            <div class="home-cw__row">
                <button
                    v-for="item in continueWatchingItems"
                    :key="item.entry.path"
                    type="button"
                    class="home-cw__card"
                    @click="onPlayHistoryEntry(item.entry)"
                    >
                    <div
                        class="home-cw__artwork"
                        :style="{ background: item.poster.bgStyle }"
                        >
                        <img
                            v-if="getHistoryThumbnail(item.entry.path)"
                            :src="getHistoryThumbnail(item.entry.path)!"
                            alt=""
                            class="home-cw__thumb"
                            decoding="async"
                            @error="
                            onThumbnailError(
                                item.entry.path,
                                getHistoryModifiedAt(item.entry.path),
                            )
                            "
                            />
                        <div
                            v-if="!getHistoryThumbnail(item.entry.path)"
                            class="home-cw__artwork-grid"
                            aria-hidden="true"
                            ></div>
                        <span
                            v-if="!getHistoryThumbnail(item.entry.path)"
                            class="home-cw__monogram"
                            :style="{ color: item.poster.accentColor }"
                            aria-hidden="true"
                            >
                            {{ item.poster.monogram }}
                        </span>
                        <span class="home-cw__play-badge" aria-hidden="true">
                            <svg viewBox="0 0 24 24" fill="currentColor">
                                <path d="M8 5.5v13l10.5-6.5z" />
                            </svg>
                        </span>
                        <div class="home-cw__scrim" aria-hidden="true"></div>
                        <div class="home-cw__progress-track" aria-hidden="true">
                            <div
                                class="home-cw__progress-bar"
                                :style="{ width: `${item.progressPercent}%` }"
                                ></div>
                        </div>
                    </div>

                    <div class="home-cw__body">
                        <div class="home-cw__title" :title="item.title">
                            {{ item.title }}
                        </div>
                        <div class="home-cw__meta">{{ item.metaLine }}</div>
                    </div>
                </button>
            </div>
        </section>

        <section v-if="!hasLocations && !isLoading" class="home-onboarding">
            <div class="home-onboarding__card" data-tour-target="home-onboarding">
                <!-- <div class="home-onboarding__emblem" aria-hidden="true">
                <svg viewBox="0 0 40 40" fill="none">
                <rect
                x="2"
                y="2"
                width="36"
                height="36"
                rx="10"
                stroke="currentColor"
                stroke-opacity="0.2"
                stroke-width="1.5"
                />
                <path
                d="M13 27V13L27 27V13"
                stroke="var(--nira-gold, #f2b705)"
                stroke-width="3"
                stroke-linecap="round"
                stroke-linejoin="round"
                />
            </svg>
            </div> -->
                <div class="home-onboarding__copy">
                    <h2 class="home-onboarding__headline">
                        {{
                        isAndroidPlatform
                        ? tr("Build your media library or open videos")
                        : tr(
                            "Add folders to build your library, or drop files to play",
                        )
                        }}
                    </h2>
                    <p class="home-onboarding__subtext">
                        {{
                        tr(
                            "Connect local folders, saved SMB / WebDAV / DLNA shares, stream paths, or playlists. Scan manually anytime with no background slowdown.",
                        )
                        }}
                    </p>
                </div>

                <div class="home-onboarding__actions">
                    <button
                        type="button"
                        class="panel__action panel__action--accent home-onboarding__btn"
                        @click="isManageModalOpen = true"
                        >
                        {{ tr("Add Media Location") }}
                    </button>
                    <button
                        type="button"
                        class="panel__action panel__action--ghost home-onboarding__btn"
                        @click="emit('open-file-picker')"
                        >
                        {{ tr("Choose Files") }}
                    </button>
                </div>
            </div>
        </section>

        <section v-else class="home-section home-section--library">
            <div class="home-library__toolbar" data-tour-target="home-library-tabs">
                <div
                    class="panel__tabs"
                    role="tablist"
                    :aria-label="tr('Library view')"
                    >
                    <button
                        class="panel__tab"
                        :class="{ 'panel__tab--active': activeTab === 'recent' }"
                        type="button"
                        role="tab"
                        :aria-selected="activeTab === 'recent'"
                        @click="activeTab = 'recent'"
                        >
                        {{ tr("Recently Added") }}
                    </button>
                    <button
                        class="panel__tab"
                        :class="{
                            'panel__tab--active': activeTab === 'folders',
                        }"
                        type="button"
                        role="tab"
                        :aria-selected="activeTab === 'folders'"
                        @click="activeTab = 'folders'"
                        >
                        {{ tr("Folders") }}
                    </button>
                </div>

                <div class="home-library__filters">
                    <div
                        class="panel__tabs"
                        role="tablist"
                        :aria-label="tr('Filter media source')"
                        >
                        <button
                            v-for="filter in sourceFilterOptions"
                            :key="filter.id"
                            class="panel__tab"
                            :class="{
                                'panel__tab--active':
                                    sourceFilter === filter.id,
                            }"
                            type="button"
                            role="tab"
                            :aria-selected="sourceFilter === filter.id"
                            @click="sourceFilter = filter.id"
                            >
                            {{ tr(filter.label) }}
                        </button>
                    </div>
                </div>
            </div>

            <div v-if="isLoading" class="panel__skeleton home-library__skeleton">
                <div class="panel__skeleton-row"></div>
                <div class="panel__skeleton-row"></div>
                <div class="panel__skeleton-row"></div>
            </div>

            <template v-else-if="activeTab === 'recent'">
                <div v-if="!filteredItems.length" class="home-empty">
                    <div class="home-empty__title">
                        {{
                        items.length
                        ? tr("No matching media found")
                        : isScanningAny
                        ? tr("Scanning your media locations…")
                        : tr("No scanned media yet")
                        }}
                    </div>
                    <div class="home-empty__body">
                        {{
                        items.length
                        ? tr(
                            "Try clearing your search or switching the source filter.",
                        )
                        : tr(
                            "Click Rescan to index playable video and audio files from your added locations.",
                        )
                        }}
                    </div>
                    <div class="home-empty__actions">
                        <button
                            v-if="items.length"
                            class="panel__action panel__action--ghost home-header__btn"
                            type="button"
                            @click="resetFilters"
                            >
                            {{ tr("Reset Filters") }}
                        </button>
                        <button
                            v-else
                            class="panel__action panel__action--accent home-header__btn"
                            type="button"
                            :disabled="isScanningAny"
                            @click="scanAllLocations"
                            >
                            {{ isScanningAny ? tr("Scanning…") : tr("Rescan") }}
                        </button>
                    </div>
                </div>

                <div v-else class="home-grid">
                    <div
                        v-for="item in visibleFilteredItems"
                        :key="item.id"
                        v-thumb-observe="{
                            playbackKey: item.playbackKey,
                            modifiedAt: item.modifiedAt,
                            mediaKind: item.mediaKind,
                        }"
                        v-card-mount="item.id"
                        class="home-media-card"
                        role="button"
                        tabindex="0"
                        @click="onPlayLibraryItemClick(item)"
                        @keydown.enter="onPlayLibraryItemClick(item)"
                        @keydown.space.prevent="onPlayLibraryItemClick(item)"
                        >
                        <template v-if="mountedCardIds.has(item.id)">
                            <div
                                class="home-media-card__poster"
                                :style="{
                                    background: getPosterTheme(
                                        item.id,
                                        item.title,
                                        item.mediaKind,
                                    ).bgStyle,
                                }"
                                >
                                <img
                                    v-if="getLibraryItemThumbnail(item)"
                                    :src="getLibraryItemThumbnail(item)!"
                                    alt=""
                                    class="home-media-card__thumb"
                                    decoding="async"
                                    loading="lazy"
                                    @error="
                                    onThumbnailError(
                                        item.playbackKey,
                                        item.modifiedAt,
                                    )
                                    "
                                    />
                                <div
                                    v-if="!getLibraryItemThumbnail(item)"
                                    class="home-media-card__poster-pattern"
                                    aria-hidden="true"
                                    ></div>
                                <span
                                    v-if="!getLibraryItemThumbnail(item)"
                                    class="home-media-card__icon"
                                    :style="{
                                        color: getPosterTheme(
                                            item.id,
                                            item.title,
                                            item.mediaKind,
                                        ).accentColor,
                                    }"
                                    aria-hidden="true"
                                    >
                                    <svg
                                        v-if="item.mediaKind === 'audio'"
                                        viewBox="0 0 24 24"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.8"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        >
                                        <path d="M9 18V5l12-2v13" />
                                        <circle cx="6" cy="18" r="3" />
                                        <circle cx="18" cy="16" r="3" />
                                    </svg>
                                    <svg
                                        v-else-if="item.mediaKind === 'stream'"
                                        viewBox="0 0 24 24"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.8"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        >
                                        <circle cx="12" cy="12" r="2" />
                                        <path
                                            d="M16.2 7.8a6 6 0 0 1 0 8.4M7.8 16.2a6 6 0 0 1 0-8.4"
                                            />
                                        <path
                                            d="M19.1 4.9a10 10 0 0 1 0 14.2M4.9 19.1a10 10 0 0 1 0-14.2"
                                            />
                                    </svg>
                                    <svg
                                        v-else
                                        viewBox="0 0 24 24"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.8"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        >
                                        <rect
                                            x="3"
                                            y="5"
                                            width="18"
                                            height="14"
                                            rx="2.5"
                                            />
                                        <path d="M10 9.5l5 2.5-5 2.5z" />
                                    </svg>
                                </span>

                                <span
                                    class="home-media-card__play-overlay"
                                    aria-hidden="true"
                                    >
                                    <svg viewBox="0 0 24 24" fill="currentColor">
                                        <path d="M8 5.5v13l10.5-6.5z" />
                                    </svg>
                                </span>

                                <div
                                    class="home-media-card__poster-scrim"
                                    aria-hidden="true"
                                    ></div>

                                <button
                                    class="home-media-card__fav"
                                    :class="{
                                        'home-media-card__fav--added':
                                            isFavoritedItem(item),
                                    }"
                                    type="button"
                                    :title="
                                    tr(
                                        isFavoritedItem(item)
                                        ? 'Remove from Favorites'
                                        : 'Add to Favorites',
                                    )
                                    "
                                    :aria-label="
                                    tr(
                                        isFavoritedItem(item)
                                        ? 'Remove from Favorites'
                                        : 'Add to Favorites',
                                    )
                                    "
                                    :aria-pressed="isFavoritedItem(item)"
                                    @click.stop="onFavoriteItem(item)"
                                    >
                                    <svg
                                        viewBox="0 0 24 24"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.8"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        >
                                        <path
                                            d="M12 17.3l-5.6 3 1.1-6.2L3 9.7l6.2-.9L12 3.2l2.8 5.6 6.2.9-4.5 4.4 1.1 6.2z"
                                            />
                                    </svg>
                                </button>
                            </div>

                            <div class="home-media-card__body">
                                <div
                                    class="home-media-card__title"
                                    :title="item.title"
                                    >
                                    {{ item.title }}
                                </div>
                                <div class="home-media-card__meta">
                                    {{ getItemMetaLine(item) }}
                                </div>
                                <div
                                    class="home-media-card__folder"
                                    :title="item.displayPath"
                                    >
                                    {{ getItemFolderLabel(item) }}
                                </div>
                            </div>
                        </template>
                        <div
                            v-else
                            class="home-media-card__placeholder"
                            aria-hidden="true"
                            ></div>
                    </div>
                    <div
                        v-if="hasMoreFilteredItems"
                        v-load-more-sentinel
                        class="home-grid__sentinel"
                        aria-hidden="true"
                        ></div>
                </div>
            </template>

            <template v-else>
                <div class="home-folders__bar">
                    <nav
                        class="home-folders__breadcrumbs"
                        :aria-label="tr('Folder path')"
                        >
                        <button
                            class="home-folders__crumb"
                            :class="{
                                'home-folders__crumb--current':
                                    !selectedLocation,
                            }"
                            type="button"
                            @click="
                            selectedLocationId = null;
                            currentRelativeFolder = '';
                            "
                            >
                            {{ tr("Locations") }}
                        </button>

                        <template v-if="selectedLocation">
                            <span class="home-folders__sep">/</span>
                            <button
                                class="home-folders__crumb"
                                :class="{
                                    'home-folders__crumb--current':
                                        !currentRelativeFolder,
                                }"
                                type="button"
                                @click="currentRelativeFolder = ''"
                                >
                                {{ selectedLocation.label }}
                            </button>

                            <template
                                v-for="(crumb, index) in folderBreadcrumbs"
                                :key="crumb.path"
                                >
                                <span class="home-folders__sep">/</span>
                                <button
                                    class="home-folders__crumb"
                                    :class="{
                                        'home-folders__crumb--current':
                                            index ===
                                            folderBreadcrumbs.length - 1,
                                    }"
                                    type="button"
                                    @click="currentRelativeFolder = crumb.path"
                                    >
                                    {{ crumb.label }}
                                </button>
                            </template>
                        </template>
                    </nav>

                    <div
                        v-if="selectedLocation"
                        class="home-folders__bar-actions"
                        >
                        <button
                            v-if="currentFolderPlayablePaths.length"
                            class="panel__action panel__action--accent home-folders__bar-btn"
                            type="button"
                            @click="onPlayCurrentFolder"
                            >
                            {{ tr("Play Folder") }}
                        </button>
                        <button
                            class="panel__action panel__action--ghost home-folders__bar-btn"
                            type="button"
                            :disabled="isScanningLocation(selectedLocation.id)"
                            @click="scanLocation(selectedLocation.id)"
                            >
                            {{
                            isScanningLocation(selectedLocation.id)
                            ? tr("Scanning…")
                            : tr("Rescan")
                            }}
                        </button>
                    </div>
                </div>

                <template v-if="!selectedLocation">
                    <div v-if="!rootLocationsFiltered.length" class="home-empty">
                        <div class="home-empty__title">
                            {{ tr("No matching locations") }}
                        </div>
                        <div class="home-empty__body">
                            {{
                            tr(
                                "Adjust your filter or add a new folder in Manage Locations.",
                            )
                            }}
                        </div>
                    </div>

                    <div v-else class="home-folders__roots">
                        <div
                            v-for="loc in rootLocationsFiltered"
                            :key="loc.id"
                            class="home-folder-card"
                            role="button"
                            tabindex="0"
                            @click="openLocationFolder(loc.id)"
                            @keydown.enter="openLocationFolder(loc.id)"
                            @keydown.space.prevent="openLocationFolder(loc.id)"
                            >
                            <span
                                class="home-folder-card__icon"
                                aria-hidden="true"
                                >
                                <svg
                                    viewBox="0 0 24 24"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    >
                                    <path
                                        d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"
                                        />
                                </svg>
                            </span>
                            <div class="home-folder-card__body">
                                <div class="home-folder-card__title">
                                    {{ loc.label }}
                                </div>
                                <div class="home-folder-card__meta">
                                    {{ getLocationMetaLine(loc) }}
                                </div>
                                <div
                                    v-if="loc.lastError"
                                    class="home-folder-card__error"
                                    >
                                    {{ loc.lastError }}
                                </div>
                            </div>
                            <button
                                class="panel__action panel__action--ghost home-folders__bar-btn"
                                type="button"
                                :disabled="isScanningLocation(loc.id)"
                                @click.stop="scanLocation(loc.id)"
                                >
                                {{
                                isScanningLocation(loc.id)
                                ? tr("Scanning…")
                                : tr("Rescan")
                                }}
                            </button>
                        </div>
                    </div>
                </template>

                <template v-else>
                    <div
                        v-if="
                        !currentFolderChildren.subfolders.length &&
                        !currentFolderChildren.files.length
                        "
                        class="home-empty"
                        >
                        <div class="home-empty__title">
                            {{ tr("This folder has no indexed media") }}
                        </div>
                        <div class="home-empty__body">
                            {{
                            tr(
                                "Click Rescan to index files in this location, or adjust your search query.",
                            )
                            }}
                        </div>
                    </div>

                    <div v-else class="home-folders__contents">
                        <div
                            v-if="currentFolderChildren.subfolders.length"
                            class="home-folders__subdirs"
                            >
                            <button
                                v-for="dir in currentFolderChildren.subfolders"
                                :key="dir.fullRelativePath"
                                type="button"
                                class="home-subdir-chip"
                                @click="
                                currentRelativeFolder = dir.fullRelativePath
                                "
                                >
                                <span
                                    class="home-subdir-chip__icon-wrap"
                                    aria-hidden="true"
                                    >
                                    <svg
                                        class="home-subdir-chip__icon"
                                        viewBox="0 0 24 24"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="1.8"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                        >
                                        <path
                                            d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"
                                            />
                                    </svg>
                                </span>
                                <span class="home-subdir-chip__name">
                                    {{ dir.name }}
                                </span>
                                <span class="home-subdir-chip__count">
                                    {{ dir.itemCount }}
                                </span>
                            </button>
                        </div>

                        <div
                            v-if="currentFolderChildren.files.length"
                            class="home-grid"
                            >
                            <div
                                v-for="item in currentFolderChildren.files"
                                :key="item.id"
                                v-thumb-observe="{
                                    playbackKey: item.playbackKey,
                                    modifiedAt: item.modifiedAt,
                                    mediaKind: item.mediaKind,
                                }"
                                class="home-media-card"
                                role="button"
                                tabindex="0"
                                @click="onPlayLibraryItemClick(item)"
                                @keydown.enter="onPlayLibraryItemClick(item)"
                                @keydown.space.prevent="
                                onPlayLibraryItemClick(item)
                                "
                                >
                                <div
                                    class="home-media-card__poster"
                                    :style="{
                                        background: getPosterTheme(
                                            item.id,
                                            item.title,
                                            item.mediaKind,
                                        ).bgStyle,
                                    }"
                                    >
                                    <img
                                        v-if="getLibraryItemThumbnail(item)"
                                        :src="getLibraryItemThumbnail(item)!"
                                        alt=""
                                        class="home-media-card__thumb"
                                        decoding="async"
                                        loading="lazy"
                                        @error="
                                        onThumbnailError(
                                            item.playbackKey,
                                            item.modifiedAt,
                                        )
                                        "
                                        />
                                    <div
                                        v-if="!getLibraryItemThumbnail(item)"
                                        class="home-media-card__poster-pattern"
                                        aria-hidden="true"
                                        ></div>
                                    <span
                                        v-if="!getLibraryItemThumbnail(item)"
                                        class="home-media-card__icon"
                                        :style="{
                                            color: getPosterTheme(
                                                item.id,
                                                item.title,
                                                item.mediaKind,
                                            ).accentColor,
                                        }"
                                        aria-hidden="true"
                                        >
                                        <svg
                                            v-if="item.mediaKind === 'audio'"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="1.8"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            >
                                            <path d="M9 18V5l12-2v13" />
                                            <circle cx="6" cy="18" r="3" />
                                            <circle cx="18" cy="16" r="3" />
                                        </svg>
                                        <svg
                                            v-else
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="1.8"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            >
                                            <rect
                                                x="3"
                                                y="5"
                                                width="18"
                                                height="14"
                                                rx="2.5"
                                                />
                                            <path d="M10 9.5l5 2.5-5 2.5z" />
                                        </svg>
                                    </span>
                                    <span
                                        class="home-media-card__play-overlay"
                                        aria-hidden="true"
                                        >
                                        <svg
                                            viewBox="0 0 24 24"
                                            fill="currentColor"
                                            >
                                            <path d="M8 5.5v13l10.5-6.5z" />
                                        </svg>
                                    </span>
                                    <div
                                        class="home-media-card__poster-scrim"
                                        aria-hidden="true"
                                        ></div>
                                    <button
                                        class="home-media-card__fav"
                                        :class="{
                                            'home-media-card__fav--added':
                                                isFavoritedItem(item),
                                            }"
                                        type="button"
                                        :title="
                                        tr(
                                        isFavoritedItem(item)
                                        ? 'Remove from Favorites'
                                        : 'Add to Favorites',
                                        )
                                        "
                                        :aria-label="
                                        tr(
                                        isFavoritedItem(item)
                                        ? 'Remove from Favorites'
                                        : 'Add to Favorites',
                                        )
                                        "
                                        :aria-pressed="isFavoritedItem(item)"
                                        @click.stop="onFavoriteItem(item)"
                                        >
                                        <svg
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="1.8"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            >
                                            <path
                                                d="M12 17.3l-5.6 3 1.1-6.2L3 9.7l6.2-.9L12 3.2l2.8 5.6 6.2.9-4.5 4.4 1.1 6.2z"
                                                />
                                        </svg>
                                    </button>
                                </div>
                                <div class="home-media-card__body">
                                    <div
                                        class="home-media-card__title"
                                        :title="item.title"
                                        >
                                        {{ item.title }}
                                    </div>
                                    <div class="home-media-card__meta">
                                        {{ getItemMetaLine(item) }}
                                    </div>
                                </div>
                            </div>
                        </div>
                    </div>
                </template>
            </template>
        </section>

        <footer v-if="hasLocations && !isAndroidPlatform" class="home-drop-hint">
            <span>
                {{ tr("Drag & drop videos anywhere to play, or use Choose Files.") }}
            </span>
        </footer>

        <MediaLocationsModal
            :open="isManageModalOpen"
            @close="isManageModalOpen = false"
            />
    </div>
</template>

<style scoped src="../styles/panels.css"></style>
<style scoped>
.home-panel {
    width: 100%;
    height: 100%;
    pointer-events: auto;
    gap: 24px;
    padding-bottom: 24px;
}

.home-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
}

.home-header__title-group {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
}

.home-header__heading-col {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
}

.home-header__title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 22px;
    letter-spacing: -0.025em;
    text-wrap: balance;
}

.home-header__stats {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    white-space: nowrap;
}

.home-header__actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
}

.home-header__search-wrap {
    position: relative;
    display: flex;
    align-items: center;
}

.home-header__search-icon {
    position: absolute;
    left: 10px;
    width: 13px;
    height: 13px;
    color: var(--text-muted);
    pointer-events: none;
}

.home-header__search-input {
    width: 210px;
    height: 34px;
    padding: 0 10px 0 30px;
    font-size: 12px;
    border-radius: 8px;
}

.home-header__btn,
.home-onboarding__btn,
.home-folders__bar-btn,
.home-spotlight__btn {
    height: 34px;
    padding: 0 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    white-space: nowrap;
    flex-shrink: 0;
    border-radius: 8px;
}

.home-header__guide-btn {
    width: 34px;
    height: 34px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: 8px;
    color: var(--text-muted);
}

.home-header__guide-btn:hover {
    color: var(--text-color);
}

.home-header__guide-btn svg {
    width: 16px;
    height: 16px;
}

.home-spotlight__card {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(220px, 0.85fr);
    gap: 24px;
    align-items: center;
    padding: 22px 24px;
    border-radius: 12px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
}

.home-spotlight__body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
}

.home-spotlight__eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
}

.home-spotlight__live-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--danger-color);
}

.home-spotlight__title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 20px;
    font-weight: 700;
    line-height: 1.25;
    letter-spacing: -0.02em;
    color: var(--text-color);
    text-wrap: balance;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
}

.home-spotlight__meta {
    font-family: var(--font-mono);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-spotlight__progress {
    width: 100%;
    max-width: 340px;
    height: 3px;
    border-radius: 999px;
    background: var(--surface-subtle);
    overflow: hidden;
}

.home-spotlight__progress-bar {
    height: 100%;
    background: var(--accent-primary);
}

.home-spotlight__actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 4px;
}

.home-spotlight__btn-icon {
    width: 14px;
    height: 14px;
}

.home-spotlight__frame {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    cursor: pointer;
    transition:
        border-color var(--motion-fast),
        transform var(--motion-fast);
}

.home-spotlight__frame:hover {
    border-color: var(--surface-border-strong);
    transform: translateY(-1px);
}

.home-spotlight__thumb,
.home-cw__thumb,
.home-media-card__thumb {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    z-index: 0;
    pointer-events: none;
    transition: transform var(--motion-fast);
}

.home-spotlight__frame:hover .home-spotlight__thumb,
.home-cw__card:hover .home-cw__thumb,
.home-media-card:hover .home-media-card__thumb {
    transform: scale(1.03);
}

.home-spotlight__scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
        to top,
        rgba(9, 9, 11, 0.56) 0%,
        rgba(9, 9, 11, 0.1) 52%,
        transparent 100%
    );
    z-index: 1;
    pointer-events: none;
}

.home-spotlight__monogram {
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: rgba(250, 250, 250, 0.72);
    user-select: none;
    z-index: 1;
    transition: opacity var(--motion-fast);
}

.home-spotlight__play-circle {
    position: absolute;
    width: 42px;
    height: 42px;
    border-radius: 50%;
    background: rgba(9, 9, 11, 0.8);
    border: 1px solid rgba(255, 255, 255, 0.24);
    color: #fafafa;
    display: grid;
    place-items: center;
    opacity: 0;
    transform: scale(0.92);
    z-index: 2;
    transition:
        opacity var(--motion-fast),
        transform var(--motion-fast);
}

.home-spotlight__play-circle svg {
    width: 18px;
    height: 18px;
}

.home-spotlight__frame:hover .home-spotlight__monogram {
    opacity: 0.25;
}

.home-spotlight__frame:hover .home-spotlight__play-circle {
    opacity: 1;
    transform: scale(1);
}

.home-section {
    display: flex;
    flex-direction: column;
    gap: 12px;
}

.home-section--library {
    flex: 1 0 auto;
}

.home-section__head {
    display: flex;
    align-items: baseline;
    gap: 8px;
}

.home-section__title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text-color);
    text-wrap: balance;
}

.home-section__count {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.home-cw__row {
    display: flex;
    gap: 12px;
    overflow-x: auto;
    padding-bottom: 4px;
    scroll-snap-type: x proximity;
}

.home-cw__card {
    position: relative;
    flex: 0 0 236px;
    scroll-snap-align: start;
    display: flex;
    flex-direction: column;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
    color: var(--text-color);
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    transition:
        border-color var(--motion-fast),
        background-color var(--motion-fast),
        transform var(--motion-fast);
}

.home-cw__card:hover {
    border-color: var(--surface-border-strong);
    background: var(--surface-interactive);
    transform: translateY(-1px);
}

.home-cw__artwork {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
}

.home-cw__artwork-grid {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
        rgba(255, 255, 255, 0.07) 1px,
        transparent 1px
    );
    background-size: 14px 14px;
    opacity: 0.5;
}

.home-cw__monogram {
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: 700;
    letter-spacing: 0.08em;
    opacity: 0.72;
    user-select: none;
}

.home-cw__play-badge {
    position: absolute;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: rgba(9, 9, 11, 0.8);
    border: 1px solid rgba(255, 255, 255, 0.24);
    color: #fafafa;
    display: grid;
    place-items: center;
    opacity: 0;
    transform: scale(0.92);
    transition:
        opacity var(--motion-fast),
        transform var(--motion-fast);
    z-index: 2;
}

.home-cw__play-badge svg {
    width: 16px;
    height: 16px;
}

.home-cw__card:hover .home-cw__play-badge {
    opacity: 1;
    transform: scale(1);
}

.home-cw__scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
        to top,
        rgba(9, 9, 11, 0.68) 0%,
        rgba(9, 9, 11, 0.14) 52%,
        transparent 100%
    );
    z-index: 1;
    pointer-events: none;
}

.home-cw__progress-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(255, 255, 255, 0.18);
    z-index: 3;
}

.home-cw__progress-bar {
    height: 100%;
    background: #fafafa;
}

.home-cw__body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px 12px;
}

.home-cw__title {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    text-wrap: balance;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
}

.home-cw__meta {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-onboarding__card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 26px 28px;
    border-radius: 12px;
    border: 1px dashed var(--surface-border-strong);
    background: var(--surface-elevated);
}

.home-onboarding__emblem {
    width: 40px;
    height: 40px;
    color: var(--text-color);
}

.home-onboarding__emblem svg {
    width: 100%;
    height: 100%;
    display: block;
}

.home-onboarding__copy {
    display: flex;
    flex-direction: column;
    gap: 6px;
}

.home-onboarding__headline {
    margin: 0;
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: 700;
    letter-spacing: -0.02em;
    text-wrap: balance;
}

.home-onboarding__subtext {
    margin: 0;
    max-width: 58ch;
    font-size: 13px;
    line-height: 1.55;
    color: var(--text-muted);
}

.home-onboarding__actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
}

.home-library__toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
}

.home-library__filters {
    display: flex;
    align-items: center;
    gap: 8px;
}

.home-library__skeleton {
    padding: 8px 0;
}

.home-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(216px, 1fr));
    gap: 14px;
}

.home-media-card__placeholder {
    aspect-ratio: 16 / 10;
    border-radius: 10px;
    background: var(--surface-subtle);
}

.home-grid__sentinel {
    grid-column: 1 / -1;
    height: 1px;
}

.home-media-card {
    content-visibility: auto;
    contain-intrinsic-size: 0 260px;
    display: flex;
    flex-direction: column;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
    color: var(--text-color);
    cursor: pointer;
    overflow: hidden;
    transition:
        border-color var(--motion-fast),
        background-color var(--motion-fast),
        transform var(--motion-fast);
}

.home-media-card:hover {
    border-color: var(--surface-border-strong);
    background: var(--surface-interactive);
    transform: translateY(-1px);
}

.home-media-card:focus-visible,
.home-cw__card:focus-visible,
.home-spotlight__frame:focus-visible,
.home-folder-card:focus-visible,
.home-subdir-chip:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.home-media-card__poster {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 10;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
}

.home-media-card__poster-pattern {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
        rgba(255, 255, 255, 0.06) 1px,
        transparent 1px
    );
    background-size: 16px 16px;
    opacity: 0.45;
}

.home-media-card__poster-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
        to top,
        rgba(9, 9, 11, 0.72) 0%,
        rgba(9, 9, 11, 0.16) 54%,
        transparent 100%
    );
    z-index: 1;
    pointer-events: none;
}

.home-media-card__icon {
    position: relative;
    width: 34px;
    height: 34px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.85;
    transition: opacity var(--motion-fast), transform var(--motion-fast);
}

.home-media-card__icon svg {
    width: 24px;
    height: 24px;
}

.home-media-card:hover .home-media-card__icon {
    opacity: 0.25;
    transform: scale(0.92);
}

.home-media-card__play-overlay {
    position: absolute;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: rgba(9, 9, 11, 0.82);
    border: 1px solid rgba(255, 255, 255, 0.24);
    color: #fafafa;
    display: grid;
    place-items: center;
    opacity: 0;
    transform: scale(0.9);
    transition:
        opacity var(--motion-fast),
        transform var(--motion-fast);
    z-index: 2;
}

.home-media-card__play-overlay svg {
    width: 18px;
    height: 18px;
}

.home-media-card:hover .home-media-card__play-overlay {
    opacity: 1;
    transform: scale(1);
}

.home-media-card__fav {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 3;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 6px;
    background: rgba(9, 9, 11, 0.62);
    color: rgba(250, 250, 250, 0.72);
    cursor: pointer;
    transition:
        color var(--motion-fast),
        background-color var(--motion-fast),
        border-color var(--motion-fast);
}

.home-media-card__fav:hover {
    color: #fafafa;
    background: rgba(9, 9, 11, 0.88);
    border-color: rgba(255, 255, 255, 0.32);
}

.home-media-card__fav--added {
    color: var(--nira-gold);
    border-color: var(--nira-gold-border);
    background: rgba(9, 9, 11, 0.84);
}

.home-media-card__fav--added svg {
    fill: currentColor;
}

.home-media-card__fav svg {
    width: 14px;
    height: 14px;
}

.home-media-card__body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 11px 13px 13px;
}

.home-media-card__title {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.32;
    text-wrap: balance;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
}

.home-media-card__meta {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-media-card__folder {
    font-size: 11px;
    color: var(--text-muted);
    opacity: 0.78;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-folders__bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 9px 12px;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
}

.home-folders__breadcrumbs {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-width: 0;
}

.home-folders__crumb {
    border: none;
    background: transparent;
    padding: 4px 7px;
    border-radius: 6px;
    color: var(--text-muted);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--motion-fast), color var(--motion-fast);
}

.home-folders__crumb:hover {
    color: var(--text-color);
    background: var(--accent-soft);
}

.home-folders__crumb--current {
    color: var(--text-color);
}

.home-folders__sep {
    font-size: 12px;
    color: var(--text-muted);
    opacity: 0.5;
}

.home-folders__bar-actions {
    display: flex;
    align-items: center;
    gap: 8px;
}

.home-folders__roots {
    display: flex;
    flex-direction: column;
    gap: 8px;
}

.home-folder-card {
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 12px 14px;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        transform var(--motion-fast);
}

.home-folder-card:hover {
    border-color: var(--surface-border-strong);
    background: var(--surface-interactive);
    transform: translateY(-1px);
}

.home-folder-card__icon {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    color: var(--text-color);
    background: var(--surface-subtle);
    border: 1px solid var(--surface-border);
}

.home-folder-card__icon svg {
    width: 18px;
    height: 18px;
}

.home-folder-card__body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
}

.home-folder-card__title {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-folder-card__meta {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.home-folder-card__error {
    font-size: 11px;
    color: var(--danger-color);
}

.home-folders__contents {
    display: flex;
    flex-direction: column;
    gap: 14px;
}

.home-folders__subdirs {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(198px, 1fr));
    gap: 10px;
}

.home-subdir-chip {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
    color: var(--text-color);
    cursor: pointer;
    text-align: left;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        transform var(--motion-fast);
}

.home-subdir-chip:hover {
    border-color: var(--surface-border-strong);
    background: var(--surface-interactive);
    transform: translateY(-1px);
}

.home-subdir-chip__icon-wrap {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    color: var(--text-color);
    background: var(--surface-subtle);
}

.home-subdir-chip__icon {
    width: 14px;
    height: 14px;
}

.home-subdir-chip__name {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.home-subdir-chip__count {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.home-empty {
    padding: 32px 20px;
    border-radius: 10px;
    border: 1px dashed var(--surface-border-strong);
    background: var(--surface-elevated);
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
}

.home-empty__title {
    font-family: var(--font-display);
    font-size: 15px;
    font-weight: 600;
}

.home-empty__body {
    font-size: 12px;
    max-width: 48ch;
    line-height: 1.5;
    color: var(--text-muted);
}

.home-empty__actions {
    margin-top: 8px;
}

.home-drop-hint {
    padding-top: 4px;
    text-align: center;
    font-size: 11px;
    color: var(--text-muted);
}

@media (max-width: 720px) {
    .home-header {
        align-items: flex-start;
    }

    .home-header__search-input {
        width: 150px;
    }

    .home-spotlight__card {
        grid-template-columns: 1fr;
    }

    .home-grid {
        grid-template-columns: repeat(auto-fill, minmax(175px, 1fr));
    }
}

@media (prefers-reduced-motion: reduce) {
    .home-spotlight__frame,
    .home-spotlight__monogram,
    .home-spotlight__play-circle,
    .home-cw__card,
    .home-cw__play-badge,
    .home-media-card,
    .home-media-card__icon,
    .home-media-card__play-overlay,
    .home-media-card__fav,
    .home-folder-card,
    .home-subdir-chip,
    .home-folders__crumb {
        transition: none;
    }
}
</style>
