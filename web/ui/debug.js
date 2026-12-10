// Debug mode: the one flag of the page. It is off by default; `?debug` in the address turns
// it on. Later a switch in Settings calls `setDebug`. All debug tools of the page read this
// flag and listen for its changes.

const listeners = new Set();
let on = false;

/** Whether the address turns debug mode on. `search` is the query part, as `location.search`. */
export function debugInAddress(search) {
  return new URLSearchParams(search).has("debug");
}

export const isDebug = () => on;

export function setDebug(value) {
  if (value === on) return;
  on = value;
  for (const listener of listeners) listener(on);
}

/** Calls `listener` with the flag now and at each change. Returns a function that stops the
 * calls. */
export function onDebugChange(listener) {
  listeners.add(listener);
  listener(on);
  return () => listeners.delete(listener);
}

if (typeof location !== "undefined") on = debugInAddress(location.search);
