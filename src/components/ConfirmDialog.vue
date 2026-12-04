<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";

const props = withDefaults(
    defineProps<{
        open: boolean;
        title: string;
        message: string;
        confirmText?: string;
        cancelText?: string;
        confirmVariant?: "danger" | "primary";
        size?: "normal" | "wide";
        preserveMessageWhitespace?: boolean;
        confirmLoading?: boolean;
        errorMessage?: string;
    }>(),
    {
        confirmText: "Confirm",
        cancelText: "Cancel",
        confirmVariant: "danger",
        size: "normal",
        preserveMessageWhitespace: false,
        confirmLoading: false,
        errorMessage: "",
    },
);

const emit = defineEmits<{
    (e: "cancel"): void;
    (e: "confirm"): void;
}>();

const modalRef = ref<HTMLElement | null>(null);
const cancelBtnRef = ref<HTMLButtonElement | null>(null);
const confirmBtnRef = ref<HTMLButtonElement | null>(null);
const previousFocusedElement = ref<HTMLElement | null>(null);
const titleId = `confirm-dialog-title-${Math.random().toString(36).slice(2, 10)}`;
const hasError = computed(() => Boolean(props.errorMessage));
const confirmButtonClass = computed(() => ({
    "confirm-dialog__btn--danger": props.confirmVariant === "danger",
    "confirm-dialog__btn--primary": props.confirmVariant === "primary",
}));

const getFocusableElements = () => {
    const modal = modalRef.value;
    if (!modal) return [] as HTMLElement[];
    return Array.from(
        modal.querySelectorAll<HTMLElement>(
            'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
    );
};

const focusPrimaryButton = () => {
    (cancelBtnRef.value || confirmBtnRef.value)?.focus();
};

const onBackdropClick = () => {
    if (props.confirmLoading) return;
    emit("cancel");
};

const onCancelClick = () => {
    if (props.confirmLoading) return;
    emit("cancel");
};

const onKeydown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
        event.preventDefault();
        onCancelClick();
        return;
    }
    if (event.key !== "Tab") return;

    const focusable = getFocusableElements();
    if (!focusable.length) {
        event.preventDefault();
        return;
    }

    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    const active = document.activeElement as HTMLElement | null;
    const insideModal = !!(active && modalRef.value?.contains(active));

    if (event.shiftKey) {
        if (!insideModal || active === first) {
            event.preventDefault();
            last.focus();
        }
        return;
    }

    if (!insideModal || active === last) {
        event.preventDefault();
        first.focus();
    }
};

const onDocumentFocusIn = (event: FocusEvent) => {
    if (!props.open) return;
    const target = event.target as HTMLElement | null;
    if (!target) return;
    if (modalRef.value?.contains(target)) return;
    focusPrimaryButton();
};

watch(
    () => props.open,
    async (open) => {
        if (open) {
            previousFocusedElement.value =
                document.activeElement instanceof HTMLElement
                    ? document.activeElement
                    : null;
            document.addEventListener("focusin", onDocumentFocusIn);
            await nextTick();
            focusPrimaryButton();
            return;
        }

        document.removeEventListener("focusin", onDocumentFocusIn);
        const previous = previousFocusedElement.value;
        previousFocusedElement.value = null;
        if (previous) {
            await nextTick();
            previous.focus();
        }
    },
);

onBeforeUnmount(() => {
    document.removeEventListener("focusin", onDocumentFocusIn);
});
</script>

<template>
    <Teleport to="body">
        <div v-if="props.open" class="confirm-dialog" @keydown="onKeydown">
            <div class="confirm-dialog__backdrop" @click="onBackdropClick"></div>
            <div
                ref="modalRef"
                class="confirm-dialog__panel ui-surface"
                :class="{
                    'confirm-dialog__panel--wide': props.size === 'wide',
                }"
                role="dialog"
                aria-modal="true"
                :aria-labelledby="titleId"
                tabindex="-1"
            >
                <div :id="titleId" class="confirm-dialog__title">
                    {{ props.title }}
                </div>
                <div
                    class="confirm-dialog__body"
                    :class="{
                        'confirm-dialog__body--preserve-whitespace':
                            props.preserveMessageWhitespace,
                    }"
                >
                    <slot>
                        {{ props.message }}
                    </slot>
                </div>
                <div v-if="hasError" class="confirm-dialog__error">
                    {{ props.errorMessage }}
                </div>
                <div class="confirm-dialog__actions">
                    <button
                        ref="cancelBtnRef"
                        class="confirm-dialog__btn confirm-dialog__btn--ghost"
                        type="button"
                        :disabled="props.confirmLoading"
                        @click="onCancelClick"
                    >
                        {{ props.cancelText }}
                    </button>
                    <button
                        ref="confirmBtnRef"
                        class="confirm-dialog__btn"
                        :class="confirmButtonClass"
                        type="button"
                        :disabled="props.confirmLoading"
                        @click="emit('confirm')"
                    >
                        {{ props.confirmText }}
                    </button>
                </div>
            </div>
        </div>
    </Teleport>
</template>

<style scoped>
.confirm-dialog {
    position: fixed;
    inset: 0;
    z-index: 220;
}

.confirm-dialog__backdrop {
    position: absolute;
    inset: 0;
    background: rgba(6, 7, 10, 0.56);
    -webkit-backdrop-filter: blur(6px);
    backdrop-filter: blur(6px);
}

:global(:root[data-theme="light"]) .confirm-dialog__backdrop {
    background: rgba(17, 17, 19, 0.28);
}

.confirm-dialog__panel {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(440px, calc(100% - 40px));
    max-height: calc(100% - 40px);
    overflow: auto;
    border-radius: 14px;
    border: 1px solid var(--glass-border);
    background: var(--glass-bg-strong);
    color: var(--text-color);
    padding: 20px;
}

.confirm-dialog__panel--wide {
    width: min(560px, calc(100% - 40px));
}

.confirm-dialog__title {
    font-family: var(--font-display);
    font-size: 16px;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--text-color);
    margin-bottom: 12px;
}

.confirm-dialog__body {
    font-size: 13px;
    line-height: 1.55;
    color: var(--text-muted);
    text-align: left;
}

.confirm-dialog__body--preserve-whitespace {
    white-space: pre-wrap;
}

.confirm-dialog__error {
    margin-top: 12px;
    font-size: 12px;
    color: var(--danger-color);
}

.confirm-dialog__actions {
    margin-top: 18px;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 14px;
    border-top: 1px solid var(--surface-border);
}

.confirm-dialog__btn {
    min-width: 92px;
    min-height: 34px;
    border-radius: 8px;
    padding: 8px 14px;
    font-size: 12px;
    font-weight: 600;
    border: 1px solid var(--surface-border);
    background: var(--surface-subtle);
    color: var(--text-color);
    cursor: pointer;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        color var(--motion-fast),
        opacity var(--motion-fast);
}

.confirm-dialog__btn:hover:not(:disabled) {
    background: var(--surface-interactive);
    border-color: var(--surface-border-strong);
}

.confirm-dialog__btn:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.confirm-dialog__btn:disabled {
    opacity: 0.56;
    cursor: default;
}

.confirm-dialog__btn--ghost {
    background: transparent;
}

.confirm-dialog__btn--danger {
    border-color: var(--danger-border);
    background: var(--danger-soft);
    color: var(--danger-color);
}

.confirm-dialog__btn--danger:hover:not(:disabled) {
    border-color: var(--danger-color);
    background: var(--danger-color);
    color: #ffffff;
}

.confirm-dialog__btn--primary {
    border-color: transparent;
    background: var(--accent-primary);
    color: var(--accent-primary-ink);
}

.confirm-dialog__btn--primary:hover:not(:disabled) {
    background: var(--accent-primary);
    border-color: transparent;
    opacity: 0.9;
}

@media (prefers-reduced-motion: reduce) {
    .confirm-dialog__btn {
        transition: none;
    }
}
</style>
