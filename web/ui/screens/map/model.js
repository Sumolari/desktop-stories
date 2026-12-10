// The pure part of the world maps (decisions/world-map.md, decisions/journal.md): what each
// cell shows, the texts of the zone bubble, the map key, the cell geometry and the move of
// the selected cell. No DOM here, so node --test can check it (web/ui/map-model.test.js).
//
// A cell is a cell of `core.worldMap()` (core.js). The core already applies answers 33
// (the hero cell is visited) and 34 (an unvisited cell has the mark "unvisited", so no
// puzzle, gate or goal mark shows).

/** The ink symbols of the marks (journal catalog "Map cells and markers"). */
export const SYMBOLS = Object.freeze({
  TOWN: "town",
  PUZZLE: "puzzle",
  PASSAGE: "passage",
  GOAL: "goal",
  TELEPORTER: "teleporter",
});

/** The side of the cell where the band of an `edge` mark shows, by `markDirection`. */
const EDGE_SIDES = Object.freeze({ up: "top", down: "bottom", left: "left", right: "right" });

/**
 * What a cell shows: `{ zone, visited, terrain, symbol, filled, edge, seal }`.
 * - `zone`: the cell has a zone (else it is blank paper).
 * - `symbol`: one of SYMBOLS or null; `filled`: the symbol is done (solved, open, reached,
 *   a teleport target).
 * - `edge`: `{ side: "top" | "bottom" | "left" | "right", open }` or null.
 * - `seal`: the "!" seal of a visited zone that needs an item.
 */
export function cellView(cell) {
  const view = {
    zone: cell?.zone != null,
    visited: Boolean(cell?.visited),
    terrain: cell?.terrain ?? null,
    symbol: null,
    filled: false,
    edge: null,
    seal: false,
  };
  if (!view.zone) return view;
  const done = Boolean(cell.markDone);
  switch (cell.mark) {
    case "town":
      view.symbol = SYMBOLS.TOWN;
      break;
    case "puzzle":
    case "passage":
    case "goal":
      view.symbol = cell.mark;
      view.filled = done;
      break;
    case "teleporter":
      view.symbol = SYMBOLS.TELEPORTER;
      break;
    case "teleport-target":
      view.symbol = SYMBOLS.TELEPORTER;
      view.filled = true;
      break;
    case "edge":
      view.edge = { side: EDGE_SIDES[cell.markDirection] ?? "top", open: done };
      break;
    default:
      break;
  }
  view.seal = view.visited && cell.neededItem != null;
  return view;
}

/** The title of the zone bubble: the state of the place, never its coordinates. */
export function placeTitle(view) {
  if (!view.zone) return "";
  if (!view.visited) return "Not visited yet";
  if (view.edge) return view.edge.open ? "Way opened" : "Blocked way";
  switch (view.symbol) {
    case SYMBOLS.TOWN:
      return "Start town";
    case SYMBOLS.PUZZLE:
      return view.filled ? "Done" : "Something to do";
    case SYMBOLS.PASSAGE:
      return "Passage";
    case SYMBOLS.GOAL:
      return view.filled ? "Goal reached" : "Goal";
    case SYMBOLS.TELEPORTER:
      return "Teleporter";
    default:
      return "Visited place";
  }
}

/**
 * The content of the zone bubble of `cell`, or null for a cell without a zone:
 * `{ title, view, text, verb, neededItem, people, here }`. `text` is the original text word
 * for word (null when the original shows none). For a cell that needs a known item (kind
 * 16), `verb` is the first word of the text ("necesita") and the bubble shows the item
 * after it, in place of the rest of the text. `people` shows only for a visited zone (the
 * core gives the people of a zone also before a visit).
 */
export function bubbleInfo(cell, heroHere = false) {
  const view = cellView(cell);
  if (!view.zone) return null;
  const text = view.visited && cell.text ? cell.text : null;
  const neededItem = view.visited ? (cell.neededItem ?? null) : null;
  return {
    title: placeTitle(view),
    view,
    text,
    verb: neededItem != null && text ? text.trim().split(/\s+/)[0] : null,
    neededItem,
    people: view.visited ? [...(cell.people ?? [])] : [],
    here: heroHere,
  };
}

/**
 * The rows of the map key. Each row has one or two entries `{ label, view }` (an open and
 * a done mark share a row), or `{ label, hero: true }` for the hero pin. The key tiles use
 * the neutral terrain (decisions/journal.md).
 */
export function mapKey() {
  const visited = (extra = {}) => ({ zone: true, visited: true, terrain: "neutral", symbol: null, filled: false, edge: null, seal: false, ...extra });
  const entry = (label, extra) => ({ label, view: visited(extra) });
  return [
    [entry("Visited place"), { label: "Not visited", view: { ...visited(), visited: false } }],
    [entry("Something to do", { symbol: SYMBOLS.PUZZLE }), entry("Done", { symbol: SYMBOLS.PUZZLE, filled: true })],
    [entry("Passage, closed", { symbol: SYMBOLS.PASSAGE }), entry("Passage, open", { symbol: SYMBOLS.PASSAGE, filled: true })],
    [entry("Blocked way", { edge: { side: "top", open: false } }), entry("Way opened", { edge: { side: "top", open: true } })],
    [entry("Goal", { symbol: SYMBOLS.GOAL }), entry("Goal reached", { symbol: SYMBOLS.GOAL, filled: true })],
    [entry("Start town", { symbol: SYMBOLS.TOWN }), entry("Teleporter", { symbol: SYMBOLS.TELEPORTER })],
    [entry("Needs an item", { symbol: SYMBOLS.PUZZLE, seal: true }), { label: "You are here", hero: true }],
  ];
}

// Geometry.

/** The largest whole cell size in CSS px for a map of `side` × `side` cells in a box of
 * `width` × `height`, at least `min`. */
export function fitCellSize(width, height, side, min = 8) {
  return Math.max(min, Math.floor(Math.min(width, height) / side));
}

/** The place in `cells` of the cell at the point (x, y) in px from the top left of the
 * map, or -1 outside the map. */
export function cellAt(x, y, cellSize, side) {
  const column = Math.floor(x / cellSize);
  const row = Math.floor(y / cellSize);
  if (column < 0 || row < 0 || column >= side || row >= side) return -1;
  return row * side + column;
}

/** The rectangle of the cell `index` in px from the top left of the map. */
export function cellRect(index, cellSize, side) {
  return { x: (index % side) * cellSize, y: Math.floor(index / side) * cellSize, w: cellSize, h: cellSize };
}

/** The steps of each direction of the selection. */
export const DIRECTIONS = Object.freeze({
  up: [0, -1],
  down: [0, 1],
  left: [-1, 0],
  right: [1, 0],
});

/**
 * The cell that the selection goes to from `index` in `direction` (a key of DIRECTIONS):
 * the nearest cell with a zone on that side. A cell on the same line comes first; a cell
 * off the line counts double for each step off the line. When no cell with a zone is on
 * that side, the selection stays.
 */
export function moveFocus(map, index, direction) {
  const [dx, dy] = DIRECTIONS[direction] ?? [0, 0];
  const { side, cells } = map;
  const x0 = index % side;
  const y0 = Math.floor(index / side);
  let best = index;
  let bestScore = Infinity;
  cells.forEach((cell, other) => {
    if (cell?.zone == null || other === index) return;
    const x = other % side;
    const y = Math.floor(other / side);
    const ahead = (x - x0) * dx + (y - y0) * dy;
    if (ahead <= 0) return;
    const off = Math.abs((x - x0) * dy) + Math.abs((y - y0) * dx);
    const score = ahead + 2 * off;
    if (score < bestScore) {
      best = other;
      bestScore = score;
    }
  });
  return best;
}

/**
 * The place of the zone bubble, in px of `bounds` (`{ x, y, w, h }`): above the cell
 * `anchor` (`{ x, y, w, h }`) with the tip on its center, or below it when the room above
 * is too small. `size` is `{ w, h }` of the bubble without its tip, `tip` the height of the
 * tip. Returns `{ left, top, below, tipX }`; `tipX` is the tip center from the bubble left.
 */
export function placeBubble(anchor, size, bounds, tip = 20, margin = 6) {
  const centerX = anchor.x + anchor.w / 2;
  const roomAbove = anchor.y - bounds.y;
  const roomBelow = bounds.y + bounds.h - (anchor.y + anchor.h);
  const below = roomAbove < size.h + tip + margin && roomBelow > roomAbove;
  const minLeft = bounds.x + margin;
  const maxLeft = Math.max(minLeft, bounds.x + bounds.w - size.w - margin);
  const left = Math.min(maxLeft, Math.max(minLeft, centerX - size.w / 2));
  const rawTop = below ? anchor.y + anchor.h * 0.8 + tip : anchor.y + anchor.h * 0.2 - tip - size.h;
  const top = Math.min(bounds.y + bounds.h - size.h - margin, Math.max(bounds.y + margin, rawTop));
  const tipX = Math.min(size.w - 18, Math.max(18, centerX - left));
  return { left, top, below, tipX };
}

// Input.

/**
 * Whether the key event `event` (`code`, `key`, `shiftKey`, `ctrlKey`) is the chord
 * `symbol` of the core (`WebChord.symbol`, for example "key/KeyW", "shift+key/KeyW" or
 * "char/m").
 */
export function chordMatches(symbol, event) {
  if (!symbol) return false;
  let rest = symbol;
  const ctrl = rest.startsWith("ctrl+");
  if (ctrl) rest = rest.slice(5);
  const shift = rest.startsWith("shift+");
  if (shift) rest = rest.slice(6);
  if (Boolean(event.ctrlKey) !== ctrl || Boolean(event.shiftKey) !== shift) return false;
  const [device, name] = rest.split("/");
  if (device === "key") return event.code === name;
  if (device === "char") return String(event.key ?? "").toLowerCase() === name;
  return false;
}

/** The gamepad buttons of the standard mapping (W3C Gamepad). */
export const PAD_BUTTONS = Object.freeze({ SOUTH: 0, EAST: 1, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 });

/**
 * The selection direction of a gamepad (a key of DIRECTIONS) or null: the D-pad first, then
 * the left stick past `threshold`, on its larger axis. `pressed` is one boolean per button.
 */
export function padDirection(pressed, axes, threshold = 0.5) {
  if (pressed[PAD_BUTTONS.UP]) return "up";
  if (pressed[PAD_BUTTONS.DOWN]) return "down";
  if (pressed[PAD_BUTTONS.LEFT]) return "left";
  if (pressed[PAD_BUTTONS.RIGHT]) return "right";
  const [x = 0, y = 0] = axes;
  if (Math.max(Math.abs(x), Math.abs(y)) < threshold) return null;
  if (Math.abs(x) > Math.abs(y)) return x > 0 ? "right" : "left";
  return y > 0 ? "down" : "up";
}

/** The times of a held direction: the first step at once, the next after `delay` ms, then
 * one each `every` ms. `step(direction, now)` gives true when the selection moves. */
export function createRepeat(delay = 380, every = 130) {
  let held = null;
  let next = 0;
  return {
    step(direction, now) {
      if (direction !== held) {
        held = direction;
        next = now + delay;
        return direction !== null;
      }
      if (direction === null || now < next) return false;
      next = now + every;
      return true;
    },
  };
}

/** A string that changes when the drawing of the map changes (to skip a redraw). */
export function mapKeyString(map) {
  if (!map) return "";
  return [
    map.heroCell,
    ...map.cells.map((c) => `${c.zone ?? ""}:${c.visited ? 1 : 0}:${c.mark ?? ""}:${c.markDone ? 1 : 0}:${c.neededItem ?? ""}`),
  ].join("|");
}
