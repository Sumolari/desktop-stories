// The Options screen (boards DialogsUpper and DialogsDebug): a popup with the tabs Sound,
// Game, Controls and, in debug mode only, Debug. On a small viewport it is a bottom sheet
// (`layout.optionsPopup`, OPTIONS_SHEET_BELOW in layout.js). It is a shell overlay and the
// screen "options" of the screen stack, so the game pauses while it is open.
//
// The shell event "options" (the Options button, and the action "options" of the core: Esc
// with no selected item, the Menu button) opens it, and closes it when it is on top.
// Controls tab: a click on a chord cell waits for a key or a gamepad control, and gives it
// to the action in place of the first chord of that device.

import { chordCaps, escapeHtml, gamepadGlyph } from "../../input/symbols.js";
import { PAD_FAMILIES, gamepadFamily } from "../../input/gamepad-ids.js";
import {
  SPEED,
  actionLabel,
  captureKey,
  conflictsByAction,
  newGamepadControl,
  replaceChord,
  speedShown,
  speedStep,
  speedTick,
  stickSymbol,
} from "./logic.js";

const STYLESHEET = new URL("./options.css", import.meta.url).href;
const NAME = "options";
const TABS = Object.freeze({ SOUND: "Sound", GAME: "Game", CONTROLS: "Controls", DEBUG: "Debug" });

const VOLUME_LABELS = { Overall: "Overall volume" };
/** The toggles of the core that the Game tab shows; all other toggles go to the Debug tab. */
const GAME_TOGGLES = { "smooth-movement": "Smooth movement" };
const DEBUG_TOGGLES = { "frame-stats": "Frame statistics", "windows-95-music": "Windows 95 music" };
const FAMILIES = [
  [PAD_FAMILIES.XBOX, "Xbox"],
  [PAD_FAMILIES.DUALSENSE, "PlayStation 5"],
  [PAD_FAMILIES.DUALSHOCK, "PlayStation 4"],
  [PAD_FAMILIES.NINTENDO, "Nintendo"],
  [PAD_FAMILIES.STEAM_DECK, "Steam Deck"],
  [PAD_FAMILIES.STEAM_CONTROLLER, "Steam Controller"],
  [PAD_FAMILIES.GENERIC, "Generic"],
];
/** The other screens that Options links to (the dialogs of web/ui/screens/dialogs/). */
const LINKS = [
  ["new-game", "New game"],
  ["save-game", "Save…"],
  ["open-game", "Open…"],
  ["help", "Help"],
  ["about", "About"],
];
/**
 * The example worlds of the board DialogsDebug. `tool` is the debug tool of the core that
 * starts the world; the others have no core function yet (fixed seeds and hand-made save
 * files are not in the core).
 */
const EXAMPLE_WORLDS = [
  ["Goal next door", "The goal zone is next to the start zone.", "debug-world"],
  ["Puzzles not solved", "Every puzzle of the story is still open.", null],
  ["No puzzles", "A world with the goal and no puzzle before it.", null],
  ["All puzzles solved", "Every puzzle is done: only the goal is left.", null],
  ["Hero almost dead", "The hero starts with very little health, next to an enemy.", null],
  ["Full inventory", "The hero carries every item that the world uses.", null],
];

function addStylesheet() {
  if (document.querySelector(`link[href="${STYLESHEET}"]`)) return;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = STYLESHEET;
  document.head.append(link);
}

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

const groupLabel = (text) => element("div", "label-caps options-group", text);

/** A switch row (board DialogsUpper `gameSwitches`). */
function switchRow(label, on, onChange, title) {
  const button = element("button", "options-switch");
  button.type = "button";
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", String(on));
  if (title) button.title = title;
  const track = element("span", "options-switch-track");
  track.append(element("span", "options-switch-knob"));
  button.append(element("span", "options-switch-label", label), track);
  button.addEventListener("click", () => {
    const next = button.getAttribute("aria-checked") !== "true";
    button.setAttribute("aria-checked", String(next));
    onChange(next);
  });
  return button;
}

/** A slider row with its value and, if given, the words at both ends. */
function sliderRow({ label, min, max, value, shown, ends, marks, onInput }) {
  const row = element("label", "options-slider");
  const head = element("span", "options-slider-head");
  const output = element("output", "volume-value", shown(value));
  head.append(element("span", "", label), output);
  const input = element("input");
  input.type = "range";
  input.min = String(min);
  input.max = String(max);
  input.step = "1";
  input.value = String(value);
  input.addEventListener("input", () => {
    output.textContent = shown(Number(input.value));
    onInput(Number(input.value));
  });
  row.append(head, input);
  if (marks) {
    const ticks = element("span", "options-marks");
    ticks.setAttribute("aria-hidden", "true");
    for (let i = 0; i < marks; i++) ticks.append(element("i"));
    row.append(ticks);
  }
  if (ends) {
    const words = element("span", "options-ends");
    words.append(element("span", "", ends[0]), element("span", "", ends[1]));
    row.append(words);
  }
  return row;
}

/** A row of choice buttons; `pressed` is the chosen value. */
function choiceGroup(items, pressed, onPick, className = "options-choices") {
  const group = element("div", className);
  for (const [value, label, title] of items) {
    const button = element("button", "options-choice", label);
    button.type = "button";
    button.setAttribute("aria-pressed", String(value === pressed));
    if (title) button.title = title;
    button.addEventListener("click", () => {
      for (const other of group.children) other.setAttribute("aria-pressed", String(other === button));
      onPick(value);
    });
    group.append(button);
  }
  return group;
}

/**
 * The Options overlay part. `classic` is `{ isOn(), set(on) }`: the switch to the classic
 * Windows 3.1 view (debug mode only). `input` is the input layer of ui/input/input.js.
 */
export function createOptions({ classic, input }) {
  let context = null;
  let root = null;
  let popup = null;
  let tabList = null;
  let body = null;
  /** The buttons to the other screens, at the end of each tab (they scroll with it). */
  let links = null;
  let tab = TABS.SOUND;
  let shown = false;
  let family = null;
  let capture = null;
  let message = "";
  let returnFocus = null;
  let pollFrame = 0;
  /** The state of the SoundFont of the modern synthesizer (audio.js), in the Debug tab. */
  const soundFontNote = element("span", "muted-text");

  const keyStyle = () => context.keyStyle;
  const tabNames = () =>
    context.debug.isDebug() ? [TABS.SOUND, TABS.GAME, TABS.CONTROLS, TABS.DEBUG] : [TABS.SOUND, TABS.GAME, TABS.CONTROLS];
  const padFamily = () => family ?? (input?.gamepadId ? gamepadFamily(input.gamepadId) : PAD_FAMILIES.XBOX);

  function build(element_) {
    root = element_;
    root.classList.add("options-overlay");
    root.hidden = true;
    const backdrop = element("div", "options-backdrop");
    backdrop.addEventListener("pointerdown", (event) => {
      if (event.target === backdrop) context.screens.close(NAME);
    });
    popup = element("section", "options-popup panel");
    popup.setAttribute("role", "dialog");
    popup.setAttribute("aria-modal", "true");
    popup.setAttribute("aria-labelledby", "options-title");
    const head = element("div", "options-head");
    const title = element("h2", "title-caps options-title", "Settings");
    title.id = "options-title";
    const close = element("button", "round-button options-close", "✕");
    close.type = "button";
    close.setAttribute("aria-label", "Close settings");
    close.addEventListener("click", () => context.screens.close(NAME));
    head.append(title, close);
    tabList = element("div", "options-tabs");
    tabList.setAttribute("role", "tablist");
    body = element("div", "options-body");
    body.setAttribute("role", "tabpanel");
    links = element("div", "options-links");
    for (const [name, label] of LINKS) {
      const button = element("button", "button options-link", label);
      button.type = "button";
      button.addEventListener("click", () => {
        try {
          context.screens.open(name);
        } catch {
          button.disabled = true;
          button.title = "This screen is not in this build yet";
        }
      });
      links.append(button);
    }
    popup.append(head, tabList, body);
    backdrop.append(popup);
    root.append(backdrop);
  }

  function render() {
    if (!shown) return;
    const names = tabNames();
    if (!names.includes(tab)) tab = TABS.SOUND;
    tabList.replaceChildren(
      ...names.map((name) => {
        const button = element("button", "options-tab", name);
        button.type = "button";
        button.setAttribute("role", "tab");
        button.setAttribute("aria-selected", String(name === tab));
        button.tabIndex = name === tab ? 0 : -1;
        button.addEventListener("click", () => {
          stopCapture();
          tab = name;
          render();
          tabList.querySelector('[aria-selected="true"]')?.focus();
        });
        return button;
      }),
    );
    const panel = { [TABS.SOUND]: soundTab, [TABS.GAME]: gameTab, [TABS.CONTROLS]: controlsTab, [TABS.DEBUG]: debugTab }[tab];
    body.replaceChildren(panel(), links);
    body.dataset.tab = tab.toLowerCase();
  }

  function soundTab() {
    const { core } = context;
    const list = element("div", "options-list");
    for (const name of core.volumeNames()) {
      list.append(
        sliderRow({
          label: VOLUME_LABELS[name] ?? name,
          min: 0,
          max: core.maxVolume(),
          value: core.volume(name),
          shown: String,
          onInput: (value) => core.setVolume(name, value),
        }),
      );
    }
    return list;
  }

  function gameTab() {
    const { core, debug } = context;
    const list = element("div", "options-list");
    const difficulty = core.difficulty();
    if (difficulty !== null) {
      list.append(
        sliderRow({
          label: "Combat difficulty",
          min: 1,
          max: 100,
          value: difficulty,
          shown: String,
          ends: ["Easy", "Hard"],
          onInput: (value) => core.setDifficulty(value),
        }),
      );
    }
    const tick = core.tickLength();
    if (tick !== null) {
      list.append(
        sliderRow({
          label: "Game speed",
          min: 0,
          max: SPEED.steps - 1,
          value: speedStep(tick),
          shown: (step) => String(speedShown(step)),
          ends: ["Slow", "Fast"],
          marks: SPEED.steps,
          onInput: (step) => core.setTickLength(speedTick(step)),
        }),
      );
    }
    const toggles = core.toggleNames().filter((name) => name in GAME_TOGGLES);
    if (toggles.length) {
      list.append(groupLabel("Changes that are not in the original game"));
      for (const name of toggles) {
        list.append(
          switchRow(GAME_TOGGLES[name], core.toggleOn(name), (on) => core.setToggle(name, on), core.toggleDescription(name)),
        );
      }
    }
    list.append(groupLabel("Debug"));
    list.append(
      switchRow("Debug mode: show the world and zone numbers", debug.isDebug(), (on) => debug.setDebug(on)),
    );
    return list;
  }

  function chordCell(binding, device, conflicts) {
    const chords = binding[device];
    const button = element("button", "options-bind");
    button.type = "button";
    const waiting = capture?.action === binding.action && capture.device === device;
    const what = actionLabel(binding.description);
    if (waiting) {
      button.classList.add("is-waiting");
      button.append(element("span", "options-wait", device === "keyboard" ? "Press a key" : "Press a button"));
    } else if (chords.length === 0) {
      button.append(element("span", "options-none", "—"));
    } else {
      const html = chords
        .map((chord) =>
          device === "keyboard" ? chordCaps(chord.caps) : (gamepadGlyph(chord.symbol, padFamily(), 22) ?? escapeHtml(chord.caps.join(" "))),
        )
        .join('<span class="options-or">/</span>');
      button.insertAdjacentHTML("beforeend", html);
    }
    const names = chords.map((chord) => chord.caps.join(" ")).join(" or ") || "none";
    button.setAttribute("aria-label", `${what}, ${device}: ${names}. Change`);
    if (conflicts) button.classList.add("has-conflict");
    button.addEventListener("click", () => {
      if (waiting) stopCapture();
      else startCapture(binding.action, device);
      render();
    });
    return button;
  }

  function controlsTab() {
    const { core } = context;
    const list = element("div", "options-controls");
    const symbols = element("div", "options-symbols");
    const symbolsHead = element("div", "options-row-head");
    const connected = [...(navigator.getGamepads?.() ?? [])].find((pad) => pad?.mapping === "standard");
    const note = connected
      ? `Connected: ${FAMILIES.find(([value]) => value === gamepadFamily(connected.id))?.[1] ?? "unknown gamepad"}`
      : "No gamepad found";
    symbolsHead.append(groupLabel("Button symbols"), element("span", "muted-text", note));
    const families = choiceGroup(FAMILIES, padFamily(), (value) => {
      family = value;
      render();
    }, "options-choices options-families");
    families.setAttribute("role", "group");
    families.setAttribute("aria-label", "Button symbols");
    symbols.append(symbolsHead, families);

    const table = core.bindingTable(keyStyle());
    const conflicts = conflictsByAction(core.bindingConflicts(keyStyle()));
    const conflictChords = new Set(core.bindingConflicts(keyStyle()).map((conflict) => conflict.chord.symbol));
    const grid = element("div", "options-grid");
    const header = element("div", "options-grid-row options-grid-head label-caps");
    header.append(element("span", "", "Action"), element("span", "", "Keyboard"), element("span", "", "Gamepad"), element("span"));
    grid.append(header);
    for (const binding of table) {
      const row = element("div", "options-grid-row");
      const name = element("span", "options-action");
      name.append(element("span", "", actionLabel(binding.description)));
      const others = conflicts.get(binding.action);
      if (others) {
        const labels = [...others].map((action) => actionLabel(table.find((b) => b.action === action)?.description ?? action));
        name.append(element("span", "options-conflict", `Same control as: ${labels.join(", ")}`));
      }
      const hasConflict = (device) => binding[device].some((chord) => conflictChords.has(chord.symbol));
      const reset = element("button", "options-reset", "↺");
      reset.type = "button";
      reset.title = "Reset this action";
      reset.setAttribute("aria-label", `${actionLabel(binding.description)}: reset`);
      reset.hidden = binding.isDefault;
      reset.addEventListener("click", () => {
        stopCapture();
        core.resetBinding(binding.action);
        render();
      });
      row.append(name, chordCell(binding, "keyboard", hasConflict("keyboard")), chordCell(binding, "gamepad", hasConflict("gamepad")), reset);
      grid.append(row);
    }
    if (table.length === 0) grid.append(element("p", "muted-text", "This build has no key bindings."));

    const foot = element("div", "options-row-head options-foot");
    const hint = element("span", "muted-text", message || "Click a key or a button to change it. Esc stops the wait.");
    const resetAll = element("button", "button options-reset-all", "Reset all");
    resetAll.type = "button";
    resetAll.addEventListener("click", () => {
      stopCapture();
      core.resetBindings();
      render();
    });
    foot.append(hint, resetAll);
    list.append(symbols, grid, foot);
    return list;
  }

  function debugTab() {
    const { core, audio } = context;
    const list = element("div", "options-list");
    list.append(
      element(
        "p",
        "options-debug-note",
        "Debug mode is on. Players never see this tab. To turn debug mode on: on the desktop, start the game with a command line flag; on a phone or tablet, shake the device 3 times; on the web, add ?debug to the page address.",
      ),
    );
    list.append(groupLabel("Music synthesizer"));
    const synths = core.synthesizerNames().map((name) => [name, name]);
    const note = soundFontNote;
    list.append(
      choiceGroup(synths, core.synthesizer(), (name) => {
        audio.retrySoundFont();
        core.setSynthesizer(name);
      }, "options-choices options-two"),
      note,
    );
    for (const name of core.toggleNames().filter((name) => !(name in GAME_TOGGLES))) {
      list.append(
        switchRow(DEBUG_TOGGLES[name] ?? name, core.toggleOn(name), (on) => core.setToggle(name, on), core.toggleDescription(name)),
      );
    }
    if (classic) {
      list.append(
        switchRow("Classic Windows 3.1 window", classic.isOn(), (on) => {
          context.screens.close(NAME);
          classic.set(on);
        }),
      );
    }
    const tools = core.debugTools();
    const toolNames = new Set(tools.map((tool) => tool.name));
    list.append(groupLabel("Example worlds"));
    const examples = element("div", "options-choices options-two");
    for (const [label, note_, tool] of EXAMPLE_WORLDS) {
      const button = element("button", "options-choice", label);
      button.type = "button";
      const ready = tool && toolNames.has(tool);
      button.disabled = !ready;
      button.title = ready ? note_ : `${note_} Not in the core yet.`;
      button.addEventListener("click", () => {
        core.debugAction(tool, performance.now());
        context.screens.close(NAME);
      });
      examples.append(button);
    }
    list.append(examples);
    list.append(groupLabel("Debug tools"));
    const actions = element("div", "options-tools");
    for (const { name, description } of tools.filter((tool) => !tool.name.startsWith("toggle-"))) {
      const button = element("button", "button options-tool", name);
      button.type = "button";
      button.title = description;
      button.addEventListener("click", () => core.debugAction(name, performance.now()));
      actions.append(button);
    }
    list.append(actions);
    return list;
  }

  // Capture of a key or a gamepad control (Controls tab).

  function startCapture(action, device) {
    stopCapture();
    message = "";
    capture = { action, device, held: null, pads: snapshotPads() };
    if (device === "gamepad") pollFrame = requestAnimationFrame(pollPads);
  }

  function stopCapture() {
    capture = null;
    cancelAnimationFrame(pollFrame);
  }

  function give(symbol) {
    const { core } = context;
    const binding = core.bindingTable(keyStyle()).find((b) => b.action === capture.action);
    if (!binding) return;
    const device = capture.device;
    const done = core.setBinding(binding.action, replaceChord([...binding.keyboard, ...binding.gamepad], device, symbol));
    message = done ? "" : "The game cannot use this control.";
    stopCapture();
    render();
  }

  function snapshotPads() {
    const pads = new Map();
    for (const pad of navigator.getGamepads?.() ?? []) {
      if (pad?.mapping === "standard") pads.set(pad.index, padState(pad));
    }
    return pads;
  }

  const padState = (pad) => ({ buttons: pad.buttons.map((button) => button.pressed), axes: [...pad.axes] });

  function pollPads() {
    if (capture?.device !== "gamepad") return;
    for (const pad of navigator.getGamepads?.() ?? []) {
      if (pad?.mapping !== "standard") continue;
      const now = padState(pad);
      const before = capture.pads.get(pad.index) ?? { buttons: [], axes: [] };
      capture.pads.set(pad.index, now);
      const control = newGamepadControl(before, now);
      if (!control) continue;
      const symbol = "button" in control ? context.core.gamepadChord(control.button, pad.id)?.symbol : stickSymbol(control);
      if (symbol) {
        give(symbol);
        return;
      }
    }
    pollFrame = requestAnimationFrame(pollPads);
  }

  function keyCapture(event) {
    const step = captureKey(capture.held, event);
    capture.held = step.held;
    if (!step.result) return;
    if (step.result === "cancel") {
      stopCapture();
      render();
      return;
    }
    const { code, ctrl, shift } = step.result;
    const chord = context.core.keyChord(code, ctrl, shift, keyStyle());
    if (chord) {
      give(chord.symbol);
    } else {
      message = "The game cannot use this key. Press another key.";
      render();
    }
  }

  // A Shift or Ctrl key alone is a chord only at its release, which the screen stack does
  // not give (it gives only key downs).
  const onKeyUp = (event) => {
    if (shown && capture?.device === "keyboard") keyCapture(event);
  };

  /** Keeps the focus in the popup: Tab and Shift+Tab go around. */
  function trapTab(event) {
    const items = [...popup.querySelectorAll("button:not([disabled]), input, select")].filter(
      (item) => item.offsetParent !== null && item.tabIndex >= 0,
    );
    if (!items.length) return;
    const first = items[0];
    const last = items.at(-1);
    if (event.shiftKey && document.activeElement === first) {
      last.focus();
      event.preventDefault();
    } else if (!event.shiftKey && document.activeElement === last) {
      first.focus();
      event.preventDefault();
    } else if (!popup.contains(document.activeElement)) {
      first.focus();
      event.preventDefault();
    }
  }

  /** Whether the key event is a chord of the action "options" (the player can change it). */
  function isOptionsKey(event) {
    const chord = context.core.keyChord(event.code, event.ctrlKey, event.shiftKey, keyStyle());
    if (!chord) return false;
    const binding = context.core.bindingTable(keyStyle()).find((b) => b.action === NAME);
    return Boolean(binding?.keyboard.some((other) => other.symbol === chord.symbol));
  }

  const screen = {
    show(on) {
      shown = on;
      root.hidden = !on;
      if (on) {
        returnFocus = document.activeElement;
        render();
        tabList.querySelector('[aria-selected="true"]')?.focus();
      } else {
        stopCapture();
        message = "";
        if (returnFocus?.isConnected) returnFocus.focus();
        returnFocus = null;
      }
    },
    /** Takes all key downs while Options is on top, so that the game gets none. */
    key(event) {
      if (capture?.device === "keyboard") {
        event.preventDefault();
        keyCapture(event);
        return true;
      }
      if (event.code === "Escape" && capture) {
        stopCapture();
        render();
        return true;
      }
      if (event.code === "Escape" || (!event.repeat && isOptionsKey(event))) {
        event.preventDefault();
        context.screens.close(NAME);
        return true;
      }
      if (event.code === "Tab") trapTab(event);
      return true;
    },
  };

  return {
    mount(element_, shellContext) {
      context = shellContext;
      addStylesheet();
      build(element_);
      context.screens.register(NAME, screen);
      context.on("options", () => {
        if (capture) return;
        if (context.screens.top() === NAME) context.screens.close(NAME);
        else context.screens.open(NAME);
      });
      context.debug.onDebugChange(() => render());
      context.audio.onSoundFontNote?.((text) => {
        soundFontNote.textContent = text;
      });
      window.addEventListener("keyup", onKeyUp);
    },
    /** True while the Controls tab waits for a gamepad control: then the game must not get
     * the gamepad, so that the press does not also do its action. */
    get capturingGamepad() {
      return shown && capture?.device === "gamepad";
    },
    layout(rect, layout) {
      if (!root) return;
      root.dataset.popup = layout?.optionsPopup ?? "centered";
      const safe = layout?.safeArea ?? {};
      root.style.setProperty("--options-safe-bottom", `${safe.bottom ?? 0}px`);
      root.style.setProperty("--options-safe-top", `${safe.top ?? 0}px`);
      if (!rect) root.hidden = true;
      else root.hidden = !shown;
    },
  };
}
