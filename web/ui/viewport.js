// Reads what computeLayout needs from the browser: the viewport in CSS px, the device pixel
// ratio, the safe-area insets and a first guess of the input. It also tells when one of them
// changes: a resize, a turn of the device, or a new DPR (browser zoom, or the window moves to
// another screen).

/**
 * The safe-area insets in CSS px. `probe` is an element with
 * `padding: env(safe-area-inset-top) env(safe-area-inset-right) …` (class `safe-probe` in
 * style.css); the browser computes `env()` only in CSS, so the page reads the padding.
 */
export function readSafeArea(probe) {
  const style = getComputedStyle(probe);
  const side = (name) => parseFloat(style.getPropertyValue(`padding-${name}`)) || 0;
  return { top: side("top"), right: side("right"), bottom: side("bottom"), left: side("left") };
}

export function readViewport(probe) {
  return {
    width: document.documentElement.clientWidth,
    height: document.documentElement.clientHeight,
    dpr: window.devicePixelRatio || 1,
    safeArea: readSafeArea(probe),
  };
}

/** A first guess of the input before the player uses one: touch when the only pointer is
 * coarse (a finger), else keyboard. The input module tells the shell the real input later. */
export function guessInput() {
  const coarse = matchMedia("(pointer: coarse)").matches;
  const fine = matchMedia("(any-pointer: fine)").matches;
  return coarse && !fine ? "touch" : "keyboard";
}

/**
 * Calls `onChange` once per animation frame after the viewport, the DPR or the safe area
 * changes. The DPR query matches only one value, so the page makes a new query after each
 * change. Returns a function that stops the calls.
 */
export function watchViewport(onChange) {
  let pending = 0;
  let query = null;
  const schedule = () => {
    if (!pending) {
      pending = requestAnimationFrame(() => {
        pending = 0;
        onChange();
      });
    }
  };
  const watchDpr = () => {
    query?.removeEventListener("change", onDprChange);
    query = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    query.addEventListener("change", onDprChange);
  };
  function onDprChange() {
    watchDpr();
    schedule();
  }
  watchDpr();
  window.addEventListener("resize", schedule);
  window.visualViewport?.addEventListener("resize", schedule);
  return () => {
    query?.removeEventListener("change", onDprChange);
    window.removeEventListener("resize", schedule);
    window.visualViewport?.removeEventListener("resize", schedule);
    cancelAnimationFrame(pending);
  };
}
