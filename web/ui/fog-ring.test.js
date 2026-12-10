import { test } from "node:test";
import assert from "node:assert/strict";
import { computeLayout, GAME_TILE, VIEW_TILES } from "./layout.js";
import { canvasGeometry } from "./geometry.js";
import { bands, blockGrid, fadeLengths, fogMasks, hash01, lateFade, outsideView, ringRegions } from "./fog/math.js";

const near = (actual, expected, message) =>
  assert.ok(Math.abs(actual - expected) < 1e-9, `${message}: ${actual} is not ${expected}`);

test("late fade: 0 at the border, 35 % at 30/55 of the fade, full at the end of the fade", () => {
  near(lateFade(0, 55), 0, "border");
  near(lateFade(30, 55), 0.35, "knee");
  near(lateFade(55, 55), 1, "end");
  near(lateFade(80, 55), 1, "inner part");
  assert.ok(lateFade(10, 55) < lateFade(20, 55) && lateFade(40, 55) < lateFade(50, 55));
});

test("hash01 is in [0, 1) and gives the same number for the same inputs", () => {
  for (let i = 0; i < 1000; i += 1) {
    const value = hash01(i, -i * 3, 7);
    assert.ok(value >= 0 && value < 1);
    assert.equal(value, hash01(i, -i * 3, 7));
  }
});

// The crop of the ring by the layout: the canvas covers the fog width of the layout, and the
// fade covers 0.55 tile, or the whole ring when it is narrower.
const CROP_ROWS = [
  { width: 1440, height: 900, dpr: 1, input: "keyboard", block: 2, ring: 64, fade: 0.55 * 64 },
  { width: 1366, height: 638, dpr: 1, input: "keyboard", block: 2, ring: 32, fade: 32 },
  { width: 390, height: 844, dpr: 3, input: "touch", safeArea: { top: 47, bottom: 34 }, block: 3, ring: 96, fade: 0.55 * 96 },
];

for (const row of CROP_ROWS) {
  test(`crop of the ring at ${row.width} × ${row.height}, DPR ${row.dpr}`, () => {
    const layout = computeLayout(row);
    const geometry = canvasGeometry(layout.rects.play, layout.rects.view, row.dpr);
    assert.equal(layout.tile.devicePxPerGamePx, row.block);
    const tile = GAME_TILE * row.block;
    const view = { ...geometry.viewInCanvas, size: VIEW_TILES * tile };
    const ring = bands(geometry.device.w, geometry.device.h, view);
    for (const side of ["left", "top", "right", "bottom"]) {
      assert.ok(Math.abs(ring[side] - row.ring) <= 1, `${side} ring ${ring[side]} is not ${row.ring}`);
      assert.ok(ring[side] >= tile / 2 - 1, `${side}: less than half a tile`);
    }
    const fade = fadeLengths(ring, tile);
    for (const side of ["left", "top", "right", "bottom"]) {
      assert.ok(Math.abs(fade[side] - row.fade) <= 1, `${side} fade ${fade[side]} is not ${row.fade}`);
    }
  });
}

function sampleMasks(ring = 64, block = 2) {
  const tile = GAME_TILE * block;
  const view = { x: ring, y: ring, size: VIEW_TILES * tile };
  const width = view.size + 2 * ring;
  return { width, view, tile, ring, block, ...fogMasks({ width, height: width, view, block, tile }) };
}

test("blockGrid: one block for each game pixel, on the grid of the view", () => {
  const exact = blockGrid({ width: 704, height: 704, view: { x: 64, y: 64 }, block: 2 });
  assert.deepEqual(exact, { x: 0, y: 0, viewColumn: 32, viewRow: 32, columns: 352, rows: 352 });
  // A ring of 50 device px at 3 device px per game px: the first block is cut by the canvas.
  const cut = blockGrid({ width: 50 + 864 + 50, height: 50 + 864 + 50, view: { x: 50, y: 50 }, block: 3 });
  assert.deepEqual(cut, { x: -1, y: -1, viewColumn: 17, viewRow: 17, columns: 322, rows: 322 });
});

test("fog masks: nothing in the view, nothing at the outer border, full next to the view", () => {
  const { fog, color, grid } = sampleMasks();
  const at = (mask, column, row) => mask[row * grid.columns + column];
  const last = grid.columns - 1;
  for (let i = grid.viewColumn; i < grid.viewColumn + 288; i += 1) {
    assert.equal(at(fog, i, grid.viewRow + 5), 0);
    assert.equal(at(color, i, grid.viewRow + 5), 0);
    assert.equal(at(fog, i, 0), 0, "outer border, top");
    assert.equal(at(fog, 0, i), 0, "outer border, left");
    assert.equal(at(fog, last, i), 0, "outer border, right");
    assert.equal(at(fog, i, last), 0, "outer border, bottom");
    assert.equal(at(fog, i, grid.viewRow - 1), 255, "next to the view, top");
    assert.equal(at(fog, grid.viewColumn - 1, i), 255, "next to the view, left");
  }
  let colored = 0;
  for (let i = grid.viewColumn; i < grid.viewColumn + 288; i += 1) colored += at(color, i, grid.viewRow - 1) ? 1 : 0;
  assert.ok(colored / 288 > 0.85, `color next to the view: ${colored / 288}`);
});

test("fog masks: blocks drop out more toward the outer border, and the masks do not change", () => {
  const { fog, color, grid } = sampleMasks();
  const kept = (row) => {
    let count = 0;
    for (let column = grid.viewColumn; column < grid.viewColumn + 288; column += 1) {
      count += fog[row * grid.columns + column] === 255 ? 1 : 0;
    }
    return count / 288;
  };
  assert.ok(kept(2) < kept(7) && kept(7) < kept(15), `${kept(2)} ${kept(7)} ${kept(15)}`);
  const again = sampleMasks();
  assert.deepEqual(again.fog, fog);
  assert.deepEqual(again.color, color);
  for (let i = 0; i < color.length; i += 1) if (color[i]) assert.equal(fog[i], 255, "color only where fog is");
});

test("fog masks: a ring of half a tile is all fade", () => {
  const { fog, grid } = sampleMasks(32);
  let full = 0;
  for (let column = grid.viewColumn; column < grid.viewColumn + 288; column += 1) {
    full += fog[(grid.viewRow - 1) * grid.columns + column] === 255 ? 1 : 0;
  }
  assert.ok(full / 288 > 0.6, "the row next to the view is mostly fog");
  for (let column = 0; column < grid.columns; column += 1) assert.equal(fog[column], 0);
});

test("outsideView: the parts of a rectangle around the view", () => {
  const view = { x: 10, y: 10, size: 20 };
  const parts = outsideView({ x: 0, y: 0, w: 40, h: 40 }, view);
  assert.equal(parts.reduce((sum, r) => sum + r.w * r.h, 0), 40 * 40 - 20 * 20);
  assert.deepEqual(outsideView({ x: 0, y: 0, w: 40, h: 8 }, view), [{ x: 0, y: 0, w: 40, h: 8 }]);
  assert.deepEqual(outsideView({ x: 12, y: 12, w: 5, h: 5 }, view), []);
});

test("ringRegions: walls and black bars cut the fog at the zone border; next zones have a line", () => {
  // The view at 64, 64 of the canvas, 2 device px per game px: the ring picture is at 0, 0.
  const zone = {
    left: 20, top: 32, right: 400, bottom: 320,
    edge_up: "wall", edge_down: "closed", edge_left: "next-zone", edge_right: "zone-continues",
  };
  const regions = ringRegions({ zone, ring: { x: 0, y: 0 }, block: 2, width: 704, height: 704 });
  assert.deepEqual(regions.fog, { x: 0, y: 64, w: 704, h: 640 - 64 });
  assert.deepEqual(regions.walls, [{ side: "top", rect: { x: 0, y: 0, w: 704, h: 64 }, border: 64 }]);
  assert.deepEqual(regions.closed, [{ side: "bottom", rect: { x: 0, y: 640, w: 704, h: 64 }, border: 640 }]);
  assert.deepEqual(regions.lines, [{ side: "left", border: 40 }]);
});
