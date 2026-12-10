import { test } from "node:test";
import assert from "node:assert/strict";
import { computeLayout, LAYOUTS } from "./layout.js";
import {
  clientToGame,
  gameToStage,
  healthState,
  inventoryMode,
  placeBubble,
  PLAY_AREA_PIXELS,
  scrollFromLines,
  scrollToShow,
  splitCaps,
  tileSide,
} from "./hud-geometry.js";

test("full health: level 1 with 1 point is 100 %, green rest, yellow damage", () => {
  const state = healthState(1, 1);
  assert.equal(state.percent, 100);
  assert.equal(state.rest, "#00FF00");
  assert.equal(state.damage, "#FFFF00");
  assert.equal(state.damageFraction, 0.01);
});

test("each level moves the meter colors one step: green, yellow, red, black", () => {
  assert.deepEqual([2, 3].map((level) => healthState(level, 50).rest), ["#FFFF00", "#FF0000"]);
  assert.equal(healthState(3, 50).damage, "#000000");
  assert.equal(healthState(2, 50).percent, 50);
  assert.equal(healthState(3, 100).percent, 0);
});

test("health levels out of range stay on the nearest level", () => {
  assert.equal(healthState(0, 10).rest, "#00FF00");
  assert.equal(healthState(9, 10).rest, "#FF0000");
  assert.equal(healthState(1, 0).percent, 100);
});

test("inventory mode by layout kind", () => {
  assert.deepEqual(inventoryMode({ kind: LAYOUTS.TWO_COLUMNS }), { named: true, columns: 1, row: false });
  assert.deepEqual(inventoryMode({ kind: LAYOUTS.TABLET_PORTRAIT }), { named: true, columns: 3, row: false });
  assert.deepEqual(inventoryMode({ kind: LAYOUTS.PHONE_LANDSCAPE, inventoryColumns: 3 }), {
    named: false,
    columns: 3,
    row: false,
  });
  assert.equal(inventoryMode({ kind: LAYOUTS.PORTRAIT }).row, true);
  assert.equal(inventoryMode({ kind: LAYOUTS.COMPACT_PORTRAIT }).row, true);
});

test("phone landscape layouts give the inventory mode their columns", () => {
  const layout = computeLayout({ width: 844, height: 390, dpr: 3, input: "touch" });
  assert.equal(layout.kind, LAYOUTS.PHONE_LANDSCAPE);
  assert.equal(inventoryMode(layout).columns, layout.inventoryColumns);
});

test("icon tiles fill the width with equal gaps", () => {
  assert.equal(tileSide(160, 3, 8), 48);
  assert.equal(tileSide(100, 2, 8), 46);
});

test("scrollToShow moves the least to show an item", () => {
  assert.equal(scrollToShow(0, 52, 200, 0), 0);
  assert.equal(scrollToShow(240, 52, 200, 0), 92);
  assert.equal(scrollToShow(60, 52, 200, 120), 60);
  assert.equal(scrollToShow(130, 52, 200, 100), 100);
});

test("clientToGame maps the clear view to play-area pixels", () => {
  const play = { x: 100, y: 50, w: 352, h: 352 };
  const view = { x: 132, y: 82, w: 288, h: 288 };
  const box = { left: 100, top: 50, width: 352, height: 352 };
  assert.deepEqual(clientToGame(132, 82, box, play, view), { x: 0, y: 0 });
  assert.deepEqual(clientToGame(419.9, 369.9, box, play, view), { x: 287, y: 287 });
  assert.equal(clientToGame(120, 200, box, play, view), null);
  assert.equal(clientToGame(420, 200, box, play, view), null);
});

test("clientToGame works at tile 64 and with a scaled stage", () => {
  const play = { x: 0, y: 0, w: 640, h: 640 };
  const view = { x: 32, y: 32, w: 576, h: 576 };
  const scaled = { left: 10, top: 10, width: 320, height: 320 };
  assert.deepEqual(clientToGame(10 + 16 + 144, 10 + 16 + 144, scaled, play, view), { x: 144, y: 144 });
});

test("gameToStage is the inverse of clientToGame", () => {
  const view = { x: 132, y: 82, w: 576, h: 576 };
  const point = gameToStage(100, 200, view);
  assert.deepEqual(point, { x: 332, y: 482 });
  const play = { x: 100, y: 50, w: 640, h: 640 };
  const box = { left: 100, top: 50, width: 640, height: 640 };
  assert.deepEqual(clientToGame(point.x, point.y, box, play, view), { x: 100, y: 200 });
  assert.equal(PLAY_AREA_PIXELS, 288);
});

test("the bubble goes above the anchor when it fits, else under it", () => {
  const bounds = { x: 0, y: 0, w: 400, h: 400 };
  const common = { size: { w: 200, h: 100 }, bounds, chevron: 20, tipInset: 16, tipFromLeft: 50 };
  const above = placeBubble({ ...common, anchor: { x: 200, y: 300 } });
  assert.deepEqual(above, { left: 150, top: 180, below: false, tipX: 50 });
  const below = placeBubble({ ...common, anchor: { x: 200, y: 60 } });
  assert.equal(below.below, true);
  assert.equal(below.top, 80);
});

test("the bubble stays in the bounds and its tip stays on the anchor", () => {
  const common = { size: { w: 200, h: 100 }, bounds: { x: 0, y: 0, w: 400, h: 400 }, chevron: 20, tipInset: 16, tipFromLeft: 50 };
  const right = placeBubble({ ...common, anchor: { x: 395, y: 300 } });
  assert.equal(right.left, 200);
  assert.equal(right.tipX, 184);
  const left = placeBubble({ ...common, anchor: { x: 5, y: 300 } });
  assert.equal(left.left, 0);
  assert.equal(left.tipX, 16);
});

test("splitCaps marks whole words of 3 or more capitals", () => {
  assert.deepEqual(splitCaps("¡Bienvenido a LUCASIO, señor Jones! OK ÁGUILA"), [
    { text: "¡Bienvenido a ", caps: false },
    { text: "LUCASIO", caps: true },
    { text: ", señor Jones! OK ", caps: false },
    { text: "ÁGUILA", caps: true },
  ]);
  assert.deepEqual(splitCaps("ABCdef"), [{ text: "ABCdef", caps: false }]);
  assert.deepEqual(splitCaps(""), []);
});

test("scrollFromLines maps the core lines to the box scroll", () => {
  assert.equal(scrollFromLines(0, 4, 120), 0);
  assert.equal(scrollFromLines(2, 4, 120), 60);
  assert.equal(scrollFromLines(9, 4, 120), 120);
  assert.equal(scrollFromLines(3, 0, 120), 0);
});
