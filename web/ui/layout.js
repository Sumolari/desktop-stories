// Chooses the screen layout of the game from the viewport: the kind of layout, the tile size,
// the fog ring and the rectangles of all parts. It is a pure function: no DOM, no state.
//
// All sizes are in CSS px. One game tile is 32 game pixels (`TILE_SIZE` in da-formats). The
// tile on screen is always a whole multiple of 32 device px (device px = CSS px × DPR), the
// largest that fits. The clear view is 9 × 9 tiles; around it is a fog ring of 0.5 to 1 tile.
// The fog may go into the safe-area insets and up to 4 px past the viewport height in total;
// nothing interactive goes outside the safe area.

export const LAYOUTS = Object.freeze({
  TWO_COLUMNS: "two-columns",
  THREE_COLUMNS: "three-columns",
  TOUCH_LANDSCAPE: "touch-landscape",
  TABLET_LANDSCAPE: "tablet-landscape",
  PHONE_LANDSCAPE: "phone-landscape",
  TABLET_PORTRAIT: "tablet-portrait",
  PORTRAIT: "portrait",
  PORTRAIT_SCALED: "portrait-scaled",
  COMPACT_PORTRAIT: "compact-portrait",
  NOT_SUPPORTED: "not-supported",
});

export const GAME_TILE = 32;
export const VIEW_TILES = 9;
export const FOG = Object.freeze({ min: 0.5, max: 1, fade: 0.55 });
export const MAX_VERTICAL_OVERFLOW = 4;

/** Thresholds that choose the layout kind. */
export const KIND = Object.freeze({
  portraitWidth: 390,
  portraitHeight: 844,
  portraitScaledFrom: 0.9,
  touchLandscapeWidth: 1440,
  touchLandscapeHeight: 900,
  tabletLandscapeHeight: 700,
  tabletPortraitWidth: 700,
});

/** Blocks of the side columns, shared by the layouts that stack them. */
export const BLOCKS = Object.freeze({
  titleHeight: 104,
  healthHeight: 136,
  columnGap: 16,
  inventoryMinHeight: 96,
});

export const TWO_COLUMNS = Object.freeze({ side: 340, gap: 32, legendGap: 12, legendHeight: 56 });

export const THREE_COLUMNS = Object.freeze({ left: 200, right: 300, gap: 32, legendHeight: 128 });

export const TOUCH_LANDSCAPE = Object.freeze({
  side: 308,
  edge: 16,
  minGap: 32,
  control: 172,
  buttons: 64,
  buttonGap: 20,
  buttonsToAttack: 24,
  hintHeight: 40,
  hintGap: 12,
});

export const TABLET_LANDSCAPE = Object.freeze({
  edge: 16,
  gap: 16,
  minSide: 200,
  control: 172,
  buttons: 56,
  columnGap: 12,
  hintHeight: 40,
});

export const PHONE_LANDSCAPE = Object.freeze({
  edge: 8,
  safeEdge: 4,
  gap: 8,
  columnGap: 8,
  minSide: 120,
  maxControl: 124,
  minControl: 88,
  titleHeight: 72,
  narrowTitleHeight: 90,
  narrowBelow: 172,
  healthHeight: 88,
  hintHeight: 32,
  hintGap: 6,
  buttons: 44,
  threeItemColumnsFrom: 170,
});

export const TABLET_PORTRAIT = Object.freeze({
  top: 24,
  edge: 16,
  gap: 16,
  titleWidth: 360,
  rowHeight: 56,
  inventoryHeight: 152,
  control: 172,
  bottom: 24,
  buttons: 56,
  buttonGap: 20,
  buttonsToAttack: 24,
  hintWidth: 180,
  hintHeight: 48,
});

export const PORTRAIT = Object.freeze({
  top: 16,
  gap: 6,
  edge: 8,
  titleHeight: 44,
  rowGap: 8,
  healthHeight: 40,
  inventoryHeight: 96,
  minGap: 8,
  promptHeight: 24,
  controlsEdge: 16,
  buttons: 48,
  buttonsGap: 16,
  control: 160,
  bottom: 12,
});

export const COMPACT_PORTRAIT = Object.freeze({
  top: 8,
  gap: 8,
  edge: 8,
  titleHeight: 44,
  inventoryHeight: 86,
  minGap: 8,
  controlsEdge: 12,
  maxControl: 132,
  minControl: 88,
  buttons: 44,
  buttonGap: 28,
  bottom: 12,
});

/** The Options popup is a bottom sheet when the shorter side of the viewport is under this. */
export const OPTIONS_SHEET_BELOW = 600;

const EPSILON = 1e-6;
const NO_SAFE_AREA = Object.freeze({ top: 0, right: 0, bottom: 0, left: 0 });

const rect = (x, y, w, h) => ({ x, y, w, h });
const rightOf = (r) => r.x + r.w;
const bottomOf = (r) => r.y + r.h;

/** Keeps the vertical span of a column inside the box. */
function clampToBox(r, box) {
  const top = Math.max(r.y, box.y);
  const bottom = Math.min(bottomOf(r), bottomOf(box));
  return rect(r.x, top, r.w, bottom - top);
}

/** The fog width for a tile, or null when even half a tile does not fit. `limit` is the widest
 * ring with no overflow; `limitWithOverflow` is the widest ring with the allowed overflow. */
function pickFog(tile, limit, limitWithOverflow = limit) {
  const fog = Math.min(tile * FOG.max, limit);
  if (fog >= tile * FOG.min - EPSILON) return fog;
  if (limitWithOverflow >= tile * FOG.min - EPSILON) return tile * FOG.min;
  return null;
}

const fogLimit = (space, tile) => (space - VIEW_TILES * tile) / 2;

/** Puts the play area with its top-left corner near (x, y). The clear view starts on a whole
 * device pixel, so the pixel art stays sharp. `roundY` rounds the top of the view to a device
 * pixel (Math.round, or Math.ceil to keep the view below a limit). */
function placePlay(x, y, tile, fog, snap, roundY = Math.round) {
  const view = rect(snap(x + fog), snap(y + fog, roundY), VIEW_TILES * tile, VIEW_TILES * tile);
  const size = view.w + 2 * fog;
  return { play: rect(view.x - fog, view.y - fog, size, size), view };
}

/** Map at the top-right corner of the ring, journal at the bottom-right corner. They stay out
 * of the clear view and inside the safe area. */
function cornerButtons(view, tile, fog, box) {
  const side = Math.min(tile, fog, bottomOf(box) - bottomOf(view), rightOf(box) - rightOf(view));
  const mapSide = Math.min(side, view.y - box.y);
  return {
    mapButton: rect(rightOf(view), view.y - mapSide, mapSide, mapSide),
    journalButton: rect(rightOf(view), bottomOf(view), side, side),
  };
}

/** Title block, then the health and weapon block, then the inventory in the rest. */
function stackColumn(column, withTitle, withHealth) {
  let y = column.y;
  const take = (h) => {
    const r = rect(column.x, y, column.w, h);
    y += h + BLOCKS.columnGap;
    return r;
  };
  const title = withTitle ? take(BLOCKS.titleHeight) : null;
  const health = withHealth ? take(BLOCKS.healthHeight) : null;
  return { title, health, inventory: rect(column.x, y, column.w, bottomOf(column) - y) };
}

function twoColumns(tile, box, snap) {
  const { side, gap, legendGap, legendHeight } = TWO_COLUMNS;
  const under = legendGap + legendHeight;
  const widthLimit = fogLimit(box.w - gap - side, tile);
  const fog = pickFog(
    tile,
    Math.min(fogLimit(box.h - under, tile), widthLimit),
    Math.min(fogLimit(box.h + MAX_VERTICAL_OVERFLOW - under, tile), widthLimit),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  const x = box.x + (box.w - size - gap - side) / 2;
  const y = box.y + (box.h - size - under) / 2;
  const { play, view } = placePlay(x, y, tile, fog, snap);
  const legend = rect(view.x - tile / 2, bottomOf(play) + legendGap, view.w + tile, legendHeight);
  const column = clampToBox(rect(x + size + gap, play.y, side, size + under), box);
  const blocks = stackColumn(column, true, true);
  if (blocks.inventory.h < BLOCKS.inventoryMinHeight - EPSILON) return null;
  return {
    kind: LAYOUTS.TWO_COLUMNS,
    fog,
    play,
    view,
    legend,
    framed: [play, legend],
    sideColumns: [column],
    ...blocks,
    ...cornerButtons(view, tile, fog, box),
  };
}

function threeColumns(tile, box, snap) {
  const { left, right, gap, legendHeight } = THREE_COLUMNS;
  const widthLimit = fogLimit(box.w - left - right - 2 * gap, tile);
  const fog = pickFog(
    tile,
    Math.min(fogLimit(box.h, tile), widthLimit),
    Math.min(fogLimit(box.h + MAX_VERTICAL_OVERFLOW, tile), widthLimit),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  const x = box.x + (box.w - left - gap - size - gap - right) / 2 + left + gap;
  const { play, view } = placePlay(x, box.y + (box.h - size) / 2, tile, fog, snap);
  const leftColumn = clampToBox(rect(x - gap - left, play.y, left, size), box);
  const rightColumn = clampToBox(rect(x + size + gap, play.y, right, size), box);
  const blocks = stackColumn(rightColumn, false, true);
  if (blocks.inventory.h < BLOCKS.inventoryMinHeight - EPSILON) return null;
  const title = rect(leftColumn.x, leftColumn.y, left, BLOCKS.titleHeight);
  const legend = rect(leftColumn.x, bottomOf(leftColumn) - legendHeight, left, legendHeight);
  if (legend.y < bottomOf(title) + BLOCKS.columnGap - EPSILON) return null;
  return {
    kind: LAYOUTS.THREE_COLUMNS,
    fog,
    play,
    view,
    legend,
    framed: [play],
    sideColumns: [leftColumn, rightColumn],
    ...blocks,
    title,
    ...cornerButtons(view, tile, fog, box),
  };
}

/** Desktop landscape: per tile size, two columns win when they fit, else three columns. */
function desktopLandscape(tile, box, snap) {
  return twoColumns(tile, box, snap) ?? threeColumns(tile, box, snap);
}

/** Walk hint and walk pad at the bottom of a column, the pad centered. */
function padAtBottom(column, control, hintHeight, hintGap) {
  const walkPad = rect(column.x + (column.w - control) / 2, bottomOf(column) - control, control, control);
  const walkHint = rect(column.x, walkPad.y - hintGap - hintHeight, column.w, hintHeight);
  return { walkPad, walkHint };
}

function touchLandscape(tile, box, snap) {
  const c = TOUCH_LANDSCAPE;
  const widthLimit = fogLimit(box.w - 2 * (c.edge + c.side + c.minGap), tile);
  const fog = pickFog(
    tile,
    Math.min(fogLimit(box.h, tile), widthLimit),
    Math.min(fogLimit(box.h + MAX_VERTICAL_OVERFLOW, tile), widthLimit),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  const { play, view } = placePlay(box.x + (box.w - size) / 2, box.y + (box.h - size) / 2, tile, fog, snap);
  const left = clampToBox(rect(box.x + c.edge, play.y, c.side, size), box);
  const right = clampToBox(rect(rightOf(box) - c.edge - c.side, play.y, c.side, size), box);
  const { title, health } = stackColumn(left, true, true);
  const { walkPad, walkHint } = padAtBottom(left, c.control, c.hintHeight, c.hintGap);
  if (walkHint.y < bottomOf(health) + BLOCKS.columnGap - EPSILON) return null;
  const groupX = right.x + (c.side - (c.buttons + c.buttonsToAttack + c.control)) / 2;
  const attack = rect(groupX + c.buttons + c.buttonsToAttack, bottomOf(right) - c.control, c.control, c.control);
  const mapButton = rect(groupX, attack.y + (c.control - 2 * c.buttons - c.buttonGap) / 2, c.buttons, c.buttons);
  const journalButton = rect(groupX, bottomOf(mapButton) + c.buttonGap, c.buttons, c.buttons);
  const inventory = rect(right.x, right.y, c.side, attack.y - BLOCKS.columnGap - right.y);
  if (inventory.h < BLOCKS.inventoryMinHeight) return null;
  return {
    kind: LAYOUTS.TOUCH_LANDSCAPE,
    fog,
    play,
    view,
    framed: [play],
    sideColumns: [left, right],
    title,
    health,
    inventory,
    walkHint,
    walkPad,
    attack,
    mapButton,
    journalButton,
  };
}

function tabletLandscape(tile, box, snap) {
  const c = TABLET_LANDSCAPE;
  const widthLimit = fogLimit(box.w - 2 * (c.edge + c.gap + c.minSide), tile);
  const fog = pickFog(
    tile,
    Math.min(fogLimit(box.h, tile), widthLimit),
    Math.min(fogLimit(box.h + MAX_VERTICAL_OVERFLOW, tile), widthLimit),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  const { play, view } = placePlay(box.x + (box.w - size) / 2, box.y + (box.h - size) / 2, tile, fog, snap);
  const side = Math.min(play.x - box.x, rightOf(box) - rightOf(play)) - c.edge - c.gap;
  const left = clampToBox(rect(box.x + c.edge, play.y, side, size), box);
  const right = clampToBox(rect(rightOf(box) - c.edge - side, play.y, side, size), box);
  const title = rect(left.x, left.y, side, BLOCKS.titleHeight);
  const { walkPad, walkHint } = padAtBottom(left, c.control, c.hintHeight, c.columnGap);
  if (walkHint.y < bottomOf(title) + c.columnGap - EPSILON) return null;
  const health = rect(right.x, right.y, side, BLOCKS.healthHeight);
  const attack = rect(right.x + (side - c.control) / 2, bottomOf(right) - c.control, c.control, c.control);
  const buttonsY = attack.y - c.columnGap - c.buttons;
  const mapButton = rect(attack.x, buttonsY, c.buttons, c.buttons);
  const journalButton = rect(rightOf(attack) - c.buttons, buttonsY, c.buttons, c.buttons);
  const inventoryY = bottomOf(health) + c.columnGap;
  const inventory = rect(right.x, inventoryY, side, buttonsY - c.columnGap - inventoryY);
  if (inventory.h < BLOCKS.inventoryMinHeight) return null;
  return {
    kind: LAYOUTS.TABLET_LANDSCAPE,
    fog,
    play,
    view,
    framed: [play],
    sideColumns: [left, right],
    title,
    health,
    inventory,
    walkHint,
    walkPad,
    attack,
    mapButton,
    journalButton,
  };
}

function phoneLandscape(tile, box, snap, viewport) {
  const c = PHONE_LANDSCAPE;
  const leftEdge = box.x > 0 ? box.x + c.safeEdge : c.edge;
  const rightEdge = viewport.width - rightOf(box) > 0 ? viewport.width - rightOf(box) + c.safeEdge : c.edge;
  const top = Math.max(c.edge, box.y);
  const bottom = viewport.height - Math.max(c.edge, viewport.height - bottomOf(box));
  const widthLimit = fogLimit(viewport.width - 2 * (Math.max(leftEdge, rightEdge) + c.gap + c.minSide), tile);
  const fog = pickFog(
    tile,
    Math.min(fogLimit(viewport.height, tile), widthLimit),
    Math.min(fogLimit(viewport.height + MAX_VERTICAL_OVERFLOW, tile), widthLimit),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  let y = (viewport.height - size) / 2;
  y += Math.max(0, box.y - (y + fog));
  y -= Math.max(0, y + fog + VIEW_TILES * tile - bottomOf(box));
  const { play, view } = placePlay((viewport.width - size) / 2, y, tile, fog, snap);
  if (view.y < box.y - EPSILON || bottomOf(view) > bottomOf(box) + EPSILON) return null;
  if (overflowOf([play], viewport.height).total > MAX_VERTICAL_OVERFLOW + EPSILON) return null;
  const side = Math.min(play.x - leftEdge, viewport.width - rightEdge - rightOf(play)) - c.gap;
  if (side < c.minSide - EPSILON) return null;
  const left = rect(leftEdge, top, side, bottom - top);
  const right = rect(viewport.width - rightEdge - side, top, side, bottom - top);
  // Narrow columns: the name of the game takes two lines (style.css: content width 152 px,
  // that is the column width less the padding of the title block).
  const titleHeight = side < c.narrowBelow ? c.narrowTitleHeight : c.titleHeight;
  const title = rect(left.x, top, side, titleHeight);
  const health = rect(left.x, bottomOf(title) + c.columnGap, side, c.healthHeight);
  const control = Math.min(
    c.maxControl,
    side - 10,
    bottomOf(left) - bottomOf(health) - c.columnGap - c.hintHeight - c.hintGap,
  );
  if (control < c.minControl - EPSILON) return null;
  const { walkPad, walkHint } = padAtBottom(left, control, c.hintHeight, c.hintGap);
  const attack = rect(right.x + (side - control) / 2, bottomOf(right) - control, control, control);
  const buttonsY = attack.y - c.columnGap - c.buttons;
  const mapButton = rect(attack.x, buttonsY, c.buttons, c.buttons);
  const journalButton = rect(rightOf(attack) - c.buttons, buttonsY, c.buttons, c.buttons);
  const inventory = rect(right.x, top, side, buttonsY - c.columnGap - top);
  if (inventory.h < BLOCKS.inventoryMinHeight) return null;
  return {
    kind: LAYOUTS.PHONE_LANDSCAPE,
    fog,
    play,
    view,
    framed: [play],
    sideColumns: [left, right],
    title,
    health,
    inventory,
    inventoryColumns: side >= c.threeItemColumnsFrom ? 3 : 2,
    walkHint,
    walkPad,
    attack,
    mapButton,
    journalButton,
  };
}

/** Portrait layouts put the play area at the top, centered in the full width. The fog may go
 * into the top inset; the clear view stays below it. `playBottom` is the lowest place for the
 * bottom of the play area. Gives null when the play area does not fit. */
function portraitPlay(tile, box, snap, viewportWidth, top, playBottom) {
  const fog = pickFog(
    tile,
    Math.min(
      fogLimit(viewportWidth, tile),
      fogLimit(playBottom - top, tile),
      playBottom - box.y - VIEW_TILES * tile,
    ),
  );
  if (fog === null) return null;
  const size = VIEW_TILES * tile + 2 * fog;
  const placed = placePlay((viewportWidth - size) / 2, Math.max(top, box.y - fog), tile, fog, snap, Math.ceil);
  const { view } = placed;
  if (view.x < box.x - EPSILON || rightOf(view) > rightOf(box) + EPSILON) return null;
  return { fog, ...placed };
}

function tabletPortrait(tile, box, snap, viewport) {
  const c = TABLET_PORTRAIT;
  const controlsBottom = viewport.height - Math.max(c.bottom, viewport.height - bottomOf(box));
  const below = c.gap + c.rowHeight + c.gap + c.inventoryHeight + c.gap + c.control;
  const placed = portraitPlay(tile, box, snap, viewport.width, c.top, controlsBottom - below);
  if (placed === null) return null;
  const { fog, play, view } = placed;
  const rowY = bottomOf(play) + c.gap;
  const title = rect(box.x + c.edge, rowY, c.titleWidth, c.rowHeight);
  const health = rect(rightOf(title) + c.gap, rowY, rightOf(box) - c.edge - rightOf(title) - c.gap, c.rowHeight);
  if (health.w <= 0) return null;
  const inventory = rect(box.x + c.edge, rowY + c.rowHeight + c.gap, box.w - 2 * c.edge, c.inventoryHeight);
  const walkPad = rect(box.x + c.edge, controlsBottom - c.control, c.control, c.control);
  const walkHint = rect(rightOf(walkPad) + c.gap, walkPad.y + (c.control - c.hintHeight) / 2, c.hintWidth, c.hintHeight);
  const attack = rect(rightOf(box) - c.edge - c.control, walkPad.y, c.control, c.control);
  const buttonsX = attack.x - c.buttonsToAttack - c.buttons;
  const mapButton = rect(buttonsX, walkPad.y + (c.control - 2 * c.buttons - c.buttonGap) / 2, c.buttons, c.buttons);
  const journalButton = rect(buttonsX, bottomOf(mapButton) + c.buttonGap, c.buttons, c.buttons);
  if (rightOf(walkHint) > buttonsX + EPSILON) return null;
  return {
    kind: LAYOUTS.TABLET_PORTRAIT,
    fog,
    play,
    view,
    framed: [play],
    sideColumns: [],
    title,
    health,
    inventory,
    walkHint,
    walkPad,
    attack,
    mapButton,
    journalButton,
  };
}

function portrait(tile, box, snap, viewport, touch) {
  const c = PORTRAIT;
  const controlsBottom = viewport.height - Math.max(c.bottom, viewport.height - bottomOf(box));
  const controlsHeight = c.buttons + c.buttonsGap + c.control;
  const rows = c.titleHeight + c.healthHeight + c.inventoryHeight;
  const below = c.gap + rows + 2 * c.rowGap + c.minGap + controlsHeight;
  const placed = portraitPlay(tile, box, snap, viewport.width, c.top, controlsBottom - below);
  if (placed === null) return null;
  const { fog, play, view } = placed;
  const title = rect(box.x + c.edge, bottomOf(play) + c.gap, box.w - 2 * c.edge, c.titleHeight);
  const health = rect(title.x, bottomOf(title) + c.rowGap, title.w, c.healthHeight);
  const inventory = rect(title.x, bottomOf(health) + c.rowGap, title.w, c.inventoryHeight);
  const controls = rect(box.x + c.controlsEdge, controlsBottom - controlsHeight, box.w - 2 * c.controlsEdge, controlsHeight);
  const common = { kind: LAYOUTS.PORTRAIT, fog, play, view, framed: [play], sideColumns: [], title, health, inventory };
  if (!touch) {
    const itemPrompt = rect(controls.x, controls.y, controls.w, c.promptHeight);
    const legendY = bottomOf(itemPrompt) + c.rowGap;
    const legend = rect(controls.x, legendY, controls.w, bottomOf(controls) - legendY);
    return { ...common, itemPrompt, legend, ...cornerButtons(view, tile, fog, box) };
  }
  if (2 * c.control > controls.w + EPSILON) return null;
  const walkPad = rect(controls.x, controlsBottom - c.control, c.control, c.control);
  const attack = rect(rightOf(controls) - c.control, walkPad.y, c.control, c.control);
  const mapButton = rect(attack.x, controls.y, c.buttons, c.buttons);
  // The selected-item prompt and the walk hint: two lines as high as the Map and Journal buttons.
  const linesWidth = mapButton.x - c.rowGap - controls.x;
  const itemPrompt = rect(controls.x, controls.y, linesWidth, c.buttons / 2);
  return {
    ...common,
    itemPrompt,
    walkHint: rect(controls.x, bottomOf(itemPrompt), linesWidth, c.buttons / 2),
    walkPad,
    attack,
    mapButton,
    journalButton: rect(rightOf(attack) - c.buttons, controls.y, c.buttons, c.buttons),
  };
}

function compactPortrait(tile, box, snap, viewport) {
  const c = COMPACT_PORTRAIT;
  const controlsBottom = viewport.height - Math.max(c.bottom, viewport.height - bottomOf(box));
  const control = Math.min(c.maxControl, (box.w - 2 * c.controlsEdge - c.buttons - 2 * c.minGap) / 2);
  if (control < c.minControl - EPSILON) return null;
  const below = c.gap + c.titleHeight + c.gap + c.inventoryHeight + c.minGap + control;
  const placed = portraitPlay(tile, box, snap, viewport.width, c.top, controlsBottom - below);
  if (placed === null) return null;
  const { fog, play, view } = placed;
  const title = rect(box.x + c.edge, bottomOf(play) + c.gap, box.w - 2 * c.edge, c.titleHeight);
  const inventory = rect(title.x, bottomOf(title) + c.gap, title.w, c.inventoryHeight);
  const walkPad = rect(box.x + c.controlsEdge, controlsBottom - control, control, control);
  const attack = rect(rightOf(box) - c.controlsEdge - control, walkPad.y, control, control);
  const buttonsX = (rightOf(walkPad) + attack.x - c.buttons) / 2;
  const mapButton = rect(buttonsX, walkPad.y + (control - 2 * c.buttons - c.buttonGap) / 2, c.buttons, c.buttons);
  return {
    kind: LAYOUTS.COMPACT_PORTRAIT,
    fog,
    play,
    view,
    framed: [play],
    sideColumns: [],
    title,
    inventory,
    walkPad,
    attack,
    mapButton,
    journalButton: rect(buttonsX, bottomOf(mapButton) + c.buttonGap, c.buttons, c.buttons),
  };
}

const scaleRect = (r, k, dx, dy) => (r ? rect(dx + r.x * k, dy + r.y * k, r.w * k, r.h * k) : r);

/** The 390 × 844 portrait, scaled by k to fit and centered. The play area is laid out in the
 * unscaled space with a tile of tile / k, so on screen the tile is still `tile`. */
function portraitScaled(tile, viewport, safe, dpr) {
  const k = Math.min(viewport.width / KIND.portraitWidth, viewport.height / KIND.portraitHeight);
  const dx = (viewport.width - KIND.portraitWidth * k) / 2;
  const dy = (viewport.height - KIND.portraitHeight * k) / 2;
  const inner = { width: KIND.portraitWidth, height: KIND.portraitHeight };
  const box = contentBox(inner, {
    top: Math.max(0, safe.top - dy) / k,
    right: Math.max(0, safe.right - dx) / k,
    bottom: Math.max(0, safe.bottom - dy) / k,
    left: Math.max(0, safe.left - dx) / k,
  });
  const snap = (v, round) => (snapToDevice(dx + v * k, dpr, round) - dx) / k;
  const inside = portrait(tile / k, box, snap, inner, true);
  if (inside === null) return null;
  const out = { ...inside, kind: LAYOUTS.PORTRAIT_SCALED, scale: k, fog: inside.fog * k };
  for (const [name, value] of Object.entries(inside)) {
    if (value && typeof value === "object" && "w" in value) out[name] = scaleRect(value, k, dx, dy);
  }
  out.framed = inside.framed.map((r) => scaleRect(r, k, dx, dy));
  out.sideColumns = [];
  return out;
}

function snapToDevice(v, dpr, round = Math.round) {
  return round(v * dpr - (round === Math.ceil ? EPSILON : 0)) / dpr;
}

function contentBox(viewport, safe) {
  return rect(safe.left, safe.top, viewport.width - safe.left - safe.right, viewport.height - safe.top - safe.bottom);
}

/** Which builder to use. Desktop landscape picks two or three columns for each tile size. */
function chooseBuilder(viewport, touch) {
  const { width: w, height: h } = viewport;
  if (!touch && w > h) return desktopLandscape;
  if (touch && w > h) {
    if (w >= KIND.touchLandscapeWidth && h >= KIND.touchLandscapeHeight) return touchLandscape;
    return h >= KIND.tabletLandscapeHeight ? tabletLandscape : phoneLandscape;
  }
  if (touch && w >= KIND.tabletPortraitWidth) return tabletPortrait;
  if (w >= KIND.portraitWidth && h >= KIND.portraitHeight) return portrait;
  if (!touch) return null;
  const k = Math.min(w / KIND.portraitWidth, h / KIND.portraitHeight);
  return k >= KIND.portraitScaledFrom ? portraitScaled : compactPortrait;
}

function overflowOf(framed, height) {
  const top = Math.max(0, -Math.min(...framed.map((r) => r.y)));
  const bottom = Math.max(0, Math.max(...framed.map(bottomOf)) - height);
  return { top, bottom, total: top + bottom };
}

const PART_NAMES = [
  "play",
  "view",
  "title",
  "health",
  "inventory",
  "itemPrompt",
  "legend",
  "walkHint",
  "walkPad",
  "attack",
  "mapButton",
  "journalButton",
];

/** Parts that take clicks or taps. They are always inside the safe area. */
export const INTERACTIVE_PARTS = Object.freeze([
  "view",
  "title",
  "health",
  "inventory",
  "walkPad",
  "attack",
  "mapButton",
  "journalButton",
]);

function notSupported(base) {
  const rects = Object.fromEntries(PART_NAMES.map((name) => [name, null]));
  return { ...base, kind: LAYOUTS.NOT_SUPPORTED, tile: null, fog: null, overflow: null, scale: 1, inventoryColumns: null, rects: { ...rects, sideColumns: [] } };
}

/**
 * Computes the layout for a viewport.
 *
 * @param {object} options
 * @param {number} options.width viewport width in CSS px
 * @param {number} options.height viewport height in CSS px
 * @param {number} [options.dpr] device pixel ratio (`window.devicePixelRatio`)
 * @param {"keyboard"|"mouse"|"gamepad"|"touch"} [options.input]
 * @param {{top?: number, right?: number, bottom?: number, left?: number}} [options.safeArea] insets in CSS px
 */
export function computeLayout({ width, height, dpr = 1, input = "keyboard", safeArea = NO_SAFE_AREA }) {
  if (!(width > 0 && height > 0 && dpr > 0)) throw new RangeError("width, height and dpr must be greater than 0");
  const safe = { ...NO_SAFE_AREA, ...safeArea };
  const viewport = { width, height };
  const touch = input === "touch";
  const base = {
    input,
    viewport: { width, height, dpr },
    safeArea: safe,
    maxVerticalOverflow: MAX_VERTICAL_OVERFLOW,
    optionsPopup: Math.min(width, height) < OPTIONS_SHEET_BELOW ? "sheet" : "centered",
  };
  const builder = chooseBuilder(viewport, touch);
  if (builder === null) return notSupported(base);

  const box = contentBox(viewport, safe);
  const snap = (v, round) => snapToDevice(v, dpr, round);
  const largestMultiple = Math.floor((Math.max(width, height) * dpr) / (GAME_TILE * VIEW_TILES));
  for (let multiple = largestMultiple; multiple >= 1; multiple--) {
    const tile = (GAME_TILE * multiple) / dpr;
    const parts =
      builder === portraitScaled
        ? portraitScaled(tile, viewport, safe, dpr)
        : builder(tile, box, snap, viewport, touch);
    if (parts === null) continue;
    const fade = Math.min(FOG.fade * tile, parts.fog);
    const rects = Object.fromEntries(PART_NAMES.map((name) => [name, parts[name] ?? null]));
    return {
      ...base,
      kind: parts.kind,
      tile: { css: tile, device: GAME_TILE * multiple, devicePxPerGamePx: multiple },
      fog: { width: parts.fog, solid: parts.fog - fade, fade },
      overflow: overflowOf(parts.framed, height),
      scale: parts.scale ?? 1,
      inventoryColumns: parts.inventoryColumns ?? null,
      rects: { ...rects, sideColumns: parts.sideColumns },
    };
  }
  return notSupported(base);
}
