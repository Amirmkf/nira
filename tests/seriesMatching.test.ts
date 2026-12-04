import assert from "node:assert/strict";
import test from "node:test";
import {
    findRelatedMedia,
    parseMediaIdentity,
    sanitizeMediaTags,
    seriesKeysMatch,
} from "../src/utils/seriesMatching.ts";

const episodesOf = (path: string, folderName?: string) => {
    const identity = parseMediaIdentity({ path }, folderName);
    return { season: identity.season, episode: identity.episode };
};

test("parseMediaIdentity reads standard TV naming", () => {
    assert.deepEqual(
        episodesOf("/shows/Show.S01E02.1080p.WEB-DL.x265-GROUP.mkv"),
        { season: 1, episode: 2 },
    );
    const identity = parseMediaIdentity({
        path: "/shows/Show.S01E02.1080p.WEB-DL.x265-GROUP.mkv",
    });
    assert.equal(identity.seriesKey, "show");
});

test("parseMediaIdentity reads season/episode variants", () => {
    assert.deepEqual(episodesOf("/shows/Show 1x05.mkv"), { season: 1, episode: 5 });
    assert.deepEqual(episodesOf("/shows/Show S1 - 05.mkv"), { season: 1, episode: 5 });
    assert.deepEqual(episodesOf("/shows/Show Season 2 Episode 7.mkv"), {
        season: 2,
        episode: 7,
    });
});

test("parseMediaIdentity reads anime and CJK episode markers through release tags", () => {
    const anime = parseMediaIdentity({
        path: "/anime/[SubsPlease] Show Name - 05 [1080p][A1B2C3D4].mkv",
    });
    assert.equal(anime.episode, 5);
    assert.equal(anime.seriesKey, "show name");

    assert.equal(episodesOf("/anime/Show Name [05].mkv").episode, 5);
    assert.equal(episodesOf("/anime/Show Name Ep 05.mkv").episode, 5);
    assert.equal(episodesOf("/anime/Show Name E05.mkv").episode, 5);

    const cjk = parseMediaIdentity({ path: "/anime/进击的巨人 第05话.mkv" });
    assert.equal(cjk.episode, 5);
    assert.equal(cjk.seriesKey, "进击的巨人");
});

test("parseMediaIdentity ignores years and codec numbers", () => {
    assert.equal(episodesOf("/movies/Show.2024.1080p.WEB-DL.mkv").episode, null);
    assert.equal(episodesOf("/movies/Movie.264.mkv").episode, null);
    assert.equal(episodesOf("/movies/Movie [264].mkv").episode, null);
    assert.equal(episodesOf("/movies/Movie [1080].mkv").episode, null);
    assert.equal(episodesOf("/movies/Movie - 1080.mkv").episode, null);
});

test("parseMediaIdentity treats numbered files as episodes inside a series folder", () => {
    const first = parseMediaIdentity({ path: "/series/Series Name/01.mkv" });
    assert.equal(first.episode, 1);
    assert.equal(first.seriesKey, "series name");
    assert.equal(first.isStandaloneNumber, true);

    const named = parseMediaIdentity({ path: "/series/Series Name/Episode 3.mp4" });
    assert.equal(named.episode, 3);
    assert.equal(named.seriesKey, "series name");
});

test("sanitizeMediaTags strips release groups, codecs and CRC hashes", () => {
    const cleaned = sanitizeMediaTags("[SubsPlease] Show Name - 05 [1080p][A1B2C3D4]");
    assert.doesNotMatch(cleaned, /SubsPlease/);
    assert.doesNotMatch(cleaned, /1080p/);
    assert.doesNotMatch(cleaned, /A1B2C3D4/);
    assert.match(cleaned, /Show Name/);
});

test("seriesKeysMatch accepts equal, prefixed and high-overlap titles", () => {
    assert.equal(seriesKeysMatch("the office", "the office"), true);
    assert.equal(seriesKeysMatch("attack on titan", "attack on titan final season"), true);
    assert.equal(seriesKeysMatch("the office us", "the office"), true);
    assert.equal(seriesKeysMatch("show", "other show"), false);
    assert.equal(seriesKeysMatch("", "show"), false);
});

test("findRelatedMedia links episodes and labels previous/current/next", () => {
    const current = { path: "/shows/Show - 05.mkv" };
    const candidates = [
        { path: "/shows/Show - 10.mkv" },
        { path: "/shows/Show - 02.mkv" },
        { path: "/shows/Show - 05.mkv" },
        { path: "/shows/Show - 07.mkv" },
    ];
    const related = findRelatedMedia(current, candidates);
    assert.deepEqual(
        related.map((item) => [item.episode, item.cue]),
        [
            [2, "Previous episode"],
            [5, "Playing now"],
            [7, "Next episode"],
            [10, "Next episode"],
        ],
    );
});

test("findRelatedMedia filters unrelated videos in mixed download folders", () => {
    const related = findRelatedMedia({ path: "/downloads/Show - 05.mkv" }, [
        { path: "/downloads/Other Show - 03.mkv" },
        { path: "/downloads/Show - 04.mkv" },
        { path: "/downloads/Standalone Concert.mkv" },
        { path: "/downloads/Show - 06.mkv" },
    ]);
    assert.deepEqual(
        related.map((item) => item.path),
        ["/downloads/Show - 04.mkv", "/downloads/Show - 05.mkv", "/downloads/Show - 06.mkv"],
    );
});

test("findRelatedMedia orders by season before episode", () => {
    const related = findRelatedMedia({ path: "/shows/Show.S02E01.mkv" }, [
        { path: "/shows/Show.S01E10.mkv" },
        { path: "/shows/Show.S02E01.mkv" },
        { path: "/shows/Show.S01E02.mkv" },
    ]);
    assert.deepEqual(
        related.map((item) => [item.season, item.episode]),
        [
            [1, 2],
            [1, 10],
            [2, 1],
        ],
    );
});

test("findRelatedMedia groups multi-part movies", () => {
    const related = findRelatedMedia({ path: "/movies/Movie - Part 1.mkv" }, [
        { path: "/movies/Movie - Part 1.mkv" },
        { path: "/movies/Movie - Part 2.mkv" },
        { path: "/movies/Unrelated Film.mkv" },
    ]);
    assert.deepEqual(
        related.map((item) => [item.part, item.cue]),
        [
            [1, "Playing now"],
            [2, "Next episode"],
        ],
    );
});

test("findRelatedMedia groups numbered files inside a series folder", () => {
    const related = findRelatedMedia(
        { path: "/series/Series Name/02.mkv" },
        [
            { path: "/series/Series Name/01.mkv" },
            { path: "/series/Series Name/02.mkv" },
            { path: "/series/Series Name/03.mkv" },
        ],
        { folderName: "Series Name" },
    );
    assert.deepEqual(
        related.map((item) => [item.episode, item.cue]),
        [
            [1, "Previous episode"],
            [2, "Playing now"],
            [3, "Next episode"],
        ],
    );
});

test("findRelatedMedia returns only the current item for a standalone video", () => {
    const related = findRelatedMedia({ path: "/movies/Standalone Film.mkv" }, [
        { path: "/movies/Standalone Film.mkv" },
        { path: "/movies/Another Film.mkv" },
    ]);
    assert.deepEqual(related.map((item) => item.cue), ["Playing now"]);
});
