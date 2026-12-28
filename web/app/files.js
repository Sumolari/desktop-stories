// The files of the game: the bytes from the server or from the file inputs, the sound,
// driver and help files, and the world files that the game saves and opens.

import { WebGame } from "./wasm.js";

export async function fetchBytes(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/** Whether `fileName` is `name` (lowercase), packed (as `push.wa_`) or not (as `push.wav`). */
export function isFile(fileName, name) {
  const lower = fileName.toLowerCase();
  return lower === name || lower === `${name.slice(0, -1)}_`;
}

/**
 * Gives the game a sound or music file of `game.sound_files()`, a driver file of
 * `WebGame.driver_file_names()`, or the help file of
 * `game.help_file_name()`. The game ignores other files. `log` gets the errors. Gives
 * whether there was no error.
 */
export function addFile(game, fileName, bytes, log) {
  const sound = game.sound_files().find((name) => isFile(fileName, name));
  const driver = WebGame.driver_file_names().find((name) => isFile(fileName, name));
  try {
    if (sound) game.add_sound_file(sound, bytes);
    else if (driver) game.add_driver_file(driver, bytes);
    else if (isFile(fileName, game.help_file_name())) game.add_help_file(bytes);
  } catch (error) {
    log(`${fileName}: ${error.message ?? error}`);
    return false;
  }
  return true;
}

/**
 * The game data and the program that `da-web serve` links into game/, each as
 * `{ name, bytes }`; null without them.
 */
export async function servedNeededFiles() {
  const [data, program, ...more] = WebGame.needed_file_names();
  for (const names of [[data, program], more]) {
    const files = await Promise.all(
      names.map(async (name) => ({ name, bytes: await fetchBytes(`game/${name}`) })),
    ).catch(() => null);
    if (files) return files;
  }
  return null;
}

/**
 * Loads the sound and help files that `da-web serve` links into game/. Without a file, the
 * game has no sound or no help. Gives the names of the files that the game can read.
 */
export async function loadServedFiles(game, log) {
  const fetchFile = async (name) => ({ name, bytes: await fetchBytes(`game/${name}`) });
  const names = [
    ...WebGame.driver_file_names(),
    ...game.sound_files(),
    game.help_file_name(),
  ].filter((name) => name !== game.program_file_name());
  // All requests at once; the files go to the game in the order of `names`.
  const files = await Promise.all(
    names.map((name) =>
      fetchFile(`${name.slice(0, -1)}_`)
        .catch(() => fetchFile(name))
        .catch(() => null),
    ),
  );
  const read = files.filter((file, index) => file && addFile(game, names[index], file.bytes, log));
  return read.map((file) => file.name);
}

/** "Guardar Mundo" downloads the world file. */
export function serveWorldFiles(game) {
  const bytes = game.take_world_file();
  if (bytes) downloadFile(bytes, WebGame.world_file_name());
}

/** How long the file of a download stays readable. */
const DOWNLOAD_MS = 60_000;

/**
 * Downloads `bytes` as a file with the name `name`. The link is in the page during the
 * click, and its file stays readable for `DOWNLOAD_MS`: a browser can read the file after
 * the click, and a download stops if the file goes before that.
 */
export function downloadFile(bytes, name) {
  const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.hidden = true;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), DOWNLOAD_MS);
}
