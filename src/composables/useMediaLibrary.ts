import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { tauriPlaylistClient } from "../core-client/tauriPlaylistClient";
import type { NetworkConnection } from "../types/network";
import type {
    MediaLibraryItem,
    MediaLibraryScanProgress,
    MediaLocation,
    NewMediaLocationInput,
    SavedPlaylistChoice,
    UpdateMediaLocationInput,
} from "../types/mediaLibrary";
import { planFolderLocationAdditions } from "../utils/folderDrop";
import { isTauriRuntime } from "../utils/tauriRuntime";

const SCAN_PROGRESS_EVENT = "media-library-scan-progress";

export type ModalDropFeedback = {
    kind: "success" | "info" | "error";
    message: string;
};

const locations = ref<MediaLocation[]>([]);
const items = ref<MediaLibraryItem[]>([]);
const networkConnections = ref<NetworkConnection[]>([]);
const savedPlaylists = ref<SavedPlaylistChoice[]>([]);
const isLoading = ref(false);
const hasInitialized = ref(false);
const scanningLocationIds = ref<string[]>([]);
const scanProgressByLocation = ref<Record<string, MediaLibraryScanProgress>>({});
const locationError = ref("");

const isLocationModalDropActive = ref(false);
const isDraggingFoldersOverModal = ref(false);
const isProcessingModalFolderDrop = ref(false);
const modalDropFeedback = ref<ModalDropFeedback | null>(null);
const modalDropRecursivePreference = ref(true);
const modalDropRequestCounter = ref(0);

let progressUnlisten: UnlistenFn | null = null;
let loadPromise: Promise<void> | null = null;

const attachProgressListener = async () => {
    if (!isTauriRuntime() || progressUnlisten) return;
    try {
        progressUnlisten = await listen<MediaLibraryScanProgress>(
            SCAN_PROGRESS_EVENT,
            (event) => {
                const payload = event.payload;
                if (!payload?.locationId) return;
                scanProgressByLocation.value = {
                    ...scanProgressByLocation.value,
                    [payload.locationId]: payload,
                };
            },
        );
    } catch {
        progressUnlisten = null;
    }
};

export const useMediaLibrary = () => {
    const isScanningAny = computed(() => scanningLocationIds.value.length > 0);

    const isScanningLocation = (locationId: string): boolean =>
        scanningLocationIds.value.includes(locationId);

    const refreshNetworkConnections = async () => {
        if (!isTauriRuntime()) {
            networkConnections.value = [];
            return;
        }
        try {
            networkConnections.value = await invoke<NetworkConnection[]>(
                "list_network_connections",
            );
        } catch {
            // Keep existing connections if backend query fails temporarily.
        }
    };

    const refreshSavedPlaylists = async () => {
        if (!isTauriRuntime()) {
            savedPlaylists.value = [];
            return;
        }
        try {
            const snapshot = await tauriPlaylistClient.getSnapshot();
            savedPlaylists.value = snapshot.playlists.map((pl) => ({
                id: pl.id,
                name: pl.name,
                entryCount: pl.entryCount,
            }));
        } catch {
            // Ignore transient playlist read failures.
        }
    };

    const refreshLibrary = async () => {
        if (!isTauriRuntime()) {
            locations.value = [];
            items.value = [];
            return;
        }
        const [nextLocations, nextItems] = await Promise.all([
            invoke<MediaLocation[]>("list_media_locations"),
            invoke<MediaLibraryItem[]>("list_media_library_items"),
        ]);
        locations.value = nextLocations;
        items.value = nextItems;
    };

    const ensureLoaded = async () => {
        if (hasInitialized.value) {
            void refreshNetworkConnections();
            void refreshSavedPlaylists();
            return;
        }
        if (loadPromise) return loadPromise;

        loadPromise = (async () => {
            isLoading.value = true;
            locationError.value = "";
            try {
                await attachProgressListener();
                await Promise.all([
                    refreshLibrary(),
                    refreshNetworkConnections(),
                    refreshSavedPlaylists(),
                ]);
                hasInitialized.value = true;
            } catch (error) {
                locationError.value = String(error);
            } finally {
                isLoading.value = false;
                loadPromise = null;
            }
        })();

        return loadPromise;
    };

    const scanLocation = async (locationId: string) => {
        if (!isTauriRuntime()) return null;
        if (scanningLocationIds.value.includes(locationId)) return null;
        scanningLocationIds.value = [...scanningLocationIds.value, locationId];
        locationError.value = "";
        try {
            const updated = await invoke<MediaLocation>("scan_media_location", {
                locationId,
            });
            await refreshLibrary();
            return updated;
        } catch (error) {
            locationError.value = String(error);
            return null;
        } finally {
            scanningLocationIds.value = scanningLocationIds.value.filter(
                (id) => id !== locationId,
            );
        }
    };

    const scanAllLocations = async () => {
        if (!isTauriRuntime()) return;
        const enabledIds = locations.value
            .filter((loc) => loc.enabled)
            .map((loc) => loc.id);
        if (!enabledIds.length) return;
        const mergedIds = Array.from(
            new Set([...scanningLocationIds.value, ...enabledIds]),
        );
        scanningLocationIds.value = mergedIds;
        locationError.value = "";
        try {
            await invoke<MediaLocation[]>("scan_all_media_locations");
            await refreshLibrary();
        } catch (error) {
            locationError.value = String(error);
        } finally {
            scanningLocationIds.value = scanningLocationIds.value.filter(
                (id) => !enabledIds.includes(id),
            );
        }
    };

    const addLocation = async (input: NewMediaLocationInput) => {
        if (!isTauriRuntime()) return null;
        locationError.value = "";
        try {
            const created = await invoke<MediaLocation>("add_media_location", {
                input,
            });
            locations.value = [...locations.value, created];
            await scanLocation(created.id);
            return (
                locations.value.find((loc) => loc.id === created.id) ?? created
            );
        } catch (error) {
            locationError.value = String(error);
            throw error;
        }
    };

    const updateLocation = async (input: UpdateMediaLocationInput) => {
        if (!isTauriRuntime()) return null;
        locationError.value = "";
        const updated = await invoke<MediaLocation>("update_media_location", {
            input,
        });
        await refreshLibrary();
        return updated;
    };

    const removeLocation = async (locationId: string) => {
        if (!isTauriRuntime()) return;
        locationError.value = "";
        await invoke<void>("remove_media_location", { locationId });
        locations.value = locations.value.filter((loc) => loc.id !== locationId);
        items.value = items.value.filter(
            (item) => item.locationId !== locationId,
        );
    };

    const pickLocalFolder = async (): Promise<string | null> => {
        if (!isTauriRuntime()) return null;
        const selected = await openDialog({
            directory: true,
            multiple: false,
        }).catch(() => null);
        if (typeof selected === "string" && selected.trim()) {
            return selected.trim();
        }
        return null;
    };

    const pickCustomFile = async (): Promise<string | null> => {
        if (!isTauriRuntime()) return null;
        const selected = await openDialog({
            directory: false,
            multiple: false,
        }).catch(() => null);
        if (typeof selected === "string" && selected.trim()) {
            return selected.trim();
        }
        return null;
    };

    const setLocationModalDropActive = (active: boolean) => {
        isLocationModalDropActive.value = active;
        if (!active) {
            isDraggingFoldersOverModal.value = false;
            isProcessingModalFolderDrop.value = false;
            modalDropFeedback.value = null;
        }
    };

    const setModalFolderDragHover = (active: boolean) => {
        isDraggingFoldersOverModal.value = active;
    };

    const setModalDropRecursivePreference = (recursive: boolean) => {
        modalDropRecursivePreference.value = recursive;
    };

    const clearModalDropFeedback = () => {
        modalDropFeedback.value = null;
    };

    const addDroppedFolders = async (
        rawPaths: string[],
        recursive = modalDropRecursivePreference.value,
    ) => {
        if (!rawPaths.length) return;
        if (!isTauriRuntime()) {
            modalDropFeedback.value = {
                kind: "info",
                message: "Folder drop requires the desktop app window.",
            };
            return;
        }

        isProcessingModalFolderDrop.value = true;
        modalDropFeedback.value = null;
        locationError.value = "";
        modalDropRequestCounter.value += 1;

        try {
            const validDirs = await invoke<string[]>("filter_directory_paths", {
                paths: rawPaths,
            });
            if (!validDirs.length) {
                modalDropFeedback.value = {
                    kind: "info",
                    message:
                        "No folders detected in dropped items. Drop a folder to add it.",
                };
                return;
            }

            const plan = planFolderLocationAdditions(validDirs, locations.value);
            let addedCount = 0;
            const errors: string[] = [];

            for (const candidate of plan.toAdd) {
                try {
                    await addLocation({
                        sourceType: "local_folder",
                        label: candidate.label,
                        pathOrUrl: candidate.pathOrUrl,
                        recursive,
                    });
                    addedCount += 1;
                } catch (error) {
                    errors.push(String(error));
                }
            }

            const duplicateCount = plan.duplicatePaths.length;
            if (errors.length && addedCount === 0) {
                modalDropFeedback.value = {
                    kind: "error",
                    message: errors[0] ?? "Failed to add dropped folder.",
                };
            } else if (addedCount > 0 && duplicateCount > 0) {
                modalDropFeedback.value = {
                    kind: "success",
                    message: `Added ${addedCount} folder${
                        addedCount === 1 ? "" : "s"
                    } (${duplicateCount} already in library).`,
                };
            } else if (addedCount > 0) {
                modalDropFeedback.value = {
                    kind: "success",
                    message: `Added ${addedCount} folder${
                        addedCount === 1 ? "" : "s"
                    } to library.`,
                };
            } else if (duplicateCount > 0) {
                modalDropFeedback.value = {
                    kind: "info",
                    message: `${duplicateCount} dropped folder${
                        duplicateCount === 1 ? " is" : "s are"
                    } already in your library.`,
                };
            }
        } catch (error) {
            modalDropFeedback.value = {
                kind: "error",
                message: String(error),
            };
        } finally {
            isProcessingModalFolderDrop.value = false;
        }
    };

    return {
        locations,
        items,
        networkConnections,
        savedPlaylists,
        isLoading,
        hasInitialized,
        isScanningAny,
        scanningLocationIds,
        scanProgressByLocation,
        locationError,
        isLocationModalDropActive,
        isDraggingFoldersOverModal,
        isProcessingModalFolderDrop,
        modalDropFeedback,
        modalDropRequestCounter,
        isScanningLocation,
        ensureLoaded,
        refreshLibrary,
        refreshNetworkConnections,
        refreshSavedPlaylists,
        addLocation,
        updateLocation,
        removeLocation,
        scanLocation,
        scanAllLocations,
        pickLocalFolder,
        pickCustomFile,
        setLocationModalDropActive,
        setModalFolderDragHover,
        setModalDropRecursivePreference,
        clearModalDropFeedback,
        addDroppedFolders,
    };
};
