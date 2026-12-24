import { ref } from "vue";

export type BrowsePanelId = "home" | "history" | "network";
export type HomeLibraryTab = "recent" | "folders";
export type HomeSourceFilter =
    | "all"
    | "local_folder"
    | "network_share"
    | "custom_path";

export type HomeBrowseState = {
    activeTab: HomeLibraryTab;
    sourceFilter: HomeSourceFilter;
    searchQuery: string;
    selectedLocationId: string | null;
    currentRelativeFolder: string;
    renderLimit: number;
    scrollTopByView: Record<string, number>;
};

export type HistoryBrowseState = {
    searchQuery: string;
    scrollTop: number;
};

export type NetworkBrowseState = {
    scrollTopByPath: Record<string, number>;
};

type PersistedBrowseLocationState = {
    version: number;
    returnPanel: BrowsePanelId;
    home: HomeBrowseState;
    history: HistoryBrowseState;
    network: NetworkBrowseState;
};

const STORAGE_KEY = "nira:browse-location-v1";
const STATE_VERSION = 1;
const MIN_RENDER_LIMIT = 60;
const MAX_SCROLL_ENTRIES = 60;

const VALID_PANELS = new Set<BrowsePanelId>(["home", "history", "network"]);
const VALID_HOME_TABS = new Set<HomeLibraryTab>(["recent", "folders"]);
const VALID_SOURCE_FILTERS = new Set<HomeSourceFilter>([
    "all",
    "local_folder",
    "network_share",
    "custom_path",
]);

const normalizeScrollTop = (value: unknown): number => {
    if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
        return 0;
    }
    return Math.round(value);
};

const normalizeRenderLimit = (value: unknown): number => {
    if (typeof value !== "number" || !Number.isFinite(value)) {
        return MIN_RENDER_LIMIT;
    }
    return Math.max(MIN_RENDER_LIMIT, Math.round(value));
};

const normalizeScrollMap = (value: unknown): Record<string, number> => {
    if (!value || typeof value !== "object") return {};
    const entries = Object.entries(value as Record<string, unknown>)
        .filter(([key]) => typeof key === "string" && key.length > 0)
        .map(([key, top]) => [key, normalizeScrollTop(top)] as const)
        .filter(([, top]) => top > 0);
    return Object.fromEntries(entries.slice(-MAX_SCROLL_ENTRIES));
};

const createDefaultHomeState = (): HomeBrowseState => ({
    activeTab: "recent",
    sourceFilter: "all",
    searchQuery: "",
    selectedLocationId: null,
    currentRelativeFolder: "",
    renderLimit: MIN_RENDER_LIMIT,
    scrollTopByView: {},
});

const createDefaultHistoryState = (): HistoryBrowseState => ({
    searchQuery: "",
    scrollTop: 0,
});

const createDefaultNetworkState = (): NetworkBrowseState => ({
    scrollTopByPath: {},
});

const readStoredState = (): PersistedBrowseLocationState => {
    const fallback: PersistedBrowseLocationState = {
        version: STATE_VERSION,
        returnPanel: "home",
        home: createDefaultHomeState(),
        history: createDefaultHistoryState(),
        network: createDefaultNetworkState(),
    };
    if (typeof window === "undefined") return fallback;
    try {
        const raw = window.localStorage.getItem(STORAGE_KEY);
        if (!raw) return fallback;
        const parsed = JSON.parse(raw) as Partial<PersistedBrowseLocationState>;
        if (!parsed || parsed.version !== STATE_VERSION) return fallback;

        const returnPanel =
            typeof parsed.returnPanel === "string" &&
            VALID_PANELS.has(parsed.returnPanel as BrowsePanelId)
                ? (parsed.returnPanel as BrowsePanelId)
                : "home";

        const rawHome = parsed.home;
        const home: HomeBrowseState = {
            activeTab:
                rawHome && VALID_HOME_TABS.has(rawHome.activeTab)
                    ? rawHome.activeTab
                    : "recent",
            sourceFilter:
                rawHome && VALID_SOURCE_FILTERS.has(rawHome.sourceFilter)
                    ? rawHome.sourceFilter
                    : "all",
            searchQuery:
                typeof rawHome?.searchQuery === "string"
                    ? rawHome.searchQuery
                    : "",
            selectedLocationId:
                typeof rawHome?.selectedLocationId === "string" &&
                rawHome.selectedLocationId.trim()
                    ? rawHome.selectedLocationId
                    : null,
            currentRelativeFolder:
                typeof rawHome?.currentRelativeFolder === "string"
                    ? rawHome.currentRelativeFolder
                    : "",
            renderLimit: normalizeRenderLimit(rawHome?.renderLimit),
            scrollTopByView: normalizeScrollMap(rawHome?.scrollTopByView),
        };

        const rawHistory = parsed.history;
        const history: HistoryBrowseState = {
            searchQuery:
                typeof rawHistory?.searchQuery === "string"
                    ? rawHistory.searchQuery
                    : "",
            scrollTop: normalizeScrollTop(rawHistory?.scrollTop),
        };

        const network: NetworkBrowseState = {
            scrollTopByPath: normalizeScrollMap(parsed.network?.scrollTopByPath),
        };

        return {
            version: STATE_VERSION,
            returnPanel,
            home,
            history,
            network,
        };
    } catch {
        return fallback;
    }
};

const initialState = readStoredState();
const returnPanel = ref<BrowsePanelId>(initialState.returnPanel);
const homeState: HomeBrowseState = initialState.home;
const historyState: HistoryBrowseState = initialState.history;
const networkState: NetworkBrowseState = initialState.network;

let persistTimer: ReturnType<typeof setTimeout> | null = null;

const writeStoredStateNow = () => {
    if (typeof window === "undefined") return;
    try {
        const payload: PersistedBrowseLocationState = {
            version: STATE_VERSION,
            returnPanel: returnPanel.value,
            home: homeState,
            history: historyState,
            network: networkState,
        };
        window.localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
        // Ignore storage errors in restricted environments.
    }
};

const schedulePersist = () => {
    if (persistTimer !== null) {
        clearTimeout(persistTimer);
    }
    persistTimer = setTimeout(() => {
        persistTimer = null;
        writeStoredStateNow();
    }, 150);
};

const flushPersist = () => {
    if (persistTimer !== null) {
        clearTimeout(persistTimer);
        persistTimer = null;
    }
    writeStoredStateNow();
};

const setMapScrollEntry = (
    map: Record<string, number>,
    key: string,
    scrollTop: number,
) => {
    if (!key) return;
    const normalized = normalizeScrollTop(scrollTop);
    if (normalized <= 0) {
        delete map[key];
        return;
    }
    delete map[key];
    map[key] = normalized;
    const keys = Object.keys(map);
    if (keys.length > MAX_SCROLL_ENTRIES) {
        const overflow = keys.length - MAX_SCROLL_ENTRIES;
        for (let i = 0; i < overflow; i += 1) {
            delete map[keys[i]];
        }
    }
};

export const getHomeViewScrollKey = (
    activeTab: HomeLibraryTab,
    selectedLocationId: string | null,
    currentRelativeFolder: string,
): string => {
    if (activeTab === "recent") return "recent";
    return `folders::${selectedLocationId ?? "roots"}::${currentRelativeFolder}`;
};

export const useBrowseLocationState = () => {
    const setReturnPanel = (panel: BrowsePanelId) => {
        returnPanel.value = VALID_PANELS.has(panel) ? panel : "home";
        flushPersist();
    };

    const getHomeState = (): HomeBrowseState => ({
        ...homeState,
        scrollTopByView: { ...homeState.scrollTopByView },
    });

    const updateHomeState = (
        patch: Partial<
            Pick<
                HomeBrowseState,
                | "activeTab"
                | "sourceFilter"
                | "searchQuery"
                | "selectedLocationId"
                | "currentRelativeFolder"
                | "renderLimit"
            >
        >,
        immediate = false,
    ) => {
        if (patch.activeTab && VALID_HOME_TABS.has(patch.activeTab)) {
            homeState.activeTab = patch.activeTab;
        }
        if (patch.sourceFilter && VALID_SOURCE_FILTERS.has(patch.sourceFilter)) {
            homeState.sourceFilter = patch.sourceFilter;
        }
        if (typeof patch.searchQuery === "string") {
            homeState.searchQuery = patch.searchQuery;
        }
        if (patch.selectedLocationId !== undefined) {
            homeState.selectedLocationId = patch.selectedLocationId || null;
        }
        if (typeof patch.currentRelativeFolder === "string") {
            homeState.currentRelativeFolder = patch.currentRelativeFolder;
        }
        if (patch.renderLimit !== undefined) {
            homeState.renderLimit = normalizeRenderLimit(patch.renderLimit);
        }
        if (immediate) {
            flushPersist();
        } else {
            schedulePersist();
        }
    };

    const setHomeScrollTop = (
        viewKey: string,
        scrollTop: number,
        immediate = false,
    ) => {
        setMapScrollEntry(homeState.scrollTopByView, viewKey, scrollTop);
        if (immediate) {
            flushPersist();
        } else {
            schedulePersist();
        }
    };

    const getHomeScrollTop = (viewKey: string): number =>
        normalizeScrollTop(homeState.scrollTopByView[viewKey]);

    const getHistoryState = (): HistoryBrowseState => ({
        searchQuery: historyState.searchQuery,
        scrollTop: historyState.scrollTop,
    });

    const updateHistoryState = (
        patch: Partial<HistoryBrowseState>,
        immediate = false,
    ) => {
        if (typeof patch.searchQuery === "string") {
            historyState.searchQuery = patch.searchQuery;
        }
        if (patch.scrollTop !== undefined) {
            historyState.scrollTop = normalizeScrollTop(patch.scrollTop);
        }
        if (immediate) {
            flushPersist();
        } else {
            schedulePersist();
        }
    };

    const setNetworkScrollTop = (
        path: string,
        scrollTop: number,
        immediate = false,
    ) => {
        setMapScrollEntry(networkState.scrollTopByPath, path, scrollTop);
        if (immediate) {
            flushPersist();
        } else {
            schedulePersist();
        }
    };

    const getNetworkScrollTop = (path: string): number =>
        normalizeScrollTop(networkState.scrollTopByPath[path]);

    return {
        returnPanel,
        setReturnPanel,
        getHomeState,
        updateHomeState,
        setHomeScrollTop,
        getHomeScrollTop,
        getHistoryState,
        updateHistoryState,
        setNetworkScrollTop,
        getNetworkScrollTop,
    };
};
