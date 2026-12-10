// The touch controls (board InputPrompts, Touch column): the walk pad and the Attack button.
// The Map and Journal buttons are the corner buttons (corner-buttons.js). The pad and
// Attack are hold controls: the core action starts at the press and ends at the release
// (`WebGame::ui_action`). Each control follows one finger, so the pad and Attack work
// at the same time.

import { directionParts, padDirection, walkAction } from "../input/pad-math.js";
import { walkPadSymbol } from "../input/symbols.js";

/** Starts and ends one held action, so that each press has exactly one release. */
function heldAction(core) {
  let held = null;
  return {
    get name() {
      return held;
    },
    set(name, time) {
      if (name === held) return;
      if (held) core.uiAction(held, false, time);
      if (name) core.uiAction(name, true, time);
      held = name;
    },
  };
}

/** Calls `onPress`, `onMove` and `onRelease` for one finger (or mouse button) at a time. */
function followPointer(element, { onPress, onMove, onRelease }) {
  let pointer = null;
  element.addEventListener("pointerdown", (event) => {
    if (pointer !== null || (event.pointerType === "mouse" && event.button !== 0)) return;
    pointer = event.pointerId;
    element.setPointerCapture?.(event.pointerId);
    event.preventDefault();
    onPress(event);
  });
  element.addEventListener("pointermove", (event) => {
    if (event.pointerId === pointer) onMove?.(event);
  });
  const end = (event) => {
    if (event.pointerId !== pointer) return;
    pointer = null;
    onRelease(event);
  };
  element.addEventListener("pointerup", end);
  element.addEventListener("pointercancel", end);
  element.addEventListener("lostpointercapture", end);
  element.addEventListener("contextmenu", (event) => event.preventDefault());
  return {
    /** Ends the press without a pointer event (the control hides). */
    cancel(time) {
      if (pointer === null) return;
      pointer = null;
      onRelease({ timeStamp: time });
    },
  };
}

/** The walk pad: 4 quarters; a touch near the line between two quarters walks diagonally. */
export function createWalkPad() {
  let region = null;
  let walk = null;
  let finger = null;
  let size = 0;

  const light = (direction) => {
    const lit = directionParts(direction);
    for (const quarter of region.querySelectorAll(".walk-pad-quarter")) {
      quarter.classList.toggle("is-down", lit.includes(quarter.dataset.direction));
    }
  };
  const aim = (event) => {
    const box = region.firstElementChild?.getBoundingClientRect();
    if (!box) return;
    const direction = padDirection(
      event.clientX - (box.left + box.width / 2),
      event.clientY - (box.top + box.height / 2),
      box.width,
    );
    walk.set(direction && walkAction(direction), event.timeStamp);
    light(direction);
  };

  return {
    mount(element, { core }) {
      region = element;
      walk = heldAction(core);
      element.classList.add("touch-control", "walk-pad");
      finger = followPointer(element, {
        onPress: aim,
        onMove: aim,
        onRelease: (event) => {
          walk.set(null, event.timeStamp);
          light(null);
        },
      });
    },
    layout(rect) {
      if (!rect) {
        finger.cancel(performance.now());
        return;
      }
      const next = Math.floor(Math.min(rect.w, rect.h));
      if (next === size) return;
      size = next;
      region.innerHTML = walkPadSymbol(size);
    },
    show(on) {
      if (!on) finger?.cancel(performance.now());
    },
  };
}

/** The Attack button. While a text is open it reads "Continue", and a press continues
 * (the action "action": OK, as Enter in the original). */
export function createAttackButton() {
  let button = null;
  let held = null;
  let finger = null;
  let label = "";

  return {
    mount(element, { core }) {
      held = heldAction(core);
      element.classList.add("touch-control");
      button = document.createElement("button");
      button.type = "button";
      button.className = "attack-button";
      element.append(button);
      finger = followPointer(button, {
        onPress: (event) => {
          button.classList.add("is-down");
          held.set(core.uiContext() === "text" ? "action" : "attack", event.timeStamp);
        },
        onRelease: (event) => {
          button.classList.remove("is-down");
          held.set(null, event.timeStamp);
        },
      });
    },
    layout(rect) {
      if (!rect) finger.cancel(performance.now());
    },
    show(on) {
      if (!on) finger?.cancel(performance.now());
    },
    frame({ core }) {
      const next = core.uiContext() === "text" ? "Continue" : "Attack";
      if (next === label) return;
      label = next;
      button.textContent = label;
    },
  };
}

