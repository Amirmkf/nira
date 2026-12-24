<script setup lang="ts">
import { computed } from "vue";
import {
    getNextSidebarTheme,
    getSidebarThemeOption,
    type SidebarTheme,
} from "../constants/sidebarTheme";

type SideActionId = "home" | "history" | "network" | "settings";

const props = withDefaults(
    defineProps<{
        isPlaybackActive: boolean;
        activePanel: SideActionId;
        navActivePanel: SideActionId | null;
        isPlaylistOpen?: boolean;
        sidebarTheme?: SidebarTheme;
        hasAvailableUpdate?: boolean;
        availableUpdateVersion?: string | null;
        softVisible?: boolean;
        forceVisible?: boolean;
    }>(),
    {
        isPlaylistOpen: false,
        sidebarTheme: "docked",
        hasAvailableUpdate: false,
        availableUpdateVersion: null,
        softVisible: false,
        forceVisible: false,
    },
);

const emit = defineEmits<{
    navigate: [panel: SideActionId];
    "open-file-picker": [];
    "toggle-playlist": [];
    "cycle-sidebar-theme": [];
}>();

const navItems: Array<{ id: SideActionId; label: string }> = [
    { id: "home", label: "Home" },
    { id: "history", label: "History" },
    { id: "network", label: "Network" },
    { id: "settings", label: "Settings" },
];

const navModeClass = computed(() => {
    if (props.isPlaybackActive) {
        return [
            "side-actions--overlay",
            {
                "side-actions--overlay-soft": props.softVisible && !props.forceVisible,
                "side-actions--overlay-full": props.forceVisible,
            },
        ];
    }
    if (props.sidebarTheme === "floating") return "side-actions--floating";
    if (props.sidebarTheme === "compact") return "side-actions--compact";
    return "side-actions--docked";
});

const showWordmarkAndLabels = computed(
    () => !props.isPlaybackActive && props.sidebarTheme === "docked",
);

const currentSidebarThemeLabel = computed(() =>
    getSidebarThemeOption(props.sidebarTheme),
                                         );

const nextSidebarThemeLabel = computed(() =>
    getSidebarThemeOption(getNextSidebarTheme(props.sidebarTheme)),
                                      );

const sidebarThemeButtonTitle = computed(
    () =>
        `Sidebar Theme: ${currentSidebarThemeLabel.value} (Switch to ${nextSidebarThemeLabel.value})`,
);

const navItemLabel = (item: { id: SideActionId; label: string }) => {
    if (item.id !== "settings" || !props.hasAvailableUpdate) {
        return item.label;
    }
    const version = props.availableUpdateVersion?.trim();
    return version
        ? `${item.label} — Version ${version} is available!`
        : `${item.label} — New version is available!`;
};

const onNavigate = (panel: SideActionId) => {
    emit("navigate", panel);
};
</script>

<template>
    <nav
        class="side-actions ui-surface"
        :class="navModeClass"
        data-tour-target="left-nav"
        aria-label="Primary"
        >
        <div class="side-actions__brand" title="Nira">
            <span class="side-actions__logo-frame" aria-hidden="true">
                <img
                    class="side-actions__logo"
                    alt="Logo"
                    src="/logo.svg"
                    size="28"
                    >
            </span>
            <span v-if="showWordmarkAndLabels" class="side-actions__wordmark">
                <span class="side-actions__wordmark-title">Nira</span>
                <!-- <span class="side-actions__wordmark-sub">Studio</span> -->
            </span>
        </div>

        <div class="side-actions__group">
            <div v-if="showWordmarkAndLabels" class="side-actions__section-label">
                Workspace
            </div>
            <button
                v-for="item in navItems"
                :key="item.id"
                class="side-actions__btn"
                :class="{ 'side-actions__btn--active': navActivePanel === item.id }"
                type="button"
                :title="navItemLabel(item)"
                :aria-label="navItemLabel(item)"
                :aria-current="navActivePanel === item.id ? 'page' : undefined"
                @click="onNavigate(item.id)"
                >
                <span class="side-actions__icon-wrap" aria-hidden="true">
                    <svg
                        v-if="item.id === 'home'"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <path d="M3 10.5L12 3l9 7.5" />
                        <path d="M5 10v10h14V10" />
                        <path d="M9 20v-6h6v6" />
                    </svg>
                    <svg
                        v-else-if="item.id === 'history'"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <circle cx="12" cy="12" r="9" />
                        <path d="M12 7v6l4 2" />
                    </svg>
                    <svg
                        v-else-if="item.id === 'network'"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <circle cx="12" cy="12" r="9" />
                        <path d="M2 12h20" />
                        <path d="M12 3c3 3.5 3 14.5 0 18" />
                        <path d="M12 3c-3 3.5-3 14.5 0 18" />
                    </svg>
                    <svg
                        v-else
                        xmlns="http://www.w3.org/2000/svg"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <g transform="rotate(30 12 12)">
                            <path d="M8.4 5.76 C8.81 5.53 9.42 4.16 9.81 3.84 C10.2 3.51 11.53 2.75 12 2.75 C12.47 2.75 13.8 3.51 14.19 3.84 C14.58 4.16 15.19 5.53 15.6 5.76 C16.01 6 17.5 5.85 17.98 6.02 C18.45 6.2 19.77 6.96 20.01 7.38 C20.25 7.79 20.25 9.31 20.16 9.81 C20.07 10.31 19.2 11.53 19.2 12 C19.2 12.47 20.07 13.69 20.16 14.19 C20.25 14.69 20.25 16.21 20.01 16.63 C19.77 17.04 18.45 17.8 17.98 17.98 C17.5 18.15 16.01 18 15.6 18.24 C15.19 18.47 14.58 19.84 14.19 20.16 C13.8 20.49 12.47 21.25 12 21.25 C11.53 21.25 10.2 20.49 9.81 20.16 C9.42 19.84 8.81 18.47 8.4 18.24 C7.99 18 6.5 18.15 6.02 17.98 C5.55 17.8 4.23 17.04 3.99 16.63 C3.75 16.21 3.75 14.69 3.84 14.19 C3.93 13.69 4.8 12.47 4.8 12 C4.8 11.53 3.93 10.31 3.84 9.81 C3.75 9.31 3.75 7.79 3.99 7.37 C4.23 6.96 5.55 6.2 6.02 6.02 C6.5 5.85 7.99 6 8.4 5.76 Z" />
                            <circle cx="12" cy="12" r="3" />
                        </g>
                    </svg>
                    <span
                        v-if="item.id === 'settings' && props.hasAvailableUpdate"
                        class="side-actions__update-dot"
                        aria-hidden="true"
                        ></span>
                </span>
                <span v-if="showWordmarkAndLabels" class="side-actions__label">
                    {{ item.label }}
                </span>
                <span
                    v-if="showWordmarkAndLabels && item.id === 'settings' && props.hasAvailableUpdate"
                    class="side-actions__update-badge"
                    aria-hidden="true"
                    >
                    Update
                </span>
            </button>
        </div>

        <div v-if="!props.isPlaybackActive" class="side-actions__footer">
            <button
                class="side-actions__btn side-actions__btn--utility"
                type="button"
                title="Open Media Files"
                aria-label="Open Media Files"
                @click="emit('open-file-picker')"
                >
                <span class="side-actions__icon-wrap" aria-hidden="true">
                    <svg
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                        <path d="M12 11v6M9 14h6" />
                    </svg>
                </span>
                <span v-if="showWordmarkAndLabels" class="side-actions__label">
                    Open Media
                </span>
            </button>

            <button
                class="side-actions__btn side-actions__btn--utility"
                :class="{ 'side-actions__btn--utility-active': props.isPlaylistOpen }"
                type="button"
                data-tour-target="home-queue"
                title="Playlists & Queue"
                aria-label="Playlists & Queue"
                :aria-pressed="Boolean(props.isPlaylistOpen)"
                @click="emit('toggle-playlist')"
                >
                <span class="side-actions__icon-wrap" aria-hidden="true">
                    <svg
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <path d="M4 6h12M4 11h12M4 16h8M17 11v6l4-3-4-3z" />
                    </svg>
                </span>
                <span v-if="showWordmarkAndLabels" class="side-actions__label">
                    Queue
                </span>
            </button>

            <button
                class="side-actions__btn side-actions__btn--utility side-actions__btn--theme-toggle"
                type="button"
                :title="sidebarThemeButtonTitle"
                :aria-label="sidebarThemeButtonTitle"
                @click="emit('cycle-sidebar-theme')"
                >
                <span class="side-actions__icon-wrap" aria-hidden="true">
                    <svg
                        v-if="props.sidebarTheme === 'floating'"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <rect x="3" y="4" width="18" height="16" rx="3" />
                        <rect x="6" y="7.5" width="3" height="9" rx="1.5" fill="currentColor" stroke="none" />
                    </svg>
                    <svg
                        v-else-if="props.sidebarTheme === 'compact'"
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <rect x="3" y="4" width="18" height="16" rx="3" />
                        <path d="M8 4v16" />
                    </svg>
                    <svg
                        v-else
                        class="side-actions__icon"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.85"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        >
                        <rect x="3" y="4" width="18" height="16" rx="3" />
                        <path d="M10 4v16" />
                    </svg>
                </span>
                <span v-if="showWordmarkAndLabels" class="side-actions__label">
                    Sidebar Theme
                </span>
            </button>
        </div>
    </nav>
</template>

<style scoped>
.side-actions--docked {
    position: fixed;
    top: 0;
    left: 0;
    bottom: 0;
    width: var(--sidebar-width);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 16px;
    padding: 18px 14px 16px;
    z-index: 120;
    background: var(--surface-elevated);
    border: none;
    border-right: 1px solid var(--surface-border);
    border-radius: 0;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    overflow: hidden;
    transition:
        width var(--motion-base),
        padding var(--motion-base);
}

.side-actions--compact {
    position: fixed;
    top: 0;
    left: 0;
    bottom: 0;
    width: var(--sidebar-width);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 18px 12px 16px;
    z-index: 120;
    background: var(--surface-elevated);
    border: none;
    border-right: 1px solid var(--surface-border);
    border-radius: 0;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    overflow: hidden;
    transition:
        width var(--motion-base),
        padding var(--motion-base);
}

:root[data-platform="macos"] .side-actions--docked,
:root[data-platform="macos"] .side-actions--compact {
    padding-top: 42px;
    background: var(--glass-bg);
    -webkit-backdrop-filter: blur(var(--glass-blur))
        saturate(var(--glass-saturate));
    backdrop-filter: blur(var(--glass-blur)) saturate(var(--glass-saturate));
}

.side-actions--overlay,
.side-actions--floating {
    position: fixed;
    left: 16px;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 8px 6px;
    z-index: 120;
    border: 1px solid var(--glass-border);
    border-radius: 14px;
    max-height: calc(100vh - 96px);
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: none;
}

.side-actions--overlay {
    opacity: 0;
    pointer-events: none;
    transform: translateY(-50%) translateX(-10px);
    transition:
        opacity var(--motion-base),
        transform var(--motion-base),
        border-color var(--motion-fast);
}

.side-actions--overlay-soft {
    opacity: 0.44;
    pointer-events: auto;
    transform: translateY(-50%) translateX(0);
}

.side-actions--overlay-full,
.side-actions--overlay:hover,
.side-actions--overlay:focus-within {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(-50%) translateX(0);
    border-color: var(--surface-border-strong);
}

.side-actions--overlay::-webkit-scrollbar,
.side-actions--floating::-webkit-scrollbar {
    display: none;
}

.side-actions--docked .side-actions__brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 6px 14px;
    border-bottom: 1px solid var(--surface-border);
    color: var(--text-color);
    user-select: none;
    -webkit-user-select: none;
}

.side-actions--compact .side-actions__brand {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    padding: 2px 0 12px;
    border-bottom: 1px solid var(--surface-border);
    color: var(--text-color);
    user-select: none;
    -webkit-user-select: none;
}

.side-actions--overlay .side-actions__brand,
.side-actions--floating .side-actions__brand {
    display: grid;
    place-items: center;
    width: 38px;
    height: 36px;
    margin-bottom: 2px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--surface-border);
    color: var(--text-color);
    user-select: none;
    -webkit-user-select: none;
}

.side-actions__logo-frame {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
}

.side-actions__logo {
    width: 29px;
    height: 29px;
}

.side-actions__wordmark {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.1;
}

.side-actions__wordmark-title {
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--text-color);
}

.side-actions__wordmark-sub {
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 500;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-muted);
    margin-top: 2px;
}

.side-actions--docked .side-actions__group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1 1 auto;
}

.side-actions--compact .side-actions__group {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    flex: 1 1 auto;
}

.side-actions--overlay .side-actions__group,
.side-actions--floating .side-actions__group {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
}

.side-actions__section-label {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 500;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-muted);
    padding: 0 10px 6px;
}

.side-actions--docked .side-actions__btn {
    border: 1px solid transparent;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    width: 100%;
    height: 38px;
    padding: 0 10px;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 11px;
    font-family: var(--font-sans);
    font-size: 13px;
    font-weight: 500;
    text-align: left;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        color var(--motion-fast);
    position: relative;
}

.side-actions--compact .side-actions__btn {
    border: 1px solid transparent;
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    width: 42px;
    height: 42px;
    padding: 0;
    cursor: pointer;
    display: grid;
    place-items: center;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        color var(--motion-fast);
}

.side-actions--overlay .side-actions__btn,
.side-actions--floating .side-actions__btn {
    border: 1px solid transparent;
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    width: 40px;
    height: 40px;
    padding: 0;
    cursor: pointer;
    display: grid;
    place-items: center;
    transition:
        background-color var(--motion-fast),
        border-color var(--motion-fast),
        color var(--motion-fast);
}

.side-actions__btn:hover {
    color: var(--text-color);
    background: var(--accent-soft);
}

.side-actions--docked .side-actions__btn--active {
    color: var(--accent-primary-ink);
    background: var(--accent-primary);
    border-color: var(--accent-primary);
    font-weight: 600;
}

.side-actions--docked .side-actions__btn--active:hover {
    color: var(--accent-primary-ink);
    background: var(--accent-primary);
}

.side-actions--compact .side-actions__btn--active,
.side-actions--overlay .side-actions__btn--active,
.side-actions--floating .side-actions__btn--active {
    color: var(--accent-primary-ink);
    background: var(--accent-primary);
    border-color: var(--accent-primary);
}

.side-actions--compact .side-actions__btn--active:hover,
.side-actions--overlay .side-actions__btn--active:hover,
.side-actions--floating .side-actions__btn--active:hover {
    color: var(--accent-primary-ink);
    background: var(--accent-primary);
}

.side-actions__btn--utility {
    color: var(--text-muted);
}

.side-actions__btn--utility-active {
    color: var(--text-color);
    background: var(--surface-subtle);
    border-color: var(--surface-border);
}

.side-actions__btn:focus-visible {
    outline: 2px solid var(--focus-color);
    outline-offset: 2px;
}

.side-actions__icon-wrap {
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    position: relative;
}

.side-actions__update-dot {
    position: absolute;
    top: -2px;
    right: -3px;
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: var(--nira-gold);
    border: 1.5px solid var(--surface-elevated);
    pointer-events: none;
}

.side-actions__btn--active .side-actions__update-dot {
    border-color: var(--accent-primary);
}

.side-actions__update-badge {
    margin-left: auto;
    padding: 2px 6px;
    border-radius: 999px;
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    line-height: 1.2;
    color: var(--nira-gold);
    background: var(--nira-gold-soft);
    border: 1px solid var(--nira-gold-border);
    flex: 0 0 auto;
}

.side-actions__btn--active .side-actions__update-badge {
    color: #111113;
    background: var(--nira-gold);
    border-color: transparent;
}

.side-actions__icon {
    width: 18px;
    height: 18px;
    display: block;
}

.side-actions__label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.side-actions__footer {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 12px;
    border-top: 1px solid var(--surface-border);
}

.side-actions--compact .side-actions__footer {
    width: 100%;
    align-items: center;
    gap: 6px;
}

.side-actions--floating .side-actions__footer {
    padding-top: 6px;
    margin-top: 2px;
    align-items: center;
}

@media (max-width: 859px) {
    .side-actions--docked {
        padding: 14px 10px;
        align-items: center;
    }

    :root[data-platform="macos"] .side-actions--docked {
        padding-top: 42px;
    }

    .side-actions--docked .side-actions__brand {
        justify-content: center;
        padding: 2px 0 12px;
    }

    .side-actions__wordmark,
    .side-actions__section-label,
    .side-actions__label,
    .side-actions__update-badge {
        display: none;
    }

    .side-actions--docked .side-actions__btn {
        width: 42px;
        height: 42px;
        padding: 0;
        justify-content: center;
    }

    .side-actions--docked .side-actions__footer {
        width: 100%;
        align-items: center;
    }
}

:root[data-platform="android"] .side-actions--docked,
:root[data-platform="android"] .side-actions--compact {
    padding: 12px 8px;
    align-items: center;
}

:root[data-platform="android"] .side-actions--docked .side-actions__wordmark,
:root[data-platform="android"] .side-actions--docked .side-actions__section-label,
:root[data-platform="android"] .side-actions--docked .side-actions__label,
:root[data-platform="android"] .side-actions--docked .side-actions__update-badge {
    display: none;
}

:root[data-platform="android"] .side-actions--docked .side-actions__btn,
:root[data-platform="android"] .side-actions--compact .side-actions__btn {
    width: 44px;
    height: 44px;
    padding: 0;
    justify-content: center;
}

:root[data-platform="android"] .side-actions--floating {
    left: 12px;
    padding: 6px 5px;
}

@media (prefers-reduced-motion: reduce) {
    .side-actions--docked,
    .side-actions--compact,
    .side-actions--overlay,
    .side-actions--floating,
    .side-actions__btn {
        transition: none;
    }
}
</style>
