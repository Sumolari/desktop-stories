// Connects the page to the game: file inputs, keys, the canvas and the frame loop.
// Key events and frames use the same clock (performance.now), so the game applies each
// key at the time when it happened.

import init, { WebGame } from "./pkg/da_web.js";

const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const context = canvas.getContext("2d");

let game = null;
/** The game keys that are down now (code to key), to release them when the page loses
 * the focus. */
const down = new Map();

await init();

$("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("load-error").textContent = "";
  try {
    const [daw, exe] = await Promise.all(
      [$("daw"), $("exe")].map(async (input) => new Uint8Array(await input.files[0].arrayBuffer())),
    );
    game = new WebGame(daw, exe, Number($("zone").value));
  } catch (error) {
    $("load-error").textContent = `Cannot read the files: ${error.message ?? error}`;
    return;
  }
  $("zone").max = game.last_zone();
  showToggles();
  $("load").hidden = true;
  $("game").hidden = false;
  $("side").hidden = false;
  requestAnimationFrame(frame);
});

$("zone-form").addEventListener("submit", (event) => {
  event.preventDefault();
  start(Number($("zone").value));
  document.activeElement.blur();
});

$("test-items").addEventListener("click", () => {
  game.give_test_items();
  document.activeElement.blur();
});

function start(zone) {
  $("zone-error").textContent = "";
  try {
    game.start(zone);
  } catch (error) {
    $("zone-error").textContent = error.message ?? String(error);
  }
}

// The game decides what each key means; the page only gives the events.
window.addEventListener("keydown", (event) => {
  if (!game || event.target instanceof HTMLInputElement) return;
  if (game.key(event.code, event.key, true, event.repeat, event.timeStamp)) {
    down.set(event.code, event.key);
    event.preventDefault();
  }
});

window.addEventListener("keyup", (event) => {
  if (game?.key(event.code, event.key, false, false, event.timeStamp)) {
    down.delete(event.code);
    event.preventDefault();
  }
});

/** The game picture pixel under the mouse pointer. */
function picturePixel(event) {
  const box = canvas.getBoundingClientRect();
  return [
    Math.floor(((event.clientX - box.left) * canvas.width) / box.width),
    Math.floor(((event.clientY - box.top) * canvas.height) / box.height),
  ];
}

function mouse(action, event) {
  if (!game) return;
  const [x, y] = picturePixel(event);
  game.mouse(action, x, y, event.timeStamp);
}

// The window gets the moves and the release of the left button also out of the canvas,
// so that a walk with the button held goes on and ends.
window.addEventListener("mousemove", (event) => mouse("move", event));
canvas.addEventListener("mousedown", (event) => {
  if (event.button === 0) mouse("left-down", event);
  if (event.button === 2) mouse("right-down", event);
  event.preventDefault();
});
window.addEventListener("mouseup", (event) => {
  if (event.button === 0) mouse("left-up", event);
});
canvas.addEventListener("contextmenu", (event) => event.preventDefault());

window.addEventListener("blur", () => {
  for (const [code, key] of down) game.key(code, key, false, false, performance.now());
  down.clear();
});

function frame(time) {
  if (game.frame(time)) draw();
  for (const line of game.take_log()) log(line);
  requestAnimationFrame(frame);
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
  showInventory();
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

function showInventory() {
  const list = $("inventory");
  list.replaceChildren(
    ...Array.from(game.inventory(), (item, index) => {
      const button = document.createElement("button");
      const key = index < 9 ? `${index + 1}: ` : "";
      button.textContent = `${key}${game.item_name(item) || "item"} (${item})`;
      button.addEventListener("click", () => {
        game.drop_item(item);
        button.blur();
      });
      const entry = document.createElement("li");
      entry.append(button);
      return entry;
    }),
  );
}

function log(line) {
  const view = $("log");
  view.textContent += `${line}\n`;
  view.scrollTop = view.scrollHeight;
}
