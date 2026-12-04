export type MediaSourceType = "local_folder" | "network_share" | "custom_path";

export type MediaKind = "video" | "audio" | "stream";

export type MediaLocation = {
    id: string;
    sourceType: MediaSourceType;
    label: string;
    pathOrUrl: string;
    connectionId: string | null;
    subpath: string | null;
    recursive: boolean;
    enabled: boolean;
    lastScannedAt: number | null;
    lastItemCount: number;
    lastError: string | null;
    createdAt: number;
    updatedAt: number;
};

export type MediaLibraryItem = {
    id: string;
    locationId: string;
    playbackKey: string;
    displayPath: string;
    title: string;
    fileName: string;
    relativeFolder: string;
    extension: string;
    mediaKind: MediaKind;
    sourceType: MediaSourceType;
    sizeBytes: number | null;
    modifiedAt: number | null;
    indexedAt: number;
};

export type NewMediaLocationInput = {
    sourceType: MediaSourceType;
    label?: string | null;
    pathOrUrl: string;
    connectionId?: string | null;
    subpath?: string | null;
    recursive?: boolean;
};

export type UpdateMediaLocationInput = {
    id: string;
    label?: string;
    pathOrUrl?: string;
    subpath?: string | null;
    recursive?: boolean;
    enabled?: boolean;
};

export type MediaLibraryScanProgress = {
    locationId: string;
    status: "scanning" | "completed" | "error";
    scannedFolders: number;
    foundItems: number;
    error?: string | null;
};

export type SavedPlaylistChoice = {
    id: string;
    name: string;
    entryCount: number;
};
