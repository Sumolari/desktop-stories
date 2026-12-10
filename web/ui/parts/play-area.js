// The play area: one canvas over the clear view and the fog ring, with a backing store in
// device pixels (canvasGeometry). The fog renderer (fog/renderer.js) draws the ring style of
// the core around the clear view. The bubbles are not drawn here yet.

import { canvasGeometry } from "../geometry.js";
import { GAME_TILE, VIEW_TILES } from "../layout.js";
import { createFogRenderer } from "../fog/renderer.js";

export function createPlayArea() {
  const canvas = document.createElement("canvas");
  canvas.className = "play-canvas";
  const context = canvas.getContext("2d");
  const fog = createFogRenderer();
  let geometry = null;
  let scale = 1;
  let region = null;

  return {
    canvas,
    get geometry() {
      return geometry;
    },
    mount(element) {
      region = element;
      element.append(canvas);
    },
    layout(rect, layout) {
      if (!rect) return;
      const { play, view } = layout.rects;
      const dpr = layout.viewport.dpr;
      geometry = canvasGeometry(play, view, dpr);
      scale = layout.tile.devicePxPerGamePx;
      canvas.width = geometry.device.w;
      canvas.height = geometry.device.h;
      Object.assign(canvas.style, {
        left: `${geometry.css.x - play.x}px`,
        top: `${geometry.css.y - play.y}px`,
        width: `${geometry.css.w}px`,
        height: `${geometry.css.h}px`,
      });
      fog.resize({ width: canvas.width, height: canvas.height, view: geometry.viewInCanvas, block: scale, dpr });
    },
    frame({ core }, changed) {
      region.style.cursor = core.hidesCursor() ? "none" : "";
      if (!changed || !geometry) return;
      const ring = core.playAreaRing();
      if (!ring) {
        // No picture yet: the clear view shows as a black square.
        const side = VIEW_TILES * GAME_TILE * scale;
        context.clearRect(0, 0, canvas.width, canvas.height);
        context.fillStyle = "#000";
        context.fillRect(geometry.viewInCanvas.x, geometry.viewInCanvas.y, side, side);
        return;
      }
      fog.draw(context, ring);
    },
  };
}
