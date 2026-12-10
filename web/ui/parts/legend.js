// The controls legend under the play area (two columns) or at the bottom of the left
// sidebar (three columns), and the walk hint of the touch layouts. The legend shows one
// prompt for each game action of the input that the player uses now (input.js, shell
// event "input"); the corner buttons show the Map and Journal keys, so the legend does not.

import { INPUTS } from "../input/detect.js";
import { gamepadFamily } from "../input/gamepad-ids.js";
import { itemHtml, legendItems, walkHintHtml } from "../input/prompts.js";

export function createLegend() {
  let element = null;
  let context = null;
  let kind = INPUTS.KEYBOARD;
  let gamepadId = "";
  let visible = false;

  const render = () => {
    if (!visible) return;
    const bindings = context.core.bindings(context.keyStyle, gamepadId);
    const items = legendItems(kind, bindings, gamepadFamily(gamepadId));
    element.dataset.input = kind;
    element.innerHTML = items.map(itemHtml).join("");
  };

  return {
    mount(region, shellContext) {
      element = region;
      context = shellContext;
      element.classList.add("input-legend");
      element.dataset.keyStyle = context.keyStyle;
      context.on("input", (detail) => {
        kind = detail.kind;
        gamepadId = detail.gamepadId;
        render();
      });
      // A change of the bindings in the settings sends this event.
      context.on("bindings", render);
    },
    layout(rect, layout) {
      visible = Boolean(rect);
      kind = layout.input;
      element.dataset.layout = layout.kind;
      render();
    },
  };
}

export function createWalkHint() {
  return {
    mount(element) {
      element.classList.add("walk-hint");
      element.innerHTML = `<span>${walkHintHtml()}</span>`;
    },
  };
}
