export interface ExistingLocationLike {
    sourceType: string;
    pathOrUrl: string;
}

export interface PlannedFolderAddition {
    pathOrUrl: string;
    label: string;
}

export interface FolderAdditionPlan {
    toAdd: PlannedFolderAddition[];
    duplicatePaths: string[];
}

export const normalizeFolderPath = (raw: string): string => {
    const trimmed = raw.trim();
    if (!trimmed) return "";

    // Preserve POSIX root "/" and Windows drive root "C:\" or "C:/".
    if (trimmed === "/" || trimmed === "\\") {
        return trimmed;
    }
    if (/^[A-Za-z]:[\\/]+$/.test(trimmed)) {
        return `${trimmed.slice(0, 2)}${trimmed.includes("\\") ? "\\" : "/"}`;
    }

    const stripped = trimmed.replace(/[\\/]+$/, "");
    return stripped || trimmed;
};

export const extractFolderDisplayName = (raw: string): string => {
    const normalized = normalizeFolderPath(raw);
    if (!normalized) return "Folder";
    if (normalized === "/") return "/";
    if (/^[A-Za-z]:[\\/]?$/.test(normalized)) {
        return normalized.slice(0, 2);
    }
    const parts = normalized.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] || normalized;
};

export const planFolderLocationAdditions = (
    candidateDirPaths: string[],
    existingLocations: ExistingLocationLike[],
): FolderAdditionPlan => {
    const seen = new Set<string>(
        existingLocations
            .filter((loc) => loc.sourceType === "local_folder")
            .map((loc) => normalizeFolderPath(loc.pathOrUrl))
            .filter(Boolean),
    );

    const toAdd: PlannedFolderAddition[] = [];
    const duplicatePaths: string[] = [];

    for (const rawPath of candidateDirPaths) {
        const normalized = normalizeFolderPath(rawPath);
        if (!normalized) continue;
        if (seen.has(normalized)) {
            duplicatePaths.push(normalized);
            continue;
        }
        seen.add(normalized);
        toAdd.push({
            pathOrUrl: normalized,
            label: extractFolderDisplayName(normalized),
        });
    }

    return { toAdd, duplicatePaths };
};

export interface WindowDragDropPayloadLike {
    type: string;
    paths?: string[];
}

export interface DragDropRouteHandlers {
    isModalDropActive: boolean;
    onModalHover: (active: boolean) => void;
    onModalDrop: (paths: string[]) => void;
    filterMediaPaths: (paths: string[]) => string[];
    onPlaybackDrop: (paths: string[]) => void;
}

export const routeWindowDragDropPayload = (
    payload: WindowDragDropPayloadLike,
    handlers: DragDropRouteHandlers,
): void => {
    if (handlers.isModalDropActive) {
        if (payload.type === "enter" || payload.type === "over") {
            handlers.onModalHover(true);
            return;
        }
        if (payload.type === "leave") {
            handlers.onModalHover(false);
            return;
        }
        if (payload.type === "drop") {
            handlers.onModalHover(false);
            handlers.onModalDrop(Array.isArray(payload.paths) ? payload.paths : []);
            return;
        }
        return;
    }

    if (payload.type !== "drop") return;
    const droppedPaths = handlers.filterMediaPaths(
        Array.isArray(payload.paths) ? payload.paths : [],
    );
    if (!droppedPaths.length) return;
    handlers.onPlaybackDrop(droppedPaths);
};
