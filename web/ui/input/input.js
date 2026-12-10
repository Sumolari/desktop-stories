// The input layer of the new UI. It does not give keys and gamepad states to the core:
// main.js does that in both views, and in the modern mode the core reads them with its own
// binding table. This module:
// - finds the input that the player uses now (the last device wins), and tells the shell
//   (`shell.setInput`) and the parts (shell event "input": { kind, gamepadId, family });
// - gives mouse and touch events on the play area to the core;
// - sends the UI actions of the core (`take_ui_actions`) as shell events: "journal",
//   "options", "pause", "scroll-down", "journal-next-page"… and "ui-action" with the name.
//
// Play-area pointer events, in this order:
// 1. Each handler of `onPlayAreaPointer` gets `{ action, x, y, time, pointerType, event }`;
//    when one returns true, the press and its release go no further.
// 2. With a selected item and no text, a primary press uses the item there
//    (`use_selected_at`) and a secondary press puts it back (`deselect_item`). During a
//    text the press continues the text (step 4), also with a selected item.
// 3. A finger press in the game ("game" of `ui_context`, no text) walks the hero to the
//    tile at once (`walk_to`). When it is no tap (tap.js: longer than TAP_MAX_MS, or a
//    move out of TAP_MAX_DISTANCE), the core gets a primary press at the finger and the
//    rest of the events, as in step 4. A cancelled touch ends the walk (`cancel_walk`).
// 4. Else the core gets the event (`play_area_pointer`): the left button held walks toward
//    the pointer, the right button attacks, a click continues a text.
// route.js gives the choice between the steps 2 to 4.
// Only events on the region itself or on a canvas in it count: a button of a bubble in the
// region keeps its clicks.

import { INPUTS, createInputTracker, gamepadActive, pointerInput } from "./detect.js";
import { gamepadFamily } from "./gamepad-ids.js";
import { playAreaPixel } from "./play-point.js";
import { PRESS_ROUTES, pressRoute } from "./route.js";
import { TAP_MAX_MS, inTapDistance, isTap } from "./tap.js";

const STYLESHEET = new URL("./input.css", import.meta.url).href;

function addStylesheet() {
  if (document.querySelector(`link[href="${STYLESHEET}"]`)) return;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = STYLESHEET;
  document.head.append(link);
}

/**
 * @param {object} options
 * @param {object} options.shell the shell of shell.js
 * @param {object} options.core the adapter of core.js
 * @param {() => boolean} options.active whether the new UI shows (not the classic view)
 * @param {() => void} [options.onGesture] runs at each press of a pointer: the browser lets
 *   the page start the sound only in such an event
 */
export function createInput({ shell, core, active, onGesture }) {
  addStylesheet();
  const handlers = new Set();
  const gamepadWasActive = new Map();

  const state = () => ({
    kind: tracker.kind,
    gamepadId: tracker.gamepadId,
    family: gamepadFamily(tracker.gamepadId),
  });
  const tracker = createInputTracker(shell.input, (kind) => {
    shell.setInput(kind);
    shell.emit("input", state());
  });

  const options = { capture: true, passive: true };
  window.addEventListener(
    "keydown",
    (event) => {
      if (!event.repeat) tracker.use(INPUTS.KEYBOARD);
    },
    options,
  );
  window.addEventListener(
    "pointerdown",
    (event) => {
      onGesture?.();
      tracker.use(pointerInput(event.pointerType));
    },
    options,
  );
  window.addEventListener(
    "pointermove",
    (event) => {
      if (event.pointerType === "mouse") tracker.mouseMove(event.movementX, event.movementY);
    },
    options,
  );
  window.addEventListener("wheel", () => tracker.use(INPUTS.MOUSE), options);

  watchPlayArea(shell, core, handlers);

  /** A gamepad counts as used when it goes from rest to a press or a stick push. */
  function pollGamepads() {
    for (const pad of navigator.getGamepads?.() ?? []) {
      if (!pad || pad.mapping !== "standard") continue;
      const now = gamepadActive(pad.buttons, pad.axes);
      if (now && !gamepadWasActive.get(pad.index)) tracker.use(INPUTS.GAMEPAD, { gamepadId: pad.id });
      gamepadWasActive.set(pad.index, now);
    }
  }

  return {
    get kind() {
      return tracker.kind;
    },
    get gamepadId() {
      return tracker.gamepadId;
    },
    get family() {
      return gamepadFamily(tracker.gamepadId);
    },
    /** Tells of a use of `kind` (for example from a part with its own events). */
    use: (kind, detail) => tracker.use(kind, detail),
    /** Adds a handler of play-area pointer events (see the top of this file). Returns a
     * function that removes it. */
    onPlayAreaPointer(handler) {
      handlers.add(handler);
      return () => handlers.delete(handler);
    },
    /** Each animation frame, before `shell.frame`. */
    frame() {
      pollGamepads();
      if (!active()) return;
      for (const name of core.takeUiActions()) {
        shell.emit(name);
        shell.emit("ui-action", name);
      }
    },
  };
}

function watchPlayArea(shell, core, handlers) {
  const region = shell.region("play");
  /** Pointers whose press a handler or the selected item took. */
  const taken = new Set();
  /** Finger presses that can still be taps: pointer id → `{ clientX, clientY, time, x, y,
   * timer }`, with (x, y) the last play-area pixel of the finger. */
  const taps = new Map();
  /** A finger press that is no tap: the hold walk of the core starts at the finger. */
  const toHold = (pointerId) => {
    const tap = taps.get(pointerId);
    if (!tap) return;
    taps.delete(pointerId);
    clearTimeout(tap.timer);
    core.playAreaPointer("primary-down", tap.x, tap.y, performance.now());
  };
  const own = (event) => event.target === region || event.target instanceof HTMLCanvasElement;

  const pixel = (event) => {
    const rects = shell.layout?.rects;
    if (!rects?.play || !rects.view) return null;
    return playAreaPixel(event.clientX, event.clientY, region.getBoundingClientRect(), rects.play, rects.view);
  };
  const info = (action, event) => {
    const point = pixel(event);
    return point && { action, ...point, time: event.timeStamp, pointerType: event.pointerType, event };
  };
  const offerToHandlers = (detail) => [...handlers].some((handler) => handler(detail) === true);

  region.addEventListener("contextmenu", (event) => event.preventDefault());

  region.addEventListener("pointerdown", (event) => {
    if (!own(event) || (event.button !== 0 && event.button !== 2)) return;
    const detail = info(event.button === 2 ? "secondary-down" : "primary-down", event);
    if (!detail) return;
    event.preventDefault();
    region.setPointerCapture?.(event.pointerId);
    if (offerToHandlers(detail)) {
      taken.add(event.pointerId);
      return;
    }
    const hud = core.hud?.();
    const route = pressRoute({
      button: event.button,
      pointerType: event.pointerType,
      selected: Boolean(hud?.selected),
      text: Boolean(hud?.text),
      context: core.uiContext(),
    });
    if (route === PRESS_ROUTES.USE_ITEM || route === PRESS_ROUTES.DESELECT) {
      taken.add(event.pointerId);
      if (route === PRESS_ROUTES.DESELECT) core.deselectItem();
      else core.useSelectedAt(detail.x, detail.y, detail.time);
      return;
    }
    if (route === PRESS_ROUTES.TAP) {
      // The walk starts at once; it becomes the hold walk when the press is no tap.
      const { clientX, clientY, timeStamp: time, pointerId } = event;
      const timer = setTimeout(() => toHold(pointerId), TAP_MAX_MS);
      taps.set(pointerId, { clientX, clientY, time, x: detail.x, y: detail.y, timer });
      core.walkTo(detail.x, detail.y, detail.time);
      return;
    }
    core.playAreaPointer(detail.action, detail.x, detail.y, detail.time);
  });

  region.addEventListener("pointermove", (event) => {
    if (taken.has(event.pointerId)) return;
    // A finger gives moves only while it touches; the mouse also while no button is down.
    if (event.pointerType !== "mouse" && event.buttons === 0) return;
    const tap = taps.get(event.pointerId);
    if (tap) {
      const point = info("move", event);
      if (point) Object.assign(tap, { x: point.x, y: point.y });
      // A move to the core is new input, which ends the walk of the tap.
      if (inTapDistance(tap, event)) return;
      toHold(event.pointerId);
    }
    const detail = info("move", event);
    if (detail && !offerToHandlers(detail)) core.playAreaPointer("move", detail.x, detail.y, detail.time);
  });

  const release = (event) => {
    if (taken.delete(event.pointerId)) return;
    const tap = taps.get(event.pointerId);
    if (tap) {
      const up = { clientX: event.clientX, clientY: event.clientY, time: event.timeStamp };
      if (event.type === "pointercancel") {
        clearTimeout(tap.timer);
        taps.delete(event.pointerId);
        core.cancelWalk();
        return;
      }
      if (isTap(tap, up)) {
        // A tap: the walk to the tile goes on.
        clearTimeout(tap.timer);
        taps.delete(event.pointerId);
        return;
      }
      toHold(event.pointerId);
    }
    const action = event.button === 2 ? "secondary-up" : "primary-up";
    const detail = info(action, event);
    if (detail && !offerToHandlers(detail)) core.playAreaPointer(action, detail.x, detail.y, detail.time);
  };
  region.addEventListener("pointerup", release);
  region.addEventListener("pointercancel", release);

  region.addEventListener("pointerleave", (event) => {
    if (event.pointerType !== "mouse" || region.hasPointerCapture?.(event.pointerId)) return;
    const detail = info("leave", event);
    if (detail) core.playAreaPointer("leave", detail.x, detail.y, detail.time);
  });
}
