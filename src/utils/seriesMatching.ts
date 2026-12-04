export type ParsedMediaIdentity = {
    path: string;
    fileName: string;
    title: string;
    seriesTitle: string;
    seriesKey: string;
    season: number | null;
    episode: number | null;
    part: number | null;
    isStandaloneNumber: boolean;
};

export type RelatedMediaCandidate = {
    path: string;
    title?: string;
};

export type RelatedMediaCue = "Previous episode" | "Playing now" | "Next episode" | null;

export type RelatedMediaMatch = RelatedMediaCandidate & {
    cue: RelatedMediaCue;
    season: number | null;
    episode: number | null;
    part: number | null;
};

type EpisodeMarker = {
    season: number | null;
    episode: number | null;
    part: number | null;
    index: number;
    length: number;
};

const BARE_EPISODE_MAX = 999;
const SEASON_EPISODE_PATTERNS: RegExp[] = [
    /s(?:eason)?[\s._-]*(\d{1,2})[\s._-]*e(?:p|pisode)?[\s._-]*(\d{1,4})/i,
    /season[\s._-]*(\d{1,2})[\s._-]*(?:episode|ep)[\s._-]*(\d{1,4})/i,
];
const SEASON_DASH_EPISODE_PATTERN = /s(\d{1,2})[\s._-]+(\d{1,4})(?![\d])/i;
const CROSS_EPISODE_PATTERN = /(?:^|[\s._\-[(])(\d{1,2})x(\d{1,4})(?=$|[\s._\-\])])/i;
const CJK_SEASON_PATTERN = /第\s*(\d{1,2})\s*季/;
const CJK_EPISODE_PATTERN = /第\s*(\d{1,4})\s*[话話集回]/;
const PREFIXED_EPISODE_PATTERN =
    /(?:^|[\s._\-[(])(?:episode|ep|e)[\s._-]*(\d{1,4})(?=$|[\s._\-\])])/i;
const DASH_EPISODE_PATTERN = /\s[-–—]\s*(\d{1,4})(?:v\d)?(?=$|[\s._\-\])])/i;
const BRACKET_EPISODE_PATTERN = /[[(](\d{1,3})[\])]/;
const PART_PATTERN = /\b(?:part|pt|disc|disk|cd)[\s._-]*(\d{1,2})\b/i;
const CRC_HASH_PATTERN = /\b[a-f0-9]{8}\b/gi;
const CODEC_TOKEN_PATTERN =
    /\b(?:480p|576p|720p|1080p|1440p|2160p|4320p|4k|8k|uhd|x264|x265|h\.?264|h\.?265|hevc|avc|vp9|av1|10bit|8bit|12bit|web[-_. ]?dl|webrip|bluray|blu[-_. ]?ray|bdrip|brrip|hdtv|dvdrip|remux|proper|repack)\b/gi;
const CODEC_NUMBERS = new Set([264, 265, 480, 576, 720, 1080, 1440, 2160, 4320]);
const FOLDER_SEPARATOR_PATTERN = /[/\\]+/;

const stripExtension = (value: string) => {
    const dotIndex = value.lastIndexOf(".");
    if (dotIndex <= 0) return value;
    return value.slice(0, dotIndex);
};

export const getMediaFileName = (path: string): string => {
    const withoutQuery = path.trim().split(/[?#]/, 1)[0] ?? path.trim();
    const segments = withoutQuery.split(FOLDER_SEPARATOR_PATTERN).filter(Boolean);
    return segments[segments.length - 1] ?? withoutQuery;
};

export const getMediaFolderName = (path: string): string => {
    const withoutQuery = path.trim().split(/[?#]/, 1)[0] ?? path.trim();
    const trimmed = withoutQuery.replace(/[/\\]+$/, "");
    const segments = trimmed.split(FOLDER_SEPARATOR_PATTERN).filter(Boolean);
    if (segments.length < 2) return "";
    return segments[segments.length - 2] ?? "";
};

/** Removes release tags, codec tokens and CRC suffixes so titles stay comparable. */
export const sanitizeMediaTags = (value: string): string =>
    value
        .replace(/\[[^\]]*\]/g, " ")
        .replace(/\([^)]*\)/g, " ")
        .replace(/\{[^}]*\}/g, " ")
        .replace(CRC_HASH_PATTERN, " ")
        .replace(CODEC_TOKEN_PATTERN, " ")
        .replace(/[._]+/g, " ")
        .replace(/[-–—]+/g, " ")
        .replace(/\s+/g, " ")
        .trim();

export const normalizeSeriesKey = (value: string): string =>
    sanitizeMediaTags(value)
        .toLowerCase()
        .replace(/[^\p{L}\p{N}]+/gu, " ")
        .trim();

const isPlausibleBareEpisode = (value: number) =>
    Number.isInteger(value) && value > 0 && value <= BARE_EPISODE_MAX;

const findEpisodeMarker = (name: string): EpisodeMarker | null => {
    for (const pattern of SEASON_EPISODE_PATTERNS) {
        const match = pattern.exec(name);
        if (!match || match.index === undefined) continue;
        const season = Number(match[1]);
        const episode = Number(match[2]);
        if (!Number.isFinite(season) || !Number.isFinite(episode)) continue;
        return { season, episode, part: null, index: match.index, length: match[0].length };
    }

    const seasonDash = SEASON_DASH_EPISODE_PATTERN.exec(name);
    if (seasonDash && seasonDash.index !== undefined) {
        const episode = Number(seasonDash[2]);
        if (isPlausibleBareEpisode(episode)) {
            return {
                season: Number(seasonDash[1]),
                episode,
                part: null,
                index: seasonDash.index,
                length: seasonDash[0].length,
            };
        }
    }

    const cross = CROSS_EPISODE_PATTERN.exec(name);
    if (cross && cross.index !== undefined) {
        const episode = Number(cross[2]);
        if (isPlausibleBareEpisode(episode)) {
            return {
                season: Number(cross[1]),
                episode,
                part: null,
                index: cross.index,
                length: cross[0].length,
            };
        }
    }

    const cjk = CJK_EPISODE_PATTERN.exec(name);
    if (cjk && cjk.index !== undefined) {
        const episode = Number(cjk[1]);
        if (isPlausibleBareEpisode(episode)) {
            const cjkSeason = CJK_SEASON_PATTERN.exec(name);
            return {
                season: cjkSeason ? Number(cjkSeason[1]) : null,
                episode,
                part: null,
                index: cjk.index,
                length: cjk[0].length,
            };
        }
    }

    const prefixed = PREFIXED_EPISODE_PATTERN.exec(name);
    if (prefixed && prefixed.index !== undefined) {
        const episode = Number(prefixed[1]);
        if (isPlausibleBareEpisode(episode)) {
            return { season: null, episode, part: null, index: prefixed.index, length: prefixed[0].length };
        }
    }

    const dashed = DASH_EPISODE_PATTERN.exec(name);
    if (dashed && dashed.index !== undefined) {
        const episode = Number(dashed[1]);
        if (isPlausibleBareEpisode(episode)) {
            return { season: null, episode, part: null, index: dashed.index, length: dashed[0].length };
        }
    }

    const bracketed = BRACKET_EPISODE_PATTERN.exec(name);
    if (bracketed && bracketed.index !== undefined) {
        const episode = Number(bracketed[1]);
        if (isPlausibleBareEpisode(episode) && !CODEC_NUMBERS.has(episode)) {
            return { season: null, episode, part: null, index: bracketed.index, length: bracketed[0].length };
        }
    }

    return null;
};

const findPartMarker = (name: string): EpisodeMarker | null => {
    const match = PART_PATTERN.exec(name);
    if (!match || match.index === undefined) return null;
    return {
        season: null,
        episode: null,
        part: Number(match[1]),
        index: match.index,
        length: match[0].length,
    };
};

const normalizeDisplayTitle = (value: string): string => {
    const sanitized = sanitizeMediaTags(value);
    return sanitized.replace(/\s+/g, " ").trim();
};

export const parseMediaIdentity = (
    candidate: RelatedMediaCandidate,
    folderName?: string,
): ParsedMediaIdentity => {
    const fileName = getMediaFileName(candidate.path);
    const stem = stripExtension(fileName).trim();
    const parsedTitle = candidate.title?.trim() || "";
    const displayTitle = parsedTitle || stem;
    const folder = folderName?.trim() || getMediaFolderName(candidate.path);
    const nameCandidates = [stem, parsedTitle].filter(Boolean);

    let marker: EpisodeMarker | null = null;
    let sourceName = "";
    for (const name of nameCandidates) {
        marker = findEpisodeMarker(name);
        if (marker) {
            sourceName = name;
            break;
        }
    }

    const partMarker = findPartMarker(stem) ?? findPartMarker(parsedTitle);
    const part = marker?.part ?? partMarker?.part ?? null;

    if (!marker && partMarker) {
        return {
            path: candidate.path,
            fileName,
            title: displayTitle,
            seriesTitle: normalizeDisplayTitle(stem.slice(0, partMarker.index)),
            seriesKey: normalizeSeriesKey(stem.slice(0, partMarker.index)),
            season: null,
            episode: null,
            part,
            isStandaloneNumber: false,
        };
    }

    if (!marker) {
        const isStandaloneNumber = /^\d{1,4}$/.test(stem) || /^(?:episode|ep)[\s._-]*\d{1,4}$/i.test(stem);
        const seriesSource = isStandaloneNumber ? folder : stem;
        return {
            path: candidate.path,
            fileName,
            title: displayTitle,
            seriesTitle: normalizeDisplayTitle(seriesSource),
            seriesKey: normalizeSeriesKey(seriesSource),
            season: null,
            episode: isStandaloneNumber ? Number(stem.replace(/[^\d]/g, "")) || null : null,
            part,
            isStandaloneNumber,
        };
    }

    const leading = sourceName.slice(0, marker.index);
    const trailing = sourceName.slice(marker.index + marker.length);
    const seriesSource = normalizeSeriesKey(leading) ? leading : trailing || folder;

    return {
        path: candidate.path,
        fileName,
        title: displayTitle,
        seriesTitle: normalizeDisplayTitle(seriesSource),
        seriesKey: normalizeSeriesKey(seriesSource),
        season: marker.season,
        episode: marker.episode,
        part,
        isStandaloneNumber: /^\d{1,4}$/.test(stem),
    };
};

const tokenize = (key: string) => key.split(" ").filter(Boolean);

export const seriesKeysMatch = (left: string, right: string): boolean => {
    if (!left || !right) return false;
    if (left === right) return true;
    if (left.startsWith(`${right} `) || right.startsWith(`${left} `)) return true;
    const leftTokens = tokenize(left);
    const rightTokens = tokenize(right);
    if (leftTokens.length < 2 || rightTokens.length < 2) return false;
    const rightSet = new Set(rightTokens);
    const shared = leftTokens.filter((token) => rightSet.has(token)).length;
    return shared / Math.max(leftTokens.length, rightTokens.length) >= 0.8;
};

const isSameItemPath = (left: string, right: string) =>
    left.trim() === right.trim();

const sortKeyFor = (identity: ParsedMediaIdentity) => [
    identity.season ?? 0,
    identity.episode ?? identity.part ?? 0,
    normalizeSeriesKey(identity.title),
];

const compareIdentities = (left: ParsedMediaIdentity, right: ParsedMediaIdentity) => {
    const leftKey = sortKeyFor(left);
    const rightKey = sortKeyFor(right);
    for (let index = 0; index < leftKey.length; index += 1) {
        const leftValue = leftKey[index];
        const rightValue = rightKey[index];
        if (leftValue === rightValue) continue;
        if (typeof leftValue === "number" && typeof rightValue === "number") {
            return leftValue - rightValue;
        }
        return String(leftValue).localeCompare(String(rightValue), undefined, {
            numeric: true,
            sensitivity: "base",
        });
    }
    return 0;
};

const isSequenced = (identity: ParsedMediaIdentity) =>
    identity.episode !== null || identity.part !== null;

/**
 * Finds the playable videos that belong to the same series/season/part sequence
 * as the currently playing video. Unrelated videos sharing the folder are dropped.
 */
export const findRelatedMedia = (
    current: RelatedMediaCandidate,
    candidates: RelatedMediaCandidate[],
    options: { folderName?: string } = {},
): RelatedMediaMatch[] => {
    if (!current.path.trim()) return [];
    const folderName = options.folderName?.trim() || getMediaFolderName(current.path);
    const currentIdentity = parseMediaIdentity(current, folderName);
    if (!currentIdentity.seriesKey) return [];

    const identities: ParsedMediaIdentity[] = [];
    candidates.forEach((candidate) => {
        if (!candidate.path.trim()) return;
        identities.push(parseMediaIdentity(candidate, folderName));
    });
    if (!identities.some((identity) => isSameItemPath(identity.path, current.path))) {
        identities.push(currentIdentity);
    }

    const related = identities.filter((identity) => {
        if (isSameItemPath(identity.path, current.path)) return true;
        if (!identity.seriesKey) return false;
        if (!seriesKeysMatch(currentIdentity.seriesKey, identity.seriesKey)) return false;
        if (!isSequenced(currentIdentity) || !isSequenced(identity)) return false;
        return true;
    });

    related.sort(compareIdentities);

    return related.map((identity) => {
        const isCurrent = isSameItemPath(identity.path, current.path);
        const index = related.indexOf(identity);
        const currentIndex = related.findIndex((item) =>
            isSameItemPath(item.path, current.path),
        );
        let cue: RelatedMediaCue = null;
        if (isCurrent) {
            cue = "Playing now";
        } else if (currentIndex >= 0) {
            cue = index < currentIndex ? "Previous episode" : "Next episode";
        }
        return {
            path: identity.path,
            title: identity.title,
            cue,
            season: identity.season,
            episode: identity.episode,
            part: identity.part,
        };
    });
};
