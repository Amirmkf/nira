import { ref } from "vue";

export interface ThumbnailRequest {
    playbackKey: string;
    modifiedAt?: number | null;
    mediaKind?: string | null;
}

export type ThumbnailPriority = "high" | "normal";

export type ThumbnailFetcher = (
    request: ThumbnailRequest,
) => Promise<string | null>;

const MAX_CONCURRENT_REQUESTS = 3;
const MAX_CACHED_ENTRIES = 320;
const MAX_QUEUE_SIZE = 160;

export const buildThumbnailCacheKey = (
    playbackKey: string,
    modifiedAt?: number | null,
): string => `${playbackKey.trim()}::${modifiedAt ?? ""}`;

interface QueuedThumbnailTask {
    cacheKey: string;
    request: ThumbnailRequest;
}

export const createMediaThumbnailLoader = (
    fetcher: ThumbnailFetcher,
    canFetch: () => boolean = () => true,
) => {
    const thumbnailUrls = ref<Record<string, string>>({});
    const statusByKey = new Map<string, "queued" | "loading" | "loaded" | "empty">();
    const lruOrder: string[] = [];
    const queue: QueuedThumbnailTask[] = [];
    let inFlightCount = 0;

    const touchLru = (cacheKey: string) => {
        const existingIndex = lruOrder.indexOf(cacheKey);
        if (existingIndex !== -1) {
            lruOrder.splice(existingIndex, 1);
        }
        lruOrder.push(cacheKey);

        if (lruOrder.length <= MAX_CACHED_ENTRIES) return;
        const nextMap = { ...thumbnailUrls.value };
        while (lruOrder.length > MAX_CACHED_ENTRIES) {
            const evicted = lruOrder.shift();
            if (!evicted) break;
            delete nextMap[evicted];
            statusByKey.delete(evicted);
        }
        thumbnailUrls.value = nextMap;
    };

    const setResolvedThumbnail = (cacheKey: string, dataUrl: string | null) => {
        if (dataUrl && dataUrl.startsWith("data:image/")) {
            statusByKey.set(cacheKey, "loaded");
            thumbnailUrls.value = {
                ...thumbnailUrls.value,
                [cacheKey]: dataUrl,
            };
            touchLru(cacheKey);
            return;
        }
        statusByKey.set(cacheKey, "empty");
    };

    const pumpQueue = () => {
        while (inFlightCount < MAX_CONCURRENT_REQUESTS && queue.length > 0) {
            const nextTask = queue.shift();
            if (!nextTask) break;
            inFlightCount += 1;
            statusByKey.set(nextTask.cacheKey, "loading");

            void fetcher(nextTask.request)
                .then((dataUrl) => {
                    setResolvedThumbnail(nextTask.cacheKey, dataUrl);
                })
                .catch(() => {
                    statusByKey.set(nextTask.cacheKey, "empty");
                })
                .finally(() => {
                    inFlightCount = Math.max(0, inFlightCount - 1);
                    pumpQueue();
                });
        }
    };

    const requestThumbnail = (
        request: ThumbnailRequest,
        priority: ThumbnailPriority = "normal",
    ) => {
        if (!canFetch()) return;
        const trimmedKey = request.playbackKey.trim();
        if (!trimmedKey) return;
        if (request.mediaKind === "audio") return;

        const cacheKey = buildThumbnailCacheKey(trimmedKey, request.modifiedAt);
        const currentStatus = statusByKey.get(cacheKey);
        if (currentStatus === "loaded" || currentStatus === "loading") {
            if (currentStatus === "loaded") {
                touchLru(cacheKey);
            }
            return;
        }
        if (currentStatus === "empty") return;

        const normalizedRequest: ThumbnailRequest = {
            playbackKey: trimmedKey,
            modifiedAt: request.modifiedAt ?? null,
            mediaKind: request.mediaKind ?? null,
        };

        if (currentStatus === "queued") {
            if (priority === "high") {
                const idx = queue.findIndex((item) => item.cacheKey === cacheKey);
                if (idx > 0) {
                    const [promoted] = queue.splice(idx, 1);
                    if (promoted) {
                        queue.unshift(promoted);
                    }
                }
            }
            return;
        }

        if (queue.length >= MAX_QUEUE_SIZE) {
            const dropped = queue.pop();
            if (dropped) {
                statusByKey.delete(dropped.cacheKey);
            }
        }

        statusByKey.set(cacheKey, "queued");
        if (priority === "high") {
            queue.unshift({ cacheKey, request: normalizedRequest });
        } else {
            queue.push({ cacheKey, request: normalizedRequest });
        }
        pumpQueue();
    };

    const getThumbnailUrl = (
        playbackKey: string,
        modifiedAt?: number | null,
    ): string | null => {
        const trimmedKey = playbackKey.trim();
        if (!trimmedKey) return null;
        return thumbnailUrls.value[buildThumbnailCacheKey(trimmedKey, modifiedAt)] ?? null;
    };

    const markThumbnailFailed = (
        playbackKey: string,
        modifiedAt?: number | null,
    ) => {
        const trimmedKey = playbackKey.trim();
        if (!trimmedKey) return;
        const cacheKey = buildThumbnailCacheKey(trimmedKey, modifiedAt);
        statusByKey.set(cacheKey, "empty");
        if (cacheKey in thumbnailUrls.value) {
            const nextMap = { ...thumbnailUrls.value };
            delete nextMap[cacheKey];
            thumbnailUrls.value = nextMap;
        }
    };

    return {
        thumbnailUrls,
        requestThumbnail,
        getThumbnailUrl,
        markThumbnailFailed,
    };
};
