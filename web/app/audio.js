// The sound plays on the clock of Web Audio. At each frame the page asks the game for the
// samples until a little after that clock. Browsers start Web Audio only after a key or a
// click on the page; iOS Safari only after a finger release (touchend or click), not after
// a finger press. iOS also mutes Web Audio with the silent switch, unless the audio session
// type is "playback" (Audio Session API, Safari only).
//
// The SoundFont of the modern synthesizer is not in the WebAssembly file (about 5 MB):
// the page fetches it from pkg/ (`da-web` puts it there) when the game first wants it.

import { WebGame } from "./wasm.js";
import { fetchBytes } from "./files.js";

const AUDIO_AHEAD_SECONDS = 0.1;
let audio = null;
let master = null;
let muted = false;
// The page with `?muted` (development server only): no sound for the whole run.
let alwaysMuted = false;
const gainValue = () => (muted || alwaysMuted ? 0 : 1);
let audioTime = 0;
let lastFrameTime = null;
let audioRan = false;

let soundFont = "none";
let soundFontLoad = Promise.resolve();
const soundFontListeners = new Set();
let soundFontState = "";
let soundFontError = "";

export function startAudio() {
  if (navigator.audioSession && navigator.audioSession.type !== "playback") {
    navigator.audioSession.type = "playback";
  }
  if (!audio) {
    audio = new AudioContext();
    master = audio.createGain();
    master.gain.value = gainValue();
    master.connect(audio.destination);
  }
  if (audio.state === "suspended") audio.resume();
}

/** The mute of the page (the sound button of the new UI). The volumes of the game stay. */
export function setMuted(on) {
  muted = on;
  if (master) master.gain.value = gainValue();
}

/** Keeps the sound off for the whole run, for tests (`?muted`). The sound setting of the
 * game does not change. */
export function keepMuted() {
  alwaysMuted = true;
  if (master) master.gain.value = gainValue();
}

export const isMuted = () => muted;

export function playAudio(game, time) {
  const rate = WebGame.audio_rate();
  const elapsed = lastFrameTime === null ? 0 : (time - lastFrameTime) / 1000;
  lastFrameTime = time;
  if (audio?.state !== "running") {
    // Before Web Audio first runs, the game sound waits, so the first music starts from its
    // beginning at the first key or click. After that (a hidden tab), the sounds of this
    // time go by unheard.
    if (audioRan) game.mix_audio(Math.min(rate, Math.round(elapsed * rate)));
    return;
  }
  audioRan = true;
  audioTime = Math.max(audioTime, audio.currentTime);
  const count = Math.round((audio.currentTime + AUDIO_AHEAD_SECONDS - audioTime) * rate);
  if (count <= 0) return;
  const buffer = audio.createBuffer(1, count, rate);
  const samples = game.mix_audio(count);
  buffer.copyToChannel(samples, 0);
  const source = audio.createBufferSource();
  source.buffer = buffer;
  source.connect(master);
  source.start(audioTime);
  audioTime += count / rate;
}

/** Calls `listener` with the state of the SoundFont load ("loading", "failed" with the error,
 * or "" when there is nothing to say), now and at each change. Returns a function that stops
 * the calls. */
export function onSoundFontNote(listener) {
  soundFontListeners.add(listener);
  listener(soundFontState, soundFontError);
  return () => soundFontListeners.delete(listener);
}

function note(state, error = "") {
  soundFontState = state;
  soundFontError = error;
  for (const listener of soundFontListeners) listener(state, error);
}

/** After a failed load, a new choice of the synthesizer lets the page try again. */
export function retrySoundFont() {
  if (soundFont === "failed") soundFont = "none";
}

/** Starts the SoundFont load when the game wants it. Gives a promise that ends with the load
 * (also when it fails). */
export function loadSoundFont(game) {
  if (soundFont !== "none" || !game.sound_font_wanted()) return soundFontLoad;
  soundFont = "loading";
  note("loading");
  soundFontLoad = fetchBytes(`pkg/${WebGame.sound_font_file_name()}`)
    .then((bytes) => {
      game.add_sound_font(bytes);
      soundFont = "done";
      note("");
    })
    .catch((error) => {
      soundFont = "failed";
      note("failed", String(error.message ?? error));
    });
  return soundFontLoad;
}
