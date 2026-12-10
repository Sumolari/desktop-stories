// The speech bubble (decisions/bubbles-and-dialogs.md): the text of the game as torn
// parchment over the play area, with the chevron tip on the anchor pixel of the core. Up to
// 7 lines; a longer text scrolls inside the bubble (wheel, touch, Shift+W/S through the
// core) with a fade at the bottom. One prompt: "Continue", with the symbol of the current
// input. A click on the bubble continues (the action "action"); ✕ closes ("close").
// It is an overlay part (shell.overlay), because it goes over the play area region.

import { gameToStage, placeBubble, scrollFromLines, splitCaps } from "../hud-geometry.js";
import { attachScrollBar, capsElement, promptCaps, readHud } from "./hud-state.js";
import { promptSymbol } from "./prompt-icons.js";

const MAX_LINES = 7;
const LINE_HEIGHT = 1.4;
const CHEVRON = 22;
const TIP_INSET = 22;
const TIP_FROM_LEFT = 52;
const EDGE = 8;
const MAX_WIDTH = 330;
const LARGE_FONT_FROM_VIEW = 500;

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

/** Paragraphs of the text, with the words in capitals highlighted. */
function paragraphs(text) {
  return text
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "")
    .map((line) => {
      const paragraph = element("p");
      for (const part of splitCaps(line)) {
        paragraph.append(part.caps ? element("b", "caps", part.text) : document.createTextNode(part.text));
      }
      return paragraph;
    });
}

export function createBubble() {
  let context = null;
  let bubble = null;
  let paper = null;
  let body = null;
  let fade = null;
  let bar = null;
  let prompt = null;
  let layout = null;
  let shownText = null;
  let shownScroll = null;
  let promptKey = null;
  let placeKey = null;

  function press(action, time) {
    context.core.uiAction(action, true, time);
    context.core.uiAction(action, false, time);
  }

  function showFade() {
    fade.hidden = body.scrollTop + body.clientHeight >= body.scrollHeight - 1;
    bar.update();
  }

  function showPrompt() {
    const input = layout.input;
    if (input === promptKey) return;
    promptKey = input;
    const caps = promptCaps(context.core, context.keyStyle, input, "action");
    const symbol = promptSymbol(input, caps, { capsElement, paper: true });
    prompt.replaceChildren(...[symbol, element("span", "", "Continue")].filter(Boolean));
  }

  function place(text) {
    const { view, play } = layout.rects;
    const key = `${text.anchor_x},${text.anchor_y},${view.x},${view.y},${view.w},${shownText}`;
    if (key === placeKey) return;
    placeKey = key;
    const width = Math.min(MAX_WIDTH, play.w - 2 * EDGE);
    const font = view.w >= LARGE_FONT_FROM_VIEW ? 17 : 15;
    bubble.style.width = `${width}px`;
    bubble.style.fontSize = `${font}px`;
    body.style.maxHeight = `${Math.round(MAX_LINES * LINE_HEIGHT * font)}px`;
    const anchor = gameToStage(text.anchor_x, text.anchor_y, view);
    const bounds = { x: play.x + EDGE, y: Math.max(0, play.y), w: play.w - 2 * EDGE, h: play.h };
    const size = { w: width, h: paper.offsetHeight };
    const spot = placeBubble({ anchor, size, bounds, chevron: CHEVRON, tipInset: TIP_INSET, tipFromLeft: TIP_FROM_LEFT });
    bubble.style.left = `${spot.left}px`;
    bubble.style.top = `${spot.below ? spot.top - CHEVRON : spot.top}px`;
    bubble.dataset.below = String(spot.below);
    bubble.style.setProperty("--tip-x", `${spot.tipX}px`);
  }

  return {
    mount(element_, shellContext) {
      context = shellContext;
      bubble = element("div", "speech-bubble");
      bubble.setAttribute("role", "dialog");
      bubble.setAttribute("aria-label", "Game text");
      bubble.hidden = true;
      paper = element("div", "bubble-paper");
      const close = element("button", "bubble-close", "✕");
      close.type = "button";
      close.setAttribute("aria-label", "Close");
      close.addEventListener("click", (event) => {
        event.stopPropagation();
        press("close", event.timeStamp);
      });
      body = element("div", "bubble-text");
      body.setAttribute("aria-live", "polite");
      body.addEventListener("scroll", showFade, { passive: true });
      fade = element("div", "bubble-fade");
      fade.setAttribute("aria-hidden", "true");
      prompt = element("div", "bubble-prompt");
      paper.append(close, body, fade, prompt);
      bar = attachScrollBar(body, paper);
      const chevron = element("div", "bubble-chevron");
      chevron.setAttribute("aria-hidden", "true");
      bubble.append(paper, chevron);
      bubble.addEventListener("click", (event) => press("action", event.timeStamp));
      element_.append(bubble);
    },
    layout(rect, newLayout) {
      layout = rect ? newLayout : null;
      promptKey = null;
      placeKey = null;
    },
    frame({ core }) {
      const hud = readHud(core);
      const text = hud?.text;
      if (!text || !layout?.rects.view) {
        bubble.hidden = true;
        shownText = null;
        return;
      }
      bubble.hidden = false;
      if (text.text !== shownText) {
        shownText = text.text;
        shownScroll = null;
        body.replaceChildren(...paragraphs(text.text));
        body.scrollTop = 0;
        placeKey = null;
      }
      showPrompt();
      place(text);
      if (text.scroll !== shownScroll) {
        shownScroll = text.scroll;
        body.scrollTop = scrollFromLines(text.scroll, text.last_scroll, body.scrollHeight - body.clientHeight);
      }
      showFade();
    },
  };
}
