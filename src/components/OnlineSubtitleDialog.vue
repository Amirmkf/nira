<script setup lang="ts">
import type {
    OnlineSubtitleProviderId,
    OnlineSubtitleProviderTab,
    OnlineSubtitleSearchResult,
} from "../composables/useMediaTracks";

const props = defineProps<{
    open: boolean;
    providerTabs: OnlineSubtitleProviderTab[];
    activeProviderId: OnlineSubtitleProviderId;
    results: OnlineSubtitleSearchResult[];
    loading: boolean;
    applying: boolean;
    errorMessage: string;
}>();

const emit = defineEmits<{
    (e: "close"): void;
    (e: "providerChange", providerId: OnlineSubtitleProviderId): void;
    (e: "select", result: OnlineSubtitleSearchResult): void;
}>();

const formatDownloads = (downloads?: number | null) => {
    if (downloads === null || downloads === undefined) return "";
    return `${downloads.toLocaleString()} downloads`;
};
</script>

<template>
    <Teleport to="body">
        <div v-if="props.open" class="online-subtitle-dialog" @keydown.esc="emit('close')">
            <div class="online-subtitle-dialog__backdrop" @click="emit('close')"></div>
            <div class="online-subtitle-dialog__panel ui-surface" role="dialog" aria-modal="true">
                <div class="online-subtitle-dialog__header">
                    <div
                        class="online-subtitle-dialog__tabs"
                        role="tablist"
                        aria-label="Online subtitle source"
                    >
                        <button
                            v-for="provider in props.providerTabs"
                            :key="provider.id"
                            class="online-subtitle-dialog__tab"
                            :class="{
                                'online-subtitle-dialog__tab--active':
                                    provider.id === props.activeProviderId,
                            }"
                            type="button"
                            role="tab"
                            :aria-selected="provider.id === props.activeProviderId"
                            :disabled="props.applying"
                            @click="emit('providerChange', provider.id)"
                        >
                            <span>{{ provider.label }}</span>
                            <span
                                v-if="provider.loading"
                                class="online-subtitle-dialog__tab-spinner"
                                aria-hidden="true"
                            ></span>
                            <span
                                v-else-if="provider.searched"
                                class="online-subtitle-dialog__tab-count"
                            >
                                {{ provider.count }}
                            </span>
                        </button>
                    </div>
                    <button
                        class="online-subtitle-dialog__close"
                        type="button"
                        :disabled="props.applying"
                        aria-label="Close"
                        @click="emit('close')"
                    >
                        <svg viewBox="0 0 24 24" aria-hidden="true">
                            <path d="M6 6l12 12M18 6 6 18" />
                        </svg>
                    </button>
                </div>
                <div v-if="props.loading" class="online-subtitle-dialog__state">
                    <span
                        class="online-subtitle-dialog__content-spinner"
                        aria-label="Searching"
                    ></span>
                </div>
                <div v-else-if="props.errorMessage" class="online-subtitle-dialog__error">
                    {{ props.errorMessage }}
                </div>
                <div v-else-if="!props.results.length" class="online-subtitle-dialog__state">
                    No subtitles found.
                </div>

                <div v-else class="online-subtitle-dialog__list">
                    <button
                        v-for="result in props.results"
                        :key="result.id"
                        class="online-subtitle-dialog__item"
                        type="button"
                        :disabled="props.applying"
                        @click="emit('select', result)"
                    >
                        <span class="online-subtitle-dialog__item-main">
                            <span class="online-subtitle-dialog__item-title">
                                {{ result.title }}
                            </span>
                            <span class="online-subtitle-dialog__item-file">
                                {{ result.fileName }}
                            </span>
                        </span>
                        <span class="online-subtitle-dialog__item-meta">
                            <span>{{ result.language }}</span>
                            <span v-if="formatDownloads(result.downloads)">
                                {{ formatDownloads(result.downloads) }}
                            </span>
                        </span>
                    </button>
                </div>

                <div v-if="props.applying" class="online-subtitle-dialog__applying">
                    Loading subtitle...
                </div>
            </div>
        </div>
    </Teleport>
</template>

<style scoped>
.online-subtitle-dialog {
    position: fixed;
    inset: 0;
    z-index: 230;
}

.online-subtitle-dialog__backdrop {
    position: absolute;
    inset: 0;
    background: rgba(6, 7, 10, 0.56);
    -webkit-backdrop-filter: blur(6px);
    backdrop-filter: blur(6px);
}

:global(:root[data-theme="light"]) .online-subtitle-dialog__backdrop {
    background: rgba(17, 17, 19, 0.28);
}

.online-subtitle-dialog__panel {
    position: absolute;
    top: 50%;
    left: 50%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    width: min(640px, calc(100% - 36px));
    max-height: min(680px, calc(100% - 36px));
    overflow: hidden;
    transform: translate(-50%, -50%);
    border: 1px solid var(--glass-border);
    border-radius: 14px;
    background: var(--glass-bg-strong);
    color: var(--text-color);
}

.online-subtitle-dialog__header {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px 52px;
    border-bottom: 1px solid var(--surface-border);
}

.online-subtitle-dialog__close {
    position: absolute;
    top: 50%;
    right: 14px;
    display: grid;
    width: 30px;
    height: 30px;
    place-items: center;
    transform: translateY(-50%);
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: var(--surface-subtle);
    color: var(--text-color);
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast);
}

.online-subtitle-dialog__close:hover:not(:disabled) {
    background: var(--surface-interactive);
    border-color: var(--surface-border-strong);
}

.online-subtitle-dialog__close:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.online-subtitle-dialog__close svg {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
}

.online-subtitle-dialog__close:disabled {
    opacity: 0.48;
    cursor: default;
}

.online-subtitle-dialog__tabs {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    min-width: 0;
    max-width: 100%;
    padding: 3px;
    border: 1px solid var(--surface-border);
    border-radius: 10px;
    background: var(--surface-subtle);
    overflow-x: auto;
}

.online-subtitle-dialog__tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 26px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    padding: 4px 10px;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.2;
    white-space: nowrap;
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        color var(--motion-fast);
}

.online-subtitle-dialog__tab:hover:not(:disabled) {
    color: var(--text-color);
    background: var(--surface-interactive);
}

.online-subtitle-dialog__tab--active {
    border-color: var(--accent-primary);
    background: var(--accent-primary);
    color: var(--accent-primary-ink);
}

.online-subtitle-dialog__tab--active:hover:not(:disabled) {
    background: var(--accent-primary);
    color: var(--accent-primary-ink);
}

.online-subtitle-dialog__tab:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 1px;
}

.online-subtitle-dialog__tab:disabled {
    opacity: 0.56;
    cursor: default;
}

.online-subtitle-dialog__tab-count {
    min-width: 16px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    text-align: center;
}

.online-subtitle-dialog__tab--active .online-subtitle-dialog__tab-count {
    background: rgba(127, 127, 138, 0.28);
    color: inherit;
}

.online-subtitle-dialog__tab-spinner {
    width: 9px;
    height: 9px;
    border: 2px solid var(--surface-border-strong);
    border-top-color: currentColor;
    border-radius: 50%;
    animation: online-subtitle-dialog-spin 0.7s linear infinite;
}

@keyframes online-subtitle-dialog-spin {
    to {
        transform: rotate(360deg);
    }
}

.online-subtitle-dialog__list {
    display: grid;
    min-height: 0;
    gap: 6px;
    overflow: auto;
    padding: 12px;
    overscroll-behavior: contain;
}

.online-subtitle-dialog__item {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 14px;
    align-items: center;
    width: 100%;
    min-height: 64px;
    padding: 11px 12px;
    border: 1px solid var(--surface-border);
    border-radius: 10px;
    background: var(--surface-elevated);
    color: var(--text-color);
    text-align: left;
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast);
}

.online-subtitle-dialog__item:hover:not(:disabled) {
    border-color: var(--surface-border-strong);
    background: var(--surface-subtle);
}

.online-subtitle-dialog__item:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.online-subtitle-dialog__item:disabled {
    opacity: 0.62;
    cursor: default;
}

.online-subtitle-dialog__item-main {
    min-width: 0;
}

.online-subtitle-dialog__item-title,
.online-subtitle-dialog__item-file {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.online-subtitle-dialog__item-title {
    font-size: 13px;
    font-weight: 600;
}

.online-subtitle-dialog__item-file {
    margin-top: 4px;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 11.5px;
}

.online-subtitle-dialog__item-meta {
    display: grid;
    gap: 4px;
    justify-items: end;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
}

.online-subtitle-dialog__state,
.online-subtitle-dialog__error,
.online-subtitle-dialog__applying {
    padding: 20px 16px;
    color: var(--text-muted);
    font-size: 13px;
}

.online-subtitle-dialog__content-spinner {
    display: block;
    width: 18px;
    height: 18px;
    border: 2px solid var(--surface-border-strong);
    border-top-color: var(--accent-primary);
    border-radius: 50%;
    animation: online-subtitle-dialog-spin 0.7s linear infinite;
}

.online-subtitle-dialog__error {
    color: var(--danger-color);
}

.online-subtitle-dialog__applying {
    border-top: 1px solid var(--surface-border);
}

@media (prefers-reduced-motion: reduce) {
    .online-subtitle-dialog__close,
    .online-subtitle-dialog__tab,
    .online-subtitle-dialog__item {
        transition: none;
    }

    .online-subtitle-dialog__tab-spinner,
    .online-subtitle-dialog__content-spinner {
        animation: none;
    }
}
</style>
