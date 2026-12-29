// The game files that the player gave: one set for each game, and the name of the game that the
// page played last. The page keeps them in IndexedDB of the browser, on this device, and
// starts with them at each load.

import { WebGame } from "./wasm.js";

const DATABASE = "DESKADV";
const STORE = "files";
/** The place of the name of the last game; the sets have the names of their games. */
const PLAYED = "played";
/** The place of the only set in earlier versions. */
const OLD = "changed";

const finished = (request) =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

/** Runs `use(store)` in one transaction, and gives the result of its request after the end. */
async function withStore(mode, use) {
  const opening = indexedDB.open(DATABASE, 1);
  opening.onupgradeneeded = () => opening.result.createObjectStore(STORE);
  const database = await finished(opening);
  try {
    const transaction = database.transaction(STORE, mode);
    const request = use(transaction.objectStore(STORE));
    await new Promise((resolve, reject) => {
      transaction.oncomplete = resolve;
      transaction.onerror = transaction.onabort = () => reject(transaction.error);
    });
    return request.result;
  } finally {
    database.close();
  }
}

const read = (key) => withStore("readonly", (store) => store.get(key));

const gameOf = (set) => WebGame.game_of_files([set.daw.name.toLowerCase(), set.exe.name.toLowerCase()]);

/** Keeps `set` (`{ daw, exe, others }`, each file as `{ name, bytes }`) in place of the set of
 * the same game. */
export const keepFiles = (set) => withStore("readwrite", (store) => store.put(set, gameOf(set)));

/** Notes that the page plays `game` (a name of `WebGame.game_of_files`) now. */
export const notePlayedGame = (game) => withStore("readwrite", (store) => store.put(game, PLAYED));

export const notePlayed = (set) => notePlayedGame(gameOf(set));

const games = () => new Set(WebGame.needed_file_names().map(WebGame.game_of_file));

/** Whether the page keeps the files of both games. */
export async function keepsBothGames() {
  const sets = await Promise.all([...games()].map(read));
  return sets.every(Boolean);
}

/** The set of the game that is not `set`, or undefined. */
export const otherKeptSet = (game) => read([...games()].find((name) => name !== game));

/** The set of the game to play: the last one, else the other one; or null. */
export async function keptFiles() {
  const old = await read(OLD);
  if (old) {
    await keepFiles(old);
    await notePlayed(old);
    await withStore("readwrite", (store) => store.delete(OLD));
  }
  for (const game of [await read(PLAYED), ...games()]) {
    const set = game && (await read(game));
    if (set) return set;
  }
  return null;
}
