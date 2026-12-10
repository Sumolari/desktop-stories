// Connects the page to the game: file inputs, keys, gamepads, the sound and the frame loop.
// Input events and frames use the same clock (performance.now), so the game applies each
// input at the time when it happened. The game decides what each control means and gives
// the help texts; the page only gives the events.
//
// The page has one view: the classic view (classic.js) with the picture of the Windows 3.1
// window.

import init, { WebGame } from "./pkg/da_web.js";
import { addFile, fetchBytes, loadServedFiles, serveWorldFiles } from "./app/files.js";
import * as audio from "./app/audio.js";
import { createClassic, firstZone, log, startWith } from "./classic.js";

const $ = (id) => document.getElementById(id);

let game = null;
let classic = null;
// The page keeps DESKADV.INI of the game (options, games won, history of the world
// generator) in the storage of the browser.
const PROFILE_KEY = "DESKADV.INI";
let savedProfileChanges = null;

await init();

$("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("load-error").textContent = "";
  try {
    const [daw, exe] = await Promise.all(
      [$("daw"), $("exe")].map(async (input) => new Uint8Array(await input.files[0].arrayBuffer())),
    );
    begin(daw, exe);
    for (const file of $("sounds").files) addFile(game, file.name, new Uint8Array(await file.arrayBuffer()), log);
    startProgram();
  } catch (error) {
    $("load-error").textContent = `Cannot read the files: ${error.message ?? error}`;
  }
});

// `da-web serve` links the game files of the computer into game/ when it finds them. Then
// the page loads them, and the player does not choose files.
const served = await Promise.all(["game/desktop.daw", "game/deskadv.exe"].map(fetchBytes)).catch(
  () => null,
);
try {
  if (served) {
    begin(...served);
    loadServedFiles(game, log).then(startProgram);
  }
} catch (error) {
  $("load-error").textContent = `Cannot read the files of the server: ${error.message ?? error}`;
}
if (!game) $("load").hidden = false;

/** The start of the original: a game in a new world, without a key. The browser plays the
 * sounds only after the first click or key on the page. */
function startProgram() {
  startWith(() => game.start_world());
}

/** Starts the page with the bytes of the two game files. */
function begin(daw, exe) {
  game = new WebGame(daw, exe, firstZone());
  addFile(game, "deskadv.exe", exe, log);
  game.load_profile(localStorage.getItem(PROFILE_KEY) ?? "");
  savedProfileChanges = game.profile_changes();
  classic = createClassic(game);
  classic.show(true);
  $("load").hidden = true;
  requestAnimationFrame(frame);
}

window.addEventListener("keydown", (event) => {
  if (!game || event.target instanceof HTMLInputElement) return;
  audio.startAudio();
  if (game.key(event.code, event.key, true, event.timeStamp)) event.preventDefault();
  serveWorldFiles(game, $("world-file"));
});

window.addEventListener("keyup", (event) => {
  if (game?.key(event.code, event.key, false, event.timeStamp)) event.preventDefault();
});

$("world-file").addEventListener("change", async (event) => {
  const [file] = event.target.files;
  event.target.value = "";
  if (file) game.open_world(new Uint8Array(await file.arrayBuffer()), performance.now());
});

// The original pauses while its window is not active.
window.addEventListener("blur", () => {
  game?.release_keyboard(performance.now());
  game?.set_window_active(false, performance.now());
});
window.addEventListener("focus", () => game?.set_window_active(true, performance.now()));
// A hidden page is as a minimized window of the original: the sounds wait.
document.addEventListener("visibilitychange", () => game?.set_minimized(document.hidden));
// Closing the page is the end of the program (the MIDILoad guard of DESKADV.INI).
window.addEventListener("pagehide", () => {
  if (!game) return;
  game.exit();
  saveProfile();
});

// The browser gives the state of a gamepad only when the page asks for it, so each frame
// gives a poll of each gamepad with the standard mapping.
function pollGamepads(time) {
  for (const pad of navigator.getGamepads()) {
    if (pad?.mapping !== "standard") continue;
    const buttons = Uint8Array.from(pad.buttons, (button) => (button.pressed ? 1 : 0));
    game.gamepad(pad.index, buttons, Float32Array.from(pad.axes), time);
  }
}

window.addEventListener("gamepadconnected", (event) => {
  if (!game) return;
  const pad = event.gamepad;
  if (pad.mapping !== "standard") {
    log(`gamepad ${pad.index} not used (the browser gives no standard mapping): ${pad.id}`);
    return;
  }
  log(`gamepad ${pad.index}: ${pad.id}`);
  classic.showGamepad(event.gamepad.id);
});

window.addEventListener("gamepaddisconnected", (event) => {
  if (!game) return;
  game.gamepad_removed(event.gamepad.index, performance.now());
  log(`gamepad ${event.gamepad.index} disconnected`);
});

function frame(time) {
  pollGamepads(time);
  if (game.frame(time)) classic.draw();
  classic.frame();
  audio.loadSoundFont(game);
  serveWorldFiles(game, $("world-file"));
  audio.playAudio(game, time);
  saveProfile();
  for (const line of game.take_log()) log(line);
  requestAnimationFrame(frame);
}

function saveProfile() {
  const changes = game.profile_changes();
  if (changes === savedProfileChanges) return;
  localStorage.setItem(PROFILE_KEY, game.profile_text());
  savedProfileChanges = changes;
}
