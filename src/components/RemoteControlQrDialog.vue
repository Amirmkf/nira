<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import type { RemoteControlInfo } from "../composables/useRemoteControlQrDialog";
import { svgMarkupToDataUrl } from "../utils/qrSvgDataUrl";
import {
    DEFAULT_SETTINGS_LOCALE,
    translateSettingsText,
    type SettingsLocale,
} from "../i18n";

const props = defineProps<{
    open: boolean;
    info: RemoteControlInfo | null;
    secondsRemaining: number;
    locale?: SettingsLocale;
}>();

const tr = (text: string): string =>
    translateSettingsText(props.locale ?? DEFAULT_SETTINGS_LOCALE, text);

const emit = defineEmits<{
    (e: "close"): void;
}>();

const qrImageUrl = computed(() => svgMarkupToDataUrl(props.info?.qrSvg ?? ""));

const onKeydown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
        emit("close");
    }
};

onMounted(() => window.addEventListener("keydown", onKeydown));
onUnmounted(() => window.removeEventListener("keydown", onKeydown));
</script>

<template>
    <Teleport to="body">
        <Transition name="remote-control-qr-dialog">
            <div
                v-if="open && info"
                class="remote-control-qr-dialog__backdrop"
                @mousedown.self="emit('close')"
            >
                <section
                    class="remote-control-qr-dialog"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="remote-control-qr-dialog-title"
                >
                    <button
                        class="remote-control-qr-dialog__close"
                        type="button"
                        :aria-label="tr('Close QR code')"
                        @click="emit('close')"
                    >
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
                    </button>
                    <div class="remote-control-qr-dialog__heading">
                        <span class="remote-control-qr-dialog__eyebrow">{{ tr("Remote Controller") }}</span>
                        <h2 id="remote-control-qr-dialog-title">{{ tr("Scan to connect") }}</h2>
                        <p>{{ tr("Use a phone on the same local network.") }}</p>
                    </div>
                    <div class="remote-control-qr-dialog__code">
                        <img
                            v-if="qrImageUrl"
                            :src="qrImageUrl"
                            :alt="tr('Scan to connect')"
                        />
                    </div>
                    <div class="remote-control-qr-dialog__expiry">
                        <span class="remote-control-qr-dialog__timer">{{ secondsRemaining }}</span>
                        <span>{{ tr("seconds remaining") }}</span>
                    </div>
                </section>
            </div>
        </Transition>
    </Teleport>
</template>

<style scoped>
.remote-control-qr-dialog__backdrop {
    position: fixed;
    inset: 0;
    z-index: 240;
    display: grid;
    place-items: center;
    padding: 20px;
    background: rgba(6, 7, 10, 0.56);
    -webkit-backdrop-filter: blur(6px);
    backdrop-filter: blur(6px);
}

:global(:root[data-theme="light"]) .remote-control-qr-dialog__backdrop {
    background: rgba(17, 17, 19, 0.28);
}

.remote-control-qr-dialog {
    position: relative;
    width: min(340px, 100%);
    padding: 22px;
    border-radius: 14px;
    border: 1px solid var(--glass-border);
    background: var(--glass-bg-strong);
    color: var(--text-color);
    box-shadow: var(--glass-shadow);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    text-align: center;
}

.remote-control-qr-dialog__close {
    position: absolute;
    top: 12px;
    right: 12px;
    width: 30px;
    height: 30px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: var(--surface-subtle);
    color: var(--text-color);
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast);
}

.remote-control-qr-dialog__close:hover {
    background: var(--surface-interactive);
    border-color: var(--surface-border-strong);
}

.remote-control-qr-dialog__close:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.remote-control-qr-dialog__close svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
}

.remote-control-qr-dialog__heading {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 4px;
}

.remote-control-qr-dialog__eyebrow {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
}

.remote-control-qr-dialog__heading h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.015em;
}

.remote-control-qr-dialog__heading p {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
}

.remote-control-qr-dialog__code {
    width: 196px;
    height: 196px;
    padding: 12px;
    border-radius: 10px;
    border: 1px solid var(--surface-border);
    background: #ffffff;
    display: grid;
    place-items: center;
}

.remote-control-qr-dialog__code img {
    width: 100%;
    height: 100%;
    display: block;
}

.remote-control-qr-dialog__expiry {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    font-size: 12px;
    color: var(--text-muted);
}

.remote-control-qr-dialog__timer {
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--text-color);
}

.remote-control-qr-dialog-enter-active,
.remote-control-qr-dialog-leave-active {
    transition: opacity var(--motion-fast);
}

.remote-control-qr-dialog-enter-from,
.remote-control-qr-dialog-leave-to {
    opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
    .remote-control-qr-dialog__close,
    .remote-control-qr-dialog-enter-active,
    .remote-control-qr-dialog-leave-active {
        transition: none;
    }
}
</style>
