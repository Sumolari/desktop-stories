// The inventory (boards Main, Phone, InventoryType option 13; decisions/play-area-and-hud.md).
// Desktop and tablet: rows with the item names. Phone landscape: icon tiles in columns.
// Phone portrait: one row of icon tiles. Compact portrait has no health block, so its
// inventory header has a small health and weapon line. The layouts with an `itemPrompt`
// region (phone portrait) show the prompt line there, not under the items: use the part
// `inventory.prompt` for that region. A click or a tap only selects an item, and the
// same item again puts it back; ui/input/input.js gives the next click in the play area to
// `use_selected_at`. A drag of an item to the clear view uses it at that place (on the hero
// it is a use on the hero); a drag of a weapon to the weapon box equips it.

import { clientToGame, healthState, inventoryMode, scrollToShow, tileSide } from "../hud-geometry.js";
import { healthRing } from "./health.js";
import { attachScrollBar, capsElement, itemImage, itemPictureUrl, promptCaps, readHud } from "./hud-state.js";
import { leftButtonIcon, tapIcon } from "./prompt-icons.js";

const GAP = 8;
const DRAG_START_PX = 6;
const TOOLTIP_MS = 1500;
const NUMBERED_ITEMS = 9;
/** Inventories lower than this have no prompt line and smaller rows. */
const COMPACT_BELOW = 160;

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

export function createInventory() {
  let context = null;
  let root = null;
  let head = null;
  let selectedName = null;
  let status = null;
  let statusRing = null;
  let statusPercent = null;
  let statusWeapon = null;
  let box = null;
  let list = null;
  let fade = null;
  let bars = [];
  let foot = null;
  let tooltip = null;
  let tooltipTimer = 0;
  let layout = null;
  let mode = inventoryMode(null);
  let input = "keyboard";
  let itemsKey = null;
  let selectedIndex = null;
  let footKey = null;
  let statusKey = null;
  let drag = null;
  let suppressClick = false;
  let promptRegion = null;

  /** Puts the prompt line in the `itemPrompt` region when the layout has one, else under
   * the items. */
  function placeFoot(promptRect) {
    const target = promptRect && promptRegion ? promptRegion : root;
    if (foot.parentElement !== target) target.append(foot);
    footKey = null;
  }

  const playRegion = () => document.querySelector('[data-region="play"]');

  function showTooltip(button, name) {
    clearTimeout(tooltipTimer);
    const rect = button.getBoundingClientRect();
    tooltip.textContent = name;
    tooltip.hidden = false;
    tooltip.style.left = `${rect.left + rect.width / 2}px`;
    tooltip.style.top = `${rect.top}px`;
    tooltipTimer = setTimeout(() => {
      tooltip.hidden = true;
    }, TOOLTIP_MS);
  }

  function itemButton(item) {
    const button = element("button", "inv-item");
    button.type = "button";
    button.dataset.index = String(item.index);
    button.setAttribute("role", "option");
    button.setAttribute("aria-label", item.name);
    button.append(itemImage(context.core, item.tile));
    if (mode.named) button.append(element("span", "inv-name item-text", item.name));
    else button.title = item.name;
    if (item.index < NUMBERED_ITEMS) button.append(element("span", "inv-number", String(item.index + 1)));
    button.addEventListener("click", () => {
      if (suppressClick) {
        suppressClick = false;
        return;
      }
      context.core.selectItem(item.index);
      if (!mode.named) showTooltip(button, item.name);
    });
    button.addEventListener("pointerdown", (event) => startPress(event, item, button));
    return button;
  }

  function sizeTiles() {
    if (mode.named || !layout) return;
    const width = list.clientWidth;
    const rowHeight = box.clientHeight - parseFloat(getComputedStyle(list).paddingBottom);
    const side = mode.row ? Math.min(46, Math.max(36, rowHeight)) : tileSide(width, mode.columns, GAP);
    root.style.setProperty("--inv-tile", `${side}px`);
  }

  function rebuild(items) {
    list.replaceChildren(...items.map(itemButton));
    list.style.gridTemplateColumns = mode.row ? "" : `repeat(${mode.columns}, minmax(0, 1fr))`;
    sizeTiles();
    selectedIndex = undefined;
  }

  function showSelection(selected) {
    const index = selected?.index ?? null;
    if (index === selectedIndex) return;
    selectedIndex = index;
    for (const button of list.children) {
      const on = Number(button.dataset.index) === index;
      button.classList.toggle("is-selected", on);
      button.setAttribute("aria-selected", String(on));
    }
    selectedName.textContent = mode.named ? "" : (selected?.name ?? "");
    const button = index === null ? null : list.querySelector(`[data-index="${index}"]`);
    if (!button) return;
    if (mode.row) list.scrollLeft = scrollToShow(button.offsetLeft, button.offsetWidth, list.clientWidth, list.scrollLeft);
    else list.scrollTop = scrollToShow(button.offsetTop, button.offsetHeight, list.clientHeight, list.scrollTop);
  }

  function showFade() {
    const more = mode.row
      ? list.scrollLeft + list.clientWidth < list.scrollWidth - 1
      : list.scrollTop + list.clientHeight < list.scrollHeight - 1;
    fade.hidden = !more;
    for (const bar of bars) bar.update();
  }

  /** The prompt line: how to choose and how to use the selected item. On its own line (the
   * `itemPrompt` region), the line is empty while no item is selected. */
  function showFoot(selected) {
    const label = selected?.label ?? "Use it";
    const ownLine = promptRegion !== null && foot.parentElement === promptRegion;
    const key = `${input}|${label}|${Boolean(selected)}|${mode.row}|${ownLine}`;
    if (key === footKey) return;
    footKey = key;
    const { core, keyStyle } = context;
    const parts = [];
    if (ownLine && !selected) {
      foot.replaceChildren();
      return;
    }
    const hint = (symbols, text) => {
      const span = element("span", "hint");
      span.append(...symbols.filter(Boolean), element("span", "", text));
      parts.push(span);
    };
    if (input === "keyboard" || input === "gamepad") {
      const caps = (action) => capsElement(promptCaps(core, keyStyle, input, action), { gamepad: input === "gamepad" });
      if (!mode.row) hint([caps("previous-item"), caps("next-item")], "Choose an item");
      hint([caps("use-item")], label);
    } else {
      const symbol = () => (input === "touch" ? tapIcon(18) : leftButtonIcon(18));
      if (selected) hint([symbol()], label);
      else hint([symbol()], "an item, then a place to use it, or drag the item there");
    }
    foot.replaceChildren(...parts);
  }

  /** The small health and weapon line of the phone portrait header. */
  function showStatus(hud) {
    const key = `${hud.health_level}|${hud.health_points}|${hud.weapon}`;
    if (key === statusKey) return;
    statusKey = key;
    const state = healthState(hud.health_level, hud.health_points);
    statusRing.show(state);
    statusPercent.textContent = `${state.percent} %`;
    statusWeapon.replaceChildren();
    statusWeapon.classList.toggle("is-empty", hud.weapon == null);
    if (hud.weapon != null) statusWeapon.append(itemImage(context.core, hud.weapon, context.core.itemName(hud.weapon)));
  }

  // Drag and drop.

  function startPress(event, item, button) {
    if (event.button !== 0) return;
    drag = { item, button, x: event.clientX, y: event.clientY, pointer: event.pointerId, active: false, ghost: null };
  }

  function dropTarget(x, y) {
    const under = document.elementFromPoint(x, y);
    if (under?.closest('[data-drop="weapon"]')) return "weapon";
    if (under?.closest('[data-region="play"]')) return "play";
    return null;
  }

  function moveDrag(event) {
    if (!drag || event.pointerId !== drag.pointer) return;
    if (!drag.active) {
      if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < DRAG_START_PX) return;
      drag.active = true;
      // The release then goes to the item, not to the play area (no walk at the drop).
      drag.button.setPointerCapture?.(event.pointerId);
      drag.button.classList.add("is-dragging");
      drag.ghost = element("img", "inv-drag-ghost");
      drag.ghost.src = itemPictureUrl(context.core, drag.item.tile);
      drag.ghost.alt = "";
      document.body.append(drag.ghost);
      tooltip.hidden = true;
      if (!mode.named) showTooltip(drag.button, drag.item.name);
    }
    drag.ghost.style.left = `${event.clientX}px`;
    drag.ghost.style.top = `${event.clientY}px`;
    const over = dropTarget(event.clientX, event.clientY) === "weapon";
    context.emit("item-drag", { tile: drag.item.tile, kind: drag.item.kind, over });
  }

  function endDrag(event, cancelled) {
    if (!drag || event.pointerId !== drag.pointer) return;
    const { item, active, ghost, button } = drag;
    drag = null;
    if (!active) return;
    suppressClick = true;
    setTimeout(() => {
      suppressClick = false;
    }, 0);
    ghost.remove();
    button.classList.remove("is-dragging");
    context.emit("item-drag", null);
    if (cancelled) return;
    const target = dropTarget(event.clientX, event.clientY);
    if (target === "weapon" && item.kind === "weapon") context.core.useItemOnHero(item.index, event.timeStamp);
    if (target === "play" && layout) {
      const region = playRegion();
      const at = clientToGame(event.clientX, event.clientY, region.getBoundingClientRect(), layout.rects.play, layout.rects.view);
      if (at) context.core.useItemAt(item.index, at.x, at.y, event.timeStamp);
    }
  }

  return {
    /** The part of the `itemPrompt` region. */
    prompt: {
      mount(region) {
        promptRegion = region;
        region.classList.add("item-prompt");
      },
      layout(rect) {
        placeFoot(rect);
      },
    },
    mount(region, shellContext) {
      context = shellContext;
      root = region;
      region.classList.add("panel", "hud-inventory");
      region.setAttribute("role", "group");
      region.setAttribute("aria-label", "Inventory");
      head = element("div", "inv-head");
      selectedName = element("span", "inv-selected item-text");
      status = element("span", "inv-status");
      statusRing = healthRing();
      statusPercent = element("span", "health-percent");
      statusWeapon = element("span", "inv-status-weapon");
      status.append(statusRing.svg, statusPercent, statusWeapon);
      head.append(element("span", "hud-label", "Inventory"), selectedName, status);
      box = element("div", "inv-box");
      list = element("div", "inv-list");
      list.setAttribute("role", "listbox");
      list.setAttribute("aria-label", "Items");
      list.addEventListener("scroll", showFade, { passive: true });
      fade = element("div", "inv-fade");
      fade.setAttribute("aria-hidden", "true");
      box.append(list, fade);
      bars = [attachScrollBar(list, box, "y"), attachScrollBar(list, box, "x")];
      foot = element("div", "inv-foot");
      region.append(head, box, foot);
      tooltip = element("div", "inv-tooltip");
      tooltip.setAttribute("role", "tooltip");
      tooltip.hidden = true;
      document.body.append(tooltip);
      window.addEventListener("pointermove", moveDrag);
      window.addEventListener("pointerup", (event) => endDrag(event, false));
      window.addEventListener("pointercancel", (event) => endDrag(event, true));
    },
    layout(rect, newLayout) {
      if (!rect) return;
      layout = newLayout;
      input = newLayout.input;
      const newMode = inventoryMode(newLayout);
      const changed = JSON.stringify(newMode) !== JSON.stringify(mode);
      mode = newMode;
      root.dataset.mode = mode.named ? "named" : mode.row ? "row" : "icons";
      root.dataset.compact = String(rect.h < COMPACT_BELOW);
      root.dataset.keys = String(input === "keyboard");
      if (changed) itemsKey = null;
      footKey = null;
      requestAnimationFrame(sizeTiles);
    },
    frame({ core }) {
      const hud = readHud(core);
      if (!hud) return;
      const key = hud.inventory.map((item) => item.tile).join(",");
      if (key !== itemsKey) {
        itemsKey = key;
        rebuild(hud.inventory);
      }
      showSelection(hud.selected);
      showFoot(hud.selected);
      if (mode.row) showStatus(hud);
      showFade();
    },
  };
}
