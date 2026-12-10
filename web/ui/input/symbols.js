// The input symbols of the prompts, as HTML text: key caps (styles B and D), gamepad
// buttons (style A, "Dark keys"), mouse buttons, the tap hand, the walk pad and the attack
// button. The drawings are copies of the mockup generators in docs/ui-rework/mockups:
// keys.js (`cap`, `macIcons`), gamepads.js (`families`, `face`, `key`, `dpad`, `stick`,
// `createKey`, `diamond`), input-prompts.js (`mouse`, `tapIcon`, `touchPad`, `attackBtn`).
// Keep the paths equal to those files.

import { PAD_FAMILIES } from "./gamepad-ids.js";

export const escapeHtml = (text) =>
  String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const GOLD = "#D9A441";
const LIGHT = "#F2E8D5";
const PAPER_SURFACE = "#4A3520";

// Key caps (keys.js).

const MAC_ICONS = Object.freeze({
  "⎋": "M3 3L8.5 8.5M3 7V3H7M9 2.6A5.6 5.6 0 1 1 2.6 9",
  "↩": "M13 3V8H4M7 5L4 8L7 11",
  "⇧": "M8 2L14 8.5H10.5V14H5.5V8.5H2Z",
  "⌃": "M3 10L8 4L13 10",
  "⌥": "M2 4H6L10 12H14M10 4H14",
  "⌘": "M6 6H10V10H6ZM6 6V4.5A1.5 1.5 0 1 0 4.5 6H6M10 6V4.5A1.5 1.5 0 1 1 11.5 6H10M10 10V11.5A1.5 1.5 0 1 0 11.5 10H10M6 10V11.5A1.5 1.5 0 1 1 4.5 10H6",
  "⇥": "M2 8H12M9 5L12 8L9 11M14 4V12",
  "⌫": "M5.5 3H14V13H5.5L1.5 8ZM8 6L11 10M11 6L8 10",
});

/** One key cap with the text `text` (a cap of `WebChord.caps`). The macOS symbols are
 * line icons, because Josefin Sans has no key symbols. */
export function keyCap(text) {
  const path = MAC_ICONS[text];
  const face = path
    ? `<svg role="img" aria-label="${escapeHtml(text)}" width="15" height="15" viewBox="0 0 16 16" style="display: block"><path d="${path}" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>`
    : `<span class="input-cap-text">${escapeHtml(text)}</span>`;
  return `<span class="input-cap">${face}</span>`;
}

/** The caps of one chord, next to each other (for example ⇧ W). */
export const chordCaps = (caps) => `<span class="input-chord">${caps.map(keyCap).join("")}</span>`;

// Gamepad symbols, style A (gamepads.js `styles.dark`).

const DARK = Object.freeze({
  face: { bg: "#2A221A", border: "1px solid #6B5A44" },
  key: { bg: "#3A3126", border: "1px solid #6B5A44", color: LIGHT, bottom: "3px" },
  dot: GOLD,
  ring: "#8A7656",
});
const KEY_LINE = "#6B5A44";

/** The symbols of each pad family. `face` has [glyph, color, name] for the bottom (s),
 * right (e), left (w) and top (n) buttons; "dia" is the generic diamond of 4 dots. */
export const FAMILY_SYMBOLS = Object.freeze({
  [PAD_FAMILIES.XBOX]: {
    face: { s: ["A", "#6CC24A", "A"], e: ["B", "#E8574B", "B"], w: ["X", "#4A9BE8", "X"], n: ["Y", "#F2C230", "Y"] },
    lb: "LB", rb: "RB", lt: "LT", rt: "RT",
    view: ["round", "⧉", "View"], menu: ["round", "≡", "Menu"],
  },
  [PAD_FAMILIES.DUALSHOCK]: {
    face: { s: ["✕", "#8DB4F0", "Cross"], e: ["○", "#F06A6A", "Circle"], w: ["□", "#E59BC8", "Square"], n: ["△", "#4FD1B4", "Triangle"] },
    lb: "L1", rb: "R1", lt: "L2", rt: "R2",
    view: ["pill", "Share", "Share"], menu: ["pill", "Options", "Options"],
  },
  [PAD_FAMILIES.DUALSENSE]: {
    face: { s: ["✕", "#8DB4F0", "Cross"], e: ["○", "#F06A6A", "Circle"], w: ["□", "#E59BC8", "Square"], n: ["△", "#4FD1B4", "Triangle"] },
    lb: "L1", rb: "R1", lt: "L2", rt: "R2",
    view: ["create", "Create", "Create"], menu: ["pill", "Options", "Options"],
  },
  [PAD_FAMILIES.NINTENDO]: {
    face: { s: ["B", LIGHT, "B"], e: ["A", LIGHT, "A"], w: ["Y", LIGHT, "Y"], n: ["X", LIGHT, "X"] },
    lb: "L", rb: "R", lt: "ZL", rt: "ZR",
    view: ["round", "−", "Minus"], menu: ["round", "+", "Plus"],
  },
  [PAD_FAMILIES.STEAM_DECK]: {
    face: { s: ["A", LIGHT, "A"], e: ["B", LIGHT, "B"], w: ["X", LIGHT, "X"], n: ["Y", LIGHT, "Y"] },
    lb: "L1", rb: "R1", lt: "L2", rt: "R2",
    view: ["round", "⧉", "View"], menu: ["round", "≡", "Menu"],
  },
  [PAD_FAMILIES.STEAM_CONTROLLER]: {
    face: { s: ["A", "#6CC24A", "A"], e: ["B", "#E8574B", "B"], w: ["X", "#4A9BE8", "X"], n: ["Y", "#F2C230", "Y"] },
    lb: "LB", rb: "RB", lt: "LT", rt: "RT",
    view: ["round", "◀", "Back"], menu: ["round", "▶", "Start"],
  },
  [PAD_FAMILIES.GENERIC]: {
    face: { s: ["dia", null, "Bottom button"], e: ["dia", null, "Right button"], w: ["dia", null, "Left button"], n: ["dia", null, "Top button"] },
    lb: "L1", rb: "R1", lt: "L2", rt: "R2",
    view: ["pill", "Select", "Select"], menu: ["pill", "Start", "Start"],
  },
});

const familySymbols = (family) => FAMILY_SYMBOLS[family] ?? FAMILY_SYMBOLS[PAD_FAMILIES.GENERIC];

function diamond(spot, size) {
  const d = Math.round(size * 0.36);
  const half = (size - d) / 2;
  const at = { n: [half, 0], s: [half, size - d], w: [0, half], e: [size - d, half] };
  const dots = Object.entries(at)
    .map(
      ([name, [x, y]]) =>
        `<i style="position: absolute; left: ${x}px; top: ${y}px; width: ${d}px; height: ${d}px; box-sizing: border-box; border-radius: 50%; border: 1px solid ${DARK.ring}; background: ${name === spot ? DARK.dot : "transparent"}"></i>`,
    )
    .join("");
  return `<span style="position: relative; display: inline-block; width: ${size}px; height: ${size}px" aria-hidden="true">${dots}</span>`;
}

function face(family, spot, size) {
  const [glyph, color, name] = familySymbols(family).face[spot];
  if (glyph === "dia") return `<span role="img" aria-label="${escapeHtml(name)}">${diamond(spot, size)}</span>`;
  return `<span role="img" aria-label="${escapeHtml(name)}" style="display: inline-flex; align-items: center; justify-content: center; box-sizing: border-box; width: ${size}px; height: ${size}px; border-radius: 50%; background: ${DARK.face.bg}; border: ${DARK.face.border}; color: ${color}; font: 700 ${Math.round(size * 0.47)}px/1 system-ui, sans-serif">${escapeHtml(glyph)}</span>`;
}

const ROUND_ICONS = Object.freeze({
  "≡": '<path d="M3 4H11M3 7H11M3 10H11" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>',
  "⧉": '<path d="M5 6V3.5Q5 2.5 6 2.5H10.5Q11.5 2.5 11.5 3.5V7Q11.5 8 10.5 8H9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><rect x="2.5" y="6" width="6.5" height="5.5" rx="1" fill="none" stroke="currentColor" stroke-width="1.4"/>',
});

/** A shoulder, trigger or round key (gamepads.js `key`, without the back paddles). */
function padKey(text, kind = "shoulder") {
  const k = DARK.key;
  const radius = kind === "trigger" ? "12px 12px 5px 5px" : kind === "round" ? "50%" : "8px";
  const size =
    kind === "round"
      ? "width: 26px; height: 26px; padding: 0"
      : kind === "trigger"
        ? "min-width: 40px; height: 30px; padding: 0 6px"
        : "min-width: 40px; height: 24px; padding: 0 6px";
  const font = kind === "round" ? "700 15px/1 system-ui, sans-serif" : "700 12px/1 system-ui, sans-serif";
  const bottom = kind === "round" ? "" : ` border-bottom-width: ${k.bottom};`;
  const inner =
    kind === "round" && ROUND_ICONS[text]
      ? `<svg role="img" aria-label="${text === "≡" ? "Menu" : "View"}" width="14" height="14" viewBox="0 0 14 14" style="display: block">${ROUND_ICONS[text]}</svg>`
      : escapeHtml(text.toUpperCase());
  return `<span style="display: inline-flex; align-items: center; justify-content: center; box-sizing: border-box; ${size}; border-radius: ${radius}; background: ${k.bg}; border: ${k.border};${bottom} color: ${k.color}; font: ${font}; letter-spacing: 0.02em; white-space: nowrap">${inner}</span>`;
}

function createKey() {
  const k = DARK.key;
  const rays = `<svg role="img" aria-label="Create" width="16" height="14" viewBox="0 0 16 14"><path d="M8 2.5V8.5M3 4.5L5.6 9.2M13 4.5L10.4 9.2" stroke="${k.color}" stroke-width="2" stroke-linecap="round"/></svg>`;
  return `<span style="display: inline-flex; align-items: center; justify-content: center; box-sizing: border-box; min-width: 40px; height: 24px; padding: 0 6px; border-radius: 8px; background: ${k.bg}; border: ${k.border}; border-bottom-width: ${k.bottom}">${rays}</span>`;
}

const viewMenu = ([shape, text]) =>
  shape === "create" ? createKey() : shape === "round" ? padKey(text, "round") : padKey(text);

function dpad(size) {
  const a = size / 3;
  return `<svg role="img" aria-label="D-pad" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><path d="M${a} 0.75H${2 * a}V${a}H${size - 0.75}V${2 * a}H${2 * a}V${size - 0.75}H${a}V${2 * a}H0.75V${a}H${a}Z" fill="${DARK.key.bg}" stroke="${KEY_LINE}" stroke-width="1.5" stroke-linejoin="round"/></svg>`;
}

function stick(letter, size) {
  return `<span role="img" aria-label="${letter === "L" ? "Left stick" : "Right stick"}" style="display: inline-flex; align-items: center; justify-content: center; box-sizing: border-box; width: ${size}px; height: ${size}px; border-radius: 50%; border: 2px solid ${KEY_LINE}; background: radial-gradient(circle, ${DARK.key.bg} 0 ${size * 0.28}px, transparent ${size * 0.3}px); box-shadow: inset 0 0 0 3px rgba(0,0,0,0.25); color: ${DARK.key.color}; font: 700 12px/1 system-ui, sans-serif">${letter}</span>`;
}

const FACE_SPOTS = Object.freeze({ south: "s", east: "e", west: "w", north: "n" });

/**
 * The gamepad symbol of a chord symbol of the core (`gamepad/south`, `stick/left/up`…), for
 * a pad of `family`. Null for a symbol that is not of a gamepad.
 */
export function gamepadGlyph(symbol, family, size = 26) {
  const [device, name] = String(symbol).split("/");
  const fam = familySymbols(family);
  if (device === "stick") return stick(name === "right" ? "R" : "L", size);
  if (device !== "gamepad") return null;
  if (FACE_SPOTS[name]) return face(family, FACE_SPOTS[name], size);
  if (name.startsWith("dpad-")) return dpad(size);
  switch (name) {
    case "left-shoulder":
      return padKey(fam.lb);
    case "right-shoulder":
      return padKey(fam.rb);
    case "left-trigger":
      return padKey(fam.lt, "trigger");
    case "right-trigger":
      return padKey(fam.rt, "trigger");
    case "back":
      return viewMenu(fam.view);
    case "start":
      return viewMenu(fam.menu);
    case "left-stick":
      return stick("L", size);
    case "right-stick":
      return stick("R", size);
    default:
      return padKey(name);
  }
}

// Mouse and touch (input-prompts.js).

/** A mouse with the `left` or `right` button lit, or the `wheel`. */
export function mouseSymbol(button) {
  const label = { left: "Left mouse button", right: "Right mouse button", wheel: "Mouse wheel" }[button];
  const lit = {
    left: `<path d="M10 2.2C5.7 2.2 2.2 5.7 2.2 10V11.5H10Z" fill="${GOLD}"/>`,
    right: `<path d="M10 2.2C14.3 2.2 17.8 5.7 17.8 10V11.5H10Z" fill="${GOLD}"/>`,
    wheel: "",
  }[button];
  const wheel =
    button === "wheel"
      ? `<rect x="7.6" y="3.6" width="4.8" height="7.4" rx="2.4" fill="${GOLD}" stroke="#6B5A44" stroke-width="0.8"/>`
      : "";
  return `<svg role="img" aria-label="${label}" width="20" height="28" viewBox="0 0 20 28" style="display: block; flex-shrink: 0"><path d="M10 1.5C5.3 1.5 1.5 5.3 1.5 10V18C1.5 22.7 5.3 26.5 10 26.5S18.5 22.7 18.5 18V10C18.5 5.3 14.7 1.5 10 1.5Z" fill="#3A3126" stroke="#6B5A44" stroke-width="1.2"/>${lit}<path d="M1.5 11.5H18.5M10 1.5V11.5" stroke="#6B5A44" stroke-width="1.2"/>${wheel}</svg>`;
}

/** The tap hand of `h` CSS px. `surface` is gold on dark panels, PAPER_SURFACE on paper. */
export function tapSymbol(h, surface = GOLD, line = surface === GOLD ? "#BFAE90" : surface) {
  return `<svg role="img" aria-label="Tap" width="${Math.round(h * 0.8)}" height="${h}" viewBox="0 0 20 25" style="display: inline-block; vertical-align: middle; flex-shrink: 0"><g transform="translate(20 0) scale(-1 1)"><g transform="translate(0 -1.1) rotate(180 10 12.5) translate(1 0) scale(0.95)"><path d="M6.4 14.8L5.6 4.6A1.8 1.8 0 0 1 9.2 4.4L9.9 12.5V10.6A1.4 1.4 0 0 1 12.7 10.6A1.43 1.43 0 0 1 15.5 11.2A1.4 1.4 0 0 1 18.2 12.4V17C18.2 21.2 15.5 23.6 11.8 23.6C9 23.6 7 22.6 5.6 20.6L1.3 13.4A1.7 1.7 0 0 1 4.3 11.8L6.4 14.8Z" fill="none" stroke="${line}" stroke-width="1.5" stroke-linejoin="round"/><path d="M12.7 10.6V12.6M15.5 11.2V13" fill="none" stroke="${line}" stroke-width="1.1" stroke-linecap="round"/><path d="M11.6 16.4V19.8M13.6 16.4V20.2M15.6 16.4V19.8" fill="none" stroke="${line}" stroke-opacity="0.55" stroke-width="1.1" stroke-linecap="round"/></g><path d="M7.4 24.2H17.4M9.4 21.6L7.6 20.2M15.4 21.6L17.2 20.2" stroke="${surface}" stroke-width="1.6" stroke-linecap="round"/></g></svg>`;
}

export const TAP_ON_PAPER = PAPER_SURFACE;

/** The walk pad of `size` CSS px: 4 quarters with arrows round a center circle. Each
 * quarter has `data-direction`, so the page can light the held quarters. */
export function walkPadSymbol(size) {
  const c = size / 2;
  const r = c - 1;
  const r0 = size * 0.17;
  const rad = (a) => (a * Math.PI) / 180;
  const at = (radius, a) => `${(c + radius * Math.cos(rad(a))).toFixed(2)} ${(c + radius * Math.sin(rad(a))).toFixed(2)}`;
  const sector = (mid, name) => {
    const a1 = mid - 45;
    const a2 = mid + 45;
    const m = (r + r0) / 2;
    return `<path class="walk-pad-quarter" data-direction="${name}" d="M${at(r0, a1)} L${at(r, a1)} A${r} ${r} 0 0 1 ${at(r, a2)} L${at(r0, a2)} A${r0} ${r0} 0 0 0 ${at(r0, a1)} Z" fill="#3A3126" stroke="#6B5A44" stroke-width="1.5"/><path d="M${at(m + size * 0.07, mid)} L${at(m - size * 0.04, mid - 17)} L${at(m - size * 0.04, mid + 17)} Z" fill="${LIGHT}" pointer-events="none"/>`;
  };
  const quarters = [
    [-90, "up"],
    [0, "right"],
    [90, "down"],
    [180, "left"],
  ]
    .map(([a, name]) => sector(a, name))
    .join("");
  return `<svg role="group" aria-label="Walk" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}" style="display: block; flex-shrink: 0; filter: drop-shadow(0 3px 0 #241D16)">${quarters}<circle cx="${c}" cy="${c}" r="${r0 - 4}" fill="#2A231B" stroke="#6B5A44" stroke-width="1.5"/></svg>`;
}
