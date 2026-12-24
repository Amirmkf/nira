<script setup lang="ts">
const props = withDefaults(
    defineProps<{
        disabled: boolean;
        softVisible?: boolean;
        forceVisible?: boolean;
    }>(),
    {
        softVisible: false,
        forceVisible: false,
    },
);

const emit = defineEmits<{
    toggle: [];
}>();

const onToggle = () => {
    emit("toggle");
};
</script>

<template>
    <button
        class="playlist-peek-area"
        :class="{
            'playlist-peek-area--disabled': props.disabled,
            'playlist-peek-area--soft': props.softVisible && !props.forceVisible,
            'playlist-peek-area--full': props.forceVisible,
        }"
        type="button"
        title="Playlist"
        aria-label="Open playlist"
        @click="onToggle"
        >
        <span
            class="playlist-peek"
            data-tour-target="right-playlist"
            aria-hidden="true"
            >
            <svg
                xmlns="http://www.w3.org/2000/svg"
                viewBox="0 -960 960 960"
                fill="currentColor"
                >
                <path d="M560-280 360-480l200-200v400Z" />
            </svg>
        </span>
    </button>
</template>

<style scoped>
.playlist-peek-area {
    position: fixed;
    top: var(--top-bar-height);
    right: 0;
    bottom: var(--controls-bar-height);
    width: var(--playlist-peek-reveal-width);
    display: flex;
    align-items: center;
    justify-content: flex-end;
    z-index: 125;
    pointer-events: auto;
    border: none;
    padding: 0;
    background: transparent;
    cursor: pointer;
}

.playlist-peek-area--disabled {
    pointer-events: none;
}

.playlist-peek {
    margin-right: 12px;
    width: 34px;
    height: 56px;
    border-radius: 10px;
    border: 1px solid var(--glass-border);
    background: var(--glass-bg);
    color: var(--text-color);
    box-shadow:
        var(--glass-shadow),
        inset 0 1px 0 var(--glass-highlight);
    -webkit-backdrop-filter: blur(var(--glass-blur))
        saturate(var(--glass-saturate));
    backdrop-filter: blur(var(--glass-blur)) saturate(var(--glass-saturate));
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transform: translateX(12px) translateY(var(--playlist-peek-offset-y));
    transition:
        opacity var(--motion-fast),
        transform var(--motion-fast),
        border-color var(--motion-fast);
    pointer-events: auto;
}

.playlist-peek svg {
    width: 32px;
    height: 32px;
}

.playlist-peek-area--soft .playlist-peek {
    opacity: 0.44;
    transform: translateX(4px) translateY(var(--playlist-peek-offset-y));
}

.playlist-peek-area--full .playlist-peek,
.playlist-peek-area:hover .playlist-peek,
.playlist-peek-area:focus-visible .playlist-peek {
    opacity: 1;
    transform: translateX(0) translateY(var(--playlist-peek-offset-y));
}

.playlist-peek-area--full .playlist-peek,
.playlist-peek-area:hover .playlist-peek {
    border-color: var(--surface-border-strong);
}

.playlist-peek-area:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

@media (prefers-reduced-motion: reduce) {
    .playlist-peek {
        transition: none;
    }
}
</style>
