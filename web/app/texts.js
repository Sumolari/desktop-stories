// The texts of the page outside the Rust UI (the files screen), in English and Spanish. The
// Rust UI has its own texts (crates/da-i18n). The language is the one that the player chose
// in the game (the Language key of DESKADV.INI), else the first language of the browser that
// the page has, else English.

const TEXTS = {
  en: {
    "files-title": "Add the game files",
    "files-intro": "The page plays the files of the original game. They stay on this device: the page sends them to no server.",
    "files-drop-label": "Game files",
    "files-drop": "Drop the game folder here",
    "files-drop-hint": "or its files, anywhere on this page",
    "files-drop-hint-touch": "or choose its files",
    "files-choose-folder": "Choose folder…",
    "files-choose-files": "Choose files",
    "files-optional-note": "Sounds, music and help are optional.",
    "files-play": "Play",
    "files-data": "Game data",
    "files-program": "Program",
    "files-sounds": "Sounds",
    "files-music": "Music",
    "files-help": "Help",
    "files-needed": "Needed",
    "files-optional": "Optional",
    "files-found": "{count} found",
    "files-error": "The game cannot use these files: {error}",
  },
  es: {
    "files-title": "Añade los archivos del juego",
    "files-intro": "La página usa los archivos del juego original. Se quedan en este dispositivo: la página no los envía a ningún servidor.",
    "files-drop-label": "Archivos del juego",
    "files-drop": "Suelta aquí la carpeta del juego",
    "files-drop-hint": "o sus archivos, en cualquier parte de esta página",
    "files-drop-hint-touch": "o elige sus archivos",
    "files-choose-folder": "Elegir carpeta…",
    "files-choose-files": "Elegir archivos",
    "files-optional-note": "Los sonidos, la música y la ayuda son opcionales.",
    "files-play": "Jugar",
    "files-data": "Datos del juego",
    "files-program": "Programa",
    "files-sounds": "Sonidos",
    "files-music": "Música",
    "files-help": "Ayuda",
    "files-needed": "Necesario",
    "files-optional": "Opcional",
    "files-found": "Encontrados: {count}",
    "files-error": "El juego no puede usar estos archivos: {error}",
  },
};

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
  if (chosen in TEXTS) return chosen;
  for (const tag of navigator.languages ?? [navigator.language]) {
    const code = tag.toLowerCase().split(/[-_]/)[0];
    if (code in TEXTS) return code;
  }
  return "en";
}

/** The text `id` in `language`, with the `{name}` parts set from `values`. */
export function text(language, id, values = {}) {
  const words = TEXTS[language]?.[id] ?? TEXTS.en[id] ?? id;
  return words.replace(/\{(\w+)\}/g, (all, name) => (name in values ? String(values[name]) : all));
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
