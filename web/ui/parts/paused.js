// The "Paused" pill of the title bar (decisions/play-area-and-hud.md, Pause): it shows
// while the core is paused (the action `pause`, the journal, the map and the Options popup).

import { readHud } from "./hud-state.js";

export function createPausedPill() {
  const pill = document.createElement("span");
  pill.className = "paused-pill";
  pill.setAttribute("role", "status");
  pill.textContent = "Paused";
  pill.hidden = true;
  return {
    element: pill,
    frame(core) {
      const paused = Boolean(readHud(core)?.paused);
      if (pill.hidden === paused) pill.hidden = !paused;
    },
  };
}
