import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { svgMarkupToDataUrl } from "../src/utils/qrSvgDataUrl.ts";

const rootDir = path.resolve(import.meta.dirname, "..");

test("svgMarkupToDataUrl accepts safe SVG markup and blocks active script payloads", () => {
    const valid = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0h10v10H0z"/></svg>';
    const encoded = svgMarkupToDataUrl(valid);
    assert.ok(encoded.startsWith("data:image/svg+xml;charset=utf-8,"));
    assert.equal(decodeURIComponent(encoded.split(",")[1] ?? ""), valid);

    assert.equal(svgMarkupToDataUrl(""), "");
    assert.equal(svgMarkupToDataUrl("<div>not svg</div>"), "");
    assert.equal(
        svgMarkupToDataUrl('<svg><script>alert(1)</script></svg>'),
        "",
    );
    assert.equal(
        svgMarkupToDataUrl('<svg onload="alert(1)"><rect width="1" height="1"/></svg>'),
        "",
    );
    assert.equal(
        svgMarkupToDataUrl('<svg><foreignObject><body></body></foreignObject></svg>'),
        "",
    );
    assert.equal(
        svgMarkupToDataUrl('<svg><a href="javascript:alert(1)"></a></svg>'),
        "",
    );
});

test("svgMarkupToDataUrl accepts the XML-declared SVG produced by the QR renderer", () => {
    const qrSvg =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
        '<svg xmlns="http://www.w3.org/2000/svg" version="1.1" width="220" height="220" viewBox="0 0 220 220" shape-rendering="crispEdges">' +
        '<path d="M0 0h220v220H0z" fill="#ffffff"/>' +
        '<path fill="#15151b" d="M4 4h7v7h-7z"/></svg>';
    const encoded = svgMarkupToDataUrl(qrSvg);
    assert.ok(encoded.startsWith("data:image/svg+xml;charset=utf-8,"));
    const decoded = decodeURIComponent(encoded.split(",")[1] ?? "");
    assert.ok(decoded.startsWith("<svg"));
    assert.ok(decoded.endsWith("</svg>"));
    assert.equal(decoded.includes("<?xml"), false);
    assert.ok(decoded.includes('fill="#15151b"'));

    assert.equal(
        svgMarkupToDataUrl('<?xml version="1.0"?><svg><script>alert(1)</script></svg>'),
        "",
    );
});

test("security regressions remain enforced across frontend templates and Tauri config", () => {
    const qrDialog = fs.readFileSync(
        path.join(rootDir, "src/components/RemoteControlQrDialog.vue"),
        "utf8",
    );
    assert.equal(qrDialog.includes("v-html"), false);
    assert.ok(qrDialog.includes("svgMarkupToDataUrl"));

    const tauriConfig = JSON.parse(
        fs.readFileSync(path.join(rootDir, "src-tauri/tauri.conf.json"), "utf8"),
    ) as { app?: { security?: { csp?: string | null } } };
    const csp = tauriConfig.app?.security?.csp;
    assert.equal(typeof csp, "string");
    assert.ok(csp && csp.includes("default-src 'self'"));
    assert.ok(csp && csp.includes("object-src 'none'"));

    const subtitlesRs = fs.readFileSync(
        path.join(rootDir, "src-tauri/src/online_subtitles.rs"),
        "utf8",
    );
    assert.equal(subtitlesRs.includes("XicSbb1oRkv5A7ZIaHRacIYrSZwsuYUF"), false);
});
