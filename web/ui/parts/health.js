// The health and weapon block (board Main; decisions/play-area-and-hud.md): the health ring
// in the 4 meter colors of the original, then the weapon row. Three looks, by the height of
// the region: two rows (side columns), two small rows (phone landscape) and one line
// (tablet portrait). While the player drags a weapon item, the weapon box shows a faint copy
// of it, a dashed border and "drop to equip"; a drop there equips it.

import { healthState } from "../hud-geometry.js";
import { itemPictureUrl, readHud } from "./hud-state.js";

const SVG = "http://www.w3.org/2000/svg";
const RING_RADIUS = 40;
const RING_LENGTH = 2 * Math.PI * RING_RADIUS;
/** Regions lower than this show health and weapon on one line. */
const ONE_LINE_BELOW = 72;

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

function circle(radius, className) {
  const node = document.createElementNS(SVG, "circle");
  node.setAttribute("cx", "48");
  node.setAttribute("cy", "48");
  node.setAttribute("r", String(radius));
  node.setAttribute("class", className);
  return node;
}

/** The ring of the health meter; `show(healthState(...))` draws it. */
export function healthRing() {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 96 96");
  svg.setAttribute("role", "img");
  svg.classList.add("health-ring");
  const rest = circle(RING_RADIUS, "health-rest");
  const damage = circle(RING_RADIUS, "health-damage");
  damage.setAttribute("transform", "rotate(-90 48 48)");
  const number = document.createElementNS(SVG, "text");
  number.setAttribute("x", "48");
  number.setAttribute("y", "58");
  number.setAttribute("text-anchor", "middle");
  number.setAttribute("class", "health-number");
  svg.append(circle(47, "health-edge"), rest, damage, circle(33, "health-edge"), number);
  return {
    svg,
    show(state) {
      rest.style.stroke = state.rest;
      damage.style.stroke = state.damage;
      damage.setAttribute("stroke-dasharray", `${(RING_LENGTH * state.damageFraction).toFixed(2)} ${RING_LENGTH.toFixed(2)}`);
      number.textContent = String(state.percent);
      svg.setAttribute("aria-label", `Health ${state.percent} percent`);
    },
  };
}

function textBlock(label) {
  const block = element("div", "hud-text");
  const name = element("span", "hud-label", label);
  const value = element("span", "hud-value item-text");
  block.append(name, value);
  return { block, name, value };
}

export function createHealth() {
  let root = null;
  let ring = null;
  let healthText = null;
  let percentText = null;
  let weaponRow = null;
  let weaponSlot = null;
  let weaponText = null;
  let shown = "";
  let drag = null;
  let core = null;

  function showWeapon(tile) {
    const ghost = drag?.kind === "weapon";
    weaponRow.classList.toggle("is-drop-target", ghost);
    weaponRow.classList.toggle("is-drop-over", ghost && drag.over);
    const showTile = ghost ? drag.tile : tile;
    weaponSlot.replaceChildren();
    weaponSlot.classList.toggle("is-empty", showTile == null);
    if (showTile != null) {
      const image = element("img", "item-picture");
      image.alt = "";
      image.draggable = false;
      image.src = itemPictureUrl(core, showTile);
      weaponSlot.append(image);
    }
    weaponText.name.textContent = ghost ? "Weapon · drop to equip" : "Weapon";
    weaponText.value.textContent = showTile == null ? "None" : core.itemName(showTile) || "Weapon";
    weaponText.value.classList.toggle("is-none", showTile == null);
  }

  return {
    mount(region, context) {
      core = context.core;
      root = region;
      region.classList.add("panel", "hud-health");
      region.setAttribute("role", "group");
      region.setAttribute("aria-label", "Health and weapon");
      const healthRow = element("div", "health-row");
      ring = healthRing();
      healthText = textBlock("Health");
      percentText = element("span", "health-percent");
      healthRow.append(ring.svg, healthText.block, percentText);
      weaponRow = element("div", "weapon-row");
      weaponRow.dataset.drop = "weapon";
      weaponSlot = element("div", "weapon-slot");
      weaponText = textBlock("Weapon");
      weaponRow.append(weaponSlot, weaponText.block);
      region.append(healthRow, element("div", "hud-rule"), weaponRow);
      context.on("item-drag", (detail) => {
        drag = detail;
        shown = "";
      });
    },
    layout(rect, layout) {
      if (!rect) return;
      const look = rect.h < ONE_LINE_BELOW ? "line" : layout.kind === "phone-landscape" ? "small" : "rows";
      root.dataset.look = look;
    },
    frame({ core: frameCore }) {
      const hud = readHud(frameCore);
      if (!hud) return;
      const key = `${hud.health_level}|${hud.health_points}|${hud.weapon}|${drag?.tile}|${drag?.over}`;
      if (key === shown) return;
      shown = key;
      const state = healthState(hud.health_level, hud.health_points);
      ring.show(state);
      healthText.value.textContent = state.word;
      percentText.textContent = `${state.percent} %`;
      showWeapon(hud.weapon ?? null);
    },
  };
}
