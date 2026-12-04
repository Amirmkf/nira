import { THEME_SETTING_GROUP_TITLE } from "./theme";

export type SidebarTheme = "docked" | "floating" | "compact";

type StoredSettingItemLike = {
    label?: string;
    value?: string;
    usesDefault?: boolean;
};

type StoredSettingGroupLike = {
    title?: string;
    items?: StoredSettingItemLike[];
};

export const SIDEBAR_THEME_SETTING_LABEL = "SIDEBAR_THEME";
export const SIDEBAR_THEME_DOCKED_OPTION = "Docked Studio";
export const SIDEBAR_THEME_FLOATING_OPTION = "Classic Floating";
export const SIDEBAR_THEME_COMPACT_OPTION = "Compact Rail";

export const SIDEBAR_THEME_OPTIONS = [
    SIDEBAR_THEME_DOCKED_OPTION,
    SIDEBAR_THEME_FLOATING_OPTION,
    SIDEBAR_THEME_COMPACT_OPTION,
] as const;

export const SIDEBAR_THEME_ORDER: readonly SidebarTheme[] = [
    "docked",
    "floating",
    "compact",
];

export const SIDEBAR_THEME_APPLIED_EVENT = "nira:sidebar-theme-applied";
export const SIDEBAR_THEME_CHANGED_FROM_SIDEBAR_EVENT =
    "nira:sidebar-theme-changed-from-sidebar";

const SIDEBAR_THEME_STORAGE_KEY = "nira.sidebarTheme.v1";

const optionToSidebarThemeMap: Record<string, SidebarTheme> = {
    [SIDEBAR_THEME_DOCKED_OPTION]: "docked",
    [SIDEBAR_THEME_FLOATING_OPTION]: "floating",
    [SIDEBAR_THEME_COMPACT_OPTION]: "compact",
};

const sidebarThemeToOptionMap: Record<SidebarTheme, string> = {
    docked: SIDEBAR_THEME_DOCKED_OPTION,
    floating: SIDEBAR_THEME_FLOATING_OPTION,
    compact: SIDEBAR_THEME_COMPACT_OPTION,
};

export const normalizeSidebarTheme = (value?: string | null): SidebarTheme => {
    if (value === "floating" || value === "compact" || value === "docked") {
        return value;
    }
    return optionToSidebarThemeMap[value ?? ""] ?? "docked";
};

export const getSidebarThemeOption = (theme: SidebarTheme): string =>
    sidebarThemeToOptionMap[theme] ?? SIDEBAR_THEME_DOCKED_OPTION;

export const getNextSidebarTheme = (theme: SidebarTheme): SidebarTheme => {
    const index = SIDEBAR_THEME_ORDER.indexOf(theme);
    const nextIndex = index >= 0 ? (index + 1) % SIDEBAR_THEME_ORDER.length : 0;
    return SIDEBAR_THEME_ORDER[nextIndex];
};

const extractSidebarThemeSettingValue = (
    groups?: StoredSettingGroupLike[],
): string | undefined => {
    if (!groups?.length) return undefined;
    const appearanceGroup = groups.find(
        (group) => group.title === THEME_SETTING_GROUP_TITLE,
    );
    const item = appearanceGroup?.items?.find(
        (candidate) => candidate.label === SIDEBAR_THEME_SETTING_LABEL,
    );
    return item?.value;
};

export const extractSidebarThemeFromSettingGroups = (
    groups?: StoredSettingGroupLike[],
): SidebarTheme | null => {
    const rawValue = extractSidebarThemeSettingValue(groups);
    if (!rawValue) return null;
    return normalizeSidebarTheme(rawValue);
};

export const readStoredSidebarThemeFallback = (): SidebarTheme | null => {
    if (typeof window === "undefined") return null;
    try {
        const stored = window.localStorage.getItem(SIDEBAR_THEME_STORAGE_KEY);
        if (!stored) return null;
        return normalizeSidebarTheme(stored);
    } catch {
        return null;
    }
};

export const writeStoredSidebarThemeFallback = (theme: SidebarTheme) => {
    if (typeof window === "undefined") return;
    try {
        window.localStorage.setItem(SIDEBAR_THEME_STORAGE_KEY, theme);
    } catch {
        // Ignore localStorage write failures.
    }
};

export const readDomSidebarTheme = (): SidebarTheme => {
    if (typeof document !== "undefined") {
        const attr = document.documentElement.getAttribute("data-sidebar-theme");
        if (attr) return normalizeSidebarTheme(attr);
    }
    return readStoredSidebarThemeFallback() ?? "docked";
};

export const applySidebarTheme = (theme: SidebarTheme): SidebarTheme => {
    const normalized = normalizeSidebarTheme(theme);
    writeStoredSidebarThemeFallback(normalized);
    if (typeof document !== "undefined") {
        document.documentElement.setAttribute("data-sidebar-theme", normalized);
    }
    if (
        typeof window !== "undefined" &&
        typeof window.dispatchEvent === "function" &&
        typeof CustomEvent === "function"
    ) {
        window.dispatchEvent(
            new CustomEvent(SIDEBAR_THEME_APPLIED_EVENT, {
                detail: { theme: normalized },
            }),
        );
    }
    return normalized;
};

export const applySidebarThemeFromSettingGroups = (
    groups?: StoredSettingGroupLike[],
): SidebarTheme => {
    const extracted = extractSidebarThemeFromSettingGroups(groups);
    const resolved = extracted ?? readStoredSidebarThemeFallback() ?? "docked";
    return applySidebarTheme(resolved);
};

export const upsertSidebarThemeInGroups = <
    TGroup extends {
        title: string;
        items: Array<{ label: string; value: string; usesDefault?: boolean }>;
    },
>(
    groups: TGroup[] | undefined,
    theme: SidebarTheme,
): Array<{
    title: string;
    items: Array<{ label: string; value: string; usesDefault?: boolean }>;
}> => {
    const optionValue = getSidebarThemeOption(theme);
    const nextGroups = (groups ?? []).map((group) => ({
        title: group.title,
        items: group.items.map((item) => ({ ...item })),
    }));

    let appearanceGroup = nextGroups.find(
        (group) => group.title === THEME_SETTING_GROUP_TITLE,
    );
    if (!appearanceGroup) {
        appearanceGroup = {
            title: THEME_SETTING_GROUP_TITLE,
            items: [],
        };
        nextGroups.unshift(appearanceGroup);
    }

    const existingItem = appearanceGroup.items.find(
        (item) => item.label === SIDEBAR_THEME_SETTING_LABEL,
    );
    if (existingItem) {
        existingItem.value = optionValue;
    } else {
        appearanceGroup.items.push({
            label: SIDEBAR_THEME_SETTING_LABEL,
            value: optionValue,
        });
    }

    return nextGroups;
};
