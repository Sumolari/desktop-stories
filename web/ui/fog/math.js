// Pure helpers of the fog ring (no DOM): the late fade, the dissolve masks, and the regions
// of the ring for each edge of the zone. All sizes are in device pixels of the play-area
// canvas. `block` is one game pixel (device px per game px), `tile` is one game tile.
//
// The look comes from docs/ui-rework/decisions/play-area-and-hud.md (fog, late fade, pixel
// dissolve, walls) and layout-and-scaling.md (fog ring of 0.5 to 1 tile, fade over the outer
// 0.55 tile).

import { GAME_TILE, FOG } from "../layout.js";

export const FOG_LOOK = Object.freeze({
  /** The late fade: 35 % strength at 30/55 of the fade length from the outer border. */
  kneeOfFade: 0.3 / 0.55,
  strengthAtKnee: 0.35,
  /** The fade length is at most this part of a tile, and never more than the ring width. */
  fadeOfTile: FOG.fade,
  /** The irregular border: the fade starts up to this part of its length further in. */
  jitterOfFade: 0.2,
  /** The jitter changes smoothly over this many game pixels along the border. */
  jitterPeriod: 6,
  /** The color of the next tiles dissolves into the sepia fog over this part of a tile. */
  colorOfTile: 0.3,
  seed: 0x5eed,
});

/** The strength of the late fade at `distance` from the outer border, for a fade `length`. */
export function lateFade(distance, length) {
  if (!(length > 0) || distance >= length) return 1;
  if (distance <= 0) return 0;
  const t = distance / length;
  const { kneeOfFade: knee, strengthAtKnee: atKnee } = FOG_LOOK;
  return t < knee ? (atKnee * t) / knee : atKnee + ((1 - atKnee) * (t - knee)) / (1 - knee);
}

/** A number in [0, 1) for integer coordinates; the same inputs give the same number. */
export function hash01(x, y, seed) {
  let h = Math.imul(x | 0, 0x27d4eb2d) ^ Math.imul(y | 0, 0x165667b1) ^ Math.imul(seed | 0, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

/** Smooth noise in [0, 1) along one axis, with one random value each `period` steps. */
function smoothNoise(t, period, seed) {
  const step = Math.floor(t / period);
  const f = t / period - step;
  const s = f * f * (3 - 2 * f);
  return hash01(step, 0, seed) * (1 - s) + hash01(step + 1, 0, seed) * s;
}

/** The ring width on each side of the view: the canvas cuts the ring (layout.js). */
export function bands(width, height, view) {
  return {
    left: view.x,
    top: view.y,
    right: width - view.x - view.size,
    bottom: height - view.y - view.size,
  };
}

/** The fade length on each side: 0.55 tile, or the whole ring when it is narrower. */
export function fadeLengths(ringBands, tile) {
  const length = (band) => Math.max(0, Math.min(FOG_LOOK.fadeOfTile * tile, band));
  return {
    left: length(ringBands.left),
    top: length(ringBands.top),
    right: length(ringBands.right),
    bottom: length(ringBands.bottom),
  };
}

/**
 * The block grid that covers the canvas: one block for each game pixel, on the grid of the
 * view. Block (0, 0) has its top-left corner at canvas (x, y), which can be outside the
 * canvas when the canvas cuts the ring inside a block. The view starts at block
 * (viewColumn, viewRow).
 */
export function blockGrid({ width, height, view, block }) {
  const viewColumn = Math.ceil(view.x / block);
  const viewRow = Math.ceil(view.y / block);
  const x = view.x - viewColumn * block;
  const y = view.y - viewRow * block;
  return {
    x,
    y,
    viewColumn,
    viewRow,
    columns: Math.ceil((width - x) / block),
    rows: Math.ceil((height - y) / block),
  };
}

/**
 * The two dissolve masks of the ring, one alpha byte (0 or 255) for each block of
 * `blockGrid` (row by row):
 * - `fog`: the parchment fog. Full in the inner part of the ring, then the late fade on both
 *   axes as random blocks that drop out toward the outer border, with an irregular border.
 * - `color`: the tiles in color next to the view; they dissolve into the sepia fog.
 * The fade uses the distance of the outer side of each block to the canvas border, so the
 * blocks on the border are always out. The
 * view is 0 in both masks. The masks depend only on the arguments, so they do not flicker.
 */
export function fogMasks({ width, height, view, block, tile, seed = FOG_LOOK.seed }) {
  const grid = blockGrid({ width, height, view, block });
  const fog = new Uint8ClampedArray(grid.columns * grid.rows);
  const color = new Uint8ClampedArray(grid.columns * grid.rows);
  const lengths = fadeLengths(bands(width, height, view), tile);
  const colorLength = FOG_LOOK.colorOfTile * tile;
  const viewRight = view.x + view.size;
  const viewBottom = view.y + view.size;
  const jitter = (along, length, sideSeed) =>
    FOG_LOOK.jitterOfFade * length * smoothNoise(along, FOG_LOOK.jitterPeriod, seed + sideSeed);
  /** The fade on one axis for the block from `start` to `end`, with the jitter of that side. */
  const fadeOnAxis = (start, end, low, high, size, lengthLow, lengthHigh, along, seeds) => {
    if (end <= low) return lateFade(start - jitter(along, lengthLow, seeds[0]), lengthLow);
    if (start >= high) return lateFade(size - end - jitter(along, lengthHigh, seeds[1]), lengthHigh);
    return 1;
  };
  for (let row = 0; row < grid.rows; row += 1) {
    const by = row - grid.viewRow;
    const top = Math.max(0, grid.y + row * block);
    const bottom = Math.min(height, grid.y + (row + 1) * block);
    const centerY = (top + bottom) / 2;
    for (let column = 0; column < grid.columns; column += 1) {
      const bx = column - grid.viewColumn;
      const left = Math.max(0, grid.x + column * block);
      const right = Math.min(width, grid.x + (column + 1) * block);
      const centerX = (left + right) / 2;
      const inView = centerX >= view.x && centerX < viewRight && centerY >= view.y && centerY < viewBottom;
      if (inView) continue;
      const strength =
        fadeOnAxis(left, right, view.x, viewRight, width, lengths.left, lengths.right, by, [1, 2]) *
        fadeOnAxis(top, bottom, view.y, viewBottom, height, lengths.top, lengths.bottom, bx, [3, 4]);
      if (hash01(bx, by, seed) >= strength) continue;
      const index = row * grid.columns + column;
      fog[index] = 255;
      const outX = Math.max(view.x - centerX, centerX - viewRight, 0);
      const outY = Math.max(view.y - centerY, centerY - viewBottom, 0);
      if (hash01(bx, by, seed + 7) < 1 - Math.hypot(outX, outY) / colorLength) color[index] = 255;
    }
  }
  return { grid, fog, color };
}

const rect = (x, y, w, h) => ({ x, y, w: Math.max(0, w), h: Math.max(0, h) });

/** The parts of `r` outside `view`: at most 4 rectangles that do not overlap. */
export function outsideView(r, view) {
  const right = r.x + r.w;
  const bottom = r.y + r.h;
  const viewRight = view.x + view.size;
  const viewBottom = view.y + view.size;
  const middleTop = Math.max(r.y, view.y);
  const middleBottom = Math.min(bottom, viewBottom);
  const parts = [
    rect(r.x, r.y, r.w, Math.min(bottom, view.y) - r.y),
    rect(r.x, Math.max(r.y, viewBottom), r.w, bottom - Math.max(r.y, viewBottom)),
    rect(r.x, middleTop, Math.min(right, view.x) - r.x, middleBottom - middleTop),
    rect(Math.max(r.x, viewRight), middleTop, right - Math.max(r.x, viewRight), middleBottom - middleTop),
  ];
  return parts.filter((part) => part.w > 0 && part.h > 0);
}

/** The edge names of the core (`RingZone`), by side of the ring. */
export const EDGES = Object.freeze({
  CONTINUES: "zone-continues",
  NEXT_ZONE: "next-zone",
  WALL: "wall",
  CLOSED: "closed",
});

const SIDES = Object.freeze([
  ["top", "edge_up"],
  ["bottom", "edge_down"],
  ["left", "edge_left"],
  ["right", "edge_right"],
]);

/**
 * Where the fog, the walls, the black bars and the border lines go, in canvas pixels.
 * `zone` is the zone of the core, in pixels of the ring picture. `ring` is the canvas
 * position of the top-left pixel of the ring picture, and `block` its scale.
 * - `fog`: the rectangle that has fog; a wall or a black bar cuts it at the zone border.
 * - `walls` and `closed`: `{ side, rect, border }` for each side with that edge; `border` is
 *   the canvas coordinate of the zone border on that side.
 * - `lines`: `{ side, border }` for each side with a next zone.
 */
export function ringRegions({ zone, ring, block, width, height }) {
  const border = {
    left: ring.x + zone.left * block,
    right: ring.x + zone.right * block,
    top: ring.y + zone.top * block,
    bottom: ring.y + zone.bottom * block,
  };
  const clampX = (x) => Math.min(width, Math.max(0, x));
  const clampY = (y) => Math.min(height, Math.max(0, y));
  const outside = {
    left: rect(0, 0, clampX(border.left), height),
    right: rect(clampX(border.right), 0, width - clampX(border.right), height),
    top: rect(0, 0, width, clampY(border.top)),
    bottom: rect(0, clampY(border.bottom), width, height - clampY(border.bottom)),
  };
  const cut = { left: 0, top: 0, right: width, bottom: height };
  const walls = [];
  const closed = [];
  const lines = [];
  for (const [side, key] of SIDES) {
    const edge = zone[key];
    if (edge === EDGES.WALL || edge === EDGES.CLOSED) {
      const clamp = side === "left" || side === "right" ? clampX : clampY;
      cut[side] = clamp(border[side]);
      (edge === EDGES.WALL ? walls : closed).push({ side, rect: outside[side], border: border[side] });
    } else if (edge === EDGES.NEXT_ZONE) {
      lines.push({ side, border: border[side] });
    }
  }
  return {
    fog: rect(cut.left, cut.top, cut.right - cut.left, cut.bottom - cut.top),
    walls,
    closed,
    lines,
  };
}

/** The size of a ring picture side, in game pixels: the view and one tile on each side. */
export const RING_PICTURE = 11 * GAME_TILE;
