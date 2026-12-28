// The game of the page goes on after a reload (not in the original): the page keeps the
// world file of "Guardar Mundo" (with the journal) in localStorage, and opens it at the next
// start in place of a new world. A phone can stop a page in the background at any time and
// load it again later, with no event before.
//
// The page keeps the file every SAVE_MS, and at once when it goes to the background. The
// game cannot be saved at all times (a speech, a zone change, the end of a world): then the
// last kept file stays.

const AUTOSAVE_KEY = "DESKADV.AUTOSAVE";
const SAVE_MS = 5000;

let lastSave = -Infinity;
let lastText = null;
let ended = false;

/** The kept world file, or null when there is none of this game. */
export function keptWorld(game) {
  const text = localStorage.getItem(AUTOSAVE_KEY);
  if (!text) return null;
  try {
    const bytes = Uint8Array.from(atob(text), (char) => char.charCodeAt(0));
    return game.is_world_of_this_game(bytes) ? bytes : null;
  } catch {
    localStorage.removeItem(AUTOSAVE_KEY);
    return null;
  }
}

/** Forgets the kept world file, and keeps no other one until the next load of the page. */
export function endKeptWorld() {
  ended = true;
  localStorage.removeItem(AUTOSAVE_KEY);
}

/** Keeps the world file of the game now; with `now` false, only after SAVE_MS. */
export function keepWorld(game, time, now = false) {
  if (ended || (!now && time - lastSave < SAVE_MS)) return;
  lastSave = time;
  const bytes = game.world_file_now();
  if (!bytes) return;
  let binary = "";
  const CHUNK = 0x8000;
  for (let at = 0; at < bytes.length; at += CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(at, at + CHUNK));
  }
  const text = btoa(binary);
  if (text === lastText) return;
  try {
    localStorage.setItem(AUTOSAVE_KEY, text);
    lastText = text;
  } catch {
    // The storage is full: the last kept file stays.
  }
}
