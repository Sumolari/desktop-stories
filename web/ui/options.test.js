import { test } from "node:test";
import assert from "node:assert/strict";

import {
  KEY_ROUTES,
  SPEED,
  actionLabel,
  captureKey,
  conflictsByAction,
  keyRoute,
  newGamepadControl,
  replaceChord,
  speedShown,
  speedStep,
  speedTick,
  stickSymbol,
} from "./screens/options/logic.js";

test("the speed slider has 11 marked steps: the 10 ms steps of the + and − keys from 140 ms", () => {
  const ticks = Array.from({ length: SPEED.steps }, (_, step) => speedTick(step));
  assert.deepEqual(ticks, [185, 180, 170, 160, 150, 140, 130, 120, 110, 100, 96]);
  assert.deepEqual(ticks.map(speedStep), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  assert.deepEqual([0, 5, 10].map(speedShown), [0, 50, 100]);
  assert.equal(speedStep(139), 5, "the dialog of the original can give other values");
  assert.equal(speedStep(95), 10, "the profile allows 95 ms");
  assert.equal(speedTick(-3), 185);
  assert.equal(speedTick(42), 96);
});

test("a new chord replaces the first chord of its device and keeps the others", () => {
  const chords = [
    { symbol: "key/ArrowUp", device: "keyboard" },
    { symbol: "key/KeyW", device: "keyboard" },
    { symbol: "stick/left/up", device: "gamepad" },
  ];
  assert.deepEqual(replaceChord(chords, "keyboard", "key/KeyI"), ["key/KeyI", "key/KeyW", "stick/left/up"]);
  assert.deepEqual(replaceChord(chords, "gamepad", "gamepad/dpad-up"), ["key/ArrowUp", "key/KeyW", "gamepad/dpad-up"]);
  assert.deepEqual(replaceChord(chords.slice(0, 2), "gamepad", "gamepad/north"), ["key/ArrowUp", "key/KeyW", "gamepad/north"]);
  assert.deepEqual(replaceChord(chords, "keyboard", "key/KeyW"), ["key/KeyW", "stick/left/up"], "no chord twice");
});

test("the capture of a key: a key gives its chord, Esc stops, Shift alone counts at its release", () => {
  const down = (code, more = {}) => ({ type: "keydown", code, ...more });
  const up = (code) => ({ type: "keyup", code });
  assert.deepEqual(captureKey(null, down("KeyM")), { held: null, result: { code: "KeyM", ctrl: false, shift: false } });
  assert.deepEqual(captureKey(null, down("Escape")), { held: null, result: "cancel" });

  let step = captureKey(null, down("ShiftLeft", { shiftKey: true }));
  assert.deepEqual(step, { held: "ShiftLeft", result: null });
  step = captureKey(step.held, down("KeyW", { shiftKey: true }));
  assert.deepEqual(step.result, { code: "KeyW", ctrl: false, shift: true });

  step = captureKey(null, down("ControlLeft", { ctrlKey: true }));
  step = captureKey(step.held, up("ControlLeft"));
  assert.deepEqual(step.result, { code: "ControlLeft", ctrl: false, shift: false });

  assert.deepEqual(captureKey(null, up("KeyQ")), { held: null, result: null }, "a key up alone does nothing");
});

test("the capture of a gamepad control takes only a new press or a new stick push", () => {
  const rest = { buttons: [false, false, false], axes: [0, 0, 0, 0] };
  assert.deepEqual(newGamepadControl(rest, { ...rest, buttons: [false, true, false] }), { button: 1 });
  const held = { ...rest, buttons: [true, false, false] };
  assert.equal(newGamepadControl(held, held), null, "a button held at the start does not count");
  const pushed = newGamepadControl(rest, { ...rest, axes: [0.1, -0.9, 0, 0] });
  assert.deepEqual(pushed, { stick: "left", direction: "up" });
  assert.equal(stickSymbol(pushed), "stick/left/up");
  assert.deepEqual(newGamepadControl(rest, { ...rest, axes: [0, 0, 0.8, 0.2] }), { stick: "right", direction: "right" });
  assert.equal(newGamepadControl(rest, { ...rest, axes: [0.3, 0.3, 0, 0] }), null);
});

test("conflicts mark both actions, and labels start with a capital", () => {
  const map = conflictsByAction([
    { first: "map", second: "journal" },
    { first: "map", second: "pause" },
  ]);
  assert.deepEqual([...map.get("map")], ["journal", "pause"]);
  assert.deepEqual([...map.get("pause")], ["map"]);
  assert.equal(actionLabel("open the options"), "Open the options");
  assert.equal(actionLabel(""), "");
});

test("key routing: the game gets keys with no screen open; Esc closes a screen that does not use it", () => {
  // No screen: the core does the Esc order (a selected item goes back first, then Options opens).
  assert.equal(keyRoute({ screenOpen: false, screenUsed: false, code: "Escape" }), KEY_ROUTES.GAME);
  assert.equal(keyRoute({ screenOpen: true, screenUsed: true, code: "Escape" }), KEY_ROUTES.SCREEN);
  assert.equal(keyRoute({ screenOpen: true, screenUsed: false, code: "Escape" }), KEY_ROUTES.CLOSE_TOP);
  assert.equal(keyRoute({ screenOpen: true, screenUsed: false, code: "KeyM" }), KEY_ROUTES.GAME);
  assert.equal(keyRoute({ screenOpen: true, screenUsed: true, code: "KeyM" }), KEY_ROUTES.SCREEN);
});
