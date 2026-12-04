import assert from "node:assert/strict";
import test from "node:test";
import {
    buildThumbnailCacheKey,
    createMediaThumbnailLoader,
    type ThumbnailRequest,
} from "../src/utils/mediaThumbnailLoader.ts";

const flushMicrotasks = async () => {
    for (let i = 0; i < 6; i += 1) {
        await Promise.resolve();
    }
};

test("buildThumbnailCacheKey normalizes whitespace and preserves modified timestamp", () => {
    assert.equal(buildThumbnailCacheKey("  /movies/a.mkv  ", 12345), "/movies/a.mkv::12345");
    assert.equal(buildThumbnailCacheKey("/movies/a.mkv", null), "/movies/a.mkv::");
});

test("createMediaThumbnailLoader enforces bounded concurrency and prioritizes high priority items", async () => {
    let activeCount = 0;
    let maxActiveCount = 0;
    const startedOrder: string[] = [];
    const deferred = new Map<string, (value: string | null) => void>();

    const loader = createMediaThumbnailLoader(async (req: ThumbnailRequest) => {
        activeCount += 1;
        maxActiveCount = Math.max(maxActiveCount, activeCount);
        startedOrder.push(req.playbackKey);
        return await new Promise<string | null>((resolve) => {
            deferred.set(req.playbackKey, (value) => {
                activeCount -= 1;
                resolve(value);
            });
        });
    });

    loader.requestThumbnail({ playbackKey: "/v1.mkv" }, "normal");
    loader.requestThumbnail({ playbackKey: "/v2.mkv" }, "normal");
    loader.requestThumbnail({ playbackKey: "/v3.mkv" }, "normal");
    loader.requestThumbnail({ playbackKey: "/v4.mkv" }, "normal");
    loader.requestThumbnail({ playbackKey: "/spotlight.mkv" }, "high");

    assert.equal(activeCount, 3);
    assert.equal(maxActiveCount, 3);
    assert.deepEqual(startedOrder, ["/v1.mkv", "/v2.mkv", "/v3.mkv"]);

    // Resolve v1 so the queued high-priority spotlight item starts before v4.
    deferred.get("/v1.mkv")?.("data:image/png;base64,AAA");
    await flushMicrotasks();

    assert.equal(loader.getThumbnailUrl("/v1.mkv"), "data:image/png;base64,AAA");
    assert.deepEqual(startedOrder, ["/v1.mkv", "/v2.mkv", "/v3.mkv", "/spotlight.mkv"]);

    for (const key of ["/v2.mkv", "/v3.mkv", "/spotlight.mkv"]) {
        deferred.get(key)?.("data:image/png;base64,BBB");
    }
    await flushMicrotasks();
    deferred.get("/v4.mkv")?.("data:image/png;base64,CCC");
    await flushMicrotasks();

    assert.equal(loader.getThumbnailUrl("/spotlight.mkv"), "data:image/png;base64,BBB");
    assert.equal(loader.getThumbnailUrl("/v4.mkv"), "data:image/png;base64,CCC");
});

test("createMediaThumbnailLoader skips audio items, deduplicates requests, rejects unsafe non-image URLs, and handles errors", async () => {
    let calls = 0;
    const loader = createMediaThumbnailLoader(async (req) => {
        calls += 1;
        if (req.playbackKey === "/bad-url.mkv") {
            return "http://evil.invalid/track.png";
        }
        return "data:image/png;base64,VALID";
    });

    loader.requestThumbnail({ playbackKey: "/song.mp3", mediaKind: "audio" });
    loader.requestThumbnail({ playbackKey: "/bad-url.mkv", modifiedAt: 1 });
    loader.requestThumbnail({ playbackKey: "/good.mkv", modifiedAt: 1 });
    loader.requestThumbnail({ playbackKey: "/good.mkv", modifiedAt: 1 });

    await flushMicrotasks();

    assert.equal(calls, 2);
    assert.equal(loader.getThumbnailUrl("/song.mp3"), null);
    assert.equal(loader.getThumbnailUrl("/bad-url.mkv", 1), null);
    assert.equal(loader.getThumbnailUrl("/good.mkv", 1), "data:image/png;base64,VALID");

    loader.markThumbnailFailed("/good.mkv", 1);
    assert.equal(loader.getThumbnailUrl("/good.mkv", 1), null);
});
