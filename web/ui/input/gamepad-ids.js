// The symbol set of a gamepad from its W3C `Gamepad.id`. Browsers write the id in
// different ways: Chromium "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c
// Product: 0ce6)", Firefox "054c-0ce6-DualSense Wireless Controller", or only a name. The
// face-button families agree with `GamepadStyle::from_name` (crates/da-input), which names
// the buttons in the texts of the core; the symbol set adds the pads that look different
// (DualSense, Steam Deck, Steam Controller).

export const PAD_FAMILIES = Object.freeze({
  XBOX: "xbox",
  DUALSHOCK: "dualshock",
  DUALSENSE: "dualsense",
  NINTENDO: "nintendo",
  STEAM_DECK: "steam-deck",
  STEAM_CONTROLLER: "steam-controller",
  GENERIC: "generic",
});

const SONY = "054c";
const NINTENDO = "057e";
const MICROSOFT = "045e";
const VALVE = "28de";
/** USB product numbers: DualSense and DualSense Edge; Steam Deck; Steam Controller (2015),
 * wired and wireless. Not checked with real pads. */
const DUALSENSE_PRODUCTS = ["0ce6", "0df2"];
const STEAM_DECK_PRODUCTS = ["1205"];
const STEAM_CONTROLLER_PRODUCTS = ["1102", "1142"];

/** The USB vendor and product numbers in an id, in lower case, or nulls. */
export function vendorProduct(id) {
  const text = String(id ?? "");
  const chromium = /vendor:\s*([0-9a-f]{4})\s+product:\s*([0-9a-f]{4})/i.exec(text);
  const firefox = /^([0-9a-f]{1,4})-([0-9a-f]{1,4})-/i.exec(text);
  const match = chromium ?? firefox;
  if (!match) return { vendor: null, product: null };
  const pad = (hex) => hex.toLowerCase().padStart(4, "0");
  return { vendor: pad(match[1]), product: pad(match[2]) };
}

export function gamepadFamily(id) {
  const name = String(id ?? "").toLowerCase();
  const { vendor, product } = vendorProduct(id);
  const has = (...words) => words.some((word) => name.includes(word));
  if ((vendor === VALVE && STEAM_DECK_PRODUCTS.includes(product)) || has("steam deck")) {
    return PAD_FAMILIES.STEAM_DECK;
  }
  if ((vendor === VALVE && STEAM_CONTROLLER_PRODUCTS.includes(product)) || has("steam controller")) {
    return PAD_FAMILIES.STEAM_CONTROLLER;
  }
  if ((vendor === SONY && DUALSENSE_PRODUCTS.includes(product)) || has("dualsense", "ps5")) {
    return PAD_FAMILIES.DUALSENSE;
  }
  if (vendor === SONY || has("playstation", "dualshock", "ps3", "ps4")) return PAD_FAMILIES.DUALSHOCK;
  if (vendor === NINTENDO || has("nintendo", "switch", "joy-con")) return PAD_FAMILIES.NINTENDO;
  if (vendor === MICROSOFT || has("xbox", "xinput")) return PAD_FAMILIES.XBOX;
  return PAD_FAMILIES.GENERIC;
}
