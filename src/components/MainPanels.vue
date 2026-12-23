<script setup lang="ts">
import type { HistoryEntry } from "../types/history";
import type { MediaLibraryItem } from "../types/mediaLibrary";
import type { NetworkPlayRequest } from "../types/network";
import HomePanel from "../panels/HomePanel.vue";
import HistoryPanel from "../panels/HistoryPanel.vue";
import NetworkPanel from "../panels/NetworkPanel.vue";
import SettingsPanel from "../panels/SettingsPanel.vue";

const props = defineProps<{
    isFileLoaded: boolean;
    hover: boolean;
    history: HistoryEntry[];
    historyReady: boolean;
    hideHistory: boolean;
    mode: "home" | "history" | "network" | "settings";
    currentUrl: string;
    favoritePaths: string[];
}>();

const emit = defineEmits<{
    (e: "update:hover", value: boolean): void;
    (e: "open-file-picker"): void;
    (e: "play-history", entry: HistoryEntry): void;
    (e: "play-network", payload: NetworkPlayRequest): void;
    (e: "play-library-item", item: MediaLibraryItem): void;
    (e: "play-folder", paths: string[]): void;
    (e: "toggle-favorite", item: MediaLibraryItem): void;
    (e: "clear-history"): void;
    (e: "remove-history", entry: HistoryEntry): void;
    (e: "toggle-pin-history", entry: HistoryEntry): void;
}>();

const showPanels = () => !props.isFileLoaded;
</script>

<template>
    <div class="main-panels ui-surface">
        <div
            :class="[
                'main-panels__content',
                { 'main-panels__content--history': props.mode === 'history' },
                {
                    'main-panels__content--aligned-panel':
                        props.mode === 'home' ||
                        props.mode === 'network' ||
                        props.mode === 'settings',
                },
            ]"
            >
            <HomePanel
                v-if="props.mode === 'home' && showPanels()"
                :is-file-loaded="props.isFileLoaded"
                :hover="props.hover"
                :history="props.history"
                :favorite-paths="props.favoritePaths"
                @open-file-picker="emit('open-file-picker')"
                @update:hover="emit('update:hover', $event)"
                @play-history="emit('play-history', $event)"
                @play-library-item="emit('play-library-item', $event)"
                @play-folder="emit('play-folder', $event)"
                @toggle-favorite="emit('toggle-favorite', $event)"
                />

            <HistoryPanel
                v-if="
                showPanels() &&
                props.mode === 'history' &&
                !props.hideHistory
                "
                :history="props.history"
                :is-loading="!props.historyReady"
                @play-history="emit('play-history', $event)"
                @clear-history="emit('clear-history')"
                @remove-history="emit('remove-history', $event)"
                @toggle-pin-history="emit('toggle-pin-history', $event)"
                />

            <NetworkPanel
                v-show="showPanels() && props.mode === 'network'"
                :history="props.history"
                :current-url="props.currentUrl"
                :is-file-loaded="props.isFileLoaded"
                :is-visible="showPanels() && props.mode === 'network'"
                @play-network="emit('play-network', $event)"
                />

            <SettingsPanel v-if="showPanels() && props.mode === 'settings'" />
        </div>
    </div>
</template>

<style scoped>
.main-panels {
    position: fixed;
    top: var(--top-bar-height);
    left: var(--sidebar-width);
    right: 0;
    bottom: 0;
    display: flex;
    justify-content: center;
    align-items: stretch;
    width: auto;
    height: auto;
    box-sizing: border-box;
    min-height: 0;
    z-index: 10;
    pointer-events: none;
    background: transparent;
    border-color: transparent;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
}

.main-panels__content {
    width: 100%;
    max-width: 1180px;
    margin: 0 auto;
    padding: 20px 36px 24px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    height: 100%;
    min-height: 0;
    gap: 18px;
    pointer-events: auto;
}

.main-panels__content--history {
    padding-top: 20px;
}

.main-panels__content--aligned-panel {
    justify-content: flex-start;
}

@media (max-width: 859px) {
    .main-panels__content {
        padding: 14px 18px 18px;
    }
}

:root[data-platform="android"] .main-panels__content {
    padding: 12px 14px 16px;
}
</style>
