// The stack of full screens of the new UI (journal, map, options, help, dialogs). Only
// this module tells the core that a screen is open, so the game pauses while at least
// one screen shows, and goes on when the last one closes.

/** The screens that pause the game through the journal flag of the core. */
const JOURNAL = "journal";

/**
 * Makes the screen stack. `core` is the adapter of core.js. `now` gives the page clock
 * in milliseconds.
 */
export function createScreenStack({ core, now = () => performance.now() }) {
  const screens = new Map();
  const open = [];
  const listeners = new Set();

  function tellCore() {
    core.setJournalOpen(open.includes(JOURNAL));
    core.setOverlayOpen(open.some((name) => name !== JOURNAL), now());
    for (const listener of listeners) listener(top());
  }

  function top() {
    return open.at(-1) ?? null;
  }

  return {
    /**
     * Adds a screen. `screen.show(on, detail)` shows or hides it; `screen.key?(event)`
     * gets the keys while it is on top and returns true when it used the key.
     */
    register(name, screen) {
      screens.set(name, screen);
    },
    /** Opens `name` on top. A screen that is open already moves to the top. */
    open(name, detail) {
      const screen = screens.get(name);
      if (!screen) throw new RangeError(`no screen ${name}`);
      const index = open.indexOf(name);
      if (index >= 0) open.splice(index, 1);
      open.push(name);
      screen.show(true, detail);
      tellCore();
    },
    /** Closes `name`, or the top screen when `name` is not given. */
    close(name = top()) {
      const index = open.indexOf(name);
      if (index < 0) return;
      open.splice(index, 1);
      screens.get(name).show(false);
      tellCore();
    },
    /** Opens `name` when it is closed, else closes it. */
    toggle(name, detail) {
      if (open.includes(name)) this.close(name);
      else this.open(name, detail);
    },
    /** The name of the top screen, or null when no screen is open. */
    top,
    isOpen: (name) => open.includes(name),
    /** Gives a key event to the top screen. True when the screen used it. */
    key(event) {
      const name = top();
      return name ? Boolean(screens.get(name).key?.(event)) : false;
    },
    /** Calls `listener(topName)` after each change. */
    onChange(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
