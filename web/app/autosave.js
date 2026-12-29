// The start of the game with its autosaves (crates/da-ui-model/src/autosave.rs): the newest
// autosave of the game goes on after a reload. The page has no time for IndexedDB when it goes
// away, so it puts the last autosave in localStorage too; the next start moves it to the saves.

import { putAutosave, readSaves } from "./saves-store.js";

const LAST_KEY = "DESKADV.AUTOSAVE";
const NEW_GAME_KEY = "DESKADV.NEW-GAME";
const AUTOSAVE_NAME = /^AUTO[0-9A-F]{8}\.WLD$/i;

function toText(bytes) {
  let binary = "";
  const CHUNK = 0x8000;
  for (let at = 0; at < bytes.length; at += CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(at, at + CHUNK));
  }
  return btoa(binary);
}

const toBytes = (text) => Uint8Array.from(atob(text), (char) => char.charCodeAt(0));

function newName() {
  const [number] = crypto.getRandomValues(new Uint32Array(1));
  return `AUTO${number.toString(16).toUpperCase().padStart(8, "0")}.WLD`;
}

/** The last autosave of the page before. An older version of the page kept only the bytes. */
function lastAutosave(text) {
  if (!text.startsWith("{")) return { name: newName(), modified: Date.now(), known: 0, bytes: toBytes(text) };
  const last = JSON.parse(text);
  return { ...last, bytes: toBytes(last.text) };
}

async function storeLastAutosave() {
  const text = localStorage.getItem(LAST_KEY);
  if (!text) return;
  let last;
  try {
    last = lastAutosave(text);
  } catch {
    localStorage.removeItem(LAST_KEY);
    return;
  }
  if (!(await putAutosave(last))) await putAutosave({ ...last, name: newName(), known: 0 });
  localStorage.removeItem(LAST_KEY);
}

/** The next start of the page begins a new world. */
export function startNewGameNext() {
  sessionStorage.setItem(NEW_GAME_KEY, "1");
}

/** The next start of the page begins the world of the request `playGame`. */
export function startWorldNext({ size, seed }) {
  sessionStorage.setItem(NEW_GAME_KEY, JSON.stringify({ size, seed }));
}

/** The next start of the page opens the save of the request `playSave`. */
export function openSaveNext({ name, modified }) {
  sessionStorage.setItem(NEW_GAME_KEY, JSON.stringify({ save: name, modified }));
}

/** Starts the game: the world or the save that the page before asked for, else the newest autosave of the
 * game goes on, else a new world starts. */
export async function startGame(game, log) {
  let newest = null;
  let chosen = null;
  let opened = null;
  try {
    await storeLastAutosave();
    chosen = JSON.parse(sessionStorage.getItem(NEW_GAME_KEY));
    const saves = chosen && !chosen.save ? [] : await readSaves();
    opened = saves.find(({ name, modified }) => name === chosen?.save && modified === chosen.modified);
    if (!chosen) {
      newest = saves
        .filter(({ name, bytes }) => AUTOSAVE_NAME.test(name) && game.is_world_of_this_game(bytes))
        .sort((a, b) => b.modified - a.modified)[0];
    }
    sessionStorage.removeItem(NEW_GAME_KEY);
  } catch (error) {
    log(`autosave: ${error}`);
  }
  if (opened) return game.ui_start_chosen_save(opened.name, opened.modified, opened.bytes, performance.now());
  if (chosen?.size) return game.ui_start_chosen_world(chosen.size, chosen.seed, performance.now());
  game.ui_start_game(newest?.name ?? "", newest?.modified ?? 0, newest?.bytes ?? new Uint8Array(), performance.now());
}

/** Keeps the autosave `request` at once, when the page goes away. */
export function keepLastAutosave({ name, modified, bytes }, written) {
  const known = written ?? modified;
  try {
    localStorage.setItem(LAST_KEY, JSON.stringify({ name, modified: Date.now(), known, text: toText(bytes) }));
  } catch {
    // The storage is full: the last autosave of IndexedDB stays.
  }
}

/** The page shows again: IndexedDB has the autosaves. */
export function forgetLastAutosave() {
  localStorage.removeItem(LAST_KEY);
}
