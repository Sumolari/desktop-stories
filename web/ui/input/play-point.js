// From a pointer position on the screen to a pixel of the play area of the core
// (`WebGame::play_area_pointer`, `use_selected_at`): 9 × 9 tiles of 32 pixels, (0, 0) at
// the top left of the clear view.

import { GAME_TILE, VIEW_TILES } from "../layout.js";

export const PLAY_AREA_PIXELS = GAME_TILE * VIEW_TILES;

/**
 * The play-area pixel under (`clientX`, `clientY`). `box` is the client rectangle of the
 * play region (getBoundingClientRect: it includes the CSS scale of the stage); `play` and
 * `view` are the rectangles of the layout in CSS px of the stage. A point in the fog ring
 * goes to the nearest pixel of the clear view, so the core never gets a point outside it.
 */
export function playAreaPixel(clientX, clientY, box, play, view) {
  const scale = box.width / play.w || 1;
  const toPixel = (client, boxStart, playStart, viewStart, viewSize) => {
    const css = (client - boxStart) / scale + playStart;
    const pixel = Math.floor(((css - viewStart) / viewSize) * PLAY_AREA_PIXELS);
    return Math.min(PLAY_AREA_PIXELS - 1, Math.max(0, pixel));
  };
  return {
    x: toPixel(clientX, box.left, play.x, view.x, view.w),
    y: toPixel(clientY, box.top, play.y, view.y, view.h),
  };
}
