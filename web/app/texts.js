// The texts of the page outside the Rust UI (the files screen): the `web-` messages of
// crates/da-i18n/locales/*.ftl, which the WebAssembly module gives. The language is the one
// that the player chose in the game (the Language key of DESKADV.INI), else the first
// language of the browser that the game has, else English.

import { WebGame } from "./wasm.js";

/** The codes of the languages of the game, for example `["en", "es"]`. */
const LANGUAGES = WebGame.languages();

/** The Language value of the [Interface] section of the saved DESKADV.INI, if any. */
function chosenLanguage(profile) {
  let section = "";
  for (const line of (profile ?? "").split(/\r?\n/)) {
    const head = line.match(/^\s*\[(.*)\]\s*$/);
    if (head) section = head[1].trim().toLowerCase();
    const value = line.match(/^\s*Language\s*=\s*(\S*)\s*$/i);
    if (section === "interface" && value) return value[1].toLowerCase();
  }
  return null;
}

/** The language of the page: `en` or `es`. `profile`: the text of the saved DESKADV.INI. */
export function pageLanguage(profile) {
  const chosen = chosenLanguage(profile);
  if (LANGUAGES.includes(chosen)) return chosen;
  for (const tag of navigator.languages ?? [navigator.language]) {
    const code = tag.toLowerCase().split(/[-_]/)[0];
    if (LANGUAGES.includes(code)) return code;
  }
  return "en";
}

/** The text `id` in `language`, with the values of `values` for its `{ $name }` parts. */
export function text(language, id, values = {}) {
  const names = Object.keys(values);
  return WebGame.page_text(language, id, names, names.map((name) => String(values[name])));
}

/** Sets the language of the document, and the texts of the elements with a `data-text`
 * (their text) or a `data-label` (their accessible name) under `root`. */
export function translate(root, language) {
  document.documentElement.lang = language;
  for (const element of root.querySelectorAll("[data-text]")) {
    element.textContent = text(language, element.dataset.text);
  }
  for (const element of root.querySelectorAll("[data-label]")) {
    element.setAttribute("aria-label", text(language, element.dataset.label));
  }
}
