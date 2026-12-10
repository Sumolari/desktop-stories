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
  // World map (web/ui/screens/map/).
  world_map: "Play::world_map: side, cells, hero cell, has_map",
  zone_miniature: "Play::zone_miniature: zone, pixels per tile",
  // Journal (web/ui/screens/journal/).
  journal: "Play::journal: each text bubble of the game, oldest first",
  journal_len: "Play::journal: the number of texts",
  journal_requests: "Play::journal_requests: requests of gate puzzles, newest first",
  // Input (web/ui/input/).
  play_area_pointer: "Play::pointer at a play-area pixel: action name, x, y, time",
  walk_to: "Play::walk_to: play-area pixel, time; the hero walks to that tile",
  cancel_walk: "Play::cancel_walk: ends the walk of walk_to",
  ui_context: "Play::ui_context: game, text or journal",
  // Options (web/ui/screens/options/).
  set_binding: "Play::set_ui_binding: action, chord symbols",
  reset_binding: "Play::reset_ui_binding: action",
  reset_bindings: "Play::reset_ui_bindings",
  binding_conflicts: "BindingTable::conflicts: chord, first action, second action",
  key_chord: "the chord of a key event: code, ctrl, shift, key style (static)",
  gamepad_chord: "the chord of a standard gamepad button: index, gamepad id (static)",
  difficulty: "Play::difficulty: 1 to 100",
  set_difficulty: "Play::set_difficulty",
  tick_length_ms: "Play::tick_length in milliseconds: 96 to 185",
  set_tick_length_ms: "Play::set_tick_length in milliseconds",
  // Dialogs (web/ui/screens/dialogs/).
  replay_story_command: "Play::replay_story_command: time",
  save_world_command: "Play::save_world_command: time; the file then comes from take_world_file",
  can_save_world: "Play::can_save_world",
  answer_dialog: "Play::answer_dialog: OK or cancel, time",
  opened_without_journal: "Play::opened_without_journal",
  help_topics: "Play::help_file: topics with paragraphs of spans",
  help_picture: "Play::help_file: picture by number",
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
      const fields = ["health_level", "health_points", "weapon", "inventory_scroll", "map", "ended", "dialog", "paused", "score"];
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

    // World map (web/ui/screens/map/).
    /**
     * The world map as plain objects: `{ side, cells, heroX, heroY, heroCell, hasMap }`.
     * A cell is `{ zone, kind, visited, terrain, mark, markDone, markDirection, locatorTile,
     * text, neededItem, people }`; absent values are null, `people` is an array of tiles.
     * Null without the binding, on the start-up image, and for a game that started in a zone.
     */
    worldMap() {
      if (!has("world_map")) return null;
      const map = game.world_map();
      if (!map) return null;
      const cell = (wasm) => {
        const copy = {
          zone: wasm.zone ?? null,
          kind: wasm.kind ?? null,
          visited: wasm.visited,
          terrain: wasm.terrain ?? null,
          mark: wasm.mark ?? null,
          markDone: wasm.mark_done,
          markDirection: wasm.mark_direction ?? null,
          locatorTile: wasm.locator_tile ?? null,
          text: wasm.text ?? null,
          neededItem: wasm.needed_item ?? null,
          people: [...wasm.people],
        };
        wasm.free?.();
        return copy;
      };
      const result = {
        side: map.side,
        cells: map.cells.map(cell),
        heroX: map.hero_x,
        heroY: map.hero_y,
        heroCell: map.hero_cell,
        hasMap: map.has_map,
      };
      map.free?.();
      return result;
    },
    /** The picture of `zone` with `pixelsPerTile` pixels for each tile, as an ImageData, or
     * null. Each pixel is the mean color of its part of the tile. */
    zoneMiniature(zone, pixelsPerTile) {
      if (!has("zone_miniature")) return null;
      const picture = game.zone_miniature(zone, pixelsPerTile);
      if (!picture) return null;
      const image = toImageData(picture);
      picture.free?.();
      return image;
    },

    // Journal (web/ui/screens/journal/).
    /** The number of texts in the journal; 0 without the binding. It goes to 0 at a new world. */
    journalLen: () => (has("journal_len") ? game.journal_len() : 0),
    /**
     * Each text bubble of the game, oldest first: `[{ sequence, talk, zone, mapCell,
     * speaker, speakerId, name, text, request }]`. `speaker` is "hero", "character", "tile"
     * or "unknown"; absent values are null. Empty without the binding.
     */
    journal() {
      if (!has("journal")) return [];
      return game.journal().map((wasm) => {
        const copy = {
          sequence: wasm.sequence,
          talk: wasm.talk,
          zone: wasm.zone,
          mapCell: wasm.map_cell ?? null,
          speaker: wasm.speaker,
          speakerId: wasm.speaker_id ?? null,
          name: wasm.name ?? null,
          text: wasm.text,
          request: wasm.request,
        };
        wasm.free?.();
        return copy;
      });
    },
    /** The requests of gate puzzles, newest first: `[{ cell, entry, done }]`, where `entry`
     * is the place in `journal()` of the last text of the request. Empty without the binding. */
    journalRequests() {
      if (!has("journal_requests")) return [];
      return game.journal_requests().map((wasm) => {
        const copy = { cell: wasm.cell, entry: wasm.entry, done: wasm.done };
        wasm.free?.();
        return copy;
      });
    },

    // Sound.
    volumeNames: () => WebGame.volume_names(),
    maxVolume: () => WebGame.max_volume(),
    volume: (name) => game.volume(name),
    setVolume: (name, percent) => game.set_volume(name, percent),
    synthesizerNames: () => WebGame.synthesizer_names(),
    synthesizer: () => game.synthesizer(),
    setSynthesizer: (name) => game.set_synthesizer(name),

    // Options (web/ui/screens/options/).
    /**
     * The full binding table: `[{ action, description, contexts, keyboard, gamepad,
     * isDefault }]`, where `keyboard` and `gamepad` are lists of chords `{ symbol, caps,
     * device }`. Empty without the binding.
     */
    bindingTable(keyStyle, gamepadId = "") {
      if (!has("bindings")) return [];
      const chord = (wasm) => {
        const result = { symbol: wasm.symbol, caps: [...wasm.caps], device: wasm.device };
        wasm.free?.();
        return result;
      };
      return game.bindings(keyStyle === "D" ? "mac-symbols" : "names", gamepadId).map((binding) => {
        const result = {
          action: binding.action,
          description: binding.description,
          contexts: [...binding.contexts],
          keyboard: binding.keyboard.map(chord),
          gamepad: binding.gamepad.map(chord),
          isDefault: binding.is_default,
        };
        binding.free?.();
        return result;
      });
    },
    /** Gives `action` the chords with the stable names `symbols`. False when the core
     * refuses them or has no binding. */
    setBinding(action, symbols) {
      if (!has("set_binding")) return false;
      try {
        game.set_binding(action, symbols);
        return true;
      } catch {
        return false;
      }
    },
    resetBinding: (action) => has("reset_binding") && (game.reset_binding(action), true),
    resetBindings: () => has("reset_bindings") && (game.reset_bindings(), true),
    /** `[{ chord: { symbol, caps }, first, second }]`: two actions with a chord and a
     * context in common. */
    bindingConflicts(keyStyle, gamepadId = "") {
      if (!has("binding_conflicts")) return [];
      return game.binding_conflicts(keyStyle === "D" ? "mac-symbols" : "names", gamepadId).map((conflict) => {
        const result = {
          chord: { symbol: conflict.chord.symbol, caps: [...conflict.chord.caps] },
          first: conflict.first,
          second: conflict.second,
        };
        conflict.free?.();
        return result;
      });
    },
    /** The chord `{ symbol, caps }` of a key event, or null for a key that the game does
     * not know. */
    keyChord(code, ctrl, shift, keyStyle) {
      if (!hasStatic("key_chord")) return null;
      const chord = WebGame.key_chord(code, ctrl, shift, keyStyle === "D" ? "mac-symbols" : "names");
      if (!chord) return null;
      const result = { symbol: chord.symbol, caps: [...chord.caps] };
      chord.free?.();
      return result;
    },
    /** The chord `{ symbol, caps }` of the standard gamepad button `index`, or null. */
    gamepadChord(index, gamepadId = "") {
      if (!hasStatic("gamepad_chord")) return null;
      const chord = WebGame.gamepad_chord(index, gamepadId);
      if (!chord) return null;
      const result = { symbol: chord.symbol, caps: [...chord.caps] };
      chord.free?.();
      return result;
    },
    toggleNames: () => WebGame.toggle_names(),
    toggleDescription: (name) => WebGame.toggle_description(name),
    toggleOn: (name) => game.toggle_on(name),
    setToggle: (name, on) => game.set_toggle(name, on),
    debugMode: () => (has("debug_mode") ? game.debug_mode() : false),
    /** The combat difficulty, 1 to 100, or null without the binding. */
    difficulty: () => (has("difficulty") ? game.difficulty() : null),
    setDifficulty: (value) => has("set_difficulty") && (game.set_difficulty(value), true),
    /** The interval of the game timer in milliseconds, or null without the binding. */
    tickLength: () => (has("tick_length_ms") ? game.tick_length_ms() : null),
    setTickLength: (ms) => has("set_tick_length_ms") && (game.set_tick_length_ms(ms), true),

    // Dialogs (web/ui/screens/dialogs/).
    /** "New game" as the menu gives it: during a game, the dialog of the core asks first. */
    newWorldCommand: (time) => game.new_world_command(time),
    replayStoryCommand: (time) => has("replay_story_command") && (game.replay_story_command(time), true),
    setWorldSize: (size) => game.set_world_size(size),
    /** Asks the core to save; the file then comes from takeWorldFile. */
    saveWorldCommand: (time) => has("save_world_command") && (game.save_world_command(time), true),
    canSaveWorld: () => (has("can_save_world") ? game.can_save_world() : false),
    /** The bytes of the last saved world file once, or null. */
    takeWorldFile: () => game.take_world_file() ?? null,
    worldFileName: () => WebGame.world_file_name(),
    openWorld: (bytes, time) => game.open_world(bytes, time),
    openedWithoutJournal: () => (has("opened_without_journal") ? game.opened_without_journal() : false),
    /** Closes the dialog of the core (hud().dialog) with OK (`ok`) or cancel. */
    answerDialog: (ok, time) => has("answer_dialog") && (game.answer_dialog(ok, time), true),
    /**
     * The topics of the help file (the first is the contents): `[{ title, paragraphs }]`,
     * a paragraph is an array of `{ kind, text, topic, picture }` (kind: text, link, popup,
     * picture, line-break, tab). Empty without the help file or the binding.
     */
    helpTopics() {
      if (!has("help_topics")) return [];
      return game.help_topics().map((topic) => {
        const paragraphs = topic.paragraphs.map((paragraph) => {
          const spans = paragraph.spans.map((span) => {
            const copy = plain(span, ["kind", "text", "topic", "picture"]);
            return { ...copy, topic: copy.topic ?? null, picture: copy.picture ?? null };
          });
          paragraph.free?.();
          return spans;
        });
        const result = { title: topic.title, paragraphs };
        topic.free?.();
        return result;
      });
    },
    /** The help picture `number` as an ImageData, or null. */
    helpPicture(number) {
      if (!has("help_picture")) return null;
      try {
        return toImageData(game.help_picture(number));
      } catch {
        return null;
      }
    },

    /** The license notices of the data of other projects (Rust side). */
    notices: () => WebGame.notices(),
  };
}
