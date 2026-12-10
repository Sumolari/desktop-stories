// The sound plays on the clock of Web Audio. At each frame the page asks the game for the
// samples until a little after that clock. Browsers start Web Audio only after a key or a
// click on the page.
//
// The SoundFont of the modern synthesizer is not in the WebAssembly file (about 45 MB):
// the page fetches it from pkg/ (`da-web` puts it there) when the game first wants it.

import { WebGame } from "../pkg/da_web.js";
import { fetchBytes } from "./files.js";

const AUDIO_AHEAD_SECONDS = 0.1;
let audio = null;
let master = null;
let muted = false;
let audioTime = 0;
let lastFrameTime = null;

let soundFont = "none";
const soundFontListeners = new Set();
let soundFontText = "";

export function startAudio() {
  if (!audio) {
    audio = new AudioContext();
    master = audio.createGain();
    master.gain.value = muted ? 0 : 1;
    master.connect(audio.destination);
  }
  if (audio.state === "suspended") audio.resume();
}

/** The mute of the page (the sound button of the new UI). The volumes of the game stay. */
export function setMuted(on) {
  muted = on;
  if (master) master.gain.value = on ? 0 : 1;
}

export const isMuted = () => muted;

export function playAudio(game, time) {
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
  source.connect(master);
  source.start(audioTime);
  audioTime += count / rate;
}

/** Calls `listener` with the text about the SoundFont load ("" when there is nothing to say),
 * now and at each change. Returns a function that stops the calls. */
export function onSoundFontNote(listener) {
  soundFontListeners.add(listener);
  listener(soundFontText);
  return () => soundFontListeners.delete(listener);
}

function note(text) {
  soundFontText = text;
  for (const listener of soundFontListeners) listener(text);
}

/** After a failed load, a new choice of the synthesizer lets the page try again. */
export function retrySoundFont() {
  if (soundFont === "failed") soundFont = "none";
}

export function loadSoundFont(game) {
  if (soundFont !== "none" || !game.sound_font_wanted()) return;
  soundFont = "loading";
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
