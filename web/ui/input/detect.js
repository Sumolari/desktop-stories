// Which input the player uses now. The last device that the player used wins: a key, a
// mouse click or a clear mouse move, a touch, or a gamepad button or stick. Pure functions
// and a small state object; input.js connects them to the browser events.

export const INPUTS = Object.freeze({
  KEYBOARD: "keyboard",
  MOUSE: "mouse",
  GAMEPAD: "gamepad",
  TOUCH: "touch",
});

/** A mouse move counts as a use of the mouse only after this distance in CSS px, so a
 * small push of the desk does not change the prompts. */
export const MOUSE_MOVE_DISTANCE = 8;

/** A stick counts as used past this part of its full travel. */
export const STICK_THRESHOLD = 0.5;

/** The input of a pointer event, from `PointerEvent.pointerType`. A pen works as a mouse:
 * it points at one place and has no walk pad. */
export function pointerInput(pointerType) {
  return pointerType === "touch" ? INPUTS.TOUCH : INPUTS.MOUSE;
}

/** Whether a gamepad state shows a use: a button down or a stick past the threshold.
 * `buttons` holds numbers (0 or 1) or W3C `GamepadButton` objects. */
export function gamepadActive(buttons, axes, threshold = STICK_THRESHOLD) {
  const down = (button) => (typeof button === "number" ? button > 0 : button?.pressed === true);
  return Array.from(buttons ?? []).some(down) || Array.from(axes ?? []).some((axis) => Math.abs(axis) > threshold);
}

/**
 * The state of the input choice. `use(kind, detail)` tells of a use of a device;
 * `onChange(kind, detail)` runs when the kind or the gamepad changes. `detail.gamepadId`
 * is the W3C `Gamepad.id` of the gamepad that the player used last.
 */
export function createInputTracker(initial, onChange) {
  let kind = initial;
  let gamepadId = "";
  let mouseDistance = 0;
  return {
    get kind() {
      return kind;
    },
    get gamepadId() {
      return gamepadId;
    },
    use(next, { gamepadId: id } = {}) {
      const padChanged = next === INPUTS.GAMEPAD && id !== undefined && id !== gamepadId;
      if (padChanged) gamepadId = id;
      if (next !== INPUTS.MOUSE) mouseDistance = 0;
      if (next === kind && !padChanged) return false;
      kind = next;
      onChange?.(kind, { gamepadId });
      return true;
    },
    /** A mouse move of (`dx`, `dy`) CSS px. The moves add up until MOUSE_MOVE_DISTANCE. */
    mouseMove(dx, dy) {
      if (kind === INPUTS.MOUSE) return false;
      mouseDistance += Math.hypot(dx, dy);
      if (mouseDistance < MOUSE_MOVE_DISTANCE) return false;
      return this.use(INPUTS.MOUSE);
    },
  };
}
