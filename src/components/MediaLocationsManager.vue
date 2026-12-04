<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import CustomSelect from "./CustomSelect.vue";
import { useMediaLibrary } from "../composables/useMediaLibrary";
import { settingsLocale, translateSettingsText } from "../i18n";
import type { MediaLocation, MediaSourceType } from "../types/mediaLibrary";
import { formatMonthDay } from "../utils/formatMonthDay";

const props = withDefaults(
    defineProps<{
        compact?: boolean;
    }>(),
    {
        compact: false,
    },
);

const tr = (text: string): string =>
    translateSettingsText(settingsLocale.value, text);

const {
    locations,
    networkConnections,
    savedPlaylists,
    isScanningAny,
    scanProgressByLocation,
    locationError,
    isDraggingFoldersOverModal,
    isProcessingModalFolderDrop,
    modalDropFeedback,
    modalDropRequestCounter,
    isScanningLocation,
    ensureLoaded,
    refreshNetworkConnections,
    refreshSavedPlaylists,
    addLocation,
    updateLocation,
    removeLocation,
    scanLocation,
    scanAllLocations,
    pickLocalFolder,
    pickCustomFile,
    setModalDropRecursivePreference,
    clearModalDropFeedback,
} = useMediaLibrary();

const activeSourceType = ref<MediaSourceType>("local_folder");
const localFolderPath = ref("");
const localFolderLabel = ref("");
const selectedConnectionId = ref("");
const networkSubpath = ref("");
const networkLabel = ref("");
const customMode = ref<"path" | "playlist">("path");
const customPathOrUrl = ref("");
const selectedSavedPlaylistId = ref("");
const customLabel = ref("");
const scanRecursively = ref(true);
const formError = ref("");
const isSubmitting = ref(false);
const isHtmlDragOver = ref(false);

const sourceTypeOptions: Array<{ id: MediaSourceType; label: string }> = [
    { id: "local_folder", label: "Local Folder" },
    { id: "network_share", label: "Network Share" },
    { id: "custom_path", label: "Custom Path / Playlist" },
];

const networkConnectionOptions = computed(() =>
    networkConnections.value.map((conn) => ({
        value: conn.id,
        label: `${conn.label} (${conn.protocol.toUpperCase()})`,
    })),
);

const savedPlaylistOptions = computed(() =>
    savedPlaylists.value.map((pl) => ({
        value: pl.id,
        label: `${pl.name} (${pl.entryCount})`,
    })),
);

const selectedNetworkConnection = computed(
    () =>
        networkConnections.value.find(
            (conn) => conn.id === selectedConnectionId.value,
        ) ?? null,
);

watch(
    networkConnections,
    (next) => {
        if (!next.length) {
            selectedConnectionId.value = "";
            return;
        }
        if (!next.some((item) => item.id === selectedConnectionId.value)) {
            selectedConnectionId.value = next[0]?.id ?? "";
        }
    },
    { immediate: true },
);

watch(
    savedPlaylists,
    (next) => {
        if (!next.length) {
            selectedSavedPlaylistId.value = "";
            return;
        }
        if (!next.some((item) => item.id === selectedSavedPlaylistId.value)) {
            selectedSavedPlaylistId.value = next[0]?.id ?? "";
        }
    },
    { immediate: true },
);

watch(
    scanRecursively,
    (next) => {
        setModalDropRecursivePreference(next);
    },
    { immediate: true },
);

watch(modalDropRequestCounter, () => {
    activeSourceType.value = "local_folder";
    formError.value = "";
});

const isDropHighlightActive = computed(
    () =>
        !props.compact &&
        (isDraggingFoldersOverModal.value || isHtmlDragOver.value),
);

const onHtmlDragEnter = (event: DragEvent) => {
    if (props.compact) return;
    if (event.dataTransfer?.types?.includes("Files")) {
        isHtmlDragOver.value = true;
    }
};

const onHtmlDragOver = (event: DragEvent) => {
    if (props.compact) return;
    if (event.dataTransfer?.types?.includes("Files")) {
        isHtmlDragOver.value = true;
    }
};

const onHtmlDragLeave = () => {
    isHtmlDragOver.value = false;
};

const onHtmlDrop = () => {
    isHtmlDragOver.value = false;
};

onMounted(() => {
    void ensureLoaded();
    void refreshNetworkConnections();
    void refreshSavedPlaylists();
});

const onBrowseLocalFolder = async () => {
    const picked = await pickLocalFolder();
    if (!picked) return;
    localFolderPath.value = picked;
    if (!localFolderLabel.value.trim()) {
        const segment = picked.replace(/[\\/]+$/, "").split(/[\\/]/).pop();
        if (segment) localFolderLabel.value = segment;
    }
    formError.value = "";
};

const onBrowseCustomFile = async () => {
    const picked = await pickCustomFile();
    if (!picked) return;
    customPathOrUrl.value = picked;
    if (!customLabel.value.trim()) {
        const segment = picked.replace(/[\\/]+$/, "").split(/[\\/]/).pop();
        if (segment) customLabel.value = segment.replace(/\.[^.]+$/, "");
    }
    formError.value = "";
};

const canSubmit = computed(() => {
    if (isSubmitting.value) return false;
    if (activeSourceType.value === "local_folder") {
        return Boolean(localFolderPath.value.trim());
    }
    if (activeSourceType.value === "network_share") {
        return Boolean(selectedNetworkConnection.value);
    }
    if (customMode.value === "playlist") {
        return Boolean(selectedSavedPlaylistId.value.trim());
    }
    return Boolean(customPathOrUrl.value.trim());
});

const onSubmitAdd = async () => {
    formError.value = "";
    clearModalDropFeedback();
    isSubmitting.value = true;
    try {
        if (activeSourceType.value === "local_folder") {
            const path = localFolderPath.value.trim();
            if (!path) {
                formError.value = tr("Select or enter a local folder path.");
                return;
            }
            await addLocation({
                sourceType: "local_folder",
                label: localFolderLabel.value.trim() || null,
                pathOrUrl: path,
                recursive: scanRecursively.value,
            });
            localFolderPath.value = "";
            localFolderLabel.value = "";
            return;
        }

        if (activeSourceType.value === "network_share") {
            const connection = selectedNetworkConnection.value;
            if (!connection) {
                formError.value = tr(
                    "Save a network connection in the Network panel first.",
                );
                return;
            }
            const subpath = networkSubpath.value.trim() || null;
            const defaultLabel = subpath
                ? `${connection.label} (${subpath})`
                : connection.label;
            await addLocation({
                sourceType: "network_share",
                label: networkLabel.value.trim() || defaultLabel,
                pathOrUrl: connection.baseUrl,
                connectionId: connection.id,
                subpath,
                recursive: scanRecursively.value,
            });
            networkSubpath.value = "";
            networkLabel.value = "";
            return;
        }

        if (customMode.value === "playlist") {
            const playlistId = selectedSavedPlaylistId.value.trim();
            const playlist = savedPlaylists.value.find(
                (pl) => pl.id === playlistId,
            );
            if (!playlist) {
                formError.value = tr("Select a saved playlist.");
                return;
            }
            await addLocation({
                sourceType: "custom_path",
                label: customLabel.value.trim() || playlist.name,
                pathOrUrl: `playlist:${playlist.id}`,
                recursive: false,
            });
            customLabel.value = "";
            return;
        }

        const customTarget = customPathOrUrl.value.trim();
        if (!customTarget) {
            formError.value = tr("Enter a media path, stream URL, or playlist file.");
            return;
        }
        await addLocation({
            sourceType: "custom_path",
            label: customLabel.value.trim() || null,
            pathOrUrl: customTarget,
            recursive: scanRecursively.value,
        });
        customPathOrUrl.value = "";
        customLabel.value = "";
    } catch (error) {
        formError.value = String(error);
    } finally {
        isSubmitting.value = false;
    }
};

const getSourceTypeLabel = (loc: MediaLocation): string => {
    if (loc.sourceType === "local_folder") return tr("Local Folder");
    if (loc.sourceType === "network_share") return tr("Network Share");
    if (loc.pathOrUrl.startsWith("playlist:")) return tr("Saved Playlist");
    return tr("Custom Path");
};

const getLocationTargetSummary = (loc: MediaLocation): string => {
    if (loc.sourceType === "network_share") {
        const conn = networkConnections.value.find(
            (item) => item.id === loc.connectionId,
        );
        const hostLabel = conn ? conn.label : loc.pathOrUrl;
        return loc.subpath ? `${hostLabel} · ${loc.subpath}` : hostLabel;
    }
    if (loc.pathOrUrl.startsWith("playlist:")) {
        const id = loc.pathOrUrl.slice("playlist:".length);
        const found = savedPlaylists.value.find((pl) => pl.id === id);
        return found ? found.name : loc.pathOrUrl;
    }
    return loc.pathOrUrl;
};

const getLocationStatusLine = (loc: MediaLocation): string => {
    const typeText = getSourceTypeLabel(loc);
    if (isScanningLocation(loc.id)) {
        const progress = scanProgressByLocation.value[loc.id];
        if (progress && progress.status === "scanning") {
            return `${typeText} · ${tr("Scanning…")} ${progress.foundItems} ${tr("items")}`;
        }
        return `${typeText} · ${tr("Scanning…")}`;
    }
    const itemCountText = `${loc.lastItemCount} ${tr(
        loc.lastItemCount === 1 ? "item" : "items",
    )}`;
    const scannedText = loc.lastScannedAt
        ? `${tr("Scanned")} ${formatMonthDay(loc.lastScannedAt)}`
        : tr("Not scanned yet");
    return `${typeText} · ${itemCountText} · ${scannedText}`;
};

const onToggleRecursive = async (loc: MediaLocation) => {
    await updateLocation({
        id: loc.id,
        recursive: !loc.recursive,
    });
};
</script>

<template>
    <div
        class="media-locations"
        :class="{ 'media-locations--compact': props.compact }"
    >
        <div class="media-locations__composer">
            <div class="media-locations__composer-head">
                <div
                    class="panel__tabs media-locations__source-tabs"
                    role="tablist"
                    :aria-label="tr('Location source type')"
                >
                    <button
                        v-for="opt in sourceTypeOptions"
                        :key="opt.id"
                        class="panel__tab media-locations__source-tab"
                        :class="{
                            'panel__tab--active': activeSourceType === opt.id,
                        }"
                        type="button"
                        role="tab"
                        :aria-selected="activeSourceType === opt.id"
                        @click="
                            activeSourceType = opt.id;
                            formError = '';
                        "
                    >
                        {{ tr(opt.label) }}
                    </button>
                </div>
            </div>

            <div
                v-if="activeSourceType === 'local_folder'"
                class="media-locations__fields"
            >
                <div
                    v-if="!props.compact"
                    class="media-locations__dropzone"
                    :class="{
                        'media-locations__dropzone--active': isDropHighlightActive,
                        'media-locations__dropzone--busy': isProcessingModalFolderDrop,
                    }"
                    @dragenter.prevent="onHtmlDragEnter"
                    @dragover.prevent="onHtmlDragOver"
                    @dragleave.prevent="onHtmlDragLeave"
                    @drop.prevent="onHtmlDrop"
                >
                    <svg class="media-locations__drop-icon" viewBox="0 0 24 24" aria-hidden="true">
                        <path d="M3 7a2 2 0 0 1 2-2h4.2l2 2H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" />
                        <path d="M12 10.5v5m0-5-2 2m2-2 2 2" />
                    </svg>
                    <div class="media-locations__drop-copy">
                        <div class="media-locations__drop-title">
                            {{
                                isProcessingModalFolderDrop
                                    ? tr("Inspecting dropped folders…")
                                    : isDropHighlightActive
                                      ? tr("Release to add dropped folders to your custom media paths")
                                      : tr("Drop folders here to add to your library")
                            }}
                        </div>
                        <div class="media-locations__drop-sub">
                            {{
                                tr(
                                    "Drag & drop folders directly here in the desktop app, or browse to select a folder.",
                                )
                            }}
                        </div>
                    </div>
                </div>
                <div class="media-locations__path-row">
                    <input
                        v-model="localFolderPath"
                        class="panel__input media-locations__input"
                        type="text"
                        :placeholder="tr('Choose or paste a folder path...')"
                    />
                    <button
                        class="panel__action panel__action--ghost media-locations__btn"
                        type="button"
                        @click="onBrowseLocalFolder"
                    >
                        {{ tr("Browse Folder") }}
                    </button>
                </div>
                <div class="media-locations__meta-row">
                    <input
                        v-model="localFolderLabel"
                        class="panel__input media-locations__input media-locations__input--label"
                        type="text"
                        :placeholder="tr('Display name (optional)')"
                    />
                    <label class="media-locations__recursive-check">
                        <input
                            v-model="scanRecursively"
                            type="checkbox"
                            class="media-locations__checkbox"
                        />
                        <span>{{ tr("Include subfolders") }}</span>
                    </label>
                    <button
                        class="panel__action panel__action--accent media-locations__btn"
                        type="button"
                        :disabled="!canSubmit"
                        @click="onSubmitAdd"
                    >
                        {{
                            isSubmitting
                                ? tr("Scanning…")
                                : tr("Add & Scan")
                        }}
                    </button>
                </div>
            </div>

            <div
                v-else-if="activeSourceType === 'network_share'"
                class="media-locations__fields"
            >
                <div
                    v-if="!networkConnections.length"
                    class="media-locations__hint"
                >
                    {{
                        tr(
                            "No saved network shares found. Add an SMB, WebDAV, or DLNA connection in the Network panel first.",
                        )
                    }}
                </div>
                <template v-else>
                    <div class="media-locations__path-row">
                        <div class="media-locations__select-box">
                            <CustomSelect
                                v-model="selectedConnectionId"
                                :options="networkConnectionOptions"
                                :aria-label="tr('Network connection')"
                            />
                        </div>
                        <input
                            v-model="networkSubpath"
                            class="panel__input media-locations__input"
                            type="text"
                            :placeholder="tr('Subpath (optional, e.g. /Movies)')"
                        />
                    </div>
                    <div class="media-locations__meta-row">
                        <input
                            v-model="networkLabel"
                            class="panel__input media-locations__input media-locations__input--label"
                            type="text"
                            :placeholder="tr('Display name (optional)')"
                        />
                        <label class="media-locations__recursive-check">
                            <input
                                v-model="scanRecursively"
                                type="checkbox"
                                class="media-locations__checkbox"
                            />
                            <span>{{ tr("Include subfolders") }}</span>
                        </label>
                        <button
                            class="panel__action panel__action--accent media-locations__btn"
                            type="button"
                            :disabled="!canSubmit"
                            @click="onSubmitAdd"
                        >
                            {{
                                isSubmitting
                                    ? tr("Scanning…")
                                    : tr("Add & Scan")
                            }}
                        </button>
                    </div>
                </template>
            </div>

            <div v-else class="media-locations__fields">
                <div class="media-locations__custom-mode-row">
                    <div class="panel__tabs media-locations__subtabs">
                        <button
                            class="panel__tab"
                            :class="{
                                'panel__tab--active': customMode === 'path',
                            }"
                            type="button"
                            @click="customMode = 'path'"
                        >
                            {{ tr("Path / URL / .m3u") }}
                        </button>
                        <button
                            class="panel__tab"
                            :class="{
                                'panel__tab--active': customMode === 'playlist',
                            }"
                            type="button"
                            @click="customMode = 'playlist'"
                        >
                            {{ tr("Saved Playlist") }}
                        </button>
                    </div>
                </div>

                <div
                    v-if="customMode === 'path'"
                    class="media-locations__path-row"
                >
                    <input
                        v-model="customPathOrUrl"
                        class="panel__input media-locations__input"
                        type="text"
                        :placeholder="
                            tr(
                                'Enter file, folder, stream URL, or .m3u / .m3u8 / .pls path...',
                            )
                        "
                    />
                    <button
                        class="panel__action panel__action--ghost media-locations__btn"
                        type="button"
                        @click="onBrowseCustomFile"
                    >
                        {{ tr("Browse File") }}
                    </button>
                </div>
                <div v-else class="media-locations__path-row">
                    <div
                        v-if="savedPlaylistOptions.length"
                        class="media-locations__select-box"
                    >
                        <CustomSelect
                            v-model="selectedSavedPlaylistId"
                            :options="savedPlaylistOptions"
                            :aria-label="tr('Saved playlist')"
                        />
                    </div>
                    <div v-else class="media-locations__hint">
                        {{ tr("No saved playlists available.") }}
                    </div>
                </div>

                <div class="media-locations__meta-row">
                    <input
                        v-model="customLabel"
                        class="panel__input media-locations__input media-locations__input--label"
                        type="text"
                        :placeholder="tr('Display name (optional)')"
                    />
                    <label
                        v-if="customMode === 'path'"
                        class="media-locations__recursive-check"
                    >
                        <input
                            v-model="scanRecursively"
                            type="checkbox"
                            class="media-locations__checkbox"
                        />
                        <span>{{ tr("Include subfolders") }}</span>
                    </label>
                    <button
                        class="panel__action panel__action--accent media-locations__btn"
                        type="button"
                        :disabled="!canSubmit"
                        @click="onSubmitAdd"
                    >
                        {{
                            isSubmitting
                                ? tr("Scanning…")
                                : tr("Add & Scan")
                        }}
                    </button>
                </div>
            </div>

            <p
                v-if="modalDropFeedback"
                class="media-locations__drop-feedback"
                :class="`media-locations__drop-feedback--${modalDropFeedback.kind}`"
                role="status"
            >
                {{ modalDropFeedback.message }}
            </p>
            <p
                v-if="formError || locationError"
                class="panel__validation media-locations__error"
                role="status"
            >
                {{ formError || locationError }}
            </p>
        </div>

        <div class="media-locations__list-header">
            <span class="media-locations__list-count">
                {{ locations.length }}
                {{ tr(locations.length === 1 ? "location" : "locations") }}
            </span>
            <button
                v-if="locations.length"
                class="panel__action panel__action--ghost media-locations__btn media-locations__btn--sm"
                type="button"
                :disabled="isScanningAny"
                @click="scanAllLocations"
            >
                {{ isScanningAny ? tr("Scanning…") : tr("Rescan All") }}
            </button>
        </div>

        <div v-if="!locations.length" class="media-locations__empty">
            <div class="media-locations__empty-title">
                {{ tr("No media locations configured") }}
            </div>
            <div class="media-locations__empty-copy">
                {{
                    tr(
                        "Add a local folder, saved network share, or playlist source above, then scan manually whenever your media changes.",
                    )
                }}
            </div>
        </div>

        <div v-else class="panel__table panel__table--card media-locations__list">
            <div
                v-for="loc in locations"
                :key="loc.id"
                class="media-locations__row"
            >
                <div class="media-locations__row-info">
                    <div class="media-locations__row-title">{{ loc.label }}</div>
                    <div class="media-locations__row-meta">
                        {{ getLocationStatusLine(loc) }}
                    </div>
                    <div
                        class="media-locations__row-target"
                        :title="getLocationTargetSummary(loc)"
                    >
                        {{ getLocationTargetSummary(loc) }}
                    </div>
                    <div
                        v-if="loc.lastError"
                        class="media-locations__row-error"
                    >
                        {{ loc.lastError }}
                    </div>
                </div>
                <div class="media-locations__row-actions">
                    <button
                        v-if="loc.sourceType !== 'custom_path'"
                        class="panel__action panel__action--ghost media-locations__btn media-locations__btn--sm"
                        type="button"
                        :title="tr('Toggle recursive subfolder scanning')"
                        @click="onToggleRecursive(loc)"
                    >
                        {{
                            loc.recursive
                                ? tr("Recursive")
                                : tr("Top Folder")
                        }}
                    </button>
                    <button
                        class="panel__action panel__action--ghost media-locations__btn media-locations__btn--sm"
                        type="button"
                        :disabled="isScanningLocation(loc.id)"
                        @click="scanLocation(loc.id)"
                    >
                        {{
                            isScanningLocation(loc.id)
                                ? tr("Scanning…")
                                : tr("Rescan")
                        }}
                    </button>
                    <button
                        class="panel__reset panel__reset--danger media-locations__btn media-locations__btn--sm"
                        type="button"
                        :disabled="isScanningLocation(loc.id)"
                        @click="removeLocation(loc.id)"
                    >
                        {{ tr("Remove") }}
                    </button>
                </div>
            </div>
        </div>
    </div>
</template>

<style scoped>
.media-locations {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
    box-sizing: border-box;
    --panel-select-card-bg: var(--surface-elevated);
    --panel-select-card-border: var(--surface-border);
    --panel-select-card-text: var(--text-color);
    --panel-select-card-arrow: var(--text-muted);
    --panel-select-card-hover-bg: var(--surface-interactive);
    --panel-select-card-hover-border: var(--surface-border-strong);
    --panel-select-card-focus-bg: var(--surface-elevated);
    --panel-select-card-focus-border: var(--focus-color);
    --panel-select-card-focus-glow: var(--accent-soft);
    --panel-select-menu-bg: var(--glass-bg-strong);
    --panel-select-menu-border: var(--surface-border-strong);
    --panel-select-menu-hover-bg: var(--surface-subtle);
    --panel-select-menu-selected-bg: var(--accent-soft);
    --panel-select-menu-selected-border: var(--surface-border-strong);
}

.media-locations__composer {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    border: 1px solid var(--surface-border);
    background: var(--surface-subtle);
}

.media-locations__composer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
}

.media-locations__source-tabs,
.media-locations__subtabs {
    width: fit-content;
    max-width: 100%;
}

.media-locations__source-tab {
    white-space: nowrap;
}

.media-locations__fields {
    display: flex;
    flex-direction: column;
    gap: 8px;
}

.media-locations__path-row,
.media-locations__meta-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
}

.media-locations__input {
    flex: 1 1 220px;
    min-width: 0;
    height: 34px;
    border-radius: 8px;
}

.media-locations__input--label {
    flex: 1 1 160px;
}

.media-locations__select-box {
    flex: 1 1 200px;
    min-width: 0;
}

.media-locations__recursive-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-color);
    opacity: 0.86;
    white-space: nowrap;
    cursor: pointer;
    user-select: none;
}

.media-locations__checkbox {
    width: 14px;
    height: 14px;
    accent-color: var(--accent-primary);
    cursor: pointer;
}

.media-locations__btn {
    white-space: nowrap;
    flex-shrink: 0;
    height: 34px;
    padding: 0 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
}

.media-locations__btn--sm {
    height: 28px;
    padding: 0 10px;
    font-size: 11px;
    border-radius: 8px;
}

.media-locations__hint {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-muted);
    padding: 4px 0;
}

.media-locations__dropzone {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    border: 1.5px dashed var(--surface-border-strong);
    background: var(--surface-elevated);
    transition:
        border-color var(--motion-fast),
        background-color var(--motion-fast);
}

.media-locations__dropzone--active {
    border-color: var(--accent-primary);
    background: var(--accent-soft);
}

.media-locations__dropzone--busy {
    opacity: 0.72;
}

.media-locations__drop-icon {
    width: 24px;
    height: 24px;
    flex: 0 0 auto;
    stroke: var(--text-color);
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    fill: var(--accent-soft);
}

.media-locations__dropzone--active .media-locations__drop-icon {
    stroke: var(--accent-primary);
    fill: var(--accent-soft);
}

.media-locations__drop-copy {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
}

.media-locations__drop-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-color);
}

.media-locations__drop-sub {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.35;
}

.media-locations__drop-feedback {
    margin: 0;
    padding: 8px 11px;
    border-radius: 8px;
    font-size: 12px;
    line-height: 1.4;
    border: 1px solid var(--surface-border-strong);
    background: var(--surface-elevated);
    color: var(--text-color);
}

.media-locations__drop-feedback--success {
    border-color: var(--success-color);
    background: var(--success-soft);
}

.media-locations__drop-feedback--error {
    border-color: var(--danger-border);
    background: var(--danger-soft);
    color: var(--danger-color);
}

.media-locations__error {
    margin-top: 2px;
}

.media-locations__list-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 2px;
}

.media-locations__list-count {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.media-locations__empty {
    padding: 18px 16px;
    border-radius: 12px;
    border: 1px dashed var(--surface-border-strong);
    background: var(--surface-subtle);
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 4px;
}

.media-locations__empty-title {
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 600;
    color: var(--text-color);
}

.media-locations__empty-copy {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-muted);
}

.media-locations__list {
    border-radius: 12px;
}

.media-locations__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-top: 1px solid var(--surface-border);
}

.media-locations__row:first-child {
    border-top: none;
}

.media-locations__row-info {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
}

.media-locations__row-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-color);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.media-locations__row-meta {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.media-locations__row-target {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    opacity: 0.78;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.media-locations__row-error {
    font-size: 11px;
    color: var(--danger-color);
    line-height: 1.35;
}

.media-locations__row-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
}

@media (max-width: 640px) {
    .media-locations__row {
        flex-direction: column;
        align-items: flex-start;
    }

    .media-locations__row-actions {
        width: 100%;
        justify-content: flex-end;
    }
}

@media (prefers-reduced-motion: reduce) {
    .media-locations__dropzone {
        transition: none;
    }
}
</style>
