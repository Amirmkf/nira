<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import type {
  PlaybackTourPlacement,
  PlaybackTourShortcut,
} from "../composables/usePlaybackTour";

type SpotlightTourStep = {
  id: string;
  targetSelector: string;
  title: string;
  body: string;
  placement: PlaybackTourPlacement;
  forceReveal?: "left-nav" | "right-playlist";
  shortcuts?: PlaybackTourShortcut[];
};

const props = defineProps<{
  open: boolean;
  step: SpotlightTourStep | null;
  stepIndex: number;
  totalSteps: number;
  isFirstStep: boolean;
  isLastStep: boolean;
}>();

const emit = defineEmits<{
  next: [];
  prev: [];
  dismiss: [];
}>();

type RectBox = {
  top: number;
  left: number;
  width: number;
  height: number;
};

const CARD_WIDTH = 312;
const ESTIMATED_CARD_HEIGHT = 176;
const VIEWPORT_MARGIN = 16;
const TARGET_GAP = 14;
const SPOTLIGHT_PADDING = 6;

const cardRef = ref<HTMLElement | null>(null);
const targetRect = ref<RectBox | null>(null);
const cardSize = ref({ width: CARD_WIDTH, height: ESTIMATED_CARD_HEIGHT });
const viewport = ref({
  width: typeof window !== "undefined" ? window.innerWidth : 1280,
  height: typeof window !== "undefined" ? window.innerHeight : 720,
});

let rafId = 0;
let settleTimer: ReturnType<typeof setTimeout> | null = null;

const clearPendingMeasure = () => {
  if (rafId) {
    cancelAnimationFrame(rafId);
    rafId = 0;
  }
  if (settleTimer !== null) {
    clearTimeout(settleTimer);
    settleTimer = null;
  }
};

const updateViewport = () => {
  viewport.value = {
    width: window.innerWidth,
    height: window.innerHeight,
  };
};

const measureTarget = () => {
  if (!props.open || !props.step) {
    targetRect.value = null;
    return;
  }
  const el = document.querySelector(props.step.targetSelector);
  if (!(el instanceof HTMLElement)) {
    targetRect.value = null;
    return;
  }
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) {
    targetRect.value = null;
    return;
  }
  targetRect.value = {
    top: rect.top,
    left: rect.left,
    width: rect.width,
    height: rect.height,
  };
};

const measureCard = () => {
  const el = cardRef.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (rect.width > 0 && rect.height > 0) {
    cardSize.value = { width: rect.width, height: rect.height };
  }
};

const scheduleMeasure = () => {
  clearPendingMeasure();
  updateViewport();
  void nextTick(() => {
    rafId = requestAnimationFrame(() => {
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        measureTarget();
        void nextTick(() => {
          measureCard();
        });
      });
    });
  });
  if (props.step?.forceReveal) {
    settleTimer = setTimeout(() => {
      settleTimer = null;
      measureTarget();
      void nextTick(() => {
        measureCard();
      });
    }, 220);
  }
};

const spotlightStyle = computed(() => {
  const rect = targetRect.value;
  if (!rect) return null;
  const top = Math.max(4, rect.top - SPOTLIGHT_PADDING);
  const left = Math.max(4, rect.left - SPOTLIGHT_PADDING);
  const right = Math.min(
    viewport.value.width - 4,
    rect.left + rect.width + SPOTLIGHT_PADDING,
  );
  const bottom = Math.min(
    viewport.value.height - 4,
    rect.top + rect.height + SPOTLIGHT_PADDING,
  );
  return {
    top: `${top}px`,
    left: `${left}px`,
    width: `${Math.max(0, right - left)}px`,
    height: `${Math.max(0, bottom - top)}px`,
  };
});

const clamp = (value: number, min: number, max: number) =>
  Math.min(Math.max(min, value), Math.max(min, max));

const cardStyle = computed(() => {
  const vw = viewport.value.width;
  const vh = viewport.value.height;
  const cw = Math.min(cardSize.value.width || CARD_WIDTH, vw - VIEWPORT_MARGIN * 2);
  const ch = cardSize.value.height || ESTIMATED_CARD_HEIGHT;
  const rect = targetRect.value;

  if (!rect || !props.step) {
    return {
      top: `${clamp((vh - ch) / 2, VIEWPORT_MARGIN, vh - ch - VIEWPORT_MARGIN)}px`,
      left: `${clamp((vw - cw) / 2, VIEWPORT_MARGIN, vw - cw - VIEWPORT_MARGIN)}px`,
      width: `${cw}px`,
    };
  }

  let top = VIEWPORT_MARGIN;
  let left = VIEWPORT_MARGIN;
  const placement = props.step.placement;

  if (placement === "bottom") {
    top = rect.top + rect.height + SPOTLIGHT_PADDING + TARGET_GAP;
    left = rect.left;
  } else if (placement === "top") {
    top = rect.top - SPOTLIGHT_PADDING - TARGET_GAP - ch;
    left = rect.left + (rect.width - cw) / 2;
  } else if (placement === "right") {
    top = rect.top + (rect.height - ch) / 2;
    left = rect.left + rect.width + SPOTLIGHT_PADDING + TARGET_GAP;
  } else if (placement === "left") {
    top = rect.top + (rect.height - ch) / 2;
    left = rect.left - SPOTLIGHT_PADDING - TARGET_GAP - cw;
  }

  return {
    top: `${clamp(top, VIEWPORT_MARGIN, vh - ch - VIEWPORT_MARGIN)}px`,
    left: `${clamp(left, VIEWPORT_MARGIN, vw - cw - VIEWPORT_MARGIN)}px`,
    width: `${cw}px`,
  };
});

const stepCounterText = computed(
  () => `${props.stepIndex + 1} / ${props.totalSteps}`,
);

const onKeydown = (event: KeyboardEvent) => {
  if (!props.open) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    emit("dismiss");
    return;
  }
  if (event.key === "ArrowRight") {
    event.preventDefault();
    event.stopPropagation();
    emit("next");
    return;
  }
  if (event.key === "ArrowLeft") {
    event.preventDefault();
    event.stopPropagation();
    emit("prev");
  }
};

watch(
  () => [props.open, props.step?.id] as const,
  ([isOpen]) => {
    if (isOpen) {
      scheduleMeasure();
    } else {
      targetRect.value = null;
    }
  },
  { immediate: true },
);

onMounted(() => {
  window.addEventListener("resize", scheduleMeasure);
  window.addEventListener("keydown", onKeydown, true);
});

onBeforeUnmount(() => {
  clearPendingMeasure();
  window.removeEventListener("resize", scheduleMeasure);
  window.removeEventListener("keydown", onKeydown, true);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="props.open && props.step"
      class="tour-overlay"
      role="dialog"
      aria-modal="true"
      :aria-label="props.step.title"
      >
      <div
        class="tour-backdrop"
        :class="{ 'tour-backdrop--dim': !spotlightStyle }"
        @click="emit('dismiss')"
        ></div>

      <div
        v-if="spotlightStyle"
        class="tour-spotlight"
        :style="spotlightStyle"
        aria-hidden="true"
        ></div>

      <div
        ref="cardRef"
        class="tour-card"
        :style="cardStyle"
        @click.stop
        >
        <div class="tour-card__header">
          <h3 class="tour-card__title">{{ props.step.title }}</h3>
          <span class="tour-card__counter">{{ stepCounterText }}</span>
        </div>

        <p class="tour-card__body">{{ props.step.body }}</p>

        <div
          v-if="props.step.shortcuts?.length"
          class="tour-card__shortcuts"
          >
          <div
            v-for="shortcut in props.step.shortcuts"
            :key="shortcut.key"
            class="tour-shortcut"
            >
            <kbd class="tour-shortcut__key">{{ shortcut.key }}</kbd>
            <span class="tour-shortcut__label">{{ shortcut.label }}</span>
          </div>
        </div>

        <div class="tour-card__footer">
          <button
            class="tour-btn tour-btn--skip"
            type="button"
            @click="emit('dismiss')"
            >
            Skip
          </button>

          <div class="tour-card__nav">
            <button
              v-if="!props.isFirstStep"
              class="tour-btn tour-btn--secondary"
              type="button"
              @click="emit('prev')"
              >
              Back
            </button>
            <button
              class="tour-btn tour-btn--primary"
              type="button"
              @click="emit('next')"
              >
              {{ props.isLastStep ? "Done" : "Next" }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.tour-overlay {
  position: fixed;
  inset: 0;
  z-index: 900;
  pointer-events: auto;
}

.tour-backdrop {
  position: fixed;
  inset: 0;
  background: transparent;
}

.tour-backdrop--dim {
  background: rgba(0, 0, 0, 0.52);
}

.tour-spotlight {
  position: fixed;
  border-radius: 12px;
  border: 1.5px solid rgba(255, 255, 255, 0.55);
  box-shadow:
    0 0 0 9999px rgba(0, 0, 0, 0.52),
    0 8px 28px rgba(0, 0, 0, 0.36);
  pointer-events: none;
  transition:
    transform var(--motion-base),
    opacity var(--motion-base);
}

.tour-card {
  position: fixed;
  box-sizing: border-box;
  padding: 16px 18px 14px;
  border-radius: 12px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  background: rgba(18, 19, 24, 0.94);
  color: #fafafa;
  box-shadow:
    0 24px 48px rgba(0, 0, 0, 0.54),
    inset 0 1px 0 rgba(255, 255, 255, 0.08);
  -webkit-backdrop-filter: blur(22px) saturate(1.2);
  backdrop-filter: blur(22px) saturate(1.2);
  display: flex;
  flex-direction: column;
  gap: 10px;
  transition: opacity var(--motion-base);
}

.tour-card__header {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.tour-card__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: 15px;
  font-weight: 600;
  line-height: 1.25;
  letter-spacing: -0.01em;
  color: #fafafa;
}

.tour-card__counter {
  flex: 0 0 auto;
  font-family: var(--font-mono);
  font-size: 11px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  color: rgba(250, 250, 250, 0.58);
}

.tour-card__body {
  margin: 0;
  font-family: var(--font-sans);
  font-size: 13px;
  line-height: 1.5;
  color: rgba(250, 250, 250, 0.8);
}

.tour-card__shortcuts {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 12px;
  padding-top: 2px;
}

.tour-shortcut {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.tour-shortcut__key {
  padding: 2px 6px;
  border-radius: 5px;
  border: 1px solid rgba(255, 255, 255, 0.22);
  background: rgba(255, 255, 255, 0.08);
  color: #fafafa;
  font-family: var(--font-mono);
  font-size: 10.5px;
  font-weight: 500;
  line-height: 1.2;
}

.tour-shortcut__label {
  font-family: var(--font-sans);
  font-size: 11.5px;
  color: rgba(250, 250, 250, 0.7);
}

.tour-card__footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 4px;
  padding-top: 10px;
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}

.tour-card__nav {
  display: flex;
  align-items: center;
  gap: 8px;
}

.tour-btn {
  height: 30px;
  border-radius: 7px;
  font-family: var(--font-sans);
  font-size: 12.5px;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background-color var(--motion-fast),
    border-color var(--motion-fast),
    color var(--motion-fast);
}

.tour-btn:focus-visible {
  outline: 2px solid rgba(255, 255, 255, 0.75);
  outline-offset: 2px;
}

.tour-btn--skip {
  border: none;
  background: transparent;
  padding: 0 4px;
  color: rgba(250, 250, 250, 0.62);
}

.tour-btn--skip:hover {
  color: #fafafa;
}

.tour-btn--secondary {
  border: 1px solid rgba(255, 255, 255, 0.18);
  background: transparent;
  padding: 0 12px;
  color: rgba(250, 250, 250, 0.88);
}

.tour-btn--secondary:hover {
  background: rgba(255, 255, 255, 0.1);
  border-color: rgba(255, 255, 255, 0.28);
}

.tour-btn--primary {
  border: 1px solid #fafafa;
  background: #fafafa;
  padding: 0 14px;
  color: #09090b;
  font-weight: 600;
}

.tour-btn--primary:hover {
  background: #e4e4e7;
  border-color: #e4e4e7;
}

@media (prefers-reduced-motion: reduce) {
  .tour-spotlight,
  .tour-card,
  .tour-btn {
    transition: none;
  }
}
</style>
