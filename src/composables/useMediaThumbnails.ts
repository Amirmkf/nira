import { invoke } from "@tauri-apps/api/core";
import {
    createMediaThumbnailLoader,
    type ThumbnailFetcher,
    type ThumbnailPriority,
    type ThumbnailRequest,
} from "../utils/mediaThumbnailLoader";
import { isTauriRuntime } from "../utils/tauriRuntime";

export type { ThumbnailPriority, ThumbnailRequest };

const tauriThumbnailFetcher: ThumbnailFetcher = async (request) =>
    invoke<string | null>("get_media_thumbnail", {
        playbackKey: request.playbackKey,
        modifiedAt: request.modifiedAt ?? null,
        mediaKind: request.mediaKind ?? null,
    });

const sharedThumbnails = createMediaThumbnailLoader(
    tauriThumbnailFetcher,
    () => isTauriRuntime(),
);

export const useMediaThumbnails = () => sharedThumbnails;
