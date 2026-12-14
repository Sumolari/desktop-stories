// Keeps the screen on while the game is open, with the Screen Wake Lock API. The browser
// lets the lock go when the page is hidden, so the page asks again when it shows again. A
// browser can refuse the lock before the first press on the page: the page then asks again
// at the next press or key. Browsers with no such API (or pages that are not secure) keep
// the normal screen timeout.

let lock = null;

async function request(log) {
  if (lock || document.hidden || !navigator.wakeLock) return;
  try {
    lock = await navigator.wakeLock.request("screen");
    lock.addEventListener("release", () => {
      lock = null;
    });
  } catch (error) {
    log(`Screen wake lock not given: ${error.message ?? error}`);
  }
}

/** Keeps the screen on from now on; `log(text)` gets the reason of a refusal. */
export function keepScreenOn(log) {
  if (!navigator.wakeLock) {
    log("Screen wake lock: the browser has no such API");
    return;
  }
  const again = () => request(log);
  document.addEventListener("visibilitychange", again);
  document.addEventListener("pointerdown", again);
  document.addEventListener("keydown", again);
  again();
}
