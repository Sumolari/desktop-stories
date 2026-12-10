// The shared parts of the dialog screens: the layer over the game, the panel, the buttons
// with their prompts, and the key handling (decisions/bubbles-and-dialogs.md, board
// DialogsUpper: capitals for titles and buttons only).

import { capsElement, promptCaps } from "../../parts/hud-state.js";
import { dialogKey } from "./model.js";

export function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** A button. `kind`: "primary", "secondary", "link" or "close". */
export function button(kind, label, onClick) {
  const node = el("button", `dlg-button dlg-${kind}`);
  node.type = "button";
  const text = el("span", "dlg-button-text", label);
  node.append(text);
  node.addEventListener("click", (event) => onClick(event.timeStamp, event));
  return node;
}

/**
 * The frame of one dialog screen: a layer that covers the game and a panel in it. `view`
 * gives the input of now and the placement ("popup" or "sheet"). `onKey(kind, event)`
 * gets "ok" and "close" (see dialogKey) and returns true when it used the key.
 */
export function createFrame({ name, label, panelClass = "", view, onKey }) {
  const layer = el("div", "dlg-layer");
  layer.dataset.dialog = name;
  layer.hidden = true;
  const panel = el("section", `dlg ${panelClass}`.trim());
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-modal", "true");
  panel.setAttribute("aria-label", label);
  layer.append(panel);
  // A click on the layer out of the panel does nothing: the dialogs close with their
  // buttons only, so that a stray tap does not cancel a question.

  return {
    layer,
    panel,
    /** Shows the layer on top of the other dialog layers. */
    show(on, parent) {
      if (on) {
        parent.append(layer);
        layer.dataset.place = view.placement();
        layer.dataset.input = view.input();
      }
      layer.hidden = !on;
    },
    /** Focuses the first button of `selector` for keyboard and gamepad players. */
    focusFirst(selector = ".dlg-primary") {
      if (!["keyboard", "gamepad"].includes(view.input())) return;
      panel.querySelector(selector)?.focus({ preventScroll: true });
    },
    key(event) {
      const focused = document.activeElement;
      const onButton = focused instanceof HTMLElement && panel.contains(focused) && focused.matches("button, a[href]");
      if (onButton && (event.code === "Enter" || event.code === "NumpadEnter")) {
        event.preventDefault?.();
        focused.click();
        return true;
      }
      const kind = dialogKey(event);
      if (!kind) return false;
      const used = onKey(kind, event);
      if (used) event.preventDefault?.();
      return used;
    },
  };
}

/** The caps of the UI action `action` ("action" or "close") for the input of now, or null. */
function actionCaps(context, input, action) {
  if (input !== "keyboard" && input !== "gamepad") return null;
  return capsElement(promptCaps(context.core, context.keyStyle, input, action), { gamepad: input === "gamepad" });
}

/**
 * Puts the prompt of the input in a button: the Continue caps (E, Enter, gamepad A) in the
 * primary button. A close button (✕) becomes the B button with "Back" on a gamepad.
 */
export function showPrompts(panel, context, input) {
  for (const old of panel.querySelectorAll(".dlg-caps")) old.remove();
  const primary = panel.querySelector(".dlg-primary");
  const caps = primary && actionCaps(context, input, "action");
  if (caps) {
    caps.classList.add("dlg-caps");
    primary.prepend(caps);
  }
  for (const close of panel.querySelectorAll(".dlg-close")) {
    const text = close.querySelector(".dlg-button-text");
    const back = input === "gamepad" ? actionCaps(context, input, "close") : null;
    if (back) {
      back.classList.add("dlg-caps");
      close.prepend(back);
      text.textContent = "Back";
      close.dataset.back = "true";
    } else {
      text.textContent = "✕";
      delete close.dataset.back;
    }
  }
}

/** A close button (✕) with an accessible name. */
export function closeButton(label, onClick) {
  const node = button("close", "✕", onClick);
  node.setAttribute("aria-label", label);
  return node;
}

/** A title row: the title and, if given, a close button. */
export function titleRow(title, close, className = "dlg-title") {
  const row = el("div", "dlg-head");
  const heading = el("h2", className, title);
  row.append(heading);
  if (close) row.append(close);
  return row;
}

/** Keys of a menu command, for example Ctrl + G, in the key style of the page. */
export function menuKeys(keyStyle, letter) {
  return capsElement([keyStyle === "D" ? "⌃" : "Ctrl", letter]);
}
