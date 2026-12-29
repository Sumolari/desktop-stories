// The host of the Rust UI (section 8.1 of the plan): one canvas, drawn by Rust with the GPU
// (a wgpu surface: WebGPU, else WebGL2) or with the CPU (putImageData of the changed rects
// into a 2D canvas). This file reads the viewport (size, DPR, safe-area insets), gives the
// input to Rust, runs a frame in each requestAnimationFrame, shows the cursor and serves the
// requests of the UI. `crates/da-web/src/ui.rs` tells the order of the calls.
//
// Positions go to Rust in CSS px of the canvas; Rust multiplies them by the DPR.

import { WebGame } from "./wasm.js";
import { downloadFile } from "./files.js";
import { onSoundFontNote, retrySoundFont, setMuted, startAudio } from "./audio.js";
import { createA11yMirror } from "./a11y-mirror.js";
import { serveSaveRequest, writtenDate } from "./saves-store.js";
import { forgetLastAutosave, keepLastAutosave } from "./autosave.js";

/**
 * Makes the host in `container` (an element that fills the window), with the hidden input
 * for world files `fileInput`. `forceCpu` (`?cpu`) skips the GPU. `onChangeFiles()` runs when
 * the player wants to give other game files, `onPlayGame(request)` or `onPlaySave(request)` when the
 * player starts a world or a save of the other game, and `onReadOtherSaves()` when Load game shows
 * saves of the other game. `log` gets lines for the log. Gives the host after the choice of the
 * renderer.
 */
export async function createUiHost(game, { container, a11yLayer, fileInput, forceCpu, onChangeFiles, onPlayGame, onPlaySave, onReadOtherSaves, log }) {
  let canvas = null;
  let context = null;
  let touch = false;
  let dpr = window.devicePixelRatio || 1;
  const probe = safeAreaProbe();
  const mirror = createA11yMirror(a11yLayer, (id, action, value) => {
    game.ui_a11y_action(id, action, value, performance.now());
    frameNow();
  });

  function newCanvas() {
    canvas?.remove();
    canvas = document.createElement("canvas");
    canvas.setAttribute("aria-hidden", "true");
    container.prepend(canvas);
    return canvas;
  }

  function viewportSize() {
    return [container.clientWidth, container.clientHeight];
  }

  let choice;
  // Why a renderer was not used, for the metrics of a phone run (no console there).
  const gpuNotes = window.isSecureContext ? [] : ["not a secure context: no WebGPU"];
  const [width, height] = viewportSize();
  if (!forceCpu) {
    for (const webgpu of [true, false]) {
      try {
        const gpu = await WebGame.connect_gpu(
          newCanvas(),
          webgpu,
          Math.round(width * dpr),
          Math.round(height * dpr),
        );
        choice = gpu.choice();
        game.ui_use_gpu(gpu);
        break;
      } catch (error) {
        const note = `${webgpu ? "WebGPU" : "WebGL2"} not used: ${error.message ?? error}`;
        gpuNotes.push(note);
        log(`UI: ${note}`);
      }
    }
  }
  if (!choice) {
    // A canvas keeps the first context kind: the 2D context needs a new canvas.
    context = newCanvas().getContext("2d");
    game.ui_use_cpu(forceCpu ? "forced (?cpu)" : "no usable GPU");
  }
  log(`UI: ${game.ui_renderer()}`);

  function setViewport() {
    dpr = window.devicePixelRatio || 1;
    const [w, h] = viewportSize();
    const style = getComputedStyle(probe);
    const inset = (name) => parseFloat(style[name]) || 0;
    // The part of the canvas under the browser toolbar (iOS Safari) is a bottom inset: the
    // backgrounds go there, the text and the controls do not.
    const underToolbar = Math.max(0, h - window.innerHeight);
    game.ui_set_viewport(
      w,
      h,
      dpr,
      inset("paddingTop"),
      inset("paddingRight"),
      Math.max(inset("paddingBottom"), underToolbar),
      inset("paddingLeft"),
      touch,
    );
  }

  // A DPR change (a zoom, or a move to another screen) does not fire `resize` in all
  // browsers: a media query for the current DPR tells it.
  function watchDpr() {
    const query = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    query.addEventListener(
      "change",
      () => {
        setViewport();
        watchDpr();
      },
      { once: true },
    );
  }
  watchDpr();
  new ResizeObserver(setViewport).observe(container);
  // The toolbar can change the visible height and not the size of the container.
  window.addEventListener("resize", setViewport);
  setViewport();
  mirror.apply(game.ui_a11y_full());

  function setTouch(on) {
    if (touch === on) return;
    touch = on;
    setViewport();
  }

  // The CSS size is the scene size × scale / DPR: at scale 1, one pixel of the scene is one
  // device pixel. The 2D canvas has the scene size and the browser scales it; the wgpu
  // surface has the scaled size and sets the backing store itself (`Surface::configure`).
  function sizeCanvas() {
    const w = game.ui_width();
    const h = game.ui_height();
    if (context && (canvas.width !== w || canvas.height !== h)) {
      canvas.width = w;
      canvas.height = h;
    }
    const scale = game.ui_scale();
    canvas.style.width = `${Math.max(1, Math.round(w * scale)) / dpr}px`;
    canvas.style.height = `${Math.max(1, Math.round(h * scale)) / dpr}px`;
  }

  function copyDirtyRects() {
    const rects = game.ui_dirty();
    for (let i = 0; i < rects.length; i += 4) {
      const [x, y, w, h] = rects.subarray(i, i + 4);
      const pixels = game.ui_pixels(x, y, w, h);
      if (pixels.length) context.putImageData(new ImageData(pixels, w, h), x, y);
    }
  }

  /** The page goes to the background or ends: the browser can stop it now. */
  function leave() {
    game.ui_leave(performance.now());
    serveRequests(true);
  }

  function serveRequests(leaving = false) {
    for (const request of game.ui_take_requests()) {
      if (leaving && request.kind === "keepGame") keepLastAutosave(request, writtenDate(request.name));
      if (serveSaveRequest(game, request, { log, done: frameNow })) {
        request.free();
        continue;
      }
      switch (request.kind) {
        case "openFile":
          fileInput.click();
          break;
        case "changeFiles":
          onChangeFiles();
          break;
        case "playGame":
          onPlayGame({ game: request.name, size: request.size, seed: request.seed });
          break;
        case "playSave":
          onPlaySave({ game: request.game, name: request.name, modified: request.modified });
          break;
        case "readOtherSaves":
          onReadOtherSaves().then(frameNow);
          break;
        case "exportSave":
          downloadFile(request.bytes, request.name);
          break;
        case "openUrl":
          window.open(request.url, "_blank", "noopener");
          break;
        case "fullscreen":
          if (request.on) document.documentElement.requestFullscreen?.().catch(() => {});
          else if (document.fullscreenElement) document.exitFullscreen();
          break;
        case "mute":
          setMuted(request.on);
          break;
        case "retrySoundFont":
          retrySoundFont();
          break;
        case "copyText":
          navigator.clipboard?.writeText(request.text).catch(() => {});
          break;
      }
      request.free();
    }
  }

  // The page color around the canvas: Safari paints its toolbar and the strip under it with
  // it, so an open bottom sheet seems to go to the bottom of the screen.
  let pageColor = "";
  const themeColor = document.querySelector("meta[name=theme-color]");
  const topEdge = document.createElement("div");
  topEdge.style.cssText =
    "position:fixed;left:0;right:0;top:0;height:12px;pointer-events:none;z-index:1";
  topEdge.hidden = true;
  document.body.append(topEdge);
  /** `covered`: the page color under the blur layer of a dialog, with a sheet open. */
  function setPageColor(color, covered) {
    // The top bar: with a sheet open, the dark blur layer is there. Safari takes the bar
    // color from a fixed element at the top edge (at least about 12 px high), else from the
    // page. The strip covers the top of the canvas, which is plain page color only when the
    // phone is upright; in landscape Safari has no top bar.
    const hidden = !covered || innerWidth > innerHeight;
    if (topEdge.hidden !== hidden) topEdge.hidden = hidden;
    if (color === pageColor) return;
    pageColor = color;
    document.documentElement.style.backgroundColor = color;
    document.body.style.backgroundColor = color;
    topEdge.style.background = covered ?? "";
    themeColor?.setAttribute("content", covered ?? color);
  }

  /** One frame of the UI at `time` (the page clock). */
  function frame(time) {
    if (game.ui_frame(time)) {
      sizeCanvas();
      if (context) copyDirtyRects();
    }
    container.style.cursor = game.ui_cursor();
    setPageColor(game.ui_page_color(), game.ui_covered_page_color());
    // The language of the UI, for the screen readers of the accessibility mirror.
    const language = game.ui_language();
    if (document.documentElement.lang !== language) document.documentElement.lang = language;
    serveRequests();
    mirror.apply(game.ui_a11y());
    placePasteField();
  }

  // The Paste menu of a long press (iOS, Android) shows only on an editable element: a
  // transparent text input sits over the seed field of New game. `inputmode=none` keeps
  // the system keyboard away (the game has its own digit pad). The pointer events on it
  // still go to the game, but the page does not stop their default actions there. The
  // text of a paste goes to the game in the paste listener below; the input stays empty.
  const pasteField = document.createElement("input");
  pasteField.type = "text";
  pasteField.inputMode = "none";
  pasteField.autocomplete = "off";
  pasteField.spellcheck = false;
  pasteField.tabIndex = -1;
  pasteField.setAttribute("autocapitalize", "off");
  pasteField.setAttribute("autocorrect", "off");
  pasteField.setAttribute("aria-hidden", "true");
  // Its keys are keys of the game (main.js gives the keys of other inputs to them).
  pasteField.dataset.gameKeys = "";
  pasteField.style.cssText =
    "position:absolute;display:none;box-sizing:border-box;margin:0;padding:0;border:0;" +
    "outline:none;background:transparent;color:transparent;caret-color:transparent;" +
    "font-size:16px;z-index:1;" +
    // The page turns off the callout and the selection; the Paste menu needs both.
    "-webkit-touch-callout:default;-webkit-user-select:text;user-select:text;" +
    "touch-action:manipulation";
  container.append(pasteField);
  pasteField.addEventListener("input", () => {
    pasteField.value = "";
  });

  function placePasteField() {
    const bounds = game.ui_text_field();
    if (bounds.length !== 4) {
      if (pasteField.style.display !== "none") {
        pasteField.style.display = "none";
        pasteField.blur();
      }
      return;
    }
    const [x, y, w, h] = bounds;
    Object.assign(pasteField.style, {
      display: "block",
      left: `${x}px`,
      top: `${y}px`,
      width: `${w}px`,
      height: `${h}px`,
    });
  }

  /** A frame inside an input event, so that a request that needs a user gesture (the file
   * box) runs in the same event. The time is now: it is not before the last frame. */
  function frameNow() {
    frame(performance.now());
  }

  // Pointer, touch and pen. The capture keeps the moves and the release of a press that
  // leaves the canvas.
  function pointer(phase, event) {
    const box = container.getBoundingClientRect();
    game.ui_pointer(
      event.pointerId,
      event.pointerType,
      phase,
      event.clientX - box.left,
      event.clientY - box.top,
      event.button,
      event.buttons,
      event.timeStamp,
    );
  }
  container.addEventListener("pointerdown", (event) => {
    if (a11yLayer.contains(event.target)) return;
    startAudio();
    setTouch(event.pointerType === "touch");
    const field = event.target === pasteField;
    if (!field) container.setPointerCapture(event.pointerId);
    pointer("down", event);
    frameNow();
    if (!field) event.preventDefault();
  });
  container.addEventListener("pointermove", (event) => pointer("move", event));
  container.addEventListener("pointerup", (event) => {
    pointer("up", event);
    frameNow();
  });
  container.addEventListener("pointercancel", (event) => pointer("cancel", event));
  // A turn of the phone can end a capture with no pointerup: it ends the press. After a
  // pointerup the press has ended already, and this does nothing.
  container.addEventListener("lostpointercapture", (event) => pointer("cancel", event));
  // A long press of a finger must not start a gesture of the browser (text selection,
  // a callout), which cancels the pointer: the walk pad and Attack are held.
  container.addEventListener(
    "touchstart",
    (event) => {
      if (!a11yLayer.contains(event.target) && event.target !== pasteField) {
        event.preventDefault();
      }
    },
    { passive: false },
  );
  container.addEventListener("pointerleave", (event) => pointer("leave", event));
  container.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const box = container.getBoundingClientRect();
      game.ui_wheel(
        event.clientX - box.left,
        event.clientY - box.top,
        event.deltaX,
        event.deltaY,
        event.deltaMode,
        event.timeStamp,
      );
    },
    { passive: false },
  );
  // The right button puts the selected item back: no menu of the browser.
  container.addEventListener("contextmenu", (event) => {
    if (event.target !== pasteField) event.preventDefault();
  });
  // Ctrl V, ⌘ V, or Paste in the menu of the paste field: the text of the clipboard goes
  // to the seed field while New game is open. The paste event gives the text with no
  // permission request.
  document.addEventListener("paste", (event) => {
    const text = event.clipboardData?.getData("text");
    if (!text) return;
    event.preventDefault();
    game.ui_text_entered(text);
    frameNow();
  });

  // The Debug tab of Options shows the state of the SoundFont load.
  onSoundFontNote((state, error) => game.ui_set_sound_font_state(state, error));

  return {
    choice: game.ui_renderer(),
    gpuNotes,
    frame,
    /** A key event of the window. Gives whether the page must not do its default action. */
    key(event, down) {
      setTouch(false);
      game.ui_key(
        event.code,
        event.key,
        down,
        event.repeat,
        event.shiftKey,
        event.ctrlKey,
        event.altKey,
        event.metaKey,
        event.timeStamp,
      );
      if (down) frameNow();
      return !browserKey(event);
    },
    /** Polls the gamepads with the standard mapping (one poll for each frame). */
    pollGamepads(time) {
      for (const pad of navigator.getGamepads()) {
        if (pad?.mapping !== "standard") continue;
        const buttons = Float32Array.from(pad.buttons, (button) => button.value);
        game.ui_gamepad(pad.index, pad.id, buttons, Float32Array.from(pad.axes), time);
      }
    },
    leave,
    back: forgetLastAutosave,
    gamepadRemoved(index) {
      game.ui_gamepad_removed(index, performance.now());
    },
    focus(active) {
      game.ui_focus(active, performance.now());
    },
  };
}

/** Keys that stay with the browser: the Command (Meta) shortcuts, reload, full screen and the
 * developer tools. Not Tab: the game moves its focus, and the browser would move it again. */
function browserKey(event) {
  if (event.metaKey) return true;
  // Ctrl V must keep its default action: the paste event.
  if (event.ctrlKey && event.code === "KeyV") return true;
  if (["F5", "F11", "F12"].includes(event.code)) return true;
  return event.ctrlKey && event.shiftKey && ["KeyI", "KeyJ"].includes(event.code);
}

/** An element whose padding is the safe-area insets (`env(safe-area-inset-*)`). */
function safeAreaProbe() {
  const probe = document.createElement("div");
  probe.style.cssText =
    "position:fixed;inset:0;visibility:hidden;pointer-events:none;" +
    "padding:env(safe-area-inset-top) env(safe-area-inset-right) " +
    "env(safe-area-inset-bottom) env(safe-area-inset-left)";
  document.body.append(probe);
  return probe;
}
