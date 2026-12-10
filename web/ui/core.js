// The one place where the new UI calls the game (`WebGame` of crates/da-web). The parts of
// the new UI call only this adapter, never `WebGame`.
//
// The bindings of the new UI (NEW_BINDINGS) are new in crates/da-web, and work on them goes
// on. A build of web/pkg without one of them still works: the call gives a neutral value
// (null, [] or false) and the new UI shows its empty state. When a binding changes its name
// or its result, change only this file.

import { WebGame } from "../pkg/da_web.js";

/** The new `WebGame` bindings (crates/da-web/src/modern.rs) that this adapter uses when the
 * build has them, and the core function that each one gives. */
export const NEW_BINDINGS = Object.freeze({
  set_ui_mode: "Play::set_ui_mode: \"modern\" or \"classic\"",
  set_debug_mode: "Play::set_debug_mode",
  debug_tools: "DebugTool::all: objects with name and description (static)",
  debug_action: "Play::debug_action: name, time",
  play_area_ring: "Play::play_area_ring: 352 × 352 pixels, style, zone and edges",
  take_ui_actions: "Play::take_ui_actions: names of the actions",
  // HUD (parts health, inventory, corner-buttons, bubble).
  hud: "Play::hud: health, weapon, inventory, selection, text bubble, paused",
  item_picture: "Play::item_picture: 32 × 32 pixels of a tile",
  item_name: "Play::item_name: the name of a tile",
  select_item: "Play::select_item: index (a second call puts the item back)",
  deselect_item: "Play::deselect_item",
  use_selected_at: "Play::use_selected_at: play-area pixel, time",
  use_selected_on_hero: "Play::use_selected_on_hero: time",
  use_item_at: "Play::use_item_at: index, play-area pixel, time",
  use_item_on_hero: "Play::use_item_on_hero: index, time",
  ui_action: "Play::input of a UiAction: name, down, time",
  bindings: "Play::binding_table: actions with their chords and prompt chords",
  has_map: "Play::has_map: the player has the map item (else world_map().has_map)",
  set_overlay_open: "Play::set_overlay_open: open, time; pauses while Options or the map is open",
  set_journal_open: "Play::set_journal_open: open; pauses while the journal is open",
  map_revealed: "Play::map_revealed: the debug tool reveal-map is on",
  terrains: "terrain colors of the maps: name and rgb (static, 4 entries)",
  // Input (web/ui/input/).
  play_area_pointer: "Play::pointer at a play-area pixel: action name, x, y, time",
  walk_to: "Play::walk_to: play-area pixel, time; the hero walks to that tile",
  cancel_walk: "Play::cancel_walk: ends the walk of walk_to",
  ui_context: "Play::ui_context: game, text or journal",
});

/** The names of the two UI modes, as the binding `set_ui_mode` takes them. */
export const UI_MODES = Object.freeze({ MODERN: "modern", CLASSIC: "classic" });

export function createCore(game) {
  const has = (name) => typeof game[name] === "function";
  const hasStatic = (name) => typeof WebGame[name] === "function";
  const tileSize = hasStatic("tile_size") ? WebGame.tile_size() : 32;

  /** Copies a picture of the game into an ImageData. */
  const toImageData = (picture) =>
    new ImageData(new Uint8ClampedArray(picture.rgba), picture.width, picture.height);

  /** Copies a wasm object into a plain object with the fields `names`, and frees it. */
  const plain = (object, names) => {
    if (!object) return null;
    const copy = Object.fromEntries(names.map((name) => [name, object[name]]));
    object.free?.();
    return copy;
  };

  return {
    /** Whether `WebGame` has the binding `name` (see NEW_BINDINGS). */
    has,

    // Game state.
    zone: () => game.zone(),
    worldSize: () => game.world_size(),
    status: () => game.status(),
    hidesCursor: () => game.hides_cursor(),

    // Modes.
    setUiMode(mode) {
      if (has("set_ui_mode")) game.set_ui_mode(mode);
    },
    setDebugMode(on) {
      if (has("set_debug_mode")) game.set_debug_mode(on);
    },

    // Debug tools.
    /** `[{ name, description }]`; empty without the binding. */
    debugTools: () =>
      hasStatic("debug_tools") ? WebGame.debug_tools().map((tool) => plain(tool, ["name", "description"])) : [],
    debugAction: (name, time) => (has("debug_action") ? game.debug_action(name, time) : false),

    /**
     * The play area with its ring: `{ image, ringTile, style, zone }`. `image` is an
     * ImageData of 11 × 11 tiles, and the clear view starts at (ringTile, ringTile).
     * `style` and `zone` (bounds and the edge of each side) are as the binding gives them.
     * Null without the binding.
     */
    playAreaRing() {
      if (!has("play_area_ring")) return null;
      const ring = game.play_area_ring(false);
      const result = {
        image: toImageData(ring),
        ringTile: tileSize,
        style: ring.style,
        zone: plain(ring.zone, ["left", "top", "right", "bottom", "edge_up", "edge_down", "edge_left", "edge_right"]),
      };
      ring.free?.();
      return result;
    },

    /** The actions of the modern bindings since the last call (open the journal, the map,
     * the options…). Empty without the binding. */
    takeUiActions: () => (has("take_ui_actions") ? game.take_ui_actions() : []),

    // HUD.
    /**
     * The HUD as a plain object (see `Hud` in crates/da-web/src/modern.rs), or null without
     * the binding. Items are `{ index, tile, name, kind, label }`.
     */
    hud() {
      if (!has("hud")) return null;
      const hud = game.hud();
      const item = (wasm) => plain(wasm, ["index", "tile", "name", "kind", "label"]);
      const fields = ["health_level", "health_points", "weapon", "inventory_scroll", "map", "ended", "dialog", "paused"];
      const result = Object.fromEntries(fields.map((name) => [name, hud[name]]));
      result.inventory = hud.inventory.map(item);
      result.selected = item(hud.selected);
      result.text = plain(hud.text, ["text", "anchor_x", "anchor_y", "scroll", "last_scroll"]);
      hud.free?.();
      return result;
    },
    /** The 32 × 32 picture of a tile as an ImageData, or null. */
    itemPicture(tile) {
      if (!has("item_picture")) return null;
      try {
        return toImageData(game.item_picture(tile));
      } catch {
        return null;
      }
    },
    itemName: (tile) => (has("item_name") ? game.item_name(tile) : ""),
    selectItem: (index) => has("select_item") && game.select_item(index),
    deselectItem: () => has("deselect_item") && game.deselect_item(),
    useSelectedAt: (x, y, time) => has("use_selected_at") && game.use_selected_at(x, y, time),
    useSelectedOnHero: (time) => has("use_selected_on_hero") && game.use_selected_on_hero(time),
    useItemAt: (index, x, y, time) => has("use_item_at") && game.use_item_at(index, x, y, time),
    useItemOnHero: (index, time) => has("use_item_on_hero") && game.use_item_on_hero(index, time),
    /** A press (`down`) or a release of the UI action `name` (for example "action", "close"). */
    uiAction: (name, down, time) => (has("ui_action") ? game.ui_action(name, down, time) : false),
    /**
     * The bindings for the prompts: `[{ action, keyboardPrompt, gamepadPrompt }]`, where a
     * prompt is `{ symbol, caps }` (for example `{ symbol: "gamepad/south", caps: ["A"] }`)
     * or null. `keyStyle` is "D" (macOS symbols) or "B" (key names), as keys.js gives it.
     * Empty without the binding.
     */
    bindings(keyStyle, gamepadId = "") {
      if (!has("bindings")) return [];
      const chord = (wasm) => {
        if (!wasm) return null;
        const result = { symbol: wasm.symbol, caps: [...wasm.caps] };
        wasm.free?.();
        return result;
      };
      return game.bindings(keyStyle === "D" ? "mac-symbols" : "names", gamepadId).map((binding) => {
        const result = {
          action: binding.action,
          keyboardPrompt: chord(binding.keyboard_prompt),
          gamepadPrompt: chord(binding.gamepad_prompt),
        };
        binding.free?.();
        return result;
      });
    },
    // Input (web/ui/input/).
    /** A pointer action ("move", "primary-down", "primary-up", "secondary-down",
     * "secondary-up", "leave") at a play-area pixel (0 to 287), with no selected item. */
    playAreaPointer: (action, x, y, time) =>
      has("play_area_pointer") ? game.play_area_pointer(action, x, y, time) : false,
    /** The hero walks to the tile at a play-area pixel (0 to 287); new input ends the walk. */
    walkTo: (x, y, time) => has("walk_to") && game.walk_to(x, y, time),
    cancelWalk: () => has("cancel_walk") && game.cancel_walk(),
    /** Where the actions have an effect now: "game", "text" or "journal". */
    uiContext: () => (has("ui_context") ? game.ui_context() : "game"),
    /** The player has the map item: before that, the map button is disabled. */
    hasMap() {
      if (has("has_map")) return game.has_map();
      if (!has("world_map")) return false;
      const map = game.world_map();
      const result = Boolean(map?.has_map);
      map?.free?.();
      return result;
    },
    /** Pauses the game while an overlay (Options, the map) is open. One flag for all
     * overlays: call it with false only after the last overlay closes. */
    setOverlayOpen: (open, time) => has("set_overlay_open") && game.set_overlay_open(open, time),
    /** The journal is open (this pauses the game too). */
    setJournalOpen: (open) => has("set_journal_open") && game.set_journal_open(open),
    /** The debug tool reveal-map is on. */
    mapRevealed: () => (has("map_revealed") ? game.map_revealed() : false),
    /** The terrain colors of the maps: `[{ name, rgb: [r, g, b] }]`. */
    terrains: () =>
      hasStatic("terrains")
        ? WebGame.terrains().map((terrain) => {
            const copy = plain(terrain, ["name", "rgb"]);
            return { name: copy.name, rgb: [...copy.rgb] };
          })
        : [],

    // Sound.
    volumeNames: () => WebGame.volume_names(),
    maxVolume: () => WebGame.max_volume(),
    volume: (name) => game.volume(name),
    setVolume: (name, percent) => game.set_volume(name, percent),
    synthesizerNames: () => WebGame.synthesizer_names(),
    synthesizer: () => game.synthesizer(),
    setSynthesizer: (name) => game.set_synthesizer(name),

    /** The license notices of the data of other projects (Rust side). */
    notices: () => WebGame.notices(),
  };
}
