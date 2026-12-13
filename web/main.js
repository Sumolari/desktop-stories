// Connects the page to the game: file inputs, keys, gamepads, the sound and the frame loop.
// Input events and frames use the same clock (performance.now), so the game applies each
// input at the time when it happened. The game decides what each control means and gives
// the help texts; the page only gives the events.
//
// The page has two views. The default is the Rust UI (app/ui-host.js): one canvas that
// Rust draws. The classic view (classic.js), with the picture of the Windows 3.1 window and
// the side panel, is a debug view: only with `?debug` (for example
// http://localhost:8000/?debug), and then a button switches the views. `?cpu` makes the
// Rust UI draw with the CPU. `?tv` makes the Rust UI act as on tvOS (Siri Remote, layout
// T1) and a gamepad stands in for the remote: A is the press, X is Play/Pause, Start is
// Back, the D-pad and the left stick are the directions. `?tv=touch` is the 1st
// generation remote.

import { WebGame } from "./app/wasm.js";
import { addFile, fetchBytes, loadServedFiles, serveWorldFiles } from "./app/files.js";
import * as audio from "./app/audio.js";
import { createUiHost } from "./app/ui-host.js";
import { createClassic, firstZone, log, startWith } from "./classic.js";

const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const debug = params.has("debug");
const forceCpu = params.has("cpu");
// The music that the game makes now (see prepareMusic), or null.
let preparing = null;

let game = null;
let classic = null;
let host = null;
// The classic view is on the screen (debug mode only).
let classicView = false;
// The page keeps DESKADV.INI of the game (options, games won, history of the world
// generator) in the storage of the browser.
const PROFILE_KEY = "DESKADV.INI";
let savedProfileChanges = null;

$("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("load-error").textContent = "";
  try {
    const [daw, exe] = await Promise.all(
      [$("daw"), $("exe")].map(async (input) => new Uint8Array(await input.files[0].arrayBuffer())),
    );
    await begin(daw, exe);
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
    await begin(...served);
    loadServedFiles(game, log).then(loadMusic).then(startProgram);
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

/** The platform name for the key style of the prompts. */
function platformName() {
  return navigator.userAgentData?.platform ?? navigator.platform ?? "";
}

/** Starts the page with the bytes of the two game files. */
async function begin(daw, exe) {
  game = new WebGame(daw, exe, firstZone());
  addFile(game, "deskadv.exe", exe, log);
  game.load_profile(localStorage.getItem(PROFILE_KEY) ?? "");
  savedProfileChanges = game.profile_changes();
  classic = createClassic(game);
  $("load").hidden = true;
  game.ui_start(platformName(), matchMedia("(any-pointer: fine)").matches, debug);
  if (params.has("tv")) game.ui_set_tv_stand_in(params.get("tv") || "clickpad");
  showView(false);
  host = await createUiHost(game, {
    container: $("ui"),
    a11yLayer: $("a11y"),
    fileInput: $("world-file"),
    forceCpu,
    log,
    onClassic: (on) => {
      showView(on);
      if (!on) host.redraw();
    },
  });
  if (debug) {
    $("debug").hidden = false;
    $("renderer").textContent = host.choice;
    $("switch-view").addEventListener("click", () => {
      showView(!classicView);
      if (!classicView) host.redraw();
    });
  }
  requestAnimationFrame(frame);
}

/** Shows the classic view (`on`) or the Rust UI. */
function showView(on) {
  classicView = on;
  document.body.dataset.view = on ? "classic" : "ui";
  $("ui").hidden = on;
  classic.show(on);
  $("switch-view").textContent = on ? "Rust UI" : "Classic view";
}

// Any key or press on the page lets Web Audio start, also on the buttons around the game.
window.addEventListener("pointerdown", () => audio.startAudio(), { capture: true });

window.addEventListener("keydown", (event) => {
  if (!host || event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement) return;
  audio.startAudio();
  const used = classicView
    ? game.key(event.code, event.key, true, event.timeStamp)
    : host.key(event, true);
  if (used) event.preventDefault();
  serveWorldFiles(game, $("world-file"));
});

window.addEventListener("keyup", (event) => {
  if (!host) return;
  const used = classicView
    ? game.key(event.code, event.key, false, event.timeStamp)
    : host.key(event, false);
  if (used) event.preventDefault();
});

$("world-file").addEventListener("change", async (event) => {
  const [file] = event.target.files;
  event.target.value = "";
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  // The Rust UI closes its screens and shows the no-journal note when it must.
  if (classicView) game.open_world(bytes, performance.now());
  else game.ui_open_file(bytes, performance.now());
});

// The original pauses while its window is not active.
window.addEventListener("blur", () => {
  if (!host) return;
  game.release_keyboard(performance.now());
  if (classicView) game.set_window_active(false, performance.now());
  else host.focus(false);
});
window.addEventListener("focus", () => {
  if (!host) return;
  if (classicView) game.set_window_active(true, performance.now());
  else host.focus(true);
});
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
  if (!host) return;
  game.gamepad_removed(event.gamepad.index, performance.now());
  host.gamepadRemoved(event.gamepad.index);
  log(`gamepad ${event.gamepad.index} disconnected`);
});

/** The music before the start, behind one loading screen: the SoundFont first when the
 * modern synthesizer waits for it, so that the music is made only one time. */
async function loadMusic() {
  $("music-loading").hidden = false;
  await audio.loadSoundFont(game);
  await prepareMusic();
  $("music-loading").hidden = true;
}

/** Makes all the music of the synthesizer now, behind the loading screen, when some music
 * has no samples yet (at the start, and after a new synthesizer or SoundFont). The page
 * stops while the game makes it, so the screen shows first. */
function prepareMusic() {
  if (preparing) return preparing;
  if (!game.music_pending()) return Promise.resolve();
  $("music-loading").hidden = false;
  preparing = new Promise((resolve) => {
    requestAnimationFrame(() =>
      setTimeout(() => {
        game.prepare_music();
        $("music-loading").hidden = true;
        preparing = null;
        resolve();
      }, 0),
    );
  });
  return preparing;
}

function frame(time) {
  if (classicView) {
    pollGamepads(time);
    if (game.frame(time)) classic.draw();
    classic.frame();
  } else {
    host.pollGamepads(time);
    host.frame(time);
  }
  audio.loadSoundFont(game);
  prepareMusic();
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
