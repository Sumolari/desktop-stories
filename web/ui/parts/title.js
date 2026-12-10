// The title block: the name of the game and the top bar items (board Main): the sound
// button, the Options button and, in debug mode only, the debug badge. A click on the sound
// button mutes or unmutes; hover or focus opens the volume panel. The synthesizer choice
// shows in the panel only in debug mode.

import { createPausedPill } from "./paused.js";

const SVG = "http://www.w3.org/2000/svg";
const SPEAKER = "M11 5 6 9H2v6h4l5 4V5z";
const WAVES = ["M15.5 8.5a5 5 0 0 1 0 7", "M19 5a10 10 0 0 1 0 14"];
const CROSS = ["M22 9l-6 6M16 9l6 6"];

function icon(paths) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  svg.classList.add("icon");
  for (const d of [SPEAKER, ...paths]) {
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

function volumePanel({ core, audio, debug }) {
  const panel = element("div", "sound-panel panel");
  panel.id = "sound-panel";
  const head = element("div", "sound-panel-head");
  head.append(element("span", "label-caps", "Sound"), element("span", "muted-text", "Click the speaker to mute"));
  panel.append(head);
  for (const name of core.volumeNames()) {
    const label = element("label", "volume");
    const value = element("output", "volume-value", String(core.volume(name)));
    const row = element("span", "volume-row");
    row.append(element("span", "", name), value);
    const slider = element("input");
    slider.type = "range";
    slider.min = "0";
    slider.max = String(core.maxVolume());
    slider.step = "1";
    slider.value = String(core.volume(name));
    slider.addEventListener("input", () => {
      core.setVolume(name, Number(slider.value));
      value.textContent = slider.value;
    });
    label.append(row, slider);
    panel.append(label);
  }
  const synthesizer = element("label", "volume debug-only", "Music synthesizer · debug");
  const list = element("select", "select");
  for (const name of core.synthesizerNames()) list.add(new Option(name, name));
  list.value = core.synthesizer();
  list.addEventListener("change", () => {
    audio.retrySoundFont();
    core.setSynthesizer(list.value);
  });
  const note = element("span", "muted-text");
  audio.onSoundFontNote((text) => {
    note.textContent = text;
  });
  synthesizer.append(list, note);
  panel.append(synthesizer);
  debug.onDebugChange((on) => {
    synthesizer.hidden = !on;
  });
  return panel;
}

export function createTitle() {
  let badge = null;
  const paused = createPausedPill();

  return {
    mount(region, context) {
      const { core, audio, debug, emit } = context;
      region.classList.add("panel", "title-block");
      const name = element("h1", "game-title", "Desktop Adventures");
      const bar = element("div", "top-bar");

      const sound = element("div", "sound");
      const mute = element("button", "round-button");
      mute.setAttribute("aria-controls", "sound-panel");
      const showMute = () => {
        const muted = audio.isMuted();
        const label = muted ? "Unmute the sound" : "Mute the sound";
        mute.replaceChildren(icon(muted ? CROSS : WAVES));
        mute.setAttribute("aria-label", label);
        mute.setAttribute("aria-pressed", String(muted));
        mute.title = label;
        mute.classList.toggle("is-muted", muted);
      };
      mute.addEventListener("click", () => {
        audio.startAudio();
        audio.setMuted(!audio.isMuted());
        showMute();
      });
      showMute();
      const panel = volumePanel(context);
      panel.hidden = true;
      const open = (on) => {
        panel.hidden = !on;
      };
      sound.addEventListener("pointerenter", () => open(true));
      sound.addEventListener("pointerleave", () => open(sound.contains(document.activeElement)));
      sound.addEventListener("focusin", () => open(true));
      sound.addEventListener("focusout", (event) => open(sound.contains(event.relatedTarget)));
      sound.append(mute, panel);

      const options = element("button", "button", "Options");
      options.setAttribute("aria-haspopup", "dialog");
      options.addEventListener("click", () => emit("options"));

      badge = element("div", "debug-badge");
      debug.onDebugChange((on) => {
        badge.hidden = !on;
      });
      bar.append(badge, paused.element, sound, options);
      region.append(name, bar);
    },
    frame({ core, debug }, changed) {
      if (changed && debug.isDebug()) badge.textContent = `Debug · Zone ${core.zone()}`;
      paused.frame(core);
    },
  };
}
