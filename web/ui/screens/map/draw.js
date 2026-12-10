// The drawing of the world maps on a canvas, for the full map screen (screen.js) and the
// map section of the journal. Style B "Terrain chart" (answer 12): each zone is one flat
// terrain color (answer 41, `terrain` of the core), each zone that the hero did not visit is
// gray hatching (answer 14), with the marks of the journal catalog "Map cells and markers"
// (JournalSections.dc.html, docs/ui-rework/mockups/journalfull.js `cellMarkup`).
//
// API (all sizes in CSS px):
//   const painter = createMapPainter(core);
//   painter.draw(canvas, map, { cellSize, focus, miniatures, dpr })
//       Draws `map` (core.worldMap()) on `canvas` and sets the canvas size to side ×
//       cellSize. `focus`: the place of the selected cell (a ring), or -1. `miniatures`:
//       the real zone pictures in place of the terrain colors (see realMiniatures).
//   painter.drawSample(canvas, view, size, { hero, dpr })
//       One cell of `size` px for a map key or a bubble: `view` as cellView or mapKey
//       give it; `hero: true` draws the hero pin only.
//   painter.palette
//       The CSS colors of the terrains by name, with "neutral" for the key.
//   realMiniatures(), setRealMiniatures(on), onMapSettingsChange(listener)
//       The debug switch "real zone pictures" (answer 42). It has an effect only in
//       debug mode.
// The pure helpers of model.js (cellView, bubbleInfo, mapKey, fitCellSize, cellAt,
// cellRect, moveFocus, placeBubble) come from this module too.

import { isDebug, onDebugChange } from "../../debug.js";
import { cellRect, cellView, SYMBOLS } from "./model.js";

export {
  bubbleInfo,
  cellAt,
  cellRect,
  cellView,
  DIRECTIONS,
  fitCellSize,
  mapKey,
  mapKeyString,
  moveFocus,
  placeBubble,
  placeTitle,
  SYMBOLS,
} from "./model.js";

const INK = "#2A1D10";
const GOLD = "#D9A441";
const RUST = "#7A3E1C";
const DISC = "#F3E6C4";
const LIGHT = "#F2E8D5";
const UNVISITED_PAPER = "#E6D3A8";
const UNVISITED_INK = "rgba(150, 144, 134, 0.4)";
const CELL_LINE = "rgba(42, 29, 16, 0.18)";
const GRID_LINE = "rgba(74, 53, 32, 0.10)";

/** The terrain colors of decisions/journal.md, for a build of web/pkg without `terrains`. */
const FALLBACK_TERRAINS = Object.freeze({
  forest: "#4F6B2C",
  scrub: "#8C8A3E",
  sand: "#C9A35A",
  water: "#3F7A78",
});
const NEUTRAL = "#A39A86";

/** The pixels per tile of the real zone pictures: a 9 × 9 zone is 72 px. */
const MINIATURE_PIXELS_PER_TILE = 8;

// The ink symbols in a 24 × 24 box (journalfull.js `inkSymbols`).
const STAR_POINTS = Array.from({ length: 10 }, (_, i) => {
  const r = i % 2 ? 3.6 : 8.6;
  const a = (Math.PI / 5) * i - Math.PI / 2;
  return [12 + r * Math.cos(a), 12.6 + r * Math.sin(a)];
});
const SYMBOL_PATHS = Object.freeze({
  [SYMBOLS.TOWN]: { fill: "M18.6 12a6.6 6.6 0 1 1-13.2 0a6.6 6.6 0 1 1 13.2 0z", width: 2.6 },
  [SYMBOLS.PUZZLE]: { fill: "M5 8.5h5a2.2 2.2 0 1 1 4 0h5v4a2.2 2.2 0 1 0 0 4v3H5z", width: 1.8 },
  [SYMBOLS.PASSAGE]: { fill: "M7.5 19.5V5h9v14.5", line: "M5 19.5h14", width: 1.8 },
  [SYMBOLS.GOAL]: { fill: `M${STAR_POINTS.map(([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`).join("L")}z`, width: 1.6 },
  [SYMBOLS.TELEPORTER]: {
    fill: "M12 9.6 8.8 5.6h6.4zM12 14.4l-3.2 4h6.4zM9.6 12l-4-3.2v6.4zM14.4 12l4-3.2v6.4z",
    width: 1.4,
  },
});
// The hero pin in a 26 × 34 box (mapfull.js).
const PIN_PATH = "M13 33C13 33 2 19 2 12a11 11 0 0 1 22 0c0 7-11 21-11 21z";

const paths = new Map();
const path2d = (d) => {
  if (!paths.has(d)) paths.set(d, new Path2D(d));
  return paths.get(d);
};

// The debug switch of the real zone pictures.

const SETTINGS_KEY = "da-web.map-miniatures";
const settingsListeners = new Set();
let miniaturesWanted = globalThis.localStorage?.getItem(SETTINGS_KEY) === "1";

/** The maps show the real zone pictures: debug mode and the debug switch are on. */
export const realMiniatures = () => isDebug() && miniaturesWanted;

/** The state of the debug switch, also outside debug mode. */
export const realMiniaturesWanted = () => miniaturesWanted;

export function setRealMiniatures(on) {
  miniaturesWanted = Boolean(on);
  globalThis.localStorage?.setItem(SETTINGS_KEY, miniaturesWanted ? "1" : "0");
  for (const listener of settingsListeners) listener();
}

/** Calls `listener()` after each change of `realMiniatures()`. Returns a function that
 * stops the calls. */
export function onMapSettingsChange(listener) {
  settingsListeners.add(listener);
  return () => settingsListeners.delete(listener);
}
onDebugChange(() => {
  for (const listener of settingsListeners) listener();
});

/** The terrain colors as CSS colors by name, with "neutral". */
function terrainPalette(core) {
  const palette = { ...FALLBACK_TERRAINS, neutral: NEUTRAL };
  for (const { name, rgb } of core.terrains?.() ?? []) palette[name] = `rgb(${rgb.join(", ")})`;
  return palette;
}

/** Diagonal stripes of `color` in the rectangle, `width` px wide each `period` px. */
function stripes(ctx, x, y, w, h, color, width, period) {
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, w, h);
  ctx.clip();
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.beginPath();
  for (let k = -h; k < w + h; k += period) {
    ctx.moveTo(x + k, y + h);
    ctx.lineTo(x + k + h, y);
  }
  ctx.stroke();
  ctx.restore();
}

/** The hatched band of a blocked (or opened) way on one side of the cell. */
function edgeBands(ctx, x, y, c, edge) {
  const t = Math.max(4, c * 0.15);
  const bands = edge.open
    ? [
        [0, c * 0.26],
        [c * 0.74, c * 0.26],
      ]
    : [[0, c]];
  for (const [from, length] of bands) {
    let rect;
    if (edge.side === "top") rect = [x + from, y, length, t];
    else if (edge.side === "bottom") rect = [x + from, y + c - t, length, t];
    else if (edge.side === "left") rect = [x, y + from, t, length];
    else rect = [x + c - t, y + from, t, length];
    const [bx, by, bw, bh] = rect;
    ctx.fillStyle = DISC;
    ctx.fillRect(bx, by, bw, bh);
    stripes(ctx, bx, by, bw, bh, INK, 1.6, 3.6);
    ctx.strokeStyle = INK;
    ctx.lineWidth = 1;
    ctx.strokeRect(bx + 0.5, by + 0.5, bw - 1, bh - 1);
  }
}

/** The ink symbol on a paper disc in the top left of the cell. */
function symbolDisc(ctx, x, y, c, symbol, filled) {
  const shape = SYMBOL_PATHS[symbol];
  if (!shape) return;
  const r = Math.round(c * 0.4) / 2;
  const cx = x + Math.round(c * 0.05) + r;
  const cy = y + Math.round(c * 0.05) + r;
  ctx.save();
  ctx.shadowColor = "rgba(0, 0, 0, 0.35)";
  ctx.shadowBlur = 2;
  ctx.shadowOffsetY = 1;
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fillStyle = DISC;
  ctx.fill();
  ctx.restore();
  ctx.beginPath();
  ctx.arc(cx, cy, r + 0.75, 0, Math.PI * 2);
  ctx.strokeStyle = INK;
  ctx.lineWidth = 1.5;
  ctx.stroke();
  const size = r * 2 * 0.82;
  const k = size / 24;
  ctx.save();
  ctx.translate(cx - size / 2, cy - size / 2);
  ctx.scale(k, k);
  ctx.strokeStyle = INK;
  ctx.fillStyle = INK;
  ctx.lineJoin = "round";
  ctx.lineWidth = shape.width;
  if (filled) ctx.fill(path2d(shape.fill));
  ctx.stroke(path2d(shape.fill));
  if (shape.line) ctx.stroke(path2d(shape.line));
  ctx.restore();
}

/** The gold hero pin in the top right of the cell. */
function heroPin(ctx, x, y, c) {
  const h = Math.max(10, c * 0.42);
  pin(ctx, x + c - (26 * h) / 34 - c * 0.06, y + c * 0.04, h);
}

/** The hero pin with its top left at (left, top), `h` px high. */
function pin(ctx, left, top, h) {
  const k = h / 34;
  ctx.save();
  ctx.translate(left, top);
  ctx.scale(k, k);
  ctx.shadowColor = "rgba(0, 0, 0, 0.45)";
  ctx.shadowBlur = 3;
  ctx.shadowOffsetY = 2;
  ctx.fillStyle = GOLD;
  ctx.fill(path2d(PIN_PATH));
  ctx.shadowColor = "transparent";
  ctx.strokeStyle = INK;
  ctx.lineWidth = 2.4;
  ctx.stroke(path2d(PIN_PATH));
  ctx.beginPath();
  ctx.arc(13, 12, 4.5, 0, Math.PI * 2);
  ctx.fillStyle = LIGHT;
  ctx.fill();
  ctx.restore();
}

/** The "!" seal in the bottom right of a visited cell that needs an item. */
function seal(ctx, x, y, c) {
  const r = Math.max(5, c * 0.16);
  const cx = x + c - r - c * 0.06;
  const cy = y + c - r - c * 0.06;
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fillStyle = RUST;
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = 1.2;
  ctx.stroke();
  ctx.fillStyle = LIGHT;
  ctx.font = `700 ${Math.round(r * 1.5)}px "Josefin Sans", system-ui, sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText("!", cx, cy + r * 0.12);
}

/** The ring of the selected cell. */
function focusRing(ctx, x, y, c) {
  ctx.save();
  ctx.shadowColor = "rgba(242, 232, 213, 0.8)";
  ctx.shadowBlur = 8;
  ctx.strokeStyle = LIGHT;
  ctx.lineWidth = 2;
  ctx.strokeRect(x + 1, y + 1, c - 2, c - 2);
  ctx.restore();
  ctx.strokeStyle = INK;
  ctx.lineWidth = 2.5;
  ctx.strokeRect(x + 3.25, y + 3.25, c - 6.5, c - 6.5);
}

/** Sets the size of `canvas` to `width` × `height` CSS px at `dpr` and gives its context,
 * scaled to CSS px. */
function prepare(canvas, width, height, dpr) {
  const pixelWidth = Math.round(width * dpr);
  const pixelHeight = Math.round(height * dpr);
  if (canvas.width !== pixelWidth) canvas.width = pixelWidth;
  if (canvas.height !== pixelHeight) canvas.height = pixelHeight;
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  return ctx;
}

export function createMapPainter(core) {
  const palette = terrainPalette(core);
  const pictures = new Map();

  /** The real picture of `zone` as a canvas, or null. */
  function miniature(zone) {
    if (!pictures.has(zone)) {
      const image = core.zoneMiniature?.(zone, MINIATURE_PIXELS_PER_TILE) ?? null;
      let canvas = null;
      if (image && typeof document !== "undefined") {
        canvas = document.createElement("canvas");
        canvas.width = image.width;
        canvas.height = image.height;
        canvas.getContext("2d").putImageData(image, 0, 0);
      }
      pictures.set(zone, canvas);
    }
    return pictures.get(zone);
  }

  /** The ground of one cell: terrain color, real picture, or hatching. */
  function ground(ctx, x, y, c, view, picture) {
    if (picture) {
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(picture, x, y, c, c);
    } else if (view.visited) {
      ctx.fillStyle = palette[view.terrain] ?? palette.neutral;
      ctx.fillRect(x, y, c, c);
    } else {
      ctx.fillStyle = UNVISITED_PAPER;
      ctx.fillRect(x, y, c, c);
    }
    if (!view.visited) {
      const k = Math.max(1, c / 40);
      stripes(ctx, x, y, c, c, UNVISITED_INK, 3 * k, 6 * k * Math.SQRT2);
    }
    ctx.strokeStyle = CELL_LINE;
    ctx.lineWidth = 1;
    ctx.strokeRect(x + 0.5, y + 0.5, c - 1, c - 1);
  }

  function marks(ctx, x, y, c, view) {
    if (view.edge) edgeBands(ctx, x, y, c, view.edge);
    if (view.symbol) symbolDisc(ctx, x, y, c, view.symbol, view.filled);
    if (view.seal) seal(ctx, x, y, c);
  }

  return {
    palette,
    draw(canvas, map, { cellSize, focus = -1, miniatures = false, dpr = globalThis.devicePixelRatio || 1 } = {}) {
      const { side, cells } = map;
      const size = side * cellSize;
      const ctx = prepare(canvas, size, size, dpr);
      ctx.strokeStyle = GRID_LINE;
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let i = 0; i <= side; i += 1) {
        const at = Math.min(size - 0.5, i * cellSize + 0.5);
        ctx.moveTo(at, 0);
        ctx.lineTo(at, size);
        ctx.moveTo(0, at);
        ctx.lineTo(size, at);
      }
      ctx.stroke();
      cells.forEach((cell, index) => {
        const view = cellView(cell);
        if (!view.zone) return;
        const { x, y } = cellRect(index, cellSize, side);
        ground(ctx, x, y, cellSize, view, miniatures ? miniature(cell.zone) : null);
        marks(ctx, x, y, cellSize, view);
      });
      if (map.heroCell >= 0 && map.heroCell < cells.length) {
        const { x, y } = cellRect(map.heroCell, cellSize, side);
        heroPin(ctx, x, y, cellSize);
      }
      if (focus >= 0 && focus < cells.length) {
        const { x, y } = cellRect(focus, cellSize, side);
        focusRing(ctx, x, y, cellSize);
      }
    },
    drawSample(canvas, view, size, { hero = false, dpr = globalThis.devicePixelRatio || 1 } = {}) {
      const ctx = prepare(canvas, size, size, dpr);
      if (hero) {
        const h = size * 0.86;
        pin(ctx, (size - (26 * h) / 34) / 2, size * 0.07, h);
        return;
      }
      ground(ctx, 0, 0, size, view, null);
      ctx.strokeStyle = "rgba(42, 29, 16, 0.45)";
      ctx.strokeRect(0.5, 0.5, size - 1, size - 1);
      marks(ctx, 0, 0, size, view);
    },
  };
}
