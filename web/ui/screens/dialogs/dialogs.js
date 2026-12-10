// The dialog screens of the new UI (board DialogsUpper; decisions/bubbles-and-dialogs.md and
// answers-2026-12-10.md items 8, 9, 19, 23, 27, 39): New game, Save this game, Open a game
// file, Story complete, Game over, the "no journal" note, the dialogs of the core
// (`hud().dialog`), Help and About. Each one is a screen of the screen stack, so the game
// pauses while it shows. It is an overlay part of the shell: `frame` opens the end screens
// and the dialogs of the core when the game asks for them.
//
// Continue (E, Enter, gamepad A) is OK; Close (Q, Esc, gamepad B, ✕) is cancel.

import { downloadFile } from "../../../app/files.js";
import { readHud } from "../../parts/hud-state.js";
import { createAbout, createHelp } from "./pages.js";
import { button, closeButton, createFrame, el, menuKeys, showPrompts, titleRow } from "./dom.js";
import { DIALOGS, WORLD_SIZES, createEndWatch, dialogPlacement, messageParagraphs, shownWorldSize } from "./model.js";

export function createDialogs() {
  let context = null;
  let root = null;
  let layout = null;
  const shown = new Map();
  const endWatch = createEndWatch();
  let messageText = null;

  const view = {
    input: () => layout?.input ?? "mouse",
    placement: () => dialogPlacement(layout),
  };

  /** Closes all screens: after a new game or an opened file, the old screens are out of date. */
  function closeAll() {
    while (context.screens.top()) context.screens.close();
  }

  /** Answers the question of the core that a menu command can ask during a game: the
   * dialog of the new UI asked already. */
  function confirmCoreQuestion(time) {
    if (context.core.hud()?.dialog?.length) context.core.answerDialog(true, time);
  }

  function startNewGame(time) {
    closeAll();
    context.core.newWorldCommand(time);
    confirmCoreQuestion(time);
  }

  function replayStory(time) {
    closeAll();
    context.core.replayStoryCommand(time);
    confirmCoreQuestion(time);
  }

  /**
   * Adds a screen with the name `name`. `build(frame)` fills the panel and gives
   * `{ ok(time), show(detail), close(time), refresh(), tick(), key(event), focus }`, all
   * optional but `ok`. `ok` returns false when Continue does nothing on the screen; `tick`
   * runs at each frame while the screen shows; `focus` is the selector of the element that
   * gets the focus first.
   */
  function add(name, label, build, panelClass) {
    let screen = null;
    const frame = createFrame({
      name,
      label,
      panelClass,
      view,
      onKey(kind, event) {
        const time = event.timeStamp ?? performance.now();
        if (kind === "ok") return screen.ok(time) !== false;
        (screen.close ?? (() => context.screens.close(name)))(time);
        return true;
      },
    });
    screen = build(frame);
    root.append(frame.layer);
    const entry = {
      frame,
      tick: () => screen.tick?.(),
      refresh() {
        screen.refresh?.();
        showPrompts(frame.panel, context, view.input());
        frame.layer.dataset.place = view.placement();
        frame.layer.dataset.input = view.input();
      },
    };
    context.screens.register(name, {
      show(on, detail) {
        if (on) {
          screen.show?.(detail);
          shown.set(name, entry);
          frame.show(true, root);
          entry.refresh();
          frame.focusFirst(screen.focus);
        } else {
          shown.delete(name);
          frame.show(false, root);
        }
      },
      key: (event) => Boolean(screen.key?.(event)) || frame.key(event),
    });
  }

  const closeThis = (name) => () => context.screens.close(name);

  function newGame(frame) {
    let size = 2;
    const sizes = el("fieldset", "dlg-fieldset");
    sizes.append(el("legend", "dlg-legend", "World size"));
    const choices = WORLD_SIZES.map((choice) => {
      const node = el("button", "dlg-choice");
      node.type = "button";
      node.setAttribute("role", "radio");
      const dot = el("span", "dlg-radio");
      const words = el("span", "dlg-choice-words");
      words.append(el("span", "dlg-choice-name", choice.name), el("span", "dlg-choice-note", choice.note));
      node.append(dot, words);
      node.addEventListener("click", () => pick(choice.size));
      sizes.append(node);
      return node;
    });
    sizes.setAttribute("role", "radiogroup");
    function pick(value) {
      size = value;
      choices.forEach((node, index) => node.setAttribute("aria-checked", String(WORLD_SIZES[index].size === size)));
    }
    const start = button("primary", "Start new game", (time) => ok(time));
    const cancel = button("secondary", "Cancel", closeThis(DIALOGS.NEW_GAME));
    const actions = el("div", "dlg-actions");
    actions.append(start, cancel);
    const links = el("div", "dlg-links");
    const save = button("link", "Save this game…", () => context.screens.open(DIALOGS.SAVE_GAME));
    const open = button("link", "Open a game file…", () => context.screens.open(DIALOGS.OPEN_GAME));
    links.append(save, open);
    frame.panel.append(
      titleRow("Start a new game?"),
      el("p", "dlg-text", "The game you play now ends. Save it first if you want to play it again later."),
      sizes,
      actions,
      links,
    );
    function ok(time) {
      context.core.setWorldSize(size);
      startNewGame(time);
    }
    return {
      show() {
        pick(shownWorldSize(context.core.worldSize()));
        save.disabled = !context.core.canSaveWorld();
      },
      ok,
      refresh() {
        const keys = ["keyboard", "mouse"].includes(view.input());
        for (const [link, letter] of [
          [save, "G"],
          [open, "A"],
        ]) {
          link.querySelector(".kbd-row")?.remove();
          if (keys) link.append(menuKeys(context.keyStyle, letter));
        }
      },
    };
  }

  function saveGame(frame) {
    const name = el("code", "dlg-file");
    const note = el("p", "dlg-note");
    const save = button("primary", "Save", (time) => ok(time));
    const actions = el("div", "dlg-actions");
    actions.append(save, button("secondary", "Cancel", closeThis(DIALOGS.SAVE_GAME)));
    const where = el("p", "dlg-text");
    where.append("The game goes into the file ", name, " in the downloads of your browser. The original game can open it too.");
    frame.panel.append(titleRow("Save this game"), where, note, actions);
    function update() {
      const can = context.core.canSaveWorld();
      save.disabled = !can;
      note.hidden = can;
      note.textContent =
        "You cannot save now. The game saves only while the hero is alive and plays: not during a text, a zone change or the end of the game. Close this dialog and try again later.";
    }
    function ok(time) {
      if (!context.core.canSaveWorld()) return update();
      context.core.saveWorldCommand(time);
      const bytes = context.core.takeWorldFile();
      if (!bytes) return update();
      downloadFile(bytes, context.core.worldFileName());
      context.screens.close(DIALOGS.SAVE_GAME);
    }
    return {
      show() {
        name.textContent = context.core.worldFileName();
        update();
      },
      tick: update,
      ok,
    };
  }

  function openGame(frame) {
    const input = el("input");
    input.type = "file";
    input.accept = ".wld";
    input.hidden = true;
    input.addEventListener("change", async (event) => {
      const [file] = input.files;
      input.value = "";
      if (!file) return;
      const bytes = new Uint8Array(await file.arrayBuffer());
      closeAll();
      context.core.openWorld(bytes, event.timeStamp);
      worldOpened();
    });
    const choose = button("primary", "Choose a file…", () => ok());
    const actions = el("div", "dlg-actions");
    actions.append(choose, button("secondary", "Cancel", closeThis(DIALOGS.OPEN_GAME)));
    frame.panel.append(
      titleRow("Open a game file"),
      el("p", "dlg-text", "The game you play now ends. Choose a game file (.wld) that this game or the original game saved."),
      actions,
      input,
    );
    // The browser shows the file box only in the event of a click or a key.
    const ok = () => input.click();
    return { ok };
  }

  /** After the core opened a world file: the note when the file has no journal. A file
   * that is not a world gives a dialog of the core in place of the note. */
  function worldOpened() {
    if (context.core.hud()?.dialog?.length) return;
    if (context.core.openedWithoutJournal()) context.screens.open(DIALOGS.NO_JOURNAL);
  }

  function noJournal(frame) {
    const close = closeButton("Close", closeThis(DIALOGS.NO_JOURNAL));
    const actions = el("div", "dlg-actions");
    actions.append(button("primary", "Continue", closeThis(DIALOGS.NO_JOURNAL)));
    frame.panel.append(
      titleRow("No journal in this file", close),
      el(
        "p",
        "dlg-text",
        "The game opened. The file has no journal, because the original game or an older version of this game saved it. The journal starts empty now.",
      ),
      actions,
    );
    return { ok: closeThis(DIALOGS.NO_JOURNAL) };
  }

  function storyComplete(frame) {
    const score = el("span", "dlg-score");
    const scoreBlock = el("div", "dlg-score-block");
    scoreBlock.append(score, el("span", "dlg-score-note", "Score of this game"));
    const actions = el("div", "dlg-actions");
    actions.append(
      button("primary", "New game", (time) => startNewGame(time)),
      button("secondary", "Replay story", (time) => replayStory(time)),
    );
    frame.panel.append(el("div", "dlg-kicker", "Story complete"), el("h2", "dlg-title dlg-title-win", "You did it!"), scoreBlock, actions);
    return {
      show() {
        score.textContent = endWatch.score == null ? "" : String(endWatch.score);
        scoreBlock.hidden = endWatch.score == null;
      },
      ok: startNewGame,
    };
  }

  function gameOver(frame) {
    const actions = el("div", "dlg-actions");
    actions.append(
      button("primary", "Replay story", (time) => replayStory(time)),
      button("secondary", "New game", (time) => startNewGame(time)),
    );
    frame.panel.append(
      el("h2", "dlg-title dlg-title-lost", "The hero is dead"),
      el("p", "dlg-text", "Start a new game, or replay this story: a new world with the same goal."),
      actions,
    );
    return { ok: replayStory };
  }

  function gameMessage(frame) {
    const body = el("div", "dlg-message");
    const close = closeButton("Close", (time) => cancel(time));
    const head = el("div", "dlg-head dlg-head-end");
    head.append(close);
    const actions = el("div", "dlg-actions");
    actions.append(button("primary", "Continue", (time) => ok(time)));
    frame.panel.append(head, body, actions);
    function ok(time) {
      context.core.answerDialog(true, time);
      context.screens.close(DIALOGS.GAME_MESSAGE);
    }
    function cancel(time) {
      context.core.answerDialog(false, time);
      context.screens.close(DIALOGS.GAME_MESSAGE);
    }
    return {
      ok,
      close: cancel,
      refresh() {
        body.replaceChildren(...messageParagraphs(messageText?.split("\n")).map((line) => el("p", "dlg-message-line", line || " ")));
      },
    };
  }

  /** Opens and closes the screens that follow the state of the game. */
  function followGame() {
    const { core, screens } = context;
    const hud = readHud(core);
    if (!hud) return;
    const lines = hud.dialog ?? [];
    const text = lines.join("\n");
    if (lines.length > 0) {
      if (text !== messageText) {
        messageText = text;
        const entry = shown.get(DIALOGS.GAME_MESSAGE);
        if (entry) entry.refresh();
      }
      if (!screens.isOpen(DIALOGS.GAME_MESSAGE)) screens.open(DIALOGS.GAME_MESSAGE);
    } else {
      messageText = null;
      if (screens.isOpen(DIALOGS.GAME_MESSAGE)) screens.close(DIALOGS.GAME_MESSAGE);
    }
    const end = endWatch.update(hud);
    if (end && !screens.isOpen(end)) screens.open(end);
    if (!hud.ended) {
      for (const name of [DIALOGS.STORY_COMPLETE, DIALOGS.GAME_OVER]) if (screens.isOpen(name)) screens.close(name);
    }
    for (const entry of shown.values()) entry.tick();
  }

  return {
    mount(element, shellContext) {
      context = shellContext;
      root = element;
      const style = document.createElement("link");
      style.rel = "stylesheet";
      style.href = new URL("./dialogs.css", import.meta.url).href;
      document.head.append(style);
      root.classList.add("dlg-root");
      add(DIALOGS.NEW_GAME, "New game", newGame);
      add(DIALOGS.SAVE_GAME, "Save this game", saveGame);
      add(DIALOGS.OPEN_GAME, "Open a game file", openGame);
      add(DIALOGS.NO_JOURNAL, "No journal in this file", noJournal);
      add(DIALOGS.STORY_COMPLETE, "Story complete", storyComplete, "dlg-win");
      add(DIALOGS.GAME_OVER, "Game over", gameOver);
      add(DIALOGS.GAME_MESSAGE, "Message of the game", gameMessage, "dlg-narrow");
      add(DIALOGS.HELP, "Help", (frame) => createHelp(frame, { context: () => context, close: closeThis(DIALOGS.HELP) }), "dlg-page");
      add(DIALOGS.ABOUT, "About", (frame) => createAbout(frame, { context: () => context, close: closeThis(DIALOGS.ABOUT) }), "dlg-about");
      // The page opened a world file without this module (the key of "Open a game file").
      context.on("world-opened", worldOpened);
      // Continue and Close of a gamepad come as UI actions of the core.
      context.on("ui-action", (action) => {
        if ((action === "action" || action === "close") && shown.has(context.screens.top())) {
          context.screens.key({ action, timeStamp: performance.now() });
        }
      });
    },
    layout(rect, newLayout) {
      layout = rect ? newLayout : null;
      for (const entry of shown.values()) entry.refresh();
    },
    frame() {
      followGame();
    },
  };
}
