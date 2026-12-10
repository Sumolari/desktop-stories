import { test } from "node:test";
import assert from "node:assert/strict";

import {
  createEndWatch,
  createHelpNavigation,
  dialogKey,
  dialogPlacement,
  endScreen,
  helpParagraphs,
  messageLines,
  messageParagraphs,
  reflowNotices,
  shownWorldSize,
} from "./screens/dialogs/model.js";

test("a dialog of the core loses its line of keys only", () => {
  assert.deepEqual(messageLines(["No es un mundo.", "Aceptar: Enter"]), ["No es un mundo."]);
  assert.deepEqual(messageLines(["¿Seguro?", "Sí: Enter, S o Y   No: N"]), ["¿Seguro?"]);
  assert.deepEqual(messageLines(["Aceptar es un botón."]), ["Aceptar es un botón."]);
  assert.deepEqual(messageLines(null), []);
});

test("the lines that the core wrapped join into one paragraph", () => {
  const question = ["Con este comando perderás el mundo en curso.", "¿Quieres que lo construya?", "Sí: Enter, S o Y   No: N"];
  assert.deepEqual(messageParagraphs(question), ["Con este comando perderás el mundo en curso. ¿Quieres que lo construya?"]);
  const list = ["Uso de la Ayuda", "F1 abre la ayuda.", "Esc cierra la ayuda.", "Aceptar: Enter"];
  assert.deepEqual(messageParagraphs(list), ["Uso de la Ayuda", "F1 abre la ayuda.", "Esc cierra la ayuda."]);
});

test("the end screen opens once for each end, after the last text of the game", () => {
  assert.equal(endScreen("won"), "story-complete");
  assert.equal(endScreen("lost"), "game-over");
  assert.equal(endScreen(null), null);
  const watch = createEndWatch();
  assert.equal(watch.update({ ended: null, dialog: [] }), null);
  assert.equal(watch.update({ ended: "won", text: { text: "Bye" }, dialog: [], score: 183 }), null);
  assert.equal(watch.score, 183);
  assert.equal(watch.update({ ended: "won", text: null, dialog: [] }), "story-complete");
  assert.equal(watch.update({ ended: "won", text: null, dialog: [] }), null);
  assert.equal(watch.score, 183);
  assert.equal(watch.update({ ended: null, dialog: [] }), null);
  assert.equal(watch.score, null);
  assert.equal(watch.update({ ended: "lost", text: null, dialog: ["?"] }), null);
  assert.equal(watch.update({ ended: "lost", text: null, dialog: [] }), "game-over");
});

test("help paragraphs join text, turn tabs into spaces and drop empty paragraphs", () => {
  const span = (kind, text = "", extra = {}) => ({ kind, text, topic: null, picture: null, ...extra });
  const topic = {
    title: "Contents",
    paragraphs: [
      [span("text", "Go"), span("tab"), span("text", "on "), span("link", "Weapons", { topic: 3 })],
      [span("text", "  "), span("line-break")],
      [span("picture", "", { picture: 2 })],
    ],
  };
  assert.deepEqual(helpParagraphs(topic), [
    [span("text", "Go on "), span("link", "Weapons", { topic: 3 })],
    [span("picture", "", { picture: 2 })],
  ]);
  assert.deepEqual(helpParagraphs(null), []);
  const repeated = { title: "El mapa", paragraphs: [[span("text", "El mapa ")], [span("text", "Text")]] };
  assert.deepEqual(helpParagraphs(repeated), [[span("text", "Text")]]);
});

test("help navigation: links, back, previous and next, inside the file", () => {
  const nav = createHelpNavigation(3);
  assert.equal(nav.topic, 0);
  assert.equal(nav.canBack, false);
  assert.equal(nav.step(-1), false);
  assert.equal(nav.go(2), true);
  assert.equal(nav.step(1), false);
  assert.equal(nav.step(-1), true);
  assert.equal(nav.topic, 1);
  assert.equal(nav.back(), true);
  assert.equal(nav.topic, 2);
  assert.equal(nav.back(), true);
  assert.equal(nav.topic, 0);
  assert.equal(nav.back(), false);
  assert.equal(nav.go(7), false);
  nav.go(1);
  nav.reset();
  assert.equal(nav.topic, 0);
  assert.equal(nav.canBack, false);
});

test("dialog keys: Continue is OK, Close is cancel", () => {
  assert.equal(dialogKey({ code: "Enter" }), "ok");
  assert.equal(dialogKey({ code: "KeyE" }), "ok");
  assert.equal(dialogKey({ code: "Escape" }), "close");
  assert.equal(dialogKey({ code: "KeyQ" }), "close");
  assert.equal(dialogKey({ action: "action" }), "ok");
  assert.equal(dialogKey({ action: "close" }), "close");
  assert.equal(dialogKey({ code: "Space" }), null);
});

test("notices wrap inside a paragraph and keep lists and paragraphs", () => {
  const text = "Copyright 2024\nContributors.\n\nRedistribution is\npermitted:\n\n  * Keep the\n    notice.\n1. First";
  assert.equal(reflowNotices(text), "Copyright 2024 Contributors.\n\nRedistribution is permitted:\n\n  * Keep the\n    notice.\n1. First");
});

test("the world size and the placement of a dialog", () => {
  assert.equal(shownWorldSize(7), 3);
  assert.equal(shownWorldSize(0), 2);
  assert.equal(shownWorldSize(1), 1);
  assert.equal(dialogPlacement({ optionsPopup: "sheet" }), "sheet");
  assert.equal(dialogPlacement({ optionsPopup: "centered" }), "popup");
  assert.equal(dialogPlacement(null), "popup");
});
