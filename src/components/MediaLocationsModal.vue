<script setup lang="ts">
import { onBeforeUnmount, watch } from "vue";
import MediaLocationsManager from "./MediaLocationsManager.vue";
import { useMediaLibrary } from "../composables/useMediaLibrary";
import { settingsLocale, translateSettingsText } from "../i18n";

const props = defineProps<{
    open: boolean;
}>();

const emit = defineEmits<{
    (e: "close"): void;
}>();

const {
    isDraggingFoldersOverModal,
    setLocationModalDropActive,
    setModalFolderDragHover,
} = useMediaLibrary();

const tr = (text: string): string =>
    translateSettingsText(settingsLocale.value, text);

const onKeydown = (event: KeyboardEvent) => {
    if (event.key === "Escape" && props.open) {
        event.preventDefault();
        emit("close");
    }
};

watch(
    () => props.open,
    (isOpen) => {
        setLocationModalDropActive(isOpen);
        if (!isOpen) {
            setModalFolderDragHover(false);
        }
        if (typeof window === "undefined") return;
        if (isOpen) {
            window.addEventListener("keydown", onKeydown);
        } else {
            window.removeEventListener("keydown", onKeydown);
        }
    },
    { immediate: true },
);

onBeforeUnmount(() => {
    setLocationModalDropActive(false);
    setModalFolderDragHover(false);
    if (typeof window === "undefined") return;
    window.removeEventListener("keydown", onKeydown);
});
</script>

<template>
    <Teleport to="body">
        <div
            v-if="props.open"
            class="media-modal__backdrop"
            role="presentation"
            @click.self="emit('close')"
        >
            <div
                class="media-modal"
                :class="{ 'media-modal--drop-active': isDraggingFoldersOverModal }"
                role="dialog"
                aria-modal="true"
                :aria-label="tr('Manage Locations')"
            >
                <div class="media-modal__header">
                    <div class="media-modal__title-wrap">
                        <h2 class="media-modal__title">
                            {{ tr("Manage Locations") }}
                        </h2>
                        <p class="media-modal__subtitle">
                            {{
                                tr(
                                    "Add folders, network shares, or playlists and rescan whenever you want to update your library.",
                                )
                            }}
                        </p>
                    </div>
                    <button
                        class="media-modal__close"
                        type="button"
                        :aria-label="tr('Close')"
                        @click="emit('close')"
                    >
                        <svg viewBox="0 0 24 24" aria-hidden="true">
                            <path d="M6 6l12 12M18 6l-12 12" />
                        </svg>
                    </button>
                </div>

                <div class="media-modal__body">
                    <MediaLocationsManager />
                </div>
            </div>
        </div>
    </Teleport>
</template>

<style scoped>
.media-modal__backdrop {
    position: fixed;
    inset: 0;
    z-index: 950;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(6, 7, 10, 0.56);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
}

:global(:root[data-theme="light"]) .media-modal__backdrop {
    background: rgba(17, 17, 19, 0.28);
}

.media-modal {
    width: min(740px, 100%);
    max-height: min(86vh, 760px);
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    border: 1px solid var(--surface-border);
    background: var(--surface-elevated);
    color: var(--text-color);
    box-shadow: var(--glass-shadow);
    overflow: hidden;
    transition: border-color var(--motion-fast), box-shadow var(--motion-fast);
}

.media-modal--drop-active {
    border-color: var(--accent-primary);
    box-shadow:
        0 0 0 2px var(--accent-soft),
        var(--glass-shadow);
}

.media-modal__header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 18px 20px 14px;
    border-bottom: 1px solid var(--surface-border);
}

.media-modal__title-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
}

.media-modal__title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.02em;
}

.media-modal__subtitle {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-muted);
}

.media-modal__close {
    width: 30px;
    height: 30px;
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: transparent;
    color: var(--text-color);
    opacity: 0.76;
    cursor: pointer;
    transition: background-color var(--motion-fast), opacity var(--motion-fast);
}

.media-modal__close:hover {
    opacity: 1;
    background: var(--surface-interactive);
}

.media-modal__close:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.media-modal__close svg {
    width: 14px;
    height: 14px;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    fill: none;
}

.media-modal__body {
    padding: 16px 20px 20px;
    overflow-y: auto;
    min-height: 0;
}

@media (prefers-reduced-motion: reduce) {
    .media-modal,
    .media-modal__close {
        transition: none;
    }
}
</style>
