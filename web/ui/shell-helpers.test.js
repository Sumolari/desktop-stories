import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile, access } from "node:fs/promises";
import { computeLayout, LAYOUTS, GAME_TILE, VIEW_TILES } from "./layout.js";
import { canvasGeometry, fallbackLayout } from "./geometry.js";
import { keyStyle, KEY_STYLES } from "./keys.js";
import { debugInAddress } from "./debug.js";
import { SMALLEST_LANDSCAPE } from "./too-small.js";
import { FONTS, fontNotices } from "./notices.js";

const web = new URL("../", import.meta.url);
const isWhole = (value) => Math.abs(value - Math.round(value)) < 1e-6;

const ROWS = [
  { width: 1440, height: 900, dpr: 1, input: "keyboard" },
  { width: 1536, height: 734, dpr: 1.25, input: "mouse" },
  { width: 1536, height: 864, dpr: 1.25, input: "mouse" },
  { width: 1366, height: 638, dpr: 1, input: "keyboard" },
  { width: 390, height: 844, dpr: 3, input: "touch", safeArea: { top: 47, bottom: 34 } },
  { width: 360, height: 780, dpr: 3, input: "touch" },
  { width: 1000, height: 700, dpr: 1.1, input: "keyboard" },
];

for (const row of ROWS) {
  test(`canvas of ${row.width} × ${row.height} at DPR ${row.dpr}: whole device pixels, view on a pixel`, () => {
    const layout = computeLayout(row);
    assert.notEqual(layout.kind, LAYOUTS.NOT_SUPPORTED);
    const { play, view } = layout.rects;
    const canvas = canvasGeometry(play, view, row.dpr);
    assert.ok(Number.isInteger(canvas.device.w) && Number.isInteger(canvas.device.h));
    assert.ok(isWhole(canvas.css.x * row.dpr) && isWhole(canvas.css.y * row.dpr), "canvas starts on a device pixel");
    assert.ok(Math.abs(canvas.css.w * row.dpr - canvas.device.w) < 1e-6, "CSS size = device size / DPR");
    assert.ok(canvas.css.x <= play.x + 1e-6 && canvas.css.x + canvas.css.w >= play.x + play.w - 1e-6, "covers the play area");
    assert.ok(Number.isInteger(canvas.viewInCanvas.x) && Number.isInteger(canvas.viewInCanvas.y));
    const viewDevice = VIEW_TILES * GAME_TILE * layout.tile.devicePxPerGamePx;
    assert.ok(canvas.viewInCanvas.x + viewDevice <= canvas.device.w, "the view is in the canvas");
  });
}

test("the smallest landscape has a layout; one pixel less has none", () => {
  const { width, height } = SMALLEST_LANDSCAPE;
  assert.notEqual(computeLayout({ width, height }).kind, LAYOUTS.NOT_SUPPORTED);
  assert.equal(computeLayout({ width: width - 1, height }).kind, LAYOUTS.NOT_SUPPORTED);
  assert.equal(computeLayout({ width, height: height - 5 }).kind, LAYOUTS.NOT_SUPPORTED);
});

test("a window that is too small gets a smaller layout when the player continues", () => {
  const small = { width: 600, height: 340, dpr: 2, input: "keyboard" };
  assert.equal(computeLayout(small).kind, LAYOUTS.NOT_SUPPORTED);
  const result = fallbackLayout(small);
  assert.ok(result);
  assert.ok(result.scale < 1);
  assert.notEqual(result.layout.kind, LAYOUTS.NOT_SUPPORTED);
  assert.ok(result.layout.viewport.width * result.scale <= small.width + 1e-6);
  assert.ok(result.layout.viewport.height * result.scale <= small.height + 1e-6);
  assert.ok(result.layout.tile.css * result.scale < result.layout.tile.css, "the tiles are smaller than in the virtual layout");
});

test("key style D on macOS, B on other systems", () => {
  assert.equal(keyStyle({ platform: "MacIntel" }), KEY_STYLES.MAC);
  assert.equal(keyStyle({ userAgentData: { platform: "macOS" }, platform: "MacIntel" }), "D");
  assert.equal(keyStyle({ platform: "Win32" }), "B");
  assert.equal(keyStyle({ userAgentData: { platform: "Linux" }, platform: "Linux x86_64" }), "B");
  assert.equal(keyStyle({ platform: "iPhone" }), "B");
  assert.equal(keyStyle({}), "B");
});

test("debug mode only with ?debug in the address", () => {
  assert.equal(debugInAddress("?debug"), true);
  assert.equal(debugInAddress("?a=1&debug"), true);
  assert.equal(debugInAddress("?debug=1"), true);
  assert.equal(debugInAddress(""), false);
  assert.equal(debugInAddress("?debugger"), false);
});

test("each bundled font has its file and its OFL license, and style.css loads the file", async () => {
  const css = await readFile(new URL("ui/style.css", web), "utf8");
  const urls = [...css.matchAll(/url\("\.\.\/(fonts\/[^"]+)"\)/g)].map((match) => match[1]);
  assert.equal(urls.length, FONTS.length);
  for (const path of urls) await access(new URL(path, web));
  for (const font of FONTS) {
    const license = await readFile(new URL(font.license, web), "utf8");
    assert.match(license, /SIL Open Font License, Version 1\.1/);
    assert.ok(urls.some((path) => path.startsWith(font.license.replace("OFL.txt", ""))), `${font.name} has a font file`);
  }
});

test("the font notices name each font and hold its license", async () => {
  const text = await fontNotices((path) => readFile(new URL(path, web), "utf8"));
  for (const font of FONTS) assert.ok(text.includes(`font ${font.name}`));
  assert.equal(text.match(/SIL Open Font License, Version 1\.1/g).length >= FONTS.length, true);
});
