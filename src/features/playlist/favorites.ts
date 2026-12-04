import type { PlaylistEntry } from "../../types/playlist";

export type FavoriteCandidate = {
    path: string;
    title?: string;
    iconUrl?: string;
};

export type FavoriteTogglePlan =
    | {
          type: "add";
          path: string;
          title: string | null;
          artworkRef: string | null;
      }
    | {
          type: "remove";
          path: string;
          entryId: string | null;
      }
    | {
          type: "none";
          path: string;
      };

export const normalizeFavoriteKey = (path: string): string => path.trim();

export const findFavoriteEntry = (
    entries: readonly PlaylistEntry[],
    path: string,
): PlaylistEntry | null => {
    const key = normalizeFavoriteKey(path);
    if (!key) return null;
    return entries.find((entry) => normalizeFavoriteKey(entry.path) === key) ?? null;
};

export const isFavoritedPath = (
    entries: readonly PlaylistEntry[],
    path: string,
): boolean => !!findFavoriteEntry(entries, path);

/** Idempotent add / remove decision for the built-in Favorites collection. */
export const planFavoriteToggle = (
    entries: readonly PlaylistEntry[],
    candidate: FavoriteCandidate,
): FavoriteTogglePlan => {
    const path = normalizeFavoriteKey(candidate.path);
    if (!path) return { type: "none", path };
    const existing = findFavoriteEntry(entries, path);
    if (existing) {
        return {
            type: "remove",
            path,
            entryId: existing.coreEntryId ?? null,
        };
    }
    return {
        type: "add",
        path,
        title: candidate.title?.trim() || null,
        artworkRef: candidate.iconUrl?.trim() || null,
    };
};
