// Connects the page to the game: file inputs, keys, gamepads, the sound and the frame loop.
// Input events and frames use the same clock (performance.now), so the game applies each
// input at the time when it happened. The game decides what each control means and gives
// the help texts; the page only gives the events.
//
// The page has two views. The default is the Rust UI (app/ui-host.js): one canvas that
// Rust draws. The classic view (classic.js), with the picture of the Windows 3.1 window and
// the side panel, is a debug view: only with `?debug` (for example
// http://localhost:8000/?debug), and then a button switches the views. `?debug` works only
// with the build of the development server (`da-web serve`, `WebGame.debug_allowed()`):
// the release build has no debug mode. In debug mode the file form also takes the driver
// files of the Windows synthesizers and a synthesizer choice. `?cpu` makes the
// Rust UI draw with the CPU. `?tv` makes the Rust UI act as on tvOS (Siri Remote, layout
// T1) and a gamepad stands in for the remote: A is the press, X is Play/Pause, Start is
// Back, the D-pad and the left stick are the directions. `?tv=touch` is the 1st
// generation remote. `?bench` runs the benchmark (app/bench.js) in place of a game.

import { WebGame, wasmMemoryBytes } from "./app/wasm.js";
import { addFile, fetchBytes, loadServedFiles, serveWorldFiles } from "./app/files.js";
import * as audio from "./app/audio.js";
import { keepWorld, keptWorld } from "./app/autosave.js";
import { createUiHost } from "./app/ui-host.js";
import { createBench, histogram, histogramText } from "./app/bench.js";
import { createFpsChart } from "./app/fps-chart.js";
import { keepScreenOn, screenLockState } from "./app/wake-lock.js";
import { createClassic, firstZone, log, startWith } from "./classic.js";

const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const debug = params.has("debug") && WebGame.debug_allowed();
const forceCpu = params.has("cpu");
const benchSeconds = params.has("bench") ? Number(params.get("bench")) || 60 : 0;
let bench = null;
let fpsChart = null;
let lastFrame = 0;

/** Shows on the page that the game stopped, and why: the frame loop stops then. */
function showStop(message) {
  let box = $("stopped");
  if (!box) {
    box = document.createElement("pre");
    box.id = "stopped";
    box.style.cssText =
      "position:fixed;inset:auto 0 0 0;z-index:9999;margin:0;padding:8px;white-space:pre-wrap;" +
      "background:#5a1010;color:#fff;font:12px monospace;max-height:50vh;overflow:auto";
    document.body.append(box);
  }
  box.textContent += `The game stopped: ${message}\n`;
}
globalThis.daShowPanic = showStop;
let stopped = false;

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
    if (debug) {
      for (const file of $("drivers").files) addFile(game, file.name, new Uint8Array(await file.arrayBuffer()), log);
      game.set_synthesizer($("synthesizer").value);
    }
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
    // The music is made while it plays, so the game starts at once. The SoundFont of the
    // modern synthesizer comes later (see the frame loop): the last synthesizer plays until
    // then, and the music goes on from the same time with the SoundFont.
    loadServedFiles(game, log).then(startProgram);
  }
} catch (error) {
  $("load-error").textContent = `Cannot read the files of the server: ${error.message ?? error}`;
}
if (!game) {
  $("load").hidden = false;
  $("debug-files").hidden = !debug;
}

/** The start of the original: a game in a new world, without a key. The browser plays the
 * sounds only after the first click or key on the page. After a reload, the game that the
 * page kept goes on (app/autosave.js). */
function startProgram() {
  keepScreenOn(log);
  const kept = bench ? null : keptWorld();
  startWith(() => {
    if (bench) bench.start();
    else if (kept) game.open_world(kept, performance.now());
    else game.start_world();
  });
  if (debug && params.has("speech")) {
    const words = "Hola, Dr. Jones. Soy un autor americano que está investigando los templos mayas. ";
    setTimeout(() => game.debug_show_text(words.repeat(8)), 8000);
  }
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
  game.ui_start(
    platformName(),
    matchMedia("(pointer: coarse)").matches,
    matchMedia("(any-pointer: fine)").matches,
    debug,
  );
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
  if (benchSeconds > 0) {
    let soundFont = "";
    audio.onSoundFontNote((text) => {
      soundFont = text || "none or done";
    });
    // A tap on the box (not on the game, which the scripted player plays) gives the page
    // the user activation that the screen wake lock needs.
    let benchText = "";
    const showBench = () => {
      const lockHint = screenLockState() === "on" ? "" : "\nTap this box once to keep the screen on.";
      $("bench-result").hidden = false;
      $("bench-result").textContent = benchText + lockHint;
    };
    $("bench-result").addEventListener("click", () => setTimeout(showBench, 500));
    bench = createBench(game, {
      seconds: benchSeconds,
      renderer: () => host.choice,
      status: () => {
        showBench();
        return {
          wasm_mb: Math.round(wasmMemoryBytes() / 1048576),
          sound_font: soundFont,
          screen_lock: screenLockState(),
        };
      },
      show: (text) => {
        benchText = text;
        showBench();
      },
    });
  }
  if (debug || bench) {
    $("fps-chart").hidden = false;
    fpsChart = createFpsChart($("fps-chart"));
  }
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

// Any key, press or release on the page lets Web Audio start, also on the buttons around the
// game. iOS Safari starts it only on a release (app/audio.js).
for (const name of ["pointerdown", "pointerup", "touchend", "click", "keydown"]) {
  window.addEventListener(name, () => audio.startAudio(), { capture: true, passive: true });
}

window.addEventListener("keydown", (event) => {
  // The keys of a form input stay with it, except the paste field of the seed (ui-host.js).
  const input = event.target instanceof HTMLInputElement && !("gameKeys" in event.target.dataset);
  if (!host || input || event.target instanceof HTMLSelectElement) return;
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
document.addEventListener("visibilitychange", () => {
  if (!game) return;
  game.set_minimized(document.hidden);
  if (document.hidden && !bench) keepWorld(game, performance.now(), true);
});
// Closing the page is the end of the program (the MIDILoad guard of DESKADV.INI).
window.addEventListener("pagehide", () => {
  if (!game) return;
  game.exit();
  saveProfile();
  if (!bench) keepWorld(game, performance.now(), true);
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

// With ?debug: the mean time in ms of the parts of a frame over the last second, to find
// what makes a slow device slow.
const timing = { frames: 0, since: 0, draw: 0, audio: 0, work: 0, text: "", rust: "" };

function timed(part, run) {
  const start = performance.now();
  run();
  timing[part] += performance.now() - start;
}

// With ?debug, each second also goes into a log that the page uploads to `da-web serve`
// (web/metrics/<session>.jsonl, one JSON object for each second), so the numbers of a phone
// are on the Mac with no screenshots.
const metrics = {
  session: new Date().toISOString().replace(/[:.]/g, "-"),
  lines: [],
  sent: 0,
  last: 0,
  intervals: [],
  works: [],
};
const METRIC_LINES = 3600;
const UPLOAD_MS = 10000;

function countFrame(time, start) {
  const work = performance.now() - start;
  timing.work += work;
  timing.frames += 1;
  if (metrics.last > 0) metrics.intervals.push(time - metrics.last);
  metrics.last = time;
  metrics.works.push(work);
  if (time - timing.since < 1000) return;
  const fps = (timing.frames * 1000) / (time - timing.since);
  const mean = (part) => (timing[part] / timing.frames).toFixed(1);
  timing.text = `${fps.toFixed(0)} fps; ms per frame: draw ${mean("draw")} audio ${mean("audio")} all ${mean("work")}`;
  timing.rust = game.ui_timing();
  timing.histogram = histogram(metrics.intervals);
  timing.hist = `frame times in the last second: ${histogramText(timing.histogram)}`;
  keepMetrics(time, fps, mean);
  Object.assign(timing, { frames: 0, since: time, draw: 0, audio: 0, work: 0 });
}

function keepMetrics(time, fps, mean) {
  const sorted = (values) => [...values].sort((a, b) => a - b);
  const at = (values, part) => values[Math.min(values.length - 1, Math.floor(values.length * part))] ?? 0;
  const intervals = sorted(metrics.intervals);
  const works = sorted(metrics.works);
  const round = (value) => Math.round(value * 100) / 100;
  metrics.lines.push(JSON.stringify({
    t: round(time),
    fps: round(fps),
    interval: { p50: round(at(intervals, 0.5)), p95: round(at(intervals, 0.95)), max: round(at(intervals, 1)) },
    // Display frames that took longer than one frame at 60 Hz and at 120 Hz.
    over_60hz: intervals.filter((ms) => ms > 17.5).length,
    over_120hz: intervals.filter((ms) => ms > 9.2).length,
    histogram: timing.histogram,
    work: { mean: Number(mean("work")), p95: round(at(works, 0.95)), max: round(at(works, 1)) },
    draw: Number(mean("draw")),
    audio: Number(mean("audio")),
    rust: timing.rust,
    renderer: $("renderer").textContent,
    gpu_notes: host?.gpuNotes ?? [],
    screen_lock: screenLockState(),
    view: classicView ? "classic" : "new",
    viewport: `${innerWidth}x${innerHeight}@${devicePixelRatio}`,
    agent: navigator.userAgent,
  }));
  if (metrics.lines.length > METRIC_LINES) metrics.lines.splice(0, metrics.lines.length - METRIC_LINES);
  metrics.intervals = [];
  metrics.works = [];
  if (time - metrics.sent >= UPLOAD_MS) {
    metrics.sent = time;
    uploadMetrics();
  }
}

/** Sends the log; a server with no uploads (not `da-web serve`) refuses it, and that is fine. */
function uploadMetrics() {
  const body = new FormData();
  const file = new Blob([`${metrics.lines.join("\n")}\n`], { type: "application/json" });
  body.append("file", file, `${metrics.session}.jsonl`);
  fetch("upload?path=/metrics", { method: "POST", body, redirect: "manual" }).catch(() => {});
}

/** With ?debug: what the browser gives for each gamepad, to find where its input stops. */
function showPadState() {
  const lines = [];
  for (const pad of navigator.getGamepads()) {
    if (!pad) continue;
    const pressed = pad.buttons.flatMap((button, i) => (button.pressed || button.value > 0 ? [i] : []));
    const axes = Array.from(pad.axes, (axis) => axis.toFixed(1)).join(" ");
    lines.push(`#${pad.index} ${pad.id} [${pad.mapping || "no mapping"}] buttons ${pad.buttons.length}: ${pressed.join(",") || "-"} axes ${axes}`);
  }
  const inset = getComputedStyle($("inset-probe"));
  const insets = ["Top", "Right", "Bottom", "Left"].map((side) => parseFloat(inset[`padding${side}`])).join(" ");
  lines.unshift(timing.hist ?? "");
  lines.unshift(`${audio.audioStats()} wasm ${Math.round(wasmMemoryBytes() / 1048576)} MB`);
  lines.unshift(timing.rust);
  lines.unshift(timing.text);
  const ui = $("ui");
  lines.unshift(`viewport ${innerWidth}x${innerHeight} ui ${ui.clientWidth}x${ui.clientHeight} @${devicePixelRatio} insets ${insets}`);
  const text = lines.join("\n");
  const state = $("pad-state");
  if (state.textContent !== text) state.textContent = text;
}

function frame(time) {
  if (stopped) return;
  try {
    runFrame(time);
  } catch (error) {
    stopped = true;
    showStop(error?.stack ?? String(error));
    return;
  }
  requestAnimationFrame(frame);
}

function runFrame(time) {
  const start = performance.now();
  if (debug) showPadState();
  if (classicView) {
    pollGamepads(time);
    if (game.frame(time)) classic.draw();
    classic.frame();
  } else {
    host.pollGamepads(time);
    timed("draw", () => host.frame(time));
  }
  audio.loadSoundFont(game);
  serveWorldFiles(game, $("world-file"));
  timed("audio", () => audio.playAudio(game, time));
  saveProfile();
  if (!bench) keepWorld(game, time);
  for (const line of game.take_log()) log(line);
  if (debug) countFrame(time, start);
  bench?.frame(time, performance.now() - start, game.ui_frame_parts());
  if (fpsChart && lastFrame > 0) fpsChart.frame(time, time - lastFrame);
  lastFrame = time;
}

function saveProfile() {
  const changes = game.profile_changes();
  if (changes === savedProfileChanges) return;
  localStorage.setItem(PROFILE_KEY, game.profile_text());
  savedProfileChanges = changes;
}
