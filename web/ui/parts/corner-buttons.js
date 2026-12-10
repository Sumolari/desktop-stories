// The Map and Journal buttons (decisions/play-area-and-hud.md, Corner buttons): the art of
// the Mapa item and the drawn journal sprite (art/journal.png, from the board Main), both
// rotated −3°. Keyboard and gamepad: the key caps of the action as the badge. Mouse and
// touch: a text label. The map button is dimmed and does nothing until the player has the
// map item (answer 15). A click sends the shell event "map" or "journal".

import { capsElement, itemPictureUrl, MAP_TILE, promptCaps, readHud } from "./hud-state.js";

const JOURNAL_ART = new URL("../art/journal.png", import.meta.url).href;

const BUTTONS = Object.freeze({
  map: { label: "Map", name: "World map", action: "map" },
  journal: { label: "Journal", name: "Journal", action: "journal" },
});

export function createCornerButton(kind) {
  const spec = BUTTONS[kind];
  if (!spec) throw new RangeError(`no corner button ${kind}`);
  let button = null;
  let art = null;
  let badge = null;
  let context = null;
  let input = "keyboard";
  let badgeKey = null;
  let inventoryKey = null;
  let enabled = kind !== "map";

  function showBadge() {
    const key = `${input}`;
    if (key === badgeKey) return;
    badgeKey = key;
    const caps =
      input === "keyboard" || input === "gamepad"
        ? capsElement(promptCaps(context.core, context.keyStyle, input, spec.action), { gamepad: input === "gamepad" })
        : null;
    badge.replaceChildren(caps ?? spec.label);
    badge.classList.toggle("is-text", !caps);
  }

  function showEnabled(on) {
    enabled = on;
    button.classList.toggle("is-disabled", !on);
    button.setAttribute("aria-disabled", String(!on));
    button.title = spec.name;
  }

  return {
    mount(region, shellContext) {
      context = shellContext;
      button = document.createElement("button");
      button.type = "button";
      button.className = "corner-button";
      button.dataset.kind = kind;
      button.setAttribute("aria-label", spec.name);
      const tilt = document.createElement("span");
      tilt.className = "corner-art";
      art = document.createElement("img");
      art.alt = "";
      art.draggable = false;
      art.className = "item-picture";
      if (kind === "journal") art.src = JOURNAL_ART;
      badge = document.createElement("span");
      badge.className = "corner-badge";
      badge.setAttribute("aria-hidden", "true");
      tilt.append(art, badge);
      button.append(tilt);
      button.addEventListener("click", () => {
        if (enabled) context.emit(spec.action);
      });
      region.append(button);
      showEnabled(enabled);
    },
    layout(rect, layout) {
      if (!rect) return;
      input = layout.input;
      button.style.setProperty("--corner-side", `${Math.min(rect.w, rect.h)}px`);
      badgeKey = null;
    },
    frame({ core }) {
      if (kind === "map" && !art.src) art.src = itemPictureUrl(core, MAP_TILE);
      showBadge();
      if (kind !== "map") return;
      const hud = readHud(core);
      const key = hud ? hud.inventory.map((item) => item.tile).join(",") : "";
      if (key === inventoryKey) return;
      inventoryKey = key;
      showEnabled(core.hasMap());
    },
  };
}
