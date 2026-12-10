// Draws the play area with its ring into the canvas of the play area: the clear 9 × 9 view
// with no change, and around it the fog, the walls and the black bars of the ring style
// (`play_area_ring` of the core, see core.js).
//
// The fog is made at the size of the game pixels (one block of `blockGrid` for each game
// pixel), then drawn once at the integer scale of the canvas. Each frame: the ring picture
// goes into small canvases (the picture with the fake corner tiles, and its sepia copy),
// and the fog, the color dissolve and the border lines are composed with two cached masks
// (fogMasks). A frame has no loop over pixels. The masks change only when the canvas, the
// view or the scale changes. The walls and the no-entry mark are drawn at the canvas size.

import { RING_PICTURE, fogMasks, outsideView, ringRegions } from "./math.js";
import { GAME_TILE, VIEW_TILES } from "../layout.js";

export const RING_STYLES = Object.freeze({
  FOG: "fog",
  ZONE_CHANGE: "zone-change",
  BLACK_BARS: "black-bars",
  EMPTY: "empty",
});

/** The look of the fog and the walls (boards Main, Edges and EdgeFade). The sizes are CSS px
 * for a tile of 64 CSS px; `cssScale` makes them smaller for smaller tiles. */
const LOOK = Object.freeze({
  parchment: "rgba(214, 196, 156, 0.94)",
  sepiaFilter: "grayscale(1) sepia(0.85) contrast(0.8) brightness(1.08)",
  sepiaAlpha: 0.62,
  borderLine: { color: "rgba(74, 53, 32, 0.85)", width: 2, dash: 6, gap: 4 },
  wall: { light: "#3A2F22", dark: "#241D16", stripe: 6, shadow: "#120F0B", shadowWidth: 4 },
  noEntry: { color: "#E8826A", size: 28, minSize: 18 },
  /** The fake corner tile: the tile across the corner, under the tile above or below it. */
  cornerDownAlpha: 0.5,
});

const SIDE_OF_VIEW = VIEW_TILES * GAME_TILE;
const isVertical = (side) => side === "left" || side === "right";

function makeCanvas(width = 1, height = 1) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

function clipTo(context, rects) {
  context.beginPath();
  for (const r of rects) context.rect(r.x, r.y, r.w, r.h);
  context.clip();
}

/** Keeps only the pixels of `context` where `mask` is opaque. */
function keepMask(context, mask) {
  context.globalCompositeOperation = "destination-in";
  context.drawImage(mask, 0, 0);
  context.globalCompositeOperation = "source-over";
}

/** Whether the 2D canvas applies CSS filters (`context.filter`). */
const canFilter = typeof CanvasRenderingContext2D !== "undefined" && "filter" in CanvasRenderingContext2D.prototype;

export function createFogRenderer() {
  const picture = makeCanvas(RING_PICTURE, RING_PICTURE);
  const pictureContext = picture.getContext("2d");
  const filled = makeCanvas(RING_PICTURE, RING_PICTURE);
  const filledContext = filled.getContext("2d");
  const sepia = makeCanvas(RING_PICTURE, RING_PICTURE);
  const sepiaContext = sepia.getContext("2d");
  const corner = makeCanvas(GAME_TILE, GAME_TILE);
  const cornerContext = corner.getContext("2d");
  // At the size of the block grid.
  const fogLayer = makeCanvas();
  const fogContext = fogLayer.getContext("2d");
  const workLayer = makeCanvas();
  const workContext = workLayer.getContext("2d");
  const fogMask = makeCanvas();
  const colorMask = makeCanvas();
  // At the size of the canvas.
  const wallLayer = makeCanvas();
  let size = null;

  /** Sets the canvas size, the view in it (device px), the scale (device px per game px)
   * and the device pixel ratio. */
  function resize({ width, height, view, block, dpr }) {
    const key = `${width}x${height}@${view.x},${view.y}/${block}/${dpr}`;
    if (size?.key === key) return;
    const tile = GAME_TILE * block;
    const viewRect = { x: view.x, y: view.y, size: SIDE_OF_VIEW * block };
    const masks = fogMasks({ width, height, view: viewRect, block, tile });
    const { grid } = masks;
    size = {
      key,
      width,
      height,
      view: viewRect,
      block,
      tile,
      dpr,
      grid,
      gridView: { x: grid.viewColumn, y: grid.viewRow, size: SIDE_OF_VIEW },
      cssScale: Math.min(1, tile / dpr / 64),
    };
    for (const layer of [fogLayer, workLayer, fogMask, colorMask]) {
      layer.width = grid.columns;
      layer.height = grid.rows;
    }
    putAlpha(fogMask, masks.fog);
    putAlpha(colorMask, masks.color);
    wallLayer.width = width;
    wallLayer.height = height;
    paintWall();
  }

  function putAlpha(canvas, alpha) {
    const image = new ImageData(canvas.width, canvas.height);
    for (let i = 0; i < alpha.length; i += 1) image.data[i * 4 + 3] = alpha[i];
    canvas.getContext("2d").putImageData(image, 0, 0);
  }

  /** The wall stripes at 45°, over the whole canvas, once for each size. */
  function paintWall() {
    const context = wallLayer.getContext("2d");
    const { width, height, dpr, cssScale } = size;
    const stripe = Math.max(1, LOOK.wall.stripe * cssScale * dpr);
    context.fillStyle = LOOK.wall.dark;
    context.fillRect(0, 0, width, height);
    context.fillStyle = LOOK.wall.light;
    // As `repeating-linear-gradient(45deg, light 0 6px, dark 6px 12px)`: stripes from the
    // top left to the bottom right, `stripe` wide across, one each 2 × `stripe`.
    const step = 2 * stripe * Math.SQRT2;
    const along = stripe * Math.SQRT2;
    for (let start = -height; start < width + height; start += step) {
      context.beginPath();
      context.moveTo(start, 0);
      context.lineTo(start + along, 0);
      context.lineTo(start + along + height, height);
      context.lineTo(start + height, height);
      context.closePath();
      context.fill();
    }
  }

  /** The ring picture, with a fake tile in each corner where the ring knows nothing: the
   * tile across the corner mirrored, under the tile above or below it mirrored. */
  function fillCorners() {
    filledContext.clearRect(0, 0, RING_PICTURE, RING_PICTURE);
    filledContext.drawImage(picture, 0, 0);
    const far = RING_PICTURE - GAME_TILE;
    for (const [x, y] of [[0, 0], [far, 0], [0, far], [far, far]]) {
      const acrossX = x === 0 ? GAME_TILE : far - GAME_TILE;
      const downY = y === 0 ? GAME_TILE : far - GAME_TILE;
      cornerContext.clearRect(0, 0, GAME_TILE, GAME_TILE);
      cornerContext.save();
      cornerContext.translate(GAME_TILE, 0);
      cornerContext.scale(-1, 1);
      cornerContext.drawImage(picture, acrossX, y, GAME_TILE, GAME_TILE, 0, 0, GAME_TILE, GAME_TILE);
      cornerContext.restore();
      cornerContext.save();
      cornerContext.globalAlpha = LOOK.cornerDownAlpha;
      cornerContext.translate(0, GAME_TILE);
      cornerContext.scale(1, -1);
      cornerContext.drawImage(picture, x, downY, GAME_TILE, GAME_TILE, 0, 0, GAME_TILE, GAME_TILE);
      cornerContext.restore();
      filledContext.globalCompositeOperation = "destination-over";
      filledContext.drawImage(corner, x, y);
      filledContext.globalCompositeOperation = "source-over";
    }
  }

  function makeSepia() {
    sepiaContext.clearRect(0, 0, RING_PICTURE, RING_PICTURE);
    if (canFilter) {
      sepiaContext.filter = LOOK.sepiaFilter;
      sepiaContext.drawImage(filled, 0, 0);
      sepiaContext.filter = "none";
      return;
    }
    // Without canvas filters: the brightness of the picture on a sepia color.
    sepiaContext.fillStyle = "#A89070";
    sepiaContext.fillRect(0, 0, RING_PICTURE, RING_PICTURE);
    sepiaContext.globalCompositeOperation = "luminosity";
    sepiaContext.drawImage(filled, 0, 0);
    keepMask(sepiaContext, filled);
  }

  /** Draws `source` (a ring picture) at the scale of the canvas, with its top-left pixel at
   * `origin`. */
  function drawRing(context, source, origin) {
    context.imageSmoothingEnabled = false;
    context.drawImage(source, origin.x, origin.y, RING_PICTURE * size.block, RING_PICTURE * size.block);
  }

  /** The dashed border lines, in blocks: in the next zone, next to the zone border. */
  function drawBorderLines(context, lines) {
    const { dpr, cssScale, block, grid } = size;
    const blocks = (cssPx) => Math.max(1, Math.round((cssPx * cssScale * dpr) / block));
    const width = blocks(LOOK.borderLine.width);
    const dash = blocks(LOOK.borderLine.dash);
    const step = dash + blocks(LOOK.borderLine.gap);
    context.fillStyle = LOOK.borderLine.color;
    for (const { side, border } of lines) {
      const across = side === "left" || side === "top" ? border - width : border;
      const length = isVertical(side) ? grid.rows : grid.columns;
      for (let along = 0; along < length; along += step) {
        if (isVertical(side)) context.fillRect(across, along, width, dash);
        else context.fillRect(along, across, dash, width);
      }
    }
  }

  /** The fog over the ring, made in blocks and drawn at the scale of the canvas. */
  function drawFog(context, zone) {
    const { block, grid, gridView } = size;
    fillCorners();
    makeSepia();
    const ringAt = { x: grid.viewColumn - GAME_TILE, y: grid.viewRow - GAME_TILE };
    const regions = ringRegions({ zone, ring: ringAt, block: 1, width: grid.columns, height: grid.rows });
    const fogParts = outsideView(regions.fog, gridView);
    /** Paints into the work layer in the fog parts, keeps the pixels of `mask`, and puts
     * the result over the fog layer. */
    const addLayer = (mask, paint) => {
      workContext.clearRect(0, 0, grid.columns, grid.rows);
      workContext.save();
      clipTo(workContext, fogParts);
      paint(workContext);
      workContext.restore();
      keepMask(workContext, mask);
      fogContext.drawImage(workLayer, 0, 0);
    };

    fogContext.clearRect(0, 0, grid.columns, grid.rows);
    addLayer(fogMask, (layer) => {
      layer.fillStyle = LOOK.parchment;
      layer.fillRect(0, 0, grid.columns, grid.rows);
      layer.globalAlpha = LOOK.sepiaAlpha;
      layer.drawImage(sepia, ringAt.x, ringAt.y);
    });
    addLayer(colorMask, (layer) => layer.drawImage(filled, ringAt.x, ringAt.y));
    if (regions.lines.length) addLayer(fogMask, (layer) => drawBorderLines(layer, regions.lines));

    context.imageSmoothingEnabled = false;
    context.drawImage(fogLayer, grid.x, grid.y, grid.columns * block, grid.rows * block);
  }

  function drawClosed(context, closed, origin) {
    for (const bar of closed) {
      const parts = outsideView(bar.rect, size.view);
      if (parts.length === 0) continue;
      context.save();
      clipTo(context, parts);
      drawRing(context, picture, origin);
      context.restore();
    }
  }

  function drawWalls(context, walls) {
    const { view, dpr, cssScale, tile } = size;
    const shadow = Math.max(1, Math.round(LOOK.wall.shadowWidth * cssScale * dpr));
    const markSide = Math.max(LOOK.noEntry.minSize * dpr, LOOK.noEntry.size * (tile / 64));
    for (const { side, rect, border } of walls) {
      const parts = outsideView(rect, view);
      if (parts.length === 0) continue;
      context.save();
      clipTo(context, parts);
      context.drawImage(wallLayer, 0, 0);
      context.fillStyle = LOOK.wall.shadow;
      if (side === "top") context.fillRect(rect.x, border - shadow, rect.w, shadow);
      if (side === "bottom") context.fillRect(rect.x, border, rect.w, shadow);
      if (side === "left") context.fillRect(border - shadow, rect.y, shadow, rect.h);
      if (side === "right") context.fillRect(border, rect.y, shadow, rect.h);
      context.restore();
      const thickness = isVertical(side) ? rect.w : rect.h;
      const mark = Math.min(markSide, thickness * 0.8);
      if (mark < 4) continue;
      const middle = isVertical(side) ? view.y + view.size / 2 : view.x + view.size / 2;
      const across = side === "left" || side === "top" ? border - thickness / 2 : border + thickness / 2;
      drawNoEntry(context, isVertical(side) ? across : middle, isVertical(side) ? middle : across, mark);
    }
  }

  /** The no-entry mark: a circle with a slash, as an SVG of 24 units with a stroke of 2.5. */
  function drawNoEntry(context, x, y, side) {
    const unit = side / 24;
    context.save();
    context.translate(x - side / 2, y - side / 2);
    context.scale(unit, unit);
    context.strokeStyle = LOOK.noEntry.color;
    context.lineWidth = 2.5;
    context.beginPath();
    context.arc(12, 12, 9, 0, Math.PI * 2);
    context.moveTo(5.6, 5.6);
    context.lineTo(18.4, 18.4);
    context.stroke();
    context.restore();
  }

  return {
    resize,
    /** Draws `ring` (core.playAreaRing) into `context`, a canvas of the size of `resize`. */
    draw(context, ring) {
      const { width, height, view, block } = size;
      const origin = { x: view.x - ring.ringTile * block, y: view.y - ring.ringTile * block };
      pictureContext.putImageData(ring.image, 0, 0);
      context.clearRect(0, 0, width, height);
      if (ring.style === RING_STYLES.FOG && ring.zone) {
        drawFog(context, ring.zone);
        const regions = ringRegions({ zone: ring.zone, ring: origin, block, width, height });
        drawClosed(context, regions.closed, origin);
        drawWalls(context, regions.walls);
      } else if (ring.style !== RING_STYLES.EMPTY) {
        // Black bars and the door effect: the opaque black ring of the core, with no fog.
        drawRing(context, picture, origin);
      }
      // The clear view last, with no effect: the pixels of the game at the integer scale.
      context.clearRect(view.x, view.y, view.size, view.size);
      context.imageSmoothingEnabled = false;
      const start = ring.ringTile;
      context.drawImage(picture, start, start, SIDE_OF_VIEW, SIDE_OF_VIEW, view.x, view.y, view.size, view.size);
    },
  };
}
