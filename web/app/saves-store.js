// The saved games of the page for the save picker: IndexedDB of the browser, on this
// device. Each save keeps its bytes, its date and its thumbnail (RGBA, made by the UI).
// The requests of the UI run one after the other, so that a list after a write sees it.

const DATABASE = "DESKADV-SAVES";
const STORE = "saves";

const finished = (request) =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

/** Runs `use(store)` in one transaction, and gives the result of its last request. */
async function withStore(mode, use) {
  const opening = indexedDB.open(DATABASE, 1);
  opening.onupgradeneeded = () => opening.result.createObjectStore(STORE, { keyPath: "name" });
  const database = await finished(opening);
  try {
    const transaction = database.transaction(STORE, mode);
    const request = await use(transaction.objectStore(STORE));
    await new Promise((resolve, reject) => {
      transaction.oncomplete = resolve;
      transaction.onerror = transaction.onabort = () => reject(transaction.error);
    });
    return request?.result;
  } finally {
    database.close();
  }
}

let queue = Promise.resolve();

/** Runs `work` after the work before it; an error goes to `log`. */
function then(work, log) {
  queue = queue.then(work).catch((error) => log?.(`saves: ${error}`));
  return queue;
}

/**
 * Serves one request of the UI about the saves; gives false for another request. `done()`
 * runs after a list reaches the game (the page then draws a frame).
 */
export function serveSaveRequest(game, request, { log, done }) {
  const name = request.name;
  switch (request.kind) {
    case "listSaves":
      then(async () => {
        const saves = (await withStore("readonly", (store) => store.getAll())) ?? [];
        game.ui_saves_begin();
        for (const save of saves) {
          const picture = save.pictureModified === save.modified && save.picture ? save.picture : new Uint8Array();
          game.ui_saves_add(save.name, save.modified, save.bytes, picture);
        }
        game.ui_saves_end(-new Date().getTimezoneOffset());
        done();
      }, log);
      return true;
    case "writeSave": {
      const bytes = request.bytes;
      const picture = request.picture;
      const modified = Date.now();
      then(
        () =>
          withStore("readwrite", (store) =>
            store.put({
              name,
              modified,
              bytes,
              picture: picture.length ? picture : null,
              pictureModified: modified,
            }),
          ),
        log,
      );
      return true;
    }
    case "deleteSave":
      then(() => withStore("readwrite", (store) => store.delete(name)), log);
      return true;
    case "cacheSavePicture": {
      const picture = request.picture;
      const modified = request.modified;
      then(
        () =>
          withStore("readwrite", async (store) => {
            const save = await finished(store.get(name));
            if (!save || save.modified !== modified) return null;
            return store.put({ ...save, picture, pictureModified: modified });
          }),
        log,
      );
      return true;
    }
    default:
      return false;
  }
}
