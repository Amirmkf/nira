import { onMounted, onUnmounted, ref } from "vue";
import {
    applySidebarTheme,
    getNextSidebarTheme,
    getSidebarThemeOption,
    readDomSidebarTheme,
    SIDEBAR_THEME_APPLIED_EVENT,
    SIDEBAR_THEME_CHANGED_FROM_SIDEBAR_EVENT,
    upsertSidebarThemeInGroups,
    type SidebarTheme,
} from "../constants/sidebarTheme";
import { SETTINGS_UPDATED_EVENT } from "../mock/settings";
import { loadUiState, saveUiState } from "./useUiStateStore";

type StoredGroup = {
    title: string;
    items: Array<{ label: string; value: string; usesDefault?: boolean }>;
};

export const useSidebarTheme = () => {
    const sidebarTheme = ref<SidebarTheme>(readDomSidebarTheme());

    const syncFromDom = () => {
        sidebarTheme.value = readDomSidebarTheme();
    };

    const onThemeApplied = (event: Event) => {
        const customEvent = event as CustomEvent<{ theme?: SidebarTheme }>;
        if (customEvent.detail?.theme) {
            sidebarTheme.value = customEvent.detail.theme;
            return;
        }
        syncFromDom();
    };

    const setSidebarTheme = async (nextTheme: SidebarTheme) => {
        const applied = applySidebarTheme(nextTheme);
        sidebarTheme.value = applied;
        const optionValue = getSidebarThemeOption(applied);

        let updatedGroups: StoredGroup[] | null = null;
        try {
            const stored = await loadUiState<{
                settings?: { groups?: StoredGroup[] };
            }>();
            updatedGroups = upsertSidebarThemeInGroups(
                stored?.settings?.groups,
                applied,
            );
            await saveUiState({
                settings: {
                    groups: updatedGroups,
                },
            });
        } catch {
            // Keep applied DOM/localStorage state even if backend persistence fails.
        }

        if (typeof window !== "undefined") {
            window.dispatchEvent(
                new CustomEvent(SIDEBAR_THEME_CHANGED_FROM_SIDEBAR_EVENT, {
                    detail: {
                        theme: applied,
                        optionValue,
                    },
                }),
            );
            if (updatedGroups) {
                window.dispatchEvent(
                    new CustomEvent(SETTINGS_UPDATED_EVENT, {
                        detail: { groups: updatedGroups },
                    }),
                );
            }
        }
    };

    const cycleSidebarTheme = () => {
        const nextTheme = getNextSidebarTheme(sidebarTheme.value);
        void setSidebarTheme(nextTheme);
    };

    onMounted(() => {
        syncFromDom();
        if (typeof window !== "undefined") {
            window.addEventListener(SIDEBAR_THEME_APPLIED_EVENT, onThemeApplied);
        }
    });

    onUnmounted(() => {
        if (typeof window !== "undefined") {
            window.removeEventListener(
                SIDEBAR_THEME_APPLIED_EVENT,
                onThemeApplied,
            );
        }
    });

    return {
        sidebarTheme,
        setSidebarTheme,
        cycleSidebarTheme,
    };
};
