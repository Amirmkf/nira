import { computed, ref } from "vue";

export type PlaybackTourStepId =
  | "back-home"
  | "left-nav"
  | "right-playlist"
  | "controls";

export type PlaybackTourPlacement = "bottom" | "right" | "left" | "top";

export type PlaybackTourShortcut = {
  key: string;
  label: string;
};

export type PlaybackTourStep = {
  id: PlaybackTourStepId;
  targetSelector: string;
  title: string;
  body: string;
  placement: PlaybackTourPlacement;
  forceReveal?: "left-nav" | "right-playlist";
  shortcuts?: PlaybackTourShortcut[];
};

const STORAGE_KEY = "nira:playback-tour-v1";
const TOUR_VERSION = 1;
const AUTO_START_DELAY_MS = 600;

export const PLAYBACK_TOUR_STEPS: readonly PlaybackTourStep[] = [
  {
    id: "back-home",
    targetSelector: '[data-tour-target="back-home"]',
    title: "Return to Home",
    body: "Use this button anytime to go back to your library without closing Nira.",
    placement: "bottom",
  },
  {
    id: "left-nav",
    targetSelector: '[data-tour-target="left-nav"]',
    title: "Quick Navigation",
    body: "Shows softly while controls are active. Hover the left edge anytime for Home, History, Network, and Settings.",
    placement: "right",
    forceReveal: "left-nav",
  },
  {
    id: "right-playlist",
    targetSelector: '[data-tour-target="right-playlist"]',
    title: "Playlist & Queue",
    body: "Shows softly while controls are active. Hover the right edge anytime to open your queue, related videos, and favorites.",
    placement: "left",
    forceReveal: "right-playlist",
  },
  {
    id: "controls",
    targetSelector: '[data-tour-target="controls"]',
    title: "Controls & Shortcuts",
    body: "Bars fade out automatically when your mouse rests. Move the cursor anytime to bring them back.",
    placement: "top",
    shortcuts: [
      { key: "Space", label: "Play / Pause" },
      { key: "F", label: "Fullscreen" },
      { key: "I", label: "Info" },
    ],
  },
];

type StoredTourState = {
  version: number;
  completed: boolean;
};

const readStoredCompleted = (): boolean => {
  if (typeof window === "undefined") return false;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return false;
    const parsed = JSON.parse(raw) as Partial<StoredTourState>;
    return parsed.version === TOUR_VERSION && parsed.completed === true;
  } catch {
    return false;
  }
};

const writeStoredCompleted = (completed: boolean): void => {
  if (typeof window === "undefined") return;
  try {
    const payload: StoredTourState = {
      version: TOUR_VERSION,
      completed,
    };
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // Ignore storage errors in restricted environments.
  }
};

const activeStepIndex = ref<number | null>(null);
const isCompleted = ref<boolean>(readStoredCompleted());
const pendingReplay = ref<boolean>(false);
let autoStartTimer: ReturnType<typeof setTimeout> | null = null;

const clearAutoStartTimer = () => {
  if (autoStartTimer !== null) {
    clearTimeout(autoStartTimer);
    autoStartTimer = null;
  }
};

export const usePlaybackTour = () => {
  const isActive = computed(() => activeStepIndex.value !== null);
  const activeStep = computed<PlaybackTourStep | null>(() => {
    if (activeStepIndex.value === null) return null;
    return PLAYBACK_TOUR_STEPS[activeStepIndex.value] ?? null;
  });
  const totalSteps = PLAYBACK_TOUR_STEPS.length;
  const isFirstStep = computed(() => activeStepIndex.value === 0);
  const isLastStep = computed(
    () => activeStepIndex.value === totalSteps - 1,
  );

  const startTour = () => {
    clearAutoStartTimer();
    pendingReplay.value = false;
    activeStepIndex.value = 0;
  };

  const nextStep = () => {
    if (activeStepIndex.value === null) return;
    if (activeStepIndex.value >= totalSteps - 1) {
      dismissTour();
      return;
    }
    activeStepIndex.value += 1;
  };

  const prevStep = () => {
    if (activeStepIndex.value === null || activeStepIndex.value <= 0) return;
    activeStepIndex.value -= 1;
  };

  const dismissTour = (markCompleted = true) => {
    clearAutoStartTimer();
    activeStepIndex.value = null;
    if (markCompleted) {
      isCompleted.value = true;
      pendingReplay.value = false;
      writeStoredCompleted(true);
    }
  };

  const scheduleAutoStart = () => {
    clearAutoStartTimer();
    if (isActive.value) return;
    if (isCompleted.value && !pendingReplay.value) return;
    autoStartTimer = setTimeout(() => {
      autoStartTimer = null;
      if (!isActive.value && (!isCompleted.value || pendingReplay.value)) {
        startTour();
      }
    }, AUTO_START_DELAY_MS);
  };

  const cancelPendingAutoStart = () => {
    clearAutoStartTimer();
  };

  const requestReplay = () => {
    clearAutoStartTimer();
    pendingReplay.value = true;
    isCompleted.value = false;
    writeStoredCompleted(false);
  };

  const forceRevealTarget = computed(() => activeStep.value?.forceReveal ?? null);

  return {
    steps: PLAYBACK_TOUR_STEPS,
    totalSteps,
    activeStepIndex,
    activeStep,
    isActive,
    isFirstStep,
    isLastStep,
    isCompleted,
    pendingReplay,
    forceRevealTarget,
    startTour,
    nextStep,
    prevStep,
    dismissTour,
    scheduleAutoStart,
    cancelPendingAutoStart,
    requestReplay,
  };
};
