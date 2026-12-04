<script setup lang="ts">
import { computed } from "vue";

type StatusOverlayMode = "play" | "pause";

const props = defineProps<{
    isLoading: boolean;
    loadingSpeedBps?: number | null;
    loadError?: string;
    showStatusOverlay: boolean;
    statusOverlayMode: StatusOverlayMode;
    seekOverlayLeftText?: string;
    seekOverlayRightText?: string;
    seekOverlayLeftTimelineText?: string;
    volumeOverlayText?: string;
    zoomOverlayText?: { label: string; value: string } | null;
    hideSeekTimeline?: boolean;
    seekOverlayLeftPulseToken?: number;
    seekOverlayRightPulseToken?: number;
}>();

const emit = defineEmits<{
    (e: "retry-load"): void;
    (e: "dismiss-load-error"): void;
}>();

const loadErrorText = computed(() => props.loadError?.trim() || "");
const invalidAddressPrefix = "Invalid address.";
const isInvalidAddress = computed(() =>
    loadErrorText.value.startsWith(invalidAddressPrefix),
);
const loadErrorTitle = computed(() =>
    isInvalidAddress.value
        ? "Invalid address"
        : "Unable to open media",
);
const loadErrorDescription = computed(() =>
    isInvalidAddress.value
        ? loadErrorText.value.slice(invalidAddressPrefix.length).trim()
        : loadErrorText.value,
);

const loadingSpeedText = computed(() => {
    const speed = props.loadingSpeedBps ?? 0;
    if (!Number.isFinite(speed) || speed <= 0) return "";
    if (speed >= 1024 * 1024) {
        return `${(speed / (1024 * 1024)).toFixed(2)} MB/s`;
    }
    if (speed >= 1024) {
        return `${(speed / 1024).toFixed(1)} KB/s`;
    }
    return `${Math.round(speed)} B/s`;
});

const parseSeekOverlayText = (text?: string) => {
    if (!text) return null;
    const trimmed = text.trim();
    if (!trimmed) return null;
    const sign = trimmed.startsWith("-") ? "-" : "+";
    const value = trimmed.replace(/^[-+]\s*/, "");
    if (!value) return null;
    return { sign, value };
};

const seekOverlayLeftDisplay = computed(() =>
    parseSeekOverlayText(props.seekOverlayLeftText),
);
const seekOverlayRightDisplay = computed(() =>
    parseSeekOverlayText(props.seekOverlayRightText),
);
</script>

<template>
    <div v-if="isLoading || loadErrorText" class="loading-overlay ui-surface">
        <div
            v-if="loadErrorText"
            class="loading-card loading-card--error ui-surface"
            data-window-no-drag
            @mousedown.stop
            @touchstart.stop
            @click.stop
            @dblclick.stop
            @contextmenu.stop
            @keydown.stop
        >
            <div class="load-error-message" role="alert" aria-atomic="true">
                <div class="load-error-title">{{ loadErrorTitle }}</div>
                <p v-if="loadErrorDescription" class="load-error-description">
                    {{ loadErrorDescription }}
                </p>
            </div>
            <div class="load-error-actions">
                <button
                    v-if="!isInvalidAddress"
                    class="load-error-button load-error-button--primary"
                    type="button"
                    @click="emit('retry-load')"
                >
                    Retry
                </button>
                <button
                    class="load-error-button"
                    :class="{ 'load-error-button--primary': isInvalidAddress }"
                    type="button"
                    @click="emit('dismiss-load-error')"
                >
                    Close
                </button>
            </div>
        </div>
        <div v-else class="loading-card ui-surface">
            <div class="loading-spinner"></div>
            <div class="loading-text">Loading...</div>
            <div v-if="loadingSpeedText" class="loading-speed">
                {{ loadingSpeedText }}
            </div>
        </div>
    </div>

    <transition name="fade-in">
        <div v-if="showStatusOverlay" class="status-overlay">
            <div
                class="status-overlay__button"
                :title="statusOverlayMode === 'pause' ? 'Paused' : 'Playing'"
                :aria-label="
                    statusOverlayMode === 'pause' ? 'Paused' : 'Playing'
                "
                role="img"
            >
                <svg
                    v-if="statusOverlayMode === 'play'"
                    viewBox="0 0 24 24"
                    fill="currentColor"
                >
                    <path d="M8 5v14l11-7z" />
                </svg>
                <svg v-else viewBox="0 0 24 24" fill="currentColor">
                    <path d="M6 5h4v14H6V5zm8 0h4v14h-4V5z" />
                </svg>
            </div>
        </div>
    </transition>

    <div class="seek-overlay" aria-hidden="true">
        <transition name="fade-in">
            <div v-if="volumeOverlayText" class="volume-overlay__text">
                {{ volumeOverlayText }}
            </div>
        </transition>
        <transition name="fade-in">
            <div v-if="zoomOverlayText" class="zoom-overlay__text">
                {{ zoomOverlayText.label }} {{ zoomOverlayText.value }}
            </div>
        </transition>
        <transition name="fade-in">
            <div
                v-if="seekOverlayLeftDisplay"
                :key="`left-${seekOverlayLeftPulseToken ?? 0}`"
                class="seek-overlay__hint is-left"
            >
                <span
                    class="seek-overlay__sign"
                    :class="
                        seekOverlayLeftDisplay.sign === '+'
                            ? 'is-plus'
                            : 'is-minus'
                    "
                    aria-hidden="true"
                ></span>
                <span>{{ seekOverlayLeftDisplay.value }}</span>
            </div>
        </transition>
        <transition name="fade-in">
            <div
                v-if="seekOverlayRightDisplay"
                :key="`right-${seekOverlayRightPulseToken ?? 0}`"
                class="seek-overlay__hint is-right"
            >
                <span
                    class="seek-overlay__sign"
                    :class="
                        seekOverlayRightDisplay.sign === '+'
                            ? 'is-plus'
                            : 'is-minus'
                    "
                    aria-hidden="true"
                ></span>
                <span>{{ seekOverlayRightDisplay.value }}</span>
            </div>
        </transition>

        <transition name="fade-in">
            <div
                v-if="seekOverlayLeftTimelineText && !hideSeekTimeline"
                class="seek-overlay__timeline is-left"
            >
                {{ seekOverlayLeftTimelineText }}
            </div>
        </transition>
    </div>
</template>

<style scoped>
.loading-overlay {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 140;
    pointer-events: none;
    background: transparent;
    border-color: transparent;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
}

.status-overlay {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 130;
    pointer-events: none;
}

.status-overlay__button {
    width: 86px;
    height: 86px;
    border-radius: 20px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(14, 14, 18, 0.82);
    -webkit-backdrop-filter: blur(18px) saturate(1.2);
    backdrop-filter: blur(18px) saturate(1.2);
    color: #fafafa;
    display: flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 20px 44px rgba(0, 0, 0, 0.45);
    overflow: hidden;
    pointer-events: none;
    transition:
        transform var(--motion-base),
        background-color var(--motion-base),
        opacity var(--motion-base);
}

.status-overlay__button svg {
    width: 44px;
    height: 44px;
    display: block;
}

.seek-overlay {
    position: fixed;
    inset: 0;
    z-index: 132;
    pointer-events: none;
}

.seek-overlay__hint {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    min-width: 5.5ch;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.45ch;
    padding: 10px 14px;
    border-radius: 12px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(14, 14, 18, 0.84);
    -webkit-backdrop-filter: blur(18px) saturate(1.2);
    backdrop-filter: blur(18px) saturate(1.2);
    color: #fafafa;
    font-family: var(--font-display);
    font-size: 22px;
    font-weight: 600;
    line-height: 1;
    white-space: pre;
    font-variant-numeric: tabular-nums;
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.44);
}

.seek-overlay__sign {
    position: relative;
    width: 0.52em;
    height: 0.52em;
    flex: 0 0 auto;
    color: #fafafa;
}

.seek-overlay__sign::before,
.seek-overlay__sign::after {
    content: "";
    position: absolute;
    left: 50%;
    top: 50%;
    background: currentColor;
    transform: translate(-50%, -50%);
    border-radius: 2px;
}

.seek-overlay__sign::before {
    width: 100%;
    height: 0.11em;
}

.seek-overlay__sign.is-minus::before {
    width: 93%;
}

.seek-overlay__sign.is-plus::after {
    width: 0.11em;
    height: 100%;
}

.seek-overlay__sign.is-minus::after {
    display: none;
}

.seek-overlay__hint.is-left {
    left: clamp(20px, 8vw, 140px);
}

.seek-overlay__hint.is-right {
    right: clamp(20px, 8vw, 140px);
}

.seek-overlay__timeline {
    position: absolute;
    bottom: clamp(12px, 2.4vh, 26px);
    font-size: 13px;
    font-family: var(--font-mono);
    font-weight: 500;
    line-height: 1.1;
    letter-spacing: 0.01em;
    color: rgba(250, 250, 250, 0.92);
    font-variant-numeric: tabular-nums;
}

.seek-overlay__timeline.is-left {
    left: clamp(12px, 2vw, 24px);
}

.volume-overlay__text {
    position: absolute;
    top: clamp(46px, 6vh, 70px);
    left: clamp(16px, 2vw, 28px);
    padding: 6px 11px;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(14, 14, 18, 0.86);
    -webkit-backdrop-filter: blur(18px) saturate(1.2);
    backdrop-filter: blur(18px) saturate(1.2);
    color: #fafafa;
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
    font-feature-settings: "tnum";
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.4);
}

.zoom-overlay__text {
    position: absolute;
    top: clamp(46px, 6vh, 70px);
    left: 50%;
    transform: translateX(-50%);
    padding: 6px 11px;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(14, 14, 18, 0.86);
    -webkit-backdrop-filter: blur(18px) saturate(1.2);
    backdrop-filter: blur(18px) saturate(1.2);
    color: #fafafa;
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 500;
    line-height: 1.2;
    font-variant-numeric: tabular-nums;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.4);
}

.fade-in-enter-active,
.fade-in-leave-active {
    transition: opacity var(--motion-fast);
}

.fade-in-enter-from,
.fade-in-leave-to {
    opacity: 0;
}

.loading-card {
    width: 124px;
    height: 124px;
    padding: 0;
    border-radius: 14px;
    color: var(--text-color);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    border: 1px solid var(--glass-border);
}

.loading-spinner {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid rgba(255, 255, 255, 0.2);
    border-top-color: #fafafa;
    animation: loading-spin 0.85s linear infinite;
}

.loading-text {
    font-family: var(--font-display);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-color);
}

.loading-speed {
    font-family: var(--font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
}

.loading-card--error {
    box-sizing: border-box;
    width: min(380px, calc(100vw - 32px));
    height: auto;
    max-height: calc(100vh - 48px);
    overflow: auto;
    padding: 24px;
    gap: 20px;
    pointer-events: auto;
    text-align: center;
}

.load-error-message {
    width: 100%;
    min-width: 0;
    overflow-wrap: anywhere;
}

.load-error-title {
    font-family: var(--font-display);
    font-size: 16px;
    font-weight: 700;
    line-height: 1.35;
}

.load-error-description {
    margin: 10px 0 0;
    font-size: 12.5px;
    line-height: 1.6;
    color: var(--text-muted);
}

.load-error-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    width: 100%;
}

.load-error-button {
    flex: 1 1 96px;
    padding: 9px 14px;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: var(--surface-subtle);
    color: var(--text-color);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        opacity var(--motion-fast);
}

.load-error-button:only-child {
    box-sizing: border-box;
    flex: 0 1 120px;
    max-width: 100%;
}

.load-error-button:hover {
    background: var(--surface-interactive);
    border-color: var(--surface-border-strong);
}

.load-error-button--primary {
    border-color: transparent;
    background: var(--accent-primary);
    color: var(--accent-primary-ink);
}

.load-error-button--primary:hover {
    background: var(--accent-primary);
    border-color: transparent;
    opacity: 0.9;
}

.load-error-button:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

:root[data-theme="light"] .seek-overlay__hint {
    color: #111113;
    background: rgba(255, 255, 255, 0.88);
    border-color: rgba(17, 17, 19, 0.12);
    box-shadow: 0 14px 32px rgba(17, 17, 19, 0.12);
}

:root[data-theme="light"] .seek-overlay__sign {
    color: #111113;
}

:root[data-theme="light"] .seek-overlay__timeline {
    color: rgba(17, 17, 19, 0.86);
}

:root[data-theme="light"] .volume-overlay__text,
:root[data-theme="light"] .zoom-overlay__text {
    color: #111113;
    background: rgba(255, 255, 255, 0.9);
    border-color: rgba(17, 17, 19, 0.12);
    box-shadow: 0 10px 24px rgba(17, 17, 19, 0.1);
}

:root[data-theme="light"] .loading-spinner {
    border-color: rgba(17, 17, 19, 0.14);
    border-top-color: #111113;
}

:root[data-theme="graphite"] .loading-spinner {
    border-color: rgba(235, 240, 248, 0.2);
    border-top-color: #f4f5f7;
}

@keyframes loading-spin {
    to {
        transform: rotate(360deg);
    }
}

@media (prefers-reduced-motion: reduce) {
    .status-overlay__button,
    .fade-in-enter-active,
    .fade-in-leave-active,
    .load-error-button {
        transition: none;
    }

    .loading-spinner {
        animation: none;
    }
}
</style>
