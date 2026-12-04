import { invoke } from "@tauri-apps/api/core";
import type { HistoryEntry } from "../types/history";
import type { MediaLibraryItem } from "../types/mediaLibrary";
import { isTauriRuntime } from "./tauriRuntime";

export type FolderMediaFile = {
    playbackKey: string;
    title: string;
    fileName: string;
};

const NETWORK_KEY_PATTERN = /^nira-(?:webdav|smb|dlna):\/\//i;
const FOLDER_SEPARATOR_PATTERN = /[/\\]+/;

const stripQuery = (path: string) => path.trim().split(/[?#]/, 1)[0] ?? path.trim();

/** Parent key used to compare two playback keys for "same folder" membership. */
export const playbackFolderKey = (path: string): string => {
    const trimmed = stripQuery(path).replace(/[/\\]+$/, "");
    if (!trimmed) return "";
    if (NETWORK_KEY_PATTERN.test(trimmed)) {
        const schemeEnd = trimmed.indexOf("://") + 3;
        const lastSlash = trimmed.lastIndexOf("/");
        if (lastSlash < schemeEnd) return trimmed;
        return trimmed.slice(0, lastSlash);
    }
    const lastSeparator = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
    if (lastSeparator <= 0) return trimmed.slice(0, lastSeparator + 1) || trimmed;
    return trimmed.slice(0, lastSeparator);
};

export const playbackFolderName = (path: string): string => {
    const key = playbackFolderKey(path);
    if (!key) return "";
    const segments = key.split(FOLDER_SEPARATOR_PATTERN).filter(Boolean);
    return segments[segments.length - 1] ?? "";
};

export const playbackFileName = (path: string): string => {
    const trimmed = stripQuery(path).replace(/[/\\]+$/, "");
    const segments = trimmed.split(FOLDER_SEPARATOR_PATTERN).filter(Boolean);
    return segments[segments.length - 1] ?? trimmed;
};

export const listPlaybackSourceFolder = async (
    playbackKey: string,
): Promise<FolderMediaFile[]> => {
    const key = playbackKey.trim();
    if (!key || !isTauriRuntime()) return [];
    const files = await invoke<FolderMediaFile[]>(
        "list_playback_source_folder",
        { playbackKey: key },
    );
    return Array.isArray(files) ? files : [];
};

const toFolderFile = (
    playbackKey: string,
    title: string,
    fileName: string,
): FolderMediaFile => ({ playbackKey, title, fileName });

/** Indexed library and history siblings used when no filesystem access is available. */
export const collectKnownSiblingFiles = (
    currentPath: string,
    libraryItems: MediaLibraryItem[],
    historyEntries: HistoryEntry[],
): FolderMediaFile[] => {
    const folderKey = playbackFolderKey(currentPath);
    if (!folderKey) return [];
    const files = new Map<string, FolderMediaFile>();
    const add = (file: FolderMediaFile) => {
        if (!file.playbackKey.trim() || files.has(file.playbackKey)) return;
        files.set(file.playbackKey, file);
    };

    libraryItems.forEach((item) => {
        if (playbackFolderKey(item.playbackKey) !== folderKey) return;
        add(
            toFolderFile(
                item.playbackKey,
                item.title?.trim() || item.fileName || playbackFileName(item.playbackKey),
                item.fileName || playbackFileName(item.playbackKey),
            ),
        );
    });
    historyEntries.forEach((entry) => {
        if (playbackFolderKey(entry.path) !== folderKey) return;
        add(
            toFolderFile(
                entry.path,
                entry.title?.trim() || playbackFileName(entry.path),
                playbackFileName(entry.path),
            ),
        );
    });

    return [...files.values()].sort((left, right) =>
        left.fileName.localeCompare(right.fileName, undefined, {
            numeric: true,
            sensitivity: "base",
        }),
    );
};
