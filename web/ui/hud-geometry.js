// Pure helpers of the HUD parts (health, inventory, corner buttons, speech bubble): the
// health meter, the item layout for each layout kind, the scroll that keeps an item in view,
// the map from page points to play-area pixels, and the place of the speech bubble. No DOM.

import { GAME_TILE, LAYOUTS, VIEW_TILES } from "./layout.js";

/** The width and height of the play area of the game, in game pixels. */
export const PLAY_AREA_PIXELS = GAME_TILE * VIEW_TILES;

/** The meter colors of the original (`METER_COLORS` and `STATIC_COLORS` in
 * crates/da-render/src/window.rs): for each level, the damage color and the color of the
 * part that is not damaged. */
export const METER_COLORS = Object.freeze([
  Object.freeze({ damage: "#FFFF00", rest: "#00FF00" }),
  Object.freeze({ damage: "#FF0000", rest: "#FFFF00" }),
  Object.freeze({ damage: "#000000", rest: "#FF0000" }),
]);

const POINTS_PER_LEVEL = 100;
const HEALTH_WORDS = Object.freeze(["Healthy", "Hurt", "Badly hurt"]);

/**
 * The health meter for the `health_level` (1 to 3) and `health_points` (damage in the
 * level, 0 to 100) of the core. The damage arc starts at the top and grows clockwise, as in
 * the original. `percent` is the health that is left, of the 3 levels together.
 */
export function healthState(level, points) {
  const index = Math.min(Math.max(Math.trunc(level) - 1, 0), METER_COLORS.length - 1);
  const inLevel = Math.min(Math.max(points, 0), POINTS_PER_LEVEL);
  const damage = index * POINTS_PER_LEVEL + inLevel;
  const total = METER_COLORS.length * POINTS_PER_LEVEL;
  return {
    ...METER_COLORS[index],
    damageFraction: inLevel / POINTS_PER_LEVEL,
    percent: Math.min(100, Math.max(0, Math.round(100 - (100 * damage) / total))),
    word: HEALTH_WORDS[index],
  };
}

/** Layout kinds with item names in the inventory, and the number of columns. */
const NAMED_COLUMNS = Object.freeze({
  [LAYOUTS.TWO_COLUMNS]: 1,
  [LAYOUTS.THREE_COLUMNS]: 1,
  [LAYOUTS.TOUCH_LANDSCAPE]: 1,
  [LAYOUTS.TABLET_LANDSCAPE]: 1,
  [LAYOUTS.TABLET_PORTRAIT]: 3,
});
/** Phone portrait layouts: one row of item tiles that scrolls to the side. */
const ROW_KINDS = new Set([LAYOUTS.PORTRAIT, LAYOUTS.PORTRAIT_SCALED, LAYOUTS.COMPACT_PORTRAIT]);

/**
 * How the inventory shows the items for a layout: `{ named, columns, row }`. `named`: rows
 * with the item names; else icon tiles with the name in a tooltip. `row`: one row that
 * scrolls to the side (phone portrait); else a grid of `columns` that scrolls down.
 */
export function inventoryMode(layout) {
  const kind = layout?.kind;
  if (kind in NAMED_COLUMNS) return { named: true, columns: NAMED_COLUMNS[kind], row: false };
  if (ROW_KINDS.has(kind)) return { named: false, columns: 0, row: true };
  return { named: false, columns: layout?.inventoryColumns ?? 2, row: false };
}

/** The size of the square icon tiles that fill `width` with `columns` and equal gaps. */
export function tileSide(width, columns, gap) {
  return Math.max(0, Math.floor((width - (columns - 1) * gap) / columns));
}

/**
 * The scroll position that shows the item span [`start`, `start` + `size`) in a view of
 * `viewSize` that is at `scroll` now. It changes the scroll as little as possible.
 */
export function scrollToShow(start, size, viewSize, scroll) {
  if (start < scroll) return start;
  if (start + size > scroll + viewSize) return Math.max(0, start + size - viewSize);
  return scroll;
}

/**
 * The play-area pixel (0 to 287 on each axis) under a page point, or null outside the clear
 * view. `box` is the client rectangle of the play region (getBoundingClientRect); `play` and
 * `view` are the rectangles of the layout, in CSS px of the stage. The ratio of `box` to
 * `play` includes the scale of the stage (fallback layout).
 */
export function clientToGame(clientX, clientY, box, play, view) {
  const ratio = play.w / box.width;
  const x = ((clientX - box.left) * ratio - (view.x - play.x)) * (PLAY_AREA_PIXELS / view.w);
  const y = ((clientY - box.top) * ratio - (view.y - play.y)) * (PLAY_AREA_PIXELS / view.h);
  if (x < 0 || y < 0 || x >= PLAY_AREA_PIXELS || y >= PLAY_AREA_PIXELS) return null;
  return { x: Math.floor(x), y: Math.floor(y) };
}

/** The stage point (CSS px) of a play-area pixel. */
export function gameToStage(x, y, view) {
  return { x: view.x + (x * view.w) / PLAY_AREA_PIXELS, y: view.y + (y * view.h) / PLAY_AREA_PIXELS };
}

/**
 * The place of the speech bubble: its top-left corner, whether it is under the anchor, and
 * the x of the chevron tip in the bubble. The bubble goes above the anchor when it fits in
 * `bounds`, else under it. It stays inside `bounds` on the x axis; the chevron tip stays on
 * the anchor, at least `tipInset` from the bubble sides.
 */
export function placeBubble({ anchor, size, bounds, chevron, tipInset, tipFromLeft }) {
  const above = anchor.y - chevron - size.h;
  const below = above < bounds.y;
  const top = below ? anchor.y + chevron : above;
  const maxLeft = bounds.x + bounds.w - size.w;
  const left = Math.max(bounds.x, Math.min(anchor.x - tipFromLeft, maxLeft));
  const tipX = Math.max(tipInset, Math.min(anchor.x - left, size.w - tipInset));
  return { left, top, below, tipX };
}

/**
 * The text split into parts, where words of 3 or more capital letters are marked (`caps`)
 * for the highlight of the journal and the bubbles.
 */
export function splitCaps(text) {
  const parts = [];
  const pattern = /(?<!\p{L})\p{Lu}{3,}(?!\p{L})/gu;
  let last = 0;
  for (const match of text.matchAll(pattern)) {
    if (match.index > last) parts.push({ text: text.slice(last, match.index), caps: false });
    parts.push({ text: match[0], caps: true });
    last = match.index + match[0].length;
  }
  if (last < text.length) parts.push({ text: text.slice(last), caps: false });
  return parts;
}

/** The scroll position of a text box that matches the line `scroll` of `lastScroll` of the
 * bubble of the core: the core scrolls by lines of the original bubble. */
export function scrollFromLines(scroll, lastScroll, maxScroll) {
  if (lastScroll <= 0 || maxScroll <= 0) return 0;
  return Math.round((Math.min(scroll, lastScroll) / lastScroll) * maxScroll);
}
