<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useCasting } from "../composables/useCasting";
import { tauriCastingClient } from "../core-client/tauriCastingClient";
import type { CastDeviceDto } from "../core-client/generated/CastDeviceDto";

const props = defineProps<{
    isFileLoaded: boolean;
}>();
const emit = defineEmits<{
    (e: "update:open", value: boolean): void;
}>();

const isOpen = ref(false);
const casting = useCasting(tauriCastingClient);
const hasError = computed(() => Boolean(casting.error.value || casting.snapshot.value.lastError));
const errorMessage = computed(
    () => casting.error.value || casting.snapshot.value.lastError?.message || "",
);
const activeCapabilityHint = computed(() => {
    const capabilities = casting.snapshot.value.device?.capabilities;
    if (!capabilities) return "";
    const unavailable: string[] = [];
    if (!capabilities.play || !capabilities.pause) unavailable.push("play/pause");
    if (!capabilities.seek) unavailable.push("seeking");
    if (!capabilities.volume) unavailable.push("volume");
    const receiverControls = unavailable.length
        ? `Unavailable on this receiver: ${unavailable.join(", ")}.`
        : "";
    return `${receiverControls}${receiverControls ? " " : ""}Speed, track selection, video effects and PiP are unavailable while casting.`;
});
const phaseLabel = computed(() => {
    const labels: Record<string, string> = {
        connecting: "Connecting",
        loading: "Loading media",
        playing: "Casting",
        paused: "Paused",
        buffering: "Buffering",
        stopped: "Stopped",
        disconnected: "Disconnected",
        error: "Needs attention",
    };
    return labels[casting.snapshot.value.phase] ?? "";
});

const openAndDiscover = () => {
    isOpen.value = !isOpen.value;
    emit("update:open", isOpen.value);
    if (isOpen.value) {
        void casting.discover(false);
    }
};

const deviceCapabilityHint = (device: CastDeviceDto) => {
    const unavailable: string[] = [];
    if (!device.capabilities.play || !device.capabilities.pause) unavailable.push("playback");
    if (!device.capabilities.seek) unavailable.push("seek");
    if (!device.capabilities.volume) unavailable.push("volume");
    return unavailable.length ? `No ${unavailable.join(" or ")}` : "Playback controls ready";
};
const isCurrentDevice = (device: CastDeviceDto) => {
    const active = casting.snapshot.value.device;
    return Boolean(
        casting.isActive.value &&
        active &&
        active.id === device.id &&
        active.protocol === device.protocol,
    );
};

const closeOnOutsidePointer = (event: PointerEvent) => {
    const target = event.target as Node | null;
    if (!target || (target as Element).closest?.(".cast-popover")) return;
    if (!isOpen.value) return;
    isOpen.value = false;
    emit("update:open", false);
};

onMounted(() => {
    window.addEventListener("pointerdown", closeOnOutsidePointer);
});

onUnmounted(() => {
    window.removeEventListener("pointerdown", closeOnOutsidePointer);
});
</script>

<template>
    <div class="cast-popover" data-window-no-drag>
        <button
            class="icon-button top-bar__action cast-popover__trigger"
            :class="{ 'cast-popover__trigger--active': casting.isActive.value }"
            type="button"
            title="Cast"
            aria-label="Cast"
            :aria-expanded="isOpen"
            @click.stop="openAndDiscover"
        >
            <svg viewBox="0 -960 960 960" aria-hidden="true">
                <path v-if="!casting.isActive.value" d="M480-480Zm320 320H600q0-20-1.5-40t-4.5-40h206v-480H160v46q-20-3-40-4.5T80-680v-40q0-33 23.5-56.5T160-800h640q33 0 56.5 23.5T880-720v480q0 33-23.5 56.5T800-160Zm-720 0v-120q50 0 85 35t35 85H80Zm200 0q0-83-58.5-141.5T80-360v-80q117 0 198.5 81.5T360-160h-80Zm160 0q0-75-28.5-140.5t-77-114q-48.5-48.5-114-77T80-520v-80q91 0 171 34.5T391-471q60 60 94.5 140T520-160h-80Z" />
                <path v-else d="M720-320H575q-7-21-15.5-41.5T542-400h98v-160H413q-29-25-62.5-45T281-640h439v320ZM480-480ZM80-160v-120q50 0 85 35t35 85H80Zm200 0q0-83-58.5-141.5T80-360v-80q117 0 198.5 81.5T360-160h-80Zm160 0q0-75-28.5-140.5t-77-114q-48.5-48.5-114-77T80-520v-80q91 0 171 34.5T391-471q60 60 94.5 140T520-160h-80Zm360 0H600q0-20-1.5-40t-4.5-40h206v-480H160v46q-20-3-40-4.5T80-680v-40q0-33 23.5-56.5T160-800h640q33 0 56.5 23.5T880-720v480q0 33-23.5 56.5T800-160Z" />
            </svg>
        </button>

        <transition name="fade-up">
            <section
                v-if="isOpen"
                class="cast-popover__panel"
                role="dialog"
                aria-label="Cast devices"
                @pointerdown.stop
                @mousedown.stop
                @click.stop
            >
            <header class="cast-popover__header">
                <div>
                    <strong>Cast</strong>
                    <p v-if="casting.isActive.value" class="cast-popover__status">
                        <span class="cast-popover__status-dot" aria-hidden="true"></span>
                        {{ casting.activeDeviceName.value }} · {{ phaseLabel }}
                    </p>
                    <p v-else>Choose a receiver on your network</p>
                </div>
                <button
                    class="cast-popover__scan"
                    type="button"
                    :disabled="casting.isDiscovering.value"
                    @click="casting.discover"
                >
                    {{ casting.isDiscovering.value ? "Scanning…" : "Scan" }}
                </button>
            </header>

            <div v-if="hasError" class="cast-popover__error">
                {{ errorMessage }}
                <button type="button" @click="casting.discover">Retry</button>
            </div>

            <div v-if="casting.isActive.value" class="cast-popover__active">
                <div class="cast-popover__active-header">
                    <div class="cast-popover__active-copy">
                        <span class="cast-popover__eyebrow">Now casting</span>
                        <strong>{{ casting.snapshot.value.mediaTitle || "Current media" }}</strong>
                    </div>
                    <button type="button" @click="casting.disconnect">Stop Casting</button>
                </div>
                <span v-if="activeCapabilityHint" class="cast-popover__capability-hint">
                    {{ activeCapabilityHint }}
                </span>
            </div>

            <div v-if="casting.isDiscovering.value && !casting.devices.value.length" class="cast-popover__empty">
                Looking for receivers…
            </div>
            <div v-else-if="!casting.devices.value.length" class="cast-popover__empty">
                No receivers found. Check that the device is awake and on the same network.
            </div>
            <template v-else>
                <div class="cast-popover__section-label">Available receivers</div>
                <ul class="cast-popover__devices">
                <li v-for="device in casting.devices.value" :key="`${device.protocol}:${device.id}`">
                    <button
                        type="button"
                        :disabled="!props.isFileLoaded || casting.isConnecting.value"
                        @click="casting.connect(device.id)"
                    >
                        <span class="cast-popover__device-icon" :class="{ 'cast-popover__device-icon--active': isCurrentDevice(device) }" aria-hidden="true">
                            <svg v-if="!isCurrentDevice(device)" viewBox="0 -960 960 960"><path d="M320-120v-80H160q-33 0-56.5-23.5T80-280v-480q0-33 23.5-56.5T160-840h640q33 0 56.5 23.5T880-760v480q0 33-23.5 56.5T800-200H640v80H320ZM160-280h640v-480H160v480Zm0 0v-480 480Z" /></svg>
                            <svg v-else viewBox="0 -960 960 960"><path d="M200-320h80q0-33-23.5-56.5T200-400v80Zm142 0h58q0-83-58.5-141.5T200-520v58q59 0 100.5 41.5T342-320Zm120 0h58q0-66-25-124.5t-68.5-102Q383-590 324.5-615T200-640v58q109 0 185.5 76.5T462-320ZM320-120v-80H160q-33 0-56.5-23.5T80-280v-480q0-33 23.5-56.5T160-840h640q33 0 56.5 23.5T880-760v480q0 33-23.5 56.5T800-200H640v80H320ZM160-280h640v-480H160v480Zm0 0v-480 480Z" /></svg>
                        </span>
                        <span class="cast-popover__device-copy">
                            <span class="cast-popover__device-name">{{ device.name }}</span>
                            <span class="cast-popover__device-capabilities">{{ deviceCapabilityHint(device) }}</span>
                        </span>
                        <span class="cast-popover__device-meta">
                            <span class="cast-popover__device-protocol">{{ device.protocol === "dlna" ? "DLNA" : "Chromecast" }}</span>
                        </span>
                    </button>
                </li>
                </ul>
            </template>
            <p v-if="!props.isFileLoaded" class="cast-popover__hint">Open media before connecting.</p>
            </section>
        </transition>
    </div>
</template>

<style scoped>
.cast-popover {
    position: relative;
    z-index: 120;
    flex: none;
}

.cast-popover__trigger {
    display: grid;
    width: var(--top-bar-action-size, 30px);
    height: var(--top-bar-action-size, 30px);
    place-items: center;
    border-radius: 8px;
    padding: var(--top-bar-action-padding, 4px);
    margin-top: var(--top-bar-action-margin-top, 0px);
    color: inherit;
    position: relative;
    transition:
        opacity var(--motion-fast),
        transform var(--motion-fast),
        color var(--motion-fast);
}

.cast-popover__trigger:hover {
    opacity: 0.78;
    transform: scale(1.06);
}

.cast-popover__trigger:active {
    transform: scale(0.95);
}

.cast-popover__trigger--active {
    color: var(--success-color);
}

.cast-popover__trigger svg {
    width: 100%;
    height: 100%;
    fill: currentColor;
}

.cast-popover__panel {
    position: absolute;
    top: calc(var(--top-bar-action-size, 30px) + 6px);
    right: 0;
    width: min(380px, calc(100vw - 24px));
    max-height: min(430px, calc(100vh - 90px));
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--glass-border);
    border-radius: 12px;
    color: var(--text-color);
    background: var(--glass-bg-strong);
    box-shadow: var(--glass-shadow);
    -webkit-backdrop-filter: blur(22px) saturate(1.15);
    backdrop-filter: blur(22px) saturate(1.15);
    transform-origin: top right;
}

.cast-popover__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--surface-border);
    background: transparent;
}

.cast-popover__header strong {
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
}

.cast-popover__header p,
.cast-popover__hint {
    margin: 3px 0 0;
    color: var(--text-muted);
    font-size: 11px;
}

.cast-popover__status {
    display: flex;
    align-items: center;
    gap: 5px;
}

.cast-popover__status-dot {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 50%;
    background: var(--success-color);
    box-shadow: 0 0 0 3px var(--success-soft);
}

.cast-popover__scan,
.cast-popover__active button,
.cast-popover__error button {
    border: 1px solid var(--surface-border);
    border-radius: 7px;
    padding: 5px 10px;
    color: var(--text-color);
    background: var(--surface-subtle);
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast);
}

.cast-popover__active button {
    flex: none;
    white-space: nowrap;
}

.cast-popover__scan:hover:not(:disabled),
.cast-popover__active button:hover,
.cast-popover__error button:hover {
    background: var(--surface-interactive);
    border-color: var(--surface-border-strong);
}

.cast-popover__scan:focus-visible,
.cast-popover__active button:focus-visible,
.cast-popover__error button:focus-visible,
.cast-popover__devices button:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.cast-popover__scan:disabled {
    cursor: wait;
    opacity: 0.55;
}

.cast-popover__section-label {
    padding: 11px 14px 5px;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
}

.cast-popover__devices {
    max-height: 280px;
    margin: 0;
    padding: 2px 6px 8px;
    overflow: auto;
    list-style: none;
}

.cast-popover__devices button {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 10px;
    border: 0;
    border-radius: 8px;
    padding: 9px 10px;
    color: inherit;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--motion-fast);
}

.cast-popover__devices button:hover:not(:disabled) {
    background: var(--surface-subtle);
}

.cast-popover__devices button:disabled {
    cursor: not-allowed;
    opacity: 0.45;
}

.cast-popover__device-icon {
    display: grid;
    width: 32px;
    height: 32px;
    flex: none;
    place-items: center;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: var(--surface-subtle);
    color: var(--text-muted);
}

.cast-popover__device-icon--active {
    border-color: var(--accent-primary);
    background: var(--accent-primary);
    color: var(--accent-primary-ink);
}

.cast-popover__device-icon svg {
    width: 18px;
    height: 18px;
    fill: currentColor;
}

.cast-popover__device-copy {
    min-width: 0;
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
}

.cast-popover__device-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    font-weight: 600;
}

.cast-popover__device-meta {
    display: inline-flex;
    flex: none;
    align-items: center;
}

.cast-popover__device-protocol {
    border: 1px solid var(--surface-border);
    border-radius: 5px;
    padding: 2px 6px;
    background: var(--surface-subtle);
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 10px;
    line-height: 1.15;
}

.cast-popover__device-capabilities {
    color: var(--text-muted);
    font-size: 10.5px;
}

.cast-popover__empty {
    padding: 28px 20px;
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.45;
    text-align: center;
}

.cast-popover__active,
.cast-popover__error {
    padding: 10px 14px;
    border-bottom: 1px solid var(--surface-border);
    font-size: 12px;
}

.cast-popover__active-header {
    display: flex;
    min-width: 0;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
}

.cast-popover__error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    color: var(--danger-color);
    background: var(--danger-soft);
}

.cast-popover__active-copy {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
}

.cast-popover__eyebrow {
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
}

.cast-popover__active strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    font-weight: 600;
}

.cast-popover__error button {
    color: inherit;
    border-color: var(--danger-border);
}

.cast-popover__hint {
    padding: 0 14px 11px;
}

.cast-popover__capability-hint {
    display: block;
    margin-top: 6px;
    color: var(--nira-gold);
    font-size: 10.5px;
    line-height: 1.4;
}

@media (prefers-reduced-motion: reduce) {
    .cast-popover__trigger,
    .cast-popover__scan,
    .cast-popover__active button,
    .cast-popover__error button,
    .cast-popover__devices button {
        transition: none;
    }
}
</style>
