// Connects the page to the game: file inputs, keys, the pointer (mouse, touch or pen),
// gamepads, the canvas, the sound and the frame loop. Input events and frames use the same clock
// (performance.now), so the game applies each input at the time when it happened. The
// game decides what each control means and gives the help texts; the page only gives the
// events.

import init, { WebGame } from "./pkg/da_web.js";

const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const context = canvas.getContext("2d");

let game = null;
// The SoundFont of the modern synthesizer is not in the WebAssembly file (about 45 MB):
// the page fetches it from pkg/ (`da-web` puts it there) when the game first wants it.
let soundFont = "none";
let soundFontNote = null;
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
    for (const file of $("sounds").files) addFile(file.name, new Uint8Array(await file.arrayBuffer()));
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
    loadServedFiles().then(startProgram);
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

async function fetchBytes(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/** Whether `fileName` is `name` (lowercase), packed (as `push.wa_`) or not (as `push.wav`). */
function isFile(fileName, name) {
  const lower = fileName.toLowerCase();
  return lower === name || lower === `${name.slice(0, -1)}_`;
}

/**
 * Gives the game a sound or music file of `game.sound_files()`, a driver file of
 * `WebGame.driver_file_names()`, or the help file of
 * `WebGame.help_file_name()`. The game ignores other files.
 */
function addFile(fileName, bytes) {
  const sound = game.sound_files().find((name) => isFile(fileName, name));
  const driver = WebGame.driver_file_names().find((name) => isFile(fileName, name));
  try {
    if (sound) game.add_sound_file(sound, bytes);
    else if (driver) game.add_driver_file(driver, bytes);
    else if (isFile(fileName, WebGame.help_file_name())) game.add_help_file(bytes);
  } catch (error) {
    log(`${fileName}: ${error.message ?? error}`);
  }
}

/**
 * Loads the sound and help files that `da-web serve` links into game/. Without a file, the
 * game has no sound or no help.
 */
async function loadServedFiles() {
  for (const name of [
    ...WebGame.driver_file_names(),
    ...game.sound_files(),
    WebGame.help_file_name(),
  ]) {
    if (name === "deskadv.exe") continue;
    const packed = `${name.slice(0, -1)}_`;
    const bytes = await fetchBytes(`game/${packed}`)
      .catch(() => fetchBytes(`game/${name}`))
      .catch(() => null);
    if (bytes) addFile(name, bytes);
  }
}

/** Starts the page with the bytes of the two game files. */
function begin(daw, exe) {
  game = new WebGame(daw, exe, Number($("zone").value));
  addFile("deskadv.exe", exe);
  $("zone").max = game.last_zone();
  game.load_profile(localStorage.getItem(PROFILE_KEY) ?? "");
  savedProfileChanges = game.profile_changes();
  $("world-size").value = String(game.world_size());
  showToggles();
  showVolumes();
  showHelp($("key-help"), "");
  $("notices").textContent = WebGame.notices();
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

$("new-world").addEventListener("click", (event) => {
  game.new_world_command(event.timeStamp);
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
  startAudio();
  if (game.key(event.code, event.key, true, event.timeStamp)) event.preventDefault();
  serveWorldFiles();
});

window.addEventListener("keyup", (event) => {
  if (game?.key(event.code, event.key, false, event.timeStamp)) event.preventDefault();
});

/**
 * "Guardar Mundo" (Ctrl+G) downloads the world file. "Abrir Mundo" (Ctrl+A) asks for a
 * file. A browser shows the file box only just after a key or a click, so the page asks
 * for the file in the key event.
 */
function serveWorldFiles() {
  const bytes = game.take_world_file();
  if (bytes) {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
    link.download = WebGame.world_file_name();
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  }
  if (game.take_open_world()) $("world-file").click();
}

$("world-file").addEventListener("change", async (event) => {
  const [file] = event.target.files;
  event.target.value = "";
  if (file) game.open_world(new Uint8Array(await file.arrayBuffer()), performance.now());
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
  startAudio();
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
  canvas.style.cursor = game.hides_cursor() ? "none" : "";
  loadSoundFont();
  serveWorldFiles();
  playAudio(time);
  saveProfile();
  for (const line of game.take_log()) log(line);
  requestAnimationFrame(frame);
}

// The sound plays on the clock of Web Audio. At each frame the page asks the game for the
// samples until a little after that clock. Browsers start Web Audio only after a key or a
// click on the page.
const AUDIO_AHEAD_SECONDS = 0.1;
let audio = null;
let audioTime = 0;
let lastFrameTime = null;

function startAudio() {
  audio ??= new AudioContext();
  if (audio.state === "suspended") audio.resume();
}

function playAudio(time) {
  const rate = WebGame.audio_rate();
  const elapsed = lastFrameTime === null ? 0 : (time - lastFrameTime) / 1000;
  lastFrameTime = time;
  if (audio?.state !== "running") {
    // Without Web Audio, the sounds of this time go by unheard.
    game.mix_audio(Math.min(rate, Math.round(elapsed * rate)));
    return;
  }
  audioTime = Math.max(audioTime, audio.currentTime);
  const count = Math.round((audio.currentTime + AUDIO_AHEAD_SECONDS - audioTime) * rate);
  if (count <= 0) return;
  const buffer = audio.createBuffer(1, count, rate);
  buffer.copyToChannel(game.mix_audio(count), 0);
  const source = audio.createBufferSource();
  source.buffer = buffer;
  source.connect(audio.destination);
  source.start(audioTime);
  audioTime += count / rate;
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

/** One slider for each volume control of `da-frontend`. */
function showVolumes() {
  const list = document.createElement("select");
  for (const name of WebGame.synthesizer_names()) list.add(new Option(name, name));
  list.value = game.synthesizer();
  list.addEventListener("change", () => {
    if (soundFont === "failed") soundFont = "none";
    game.set_synthesizer(list.value);
    list.blur();
  });
  const synthesizer = document.createElement("label");
  soundFontNote = document.createElement("span");
  synthesizer.append("Synthesizer ", list, " ", soundFontNote);
  $("volumes").append(synthesizer);
  for (const name of WebGame.volume_names()) {
    const slider = document.createElement("input");
    slider.type = "range";
    slider.min = "0";
    slider.max = String(WebGame.max_volume());
    slider.step = "5";
    slider.value = String(game.volume(name));
    slider.addEventListener("input", () => game.set_volume(name, Number(slider.value)));
    slider.addEventListener("change", () => slider.blur());
    const label = document.createElement("label");
    label.append(`${name} `, slider);
    $("volumes").append(label);
  }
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


function loadSoundFont() {
  if (soundFont !== "none" || !game.sound_font_wanted()) return;
  soundFont = "loading";
  const note = (text) => {
    if (soundFontNote) soundFontNote.textContent = text;
  };
  note("Loading the SoundFont…");
  fetchBytes(`pkg/${WebGame.sound_font_file_name()}`)
    .then((bytes) => {
      game.add_sound_font(bytes);
      soundFont = "done";
      note("");
    })
    .catch((error) => {
      soundFont = "failed";
      note(`Cannot load the SoundFont: ${error.message ?? error}`);
    });
}
