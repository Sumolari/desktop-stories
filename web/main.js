// Connects the page to the game: file inputs, keys, gamepads, the sound and the frame loop.
// Input events and frames use the same clock (performance.now), so the game applies each
// input at the time when it happened. The game decides what each control means and gives
// the help texts; the page only gives the events.
//
// The page has two views: the new UI (the shell in ui/) and, in debug mode only, the
// classic view (classic.js) with the picture of the Windows 3.1 window.

import init, { WebGame } from "./pkg/da_web.js";
import { addFile, fetchBytes, loadServedFiles, serveWorldFiles } from "./app/files.js";
import * as audio from "./app/audio.js";
import { createClassic, firstZone, log, startWith } from "./classic.js";
import * as debug from "./ui/debug.js";
import { createCore, UI_MODES } from "./ui/core.js";
import { keyStyle } from "./ui/keys.js";
import { createShell } from "./ui/shell.js";
import { createScreenStack } from "./ui/screens/stack.js";
import { createDebugPanel } from "./ui/debug-panel.js";
import { createTitle } from "./ui/parts/title.js";
import { createPlayArea } from "./ui/parts/play-area.js";
import { createHealth } from "./ui/parts/health.js";
import { createInventory } from "./ui/parts/inventory.js";
import { createCornerButton } from "./ui/parts/corner-buttons.js";
import { createBubble } from "./ui/parts/bubble.js";
import { createInput } from "./ui/input/input.js";
import { createLegend, createWalkHint } from "./ui/parts/legend.js";
import { createAttackButton, createWalkPad } from "./ui/parts/touch-controls.js";
import { createMapScreen, createMiniatureSwitch } from "./ui/screens/map/screen.js";
import { createOptions } from "./ui/screens/options/options.js";
import { KEY_ROUTES, keyRoute } from "./ui/screens/options/logic.js";
import { createDialogs } from "./ui/screens/dialogs/dialogs.js";
import { createJournal } from "./ui/screens/journal/journal.js";

const $ = (id) => document.getElementById(id);

let game = null;
let classic = null;
let shell = null;
let input = null;
// The screen stack and the Options part, for the key routing (keyToScreen).
let screenStack = null;
let options = null;
/** The codes of the key downs that a screen took: the game does not get their key ups. */
const screenKeys = new Set();
// The page keeps DESKADV.INI of the game (options, games won, history of the world
// generator) in the storage of the browser.
const PROFILE_KEY = "DESKADV.INI";
let savedProfileChanges = null;
// The page keeps the classic switch of debug mode in the storage of the browser.
const CLASSIC_KEY = "da-web.classic-view";
const classicWanted = () => localStorage.getItem(CLASSIC_KEY) === "1";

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
  const core = createCore(game);
  // Full screens (journal, map, options, help, dialogs): ui/screens/stack.js pauses the game while one is open.
  const screens = createScreenStack({ core });
  shell = createShell($("shell"), { core, audio, keyStyle: keyStyle(), debug, screens });
  shell.use("play", createPlayArea());
  shell.use("title", createTitle());
  // HUD: health and weapon, inventory, Map and Journal buttons (all inputs), speech bubble.
  shell.use("health", createHealth());
  const inventory = createInventory();
  shell.use("inventory", inventory);
  shell.use("itemPrompt", inventory.prompt);
  shell.overlay("bubble", createBubble());
  // Input: legend, walk hint and touch controls (ui/input/, ui/parts/legend.js,
  // ui/parts/touch-controls.js).
  input = createInput({ shell, core, active: () => !classic.active, onGesture: () => audio.startAudio() });
  shell.use("legend", createLegend());
  shell.use("walkHint", createWalkHint());
  shell.use("walkPad", createWalkPad());
  shell.use("attack", createAttackButton());
  shell.use("mapButton", createCornerButton("map"));
  shell.use("journalButton", createCornerButton("journal"));
  // The full world map: screen "map" of the stack, opened by the shell event "map".
  shell.overlay("map", createMapScreen());
  // The journal: screen "journal" of the stack, opened and closed by the shell event "journal".
  shell.overlay("journal", createJournal());
  const showView = (on) => {
    document.body.dataset.view = on ? "classic" : "shell";
    core.setUiMode(on ? UI_MODES.CLASSIC : UI_MODES.MODERN);
    shell.show(!on);
    classic.show(on);
  };
  const panel = createDebugPanel($("debug-panel"), {
    core,
    debug,
    classicOn: classicWanted(),
    onClassic: (on) => {
      localStorage.setItem(CLASSIC_KEY, on ? "1" : "0");
      showView(on);
    },
  });
  // Debug switch of the maps: real zone pictures in place of the terrain colors.
  panel.actions.before(createMiniatureSwitch());
  // Options: screen "options" of the stack, opened by the shell event "options". Its Debug
  // tab has the classic switch too.
  options = createOptions({
    input,
    classic: {
      isOn: () => classic.active,
      set: (on) => {
        while (on && screens.top()) screens.close();
        localStorage.setItem(CLASSIC_KEY, on ? "1" : "0");
        panel.setClassic(on);
        showView(on);
      },
    },
  });
  shell.overlay("options", options);
  // Dialogs (ui/screens/dialogs/): New game, Save, Open, Help, About, the end screens and
  // the dialogs of the core.
  shell.overlay("dialogs", createDialogs());
  screenStack = screens;
  // The listener runs now too, so it shows the first view.
  debug.onDebugChange((on) => {
    core.setDebugMode(on);
    const showClassic = on && classicWanted();
    panel.setClassic(showClassic);
    showView(showClassic);
  });
  $("load").hidden = true;
  requestAnimationFrame(frame);
}

// Keys while a screen of the new UI is open: the top screen gets them first, and the game
// gets only the keys that the screen does not use (keyRoute in ui/screens/options/logic.js).
function keyToScreen(event) {
  if (!screenStack || classic.active || !screenStack.top()) return false;
  audio.startAudio();
  const used = screenStack.key(event);
  const route = keyRoute({ screenOpen: true, screenUsed: used, code: event.code });
  if (route === KEY_ROUTES.GAME) return false;
  if (route === KEY_ROUTES.CLOSE_TOP) {
    event.preventDefault();
    screenStack.close();
  }
  screenKeys.add(event.code);
  return true;
}

window.addEventListener("keydown", (event) => {
  if (game && keyToScreen(event)) return;
  if (!game || event.target instanceof HTMLInputElement) return;
  audio.startAudio();
  if (game.key(event.code, event.key, true, event.timeStamp)) event.preventDefault();
  serveWorldFiles(game, $("world-file"));
});

window.addEventListener("keyup", (event) => {
  if (screenKeys.delete(event.code)) return;
  if (game?.key(event.code, event.key, false, event.timeStamp)) event.preventDefault();
});

$("world-file").addEventListener("change", async (event) => {
  const [file] = event.target.files;
  event.target.value = "";
  if (file) game.open_world(new Uint8Array(await file.arrayBuffer()), performance.now());
  // The new UI shows a note when the file has no journal.
  if (file) shell?.emit("world-opened");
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
  // While Options waits for a gamepad control to bind, the press must not also do its action.
  if (options?.capturingGamepad) return;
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
  input.frame();
  const changed = game.frame(time);
  if (classic.active) {
    if (changed) classic.draw();
    classic.frame();
  } else {
    shell.frame(changed);
  }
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
