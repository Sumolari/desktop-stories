// Keeps the screen on while the game is open, with the Screen Wake Lock API. The browser
// lets the lock go when the page is hidden, so the page asks again when it shows again. A
// browser refuses the lock before a user activation of the page, and a finger activates
// the page at its release (pointerup, touchend, click), not at pointerdown (HTML,
// "activation-triggering input event"). The page asks again at each of these events while
// it has no lock. Browsers with no such API (or pages that are not secure) keep the normal
// screen timeout.

let lock = null;
let state = "not asked";

async function request(log) {
  if (lock || document.hidden || !navigator.wakeLock) return;
  try {
    lock = await navigator.wakeLock.request("screen");
    state = "on";
    lock.addEventListener("release", () => {
      lock = null;
      state = "released";
    });
  } catch (error) {
    state = `refused: ${error.message ?? error}`;
    log(`Screen wake lock not given: ${error.message ?? error}`);
  }
}

/** Keeps the screen on from now on; `log(text)` gets the reason of a refusal. */
export function keepScreenOn(log) {
  if (!navigator.wakeLock) {
    state = "the browser has no such API";
    log("Screen wake lock: the browser has no such API");
    return;
  }
  const again = () => request(log);
  document.addEventListener("visibilitychange", again);
  for (const name of ["pointerdown", "pointerup", "touchend", "click", "keydown"]) {
    document.addEventListener(name, again, { capture: true, passive: true });
  }
  again();
}

/** The state of the lock, for the metrics: "on", "refused: …", "released" and so on. */
export function screenLockState() {
  return state;
}
