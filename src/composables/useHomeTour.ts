import { computed, ref } from "vue";
import type {
  PlaybackTourPlacement,
  PlaybackTourShortcut,
} from "./usePlaybackTour";

export type HomeTourStepId =
  | "home-sidebar"
  | "home-locations"
  | "home-open-files"
  | "home-library"
  | "home-queue";

export type HomeTourStep = {
  id: HomeTourStepId;
  targetSelector: string;
  title: string;
  body: string;
  placement: PlaybackTourPlacement;
  forceReveal?: "left-nav" | "right-playlist";
  shortcuts?: PlaybackTourShortcut[];
};

const STORAGE_KEY = "nira:home-tour-v1";
const TOUR_VERSION = 1;
const AUTO_START_DELAY_MS = 650;

const buildHomeTourSteps = (hasLocations: boolean): HomeTourStep[] => [
  {
    id: "home-sidebar",
    targetSelector: '[data-tour-target="left-nav"]',
    title: "Navigate Nira",
    body: "Switch between Home, watch History, Network shares (SMB, WebDAV, DLNA), and Settings anytime from the sidebar.",
    placement: "right",
  },
  {
    id: "home-locations",
    targetSelector: '[data-tour-target="home-manage-locations"]',
    title: "Build Your Library",
    body: "Add local folders, saved network shares, or playlists here. Use Rescan anytime to index new files without slowing Nira down.",
    placement: "bottom",
  },
  {
    id: "home-open-files",
    targetSelector: '[data-tour-target="home-choose-files"]',
    title: "Open or Drop Videos",
    body: "Pick media files to play right away, or drag and drop videos anywhere onto the window.",
    placement: "bottom",
  },
  hasLocations
  ? {
    id: "home-library",
    targetSelector: '[data-tour-target="home-library-tabs"]',
    title: "Browse & Resume Exactly",
    body: "Switch between Recently Added and Folders, or filter by source. When you back out of a video, Nira returns to your exact folder and scroll position.",
    placement: "bottom",
  }
  : {
    id: "home-library",
    targetSelector: '[data-tour-target="home-onboarding"]',
    title: "Get Started Fast",
    body: "Add a media folder to browse your collection here, or pick a file directly to start watching.",
    placement: "top",
  },
  {
    id: "home-queue",
    targetSelector: '[data-tour-target="home-queue"]',
    title: "Queue & Favorites",
    body: "Open the side drawer anytime to manage your playback queue, related episodes, saved playlists, and favorites.",
    placement: "right",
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
const activeHasLocations = ref<boolean>(false);
let autoStartTimer: ReturnType<typeof setTimeout> | null = null;

const clearAutoStartTimer = () => {
  if (autoStartTimer !== null) {
    clearTimeout(autoStartTimer);
    autoStartTimer = null;
  }
};

export const useHomeTour = () => {
  const steps = computed(() => buildHomeTourSteps(activeHasLocations.value));
  const isActive = computed(() => activeStepIndex.value !== null);
  const activeStep = computed<HomeTourStep | null>(() => {
    if (activeStepIndex.value === null) return null;
    return steps.value[activeStepIndex.value] ?? null;
  });
  const totalSteps = computed(() => steps.value.length);
  const isFirstStep = computed(() => activeStepIndex.value === 0);
  const isLastStep = computed(
    () => activeStepIndex.value === steps.value.length - 1,
  );

  const startTour = (hasLocations = false) => {
    clearAutoStartTimer();
    activeHasLocations.value = hasLocations;
    pendingReplay.value = false;
    activeStepIndex.value = 0;
  };

  const nextStep = () => {
    if (activeStepIndex.value === null) return;
    if (activeStepIndex.value >= steps.value.length - 1) {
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

  const scheduleAutoStart = (
    getHasLocations: () => boolean,
    canStart: () => boolean,
  ) => {
    clearAutoStartTimer();
    if (isActive.value) return;
    if (isCompleted.value && !pendingReplay.value) return;
    autoStartTimer = setTimeout(() => {
      autoStartTimer = null;
      if (!canStart()) return;
      if (!isActive.value && (!isCompleted.value || pendingReplay.value)) {
        startTour(getHasLocations());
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

  return {
    steps,
    totalSteps,
    activeStepIndex,
    activeStep,
    isActive,
    isFirstStep,
    isLastStep,
    isCompleted,
    pendingReplay,
    startTour,
    nextStep,
    prevStep,
    dismissTour,
    scheduleAutoStart,
    cancelPendingAutoStart,
    requestReplay,
  };
};
