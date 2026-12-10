// The pure parts of the dialogs: no DOM and no core, so that node tests can check them.

/** The screen names. Options opens the first five by these names. */
export const DIALOGS = Object.freeze({
  NEW_GAME: "new-game",
  SAVE_GAME: "save-game",
  OPEN_GAME: "open-game",
  HELP: "help",
  ABOUT: "about",
  STORY_COMPLETE: "story-complete",
  GAME_OVER: "game-over",
  NO_JOURNAL: "no-journal",
  GAME_MESSAGE: "game-message",
});

/** The world sizes of the New game dialog; the core takes 1 (smallest) to 3 (largest). */
export const WORLD_SIZES = Object.freeze([
  { size: 1, name: "Small", note: "Smallest world" },
  { size: 2, name: "Middle", note: "The default" },
  { size: 3, name: "Large", note: "Largest world" },
]);

/** The world size to show as chosen: the profile can hold a size outside 1 to 3. */
export const shownWorldSize = (size) => Math.min(3, Math.max(1, Number(size) || 2));

// The last line of a dialog of the core tells the keys of the classic window, for example
// "Aceptar: Enter" or "Sí: Enter, S o Y   No: N". The new UI shows its own prompts.
const KEY_LINE = /^(Aceptar|Sí|Flechas|Tab): /;

/** The lines of a dialog of the core (`hud().dialog`) without its line of keys. */
export function messageLines(lines) {
  const list = [...(lines ?? [])];
  if (list.length > 0 && KEY_LINE.test(list.at(-1))) list.pop();
  return list;
}

/** The longest line of a dialog of the core (`DIALOG_LINE_LENGTH` in crates/da-frontend). */
const CORE_LINE_LENGTH = 44;

/**
 * The paragraphs of a dialog of the core: the lines that the core wrapped at
 * CORE_LINE_LENGTH join again, so that the text wraps to the width of the dialog. A line
 * that the core did not wrap (the next word fits on it) ends its paragraph.
 */
export function messageParagraphs(lines) {
  const length = (text) => [...text].length;
  const paragraphs = [];
  let previous = "";
  for (const line of messageLines(lines)) {
    const firstWord = line.trim().split(/\s/)[0];
    const wrapped = previous.trim() !== "" && firstWord !== "" && length(previous) + 1 + length(firstWord) > CORE_LINE_LENGTH;
    if (wrapped) paragraphs[paragraphs.length - 1] += ` ${line.trim()}`;
    else paragraphs.push(line);
    previous = line;
  }
  return paragraphs;
}

/** The screen for the end of the game: "won" and "lost" of `hud().ended`. */
export function endScreen(ended) {
  if (ended === "won") return DIALOGS.STORY_COMPLETE;
  if (ended === "lost") return DIALOGS.GAME_OVER;
  return null;
}

/**
 * Tells once for each end of a game which end screen to open. `update(hud)` gives the
 * screen name on the first frame where the game ended and no text or dialog of the game
 * shows; else null. A new game (no end) makes it ready for the next end.
 */
export function createEndWatch() {
  let told = false;
  let score = null;
  return {
    update(hud) {
      const name = endScreen(hud?.ended ?? null);
      if (!name) {
        told = false;
        score = null;
        return null;
      }
      if (hud.score != null) score = hud.score;
      if (told || hud.text || hud.dialog?.length) return null;
      told = true;
      return name;
    },
    /** The last score that the game showed after its end, or null. */
    get score() {
      return score;
    },
  };
}

/**
 * The blocks of a help topic for HTML: an array of paragraphs, each an array of parts
 * `{ kind, text, topic, picture }`. Tabs become a space, empty paragraphs go away, the
 * text parts next to each other join, and a first paragraph that only repeats the title
 * goes away (the page shows the title already).
 */
export function helpParagraphs(topic) {
  const result = [];
  for (const spans of topic?.paragraphs ?? []) {
    const parts = [];
    for (const span of spans) {
      const kind = span.kind === "tab" ? "text" : span.kind;
      const text = span.kind === "tab" ? " " : (span.text ?? "");
      const last = parts.at(-1);
      if (kind === "text" && last?.kind === "text") last.text += text;
      else parts.push({ kind, text, topic: span.topic ?? null, picture: span.picture ?? null });
    }
    const empty = parts.every((part) => (part.kind === "text" || part.kind === "line-break") && part.text.trim() === "");
    if (!empty) result.push(parts);
  }
  const [first] = result;
  const title = topic?.title?.trim();
  if (title && first?.length === 1 && first[0].kind === "text" && first[0].text.trim() === title) result.shift();
  return result;
}

/**
 * The moves in the help: `go(topic)` follows a link (Back comes back), `back()`, and
 * `step(±1)` goes to the previous or next topic of the file. `topic` is the topic that shows.
 */
export function createHelpNavigation(count) {
  let topic = 0;
  const history = [];
  const valid = (index) => Number.isInteger(index) && index >= 0 && index < count;
  return {
    get topic() {
      return topic;
    },
    get canBack() {
      return history.length > 0;
    },
    get count() {
      return count;
    },
    go(index) {
      if (!valid(index) || index === topic) return false;
      history.push(topic);
      topic = index;
      return true;
    },
    back() {
      if (history.length === 0) return false;
      topic = history.pop();
      return true;
    },
    step(delta) {
      return this.go(topic + delta);
    },
    reset() {
      topic = 0;
      history.length = 0;
    },
  };
}

/**
 * What a key does in a dialog: "ok" (Continue), "close", or null. `event` is a key event
 * (its `code`) or an object with the name of a UI action (`action`: "action" or "close"),
 * for example from a gamepad.
 */
export function dialogKey(event) {
  if (event?.action === "action") return "ok";
  if (event?.action === "close") return "close";
  switch (event?.code) {
    case "Enter":
    case "NumpadEnter":
    case "KeyE":
      return "ok";
    case "Escape":
    case "KeyQ":
      return "close";
    default:
      return null;
  }
}

/**
 * The notices with the line ends of the license files removed inside a paragraph, so that
 * the text wraps to the width of the page. A line that starts with a space or a list mark
 * stays on its own line.
 */
export function reflowNotices(text) {
  const lines = String(text ?? "").split("\n");
  const own = (line) => line.trim() === "" || /^(\s|[*•-]\s|\d+\.\s)/.test(line);
  const result = [];
  for (const line of lines) {
    const last = result.length - 1;
    if (last >= 0 && result[last].trim() !== "" && !own(line)) result[last] = `${result[last].trimEnd()} ${line.trim()}`;
    else result.push(line);
  }
  return result.join("\n");
}

/** "sheet" (from the bottom) or "popup" (near the top), as the Options popup of the layout. */
export const dialogPlacement = (layout) => (layout?.optionsPopup === "sheet" ? "sheet" : "popup");
