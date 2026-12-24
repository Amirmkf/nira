<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { settingsLocale, translateSettingsText } from "../i18n";
import type { HistoryEntry } from "../types/history";
import { formatDateTime } from "../utils/formatDateTime";
import { formatMonthDay } from "../utils/formatMonthDay";
import { formatTime } from "../utils/formatTime";
import { useBrowseLocationState } from "../composables/useBrowseLocationState";
import { useHistoryPanel } from "../composables/useHistoryPanel";

const props = defineProps<{
    history: HistoryEntry[];
    isLoading: boolean;
}>();

const emit = defineEmits<{
    (e: "play-history", entry: HistoryEntry): void;
    (e: "clear-history"): void;
    (e: "remove-history", entry: HistoryEntry): void;
    (e: "toggle-pin-history", entry: HistoryEntry): void;
}>();

const {
    expandedPath,
    getDisplayName,
    getDisplayPath,
    getProtocolBadges,
    getPlaybackProgressPercent,
    getPlaybackProgressLabel,
    middleEllipsis,
    toggleExpanded,
    clearExpandedIfMatches,
} = useHistoryPanel();

const browseLocation = useBrowseLocationState();
const savedHistoryState = browseLocation.getHistoryState();

const listEl = ref<HTMLElement | null>(null);
const searchQuery = ref(savedHistoryState.searchQuery);

let pendingScrollRestore = savedHistoryState.scrollTop > 0;
let isRestoringScroll = false;
let restoreScrollRafId: number | null = null;

const cancelPendingScrollRestore = () => {
    if (restoreScrollRafId !== null && typeof window !== "undefined") {
        window.cancelAnimationFrame(restoreScrollRafId);
        restoreScrollRafId = null;
    }
};

const saveHistoryState = (immediate = false) => {
    browseLocation.updateHistoryState(
        {
            searchQuery: searchQuery.value,
            scrollTop:
                listEl.value && !isRestoringScroll
                ? listEl.value.scrollTop
                : undefined,
        },
        immediate,
    );
};

const onListScroll = () => {
    if (!listEl.value || isRestoringScroll || props.isLoading) return;
    browseLocation.updateHistoryState({ scrollTop: listEl.value.scrollTop });
};

const restoreListScroll = () => {
    if (!listEl.value || props.isLoading || !pendingScrollRestore) return;
    const targetTop = browseLocation.getHistoryState().scrollTop;
    if (targetTop <= 0) {
        pendingScrollRestore = false;
        return;
    }
    cancelPendingScrollRestore();
    isRestoringScroll = true;
    void nextTick(() => {
        if (typeof window === "undefined") {
            if (listEl.value) listEl.value.scrollTop = targetTop;
            isRestoringScroll = false;
            pendingScrollRestore = false;
            return;
        }
        restoreScrollRafId = window.requestAnimationFrame(() => {
            restoreScrollRafId = null;
            if (listEl.value) {
                listEl.value.scrollTop = targetTop;
            }
            isRestoringScroll = false;
            pendingScrollRestore = false;
        });
    });
};

const onPlayEntry = (entry: HistoryEntry) => {
    saveHistoryState(true);
    emit("play-history", entry);
};

watch(searchQuery, (nextQuery) => {
    browseLocation.updateHistoryState({ searchQuery: nextQuery, scrollTop: 0 });
    pendingScrollRestore = false;
    if (listEl.value) listEl.value.scrollTop = 0;
});

watch(
    [listEl, () => props.isLoading],
    ([el, loading]) => {
        if (el && !loading) {
            restoreListScroll();
        }
    },
    { flush: "post" },
);

onMounted(() => {
    if (!props.isLoading) {
        restoreListScroll();
    }
});

onBeforeUnmount(() => {
    saveHistoryState(true);
    cancelPendingScrollRestore();
});

const onRemoveEntry = (entry: HistoryEntry) => {
    emit("remove-history", entry);
    clearExpandedIfMatches(entry.path);
};

const tr = (text: string): string =>
    translateSettingsText(settingsLocale.value, text);

const filteredHistory = computed(() => {
    const query = searchQuery.value.trim().toLowerCase();
    if (!query) return props.history;
    return props.history.filter((entry) => {
        const name = getDisplayName(entry).toLowerCase();
        const path = getDisplayPath(entry.path).toLowerCase();
        return name.includes(query) || path.includes(query);
    });
});

const groupedHistory = computed(() => {
    const now = new Date();
    const startOfToday = new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate(),
    ).getTime();

    const pinned: HistoryEntry[] = [];
    const today: HistoryEntry[] = [];
    const earlier: HistoryEntry[] = [];

    for (const entry of filteredHistory.value) {
        if (entry.isPinned) {
            pinned.push(entry);
        } else if ((entry.lastPlayedAt ?? 0) >= startOfToday) {
            today.push(entry);
        } else {
            earlier.push(entry);
        }
    }

    const groups: Array<{ id: string; label: string; entries: HistoryEntry[] }> = [];
    if (pinned.length) {
        groups.push({ id: "pinned", label: tr("Pinned"), entries: pinned });
    }
    if (today.length) {
        groups.push({ id: "today", label: tr("Today"), entries: today });
    }
    if (earlier.length) {
        groups.push({ id: "earlier", label: tr("Earlier"), entries: earlier });
    }
    return groups;
});
</script>

<template>
    <div class="history panel panel--history">
        <div class="panel__header">
            <div class="history__title-wrap">
                <div class="panel__title">{{ tr("History") }}</div>
                <span v-if="props.history.length" class="history__count">
                    {{ props.history.length }}
                </span>
            </div>
            <div class="history__header-actions">
                <div v-if="props.history.length" class="history__search-wrap">
                    <svg
                        class="history__search-icon"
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
                        class="panel__input history__search-input"
                        type="search"
                        :placeholder="tr('Search history...')"
                        :aria-label="tr('Search history...')"
                        />
                </div>
                <button
                    class="panel__reset"
                    type="button"
                    @click.stop="emit('clear-history')"
                    :disabled="props.isLoading || !props.history.length"
                    >
                    {{ tr("Clear") }}
                </button>
            </div>
        </div>
        <div class="panel__stack">
            <div class="panel__section panel__section--grow">
                <div class="history__content">
                    <div v-if="props.isLoading" class="panel__skeleton">
                        <div class="panel__skeleton-row"></div>
                        <div class="panel__skeleton-row"></div>
                        <div class="panel__skeleton-row"></div>
                    </div>

                    <div v-else-if="!props.history.length" class="panel__empty">
                        <div class="panel__empty-title">{{ tr("No recent plays") }}</div>
                        <div class="panel__empty-body">
                            {{ tr("Open a file to start building your playback history.") }}
                        </div>
                    </div>

                    <div v-else-if="!filteredHistory.length" class="panel__empty">
                        <div class="panel__empty-title">{{ tr("No matching history") }}</div>
                        <div class="panel__empty-body">
                            {{ tr("Try a different search keyword or clear the filter.") }}
                        </div>
                    </div>

                    <div
                        v-else
                        ref="listEl"
                        class="history__list"
                        @scroll.passive="onListScroll"
                        >
                        <section
                            v-for="group in groupedHistory"
                            :key="group.id"
                            class="history__group"
                            >
                            <div class="history__group-head">
                                <span class="history__group-title">{{ group.label }}</span>
                                <span class="history__group-count">{{ group.entries.length }}</span>
                            </div>
                            <div class="history__group-card">
                                <div
                                    v-for="entry in group.entries"
                                    :key="entry.path"
                                    class="history__item"
                                    role="button"
                                    tabindex="0"
                                    @click="onPlayEntry(entry)"
                                    @keydown.enter="onPlayEntry(entry)"
                                    @keydown.space.prevent="onPlayEntry(entry)"
                                    >
                                    <div class="history__header">
                                        <button
                                            class="history__toggle"
                                            type="button"
                                            @click.stop="toggleExpanded(entry.path)"
                                            @keydown.enter.stop
                                            @keydown.space.prevent.stop
                                            :aria-expanded="expandedPath === entry.path"
                                            :title="
                                            expandedPath === entry.path
                                            ? tr('Collapse')
                                            : tr('Expand')
                                            "
                                            >
                                            <svg
                                                class="history__chevron"
                                                :class="{
                                                    'history__chevron--open':
                                                        expandedPath === entry.path,
                                                }"
                                                viewBox="0 0 24 24"
                                                fill="none"
                                                stroke="currentColor"
                                                stroke-width="2"
                                                stroke-linecap="round"
                                                stroke-linejoin="round"
                                                aria-hidden="true"
                                                >
                                                <path d="M6 9l6 6 6-6" />
                                            </svg>
                                        </button>
                                        <div class="history__main">
                                            <div
                                                class="history__name"
                                                :class="{
                                                    'history__name--expanded':
                                                        expandedPath === entry.path,
                                                }"
                                                >
                                                {{
                                                middleEllipsis(
                                                    getDisplayName(entry),
                                                )
                                                }}
                                            </div>
                                            <span class="history__protocols">
                                                <template
                                                    v-for="(badge, idx) in getProtocolBadges(entry)"
                                                    :key="badge.id"
                                                    >
                                                    <span
                                                        v-if="idx > 0"
                                                        class="history__protocol-sep"
                                                        aria-hidden="true"
                                                        >
                                                        ·
                                                    </span>
                                                    <span
                                                        class="history__protocol"
                                                        :class="`history__protocol--${badge.id}`"
                                                        :title="`${tr('Resume')} ${getPlaybackProgressLabel(entry)}`"
                                                        >
                                                        {{ badge.label }}
                                                    </span>
                                                </template>
                                                <span
                                                    v-if="!entry.isLivePlayback && entry.duration > 0"
                                                    class="history__progress-inline"
                                                    :title="`${tr('Resume')} ${getPlaybackProgressLabel(entry)}`"
                                                    >
                                                    <span class="history__progress-track">
                                                        <span
                                                            class="history__progress-fill"
                                                            :style="{ width: `${getPlaybackProgressPercent(entry)}%` }"
                                                            ></span>
                                                    </span>
                                                    <span class="history__progress-pct">
                                                        {{ Math.round(getPlaybackProgressPercent(entry)) }}%
                                                    </span>
                                                </span>
                                            </span>
                                        </div>
                                        <div class="history__side">
                                            <span
                                                class="history__last-played"
                                                :title="formatDateTime(entry.lastPlayedAt)"
                                                >
                                                {{ formatMonthDay(entry.lastPlayedAt) }}
                                            </span>
                                            <button
                                                class="history__pin"
                                                :class="{
                                                    'history__pin--active': entry.isPinned,
                                                }"
                                                type="button"
                                                :aria-label="
                                                entry.isPinned
                                                ? tr('Unpin history item')
                                                : tr('Pin history item')
                                                "
                                                :title="
                                                entry.isPinned ? tr('Unpin from top') : tr('Pin to top')
                                                "
                                                @click.stop="emit('toggle-pin-history', entry)"
                                                @keydown.enter.stop
                                                @keydown.space.prevent.stop
                                                >
                                                <svg
                                                    class="history__pin-icon"
                                                    xmlns="http://www.w3.org/2000/svg"
                                                    viewBox="0 -960 960 960"
                                                    fill="currentColor"
                                                    aria-hidden="true"
                                                    >
                                                    <path d="m640-480 80 80v80H520v240l-40 40-40-40v-240H240v-80l80-80v-280h-40v-80h400v80h-40v280Zm-286 80h252l-46-46v-314H400v314l-46 46Zm126 0Z" />
                                                </svg>
                                            </button>
                                        </div>
                                    </div>
                                    <div
                                        v-if="expandedPath === entry.path"
                                        class="history__details"
                                        >
                                        <div class="history__meta history__meta--inline">
                                            <span class="history__meta-main">
                                                {{ formatTime(entry.lastPosition) }}
                                                /
                                                {{
                                                entry.duration > 0
                                                ? formatTime(entry.duration)
                                                : "—"
                                                }}
                                            </span>
                                            <span class="history__meta-sep">·</span>
                                            <span class="history__meta--secondary">
                                                {{ formatDateTime(entry.lastPlayedAt) }}
                                            </span>
                                        </div>
                                        <div class="history__path">
                                            {{ getDisplayPath(entry.path) }}
                                        </div>
                                        <button
                                            class="history__remove"
                                            type="button"
                                            :aria-label="tr('Remove history item')"
                                            @click.stop="onRemoveEntry(entry)"
                                            @keydown.enter.stop
                                            @keydown.space.prevent.stop
                                            >
                                            <svg
                                                class="history__remove-icon"
                                                xmlns="http://www.w3.org/2000/svg"
                                                height="24px"
                                                viewBox="0 -960 960 960"
                                                width="24px"
                                                fill="currentColor"
                                                >
                                                <path
                                                    d="M280-120q-33 0-56.5-23.5T200-200v-520h-40v-80h200v-40h240v40h200v80h-40v520q0 33-23.5 56.5T680-120H280Zm400-600H280v520h400v-520ZM360-280h80v-360h-80v360Zm160 0h80v-360h-80v360ZM280-720v520-520Z"
                                                    />
                                            </svg>
                                        </button>
                                    </div>
                                </div>
                            </div>
                        </section>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>

<style scoped src="../styles/panels.css"></style>

<style scoped>
.history {
    display: flex;
    flex-direction: column;
    gap: 16px;
    pointer-events: auto;
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
    transform: none;
    overflow: hidden;
}

.history__title-wrap {
    display: flex;
    align-items: baseline;
    gap: 10px;
}

.history__count {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.history__header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
}

.history__search-wrap {
    position: relative;
    display: flex;
    align-items: center;
}

.history__search-icon {
    position: absolute;
    left: 10px;
    width: 13px;
    height: 13px;
    color: var(--text-muted);
    pointer-events: none;
}

.history__search-input {
    width: 210px;
    height: 32px;
    padding: 0 10px 0 30px;
    font-size: 12px;
}

.history__content {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
}

.history__list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 2px 2px 12px;
    scrollbar-width: none;
    -ms-overflow-style: none;
}

.history__list::-webkit-scrollbar {
    width: 0;
    height: 0;
}

.history__group {
    display: flex;
    flex-direction: column;
    gap: 8px;
}

.history__group-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 0 2px;
}

.history__group-title {
    font-family: var(--font-display);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
}

.history__group-count {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.history__group-card {
    border: 1px solid var(--surface-border);
    border-radius: 10px;
    background: var(--surface-elevated);
    overflow: hidden;
}

.history__item {
    width: 100%;
    box-sizing: border-box;
    text-align: left;
    border: none;
    border-bottom: 1px solid var(--surface-border);
    --history-title-line-height: 20px;
    background: transparent;
    color: var(--text-color);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: background-color var(--motion-fast);
    cursor: pointer;
}

.history__item:last-child {
    border-bottom: none;
}

.history__item:hover {
    background: var(--surface-subtle);
}

.history__item:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: -2px;
}

.history__header {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    width: 100%;
}

.history__main {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 1 1 auto;
}

.history__toggle {
    width: 20px;
    height: 20px;
    border: none;
    background: transparent;
    padding: 0;
    display: grid;
    place-items: center;
    cursor: pointer;
    color: var(--text-muted);
    flex: 0 0 auto;
    border-radius: 5px;
    transition: color var(--motion-fast), background-color var(--motion-fast);
}

.history__toggle:hover {
    color: var(--text-color);
    background: var(--accent-soft);
}

.history__chevron {
    width: 15px;
    height: 15px;
    transform: rotate(-90deg);
    transition: transform var(--motion-fast);
}

.history__chevron--open {
    transform: rotate(0deg);
}

.history__name {
    font-size: 13px;
    font-weight: 500;
    line-height: var(--history-title-line-height);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 0 1 auto;
    min-width: 0;
    max-width: 100%;
}

.history__name--expanded {
    white-space: normal;
    overflow: visible;
    text-overflow: clip;
}

.history__protocols {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: 0 0 auto;
    height: var(--history-title-line-height);
    font-family: var(--font-mono);
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
}

.history__protocol {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
}

.history__protocol-sep {
    opacity: 0.45;
}

.history__protocol--live {
    color: var(--danger-color);
    font-weight: 600;
}

.history__protocol--live::before {
    content: "";
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--danger-color);
    flex: 0 0 auto;
}

.history__progress-inline {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-left: 2px;
}

.history__progress-track {
    width: 44px;
    height: 3px;
    border-radius: 999px;
    background: var(--surface-border-strong);
    overflow: hidden;
    display: inline-flex;
}

.history__progress-fill {
    height: 100%;
    background: var(--accent-primary);
}

.history__progress-pct {
    font-variant-numeric: tabular-nums;
    font-size: 10px;
    color: var(--text-muted);
}

.history__side {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    height: var(--history-title-line-height);
    flex: 0 0 auto;
}

.history__last-played {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    display: inline-flex;
    align-items: center;
    flex: 0 0 auto;
    min-width: 36px;
    text-align: right;
}

.history__pin {
    width: 26px;
    height: 26px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    padding: 0;
    border-radius: 6px;
    cursor: pointer;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    opacity: 0.5;
    transition:
        color var(--motion-fast),
        background-color var(--motion-fast),
        opacity var(--motion-fast);
}

.history__pin:hover {
    background: var(--accent-soft);
    color: var(--text-color);
    opacity: 1;
}

.history__pin:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 1px;
    opacity: 1;
}

.history__pin--active {
    color: var(--text-color);
    opacity: 1;
}

.history__pin-icon {
    width: 15px;
    height: 15px;
}

.history__details {
    padding-left: 30px;
    padding-right: 36px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    box-sizing: border-box;
    position: relative;
}

.history__remove {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 30px;
    height: 30px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    padding: 0;
    border-radius: 6px;
    cursor: pointer;
    display: grid;
    place-items: center;
    opacity: 0;
    pointer-events: none;
    transition:
        color var(--motion-fast),
        background-color var(--motion-fast),
        opacity var(--motion-fast);
}

.history__item:hover .history__remove,
.history__details:hover .history__remove,
.history__remove:focus-visible {
    opacity: 1;
    pointer-events: auto;
}

.history__remove:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 1px;
}

.history__remove-icon {
    width: 18px;
    height: 18px;
    fill: currentColor;
}

.history__remove:hover {
    background: var(--danger-soft);
    color: var(--danger-color);
}

.history__meta {
    font-size: 12px;
    color: var(--text-muted);
}

.history__meta--secondary {
    font-size: 11px;
    color: var(--text-muted);
}

.history__meta--inline {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
}

.history__meta-main {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--text-color);
}

.history__meta-sep {
    color: var(--text-muted);
    opacity: 0.45;
}

.history__path {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    word-break: break-all;
}

@media (max-width: 720px) {
    .history__search-input {
        width: 150px;
    }

    .history__main {
        flex-wrap: wrap;
        gap: 4px 10px;
    }
}

@media (prefers-reduced-motion: reduce) {
    .history__item,
    .history__toggle,
    .history__chevron,
    .history__pin,
    .history__remove {
        transition: none;
    }
}
</style>
