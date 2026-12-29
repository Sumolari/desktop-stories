// The screen that asks for the files of the original game (design A2 of the files screen, as
// in the Apple apps): a drop place with buttons that open the file box, a checklist of the
// files that the player gave, and Play, which starts when both needed files are there. The
// whole page takes dropped files and folders, with their subfolders; the screen keeps only
// the game files.

import { isFile } from "./files.js";
import { text, translate } from "./texts.js";
import { WebGame } from "./wasm.js";

/** The extensions of the game files, unpacked and packed (the last letter is `_`). */
const EXTENSIONS = {
  sounds: ["wav", "wa_"],
  music: ["mid", "mi_"],
  help: ["hlp", "hl_"],
  drivers: ["drv", "dr_", "vxd", "vx_"],
  other: ["daw", "da_", "dta", "dt_", "exe", "ex_"],
};
const ALL_EXTENSIONS = Object.values(EXTENSIONS).flat();
/** The colors of the page (`--name` in index.html) as the Rust UI has them
 * (da-ui-model/src/theme.rs), before the skin of a game changes them. */
const COLORS = {
  page: "#17130f",
  well: "#1a1511",
  line: "#3a2f22",
  "line-strong": "#4a3b2a",
  dashed: "#6b5a3e",
  title: "#f0c46a",
  gold: "#d9a441",
  text: "#f2e8d5",
  muted: "#bfae90",
};
const GAMES = ["indy", "yoda"];
/** The most names of refused files in the error. */
const SHOWN_NAMES = 3;

const SVG = "http://www.w3.org/2000/svg";

const extension = (name) => name.slice(name.lastIndexOf(".") + 1).toLowerCase();

/**
 * Shows the files screen in `root` (the `#files` element of index.html) and returns
 * `{ hide, showError }`. `language()` gives the language of its texts (`pageLanguage` of
 * texts.js); the screen asks again when the languages of the browser change. `onPlay({ daw, exe, others, other, synthesizer })` gets the chosen `File`s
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
  /** Two complete games, until the player chooses one: the given files and the counts of the
   * sounds, the music and the help files of each game (as in GAMES). */
  let choice = null;
  /** The files of the game that the player did not choose, as `onPlay` gives them; or null. */
  let other = null;
  /** A file of an other game, which the screen did not keep. */
  let notUsed = null;
  const needed = WebGame.needed_file_names();
  const neededFile = (names) => [...files.keys()].find((given) => names.some((name) => isFile(given, name)));
  const dataNames = needed.filter((_, index) => index % 2 === 0);
  const programNames = needed.filter((_, index) => index % 2 === 1);
  const rows = [
    { name: "web-files-data", needed: true, file: () => files.get(neededFile(dataNames)) },
    { name: "web-files-program", needed: true, file: () => files.get(neededFile(programNames)) },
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
  const touch = !matchMedia("(any-pointer: fine)").matches;
  if (touch) $("drop-hint").dataset.text = "web-files-drop-hint-touch";
  let words = language();
  translate(root, words);

  /** The files of `list` that the game can read, and the names of those that it cannot. */
  async function check(list) {
    const refused = new Set();
    const valid = [];
    for (const given of list) {
      const { file } = given;
      const name = file.name.toLowerCase();
      if (!ALL_EXTENSIONS.includes(extension(name))) continue;
      if (!debug && EXTENSIONS.drivers.includes(extension(name))) continue;
      const bytes = await file.arrayBuffer().catch(() => new ArrayBuffer(0));
      const good = WebGame.check_game_file(name, new Uint8Array(bytes));
      if (good) valid.push(given);
      else if (good === false) refused.add(name);
    }
    return { valid, refused };
  }

  /** `list` as `onPlay` gives it. */
  const setOf = (list) => {
    const find = (names) => list.find((file) => names.some((name) => isFile(file.name, name)));
    const [daw, exe] = [find(dataNames), find(programNames)];
    return { daw, exe, others: list.filter((file) => file !== daw && file !== exe) };
  };

  /** The player plays `chosen` of the two games in `list`: the other one stays for later. */
  async function keepOther(list, chosen) {
    const { valid } = await check(list);
    const game = GAMES.find((name) => name !== chosen);
    const arranged = WebGame.arrange_files([], valid.map(({ path }) => path), game);
    other = setOf([...arranged.keep()].map((index) => valid[index].file));
    arranged.free();
  }

  /** Keeps the files that the game can read, and names the others in the error. `list` has
   * `{ file, path }`. `chosen` is the answer of the player to `choice`. */
  async function take(list, chosen) {
    const { valid, refused } = await check(list);
    if (chosen) await keepOther(list, chosen);
    const arranged = WebGame.arrange_files([...files.keys()], valid.map(({ path }) => path), chosen);
    for (const old of arranged.remove()) files.delete(old);
    for (const index of arranged.keep()) {
      const { file } = valid[index];
      files.set(file.name.toLowerCase(), file);
    }
    choice = arranged.must_choose() ? { list, counts: arranged.choice_counts() } : null;
    notUsed = arranged.not_used() ?? null;
    const taken = arranged.keep().length > 0 || choice || notUsed;
    arranged.free();
    const names = [...refused].sort();
    const shown = names.slice(0, SHOWN_NAMES).join(", ") + (names.length > SHOWN_NAMES ? "…" : "");
    if (names.length > 0) showError(text(words, "web-files-refused", { files: shown }));
    else showError(taken ? null : text(words, "web-files-none"));
    show();
    if (choice) root.querySelector("#choice button").focus();
    else if (!$("play").disabled) $("play").focus();
  }

  /** The skin, the icon and the name of the game of the given files. */
  function showGame(game, mixed) {
    const style = document.documentElement.style;
    for (const [name, color] of Object.entries(COLORS)) {
      style.setProperty(`--${name}`, WebGame.skin_color(game ?? "", color));
    }
    root.classList.toggle("mixed", mixed);
    const drop = mixed ? "apple-files-mixed-drop" : "web-files-drop";
    $("drop-title").textContent = game ? gameName(game) : text(words, drop);
    document
      .querySelector("meta[name=theme-color]")
      ?.setAttribute("content", WebGame.skin_color(game ?? "", COLORS.page));
  }

  const gameName = (game) =>
    text(words, game === "indy" ? "apple-files-game-indy" : "apple-files-game-yoda");

  function gameIcon(game) {
    const icon = $(`icon-${game}`).cloneNode(true);
    icon.removeAttribute("id");
    icon.removeAttribute("hidden");
    icon.setAttribute("aria-hidden", "true");
    return icon;
  }

  /** The icon of a game that has its needed files. */
  function coloredIcon(game) {
    const icon = gameIcon(game);
    const parts = WebGame.colored_icon(game);
    const paths = parts.filter((_, index) => index % 2 === 0).map((shape, index) => {
      const path = document.createElementNS(SVG, "path");
      path.setAttribute("d", shape);
      path.setAttribute("fill", parts[2 * index + 1]);
      return path;
    });
    icon.replaceChildren(...paths);
    return icon;
  }

  /** The icon of the drop place: with its colors when the game has its needed files. */
  function showDropIcon(game, complete) {
    for (const name of GAMES) {
      $(`icon-${name}`).toggleAttribute("hidden", complete || (Boolean(game) && game !== name));
    }
    root.querySelector(".game-icons .colored")?.remove();
    if (!complete) return;
    const icon = coloredIcon(game);
    icon.classList.add("colored");
    root.querySelector(".game-icons").append(icon);
  }

  const element = (name, words, className = "") =>
    Object.assign(document.createElement(name), { textContent: words, className });

  /** The title and the text under it. */
  function showHeader(mixed) {
    const [title, intro] = choice
      ? ["apple-files-choice-title", "apple-files-choice-intro"]
      : mixed
        ? ["apple-files-mixed-title", "apple-files-mixed-intro"]
        : onCancel
          ? ["web-files-change-title", "web-files-change-intro"]
          : ["web-files-title", "web-files-intro"];
    $("files-title").textContent = text(words, title);
    $("files-intro").textContent = text(words, intro);
  }

  /** The cards of two complete games, in place of the drop place and the checklist. */
  function showChoice() {
    root.querySelector(".files-body").hidden = Boolean(choice);
    $("choice").hidden = !choice;
    $("change-folder").hidden = !choice;
    $("play").hidden = Boolean(choice);
    const cards = GAMES.map((game, index) => {
      const card = document.createElement("div");
      if (!choice) return card;
      card.style.setProperty("--game", WebGame.skin_color(game, COLORS.gold));
      const [sounds, music, help] = choice.counts.slice(3 * index);
      const contents = [
        text(words, "apple-files-choice-needed"),
        sounds > 0 && text(words, "apple-files-choice-sounds", { count: sounds }),
        music > 0 && text(words, "apple-files-choice-music", { count: music }),
        help > 0 && text(words, "apple-files-choice-help"),
      ];
      const use = element("button", text(words, "apple-files-use"), "primary");
      use.type = "button";
      use.setAttribute("aria-label", `${use.textContent}: ${gameName(game)}`);
      const { list } = choice;
      use.addEventListener("click", () => take(list, game));
      card.append(
        coloredIcon(game),
        element("h2", gameName(game)),
        element("p", contents.filter(Boolean).join(", "), "muted"),
        use,
      );
      return card;
    });
    $("choice").replaceChildren(...cards);
  }

  /** The file that has no use, or the names of the two games while the game is not known. */
  function showNotes(game) {
    const wrong = notUsed && !choice && WebGame.game_of_file(notUsed);
    const notes = !game && !choice
      ? GAMES.map((game) => [game, element("span", gameName(game), "muted")])
      : wrong
        ? [
            [
              wrong,
              element("span", text(words, "apple-files-not-used", { file: notUsed })),
              element(
                "span",
                text(words, wrong === "indy" ? "apple-files-from-indy" : "apple-files-from-yoda"),
                "muted",
              ),
            ],
          ]
        : [];
    $("files-notes").hidden = notes.length === 0;
    $("files-notes").replaceChildren(
      ...notes.map(([game, first, second]) => {
        const lines = document.createElement("div");
        lines.append(first);
        if (second) lines.append(document.createElement("br"), second);
        const note = document.createElement("div");
        note.append(gameIcon(game), lines);
        return note;
      }),
    );
  }

  function show() {
    const given = WebGame.game_of_files([...files.keys()]);
    const mixed = !choice && !given && Boolean(data() && program());
    const game = choice ? undefined : given;
    showGame(game, mixed);
    showHeader(mixed);
    showChoice();
    showNotes(game);
    const musicInSounds = game === "yoda" && count("sounds") > 0;
    $("checks").replaceChildren(
      ...rows.map((row) => {
        const item = document.createElement("li");
        const file = row.file?.();
        const found = row.kind && row.kind !== "help" ? count(row.kind) : 0;
        const help = row.kind === "help" ? [...files.values()].find((f) => EXTENSIONS.help.includes(extension(f.name))) : null;
        const given = file ?? help;
        const inSounds = row.kind === "music" && musicInSounds;
        const done = Boolean(given) || found > 0 || inSounds;
        const needed = row.needed && !done;
        const wrong = mixed && row.needed;
        item.className = needed ? "needed" : wrong ? "mixed" : "";
        item.append(mark(done, needed, wrong));
        const name = document.createElement("span");
        name.className = "name";
        // Debug texts stay in English.
        name.textContent = row.name.startsWith("web-files-") ? text(words, row.name) : row.name;
        item.append(name);
        if (wrong) item.append(gameIcon(WebGame.game_of_file(given.name)));
        const value = document.createElement("span");
        if (needed) {
          value.className = "badge";
          value.textContent = text(words, "web-files-needed");
        } else if (given) {
          value.className = "value file";
          value.textContent = given.name.toLowerCase();
        } else {
          value.className = "value";
          if (inSounds) value.textContent = text(words, "apple-files-in-sounds");
          else if (found > 0) value.textContent = text(words, "web-files-found", { count: found });
          else value.textContent = text(words, "web-files-optional");
        }
        item.append(value);
        item.setAttribute("aria-label", `${name.textContent}, ${value.textContent.toLowerCase()}`);
        return item;
      }),
    );
    const complete = Boolean(game && data() && program());
    showDropIcon(game, complete);
    $("play").disabled = !complete;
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

  for (const [button, input] of [
    ["choose-folder", "pick-folder"],
    ["choose-files", "pick-files"],
    ["change-folder", "pick-folder"],
  ]) {
    listen($(button), "click", () => $(input).click());
  }
  for (const input of ["pick-folder", "pick-files"]) {
    listen($(input), "change", (event) => {
      // The list empties with the input.
      take([...event.target.files].map(withPath));
      event.target.value = "";
    });
  }
  listen($("play"), "click", () => {
    onPlay({
      ...setOf([...files.values()]),
      other,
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

const withPath = (file) => ({ file, path: file.webkitRelativePath || file.name });

/**
 * The files of a drop as `{ file, path }`, also the files in dropped folders and their subfolders. The entries
 * must be read in the drop event, before the first wait.
 */
async function droppedFiles(transfer) {
  const entries = [...transfer.items].map((item) => item.webkitGetAsEntry?.()).filter(Boolean);
  if (entries.length === 0) return [...transfer.files].map(withPath);
  const found = [];
  await Promise.all(entries.map((entry) => walk(entry, found)));
  return found;
}

async function walk(entry, found) {
  if (entry.isFile) {
    const file = await new Promise((resolve, reject) => entry.file(resolve, reject));
    found.push({ file, path: entry.fullPath });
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

/** The mark of a row: a check or a cross in a circle, or a dashed circle (gold when needed). */
function mark(done, needed, wrong) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke-width", "1.8");
  svg.style.stroke = wrong ? "#e8826a" : done ? "#7fae6a" : needed ? "var(--title)" : "var(--dashed)";
  const circle = document.createElementNS(SVG, "circle");
  circle.setAttribute("cx", "10");
  circle.setAttribute("cy", "10");
  circle.setAttribute("r", "8.5");
  if (!done) circle.setAttribute("stroke-dasharray", "3.3 2.35");
  svg.append(circle);
  if (done) {
    const check = document.createElementNS(SVG, "path");
    check.setAttribute("d", wrong ? "M7 7l6 6M13 7l-6 6" : "M6 10.3l2.7 2.7L14 7.5");
    check.setAttribute("stroke-linecap", "round");
    check.setAttribute("stroke-linejoin", "round");
    svg.append(check);
  }
  return svg;
}
