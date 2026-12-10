// The frame of the new UI: one absolutely placed region for each part of the layout
// (computeLayout in layout.js). The shell lays the regions out again after each change of the
// viewport, the DPR, the safe area or the input. It does not draw the parts: a part module
// fills each region.
//
// A part is an object with these methods (all optional except `mount`):
//   mount(element, context)  once, before the first layout; `element` is the region
//   layout(rect, layout)     after each layout; `rect` is the region in CSS px of the stage,
//                            or null when this layout has no such region (it is then hidden)
//   frame(context, changed)  at each animation frame while the shell shows; `changed` is
//                            true when the game has a new picture
//   show(on)                 when the shell shows or hides
// The context is { core, audio, keyStyle, debug, emit, on }: `emit(name, detail)` sends a
// shell event (for example "options", "map", "journal") and `on(name, listener)` gets them.

import { computeLayout, LAYOUTS } from "./layout.js";
import { fallbackLayout } from "./geometry.js";
import { guessInput, readViewport, watchViewport } from "./viewport.js";
import { createTooSmall } from "./too-small.js";

/** The regions, by the name of their rectangle in `layout.rects`. */
export const REGIONS = Object.freeze([
  "play",
  "title",
  "health",
  "inventory",
  "itemPrompt",
  "legend",
  "walkHint",
  "walkPad",
  "attack",
  "mapButton",
  "journalButton",
]);

export function createShell(root, { core, audio, keyStyle, debug, screens }) {
  const stage = root.querySelector(".shell-stage");
  const probe = root.querySelector(".safe-probe");
  const events = new EventTarget();
  const context = {
    core,
    audio,
    keyStyle,
    debug,
    screens,
    emit: (name, detail) => events.dispatchEvent(new CustomEvent(name, { detail })),
    on: (name, listener) => events.addEventListener(name, (event) => listener(event.detail)),
  };
  const elements = Object.fromEntries(
    REGIONS.map((name) => {
      const element = document.createElement("div");
      element.className = "region";
      element.dataset.region = name;
      element.hidden = true;
      stage.append(element);
      return [name, element];
    }),
  );
  const parts = new Map();
  let input = guessInput();
  let continueSmaller = false;
  let current = null;
  let shown = false;
  let redraw = true;

  const tooSmall = createTooSmall(root.querySelector(".too-small"), () => {
    continueSmaller = true;
    layOut();
  });

  function layOut() {
    const viewport = readViewport(probe);
    let layout = computeLayout({ ...viewport, input });
    let scale = 1;
    const notSupported = layout.kind === LAYOUTS.NOT_SUPPORTED;
    if (notSupported && continueSmaller) {
      const smaller = fallbackLayout({ ...viewport, input });
      if (smaller) ({ layout, scale } = smaller);
    }
    tooSmall.show(notSupported && !continueSmaller, viewport);
    stage.style.width = `${viewport.width / scale}px`;
    stage.style.height = `${viewport.height / scale}px`;
    stage.style.transform = scale === 1 ? "" : `scale(${scale})`;
    root.dataset.layout = layout.kind;
    root.dataset.input = input;
    root.dataset.smaller = String(scale !== 1);
    root.style.setProperty("--ui-scale", String(layout.scale));
    root.style.setProperty("--tile", layout.tile ? `${layout.tile.css}px` : "0px");
    for (const name of REGIONS) {
      const rect = layout.rects[name];
      const element = elements[name];
      element.hidden = !rect || layout.kind === LAYOUTS.NOT_SUPPORTED;
      if (rect) {
        Object.assign(element.style, {
          left: `${rect.x}px`,
          top: `${rect.y}px`,
          width: `${rect.w}px`,
          height: `${rect.h}px`,
        });
      }
      parts.get(name)?.layout?.(element.hidden ? null : rect, layout);
    }
    layOutOverlays(layout);
    current = layout;
    redraw = true;
    context.emit("layout", layout);
  }

  // Overlays: parts over all regions (for example the speech bubble), not tied to one
  // region. Their element covers the stage; `layout` gets the stage rectangle.
  const overlays = new Map();
  function layOutOverlays(layout) {
    const off = layout.kind === LAYOUTS.NOT_SUPPORTED;
    const rect = { x: 0, y: 0, w: stage.offsetWidth, h: stage.offsetHeight };
    for (const [element, part] of overlays) {
      element.hidden = off;
      part.layout?.(off ? null : rect, layout);
    }
  }

  watchViewport(() => {
    if (shown) layOut();
  });

  return {
    /** Shell events: "layout" and the events that the parts send. */
    on: context.on,
    emit: context.emit,
    /** The region element of `name` (one of REGIONS). */
    region: (name) => elements[name],
    /** Puts `part` in the region `name`, in place of the part that was there. */
    use(name, part) {
      if (!(name in elements)) throw new RangeError(`no region ${name}`);
      elements[name].replaceChildren();
      parts.set(name, part);
      part.mount(elements[name], context);
      if (current) part.layout?.(elements[name].hidden ? null : current.rects[name], current);
      part.show?.(shown);
    },
    /** Puts `part` in a new overlay element `name` over all regions. */
    overlay(name, part) {
      const element = document.createElement("div");
      element.className = "overlay";
      element.dataset.overlay = name;
      stage.append(element);
      overlays.set(element, part);
      parts.set(`overlay:${name}`, part);
      part.mount(element, context);
      if (current) layOutOverlays(current);
      part.show?.(shown);
    },
    get layout() {
      return current;
    },
    get input() {
      return input;
    },
    /** The input that the player uses now: "keyboard", "mouse", "gamepad" or "touch". */
    setInput(kind) {
      if (kind === input) return;
      input = kind;
      if (shown) layOut();
    },
    show(on) {
      shown = on;
      root.hidden = !on;
      if (on) layOut();
      for (const part of parts.values()) part.show?.(on);
    },
    draw() {
      redraw = true;
    },
    /** One animation frame. `changed`: the game has a new picture. */
    frame(changed) {
      if (!shown) return;
      const draw = changed || redraw;
      redraw = false;
      for (const part of parts.values()) part.frame?.(context, draw);
    },
  };
}
