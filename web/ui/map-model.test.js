import { test } from "node:test";
import assert from "node:assert/strict";

import {
  bubbleInfo,
  cellAt,
  cellRect,
  cellView,
  chordMatches,
  createRepeat,
  fitCellSize,
  mapKey,
  moveFocus,
  padDirection,
  placeBubble,
  placeTitle,
} from "./screens/map/model.js";

const cell = (extra = {}) => ({
  zone: 5,
  kind: 1,
  visited: true,
  terrain: "sand",
  mark: "plain",
  markDone: false,
  markDirection: null,
  locatorTile: null,
  text: null,
  neededItem: null,
  people: [],
  ...extra,
});

/** A map of `side` × `side` cells with a zone at each place of `zones`. */
function mapWith(side, zones) {
  const cells = Array.from({ length: side * side }, (_, index) =>
    zones.includes(index) ? cell() : cell({ zone: null, visited: false, mark: null }),
  );
  return { side, cells, heroCell: zones[0] };
}

test("a cell shows the mark of the core, and no mark when it is not visited", () => {
  assert.deepEqual(cellView(cell({ mark: "puzzle", markDone: true })), {
    zone: true,
    visited: true,
    terrain: "sand",
    symbol: "puzzle",
    filled: true,
    edge: null,
    seal: false,
  });
  const unvisited = cellView(cell({ visited: false, mark: "unvisited" }));
  assert.equal(unvisited.symbol, null);
  assert.equal(unvisited.edge, null);
  assert.deepEqual(cellView(cell({ mark: "edge", markDirection: "right", markDone: false })).edge, {
    side: "right",
    open: false,
  });
  assert.equal(cellView(cell({ mark: "teleport-target" })).filled, true);
  assert.equal(cellView(cell({ zone: null })).zone, false);
});

test("the seal shows on a visited zone that needs an item", () => {
  assert.equal(cellView(cell({ mark: "puzzle", neededItem: 441 })).seal, true);
  assert.equal(cellView(cell({ visited: false, mark: "unvisited", neededItem: 441 })).seal, false);
});

test("the bubble title names the state of the place", () => {
  const title = (extra) => placeTitle(cellView(cell(extra)));
  assert.equal(title({ mark: "town" }), "Start town");
  assert.equal(title({ mark: "plain" }), "Visited place");
  assert.equal(title({ visited: false, mark: "unvisited" }), "Not visited yet");
  assert.equal(title({ mark: "puzzle" }), "Something to do");
  assert.equal(title({ mark: "puzzle", markDone: true }), "Done");
  assert.equal(title({ mark: "edge", markDirection: "up" }), "Blocked way");
  assert.equal(title({ mark: "edge", markDirection: "up", markDone: true }), "Way opened");
  assert.equal(title({ mark: "goal", markDone: true }), "Goal reached");
  assert.equal(title({ mark: "teleporter" }), "Teleporter");
});

test("the bubble keeps the original text, and shows the item in place of its name", () => {
  const plain = bubbleInfo(cell({ mark: "town", text: "Lucasio", people: [790] }), true);
  assert.equal(plain.text, "Lucasio");
  assert.equal(plain.verb, null);
  assert.deepEqual(plain.people, [790]);
  assert.equal(plain.here, true);
  const needs = bubbleInfo(cell({ kind: 16, mark: "puzzle", text: "necesita Máscara Demonio...", neededItem: 441 }));
  assert.equal(needs.verb, "necesita");
  assert.equal(needs.neededItem, 441);
  const unvisited = bubbleInfo(cell({ visited: false, mark: "unvisited", text: "x", people: [790] }));
  assert.equal(unvisited.text, null);
  assert.deepEqual(unvisited.people, []);
  assert.equal(bubbleInfo(cell({ zone: null })), null);
});

test("the key has the open and the done mark of a kind on one row", () => {
  const rows = mapKey();
  const labels = rows.map((row) => row.map((entry) => entry.label));
  assert.deepEqual(labels[1], ["Something to do", "Done"]);
  assert.ok(rows.flat().every((entry) => entry.hero || entry.view.terrain === "neutral"));
  assert.ok(rows.flat().some((entry) => entry.hero));
});

test("the cell size is a whole number that fits the smaller side", () => {
  assert.equal(fitCellSize(805, 640, 10), 64);
  assert.equal(fitCellSize(50, 50, 10), 8);
  assert.equal(cellAt(130, 70, 64, 10), 12);
  assert.equal(cellAt(-1, 5, 64, 10), -1);
  assert.equal(cellAt(640, 5, 64, 10), -1);
  assert.deepEqual(cellRect(12, 64, 10), { x: 128, y: 64, w: 64, h: 64 });
});

test("the selection goes to the nearest zone on that side, and stays at the edge", () => {
  // Zones at (2,2) = 22, (5,2) = 25, (3,4) = 43, (2,7) = 72.
  const map = mapWith(10, [22, 25, 43, 72]);
  assert.equal(moveFocus(map, 22, "right"), 25, "same row first");
  assert.equal(moveFocus(map, 22, "down"), 43, "one step off the line beats five on it");
  assert.equal(moveFocus(map, 43, "down"), 72);
  assert.equal(moveFocus(map, 22, "left"), 22, "no zone on the left");
  assert.equal(moveFocus(map, 22, "up"), 22);
});

test("a chord of the core matches a key event", () => {
  assert.ok(chordMatches("key/KeyW", { code: "KeyW", key: "w" }));
  assert.ok(!chordMatches("key/KeyW", { code: "KeyW", key: "W", shiftKey: true }));
  assert.ok(chordMatches("shift+key/KeyW", { code: "KeyW", key: "W", shiftKey: true }));
  assert.ok(chordMatches("char/m", { code: "Semicolon", key: "M" }));
  assert.ok(!chordMatches("gamepad/south", { code: "KeyA" }));
  assert.ok(!chordMatches(undefined, { code: "KeyA" }));
});

test("the gamepad selects with the D-pad first, then the stick", () => {
  const none = Array(17).fill(false);
  const down = [...none];
  down[13] = true;
  assert.equal(padDirection(down, [0.9, 0]), "down");
  assert.equal(padDirection(none, [0.9, 0.2]), "right");
  assert.equal(padDirection(none, [0.1, -0.7]), "up");
  assert.equal(padDirection(none, [0.3, 0.3]), null);
});

test("a held direction moves once, then again after a delay", () => {
  const repeat = createRepeat(300, 100);
  assert.equal(repeat.step("up", 0), true);
  assert.equal(repeat.step("up", 200), false);
  assert.equal(repeat.step("up", 310), true);
  assert.equal(repeat.step("up", 350), false);
  assert.equal(repeat.step("up", 420), true);
  assert.equal(repeat.step(null, 430), false);
  assert.equal(repeat.step("left", 440), true);
});

test("the bubble goes above the cell, or below it near the top, and stays inside", () => {
  const bounds = { x: 0, y: 0, w: 400, h: 400 };
  const above = placeBubble({ x: 180, y: 200, w: 40, h: 40 }, { w: 200, h: 100 }, bounds, 20);
  assert.equal(above.below, false);
  assert.ok(above.top + 100 + 20 <= 208 + 0.001);
  assert.equal(above.tipX, 100);
  const below = placeBubble({ x: 0, y: 10, w: 40, h: 40 }, { w: 200, h: 100 }, bounds, 20);
  assert.equal(below.below, true);
  assert.equal(below.left, 6);
  assert.equal(below.tipX, 18);
});
