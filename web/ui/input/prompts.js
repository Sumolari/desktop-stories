// The prompts of the controls legend and the walk hint, for each input. The keyboard and
// gamepad prompts come from the binding table of the core (`WebGame::bindings`: the
// prompt chord of each action), so they follow the player's own keys. Mouse and touch have
// fixed prompts (input-prompts.js `mouseGame`, `touchGame`).

import { INPUTS } from "./detect.js";
import { chordCaps, escapeHtml, gamepadGlyph, mouseSymbol, tapSymbol } from "./symbols.js";

/** The actions of the legend in game, in the order of the boards: Walk, Talk, Attack, Push. */
const WALK_PROMPT_ORDER = ["walk-up", "walk-left", "walk-down", "walk-right"];
const GAME_ACTIONS = [
  ["action", "Talk, use"],
  ["attack", "Attack"],
  ["push", "Push"],
];

const byAction = (bindings) => new Map(bindings.map((binding) => [binding.action, binding]));

function keyboardItems(bindings) {
  const table = byAction(bindings);
  const prompt = (action) => table.get(action)?.keyboardPrompt ?? null;
  const items = [];
  const walk = WALK_PROMPT_ORDER.map(prompt).filter(Boolean);
  if (walk.length) items.push({ html: walk.map((chord) => chordCaps(chord.caps)).join(""), text: "Walk" });
  for (const [action, text] of GAME_ACTIONS) {
    const chord = prompt(action);
    if (chord) items.push({ html: chordCaps(chord.caps), text });
  }
  return items;
}

function gamepadItems(bindings, family) {
  const table = byAction(bindings);
  const prompt = (action) => table.get(action)?.gamepadPrompt ?? null;
  const items = [];
  const walk = prompt("walk-up");
  if (walk) items.push({ html: gamepadGlyph(walk.symbol, family) ?? "", text: "Walk" });
  for (const [action, text] of GAME_ACTIONS) {
    const chord = prompt(action);
    const glyph = chord && gamepadGlyph(chord.symbol, family);
    if (glyph) items.push({ html: glyph, text });
  }
  return items;
}

const MOUSE_ITEMS = Object.freeze([
  { html: mouseSymbol("left"), text: "Hold: walk toward the pointer" },
  { html: mouseSymbol("right"), text: "Attack" },
]);

/**
 * The items of the controls legend: `[{ html, text }]`, where `html` is the symbol and
 * `text` the plain description. `bindings` is the result of `core.bindings`.
 */
export function legendItems(input, bindings, family) {
  switch (input) {
    case INPUTS.KEYBOARD:
      return keyboardItems(bindings);
    case INPUTS.GAMEPAD:
      return gamepadItems(bindings, family);
    case INPUTS.MOUSE:
      return MOUSE_ITEMS;
    default:
      return [];
  }
}

/** The HTML of one legend item. */
export const itemHtml = ({ html, text }) =>
  `<span class="input-prompt">${html}<span class="input-prompt-text">${escapeHtml(text)}</span></span>`;

/** The walk hint of the touch layouts: the tap hand in place of the word "tap". */
export const walkHintHtml = () => `Or ${tapSymbol(18)} a tile to walk to it`;

