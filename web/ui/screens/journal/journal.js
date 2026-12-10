// The journal screen (decisions/journal.md, option A "open book"; boards JournalFull,
// JournalSections, GamepadPrompts and InputPrompts). Screen "journal" of the stack
// (stack.js): the shell event "journal" opens and closes it, and the stack pauses the game.
//
// Two forms: "book" (two pages, side tabs; wide screens) and "page" (one page, top tabs;
// phones and tablets in portrait). Each form has one design size in CSS px; the screen
// scales it to the stage, so the People pages are measured in design px.
//
// Input: the core gives the journal actions as shell events (`take_ui_actions`): "close",
// "journal", "journal-next-page", "journal-previous-page", "journal-next-section",
// "journal-previous-section", "scroll-up", "scroll-down". The keys that the core does not
// bind in the journal come to `key` (1, 2, 3 for the tabs; in the Map section the walk keys,
// E and F). In the Map section the screen reads the gamepad for the D-pad, the left stick,
// A and X.

import {
  hintRequests,
  pageOfEntry,
  paginate,
  peopleEntries,
  placeName,
  placesWithPeople,
  SECTION_TITLES,
  SECTIONS,
  speakerKey,
  stepSection,
  textRuns,
} from "./model.js";
import { bubbleInfo, cellAt, cellRect, createMapPainter, mapKey, moveFocus, placeBubble, realMiniatures } from "../map/draw.js";
import { chordMatches, createRepeat, PAD_BUTTONS, padDirection } from "../map/model.js";
import { capsElement, itemPictureUrl } from "../../parts/hud-state.js";
import { gamepadGlyph } from "../../input/symbols.js";
import { gamepadFamily } from "../../input/gamepad-ids.js";

const STYLESHEET = new URL("./journal.css", import.meta.url).href;
const SCREEN = "journal";
/** The tile of Indy in the speaker pictures (decisions/journal.md, Entries). */
const HERO_TILE = 93;
const FORMS = Object.freeze({ BOOK: "book", PAGE: "page" });
/** Design sizes in CSS px. Book: the book (1280 × 788) with room for the side tabs and the
 * caption. Page: the width of the board phone; wider screens scale it. */
const BOOK = Object.freeze({ width: 1408, height: 836, minScale: 0.62, maxScale: 1.2 });
const PAGE = Object.freeze({ width: 390, maxWidth: 640, wideScaleFrom: 700, maxScale: 1.5 });
const BAR_HEIGHT = Object.freeze({ book: 72, page: 60 });
/** The gap between two entries on a People page: the rule and 14 px on each side. */
const ENTRY_GAP = 29;
const SCROLL_STEP = 120;
const WALK_ACTIONS = Object.freeze([
  ["walk-up", "up"],
  ["walk-down", "down"],
  ["walk-left", "left"],
  ["walk-right", "right"],
]);
const ARROWS = Object.freeze({ ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" });
const TAB_COLORS = Object.freeze({ people: "#EFE0BC", hints: "#E9D2A0", map: "#D6D3A6" });
const PAD_WEST = 2;

function addStylesheet() {
  if (document.querySelector(`link[href="${STYLESHEET}"]`)) return;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = STYLESHEET;
  document.head.append(link);
}

function h(tag, className, ...children) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  for (const child of children.flat()) if (child != null && child !== false) node.append(child);
  return node;
}

function fromHtml(tag, className, markup) {
  const node = h(tag, className);
  node.innerHTML = markup;
  return node;
}

function button(className, label, onClick, ...children) {
  const node = h("button", className, ...children);
  node.type = "button";
  if (label) node.setAttribute("aria-label", label);
  node.addEventListener("click", (event) => {
    event.stopPropagation();
    onClick(event);
  });
  return node;
}

/** A paragraph of game text with the words in capitals on a gold band. */
function richText(tag, className, text) {
  const node = h(tag, className);
  for (const run of textRuns(text)) node.append(run.caps ? h("mark", "jr-caps", run.text) : run.text);
  return node;
}

// Decorations (copies of docs/ui-rework/mockups/journalfull.js: decoClip, tape, sewn,
// brassCorner, stitches, coffeeRingHalf, pageEdgeItems).

let svgId = 0;
const CLIP_TONES = Object.freeze({ steel: ["#5F656C", "#EEF0F2", "#7A8087"], brass: ["#7A5A22", "#F0D68A", "#9C7430"] });

function clipSvg({ left, right, top, rot, size = 1, tone = "steel", z = 2 }) {
  const [dark, light, mid] = CLIP_TONES[tone];
  const id = `jr-metal-${svgId++}`;
  const wire = "M16.5 14V48a7 7 0 0 1-14 0V9";
  const place = right != null ? `right: ${right}px` : `left: ${left}px`;
  return `<svg aria-hidden="true" width="${24 * size}" height="${60 * size}" viewBox="0 0 24 60" class="jr-deco" style="${place}; top: ${top ?? -12 * size}px; transform: rotate(${rot}deg); z-index: ${z}"><defs><linearGradient id="${id}" x1="0" x2="1"><stop offset="0" stop-color="${dark}"/><stop offset="0.45" stop-color="${light}"/><stop offset="1" stop-color="${mid}"/></linearGradient></defs><ellipse cx="9.5" cy="31" rx="10" ry="21" fill="rgba(42,29,16,0.07)"/><path d="M12.9 13V44" stroke="rgba(42,29,16,0.16)" stroke-width="2.8" stroke-linecap="round" fill="none"/><path d="${wire}" fill="none" stroke="rgba(42,29,16,0.4)" stroke-width="2.4" stroke-linecap="round" transform="translate(0.9 1.3)"/><path d="M12.9 12.5V9a5.2 5.2 0 0 0-10.4 0" fill="none" stroke="url(#${id})" stroke-width="2.4" stroke-linecap="round" opacity="0.85"/><path d="${wire}" fill="none" stroke="url(#${id})" stroke-width="2.4" stroke-linecap="round"/><path d="M3.2 44V12" stroke="rgba(255,255,255,0.5)" stroke-width="0.6" fill="none"/></svg>`;
}

function tapeHtml({ left, right, top, w, h: height, rot }) {
  const place = right != null ? `right: ${right}px` : `left: ${left}px`;
  const shape = w > height ? "0 0, 100% 0, 100% 100%, 0 100%, 2px 85%, 0 70%, 2px 55%, 0 40%, 2px 25%, 0 10%" : "0 0, 100% 0, 100% 100%, 0 100%";
  return `<span aria-hidden="true" class="jr-deco jr-tape" style="${place}; top: ${top}px; width: ${w}px; height: ${height}px; transform: rotate(${rot}deg); background: linear-gradient(${w > height ? 160 : 70}deg, rgba(255,255,255,0.32), rgba(255,250,220,0.12) 45%, rgba(255,255,255,0.24)), rgba(246,236,196,0.3); clip-path: polygon(${shape})"></span>`;
}

/** Red thread sewn as one or two lines of running stitches: one line when the band is
 * under 18 px (decisions/journal.md, Map tab). */
function sewnSvg({ left, top, length, band, across, z = 2 }) {
  const at = (u, v) => (across ? [u, v] : [v, u]);
  const stitch = (u1, v1, u2, v2) => {
    const [x1, y1] = at(u1, v1);
    const [x2, y2] = at(u2, v2);
    const d = `M${x1} ${y1}L${x2} ${y2}`;
    return `<path d="${d}" stroke="rgba(60,10,6,0.35)" stroke-width="2.4" transform="translate(0.6 0.8)"/><path d="${d}" stroke="#B3261C" stroke-width="1.8"/><path d="${d}" stroke="rgba(255,190,170,0.45)" stroke-width="0.5"/>`;
  };
  const count = Math.max(2, Math.round(length / 12));
  const step = length / count;
  const line = (v, tilt, shift) =>
    Array.from({ length: count }, (_, i) => {
      const u = i * step + shift;
      const u2 = Math.min(u + step * 0.62, length);
      return stitch(u, v + tilt * (u / length), u2, v + tilt * (u2 / length));
    }).join("");
  const lines = band >= 18 ? line(band * 0.3, -0.8, 0) + line(band * 0.7, 0.9, step * 0.12) : line(band / 2, 0.6, 0);
  const [w, height] = across ? [length, band] : [band, length];
  return `<svg aria-hidden="true" class="jr-deco" width="${w}" height="${height}" viewBox="0 0 ${w} ${height}" style="left: ${left}px; top: ${top}px; z-index: ${z}" fill="none" stroke-linecap="round">${lines}</svg>`;
}

function brassCornerSvg(corner, size) {
  const id = `jr-brass-${svgId++}`;
  const [v, side] = corner.split("-");
  return `<svg aria-hidden="true" class="jr-deco jr-brass" width="${size}" height="${size}" viewBox="0 0 34 34" style="${v}: -3px; ${side}: -3px; transform: scale(${side === "right" ? -1 : 1}, ${v === "bottom" ? -1 : 1})"><defs><linearGradient id="${id}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#F0D68A"/><stop offset="0.4" stop-color="#B8893A"/><stop offset="1" stop-color="#6E4E1C"/></linearGradient></defs><path d="M0 34V18Q0 0 18 0H34L0 34Z" fill="url(#${id})" stroke="#5A3E14" stroke-width="1"/><circle cx="10" cy="10" r="2.6" fill="#7A5A22" stroke="#F0D68A" stroke-width="0.8"/></svg>`;
}

/** A random source with a seed, so the decorations stay the same for one game. */
function random(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The decorations picked once per game (decisions/journal.md, Other decorations). */
function pickDecorations(seed) {
  const next = random(seed);
  const maybe = (chance) => next() < chance;
  const page = () => ({
    outer: maybe(0.6) ? { at: 0.2 + next() * 0.6 } : null,
    top: maybe(0.6) ? { at: 0.15 + next() * 0.6, tone: maybe(0.5) ? "brass" : "steel" } : null,
  });
  return {
    left: page(),
    right: page(),
    coffee: maybe(0.5) ? { bottom: 70 + next() * 200, rot: -30 + next() * 60 } : null,
    ticket: maybe(0.7),
    note: maybe(0.7),
    thread: maybe(0.7),
  };
}

export function createJournal() {
  let context = null;
  let root = null;
  let open = false;
  let shown = false;
  let stage = { w: 0, h: 0 };
  let safe = { top: 0, right: 0, bottom: 0, left: 0 };
  let input = "keyboard";
  let gamepadId = "";
  let painter = null;

  let section = SECTIONS[0];
  let page = 0;
  let form = FORMS.BOOK;
  let scale = 1;
  let data = null;
  let lastLength = -1;
  let decorations = pickDecorations(Math.random() * 2 ** 32);
  let pages = [];
  let pagesKey = "";
  let focus = -1;
  let details = false;
  let table = new Map();
  const repeat = createRepeat();
  let padWasPressed = [];
  /** The scroll box of the section (Hints, Map, and People in the page form), or null. */
  let scrollBox = null;
  let mapView = null;

  // Data.

  function readData() {
    const { core } = context;
    const length = core.journalLen();
    if (length < lastLength) {
      decorations = pickDecorations(Math.random() * 2 ** 32);
      page = 0;
    }
    if (length !== lastLength) page = 0;
    lastLength = length;
    const lines = core.journal();
    const map = core.worldMap();
    data = {
      lines,
      entries: peopleEntries(lines),
      requests: hintRequests(lines, core.journalRequests()),
      places: placesWithPeople(lines),
      map,
      hasMap: Boolean(map) && core.hasMap(),
    };
    pagesKey = "";
    if (focus < 0 || !map || focus >= map.cells.length) focus = map ? map.heroCell : -1;
  }

  function readBindings() {
    const { core, keyStyle } = context;
    table = new Map(core.bindings(keyStyle, gamepadId).map((binding) => [binding.action, binding]));
  }

  // Prompts.

  const family = () => gamepadFamily(gamepadId);
  const keyed = () => input === "keyboard" || input === "gamepad";

  /** The prompt of `action` for the current input, or null (mouse, touch, no binding). */
  function prompt(action, { paper = false, size = 22 } = {}) {
    const binding = table.get(action);
    if (input === "keyboard") return capsElement(binding?.keyboardPrompt?.caps, { paper });
    if (input === "gamepad") {
      const glyph = binding?.gamepadPrompt && gamepadGlyph(binding.gamepadPrompt.symbol, family(), size);
      return glyph ? fromHtml("span", "jr-glyph", glyph) : null;
    }
    return null;
  }

  /** A row of prompts `[[symbol element, text]]` for a hint line. */
  function hintRow(items, className = "jr-hint") {
    return h(
      "div",
      className,
      items.map(([symbols, text]) => h("span", "jr-hint-item", symbols.filter(Boolean), h("span", "", text))),
    );
  }

  /** The key caps of the four walks (W A S D by default), for "Select a place". */
  function walkCaps() {
    const caps = ["walk-up", "walk-left", "walk-down", "walk-right"].map((action) => table.get(action)?.keyboardPrompt?.caps?.at(-1));
    return capsElement(caps.filter(Boolean), { paper: true });
  }

  // Layout of the form.

  function chooseForm() {
    const width = stage.w - safe.left - safe.right;
    const height = stage.h - safe.top - safe.bottom - BAR_HEIGHT.book;
    const bookScale = Math.min(width / BOOK.width, height / BOOK.height, BOOK.maxScale);
    if (bookScale >= BOOK.minScale && width >= height) {
      form = FORMS.BOOK;
      scale = bookScale;
      return { width: BOOK.width, height: BOOK.height, bar: BAR_HEIGHT.book };
    }
    form = FORMS.PAGE;
    const pageHeight = stage.h - safe.top - safe.bottom - BAR_HEIGHT.page;
    scale = width >= PAGE.wideScaleFrom ? Math.min(width / 560, pageHeight / 800, PAGE.maxScale) : 1;
    scale = Math.max(1, scale);
    return { width: Math.min(width / scale, PAGE.maxWidth), height: pageHeight / scale, bar: BAR_HEIGHT.page };
  }

  // Rendering.

  function render() {
    if (!open || !root || !data) return;
    readBindings();
    const size = chooseForm();
    root.dataset.form = form;
    root.dataset.input = input;
    root.dataset.section = section;
    root.style.setProperty("--jr-safe-top", `${safe.top}px`);
    root.style.setProperty("--jr-safe-right", `${safe.right}px`);
    root.style.setProperty("--jr-safe-bottom", `${safe.bottom}px`);
    root.style.setProperty("--jr-safe-left", `${safe.left}px`);
    root.style.setProperty("--jr-bar", `${size.bar}px`);

    const body = h("div", "jr-body");
    const scaler = h("div", "jr-scaler");
    const free = stage.h - safe.top - safe.bottom - size.bar - size.height * scale;
    Object.assign(scaler.style, {
      width: `${size.width}px`,
      height: `${size.height}px`,
      top: `${Math.max(0, free / 2)}px`,
      transform: `translateX(-50%) scale(${scale})`,
    });
    body.append(scaler);
    root.replaceChildren(topBar(), body);
    scrollBox = null;
    mapView = null;
    if (form === FORMS.BOOK) renderBook(scaler);
    else renderPage(scaler);
  }

  function topBar() {
    const title = h("h2", "jr-title", "Journal");
    title.id = "jr-title";
    const pill = h("span", "paused-pill", "Paused");
    let close;
    if (keyed()) {
      close = button("jr-back", "Close the journal and resume", closeJournal, prompt("close"), h("span", "", "Back"));
    } else {
      close = button("round-button jr-close", "Close the journal and resume", closeJournal, "✕");
    }
    return h("header", "jr-bar", title, pill, close);
  }

  function tabKey(name) {
    if (input === "keyboard") {
      const caps = capsElement([String(SECTIONS.indexOf(name) + 1)], { paper: true });
      return caps && h("span", "jr-tab-key", caps);
    }
    if (input !== "gamepad" || name === section) return null;
    const action = name === stepSection(section, -1) ? "journal-previous-section" : "journal-next-section";
    const symbol = prompt(action, { paper: true, size: 26 });
    return symbol && h("span", "jr-tab-key jr-tab-pad", symbol);
  }

  function tabFastener(name, on, side) {
    if (side) {
      if (name === "people") return clipSvg({ left: on ? 88 : 68, top: -22, rot: -45, size: 0.9, z: on ? 4 : 0 });
      if (name === "hints") return tapeHtml({ left: on ? 74 : 50, top: 46, w: 40, h: 24, rot: -4 });
      return on ? sewnSvg({ left: 88, top: 12, length: 94, band: 16 }) : "";
    }
    const lift = input === "gamepad" ? 14 : 0;
    if (name === "people") return clipSvg({ right: -5, top: (on ? 29 : 25) + lift, rot: 45, size: 0.8, z: on ? 4 : 0 });
    if (name === "hints") return tapeHtml({ right: 12, top: (on ? 36 : 26) + lift, w: 22, h: 30, rot: 3 });
    return on ? sewnSvg({ left: 10, top: 44 + lift, length: 56, band: 12, across: true }) : "";
  }

  function tabs(side) {
    const list = h("div", `jr-tabs ${side ? "jr-tabs-side" : "jr-tabs-top"}`);
    list.setAttribute("role", "tablist");
    list.setAttribute("aria-label", "Journal sections");
    if (side) list.setAttribute("aria-orientation", "vertical");
    for (const name of SECTIONS) {
      const on = name === section;
      const label = h("span", "jr-tab-label", SECTION_TITLES[name]);
      const tab = button("jr-tab", null, () => setSection(name), h("span", "jr-tab-text", label, tabKey(name)));
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-selected", String(on));
      tab.dataset.on = String(on);
      tab.style.setProperty("--jr-tab-color", TAB_COLORS[name]);
      tab.insertAdjacentHTML("afterbegin", tabFastener(name, on, side));
      list.append(tab);
    }
    return list;
  }

  function stitches(inset, radius) {
    const node = h("div", "jr-stitches");
    node.setAttribute("aria-hidden", "true");
    Object.assign(node.style, { inset: `${inset}px`, borderRadius: `${radius}px` });
    return node;
  }

  function paperPage(side) {
    const article = h("article", `jr-page jr-page-${side}`);
    const content = h("div", "jr-page-body");
    article.append(content);
    return { article, content };
  }

  function decoratePage(article, side) {
    const deco = decorations[side];
    if (!deco) return;
    if (deco.top) article.insertAdjacentHTML("beforeend", clipSvg({ left: Math.round(60 + deco.top.at * 420), rot: 4, size: 0.75, tone: deco.top.tone }));
    if (deco.outer) {
      const edge = side === "left" ? { left: -10 } : { right: -10 };
      article.insertAdjacentHTML("beforeend", clipSvg({ ...edge, top: Math.round(80 + deco.outer.at * 480), rot: side === "left" ? -88 : 92, size: 0.8 }));
    }
  }

  function renderBook(scaler) {
    const book = h("div", "jr-book leather-oiled");
    book.append(stitches(8, 13));
    book.insertAdjacentHTML("beforeend", ["top-left", "top-right", "bottom-left", "bottom-right"].map((c) => brassCornerSvg(c, 40)).join(""));
    book.append(tabs(true));
    const left = paperPage("left");
    const right = paperPage("right");
    book.append(h("div", "jr-stack jr-stack-left"), left.article, right.article, h("div", "jr-stack jr-stack-right"));
    edgeItems(book);
    if (decorations.coffee) {
      const ring = h("div", "jr-coffee");
      ring.setAttribute("aria-hidden", "true");
      ring.style.bottom = `${Math.round(decorations.coffee.bottom)}px`;
      ring.style.transform = `translateX(-50%) rotate(${Math.round(decorations.coffee.rot)}deg)`;
      book.append(ring);
    }
    decoratePage(left.article, "left");
    decoratePage(right.article, "right");
    const caption = h("div", "jr-caption");
    scaler.append(book, caption);
    if (section === "people") renderPeopleBook(left, right, caption);
    else if (section === "hints") renderHintsBook(left, right, caption);
    else renderMapBook(left, right, caption);
  }

  function edgeItems(book) {
    if (decorations.ticket) book.append(h("div", "jr-edge jr-ticket"));
    if (decorations.note) book.append(h("div", "jr-edge jr-note"));
    if (decorations.thread) book.append(h("div", "jr-edge jr-thread"));
  }

  function renderPage(scaler) {
    const lifted = input === "gamepad";
    const book = h("div", `jr-book jr-book-page leather-oiled${lifted ? " is-lifted" : ""}`);
    book.append(stitches(4, 10));
    book.insertAdjacentHTML("beforeend", ["top-left", "top-right"].map((c) => brassCornerSvg(c, 30)).join(""));
    book.append(tabs(false));
    const one = paperPage("right");
    book.append(one.article, h("div", "jr-stack jr-stack-right"));
    scaler.append(book);
    if (section === "people") renderPeoplePage(one);
    else {
      one.content.classList.add("is-scroll");
      scrollBox = one.content;
      const fade = h("div", "jr-fade");
      fade.setAttribute("aria-hidden", "true");
      if (keyed()) fade.append(scrollPill());
      scaler.append(fade);
      if (section === "hints") renderHintsPage(one);
      else renderMapPage(one);
    }
  }

  function scrollPill() {
    if (input === "keyboard") {
      const up = table.get("scroll-up")?.keyboardPrompt?.caps ?? [];
      const down = table.get("scroll-down")?.keyboardPrompt?.caps ?? [];
      const [modifier, ...upKeys] = up.length > 1 ? up : [null, ...up];
      const downKeys = down.length > 1 ? down.slice(1) : down;
      const symbols = [modifier && capsElement([modifier]), modifier && h("span", "jr-plus", "+"), capsElement([...upKeys, ...downKeys])];
      return h("span", "jr-pill", hintRow([[symbols, "Scroll"]], "jr-hint jr-hint-dark"));
    }
    return h("span", "jr-pill", hintRow([[[prompt("scroll-down")], "Scroll"]], "jr-hint jr-hint-dark"));
  }

  function pageHead(title, subtitle) {
    return h("div", "jr-head", h("div", "jr-head-title", title), subtitle ? h("div", "jr-head-sub", subtitle) : null);
  }

  // People.

  function face(person, size) {
    const box = h("span", "jr-face");
    box.style.setProperty("--jr-face", `${size}px`);
    const tile = person.speaker === "hero" ? HERO_TILE : person.speaker === "tile" ? person.speakerId : null;
    const url = tile != null ? itemPictureUrl(context.core, tile) : "";
    if (url) {
      const image = h("img", "item-picture");
      image.alt = "";
      image.src = url;
      box.append(image);
    } else {
      box.append(h("span", "jr-face-unknown", "?"));
    }
    return box;
  }

  const miniUrls = new Map();
  const miniCellSize = (size) => Math.max(2, Math.floor((size - 4) / data.map.side));

  /** The picture of the whole map for the mini maps (no hero pin), one for each size. */
  function miniMapUrl(size) {
    const key = `${size}:${realMiniatures()}`;
    if (miniUrls.has(key)) return miniUrls.get(key);
    const canvas = document.createElement("canvas");
    painter.draw(canvas, { ...data.map, heroCell: -1 }, { cellSize: miniCellSize(size), miniatures: realMiniatures(), dpr: 3 });
    const url = canvas.toDataURL();
    miniUrls.set(key, url);
    return url;
  }

  /** The mini map of an entry, with the talk zone in a gold frame and the speaker picture on
   * its corner; "No map yet" before the map is found. */
  function miniMap(person, cell, size) {
    const box = h("div", "jr-mini");
    box.style.setProperty("--jr-mini", `${size}px`);
    const badge = Math.round(size * 0.5);
    box.setAttribute("role", "img");
    if (data.hasMap && cell != null && data.map) {
      box.setAttribute("aria-label", `Map: where you talked to ${person.name}`);
      const cellSize = miniCellSize(size);
      const grid = h("div", "jr-mini-grid");
      grid.style.setProperty("--jr-mini-side", `${cellSize * data.map.side}px`);
      const image = h("img", "jr-mini-map");
      image.alt = "";
      image.src = miniMapUrl(size);
      const here = h("span", "jr-mini-here");
      const { x, y } = cellRect(cell, cellSize, data.map.side);
      Object.assign(here.style, { left: `${x - 2}px`, top: `${y - 2}px`, width: `${cellSize + 4}px`, height: `${cellSize + 4}px` });
      grid.append(image, here);
      box.append(grid);
    } else {
      box.classList.add("is-empty");
      box.setAttribute("aria-label", `No map yet: find the map to see where you talked to ${person.name}`);
      box.append(h("span", "jr-mini-text", "No map yet"));
    }
    const corner = h("span", "jr-mini-badge", face(person, badge - 6));
    corner.style.setProperty("--jr-badge", `${badge}px`);
    box.append(corner);
    return box;
  }

  const miniSize = () => (form === FORMS.BOOK ? 84 : 60);

  /** The atoms of an entry: the head, then for each talk its label and its lines. */
  function entryItems(entry) {
    const items = [];
    for (const talk of entry.talks) {
      if (talk.label) items.push({ node: () => h("div", "jr-talk", talk.label), keepWithNext: true });
      for (const line of talk.lines) items.push({ node: () => richText("p", "jr-line", line.text), keepWithNext: false });
    }
    return items;
  }

  function entryHead(entry, continued) {
    return h(
      "div",
      "jr-name-line",
      h("div", "jr-name", entry.name),
      h("span", "jr-sub", continued ? `${entry.subtitle} · continued` : entry.subtitle),
    );
  }

  function entryNode(entry, body) {
    return h("div", "jr-entry", h("div", "jr-entry-map", miniMap(entry, entry.mapCell, miniSize())), body);
  }

  /** Measures the entries in `content` and puts them on pages. */
  function paginatePeople(content) {
    const key = `${lastLength}|${form}|${content.clientWidth}|${content.clientHeight}|${data.hasMap}`;
    if (key === pagesKey) return;
    pagesKey = key;
    const measure = h("div", "jr-measure");
    content.append(measure);
    const blocks = data.entries.map((entry) => {
      const items = entryItems(entry);
      const head = entryHead(entry, true);
      const nodes = items.map((item) => item.node());
      const body = h("div", "jr-entry-body", head, nodes);
      const node = entryNode(entry, body);
      measure.append(node);
      const minHeight = node.querySelector(".jr-entry-map").offsetHeight;
      return {
        head: head.offsetHeight,
        minHeight,
        items: nodes.map((one, index) => ({ height: one.offsetHeight + 1, keepWithNext: items[index].keepWithNext })),
      };
    });
    pages = paginate(blocks, content.clientHeight - 2, ENTRY_GAP);
    measure.remove();
  }

  function fillPeoplePage(content, index) {
    const parts = pages[index] ?? [];
    parts.forEach((part, at) => {
      if (at) content.append(h("div", "jr-rule"));
      const entry = data.entries[part.block];
      const items = entryItems(entry).slice(part.from, part.to);
      content.append(entryNode(entry, h("div", "jr-entry-body", entryHead(entry, part.continued), items.map((item) => item.node()))));
    });
  }

  function emptyPeople(content) {
    content.append(
      pageHead("People", "No talks yet"),
      h("p", "jr-empty", "Talk to the people that you meet. What they say goes in this journal."),
    );
  }

  function pageButton(label, enabled, delta, symbol, symbolFirst) {
    const node = button("jr-page-button", null, () => turnPage(delta), symbolFirst ? symbol : null, h("span", "jr-page-button-text", label), symbolFirst ? null : symbol);
    node.disabled = !enabled;
    return node;
  }

  const newerButton = () => pageButton("Newer", page > 0, -1, prompt("journal-previous-page", { paper: true }), true);
  const olderButton = (last) => pageButton("Older", page < last, 1, prompt("journal-next-page", { paper: true }), false);

  /** Page footers go in before the paging, so the page body has its final height. */
  function footer(article, className) {
    const foot = h("div", `jr-foot ${className}`, pageButton("Newer", false, -1, prompt("journal-previous-page", { paper: true }), true));
    article.append(foot);
    return foot;
  }

  function renderPeopleBook(left, right, caption) {
    if (!data.entries.length) {
      emptyPeople(left.content);
      caption.textContent = "People";
      return;
    }
    const leftFoot = footer(left.article, "jr-foot-left");
    const rightFoot = footer(right.article, "jr-foot-right");
    paginatePeople(left.content);
    const last = pages.length - 1;
    page = Math.min(page - (page % 2), last - (last % 2));
    fillPeoplePage(left.content, page);
    fillPeoplePage(right.content, page + 1);
    leftFoot.replaceChildren(newerButton(), h("span", "jr-number", String(page + 1)));
    const rightNumber = page + 1 <= last ? h("span", "jr-number", String(page + 2)) : null;
    rightFoot.replaceChildren(...[rightNumber, olderButton(last - 1)].filter(Boolean));
    const shownLast = Math.min(page + 2, pages.length);
    caption.textContent = shownLast > page + 1 ? `Pages ${page + 1}–${shownLast} of ${pages.length}` : `Page ${page + 1} of ${pages.length}`;
  }

  function renderPeoplePage(one) {
    if (!data.entries.length) {
      emptyPeople(one.content);
      return;
    }
    const foot = footer(one.article, "jr-foot-page");
    paginatePeople(one.content);
    const last = pages.length - 1;
    page = Math.min(page, last);
    fillPeoplePage(one.content, page);
    foot.replaceChildren(newerButton(), h("span", "jr-number", `${page + 1} / ${pages.length}`), olderButton(last));
  }

  // Hints (H2, "Requests").

  function requestCard(request, done) {
    const person = { ...request };
    const body = h(
      "div",
      "jr-entry-body",
      h("div", "jr-request-head", h("div", "jr-name", request.name), done ? h("span", "jr-stamp", "Done") : null),
      h("div", done ? "jr-ask is-done" : "jr-ask", request.ask.map((text) => richText("p", "jr-line", text))),
      done && request.then.length ? [h("div", "jr-talk", "Then"), request.then.map((text) => richText("p", "jr-line", text))] : null,
    );
    return h("div", "jr-entry jr-request", h("div", "jr-entry-map", miniMap(person, request.mapCell, miniSize())), body);
  }

  function requestList(list, done, emptyText) {
    if (!list.length) return [h("p", "jr-empty", emptyText)];
    return list.flatMap((request, index) => [index ? h("div", "jr-rule") : null, requestCard(request, done)]).filter(Boolean);
  }

  function renderHintsBook(left, right, caption) {
    const { open: openList, done } = data.requests;
    for (const part of [left, right]) part.content.classList.add("is-scroll");
    scrollBox = left.content;
    left.content.append(pageHead("Open requests", `${openList.length} to do`), ...requestList(openList, false, "Nobody asks you for anything now."));
    right.content.append(pageHead("Done", `${done.length} done`), ...requestList(done, true, "No request done yet."));
    caption.textContent = "Hints · Requests";
  }

  function renderHintsPage(one) {
    const { open: openList, done } = data.requests;
    one.content.append(pageHead("Requests", `${openList.length} open · ${done.length} done`));
    if (!openList.length && !done.length) {
      one.content.append(h("p", "jr-empty", "When someone asks you for something, the request goes here."));
      return;
    }
    one.content.append(...requestList(openList, false, "Nobody asks you for anything now."));
    if (done.length) one.content.append(h("div", "jr-rule"), ...requestList(done, true, ""));
  }

  // Map (M2, "Map sheet, unfolded").

  function placeRows(compact) {
    const list = h("div", "jr-places");
    const { map } = data;
    data.places.forEach((place, index) => {
      if (index && !compact) list.append(h("div", "jr-rule"));
      const cell = map?.cells[place.cell] ?? null;
      const swatch = h("span", "jr-swatch");
      swatch.style.background = painter.palette[cell?.terrain] ?? painter.palette.neutral;
      const row = button(
        "jr-place",
        null,
        () => {
          if (!data.hasMap) return;
          focus = place.cell;
          details = cell?.zone != null;
          render();
          revealFocus();
        },
        swatch,
        h("span", "jr-place-name", placeName(cell)),
        h("span", "jr-place-faces", place.people.map((person) => face(person, compact ? 26 : 30))),
      );
      row.disabled = !data.hasMap;
      list.append(row);
    });
    if (!data.places.length) list.append(h("p", "jr-empty", "No places with people yet."));
    return list;
  }

  function mapKeyGrid() {
    const grid = h("div", "jr-key");
    for (const row of mapKey()) {
      for (const entry of row) {
        const sample = document.createElement("canvas");
        sample.className = "jr-key-sample";
        painter.drawSample(sample, entry.view ?? null, 18, { hero: Boolean(entry.hero), dpr: 3 });
        grid.append(h("span", "jr-key-item", sample, h("span", "", entry.label)));
      }
    }
    return grid;
  }

  function mapHint() {
    if (input === "keyboard" || input === "gamepad") {
      const select = input === "keyboard" ? [walkCaps()] : [fromHtml("span", "jr-glyph", gamepadGlyph("gamepad/dpad-up", family(), 22) ?? ""), fromHtml("span", "jr-glyph", gamepadGlyph("stick/left/up", family(), 22) ?? "")];
      const toggle = input === "keyboard" ? capsElement(["E"], { paper: true }) : prompt("action", { paper: true });
      return hintRow([
        [select, "Select a place"],
        [[toggle], details ? "Close details" : "View details"],
      ]);
    }
    const verb = input === "touch" ? "Tap" : "Click";
    return h("div", "jr-hint", details ? `${verb} the ✕ or outside the note to close it` : `${verb} a place to see who is there`);
  }

  function noMapYet(size) {
    const box = h("div", "jr-no-map", h("span", "jr-no-map-mark", "?"), h("span", "jr-no-map-title", "No map yet"), h("span", "jr-no-map-sub", "Find the map: the world shows here."));
    box.style.setProperty("--jr-sheet", `${size}px`);
    return box;
  }

  /** The map sheet: the interactive map on a paper sheet with creases. */
  function mapSheet(size, rotation) {
    if (!data.hasMap) return noMapYet(size);
    const { map } = data;
    const cellSize = Math.max(8, Math.floor(size / map.side));
    const holder = h("div", "jr-sheet");
    holder.style.transform = `rotate(${rotation}deg)`;
    const paperSheet = h("div", "jr-sheet-paper");
    const canvas = document.createElement("canvas");
    canvas.className = "jr-sheet-map";
    const ring = keyed() || details ? focus : -1;
    painter.draw(canvas, map, { cellSize, focus: ring, miniatures: realMiniatures() });
    canvas.addEventListener("click", (event) => {
      event.stopPropagation();
      const index = cellAt(event.offsetX, event.offsetY, cellSize, map.side);
      if (index < 0 || map.cells[index]?.zone == null) {
        setDetails(false);
        return;
      }
      focus = index;
      details = true;
      render();
    });
    const creases = h("span", "jr-creases");
    creases.setAttribute("aria-hidden", "true");
    paperSheet.append(canvas, creases);
    holder.append(paperSheet);
    mapView = { canvas, cellSize, side: map.side };
    return holder;
  }

  function personLastLine(person) {
    return data.lines.findLast((line) => speakerKey(line) === person.key)?.text ?? "";
  }

  function readInPeople(person) {
    const entryIndex = data.entries.findIndex((entry) => entry.key === person.key);
    if (entryIndex < 0) return;
    details = false;
    section = "people";
    render();
    const index = pageOfEntry(pages, data.entries, person.key);
    if (index >= 0) {
      page = form === FORMS.BOOK ? index - (index % 2) : index;
      render();
    }
  }

  function bubble() {
    const { map } = data;
    const cell = map.cells[focus];
    const info = bubbleInfo(cell, focus === map.heroCell);
    if (!info) return null;
    const people = data.places.find((place) => place.cell === focus)?.people ?? [];
    const sample = document.createElement("canvas");
    painter.drawSample(sample, info.view, 22, { dpr: 3 });
    const paperBox = h("div", "jr-bubble-paper", h("div", "jr-bubble-title", sample, h("span", "", info.title)));
    if (info.text) {
      const status = h("div", "jr-bubble-status");
      if (info.verb && info.neededItem != null) {
        const chip = h("span", "jr-chip");
        const url = itemPictureUrl(context.core, info.neededItem);
        if (url) {
          const image = h("img", "item-picture");
          image.alt = "";
          image.src = url;
          chip.append(image);
        }
        chip.append(context.core.itemName(info.neededItem));
        status.append(`${info.verb} `, chip);
      } else {
        status.append(info.text);
      }
      paperBox.append(status);
    }
    for (const person of people) {
      paperBox.append(
        h("div", "jr-bubble-person", h("div", "jr-bubble-who", face(person, 26), person.name), h("p", "jr-bubble-line", `“${personLastLine(person)}”`)),
      );
    }
    const actions = h("div", "jr-bubble-actions");
    if (people.length) {
      const read = input === "keyboard" ? capsElement(["F"], { paper: true }) : input === "gamepad" ? fromHtml("span", "jr-glyph", gamepadGlyph("gamepad/west", family(), 22) ?? "") : null;
      actions.append(button("jr-ink-button", null, () => readInPeople(people[0]), read, h("span", "", "Read in People")));
    }
    if (keyed()) {
      const closeKey = input === "keyboard" ? capsElement(["E"], { paper: true }) : prompt("action", { paper: true });
      actions.append(button("jr-ink-button", null, () => setDetails(false), closeKey, h("span", "", "Close")));
    }
    if (actions.childElementCount) paperBox.append(actions);
    if (!keyed()) paperBox.append(button("jr-bubble-close", "Close the details", () => setDetails(false), "✕"));
    const node = h("div", "jr-bubble", h("div", "jr-bubble-tip"), paperBox);
    node.addEventListener("click", (event) => event.stopPropagation());
    return node;
  }

  /** Puts the bubble of the focused cell under (or over) the cell, inside `content`. */
  function placeDetails(content) {
    if (!details || !mapView || focus < 0) return;
    const node = bubble();
    if (!node) return;
    content.append(node);
    node.style.width = `${Math.min(form === FORMS.BOOK ? 300 : 260, content.clientWidth - 12)}px`;
    const rect = cellRect(focus, mapView.cellSize, mapView.side);
    const canvasBox = mapView.canvas.getBoundingClientRect();
    const contentBox = content.getBoundingClientRect();
    const k = canvasBox.width / mapView.canvas.offsetWidth;
    const anchor = {
      x: (canvasBox.left - contentBox.left) / k + rect.x,
      y: (canvasBox.top - contentBox.top) / k + content.scrollTop + rect.y,
      w: rect.w,
      h: rect.h,
    };
    const size = { w: node.offsetWidth, h: node.offsetHeight };
    const bounds = { x: 0, y: content.scrollTop, w: content.clientWidth, h: Math.max(content.clientHeight, content.scrollHeight - content.scrollTop) };
    const place = placeBubble(anchor, size, bounds, 14);
    node.dataset.below = String(place.below);
    node.style.left = `${place.left}px`;
    node.style.top = `${place.top}px`;
    node.style.setProperty("--jr-tip", `${place.tipX}px`);
  }

  function renderMapBook(left, right, caption) {
    const count = data.places.length;
    left.content.append(
      pageHead("Places", count === 1 ? "1 place with people" : `${count} places with people`),
      placeRows(false),
    );
    if (data.hasMap) left.content.append(h("div", "jr-key-block", pageHead("Key"), mapKeyGrid()));
    left.content.classList.add("is-scroll");
    right.content.append(pageHead("Map"), mapSheet(470, 0.8));
    if (data.hasMap) right.content.append(h("div", "jr-map-foot", mapHint()));
    scrollBox = left.content;
    caption.textContent = "Map";
    placeDetails(right.content);
  }

  function renderMapPage(one) {
    one.content.append(mapSheet(278, 0.6));
    if (data.hasMap) one.content.append(mapHint());
    one.content.append(pageHead("Places"), placeRows(true));
    if (data.hasMap) one.content.append(pageHead("Key"), mapKeyGrid());
    placeDetails(one.content);
  }

  function revealFocus() {
    if (form !== FORMS.PAGE || !scrollBox) return;
    const node = scrollBox.querySelector(".jr-bubble") ?? scrollBox.querySelector(".jr-sheet");
    node?.scrollIntoView({ block: "nearest" });
  }

  // Actions.

  function setSection(name) {
    if (name === section) return;
    section = name;
    details = false;
    render();
  }

  function turnPage(delta) {
    if (section !== "people" || !pages.length) return;
    const step = form === FORMS.BOOK ? 2 * Math.sign(delta) : Math.sign(delta);
    const next = page + step;
    if (next < 0 || next > pages.length - 1) return;
    page = next;
    render();
  }

  function setDetails(on) {
    if (details === on) return;
    details = on && data?.hasMap && focus >= 0;
    render();
    if (details) revealFocus();
  }

  function moveSelection(direction) {
    if (!data?.hasMap) return;
    const next = moveFocus(data.map, focus, direction);
    if (next === focus) return;
    focus = next;
    render();
    revealFocus();
  }

  function readFocusedPlace() {
    const people = data?.places.find((place) => place.cell === focus)?.people ?? [];
    if (details && people.length) readInPeople(people[0]);
  }

  function scroll(delta) {
    scrollBox?.scrollBy({ top: delta, behavior: "smooth" });
  }

  function closeJournal() {
    context.screens.close(SCREEN);
  }

  const isTop = () => open && context.screens.top() === SCREEN;

  function key(event) {
    if (event.type && event.type !== "keydown") return false;
    if (!open || event.ctrlKey || event.metaKey || event.altKey) return false;
    // Esc that the screen does not use closes the journal (main.js); with open details, it
    // closes the details first.
    if (event.code === "Escape" && details) {
      setDetails(false);
      return true;
    }
    const digit = /^Digit([1-9])$/.exec(event.code);
    if (digit && !event.shiftKey) {
      const name = SECTIONS[Number(digit[1]) - 1];
      if (!name) return false;
      setSection(name);
      return true;
    }
    if (section !== "map" || event.shiftKey) return false;
    const direction = ARROWS[event.code] ?? WALK_ACTIONS.find(([action]) => chordMatches(table.get(action)?.keyboardPrompt?.symbol, event))?.[1];
    if (direction) {
      moveSelection(direction);
      return true;
    }
    if (event.repeat) return false;
    if (event.code === "KeyE" || event.code === "Enter" || event.code === "NumpadEnter") {
      setDetails(!details);
      return true;
    }
    if (event.code === "KeyF") {
      readFocusedPlace();
      return true;
    }
    return false;
  }

  function pollGamepad(now) {
    const pad = [...(navigator.getGamepads?.() ?? [])].find((one) => one?.mapping === "standard" && one.connected);
    if (!pad) return;
    const pressed = pad.buttons.map((one) => one.pressed);
    const edge = (index) => pressed[index] && !padWasPressed[index];
    if (repeat.step(padDirection(pressed, pad.axes), now)) moveSelection(padDirection(pressed, pad.axes));
    if (edge(PAD_BUTTONS.SOUTH)) setDetails(!details);
    if (edge(PAD_WEST)) readFocusedPlace();
    padWasPressed = pressed;
  }

  function setOpen(on) {
    open = on;
    root.hidden = !on;
    if (on) {
      readData();
      details = false;
      padWasPressed = [...(navigator.getGamepads?.() ?? [])].find((one) => one?.mapping === "standard")?.buttons.map((one) => one.pressed) ?? [];
      render();
      root.focus({ preventScroll: true });
    } else {
      root.replaceChildren();
      miniUrls.clear();
    }
  }

  function onAction(name) {
    if (!isTop()) return;
    switch (name) {
      case "close":
        if (details) setDetails(false);
        else closeJournal();
        break;
      case "journal-next-page":
        turnPage(1);
        break;
      case "journal-previous-page":
        turnPage(-1);
        break;
      case "journal-next-section":
        setSection(stepSection(section, 1));
        break;
      case "journal-previous-section":
        setSection(stepSection(section, -1));
        break;
      case "scroll-down":
        scroll(SCROLL_STEP);
        break;
      case "scroll-up":
        scroll(-SCROLL_STEP);
        break;
      default:
        break;
    }
  }

  return {
    mount(element, shellContext) {
      context = shellContext;
      addStylesheet();
      painter = createMapPainter(context.core);
      root = h("div", "journal");
      root.hidden = true;
      root.tabIndex = -1;
      root.setAttribute("role", "dialog");
      root.setAttribute("aria-modal", "true");
      root.setAttribute("aria-labelledby", "jr-title");
      root.addEventListener("click", () => {
        if (details) setDetails(false);
      });
      element.append(root);
      context.screens.register(SCREEN, { show: (on) => setOpen(on), key });
      context.on("journal", () => {
        if (open && context.screens.top() !== SCREEN) return;
        context.screens.toggle(SCREEN);
      });
      for (const name of ["close", "journal-next-page", "journal-previous-page", "journal-next-section", "journal-previous-section", "scroll-down", "scroll-up"]) {
        context.on(name, () => onAction(name));
      }
      context.on("input", (detail) => {
        const changed = detail.kind !== input || (detail.gamepadId ?? "") !== gamepadId;
        input = detail.kind;
        gamepadId = detail.gamepadId ?? "";
        if (changed && open) render();
      });
      context.on("bindings", () => open && render());
    },
    layout(rect, layout) {
      if (!rect) {
        if (root) root.hidden = true;
        return;
      }
      root.hidden = !open;
      stage = { w: rect.w, h: rect.h };
      safe = { top: 0, right: 0, bottom: 0, left: 0, ...layout.safeArea };
      input = layout.input ?? input;
      pagesKey = "";
      render();
    },
    show(on) {
      shown = on;
      if (!on && open) context.screens.close(SCREEN);
    },
    frame({ core }) {
      if (!open || !shown) return;
      if (core.journalLen() !== lastLength) {
        readData();
        render();
      }
      if (section === "map" && input === "gamepad" && isTop()) pollGamepad(performance.now());
    },
  };
}
