import { test } from "node:test";
import assert from "node:assert/strict";
import { computeLayout, LAYOUTS, INTERACTIVE_PARTS, MAX_VERTICAL_OVERFLOW } from "./layout.js";

const near = (actual, expected, message, tolerance = 1e-6) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, `${message}: ${actual} is not ${expected}`);

const IPHONE_13_PORTRAIT = { top: 47, right: 0, bottom: 34, left: 0 };
const IPHONE_13_LANDSCAPE = { top: 0, right: 47, bottom: 21, left: 47 };

// The device rows of the layout table: viewport, DPR, input, and the layout and tile it must get.
const DEVICE_ROWS = [
  { name: "laptop 1366 × 768 in a window", width: 1366, height: 638, dpr: 1, input: "keyboard", kind: LAYOUTS.THREE_COLUMNS, tile: 64, fog: 32 },
  { name: "laptop 1366 × 768 full screen", width: 1366, height: 768, dpr: 1, input: "keyboard", kind: LAYOUTS.TWO_COLUMNS, tile: 64, fog: 62 },
  { name: "laptop 1920 × 1080 at 125 % in a window", width: 1536, height: 734, dpr: 1.25, input: "mouse", kind: LAYOUTS.TWO_COLUMNS, tile: 51.2, fog: 51.2 },
  { name: "laptop 1920 × 1080 at 125 % full screen", width: 1536, height: 864, dpr: 1.25, input: "mouse", kind: LAYOUTS.TWO_COLUMNS, tile: 76.8, fog: 52.4 },
  { name: "Steam Deck full screen", width: 1280, height: 800, dpr: 1, input: "gamepad", kind: LAYOUTS.TWO_COLUMNS, tile: 64, fog: 64 },
  { name: "desktop 1440 × 900", width: 1440, height: 900, dpr: 1, input: "keyboard", kind: LAYOUTS.TWO_COLUMNS, tile: 64, fog: 64 },
  { name: "smallest landscape", width: 692, height: 384, dpr: 1, input: "keyboard", kind: LAYOUTS.TWO_COLUMNS, tile: 32, fog: 16 },
  { name: "iPhone SE upright", width: 375, height: 667, dpr: 2, input: "touch", safeArea: { top: 20 }, kind: LAYOUTS.COMPACT_PORTRAIT, tile: 32, fog: 32 },
  { name: "iPhone SE turned", width: 667, height: 375, dpr: 2, input: "touch", kind: LAYOUTS.PHONE_LANDSCAPE, tile: 32, fog: 32 },
  { name: "iPhone 13 upright", width: 390, height: 844, dpr: 3, input: "touch", safeArea: IPHONE_13_PORTRAIT, kind: LAYOUTS.PORTRAIT, tile: 32, fog: 32 },
  { name: "iPhone 13 turned", width: 844, height: 390, dpr: 3, input: "touch", safeArea: IPHONE_13_LANDSCAPE, kind: LAYOUTS.PHONE_LANDSCAPE, tile: 32, fog: 32 },
  { name: "Galaxy S24 upright", width: 360, height: 780, dpr: 3, input: "touch", kind: LAYOUTS.PORTRAIT_SCALED, tile: 32, fog: 32 },
  { name: "Galaxy S24 turned", width: 780, height: 360, dpr: 3, input: "touch", kind: LAYOUTS.PHONE_LANDSCAPE, tile: 32, fog: 32 },
  { name: "iPad Air 11 upright", width: 820, height: 1180, dpr: 2, input: "touch", kind: LAYOUTS.TABLET_PORTRAIT, tile: 64, fog: 64 },
  { name: "iPad Air 11 turned", width: 1180, height: 820, dpr: 2, input: "touch", kind: LAYOUTS.TABLET_LANDSCAPE, tile: 64, fog: 64 },
  { name: "touch landscape 1440 × 900", width: 1440, height: 900, dpr: 1, input: "touch", kind: LAYOUTS.TOUCH_LANDSCAPE, tile: 64, fog: 64 },
];

for (const row of DEVICE_ROWS) {
  test(`${row.name}: ${row.kind}, tile ${row.tile}`, () => {
    const layout = computeLayout(row);
    assert.equal(layout.kind, row.kind);
    near(layout.tile.css, row.tile, "tile");
    near(layout.fog.width, row.fog, "fog");
    assert.ok(layout.overflow.total <= MAX_VERTICAL_OVERFLOW + 1e-6, `overflow ${layout.overflow.total}`);
  });
}

test("1366 × 638: the play area is 1 px past the top and 1 px past the bottom", () => {
  const layout = computeLayout({ width: 1366, height: 638, dpr: 1 });
  assert.deepEqual(layout.rects.play, { x: 313, y: -1, w: 640, h: 640 });
  assert.deepEqual(layout.overflow, { top: 1, bottom: 1, total: 2 });
});

test("two columns: 340 px side column as tall as the play area, the gap and the legend; legend 640 px at tile 64", () => {
  const { rects } = computeLayout({ width: 1440, height: 900, dpr: 1 });
  const [side] = rects.sideColumns;
  assert.equal(side.w, 340);
  assert.equal(side.h, 704 + 12 + 56);
  assert.equal(side.x - (rects.play.x + rects.play.w), 32);
  assert.equal(rects.legend.w, 640);
  assert.equal(rects.legend.x, rects.view.x - 32);
});

test("three columns: 200 px left and 300 px right columns", () => {
  const { rects } = computeLayout({ width: 1366, height: 638, dpr: 1 });
  assert.deepEqual(rects.sideColumns.map((c) => c.w), [200, 300]);
  assert.equal(rects.title.x, rects.sideColumns[0].x);
  assert.equal(rects.health.x, rects.sideColumns[1].x);
});

test("692 × 384 is the smallest landscape that works", () => {
  assert.notEqual(computeLayout({ width: 692, height: 384, dpr: 1 }).kind, LAYOUTS.NOT_SUPPORTED);
  assert.equal(computeLayout({ width: 691, height: 384, dpr: 1 }).kind, LAYOUTS.NOT_SUPPORTED);
  assert.equal(computeLayout({ width: 692, height: 383, dpr: 1 }).kind, LAYOUTS.NOT_SUPPORTED);
});

test("Galaxy S24 upright: portrait scaled to 0.92, play area 352 of 360 px", () => {
  const layout = computeLayout({ width: 360, height: 780, dpr: 3, input: "touch" });
  near(layout.scale, 0.92, "scale", 0.005);
  near(layout.rects.play.w, 352, "play area");
  near(layout.rects.play.x, 4, "play area left");
});

test("touch sizes: walk pad and Attack per layout", () => {
  const sizes = (width, height, dpr, safeArea) => {
    const { rects } = computeLayout({ width, height, dpr, input: "touch", safeArea });
    return [rects.walkPad.w, rects.attack.w];
  };
  assert.deepEqual(sizes(1440, 900, 1), [172, 172]);
  assert.deepEqual(sizes(1180, 820, 2), [172, 172]);
  assert.deepEqual(sizes(820, 1180, 2), [172, 172]);
  assert.deepEqual(sizes(390, 844, 3, IPHONE_13_PORTRAIT), [160, 160]);
  assert.deepEqual(sizes(375, 667, 2), [132, 132]);
  assert.deepEqual(sizes(667, 375, 2), [124, 124]);
});

test("phone portrait: health and weapon block of its own between the title and the inventory", () => {
  for (const safeArea of [{}, IPHONE_13_PORTRAIT]) {
    const { rects } = computeLayout({ width: 390, height: 844, dpr: 3, input: "touch", safeArea });
    assert.ok(rects.health, "health block");
    assert.equal(rects.health.w, rects.inventory.w);
    assert.ok(rects.health.y >= rects.title.y + rects.title.h);
    assert.ok(rects.inventory.y >= rects.health.y + rects.health.h);
  }
});

test("phone portrait: the item prompt line is above the walk hint, and both lines are as high as the Map and Journal buttons", () => {
  for (const safeArea of [{}, IPHONE_13_PORTRAIT]) {
    const { rects } = computeLayout({ width: 390, height: 844, dpr: 3, input: "touch", safeArea });
    const { itemPrompt, walkHint, mapButton, journalButton } = rects;
    assert.equal(itemPrompt.y, mapButton.y);
    assert.equal(itemPrompt.y + itemPrompt.h, walkHint.y);
    assert.equal(walkHint.y + walkHint.h, mapButton.y + mapButton.h);
    assert.equal(journalButton.y, mapButton.y);
    assert.equal(itemPrompt.x, walkHint.x);
    assert.ok(itemPrompt.x + itemPrompt.w < mapButton.x);
  }
});

test("iPad Air 11 turned: side columns 206 px", () => {
  const { rects } = computeLayout({ width: 1180, height: 820, dpr: 2, input: "touch" });
  assert.deepEqual(rects.sideColumns.map((c) => c.w), [206, 206]);
});

test("phone landscape: 3 item columns from a 170 px column, else 2", () => {
  assert.equal(computeLayout({ width: 667, height: 375, dpr: 2, input: "touch" }).inventoryColumns, 2);
  assert.equal(computeLayout({ width: 780, height: 360, dpr: 3, input: "touch" }).inventoryColumns, 3);
  assert.equal(
    computeLayout({ width: 844, height: 390, dpr: 3, input: "touch", safeArea: IPHONE_13_LANDSCAPE }).inventoryColumns,
    3,
  );
});

test("browser zoom with DPR 1.1 gives a whole multiple of 32 device px", () => {
  for (const [width, height] of [[1366, 638], [1241, 580], [1745, 818]]) {
    const layout = computeLayout({ width, height, dpr: 1.1 });
    assert.notEqual(layout.kind, LAYOUTS.NOT_SUPPORTED);
    assert.equal(layout.tile.device % 32, 0);
    near(layout.tile.css * 1.1, layout.tile.device, "tile in device px");
    near(layout.rects.view.x * 1.1, Math.round(layout.rects.view.x * 1.1), "view starts on a device px");
  }
});

test("the layout chooses the tile again when the DPR changes", () => {
  assert.equal(computeLayout({ width: 1536, height: 864, dpr: 1.25 }).tile.device, 96);
  assert.equal(computeLayout({ width: 1536, height: 864, dpr: 1 }).tile.device, 64);
});

test("fog: the fade is the outer 0.55 tile; a narrower ring cuts the full-strength part first", () => {
  const full = computeLayout({ width: 1440, height: 900, dpr: 1 }).fog;
  near(full.fade, 0.55 * 64, "fade");
  near(full.solid, 64 - 0.55 * 64, "solid");
  const half = computeLayout({ width: 1366, height: 638, dpr: 1 }).fog;
  near(half.fade, 32, "fade");
  near(half.solid, 0, "solid");
});

test("keyboard portrait below 390 × 844 is not supported; touch gets a portrait layout", () => {
  assert.equal(computeLayout({ width: 375, height: 667, dpr: 2, input: "keyboard" }).kind, LAYOUTS.NOT_SUPPORTED);
  assert.equal(computeLayout({ width: 390, height: 844, dpr: 3, input: "gamepad" }).kind, LAYOUTS.PORTRAIT);
});

test("Options popup: bottom sheet on small screens, centered on big screens", () => {
  assert.equal(computeLayout({ width: 390, height: 844, dpr: 3, input: "touch" }).optionsPopup, "sheet");
  assert.equal(computeLayout({ width: 1440, height: 900, dpr: 1 }).optionsPopup, "centered");
});

const inside = (r, box) =>
  r.x >= box.x - 1e-6 && r.y >= box.y - 1e-6 && r.x + r.w <= box.x + box.w + 1e-6 && r.y + r.h <= box.y + box.h + 1e-6;
const overlaps = (a, b) => a.x < b.x + b.w - 1e-6 && b.x < a.x + a.w - 1e-6 && a.y < b.y + b.h - 1e-6 && b.y < a.y + a.h - 1e-6;

// All parts except the play area: the corner buttons of the desktop layouts are on its fog.
const BLOCK_PARTS = ["title", "health", "inventory", "itemPrompt", "legend", "walkHint", "walkPad", "attack", "mapButton", "journalButton"];

test("every supported layout keeps its rules on many viewports", () => {
  const sizes = [];
  for (let width = 320; width <= 3840; width += 97) for (let height = 320; height <= 2160; height += 89) sizes.push([width, height]);
  const safeAreas = [{}, IPHONE_13_PORTRAIT, IPHONE_13_LANDSCAPE];
  let checked = 0;
  for (const [width, height] of sizes)
    for (const dpr of [1, 1.1, 1.25, 1.5, 2, 3])
      for (const input of ["keyboard", "touch"])
        for (const safeArea of safeAreas) {
          const layout = computeLayout({ width, height, dpr, input, safeArea });
          if (layout.kind === LAYOUTS.NOT_SUPPORTED) continue;
          checked++;
          const where = `${width} × ${height} DPR ${dpr} ${input} ${JSON.stringify(safeArea)} ${layout.kind}`;
          const { tile, fog, rects, overflow } = layout;
          assert.equal(tile.device % 32, 0, where);
          assert.ok(fog.width >= tile.css / 2 - 1e-6 && fog.width <= tile.css + 1e-6, `fog ${where}`);
          assert.ok(overflow.total <= MAX_VERTICAL_OVERFLOW + 1e-6, `overflow ${where}`);
          // Snapping the view to a device px can move the outer edge of the fog by less than 1 device px.
          const devicePx = 1 / dpr + 1e-6;
          assert.ok(rects.play.x >= -devicePx && rects.play.x + rects.play.w <= width + devicePx, `horizontal ${where}`);
          const s = { top: 0, right: 0, bottom: 0, left: 0, ...safeArea };
          const box = { x: s.left, y: s.top, w: width - s.left - s.right, h: height - s.top - s.bottom };
          for (const name of INTERACTIVE_PARTS) {
            const r = rects[name];
            if (!r) continue;
            assert.ok(r.w > 0 && r.h > 0, `${name} is empty: ${where}`);
            assert.ok(inside(r, box), `${name} outside the safe area: ${where} ${JSON.stringify(r)}`);
            if (name !== "view") assert.ok(!overlaps(r, rects.view), `${name} covers the view: ${where}`);
          }
          const blocks = BLOCK_PARTS.filter((name) => rects[name]);
          for (const [i, a] of blocks.entries())
            for (const b of blocks.slice(i + 1)) assert.ok(!overlaps(rects[a], rects[b]), `${a} and ${b} overlap: ${where}`);
        }
  assert.ok(checked > 1000, `only ${checked} layouts checked`);
});
