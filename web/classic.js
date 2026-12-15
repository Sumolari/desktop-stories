// The classic view: the picture of the Windows 3.1 window of the game, and the side panel
// with the zone, world, debug, volume and toggle controls. It is a debug view: the page shows
// it only with `?debug` (main.js).

import { WebGame } from "./app/wasm.js";
import { onSoundFontNote, retrySoundFont, startAudio } from "./app/audio.js";

const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const context = canvas.getContext("2d");

export function log(line) {
  const view = $("log");
  view.textContent += `${line}\n`;
  view.scrollTop = view.scrollHeight;
}

/** The zone of the first game: the value of the zone field. */
export const firstZone = () => Number($("zone").value);

/** Runs `startGame`, a function that starts a game, and shows its error. */
export function startWith(startGame) {
  $("zone-error").textContent = "";
  try {
    startGame();
  } catch (error) {
    $("zone-error").textContent = error.message ?? String(error);
  }
}

/** Makes the classic view for `game`. It starts hidden; `show(true)` shows it. */
export function createClassic(game) {
  let active = false;

  $("zone").max = game.last_zone();
  $("world-size").value = String(game.world_size());
  showToggles(game);
  showVolumes(game);
  showHelp(game, $("key-help"), "");
  $("notices").textContent = WebGame.notices();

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

  /** The game picture pixel under the pointer. */
  function picturePixel(event) {
    const box = canvas.getBoundingClientRect();
    return [
      Math.floor(((event.clientX - box.left) * canvas.width) / box.width),
      Math.floor(((event.clientY - box.top) * canvas.height) / box.height),
    ];
  }

  function pointer(action, event) {
    if (!active) return;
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

  return {
    show(on) {
      active = on;
      $("classic").hidden = !on;
      if (on) draw();
    },
    get active() {
      return active;
    },
    draw,
    frame() {
      canvas.style.cursor = game.hides_cursor() ? "none" : "";
    },
    /** Shows the controls of a gamepad that the page uses. */
    showGamepad(id) {
      showHelp(game, $("gamepad-help"), id);
      $("gamepad-help").hidden = false;
    },
  };
}

/** One slider for each volume control of `da-frontend`. */
function showVolumes(game) {
  const list = document.createElement("select");
  // The Windows synthesizers come with their driver files, maybe after this list is made.
  const fill = () => {
    list.replaceChildren(...game.synthesizer_names().map((name) => new Option(name, name)));
    list.value = game.synthesizer();
  };
  fill();
  list.addEventListener("focus", fill);
  list.addEventListener("change", () => {
    retrySoundFont();
    game.set_synthesizer(list.value);
    list.blur();
  });
  const synthesizer = document.createElement("label");
  const soundFontNote = document.createElement("span");
  onSoundFontNote((text) => {
    soundFontNote.textContent = text;
  });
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
function showToggles(game) {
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
function showHelp(game, view, gamepadId) {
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
