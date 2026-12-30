// Connects the page to the game: file inputs, keys, gamepads, the sound and the frame loop.
// Input events and frames use the same clock (performance.now), so the game applies each
// input at the time when it happened. The game decides what each control means and gives
// the help texts; the page only gives the events.
//
// The page shows the Rust UI (app/ui-host.js): one canvas that Rust draws. `?debug` (for
// example http://localhost:8000/?debug) turns on debug mode, as a debug build of the native
// apps: the Debug tab of Options and the debug overlays that Rust draws (for example the
// frame graph of the Frame statistics toggle).
// It works only with the build of the development server (`da-web serve`,
// `WebGame.debug_allowed()`): the release build has no debug mode. In debug mode the files screen also takes the
// driver files of the Windows synthesizers and a synthesizer choice. `?ask-for-files` (also
// only with the development server) shows the files screen also when the server gives the
// game files. `?muted` (also only with the
// development server, as `--muted` of a debug build of the Mac app) keeps the sound off
// for the whole run, for tests; the sound setting of the game does not change. `?cpu` makes the
// Rust UI draw with the CPU. `?tv` makes the Rust UI act as on tvOS (Siri Remote, layout
// T1) and a gamepad stands in for the remote: A is the press, X is Play/Pause, Start is
// Back, the D-pad and the left stick are the directions. `?tv=touch` is the 1st
// generation remote. `?bench` runs the benchmark (app/bench.js) in place of a game.

import { WebGame, wasmMemoryBytes } from "./app/wasm.js";
import { addFile, loadServedFiles, servedNeededFiles, serveWorldFiles } from "./app/files.js";
import { keepFiles, keepsBothGames, keptFiles, notePlayed, notePlayedGame, otherKeptSet } from "./app/kept-files.js";
import * as audio from "./app/audio.js";
import { utcOffsetMinutes } from "./app/saves-store.js";
import { openSaveNext, startGame, startNewGameNext, startWorldNext } from "./app/autosave.js";
import { createFilesScreen } from "./app/files-screen.js";
import { pageLanguage, text } from "./app/texts.js";
import { createUiHost } from "./app/ui-host.js";
import { createBench, histogram } from "./app/bench.js";
import { createFpsChart } from "./app/fps-chart.js";
import { keepScreenOn, screenLockState } from "./app/wake-lock.js";

const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const debug = params.has("debug") && WebGame.debug_allowed();
const forceCpu = params.has("cpu");
if (params.has("muted") && WebGame.debug_allowed()) audio.keepMuted();
const benchSeconds = params.has("bench") ? Number(params.get("bench")) || 60 : 0;
let bench = null;
let fpsChart = null;
let lastFrame = 0;

/** The log of the game and the page goes to the console of the browser. */
const log = (line) => console.log(line);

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
let host = null;
/** The files screen is open over the game, which waits. */
let changingFiles = false;
// The page keeps DESKADV.INI of the game (options, games won, history of the world
// generator) in the storage of the browser.
const PROFILE_KEY = "DESKADV.INI";
let savedProfileChanges = null;

/** The chosen `File`s with their bytes, each as `{ name, bytes }`. */
async function readFiles({ daw, exe, others }) {
  const read = async (file) => ({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) });
  const [dawFile, exeFile, ...otherFiles] = await Promise.all([daw, exe, ...others].map(read));
  return { daw: dawFile, exe: exeFile, others: otherFiles };
}

/** Starts the page with a set of `readFiles`. */
async function beginWith({ daw, exe, others }) {
  await begin(daw.bytes, exe.bytes);
  const read = others.filter((file) => addFile(game, file.name, file.bytes, log));
  showFiles([daw, exe, ...read].map((file) => file.name));
}

/** Options shows the files of the game. The TV stand-in has no files to change, as tvOS. */
function showFiles(names) {
  if (!params.has("tv")) game.ui_set_game_files(names);
}

/** "Change files…" of the Game files window: the game waits behind the files screen. Play keeps the new
 * files and loads the page again with them; Cancel goes back to the game. */
function changeFiles() {
  if (changingFiles) return;
  changingFiles = true;
  game.release_keyboard(performance.now());
  host.focus(false);
  game.set_minimized(true);
  $("ui").style.visibility = "hidden";
  const screen = createFilesScreen({
    root: $("files"),
    debug,
    onPlay: (files) => playChangedFiles(screen, files),
    onCancel: () => {
      screen.hide();
      document.body.dataset.view = "ui";
      $("ui").style.visibility = "";
      changingFiles = false;
      game.set_minimized(document.hidden);
      host.focus(true);
      requestAnimationFrame(frame);
    },
    language: () => game.ui_language(),
  });
}

/** Keeps the files of the game to play, and those of the other game that came with them. */
async function keepSets(set, other) {
  if (other) await keepFiles(await readFiles(other));
  await keepFiles(set);
  await notePlayed(set);
}

async function playChangedFiles(screen, files) {
  screen.showError(null);
  try {
    const set = await readFiles(files);
    // The game must be able to use the files before they replace the old ones.
    new WebGame(set.daw.bytes, set.exe.bytes, 0).free();
    await keepSets(set, files.other);
  } catch (error) {
    screen.showError(text(screen.language(), "web-files-error", { error: error.message ?? error }));
    return;
  }
  startNewGameNext();
  loadPageAgain();
}

/** The page loads again with the files of the game `name`; `prepare` tells the next start what to
 * play. The autosave of this game stays (`pagehide`). */
async function playOtherGame(name, prepare) {
  try {
    await notePlayedGame(name);
  } catch (error) {
    log(`game files: ${error}`);
    return;
  }
  prepare();
  loadPageAgain();
}

/** Load game shows saves of the game that is not in play: its files tell what is in them. */
async function readOtherSaves() {
  try {
    const set = await otherKeptSet(game.game_name());
    if (set) game.ui_read_other_saves(set.daw.bytes, set.exe.bytes);
  } catch (error) {
    log(`saves: ${error.message ?? error}`);
  }
}

function loadPageAgain() {
  const page = new URL(location.href);
  if (!page.searchParams.has("ask-for-files")) return location.reload();
  page.searchParams.delete("ask-for-files");
  location.replace(page);
}

/** Starts the game with the files that the player gave on the files screen. */
async function play(screen, { daw, exe, others, other, synthesizer }) {
  screen.showError(null);
  try {
    const set = await readFiles({ daw, exe, others });
    await beginWith(set);
    // Without room in the browser, the player gives the files again next time.
    if (!askForFiles) await keepSets(set, other).catch((error) => log(`game files: ${error}`));
    screen.hide();
    if (debug) game.set_synthesizer(synthesizer);
    startProgram();
  } catch (error) {
    game = null;
    host = null;
    document.body.dataset.view = "files";
    $("ui").hidden = true;
    screen.showError(text(screen.language(), "web-files-error", { error: error.message ?? error }));
  }
}

// The files that the player gave in Options come first. `da-web serve` links the game files of
// the computer into game/ when it finds them. Then the page loads them, and the player does not
// choose files.
const askForFiles = params.has("ask-for-files") && WebGame.debug_allowed();
const kept = askForFiles ? null : await keptFiles().catch(() => null);
const served = askForFiles || kept
  ? null
  : await servedNeededFiles();
let startError = null;
try {
  if (kept) {
    await beginWith(kept);
    startProgram();
  } else if (served) {
    await begin(...served.map((file) => file.bytes));
    // The music is made while it plays, so the game starts at once. The SoundFont of the
    // modern synthesizer comes later (see the frame loop): the last synthesizer plays until
    // then, and the music goes on from the same time with the SoundFont.
    loadServedFiles(game, log).then((names) => {
      showFiles([...served.map((file) => file.name), ...names]);
      startProgram();
    });
  }
} catch (error) {
  game = null;
  startError = `The game cannot use the files: ${error.message ?? error}`;
}
if (!game) {
  const screen = createFilesScreen({
    root: $("files"),
    debug,
    onPlay: (files) => play(screen, files),
    language: () => pageLanguage(localStorage.getItem(PROFILE_KEY)),
  });
  if (startError) screen.showError(startError);
}

/** The start of the original: a game in a new world, without a key. The browser plays the
 * sounds only after the first click or key on the page. After a reload, the last game goes
 * on (app/autosave.js). */
async function startProgram() {
  keepScreenOn(log);
  // Without room in the browser, the page has one game.
  keepsBothGames().then((both) => game.ui_set_both_games(both), () => {});
  try {
    if (bench) bench.start();
    else await startGame(game, log);
  } catch (error) {
    showStop(error?.stack ?? String(error));
  }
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
  game = new WebGame(daw, exe, 0);
  addFile(game, game.program_file_name(), exe, log);
  game.load_profile(localStorage.getItem(PROFILE_KEY) ?? "");
  savedProfileChanges = game.profile_changes();
  document.body.dataset.view = "ui";
  game.ui_start(
    platformName(),
    matchMedia("(pointer: coarse)").matches,
    matchMedia("(any-pointer: fine)").matches,
    debug,
  );
  game.ui_set_time_zone(utcOffsetMinutes());
  game.ui_set_system_languages([...navigator.languages]);
  if (params.has("tv")) game.ui_set_tv_stand_in(params.get("tv") || "clickpad");
  $("ui").hidden = false;
  host = await createUiHost(game, {
    container: $("ui"),
    a11yLayer: $("a11y"),
    fileInput: $("world-file"),
    forceCpu,
    onChangeFiles: changeFiles,
    onPlayGame: (world) => playOtherGame(world.game, () => startWorldNext(world)),
    onPlaySave: (save) => playOtherGame(save.game, () => openSaveNext(save)),
    onReadOtherSaves: readOtherSaves,
    log,
  });
  if (benchSeconds > 0) {
    let soundFont = "";
    audio.onSoundFontNote((state, error) => {
      soundFont = [state, error].filter(Boolean).join(": ") || "none or done";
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
  if (bench) {
    $("fps-chart").hidden = false;
    fpsChart = createFpsChart($("fps-chart"));
  }
  requestAnimationFrame(frame);
}

// Any key, press or release on the page lets Web Audio start, also on the buttons around the
// game. iOS Safari starts it only on a release (app/audio.js).
for (const name of ["pointerdown", "pointerup", "touchend", "click", "keydown"]) {
  window.addEventListener(name, () => audio.startAudio(), { capture: true, passive: true });
}

window.addEventListener("keydown", (event) => {
  // The keys of a form input stay with it, except the paste field of the seed (ui-host.js).
  const input = event.target instanceof HTMLInputElement && !("gameKeys" in event.target.dataset);
  if (!host || changingFiles || input || event.target instanceof HTMLSelectElement) return;
  audio.startAudio();
  if (host.key(event, true)) event.preventDefault();
  serveWorldFiles(game);
});

window.addEventListener("keyup", (event) => {
  if (!host || changingFiles) return;
  if (host.key(event, false)) event.preventDefault();
});

$("world-file").addEventListener("change", async (event) => {
  const [file] = event.target.files;
  event.target.value = "";
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  // The Rust UI closes its screens and shows the no-journal note when it must.
  game.ui_open_file(bytes, performance.now());
});

// The languages of the browser can change while the page is open.
window.addEventListener("languagechange", () => game?.ui_set_system_languages([...navigator.languages]));

// The original pauses while its window is not active.
window.addEventListener("blur", () => {
  if (!host || changingFiles) return;
  game.release_keyboard(performance.now());
  host.focus(false);
});
window.addEventListener("focus", () => {
  if (!host || changingFiles) return;
  host.focus(true);
});
// A hidden page is as a minimized window of the original: the sounds wait.
document.addEventListener("visibilitychange", () => {
  if (!game) return;
  game.set_minimized(document.hidden || changingFiles);
  if (document.hidden) host?.leave();
  else host?.back();
});
// Closing the page is the end of the program (the MIDILoad guard of DESKADV.INI).
window.addEventListener("pagehide", () => {
  if (!game) return;
  host?.leave();
  game.exit();
  saveProfile();
});

window.addEventListener("gamepadconnected", (event) => {
  if (!game) return;
  const pad = event.gamepad;
  if (pad.mapping !== "standard") {
    log(`gamepad ${pad.index} not used (the browser gives no standard mapping): ${pad.id}`);
    return;
  }
  log(`gamepad ${pad.index}: ${pad.id}`);
});

window.addEventListener("gamepaddisconnected", (event) => {
  if (!host) return;
  game.gamepad_removed(event.gamepad.index, performance.now());
  host.gamepadRemoved(event.gamepad.index);
  log(`gamepad ${event.gamepad.index} disconnected`);
});

// With ?debug: the mean time in ms of the parts of a frame over the last second, to find
// what makes a slow device slow.
const timing = { frames: 0, since: 0, draw: 0, audio: 0, work: 0, rust: "" };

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
  timing.rust = game.ui_timing();
  timing.histogram = histogram(metrics.intervals);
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
    renderer: host?.choice ?? "",
    gpu_notes: host?.gpuNotes ?? [],
    screen_lock: screenLockState(),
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

function frame(time) {
  if (stopped || changingFiles) return;
  try {
    runFrame(time);
  } catch (error) {
    stopped = true;
    showStop(error?.stack ?? String(error));
    return;
  }
  if (!changingFiles) requestAnimationFrame(frame);
}

function runFrame(time) {
  const start = performance.now();
  host.pollGamepads(time);
  timed("draw", () => host.frame(time));
  audio.loadSoundFont(game);
  serveWorldFiles(game);
  timed("audio", () => audio.playAudio(game, time));
  saveProfile();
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
