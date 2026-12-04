<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import ConfirmDialog from "./ConfirmDialog.vue";

const props = defineProps<{
    open: boolean;
    message: string;
    nameDraft: string;
}>();

const emit = defineEmits<{
    (e: "update:nameDraft", value: string): void;
    (e: "cancel"): void;
    (e: "confirm"): void;
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const playlistName = computed({
    get: () => props.nameDraft,
    set: (value: string) => emit("update:nameDraft", value),
});

const focusNameInput = async () => {
    await nextTick();
    window.requestAnimationFrame(() => {
        inputRef.value?.focus();
        inputRef.value?.select();
    });
};

watch(
    () => props.open,
    (open) => {
        if (!open) return;
        void focusNameInput();
    },
);
</script>

<template>
    <ConfirmDialog
        :open="props.open"
        title="Create Playlist"
        :message="props.message"
        confirm-text="Create"
        cancel-text="Cancel"
        confirm-variant="primary"
        @cancel="emit('cancel')"
        @confirm="emit('confirm')"
    >
        <div class="playlist-create-prompt">
            <p class="playlist-create-prompt__message">
                {{ props.message }}
            </p>
            <label class="playlist-create-prompt__field">
                <span class="playlist-create-prompt__label">Playlist Name</span>
                <input
                    ref="inputRef"
                    v-model="playlistName"
                    class="playlist-create-prompt__input"
                    type="text"
                    autocomplete="off"
                    @keydown.enter.prevent="emit('confirm')"
                />
            </label>
        </div>
    </ConfirmDialog>
</template>

<style scoped>
.playlist-create-prompt {
    display: grid;
    gap: 14px;
}

.playlist-create-prompt__message {
    margin: 0;
    white-space: pre-line;
}

.playlist-create-prompt__field {
    display: grid;
    gap: 7px;
}

.playlist-create-prompt__label {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
}

.playlist-create-prompt__input {
    width: 100%;
    box-sizing: border-box;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    background: var(--surface-subtle);
    color: var(--text-color);
    font: inherit;
    outline: none;
    padding: 10px 12px;
    transition:
        border-color var(--motion-fast),
        box-shadow var(--motion-fast);
}

.playlist-create-prompt__input:focus {
    border-color: var(--focus-color);
    box-shadow: 0 0 0 2px var(--accent-soft);
}

@media (prefers-reduced-motion: reduce) {
    .playlist-create-prompt__input {
        transition: none;
    }
}

</style>
