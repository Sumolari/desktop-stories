// Tests of the pure helpers of the input layer (web/ui/input/). Run: node --test web/ui/*.test.js

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  createInputTracker,
  gamepadActive,
  INPUTS,
  MOUSE_MOVE_DISTANCE,
  pointerInput,
} from "./input/detect.js";
import { gamepadFamily, PAD_FAMILIES, vendorProduct } from "./input/gamepad-ids.js";
import { directionParts, padDirection, walkAction } from "./input/pad-math.js";
import { playAreaPixel } from "./input/play-point.js";
import { legendItems } from "./input/prompts.js";
import { gamepadGlyph, keyCap } from "./input/symbols.js";

test("a pointer event gives touch for a finger, else mouse", () => {
  assert.equal(pointerInput("touch"), INPUTS.TOUCH);
  assert.equal(pointerInput("mouse"), INPUTS.MOUSE);
  assert.equal(pointerInput("pen"), INPUTS.MOUSE);
});

test("a gamepad is active with a button down or a stick past the threshold", () => {
  assert.equal(gamepadActive([0, 0, 0], [0.1, -0.2]), false);
  assert.equal(gamepadActive([0, 1], []), true);
  assert.equal(gamepadActive([{ pressed: false }, { pressed: true }], []), true);
  assert.equal(gamepadActive([], [0, -0.8]), true);
  assert.equal(gamepadActive([], [0.5]), false);
});

test("the last used device wins, and the tracker tells only of changes", () => {
  const changes = [];
  const tracker = createInputTracker(INPUTS.KEYBOARD, (kind, detail) => changes.push([kind, detail.gamepadId]));
  assert.equal(tracker.use(INPUTS.KEYBOARD), false);
  assert.equal(tracker.use(INPUTS.TOUCH), true);
  assert.equal(tracker.use(INPUTS.GAMEPAD, { gamepadId: "pad 1" }), true);
  assert.equal(tracker.use(INPUTS.GAMEPAD, { gamepadId: "pad 1" }), false);
  assert.equal(tracker.use(INPUTS.GAMEPAD, { gamepadId: "pad 2" }), true, "another pad changes the symbols");
  assert.equal(tracker.use(INPUTS.KEYBOARD), true);
  assert.deepEqual(changes, [
    ["touch", ""],
    ["gamepad", "pad 1"],
    ["gamepad", "pad 2"],
    ["keyboard", "pad 2"],
  ]);
});

test("small mouse moves add up before the mouse wins", () => {
  const tracker = createInputTracker(INPUTS.KEYBOARD);
  assert.equal(tracker.mouseMove(MOUSE_MOVE_DISTANCE / 2 - 1, 0), false);
  assert.equal(tracker.kind, INPUTS.KEYBOARD);
  assert.equal(tracker.mouseMove(0, MOUSE_MOVE_DISTANCE / 2 + 1), true);
  assert.equal(tracker.kind, INPUTS.MOUSE);
  tracker.use(INPUTS.KEYBOARD);
  assert.equal(tracker.mouseMove(1, 0), false, "the distance starts again after another device");
});

test("gamepad ids of Chromium and Firefox give vendor and product", () => {
  assert.deepEqual(vendorProduct("DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)"), {
    vendor: "054c",
    product: "0ce6",
  });
  assert.deepEqual(vendorProduct("54c-5c4-Wireless Controller"), { vendor: "054c", product: "05c4" });
  assert.deepEqual(vendorProduct("Xbox 360 Controller (XInput STANDARD GAMEPAD)"), { vendor: null, product: null });
});

test("gamepad ids map to symbol sets", () => {
  const cases = [
    ["Xbox 360 Controller (XInput STANDARD GAMEPAD)", PAD_FAMILIES.XBOX],
    ["Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)", PAD_FAMILIES.XBOX],
    ["DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)", PAD_FAMILIES.DUALSENSE],
    ["054c-0df2-DualSense Edge Wireless Controller", PAD_FAMILIES.DUALSENSE],
    ["Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 09cc)", PAD_FAMILIES.DUALSHOCK],
    ["Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)", PAD_FAMILIES.NINTENDO],
    ["Joy-Con L+R", PAD_FAMILIES.NINTENDO],
    ["Steam Deck (STANDARD GAMEPAD Vendor: 28de Product: 1205)", PAD_FAMILIES.STEAM_DECK],
    ["28de-1142-Steam Controller", PAD_FAMILIES.STEAM_CONTROLLER],
    ["USB Gamepad (STANDARD GAMEPAD Vendor: 0079 Product: 0011)", PAD_FAMILIES.GENERIC],
    ["", PAD_FAMILIES.GENERIC],
  ];
  for (const [id, family] of cases) assert.equal(gamepadFamily(id), family, id);
});

test("the walk pad gives 4 straight and 4 narrow diagonal directions", () => {
  const size = 160;
  const at = (degrees, radius = 60) => {
    const radians = (degrees * Math.PI) / 180;
    return padDirection(radius * Math.cos(radians), radius * Math.sin(radians), size);
  };
  assert.equal(at(0), "right");
  assert.equal(at(90), "down");
  assert.equal(at(180), "left");
  assert.equal(at(270), "up");
  assert.equal(at(-90), "up");
  assert.equal(at(45), "down-right");
  assert.equal(at(135), "down-left");
  assert.equal(at(225), "up-left");
  assert.equal(at(315), "up-right");
  assert.equal(at(45 + 14), "down-right", "inside the diagonal band");
  assert.equal(at(45 + 16), "down", "past the band: the nearer straight direction");
  assert.equal(at(45 - 16), "right");
  assert.equal(at(315 + 20), "right");
  assert.equal(at(0, 5), null, "the center does not walk");
  assert.equal(at(0, 500), "right", "a finger out of the pad keeps its direction");
});

test("direction parts and walk action names", () => {
  assert.deepEqual(directionParts("up-left"), ["up", "left"]);
  assert.deepEqual(directionParts("down"), ["down"]);
  assert.deepEqual(directionParts(null), []);
  assert.equal(walkAction("down-right"), "walk-down-right");
});

test("a pointer position goes to a play-area pixel, also with a scaled stage", () => {
  const play = { x: 0, y: 0, w: 640, h: 640 };
  const view = { x: 32, y: 32, w: 576, h: 576 };
  const box = { left: 100, top: 50, width: 640, height: 640 };
  assert.deepEqual(playAreaPixel(100 + 32, 50 + 32, box, play, view), { x: 0, y: 0 });
  assert.deepEqual(playAreaPixel(100 + 32 + 575, 50 + 32 + 288, box, play, view), { x: 287, y: 144 });
  assert.deepEqual(playAreaPixel(100, 50, box, play, view), { x: 0, y: 0 }, "the fog goes to the edge");
  assert.deepEqual(playAreaPixel(100 + 640, 50 + 640, box, play, view), { x: 287, y: 287 });
  const half = { left: 100, top: 50, width: 320, height: 320 };
  assert.deepEqual(playAreaPixel(100 + 16 + 144, 50 + 16, half, play, view), { x: 144, y: 0 });
});

const chord = (symbol, ...caps) => ({ symbol, caps });
const BINDINGS = [
  { action: "walk-up", keyboardPrompt: chord("key/KeyW", "W"), gamepadPrompt: chord("stick/left/up", "Left stick ↑") },
  { action: "walk-down", keyboardPrompt: chord("key/KeyS", "S"), gamepadPrompt: null },
  { action: "walk-left", keyboardPrompt: chord("key/KeyA", "A"), gamepadPrompt: null },
  { action: "walk-right", keyboardPrompt: chord("key/KeyD", "D"), gamepadPrompt: null },
  { action: "action", keyboardPrompt: chord("key/KeyE", "E"), gamepadPrompt: chord("gamepad/south", "A") },
  { action: "attack", keyboardPrompt: chord("key/Space", "Space"), gamepadPrompt: chord("gamepad/west", "X") },
  { action: "push", keyboardPrompt: chord("key/ShiftLeft", "⇧"), gamepadPrompt: chord("gamepad/east", "B") },
];

test("the legend has Walk, Talk, Attack and Push for keyboard and gamepad", () => {
  const texts = (items) => items.map((item) => item.text);
  assert.deepEqual(texts(legendItems(INPUTS.KEYBOARD, BINDINGS)), ["Walk", "Talk, use", "Attack", "Push"]);
  assert.deepEqual(texts(legendItems(INPUTS.GAMEPAD, BINDINGS, PAD_FAMILIES.XBOX)), ["Walk", "Talk, use", "Attack", "Push"]);
  assert.deepEqual(texts(legendItems(INPUTS.MOUSE, [])), ["Hold: walk toward the pointer", "Attack"]);
  assert.deepEqual(legendItems(INPUTS.TOUCH, BINDINGS), []);
  const walk = legendItems(INPUTS.KEYBOARD, BINDINGS)[0].html;
  assert.ok(walk.indexOf(">W<") < walk.indexOf(">A<") && walk.indexOf(">A<") < walk.indexOf(">S<"), "W A S D order");
});

test("key caps: macOS symbols are line icons, names are text", () => {
  assert.match(keyCap("⇧"), /<svg[^>]*aria-label="⇧"/);
  assert.match(keyCap("Shift"), />Shift</);
  assert.match(keyCap("<"), />&lt;</);
});

test("gamepad glyphs follow the family: Nintendo puts B at the bottom", () => {
  assert.match(gamepadGlyph("gamepad/south", PAD_FAMILIES.XBOX), />A</);
  assert.match(gamepadGlyph("gamepad/south", PAD_FAMILIES.NINTENDO), />B</);
  assert.match(gamepadGlyph("gamepad/south", PAD_FAMILIES.DUALSENSE), />✕</);
  assert.match(gamepadGlyph("gamepad/south", PAD_FAMILIES.GENERIC), /Bottom button/);
  assert.match(gamepadGlyph("gamepad/back", PAD_FAMILIES.DUALSENSE), /aria-label="Create"/);
  assert.match(gamepadGlyph("gamepad/back", PAD_FAMILIES.DUALSHOCK), />SHARE</);
  assert.match(gamepadGlyph("gamepad/right-trigger", PAD_FAMILIES.NINTENDO), />ZR</);
  assert.match(gamepadGlyph("stick/left/up", PAD_FAMILIES.XBOX), /Left stick/);
  assert.equal(gamepadGlyph("key/KeyW", PAD_FAMILIES.XBOX), null);
});

// Tap to walk (input/tap.js) and the route of a press (input/route.js).
import { TAP_MAX_DISTANCE, TAP_MAX_MS, inTapDistance, isTap } from "./input/tap.js";
import { PRESS_ROUTES, pressRoute } from "./input/route.js";

test("a short touch that stays in place is a tap", () => {
  const down = { clientX: 100, clientY: 100, time: 1000 };
  const at = (dx, dy, dt) => ({ clientX: 100 + dx, clientY: 100 + dy, time: 1000 + dt });
  assert.equal(isTap(down, at(0, 0, 120)), true);
  assert.equal(isTap(down, at(6, 8, TAP_MAX_MS)), true, "10 px and 250 ms are the limits");
  assert.equal(isTap(down, at(0, 0, TAP_MAX_MS + 1)), false, "a hold");
  assert.equal(isTap(down, at(TAP_MAX_DISTANCE + 1, 0, 50)), false, "a drag");
  assert.equal(isTap(down, at(0, 0, -1)), false);
  assert.equal(inTapDistance(down, at(0, TAP_MAX_DISTANCE, 0)), true);
});

test("a press goes to the item, the tap walk or the core", () => {
  const press = (changes) => ({
    button: 0,
    pointerType: "touch",
    selected: false,
    text: false,
    context: "game",
    ...changes,
  });
  assert.equal(pressRoute(press({})), PRESS_ROUTES.TAP);
  assert.equal(pressRoute(press({ pointerType: "mouse" })), PRESS_ROUTES.CORE, "a mouse click keeps the hold walk");
  assert.equal(pressRoute(press({ pointerType: "pen" })), PRESS_ROUTES.CORE);
  assert.equal(pressRoute(press({ button: 2, pointerType: "mouse" })), PRESS_ROUTES.CORE);
  assert.equal(pressRoute(press({ selected: true })), PRESS_ROUTES.USE_ITEM);
  assert.equal(pressRoute(press({ selected: true, pointerType: "mouse" })), PRESS_ROUTES.USE_ITEM);
  assert.equal(pressRoute(press({ selected: true, button: 2, pointerType: "mouse" })), PRESS_ROUTES.DESELECT);
  assert.equal(pressRoute(press({ text: true })), PRESS_ROUTES.CORE, "a tap continues a text");
  assert.equal(pressRoute(press({ context: "text" })), PRESS_ROUTES.CORE);
  assert.equal(pressRoute(press({ selected: true, text: true })), PRESS_ROUTES.CORE, "the text first");
  assert.equal(
    pressRoute(press({ selected: true, context: "text", pointerType: "mouse" })),
    PRESS_ROUTES.CORE,
  );
  assert.equal(pressRoute(press({ context: "journal" })), PRESS_ROUTES.CORE);
});
