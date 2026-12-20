// The set of game files that the player gave in place of the first one ("Change files…" in
// the Game files window of Options). The page keeps it in IndexedDB of the browser, on this device, and starts with
// it at each load until the player changes the files again.

const DATABASE = "DESKADV";
const STORE = "files";
const KEY = "changed";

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

/** The kept set: `{ daw, exe, others }`, each file as `{ name, bytes }`; or null. */
export const changedFiles = () =>
  withStore("readonly", (store) => store.get(KEY)).then((set) => set ?? null);

/** Keeps `set` in place of the set before. */
export const keepChangedFiles = (set) => withStore("readwrite", (store) => store.put(set, KEY));
