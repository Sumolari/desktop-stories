// The pure parts of the Options screen, so that the node tests can check them: the steps of
// the speed slider, the change of one chord in a binding, the capture of a key or a gamepad
// control, and the route of a key while a screen is open.

/**
 * The game speed of the core is the interval of the game timer: 96 to 185 ms, default 140
 * ms, and the + and − keys change it by 10 ms (`MIN_TICK_LENGTH`, `MAX_TICK_LENGTH`,
 * `DEFAULT_TICK_LENGTH` in crates/da-engine/src/state.rs, `SPEED_STEP` in
 * crates/da-frontend/src/lib.rs). From the default, the keys reach 11 intervals: 185, 180,
 * 170 … 100 and 96 ms. The slider has one marked step for each, shown as 0 to 100.
 */
export const SPEED = Object.freeze({ steps: 11, fastest: 96, slowest: 185, base: 190, step: 10 });

const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** The timer interval (ms) of the speed step `step` (0 slowest to 10 fastest). */
export function speedTick(step) {
  const index = clamp(Math.round(step), 0, SPEED.steps - 1);
  return clamp(SPEED.base - SPEED.step * index, SPEED.fastest, SPEED.slowest);
}

/** The speed step (0 to 10) nearest to the timer interval `tick` (ms). */
export function speedStep(tick) {
  let best = 0;
  for (let step = 1; step < SPEED.steps; step++) {
    if (Math.abs(speedTick(step) - tick) < Math.abs(speedTick(best) - tick)) best = step;
  }
  return best;
}

/** The number that the speed slider shows for a step: 0 to 100. */
export const speedShown = (step) => (step * 100) / (SPEED.steps - 1);

/**
 * The chord symbols of an action after the player gives it `symbol` for the device `device`
 * ("keyboard" or "gamepad"). The new chord replaces the first chord of that device (the
 * chord that the prompts show); the other chords stay, in their order.
 * `chords` is `[{ symbol, device }]`.
 */
export function replaceChord(chords, device, symbol) {
  const symbols = chords.map((chord) => chord.symbol);
  const index = chords.findIndex((chord) => chord.device === device);
  if (index < 0) symbols.push(symbol);
  else symbols[index] = symbol;
  return symbols.filter((other, at) => other !== symbol || at === symbols.indexOf(symbol));
}

const MODIFIERS = new Set(["ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight"]);

/**
 * One step of the capture of a key. `held` is the modifier key that is down with no other
 * key after it, or null. `event` is `{ type, code, ctrlKey, shiftKey }` of a key event.
 * Gives `{ held, result }`: `result` is null (wait), "cancel" (Esc), or `{ code, ctrl,
 * shift }` for `core.keyChord`. A Shift or Ctrl key alone is a chord when it goes up with
 * no other key; with another key it is the modifier of that key.
 */
export function captureKey(held, event) {
  const { type, code } = event;
  if (type === "keydown") {
    if (code === "Escape") return { held: null, result: "cancel" };
    if (MODIFIERS.has(code)) return { held: code, result: null };
    return { held: null, result: { code, ctrl: Boolean(event.ctrlKey), shift: Boolean(event.shiftKey) } };
  }
  if (type === "keyup" && code === held) return { held: null, result: { code, ctrl: false, shift: false } };
  return { held, result: null };
}

/** A stick counts as pushed past this part of its range (as detect.js STICK_THRESHOLD). */
export const STICK_PUSH = 0.5;
const STICKS = [
  ["left", 0, 1],
  ["right", 2, 3],
];

function stickDirection(x, y) {
  if (Math.max(Math.abs(x), Math.abs(y)) < STICK_PUSH) return null;
  if (Math.abs(x) > Math.abs(y)) return x < 0 ? "left" : "right";
  return y < 0 ? "up" : "down";
}

/**
 * The gamepad control that went from rest to a press between two polls of one gamepad
 * with the standard mapping: `{ button }` (its index), `{ stick, direction }`, or null.
 * `before` and `now` are `{ buttons: [booleans], axes: [numbers] }`.
 */
export function newGamepadControl(before, now) {
  const button = now.buttons.findIndex((pressed, index) => pressed && !before.buttons[index]);
  if (button >= 0) return { button };
  for (const [stick, x, y] of STICKS) {
    const direction = stickDirection(now.axes[x] ?? 0, now.axes[y] ?? 0);
    const was = stickDirection(before.axes[x] ?? 0, before.axes[y] ?? 0);
    if (direction && !was) return { stick, direction };
  }
  return null;
}

/** The chord symbol of a stick control of `newGamepadControl`. */
export const stickSymbol = ({ stick, direction }) => `stick/${stick}/${direction}`;

/** The actions that share a chord with each action: `Map(action → Set(actions))`. */
export function conflictsByAction(conflicts) {
  const result = new Map();
  const add = (action, other) => {
    if (!result.has(action)) result.set(action, new Set());
    result.get(action).add(other);
  };
  for (const { first, second } of conflicts) {
    add(first, second);
    add(second, first);
  }
  return result;
}

/** The text of an action for the player: its description with a capital first letter. */
export const actionLabel = (description) =>
  description ? description[0].toUpperCase() + description.slice(1) : "";

export const KEY_ROUTES = Object.freeze({
  /** The top screen used the key: the game does not get it. */
  SCREEN: "screen",
  /** Esc that the top screen did not use: it closes the top screen. */
  CLOSE_TOP: "close-top",
  /** No screen is open, or the screen does not use the key: the game gets it. */
  GAME: "game",
});

/**
 * Where a key down goes in the new UI. With no screen open, the game gets each key; then
 * the core does the Esc order of the new UI (a selected item goes back first, else the
 * action "options" opens Options). While a screen is open, the top screen gets the key
 * first (`screenUsed`); Esc that it did not use closes it.
 */
export function keyRoute({ screenOpen, screenUsed, code }) {
  if (!screenOpen) return KEY_ROUTES.GAME;
  if (screenUsed) return KEY_ROUTES.SCREEN;
  return code === "Escape" ? KEY_ROUTES.CLOSE_TOP : KEY_ROUTES.GAME;
}
