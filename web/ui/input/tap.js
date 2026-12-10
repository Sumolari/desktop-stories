// A tap of a finger on the play area walks the hero to the tapped tile (`walk_to` of the
// core). A tap is a touch that ends in TAP_MAX_MS and stays in TAP_MAX_DISTANCE of its
// start. A longer touch, or a touch that moves further, is a hold: the hero walks toward
// the finger only while it touches, as with the mouse button. Each finger press starts the
// walk to the tile at once (input.js); a press that is no tap then becomes the hold walk.

/** The longest touch that is a tap, in ms. The usual tap of a finger takes 100 to 200 ms. */
export const TAP_MAX_MS = 250;
/** The longest move of a tap, in CSS px: a finger moves a little when it touches. */
export const TAP_MAX_DISTANCE = 10;

/** Whether `point` is in TAP_MAX_DISTANCE of `down`. Each is `{ clientX, clientY }`. */
export function inTapDistance(down, point) {
  return Math.hypot(point.clientX - down.clientX, point.clientY - down.clientY) <= TAP_MAX_DISTANCE;
}

/**
 * Whether a touch from `down` to `up` is a tap. Each is `{ clientX, clientY, time }`, with
 * the time in ms (`event.timeStamp`).
 */
export function isTap(down, up) {
  const time = up.time - down.time;
  return time >= 0 && time <= TAP_MAX_MS && inTapDistance(down, up);
}
