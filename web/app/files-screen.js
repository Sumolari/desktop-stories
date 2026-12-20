// The screen that asks for the files of the original game (design B of the files screen, as
// in the Apple apps): a drop place with buttons that open the file box, a checklist of the
// files that the player gave, and Play, which starts when both needed files are there. The
// whole page takes dropped files and folders, with their subfolders; the screen keeps only
// the game files.

import { text, translate } from "./texts.js";
import { WebGame } from "./wasm.js";

const DATA_NAMES = ["desktop.daw", "desktop.da_"];
const PROGRAM_NAMES = ["deskadv.exe", "deskadv.ex_"];
/** The extensions of the game files, unpacked and packed (the last letter is `_`). */
const EXTENSIONS = {
  sounds: ["wav", "wa_"],
  music: ["mid", "mi_"],
  help: ["hlp", "hl_"],
  drivers: ["drv", "dr_", "vxd", "vx_"],
  other: ["daw", "da_", "exe", "ex_"],
};
const ALL_EXTENSIONS = Object.values(EXTENSIONS).flat();
/** The most names of refused files in the error. */
const SHOWN_NAMES = 3;

const SVG = "http://www.w3.org/2000/svg";

const extension = (name) => name.slice(name.lastIndexOf(".") + 1).toLowerCase();

/**
 * Shows the files screen in `root` (the `#files` element of index.html) and returns
 * `{ hide, showError }`. `language()` gives the language of its texts (`pageLanguage` of
 * texts.js); the screen asks again when the languages of the browser change. `onPlay({ daw, exe, others, synthesizer })` gets the chosen `File`s
 * (`others`: sounds, music, help, and in debug mode the driver files) and the synthesizer
 * choice of debug mode. With `onCancel`, a game runs with other files and the player gives a
 * new set: the Cancel button and Escape call it.
 */
export function createFilesScreen({ root, debug, onPlay, onCancel, language }) {
  const ended = new AbortController();
  const listen = (target, name, handler) =>
    target.addEventListener(name, handler, { signal: ended.signal });
  const $ = (id) => root.querySelector(`#${id}`);
  /** The given game files by lowercase name; a later file with the same name wins. */
  const files = new Map();
  const rows = [
    { name: "web-files-data", needed: true, file: () => DATA_NAMES.map((n) => files.get(n)).find(Boolean) },
    { name: "web-files-program", needed: true, file: () => PROGRAM_NAMES.map((n) => files.get(n)).find(Boolean) },
    { name: "web-files-sounds", kind: "sounds" },
    { name: "web-files-music", kind: "music" },
    { name: "web-files-help", kind: "help" },
    ...(debug ? [{ name: "Debug: synthesizer drivers", kind: "drivers" }] : []),
  ];
  const count = (kind) => [...files.keys()].filter((n) => EXTENSIONS[kind].includes(extension(n))).length;
  const data = rows[0].file;
  const program = rows[1].file;

  const accept = ALL_EXTENSIONS.filter((e) => debug || !EXTENSIONS.drivers.includes(e))
    .map((e) => `.${e}`)
    .join(",");
  $("pick-files").accept = accept;
  $("synthesizer-choice").hidden = !debug || Boolean(onCancel);
  $("cancel-files").hidden = !onCancel;
  $("files-title").dataset.text = onCancel ? "web-files-change-title" : "web-files-title";
  $("files-intro").dataset.text = onCancel ? "web-files-change-intro" : "web-files-intro";
  const touch = !matchMedia("(any-pointer: fine)").matches;
  if (touch) $("drop-hint").dataset.text = "web-files-drop-hint-touch";
  let words = language();
  translate(root, words);

  /** Keeps the files that the game can read, and names the others in the error. */
  async function take(list) {
    const refused = new Set();
    let taken = 0;
    for (const file of [...list]) {
      const name = file.name.toLowerCase();
      if (!ALL_EXTENSIONS.includes(extension(name))) continue;
      if (!debug && EXTENSIONS.drivers.includes(extension(name))) continue;
      const bytes = await file.arrayBuffer().catch(() => new ArrayBuffer(0));
      const valid = WebGame.check_game_file(name, new Uint8Array(bytes));
      if (valid) {
        files.set(name, file);
        taken += 1;
      } else if (valid === false) refused.add(name);
    }
    const names = [...refused].sort();
    const shown = names.slice(0, SHOWN_NAMES).join(", ") + (names.length > SHOWN_NAMES ? "…" : "");
    if (names.length > 0) showError(text(words, "web-files-refused", { files: shown }));
    else showError(taken > 0 ? null : text(words, "web-files-none"));
    show();
    if (data() && program()) $("play").focus();
  }

  function show() {
    $("checks").replaceChildren(
      ...rows.map((row) => {
        const item = document.createElement("li");
        const file = row.file?.();
        const found = row.kind && row.kind !== "help" ? count(row.kind) : 0;
        const help = row.kind === "help" ? [...files.values()].find((f) => EXTENSIONS.help.includes(extension(f.name))) : null;
        const given = file ?? help;
        const done = Boolean(given) || found > 0;
        const needed = row.needed && !done;
        item.className = needed ? "needed" : "";
        item.append(mark(done, needed));
        const name = document.createElement("span");
        name.className = "name";
        // Debug texts stay in English.
        name.textContent = row.name.startsWith("web-files-") ? text(words, row.name) : row.name;
        item.append(name);
        const value = document.createElement("span");
        if (needed) {
          value.className = "badge";
          value.textContent = text(words, "web-files-needed");
        } else if (given) {
          value.className = "value file";
          value.textContent = given.name.toLowerCase();
        } else {
          value.className = "value";
          value.textContent = found > 0 ? text(words, "web-files-found", { count: found }) : text(words, "web-files-optional");
        }
        item.append(value);
        item.setAttribute("aria-label", `${name.textContent}, ${value.textContent.toLowerCase()}`);
        return item;
      }),
    );
    $("play").disabled = !(data() && program());
  }

  function showError(message) {
    $("files-error").textContent = message ?? "";
    $("files-error").hidden = !message;
  }

  const relabel = () => {
    words = language();
    translate(root, words);
    show();
  };
  listen(window, "languagechange", relabel);
  if (onCancel) {
    listen($("cancel-files"), "click", onCancel);
    listen(window, "keydown", (event) => {
      if (event.key === "Escape" && !event.repeat) onCancel();
    });
  }

  for (const [button, input] of [["choose-folder", "pick-folder"], ["choose-files", "pick-files"]]) {
    listen($(button), "click", () => $(input).click());
    listen($(input), "change", (event) => {
      // The list empties with the input.
      take([...event.target.files]);
      event.target.value = "";
    });
  }
  listen($("play"), "click", () => {
    const needed = [data(), program()];
    onPlay({
      daw: needed[0],
      exe: needed[1],
      others: [...files.values()].filter((file) => !needed.includes(file)),
      synthesizer: $("synthesizer").value,
    });
  });

  // Drops anywhere on the page; the drop place lights up while files are over the page.
  let over = 0;
  const light = () => $("drop").classList.toggle("dropping", over > 0);
  const handlers = {
    dragenter: (event) => {
      event.preventDefault();
      over += 1;
      light();
    },
    dragover: (event) => {
      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
    },
    dragleave: () => {
      over = Math.max(0, over - 1);
      light();
    },
    drop: async (event) => {
      event.preventDefault();
      over = 0;
      light();
      take(await droppedFiles(event.dataTransfer));
    },
  };
  for (const [name, handler] of Object.entries(handlers)) listen(window, name, handler);

  document.body.dataset.view = "files";
  root.hidden = false;
  showError(null);
  show();
  $("choose-folder").focus();

  return {
    showError,
    /** The language of the texts now. */
    language: () => words,
    hide() {
      ended.abort();
      root.hidden = true;
    },
  };
}

/**
 * The files of a drop, also the files in dropped folders and their subfolders. The entries
 * must be read in the drop event, before the first wait.
 */
async function droppedFiles(transfer) {
  const entries = [...transfer.items].map((item) => item.webkitGetAsEntry?.()).filter(Boolean);
  if (entries.length === 0) return [...transfer.files];
  const found = [];
  await Promise.all(entries.map((entry) => walk(entry, found)));
  return found;
}

async function walk(entry, found) {
  if (entry.isFile) {
    found.push(await new Promise((resolve, reject) => entry.file(resolve, reject)));
    return;
  }
  if (!entry.isDirectory) return;
  const reader = entry.createReader();
  // A reader gives the entries of a folder in parts, until an empty part.
  for (;;) {
    const part = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
    if (part.length === 0) return;
    await Promise.all(part.map((child) => walk(child, found)));
  }
}

/** The mark of a row: a check in a circle, or a dashed circle (gold when needed). */
function mark(done, needed) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke-width", "1.8");
  svg.setAttribute("stroke", done ? "#7fae6a" : needed ? "#f0c46a" : "#6b5a3e");
  const circle = document.createElementNS(SVG, "circle");
  circle.setAttribute("cx", "10");
  circle.setAttribute("cy", "10");
  circle.setAttribute("r", "8.5");
  if (!done) circle.setAttribute("stroke-dasharray", "3.3 2.35");
  svg.append(circle);
  if (done) {
    const check = document.createElementNS(SVG, "path");
    check.setAttribute("d", "M6 10.3l2.7 2.7L14 7.5");
    check.setAttribute("stroke-linecap", "round");
    check.setAttribute("stroke-linejoin", "round");
    svg.append(check);
  }
  return svg;
}
