// Where a press on the play area goes, after the handlers of `onPlayAreaPointer`
// (input.js). A pure function, so that the node tests can check it.

export const PRESS_ROUTES = Object.freeze({
  /** `use_selected_at`: the selected item is used at the point. */
  USE_ITEM: "use-item",
  /** `deselect_item`: the selected item goes back. */
  DESELECT: "deselect",
  /** A finger press in the game that can be a tap (tap.js): `walk_to` at once. */
  TAP: "tap",
  /** `play_area_pointer`: the mouse rules of the original (hold walk, attack, a click
   * continues a text). */
  CORE: "core",
});

/**
 * @param {object} press
 * @param {number} press.button 0 primary, 2 secondary
 * @param {string} press.pointerType "mouse", "touch" or "pen"
 * @param {boolean} press.selected an item is selected
 * @param {boolean} press.text a text bubble shows (`hud().text`, or `ui_context` "text")
 * @param {string} press.context `ui_context`: "game", "text" or "journal"
 */
export function pressRoute({ button, pointerType, selected, text, context }) {
  // During a text the press continues the text, also with a selected item.
  const inText = text || context === "text";
  if (selected && !inText) return button === 2 ? PRESS_ROUTES.DESELECT : PRESS_ROUTES.USE_ITEM;
  if (pointerType === "touch" && button === 0 && !inText && context === "game") return PRESS_ROUTES.TAP;
  return PRESS_ROUTES.CORE;
}
