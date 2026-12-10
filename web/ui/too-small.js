// The message for a window that is smaller than the smallest layout (user decision
// 2026-12-10): "Make the window larger", and a button to continue with smaller tiles. The
// message says clearly that small windows are not supported and will not be.

/** The smallest landscape viewport with a layout, at DPR 1 (layout rule 5). A test checks it
 * against computeLayout. */
export const SMALLEST_LANDSCAPE = Object.freeze({ width: 692, height: 384 });

export function createTooSmall(element, onContinue) {
  element.replaceChildren();
  element.setAttribute("role", "alertdialog");
  element.setAttribute("aria-labelledby", "too-small-title");
  element.setAttribute("aria-describedby", "too-small-text");
  const panel = document.createElement("div");
  panel.className = "too-small-panel panel";
  const title = document.createElement("h2");
  title.id = "too-small-title";
  title.className = "title-caps";
  title.textContent = "Make the window larger";
  const text = document.createElement("div");
  text.id = "too-small-text";
  const size = document.createElement("p");
  const rule = document.createElement("p");
  rule.textContent =
    `The game needs a window of at least ${SMALLEST_LANDSCAPE.width} × ${SMALLEST_LANDSCAPE.height} ` +
    "pixels at 100 % zoom. On a phone or a tablet, turn the device.";
  const warning = document.createElement("p");
  warning.className = "too-small-warning";
  warning.textContent =
    "Smaller windows are not supported, and they won't be. You can continue with smaller tiles, " +
    "but the pixel art will not be sharp, and some parts can be hard to read or to use.";
  text.append(size, rule, warning);
  const button = document.createElement("button");
  button.className = "button";
  button.textContent = "Continue with smaller tiles";
  button.addEventListener("click", () => {
    button.blur();
    onContinue();
  });
  panel.append(title, text, button);
  element.append(panel);

  return {
    show(on, viewport) {
      element.hidden = !on;
      if (on) size.textContent = `This window is ${viewport.width} × ${viewport.height} pixels.`;
    },
  };
}
