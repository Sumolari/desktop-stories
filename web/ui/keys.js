// The look of the key symbols in prompts (board KeyStyles): style D, with the symbols of
// macOS, in browsers on macOS; style B on all other systems.

export const KEY_STYLES = Object.freeze({ MAC: "D", OTHER: "B" });

/**
 * The key style for a browser. `nav` is `navigator` or an object with the same fields.
 * `userAgentData.platform` is "macOS" in Chromium browsers; Safari and Firefox give only
 * `navigator.platform` ("MacIntel"). Safari on an iPad also gives "MacIntel", so an iPad
 * gets style D too, as the other Apple platforms.
 */
export function keyStyle(nav = globalThis.navigator) {
  const platform = nav?.userAgentData?.platform ?? nav?.platform ?? "";
  return /^mac/i.test(platform) ? KEY_STYLES.MAC : KEY_STYLES.OTHER;
}
