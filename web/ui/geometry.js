// Pure helpers between the layout (computeLayout) and the page: the canvas of the play area
// in device pixels, and the layout for a window that is too small.

import { computeLayout, LAYOUTS } from "./layout.js";

const EPSILON = 1e-6;

/**
 * The canvas that covers `play` (the clear view and the fog ring). Its backing store has
 * whole device pixels and starts on a device pixel, so the pixel art stays sharp: the CSS
 * size is the device size divided by `dpr`. `view` starts on a device pixel (computeLayout
 * snaps it), so `viewInCanvas` is a whole number of device pixels.
 */
export function canvasGeometry(play, view, dpr) {
  const left = Math.floor(play.x * dpr + EPSILON);
  const top = Math.floor(play.y * dpr + EPSILON);
  const right = Math.ceil((play.x + play.w) * dpr - EPSILON);
  const bottom = Math.ceil((play.y + play.h) * dpr - EPSILON);
  return {
    css: { x: left / dpr, y: top / dpr, w: (right - left) / dpr, h: (bottom - top) / dpr },
    device: { w: right - left, h: bottom - top },
    viewInCanvas: { x: Math.round(view.x * dpr) - left, y: Math.round(view.y * dpr) - top },
  };
}

/** The steps of the scale for a window that is too small: 5 % smaller each time, down to 10 %. */
const FALLBACK_STEP = 0.95;
const FALLBACK_MIN_SCALE = 0.1;

/**
 * The layout for a window that is too small, when the player continues with smaller tiles.
 * The page lays out a larger virtual viewport (the real one divided by `scale`) with the real
 * DPR, and shows it with a CSS scale of `scale`. So the tiles are smaller than 32 device px
 * and are not whole multiples of it: this case is not supported. Returns null when no scale
 * works.
 */
export function fallbackLayout({ width, height, dpr = 1, input = "keyboard", safeArea = {} }) {
  for (let scale = FALLBACK_STEP; scale >= FALLBACK_MIN_SCALE; scale *= FALLBACK_STEP) {
    const inset = Object.fromEntries(Object.entries(safeArea).map(([side, value]) => [side, value / scale]));
    const layout = computeLayout({ width: width / scale, height: height / scale, dpr, input, safeArea: inset });
    if (layout.kind !== LAYOUTS.NOT_SUPPORTED) return { layout, scale };
  }
  return null;
}
