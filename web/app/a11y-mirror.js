// The accessibility DOM mirror of the Rust UI (section 7.2 of the plan). AccessKit has no
// web adapter, so the page makes hidden ARIA elements from the tree of the UI. Each element
// sits over the canvas at the bounds of its node (CSS px), so the focus box of a screen
// reader matches the picture. The elements are transparent and let the pointer through to
// the canvas. Focus and click on an element go back to Rust as accessibility actions.
//
// Rust (`crates/da-web/src/ui.rs`, `tree_json`) gives a JSON array of updates. An update
// has `root` (or null), `focus` and only the new and changed `nodes`; this file keeps all
// nodes and makes the DOM again from the root after each update.

/** Roles that are an HTML button: the browser then gives Enter, Space and click. */
const BUTTON_ROLES = new Set(["button", "link", "switch", "checkbox", "radio", "tab"]);

/** Keys of a slider and their actions. */
const SLIDER_KEYS = {
  ArrowUp: "increment",
  ArrowRight: "increment",
  ArrowDown: "decrement",
  ArrowLeft: "decrement",
};

/**
 * Makes the mirror in `layer` (an element over the canvas). `onAction(id, action, value)`
 * gets the actions: `click`, `focus`, `increment`, `decrement`, `setValue`, `scrollUp`,
 * `scrollDown`.
 */
export function createA11yMirror(layer, onAction) {
  const nodes = new Map();
  const elements = new Map();
  let root = null;
  let focus = null;
  // True while this file moves the focus, so that the focus event does not go back to Rust.
  let syncing = false;

  function element(node) {
    let view = elements.get(node.id);
    const tag = BUTTON_ROLES.has(node.role) ? "button" : "div";
    if (view?.localName !== tag) {
      view = document.createElement(tag);
      view.dataset.id = node.id;
      if (tag === "button") view.type = "button";
      view.addEventListener("click", () => onAction(view.dataset.id, "click"));
      view.addEventListener("focus", () => {
        if (!syncing) onAction(view.dataset.id, "focus");
      });
      view.addEventListener("keydown", (event) => keyDown(view, event));
      elements.set(node.id, view);
    }
    return view;
  }

  function keyDown(view, event) {
    const node = nodes.get(view.dataset.id);
    if (!node) return;
    // The browser makes a click of Enter and Space on a button: the game must not get
    // them too.
    if (view.localName === "button" && (event.key === "Enter" || event.key === " ")) {
      event.stopPropagation();
      return;
    }
    const action = node.role === "slider" && SLIDER_KEYS[event.key];
    if (action && node.actions.includes(action)) {
      event.stopPropagation();
      event.preventDefault();
      onAction(node.id, action);
    }
  }

  function attributes(view, node) {
    view.setAttribute("role", node.role);
    setOrRemove(view, "aria-label", node.name);
    setOrRemove(view, "aria-description", node.description);
    setOrRemove(view, "aria-disabled", node.disabled ? "true" : null);
    setOrRemove(view, "aria-modal", node.modal ? "true" : null);
    setOrRemove(view, "aria-live", node.live);
    const checked = node.role === "switch" || node.role === "checkbox" || node.role === "radio";
    setOrRemove(view, "aria-checked", checked && node.toggled !== null ? String(node.toggled) : null);
    setOrRemove(view, "aria-pressed", !checked && node.toggled !== null ? String(node.toggled) : null);
    setOrRemove(view, "aria-selected", node.selected === null ? null : String(node.selected));
    const [now, min, max] = node.num ?? [];
    setOrRemove(view, "aria-valuenow", node.num ? String(now) : null);
    setOrRemove(view, "aria-valuemin", node.num && min !== null ? String(min) : null);
    setOrRemove(view, "aria-valuemax", node.num && max !== null ? String(max) : null);
    setOrRemove(view, "aria-valuetext", node.num ? node.value : null);
    const focusable = node.actions.includes("focus") || node.actions.includes("click");
    if (focusable) view.tabIndex = 0;
    else view.removeAttribute("tabindex");
    // A live region reads its text, so the text is in the element too (the label is not
    // read on a change).
    if (node.live) view.textContent = [node.name, node.value].filter(Boolean).join(" ");
  }

  /** Puts the element of `node` and its children in `parent`; `origin` is the CSS px
   * position of `parent`. Gives the elements in use. */
  function build(node, parent, origin, used) {
    if (!node || node.hidden || used.has(node.id)) return;
    used.add(node.id);
    const view = element(node);
    attributes(view, node);
    let inner = origin;
    if (node.bounds) {
      const [x, y, width, height] = node.bounds;
      view.style.left = `${x - origin[0]}px`;
      view.style.top = `${y - origin[1]}px`;
      view.style.width = `${width}px`;
      view.style.height = `${height}px`;
      inner = [x, y];
    } else {
      view.style.left = view.style.top = view.style.width = view.style.height = "0";
    }
    if (view.parentNode !== parent) parent.append(view);
    const children = node.live ? [] : node.children;
    for (const id of children) build(nodes.get(id), view, inner, used);
    // Keeps the order of the children as in the tree (the reading order).
    for (const id of children) {
      const child = elements.get(id);
      if (child?.parentNode === view) view.append(child);
    }
  }

  function render() {
    const used = new Set();
    build(nodes.get(root), layer, [0, 0], used);
    for (const [id, view] of elements) {
      if (used.has(id)) continue;
      view.remove();
      elements.delete(id);
    }
    // Moves the focus only when it is in the mirror (a screen reader or Tab put it there):
    // else the game keeps the keys.
    const target = elements.get(focus);
    if (target && layer.contains(document.activeElement) && document.activeElement !== target) {
      syncing = true;
      target.focus({ preventScroll: true });
      syncing = false;
    }
  }

  return {
    /** Applies a JSON array of updates from `ui_a11y` or `ui_a11y_full`. */
    apply(json) {
      if (!json) return;
      for (const update of JSON.parse(json)) {
        if (update.root !== null) root = update.root;
        focus = update.focus;
        for (const node of update.nodes) nodes.set(node.id, node);
      }
      render();
    },
    /** Forgets all nodes (for a full tree). */
    clear() {
      nodes.clear();
      root = null;
    },
  };
}

function setOrRemove(view, name, value) {
  if (value === null || value === undefined || value === false) view.removeAttribute(name);
  else if (view.getAttribute(name) !== value) view.setAttribute(name, value);
}
