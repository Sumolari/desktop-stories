// Empty parts that show where each region is, until the real part is there (HUD, inventory,
// legend, touch controls, corner buttons). Each one has the part interface of shell.js.

/** A panel with a small heading, as the blocks of the side columns. */
export function panelPlaceholder(heading) {
  return {
    mount(element) {
      element.classList.add("panel", "placeholder");
      const label = document.createElement("div");
      label.className = "label-caps";
      label.textContent = heading;
      element.append(label);
    },
  };
}

/** A button that sends the shell event `event` (for example the map and journal buttons). */
export function buttonPlaceholder(text, event) {
  return {
    mount(element, { emit }) {
      const button = document.createElement("button");
      button.className = "button corner-button placeholder";
      button.textContent = text;
      button.addEventListener("click", () => emit(event));
      element.append(button);
    },
  };
}

/** A round touch control (walk pad, attack). */
export function touchPlaceholder(text) {
  return {
    mount(element) {
      element.classList.add("touch-control", "placeholder");
      element.textContent = text;
    },
  };
}

/** The controls legend; `data-key-style` tells which key symbols to draw (keys.js). */
export function legendPlaceholder() {
  return {
    mount(element, { keyStyle }) {
      element.classList.add("legend", "placeholder");
      element.dataset.keyStyle = keyStyle;
    },
  };
}

/** A plain label (the walk hint). */
export function labelPlaceholder(text) {
  return {
    mount(element) {
      element.classList.add("label-caps", "placeholder");
      element.textContent = text;
    },
  };
}
