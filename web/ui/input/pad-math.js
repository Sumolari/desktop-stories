// The direction of a touch on the walk pad. The pad shows 4 quarters (board InputPrompts,
// `touchPad`); a touch near the line between two quarters walks diagonally.

/** Half the angle of a diagonal band, in degrees. A straight direction gets the rest of
 * its quarter: 90 − 2 × 15 = 60 degrees. */
export const DIAGONAL_HALF_ANGLE = 15;

/** The radius of the center of the pad, as a part of the pad size, where a touch does not
 * walk (the inner circle of `touchPad`: 0.17 × size − 4 px). */
export const PAD_CENTER = 0.17;

/** The 8 directions by steps of 45 degrees from the right, clockwise (the screen y goes
 * down). The names are the names of `Direction8` in crates/da-input. */
const STEPS = ["right", "down-right", "down", "down-left", "left", "up-left", "up", "up-right"];

/**
 * The walk direction of a point at (`dx`, `dy`) CSS px from the center of a pad of `size`
 * CSS px, or null in the center. A point out of the pad still has a direction, so a finger
 * that slides out keeps the walk.
 */
export function padDirection(dx, dy, size) {
  const deadZone = Math.max(0, PAD_CENTER * size - 4);
  if (Math.hypot(dx, dy) < deadZone || (dx === 0 && dy === 0)) return null;
  const angle = ((Math.atan2(dy, dx) * 180) / Math.PI + 360) % 360;
  const step = Math.round(angle / 45) % 8;
  if (step % 2 === 0) return STEPS[step];
  const offset = angle - step * 45;
  if (Math.abs(offset) <= DIAGONAL_HALF_ANGLE) return STEPS[step];
  return STEPS[(step + (offset < 0 ? 7 : 1)) % 8];
}

/** The straight directions in a direction: "up-left" → ["up", "left"]. */
export function directionParts(direction) {
  return direction ? direction.split("-") : [];
}

/** The action name of the core for a walk direction (`UiAction::Walk`). */
export const walkAction = (direction) => `walk-${direction}`;
