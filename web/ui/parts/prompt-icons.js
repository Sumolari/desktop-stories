// The pointer symbols of the prompts (board InputPrompts; `mouse` and `tapIcon` in
// docs/ui-rework/mockups/input-prompts.js): the left mouse button and the tap symbol.

const SVG = "http://www.w3.org/2000/svg";

function svg(width, height, viewBox, label, body) {
  const element = document.createElementNS(SVG, "svg");
  element.setAttribute("width", String(width));
  element.setAttribute("height", String(height));
  element.setAttribute("viewBox", viewBox);
  element.setAttribute("role", "img");
  element.setAttribute("aria-label", label);
  element.classList.add("prompt-icon");
  element.innerHTML = body;
  return element;
}

/** The left mouse button, gold on a dark mouse. */
export function leftButtonIcon(height = 20) {
  return svg(
    Math.round((height * 20) / 28),
    height,
    "0 0 20 28",
    "Left mouse button",
    '<path d="M10 1.5C5.3 1.5 1.5 5.3 1.5 10V18C1.5 22.7 5.3 26.5 10 26.5S18.5 22.7 18.5 18V10C18.5 5.3 14.7 1.5 10 1.5Z" fill="#3A3126" stroke="#6B5A44" stroke-width="1.2"/>' +
      '<path d="M10 2.2C5.7 2.2 2.2 5.7 2.2 10V11.5H10Z" fill="#D9A441"/>' +
      '<path d="M1.5 11.5H18.5M10 1.5V11.5" stroke="#6B5A44" stroke-width="1.2"/>',
  );
}

/** The tap symbol: a finger on a surface. `paper`: the ink colors for paper. */
export function tapIcon(height = 20, paper = false) {
  const surface = paper ? "#4A3520" : "#D9A441";
  const line = paper ? "#4A3520" : "#BFAE90";
  return svg(
    Math.round(height * 0.8),
    height,
    "0 0 20 25",
    "Tap",
    '<g transform="translate(20 0) scale(-1 1)"><g transform="translate(0 -1.1) rotate(180 10 12.5) translate(1 0) scale(0.95)">' +
      `<path d="M6.4 14.8L5.6 4.6A1.8 1.8 0 0 1 9.2 4.4L9.9 12.5V10.6A1.4 1.4 0 0 1 12.7 10.6A1.43 1.43 0 0 1 15.5 11.2A1.4 1.4 0 0 1 18.2 12.4V17C18.2 21.2 15.5 23.6 11.8 23.6C9 23.6 7 22.6 5.6 20.6L1.3 13.4A1.7 1.7 0 0 1 4.3 11.8L6.4 14.8Z" fill="none" stroke="${line}" stroke-width="1.5" stroke-linejoin="round"/>` +
      `<path d="M12.7 10.6V12.6M15.5 11.2V13" fill="none" stroke="${line}" stroke-width="1.1" stroke-linecap="round"/>` +
      `<path d="M11.6 16.4V19.8M13.6 16.4V20.2M15.6 16.4V19.8" fill="none" stroke="${line}" stroke-opacity="0.55" stroke-width="1.1" stroke-linecap="round"/></g>` +
      `<path d="M7.4 24.2H17.4M9.4 21.6L7.6 20.2M15.4 21.6L17.2 20.2" stroke="${surface}" stroke-width="1.6" stroke-linecap="round"/></g>`,
  );
}

/**
 * The symbol of a prompt for `input`: key caps for the keyboard and the gamepad (from
 * `caps`), the left button for the mouse, the tap symbol for touch. Null when nothing fits.
 */
export function promptSymbol(input, caps, { capsElement, paper = false, height = 20 }) {
  if (input === "mouse") return leftButtonIcon(height);
  if (input === "touch") return tapIcon(height, paper);
  return capsElement(caps, { gamepad: input === "gamepad" });
}
