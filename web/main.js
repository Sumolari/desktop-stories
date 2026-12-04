// Connects the page to the game: file inputs, keys, the canvas and the frame loop.
// Key events and frames use the same clock (performance.now), so the game applies each
// key at the time when it happened.

import init, { WebGame } from "./pkg/da_web.js";

const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const context = canvas.getContext("2d");

let game = null;
/** The game keys that are down now, to release them when the page loses the focus. */
const down = new Set();

await init();

$("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("load-error").textContent = "";
  try {
    const [daw, exe] = await Promise.all(
      [$("daw"), $("exe")].map(async (input) => new Uint8Array(await input.files[0].arrayBuffer())),
    );
    game = new WebGame(daw, exe);
  } catch (error) {
    $("load-error").textContent = `Cannot read the files: ${error.message ?? error}`;
    return;
  }
  $("zone").max = game.last_zone();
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
    $("zone").value = zone;
  } catch (error) {
    $("zone-error").textContent = error.message ?? String(error);
  }
}

function dropItem(index) {
  const item = game.inventory()[index];
  if (item === undefined) {
    log(`no item ${index + 1}`);
  } else {
    game.drop_item(item);
  }
}

window.addEventListener("keydown", (event) => {
  if (!game || event.target instanceof HTMLInputElement) return;
  if (game.key(event.code, true, event.timeStamp)) {
    down.add(event.code);
    event.preventDefault();
    return;
  }
  if (event.repeat) return;
  const zone = Number($("zone").value);
  if (event.key === "+") game.change_speed(true);
  else if (event.key === "-") game.change_speed(false);
  else if (event.code === "PageDown") start(Math.min(zone + 1, game.last_zone()));
  else if (event.code === "PageUp") start(Math.max(zone - 1, 0));
  else if (/^Digit[1-9]$/.test(event.code)) dropItem(Number(event.code.slice(5)) - 1);
  else return;
  event.preventDefault();
});

window.addEventListener("keyup", (event) => {
  if (game?.key(event.code, false, event.timeStamp)) {
    down.delete(event.code);
    event.preventDefault();
  }
});

window.addEventListener("blur", () => {
  for (const code of down) game.key(code, false, performance.now());
  down.clear();
});

function frame(time) {
  if (game.advance_to(time)) draw();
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
  showInventory();
}

function showInventory() {
  const list = $("inventory");
  list.replaceChildren(
    ...game.inventory().map((item, index) => {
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
