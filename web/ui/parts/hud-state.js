// Shared state of the HUD parts: one `core.hud()` for each animation frame, the item
// pictures (one for each tile), and the prompt caps of the actions for the current input.

/** The tile of the map item "Mapa" (`map_view::LOCATOR` in crates/da-engine). */
export const MAP_TILE = 443;

let frameHud = null;

/** The HUD of this frame. All parts of one frame get the same object: the value goes away
 * after the frame callback (a microtask). */
export function readHud(core) {
  if (frameHud === null) {
    frameHud = core.hud();
    queueMicrotask(() => {
      frameHud = null;
    });
  }
  return frameHud;
}

const pictures = new Map();

/** A data URL of the picture of `tile` (32 × 32, transparent where the game draws nothing),
 * or "" when the core does not give it. */
export function itemPictureUrl(core, tile) {
  if (pictures.has(tile)) return pictures.get(tile);
  const image = core.itemPicture(tile);
  let url = "";
  if (image) {
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext("2d").putImageData(image, 0, 0);
    url = canvas.toDataURL();
  }
  pictures.set(tile, url);
  return url;
}

/** An <img> of an item tile, drawn sharp. */
export function itemImage(core, tile, alt = "") {
  const image = document.createElement("img");
  image.className = "item-picture";
  image.alt = alt;
  image.draggable = false;
  image.src = itemPictureUrl(core, tile);
  return image;
}

const BINDINGS_TTL_MS = 2000;
let bindingsCache = { key: "", time: -Infinity, byAction: new Map() };

/** The id of the first connected gamepad with the standard mapping, or "" (names by place). */
function gamepadId() {
  const pads = globalThis.navigator?.getGamepads?.() ?? [];
  return [...pads].find((pad) => pad?.mapping === "standard")?.id ?? "";
}

/**
 * The key caps of the prompt of `action` for `input` ("keyboard" or "gamepad"), or null. The
 * bindings are read again after 2 s, so that a change of the controls shows.
 */
export function promptCaps(core, keyStyle, input, action) {
  const now = performance.now();
  const pad = gamepadId();
  const key = `${keyStyle}|${pad}`;
  if (key !== bindingsCache.key || now - bindingsCache.time > BINDINGS_TTL_MS) {
    bindingsCache = { key, time: now, byAction: new Map(core.bindings(keyStyle, pad).map((b) => [b.action, b])) };
  }
  const binding = bindingsCache.byAction.get(action);
  if (!binding) return null;
  if (input === "gamepad") return binding.gamepadPrompt?.caps ?? null;
  if (input === "keyboard") return binding.keyboardPrompt?.caps ?? null;
  return null;
}

/** A row of key caps (`.kbd`), or null when `caps` is empty. `paper`: caps on paper. */
export function capsElement(caps, { paper = false, gamepad = false } = {}) {
  if (!caps?.length) return null;
  const row = document.createElement("span");
  row.className = "kbd-row";
  for (const text of caps) {
    const cap = document.createElement("kbd");
    cap.className = `kbd${paper ? " kbd-paper" : ""}${gamepad ? " kbd-pad" : ""}`;
    cap.textContent = text;
    row.append(cap);
  }
  return row;
}

/**
 * A thin scroll bar that always shows (the boards show one; overlay scroll bars of the
 * system hide). It goes in `container`, next to the scroll box `box`, on the `axis` "y" or
 * "x". `update()` draws it again after a change of the content.
 */
export function attachScrollBar(box, container, axis = "y") {
  const track = document.createElement("div");
  track.className = `scroll-track scroll-${axis}`;
  track.setAttribute("aria-hidden", "true");
  const thumb = document.createElement("div");
  thumb.className = "scroll-thumb";
  track.append(thumb);
  container.append(track);
  box.classList.add("has-scroll-track");
  const update = () => {
    const [view, size, at] =
      axis === "y" ? [box.clientHeight, box.scrollHeight, box.scrollTop] : [box.clientWidth, box.scrollWidth, box.scrollLeft];
    const overflow = getComputedStyle(box)[axis === "y" ? "overflowY" : "overflowX"];
    const scrolls = overflow !== "hidden" && size > view + 1;
    track.hidden = !scrolls;
    if (!scrolls) return;
    const length = Math.max(0.15, view / size);
    const start = (at / (size - view)) * (1 - length);
    thumb.style[axis === "y" ? "top" : "left"] = `${start * 100}%`;
    thumb.style[axis === "y" ? "height" : "width"] = `${length * 100}%`;
  };
  box.addEventListener("scroll", update, { passive: true });
  return { update };
}
