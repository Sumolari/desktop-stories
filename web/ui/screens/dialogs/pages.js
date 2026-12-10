// The two page screens: Help (the topics of DESKADV.HLP as HTML on parchment, answer 19)
// and About (the port, its license, and the notices of the core, answer 23). The notices of
// the core hold the font notices too, so About shows only `core.notices()`.

import { attachScrollBar } from "../../parts/hud-state.js";
import { button, closeButton, el, titleRow } from "./dom.js";
import { createHelpNavigation, helpParagraphs, reflowNotices } from "./model.js";

const SCROLL_STEP = 48;

/** The help screen. `context()` gives the shell context; `close()` closes the screen. */
export function createHelp(frame, { context, close }) {
  let topics = [];
  let nav = createHelpNavigation(0);
  const pictures = new Map();

  const back = button("secondary", "Back", () => go(() => nav.back()));
  const contents = button("secondary", "Contents", () => go(() => nav.go(0)));
  const previous = button("secondary", "◀", () => go(() => nav.step(-1)));
  previous.setAttribute("aria-label", "Previous topic");
  const next = button("secondary", "▶", () => go(() => nav.step(1)));
  next.setAttribute("aria-label", "Next topic");
  const tools = el("div", "help-tools");
  tools.append(back, contents, previous, next);
  const head = titleRow("Help", closeButton("Close help", () => close()));
  head.append(tools);
  head.classList.add("help-head");

  const paper = el("div", "help-paper parchment");
  const scroll = el("div", "help-scroll");
  scroll.tabIndex = 0;
  const article = el("article", "help-topic");
  scroll.append(article);
  paper.append(scroll);
  const bar = attachScrollBar(scroll, paper);
  const note = el("aside", "help-note parchment");
  note.hidden = true;
  note.setAttribute("role", "note");
  paper.append(note);
  frame.panel.append(head, paper);

  function picture(number) {
    if (!pictures.has(number)) {
      const image = context().core.helpPicture(number);
      let url = "";
      if (image) {
        const canvas = document.createElement("canvas");
        canvas.width = image.width;
        canvas.height = image.height;
        canvas.getContext("2d").putImageData(image, 0, 0);
        url = canvas.toDataURL();
      }
      pictures.set(number, url);
    }
    const url = pictures.get(number);
    if (!url) return null;
    const image = el("img", "help-picture");
    image.src = url;
    image.alt = "";
    return image;
  }

  /** The HTML of the paragraphs of `topic`. Links go to their topic; popups show a note. */
  function paragraphs(topic) {
    return helpParagraphs(topic).map((parts) => {
      const node = el("p", "help-paragraph");
      for (const part of parts) {
        if (part.kind === "text") node.append(part.text);
        else if (part.kind === "line-break") node.append(el("br"));
        else if (part.kind === "picture") {
          const image = picture(part.picture);
          if (image) node.append(image);
          if (parts.length === 1) node.classList.add("help-paragraph-picture");
        } else if (part.topic === null) node.append(part.text);
        else {
          const link = el("a", `help-link help-${part.kind}`, part.text);
          link.href = "#";
          link.addEventListener("click", (event) => {
            event.preventDefault();
            if (part.kind === "popup") showNote(part.topic);
            else go(() => nav.go(part.topic));
          });
          node.append(link);
        }
      }
      return node;
    });
  }

  function showNote(index) {
    const topic = topics[index];
    if (!topic) return;
    const closeNote = closeButton("Close the note", () => hideNote());
    note.replaceChildren(closeNote, el("h4", "help-note-title", topic.title), ...paragraphs(topic));
    note.hidden = false;
  }

  function hideNote() {
    if (note.hidden) return false;
    note.hidden = true;
    return true;
  }

  function render() {
    hideNote();
    const topic = topics[nav.topic];
    if (!topic) {
      article.replaceChildren(
        el("h3", "help-title", "No help file"),
        el("p", "help-paragraph", "The page did not get the help file of the game (DESKADV.HLP). Give it with the other game files to read the help here."),
      );
    } else {
      article.replaceChildren(el("h3", "help-title", topic.title), ...paragraphs(topic));
    }
    back.disabled = !nav.canBack;
    contents.disabled = nav.topic === 0;
    previous.disabled = nav.topic <= 0;
    next.disabled = nav.topic >= topics.length - 1;
    scroll.scrollTop = 0;
    requestAnimationFrame(() => bar.update());
  }

  function go(move) {
    if (move()) render();
  }

  return {
    focus: ".help-scroll",
    show() {
      topics = context().core.helpTopics();
      nav = createHelpNavigation(topics.length);
      render();
    },
    ok: () => false,
    close() {
      if (!hideNote()) close();
    },
    key(event) {
      const moves = {
        ArrowLeft: () => go(() => nav.step(-1)),
        ArrowRight: () => go(() => nav.step(1)),
        Backspace: () => go(() => nav.back()),
        Home: () => go(() => nav.go(0)),
        ArrowUp: () => scroll.scrollBy({ top: -SCROLL_STEP }),
        ArrowDown: () => scroll.scrollBy({ top: SCROLL_STEP }),
        PageUp: () => scroll.scrollBy({ top: -scroll.clientHeight * 0.9 }),
        PageDown: () => scroll.scrollBy({ top: scroll.clientHeight * 0.9 }),
      };
      const move = moves[event.code];
      if (!move) return false;
      event.preventDefault?.();
      move();
      return true;
    },
    refresh() {
      requestAnimationFrame(() => bar.update());
    },
  };
}

/** The About screen. */
export function createAbout(frame, { context, close }) {
  const notices = el("pre", "dlg-notices");
  notices.tabIndex = 0;
  const box = el("div", "dlg-notices-box");
  box.append(notices);
  const bar = attachScrollBar(notices, box);

  const summary = el(
    "p",
    "dlg-text",
    "Desktop Adventures is a new program for the 1996 LucasArts game Indiana Jones and His Desktop Adventures. It plays the files of the original game, which you give to it. It includes no file of the original game, and your files stay on your device.",
  );
  const license = el("p", "dlg-text");
  const link = el("a", "dlg-anchor", "GNU General Public License, version 3 or later");
  link.href = "https://www.gnu.org/licenses/gpl-3.0.html";
  link.target = "_blank";
  link.rel = "noopener";
  license.append("License: ", link, ".");
  frame.panel.append(
    titleRow("About", closeButton("Close about", () => close())),
    summary,
    license,
    el("div", "dlg-legend", "Notices"),
    el("p", "dlg-note-plain", "This program uses the data and fonts of these other projects, under their licenses."),
    box,
  );
  return {
    focus: ".dlg-close",
    show() {
      notices.textContent = reflowNotices(context().core.notices());
      notices.scrollTop = 0;
      requestAnimationFrame(() => bar.update());
    },
    ok: () => false,
    refresh() {
      requestAnimationFrame(() => bar.update());
    },
  };
}
