const DISALLOWED_SVG_PATTERN =
    /<\s*(?:script|foreignObject)\b|javascript:|vbscript:|data\s*:\s*text\/html|\bon[a-z]+\s*=/i;
const XML_DECLARATION_PATTERN = /^<\?xml\b[^>]*\?>/i;

export function svgMarkupToDataUrl(svg: string): string {
    const trimmed = svg.trim().replace(XML_DECLARATION_PATTERN, "").trim();
    if (!trimmed) return "";

    const lower = trimmed.toLowerCase();
    if (!lower.startsWith("<svg") || !lower.endsWith("</svg>")) {
        return "";
    }
    if (DISALLOWED_SVG_PATTERN.test(trimmed)) {
        return "";
    }

    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(trimmed)}`;
}
