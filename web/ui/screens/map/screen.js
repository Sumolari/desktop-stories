// The full world map screen (decisions/world-map.md; boards MapStyles style B,
// MapFullDialog, JournalSections "Map bubbles", InputPrompts). A shell overlay part that is
// also the screen "map" of the screen stack (screens/stack.js), so the game pauses while it
// shows. The shell event "map" (Map button, the map key of the core) opens and closes it.
//
// Input while the map shows:
// - keyboard (`key`, from the screen stack): the walk keys and the arrows select a place,
//   the action key (E) and Enter open and close the details, the close key (Q) and Esc close
//   the details, then the map. The map key goes to the core, which sends "map" again.
// - gamepad (own poll, the core ignores these buttons in a pause): D-pad or left stick
//   select, A (bottom) opens and closes the details, B (right) closes them, then the map.
// - mouse and touch: a click or tap on a place opens its details; a click outside closes
//   them; the ✕ buttons close the details and the map.

import { gamepadFamily } from "../../input/gamepad-ids.js";
import { itemHtml } from "../../input/prompts.js";
import { chordCaps, gamepadGlyph, mouseSymbol, tapSymbol } from "../../input/symbols.js";
import { itemPictureUrl } from "../../parts/hud-state.js";
import {
  bubbleInfo,
  cellAt,
  cellRect,
  createMapPainter,
  fitCellSize,
  mapKey,
  mapKeyString,
  moveFocus,
  onMapSettingsChange,
  placeBubble,
  realMiniatures,
  realMiniaturesWanted,
  setRealMiniatures,
} from "./draw.js";
import { chordMatches, createRepeat, PAD_BUTTONS, padDirection } from "./model.js";

const STYLESHEET = new URL("./map.css", import.meta.url).href;
const SCREEN = "map";
/** The map is read again this often while it shows (debug tools change it). */
const REFRESH_MS = 400;
const BUBBLE_TIP = 22;
const WALKS = Object.freeze([
  ["walk-up", "up"],
  ["walk-down", "down"],
  ["walk-left", "left"],
  ["walk-right", "right"],
]);
/** The walk keys in the order of the prompts (W A S D). */
const PROMPT_WALKS = Object.freeze(["walk-up", "walk-left", "walk-down", "walk-right"]);
const ARROWS = Object.freeze({ ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" });

function addStylesheet() {
  if (document.querySelector(`link[href="${STYLESHEET}"]`)) return;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = STYLESHEET;
  document.head.append(link);
}

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

const CLOSE_ICON =
  '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" aria-hidden="true"><path d="M5 5l14 14M19 5L5 19"/></svg>';
const SMALL_CLOSE_ICON =
  '<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2 2l8 8M10 2l-8 8" stroke="currentColor" stroke-width="2.6" stroke-linecap="round"/></svg>';

export function createMapScreen() {
  let context = null;
  let painter = null;
  let root = null;
  let stage = null;
  let paper = null;
  let canvas = null;
  let bubble = null;
  let keyGrid = null;
  let prompts = null;
  let open = false;
  let map = null;
  let stamp = "";
  let miniatures = false;
  let focus = -1;
  let details = false;
  let cellSize = 0;
  let input = "keyboard";
  let gamepadId = "";
  let frameId = 0;
  let lastRead = 0;
  let padWasPressed = [];
  const repeat = createRepeat();

  // Reading and drawing.

  function readMap() {
    const next = context.core.worldMap();
    const nextStamp = mapKeyString(next);
    const nextMiniatures = realMiniatures();
    const changed = nextStamp !== stamp || nextMiniatures !== miniatures;
    map = next;
    stamp = nextStamp;
    miniatures = nextMiniatures;
    return changed;
  }

  function draw() {
    if (!map || !cellSize) return;
    painter.draw(canvas, map, { cellSize, focus: input === "touch" && !details ? -1 : focus, miniatures });
  }

  /** Lays the paper out in the free room of the stage. */
  function fit() {
    if (!open || !map) return;
    const { clientWidth: width, clientHeight: height } = stage;
    const room = Math.min(width, height);
    const pad = Math.max(8, Math.min(36, Math.round(room * 0.045)));
    cellSize = fitCellSize(width - 2 * pad, height - 2 * pad, map.side, 12);
    paper.style.padding = `${pad}px`;
    draw();
    showBubble();
  }

  // The map key and the prompts.

  function renderKey() {
    keyGrid.replaceChildren();
    for (const row of mapKey()) {
      for (const entry of row) {
        const item = element("div", "map-key-item");
        const sample = element("canvas", "map-key-sample");
        sample.setAttribute("aria-hidden", "true");
        item.append(sample, element("span", "map-key-label", entry.label));
        keyGrid.append(item);
        const size = Number.parseFloat(getComputedStyle(item).getPropertyValue("--map-key-sample")) || 24;
        painter.drawSample(sample, entry.view, size, { hero: entry.hero });
      }
    }
  }

  function bindings() {
    return new Map(context.core.bindings(context.keyStyle, gamepadId).map((binding) => [binding.action, binding]));
  }

  function renderPrompts() {
    const table = bindings();
    const family = gamepadFamily(gamepadId);
    const detailsText = details ? "Close details" : "View details";
    let items = [];
    if (input === "keyboard") {
      const walk = PROMPT_WALKS.map((action) => table.get(action)?.keyboardPrompt).filter(Boolean);
      const action = table.get("action")?.keyboardPrompt;
      const close = table.get("close")?.keyboardPrompt;
      items = [
        walk.length && { html: walk.map((chord) => chordCaps(chord.caps)).join(""), text: "Select a place" },
        action && { html: chordCaps(action.caps), text: detailsText },
        close && !details && { html: chordCaps(close.caps), text: "Close the map" },
      ];
    } else if (input === "gamepad") {
      const glyph = (action, fallback) => {
        const symbol = table.get(action)?.gamepadPrompt?.symbol ?? fallback;
        return gamepadGlyph(symbol, family);
      };
      items = [
        { html: glyph("walk-up", "stick/left"), text: "Select a place" },
        { html: gamepadGlyph("gamepad/south", family), text: detailsText },
        !details && { html: gamepadGlyph("gamepad/east", family), text: "Close the map" },
      ];
    } else if (input === "mouse") {
      items = [{ html: mouseSymbol("left"), text: "Click a place to see what you know about it" }];
    } else {
      items = [{ html: tapSymbol(18), text: "Tap a place to see what you know about it" }];
    }
    prompts.dataset.input = input;
    prompts.innerHTML = items.filter(Boolean).map(itemHtml).join("");
  }

  // The zone bubble.

  function bubbleContent(info) {
    const paperBox = element("div", "bubble-paper map-bubble-paper");
    if (input === "mouse" || input === "touch") {
      const close = element("button", "bubble-close map-bubble-close");
      close.type = "button";
      close.setAttribute("aria-label", "Close the details");
      close.innerHTML = SMALL_CLOSE_ICON;
      close.addEventListener("click", (event) => {
        event.stopPropagation();
        setDetails(false);
      });
      paperBox.append(close);
    }
    const head = element("div", "map-bubble-head");
    const sample = element("canvas", "map-bubble-sample");
    sample.setAttribute("aria-hidden", "true");
    head.append(sample, element("span", "map-bubble-title", info.title));
    paperBox.append(head);
    painter.drawSample(sample, info.view, 22);
    if (info.neededItem != null) {
      const line = element("p", "map-bubble-text");
      line.append(element("i", "", info.verb ?? ""), " ");
      const chip = element("span", "map-bubble-item");
      const picture = element("img", "item-picture");
      picture.alt = "";
      picture.src = itemPictureUrl(context.core, info.neededItem);
      chip.append(picture, element("span", "map-bubble-item-name", context.core.itemName(info.neededItem)));
      line.append(chip);
      paperBox.append(line);
    } else if (info.text) {
      const line = element("p", "map-bubble-text");
      line.append(element("i", "", info.text));
      paperBox.append(line);
    }
    if (info.people.length) {
      const people = element("div", "map-bubble-people");
      people.append(element("span", "map-bubble-people-label", "People here"));
      for (const tile of info.people) {
        const face = element("span", "map-bubble-face");
        const picture = element("img", "item-picture");
        picture.alt = "";
        picture.src = itemPictureUrl(context.core, tile);
        face.append(picture);
        people.append(face);
      }
      paperBox.append(people);
    }
    if (info.here) paperBox.append(element("p", "map-bubble-here", "You are here."));
    if (input === "keyboard" || input === "gamepad") {
      const table = bindings();
      const caps =
        input === "keyboard"
          ? table.get("action")?.keyboardPrompt && chordCaps(table.get("action").keyboardPrompt.caps)
          : gamepadGlyph("gamepad/south", gamepadFamily(gamepadId));
      if (caps) {
        const prompt = element("div", "bubble-prompt map-bubble-prompt");
        prompt.innerHTML = itemHtml({ html: caps, text: "Close" });
        paperBox.append(prompt);
      }
    }
    return paperBox;
  }

  function showBubble() {
    const info = details && map ? bubbleInfo(map.cells[focus], focus === map.heroCell) : null;
    bubble.hidden = !info;
    if (!info) {
      bubble.replaceChildren();
      return;
    }
    bubble.replaceChildren(bubbleContent(info), element("div", "bubble-chevron"));
    bubble.style.left = "0px";
    bubble.style.top = "0px";
    bubble.dataset.below = "false";
    const rootBox = root.getBoundingClientRect();
    const canvasBox = canvas.getBoundingClientRect();
    const cell = cellRect(focus, cellSize, map.side);
    const anchor = { x: canvasBox.left - rootBox.left + cell.x, y: canvasBox.top - rootBox.top + cell.y, w: cell.w, h: cell.h };
    const style = getComputedStyle(root);
    const bounds = {
      x: Number.parseFloat(style.paddingLeft),
      y: Number.parseFloat(style.paddingTop),
      w: rootBox.width - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight),
      h: rootBox.height - Number.parseFloat(style.paddingTop) - Number.parseFloat(style.paddingBottom),
    };
    const paperBox = bubble.firstElementChild;
    const size = { w: paperBox.offsetWidth, h: paperBox.offsetHeight };
    const place = placeBubble(anchor, size, bounds, BUBBLE_TIP);
    bubble.dataset.below = String(place.below);
    bubble.style.setProperty("--tip-x", `${place.tipX}px`);
    bubble.style.left = `${place.left}px`;
    bubble.style.top = `${place.below ? place.top - BUBBLE_TIP : place.top}px`;
  }

  // Changes of the selection.

  function setDetails(on) {
    const next = Boolean(on) && Boolean(map?.cells[focus] && map.cells[focus].zone != null);
    if (next === details && !next) return;
    details = next;
    draw();
    showBubble();
    renderPrompts();
  }

  function setFocus(index, withDetails = details) {
    if (index < 0 || !map) return;
    focus = index;
    details = withDetails && map.cells[focus]?.zone != null;
    draw();
    showBubble();
    renderPrompts();
  }

  function move(direction) {
    if (!map) return;
    setFocus(moveFocus(map, focus, direction), false);
  }

  function back() {
    if (details) setDetails(false);
    else context.screens.close(SCREEN);
  }

  // Input.

  function key(event) {
    if (event.type && event.type !== "keydown") return false;
    if (!map) return false;
    const table = bindings();
    const matches = (action) => chordMatches(table.get(action)?.keyboardPrompt?.symbol, event);
    const direction = ARROWS[event.code] ?? WALKS.find(([action]) => matches(action))?.[1];
    if (direction) {
      move(direction);
      return true;
    }
    if (event.repeat) return false;
    if (event.code === "Enter" || event.code === "NumpadEnter" || matches("action")) {
      setDetails(!details);
      return true;
    }
    if (event.code === "Escape" || matches("close")) {
      back();
      return true;
    }
    return false;
  }

  function pollGamepad(now) {
    const pad = [...(navigator.getGamepads?.() ?? [])].find((one) => one?.mapping === "standard" && one.connected);
    if (!pad) return;
    const pressed = pad.buttons.map((button) => button.pressed);
    const direction = padDirection(pressed, pad.axes);
    if (repeat.step(direction, now) && direction) move(direction);
    const went = (button) => pressed[button] && !padWasPressed[button];
    if (went(PAD_BUTTONS.SOUTH)) setDetails(!details);
    else if (went(PAD_BUTTONS.EAST)) back();
    padWasPressed = pressed;
  }

  function tick(now) {
    frameId = requestAnimationFrame(tick);
    pollGamepad(now);
    if (now - lastRead < REFRESH_MS) return;
    lastRead = now;
    if (readMap()) {
      if (!map) {
        context.screens.close(SCREEN);
        return;
      }
      draw();
      showBubble();
    }
  }

  function pointerCell(event) {
    const box = canvas.getBoundingClientRect();
    return map ? cellAt(event.clientX - box.left, event.clientY - box.top, cellSize, map.side) : -1;
  }

  // Showing and hiding.

  function setOpen(on) {
    open = on;
    root.hidden = !on;
    cancelAnimationFrame(frameId);
    if (!on) {
      details = false;
      bubble.hidden = true;
      return;
    }
    stamp = "";
    readMap();
    if (!map) {
      queueMicrotask(() => context.screens.close(SCREEN));
      return;
    }
    focus = map.heroCell;
    details = false;
    padWasPressed = [...(navigator.getGamepads?.() ?? [])].find((one) => one?.mapping === "standard")?.buttons.map((b) => b.pressed) ?? [];
    renderKey();
    renderPrompts();
    fit();
    root.focus({ preventScroll: true });
    lastRead = performance.now();
    frameId = requestAnimationFrame(tick);
  }

  function build(region) {
    root = element("div", "map-screen");
    root.hidden = true;
    root.tabIndex = -1;
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-modal", "true");
    root.setAttribute("aria-label", "World map");

    const header = element("header", "map-header");
    const title = element("h2", "map-title", "World map");
    const paused = element("span", "map-paused", "Paused");
    const close = element("button", "map-close");
    close.type = "button";
    close.setAttribute("aria-label", "Close the map and resume");
    close.innerHTML = CLOSE_ICON;
    close.addEventListener("click", () => context.screens.close(SCREEN));
    header.append(title, paused, close);

    const body = element("div", "map-body");
    stage = element("div", "map-stage");
    paper = element("div", "map-paper");
    canvas = element("canvas", "map-canvas");
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", "World map: each square is a zone");
    paper.append(canvas);
    stage.append(paper);

    const aside = element("aside", "map-aside");
    const keyBox = element("section", "map-key");
    keyBox.append(element("h3", "map-key-title", "Key"));
    keyGrid = element("div", "map-key-grid");
    keyBox.append(keyGrid);
    prompts = element("div", "map-prompts input-legend");
    prompts.dataset.keyStyle = context.keyStyle;
    aside.append(keyBox, prompts);
    body.append(stage, aside);

    bubble = element("div", "speech-bubble map-bubble");
    bubble.hidden = true;
    bubble.setAttribute("role", "note");
    bubble.addEventListener("pointerdown", (event) => event.stopPropagation());

    root.append(header, body, bubble);
    region.append(root);

    canvas.addEventListener("pointermove", (event) => {
      if (event.pointerType !== "mouse" || details) return;
      const index = pointerCell(event);
      if (index >= 0 && index !== focus && map.cells[index]?.zone != null) setFocus(index, false);
    });
    canvas.addEventListener("pointerdown", (event) => {
      event.stopPropagation();
      const index = pointerCell(event);
      if (index < 0) return;
      if (map.cells[index]?.zone == null) {
        setDetails(false);
        return;
      }
      if (index === focus && details) setDetails(false);
      else setFocus(index, true);
    });
    root.addEventListener("pointerdown", (event) => {
      if (event.target.closest(".map-close")) return;
      if (details) setDetails(false);
    });
    new ResizeObserver(() => fit()).observe(stage);
  }

  return {
    mount(region, shellContext) {
      context = shellContext;
      addStylesheet();
      painter = createMapPainter(context.core);
      build(region);
      context.screens.register(SCREEN, { show: (on) => setOpen(on), key });
      context.on("map", () => {
        if (!open && !context.core.hasMap()) return;
        context.screens.toggle(SCREEN);
      });
      context.on("input", (detail) => {
        input = detail.kind;
        gamepadId = detail.gamepadId ?? "";
        if (!open) return;
        draw();
        renderPrompts();
        showBubble();
      });
      context.on("bindings", () => open && renderPrompts());
      onMapSettingsChange(() => {
        if (!open) return;
        readMap();
        draw();
      });
    },
    layout(rect, layout) {
      if (!rect) return;
      input = layout.input;
      root.dataset.layout = layout.kind;
      if (open) {
        renderKey();
        renderPrompts();
      }
    },
    show(on) {
      if (!on && open) context.screens.close(SCREEN);
    },
  };
}

/** The debug switch "Real zone pictures on the maps" (answer 42), as a label for the debug
 * panel (debug-panel.js shows only in debug mode). */
export function createMiniatureSwitch() {
  const label = element("label", "switch");
  const box = element("input");
  box.type = "checkbox";
  box.checked = realMiniaturesWanted();
  box.addEventListener("change", () => {
    setRealMiniatures(box.checked);
    box.blur();
  });
  label.append(box, " Real zone pictures on the maps");
  return label;
}
