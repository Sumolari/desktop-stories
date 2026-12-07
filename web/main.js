// Connects the page to the game: file inputs, keys, the pointer (mouse, touch or pen),
// gamepads, the canvas and the frame loop. Input events and frames use the same clock
// (performance.now), so the game applies each input at the time when it happened. The
// game decides what each control means and gives the help texts; the page only gives the
// events.

import init, { WebGame } from "./pkg/da_web.js";

const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const context = canvas.getContext("2d");

let game = null;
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
  if (served) begin(...served);
} catch (error) {
  $("load-error").textContent = `Cannot read the files of the server: ${error.message ?? error}`;
}
if (!game) $("load").hidden = false;

async function fetchBytes(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/** Starts the page with the bytes of the two game files. */
function begin(daw, exe) {
  game = new WebGame(daw, exe, Number($("zone").value));
  $("zone").max = game.last_zone();
  game.load_profile(localStorage.getItem(PROFILE_KEY) ?? "");
  savedProfileChanges = game.profile_changes();
  $("world-size").value = String(game.world_size());
  showToggles();
  showHelp($("key-help"), "");
  $("load").hidden = true;
  $("game").hidden = false;
  $("side").hidden = false;
  requestAnimationFrame(frame);
}

$("zone-form").addEventListener("submit", (event) => {
  event.preventDefault();
  startWith(() => game.start(Number($("zone").value)));
  document.activeElement.blur();
});

$("world-size").addEventListener("change", () => {
  game.set_world_size(Number($("world-size").value));
  document.activeElement.blur();
});

$("new-world").addEventListener("click", () => {
  startWith(() => game.start_world());
  document.activeElement.blur();
});

$("debug-world").addEventListener("click", () => {
  startWith(() => game.start_debug_world());
  document.activeElement.blur();
});

$("give-map").addEventListener("click", () => {
  game.give_map();
  document.activeElement.blur();
});

$("test-items").addEventListener("click", () => {
  game.give_test_items();
  document.activeElement.blur();
});

/** Runs `startGame`, a function that starts a game, and shows its error. */
function startWith(startGame) {
  $("zone-error").textContent = "";
  try {
    startGame();
  } catch (error) {
    $("zone-error").textContent = error.message ?? String(error);
  }
}

window.addEventListener("keydown", (event) => {
  if (!game || event.target instanceof HTMLInputElement) return;
  if (game.key(event.code, event.key, true, event.timeStamp)) event.preventDefault();
});

window.addEventListener("keyup", (event) => {
  if (game?.key(event.code, event.key, false, event.timeStamp)) event.preventDefault();
});

/** The game picture pixel under the pointer. */
function picturePixel(event) {
  const box = canvas.getBoundingClientRect();
  return [
    Math.floor(((event.clientX - box.left) * canvas.width) / box.width),
    Math.floor(((event.clientY - box.top) * canvas.height) / box.height),
  ];
}

function pointer(action, event) {
  if (!game) return;
  const [x, y] = picturePixel(event);
  game.pointer(action, x, y, event.timeStamp);
}

// Pointer events give the mouse, a finger and a pen in the same way. A touch has no moves
// before it goes down, so the game first gets a move to the touched pixel. The canvas
// captures the pointer, so that a walk with the button or the finger held goes on out of
// the canvas and ends.
window.addEventListener("pointermove", (event) => pointer("move", event));
canvas.addEventListener("pointerdown", (event) => {
  canvas.setPointerCapture(event.pointerId);
  if (event.pointerType !== "mouse") pointer("move", event);
  if (event.button === 0) pointer("primary-down", event);
  if (event.button === 2) pointer("secondary-down", event);
  event.preventDefault();
});
for (const type of ["pointerup", "pointercancel"]) {
  window.addEventListener(type, (event) => {
    if (event.button === 0) pointer("primary-up", event);
    if (event.button === 2) pointer("secondary-up", event);
  });
}
canvas.addEventListener("contextmenu", (event) => event.preventDefault());
// The moves above tell when the pointer is out of the canvas but on the page.
document.documentElement.addEventListener("pointerleave", (event) => pointer("leave", event));

// The original pauses while its window is not active.
window.addEventListener("blur", () => {
  game?.release_keyboard(performance.now());
  game?.set_window_active(false, performance.now());
});
window.addEventListener("focus", () => game?.set_window_active(true, performance.now()));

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
  showHelp($("gamepad-help"), event.gamepad.id);
  $("gamepad-help").hidden = false;
});

window.addEventListener("gamepaddisconnected", (event) => {
  if (!game) return;
  game.gamepad_removed(event.gamepad.index, performance.now());
  log(`gamepad ${event.gamepad.index} disconnected`);
});

function frame(time) {
  pollGamepads(time);
  if (game.frame(time)) draw();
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

function draw() {
  const picture = game.picture();
  if (canvas.width !== picture.width || canvas.height !== picture.height) {
    canvas.width = picture.width;
    canvas.height = picture.height;
  }
  const pixels = new Uint8ClampedArray(picture.rgba);
  context.putImageData(new ImageData(pixels, picture.width, picture.height), 0, 0);
  picture.free();
  $("status").textContent = game.status();
  if (document.activeElement !== $("zone")) $("zone").value = game.zone();
  for (const box of $("toggles").querySelectorAll("input")) box.checked = game.toggle_on(box.name);
}

/** One checkbox for each toggle of the central list in `da-frontend`. */
function showToggles() {
  for (const name of WebGame.toggle_names()) {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.name = name;
    box.checked = game.toggle_on(name);
    box.addEventListener("change", () => {
      game.set_toggle(name, box.checked);
      box.blur();
    });
    const label = document.createElement("label");
    label.title = WebGame.toggle_description(name);
    label.append(box, ` ${name}`);
    $("toggles").append(label);
  }
}

/** The controls of each action, from the bindings of the game: of the keyboard, or of the
 * gamepad with this id. */
function showHelp(view, gamepadId) {
  const entries = game.help(gamepadId).map((entry) => {
    const item = document.createElement("span");
    entry.labels.forEach((label, index) => {
      if (index > 0) item.append(" or ");
      const key = document.createElement("kbd");
      key.textContent = label;
      item.append(key);
    });
    item.append(` ${entry.text}`);
    entry.free();
    return item;
  });
  view.replaceChildren(...entries.flatMap((item, index) => (index > 0 ? [" · ", item] : [item])));
}

function log(line) {
  const view = $("log");
  view.textContent += `${line}\n`;
  view.scrollTop = view.scrollHeight;
}
