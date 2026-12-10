//! The parts of [`WebGame`] for the new user interface ([`UiMode::Modern`]): the play
//! area with its ring, the HUD as values, the item selection, the journal, the world map,
//! the remappable controls and the debug tools. The page draws all controls itself.
//!
//! Names go to the page as strings in kebab case (for example `"zone-change"`), as the
//! names of the toggles and the volume controls do.

use da_engine::window::PLAY_AREA;
use da_engine::{Direction, GameEnd};
use da_formats::tile::TILE_SIZE;
use da_frontend::{
    CellMark, Chord, DebugTool, Edge, ItemKind, JournalEntry, KeyModifiers, KeyStyle, MapCell,
    RING_SIZE, RingStyle, Speaker, Terrain, UiAction, UiContext, UiMode,
};
use da_input::{
    Change, Control, ControlKind, Device, GamepadStyle, KeyCode, PointerAction, PointerEvent,
    STANDARD_BUTTONS, Transition,
};
use wasm_bindgen::prelude::*;

use crate::web_image::Picture;
use crate::{PAGE, WebGame, duration};

/// The play area with one tile of ring around it (see [`WebGame::play_area_ring`]).
#[wasm_bindgen(getter_with_clone)]
pub struct RingPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// `fog`, `zone-change`, `black-bars` or `empty`.
    pub style: String,
    /// The current zone and its edges; only with the style `fog`.
    pub zone: Option<RingZone>,
}

/// The current zone in a [`RingPicture`]: its rectangle in pixels of the picture (the
/// right and bottom edges are outside; the rectangle can go past the picture), and what
/// each side of the ring shows: `zone-continues`, `next-zone`, `wall` or `closed`.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct RingZone {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub edge_up: String,
    pub edge_down: String,
    pub edge_left: String,
    pub edge_right: String,
}

/// An inventory item (see [`WebGame::hud`]). [`WebGame::item_picture`] gives its tile.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct Item {
    /// The place in the inventory: 0 is the first item.
    pub index: u32,
    /// The tile of the item.
    pub tile: u16,
    pub name: String,
    /// `weapon`, `consumable` or `other`.
    pub kind: String,
    /// The text of the use action: `Equip`, `Take it` or `Use it`.
    pub label: String,
}

/// The text bubble of the game, for the page to show with its own controls.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct TextBubble {
    pub text: String,
    /// The play-area pixel where the tail of the bubble points.
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// The first line that shows, of the lines of the bubble of the original.
    pub scroll: u32,
    /// The largest `scroll`: the close button works only when the last line shows.
    pub last_scroll: u32,
}

/// The item that the pointer carries, at a pixel of the window of the original.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct CarriedItem {
    pub item: u16,
    pub x: i32,
    pub y: i32,
}

/// The window parts other than the play area, for one frame.
#[wasm_bindgen(getter_with_clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent states of the window parts"
)]
pub struct Hud {
    /// The damage that the health meter shows: `health_level` 1 to 3, `health_points` 1
    /// to 100. Level 1 with 1 point is full health.
    pub health_level: i16,
    pub health_points: i16,
    /// The item tile of the equipped weapon.
    pub weapon: Option<u16>,
    pub inventory: Vec<Item>,
    /// The first item that the inventory list of the original shows.
    pub inventory_scroll: u16,
    /// The selected item, only in the mode `modern`.
    pub selected: Option<Item>,
    /// The lit arrows of the original: a zone is on that side.
    pub arrow_up: bool,
    pub arrow_down: bool,
    pub arrow_left: bool,
    pub arrow_right: bool,
    /// The score of the won screen.
    pub score: Option<u16>,
    pub text: Option<TextBubble>,
    /// The item that blinks in the play area until the player takes it.
    pub found_item: Option<u16>,
    pub carried: Option<CarriedItem>,
    /// The play area shows the locator map of the original.
    pub map: bool,
    /// `won` or `lost` when the game ended.
    pub ended: Option<String>,
    /// The lines of the open dialog of the front end (menu questions, options, help);
    /// empty when no dialog is open.
    pub dialog: Vec<String>,
    pub paused: bool,
}

/// One text bubble of the game in the journal.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct JournalLine {
    /// 0 for the first text, then 1 more for each text.
    pub sequence: u32,
    /// 0 for the first talk, then 1 more for each talk.
    pub talk: u32,
    pub zone: u16,
    /// The world map cell (row by row from the top left), if the game has a world map.
    pub map_cell: Option<u32>,
    /// `hero`, `character`, `tile` or `unknown`.
    pub speaker: String,
    /// The character number (`character`) or the tile (`tile`) of the speaker.
    pub speaker_id: Option<u16>,
    /// The name of the speaker tile in the game data, if it has one.
    pub name: Option<String>,
    pub text: String,
    /// The text is the request of the gate puzzle of `map_cell`.
    pub request: bool,
}

/// A request of a gate puzzle in the journal.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct JournalRequest {
    /// The world map cell of the gate puzzle.
    pub cell: u32,
    /// The place in [`WebGame::journal`] of the last text of the request.
    pub entry: u32,
    pub done: bool,
}

/// The world map of the current game.
#[wasm_bindgen(getter_with_clone)]
pub struct WorldMap {
    /// The cells on each side of the square map.
    pub side: u32,
    /// `side` × `side` cells, row by row from the top left.
    pub cells: Vec<WorldMapCell>,
    /// The cell of the hero: column, row, and place in `cells`.
    pub hero_x: u32,
    pub hero_y: u32,
    pub hero_cell: u32,
    /// The player has the map item: before that, the map button does nothing.
    pub has_map: bool,
}

/// One cell of [`WorldMap`].
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct WorldMapCell {
    /// The zone of the cell; none for a cell without a zone.
    pub zone: Option<u16>,
    /// The zone kind that the generator asked for.
    pub kind: Option<u16>,
    /// The hero came into the zone, or is in it now.
    pub visited: bool,
    /// The terrain of the zone (see [`WebGame::terrains`]).
    pub terrain: Option<String>,
    /// The mark of the locator icon: `plain`, `town`, `puzzle`, `passage`, `edge`,
    /// `goal`, `unvisited`, `teleporter` or `teleport-target`; none for no icon.
    pub mark: Option<String>,
    /// For `puzzle`: solved; for `passage` and `edge`: open; for `goal`: done.
    pub mark_done: bool,
    /// For `edge`: `up`, `down`, `left` or `right`, the direction of the line.
    pub mark_direction: Option<String>,
    /// The tile that the locator of the original shows now.
    pub locator_tile: Option<u16>,
    /// The text that a click on the cell shows; none when a click shows no text.
    pub text: Option<String>,
    /// The item that the text names, while the cell is not solved.
    pub needed_item: Option<u16>,
    /// The character tiles that talk to the hero in the zone.
    pub people: Vec<u16>,
}

/// A terrain color of the maps.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct TerrainColor {
    pub name: String,
    /// Red, green and blue.
    pub rgb: Vec<u8>,
}

/// A chord of the controls: a control with the modifier keys that must be down with it.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct WebChord {
    /// The stable name, for example `shift+key/KeyW` or `gamepad/south`.
    pub symbol: String,
    /// The text of each key cap in the key style, modifiers first, for example `["⇧",
    /// "W"]`. A gamepad control is one cap.
    pub caps: Vec<String>,
    /// `keyboard` or `gamepad`.
    pub device: String,
}

/// One action of the new user interface with its chords.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct Binding {
    /// The stable name, for example `walk-up` or `select-item-1`.
    pub action: String,
    pub description: String,
    /// Where the action has an effect: `game`, `text` and `journal`.
    pub contexts: Vec<String>,
    pub keyboard: Vec<WebChord>,
    pub gamepad: Vec<WebChord>,
    /// The chord that a prompt shows, for each device family. None for a diagonal walk:
    /// its prompt shows the chords of the two straight walks.
    pub keyboard_prompt: Option<WebChord>,
    pub gamepad_prompt: Option<WebChord>,
    /// The action has its default chords.
    pub is_default: bool,
}

/// Two actions with a context in common have the same chord.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct BindingConflict {
    pub chord: WebChord,
    pub first: String,
    pub second: String,
}

/// A debug tool for the debug panel.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct WebDebugTool {
    pub name: String,
    pub description: String,
}

#[wasm_bindgen]
impl WebGame {
    /// `classic` (the window of the original, [`WebGame::picture`]) or `modern` (the new
    /// user interface).
    #[must_use]
    pub fn ui_mode(&self) -> String {
        ui_mode_name(self.play.ui_mode()).to_owned()
    }

    /// Sets the user interface: `classic` or `modern`. The controls of the keyboard and the
    /// gamepads change with it, and the selected item goes back.
    ///
    /// # Errors
    /// Returns an error for another name.
    pub fn set_ui_mode(&mut self, name: &str) -> Result<(), JsError> {
        let mode = [UiMode::Classic, UiMode::Modern]
            .into_iter()
            .find(|&mode| ui_mode_name(mode) == name)
            .ok_or_else(|| JsError::new(&format!("no user interface {name}")))?;
        self.play.set_ui_mode(mode);
        Ok(())
    }

    /// The width and the height of a tile, in pixels: 32.
    #[must_use]
    pub fn tile_size() -> u32 {
        count(TILE_SIZE)
    }

    /// The width and the height of [`WebGame::play_area`]: 288 (9 tiles).
    #[must_use]
    pub fn play_area_size() -> u32 {
        u32::try_from(PLAY_AREA.width()).unwrap_or(0)
    }

    /// The width and the height of [`WebGame::play_area_ring`]: 352 (11 tiles).
    #[must_use]
    pub fn ring_size() -> u32 {
        count(RING_SIZE)
    }

    /// The play area alone: the zone, the locator map or the start-up image. With
    /// `with_text` the text bubble of the original shows in it; without, the page shows
    /// [`Hud::text`] itself.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn play_area(&self, with_text: bool) -> Result<Picture, JsError> {
        Picture::new(self.play.play_area(with_text)?)
    }

    /// [`WebGame::play_area`] with a ring of one tile around it: the play area is at
    /// (32, 32). A ring pixel that shows nothing is transparent black: the page fills it
    /// (fog, a wall, or a corner tile mirrored from the next ring tiles).
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn play_area_ring(&self, with_text: bool) -> Result<RingPicture, JsError> {
        let ring = self.play.play_area_ring(with_text)?;
        let picture = Picture::new(ring.picture)?;
        Ok(RingPicture {
            width: picture.width,
            height: picture.height,
            rgba: picture.rgba,
            style: ring_style_name(ring.style).to_owned(),
            zone: ring.zone.map(|zone| RingZone {
                left: zone.left,
                top: zone.top,
                right: zone.right,
                bottom: zone.bottom,
                edge_up: edge_name(zone.edges.up).to_owned(),
                edge_down: edge_name(zone.edges.down).to_owned(),
                edge_left: edge_name(zone.edges.left).to_owned(),
                edge_right: edge_name(zone.edges.right).to_owned(),
            }),
        })
    }

    /// Gives a mouse event at (`x`, `y`), a pixel of [`WebGame::play_area`], as
    /// [`WebGame::pointer`] gives one at a pixel of [`WebGame::picture`]. Returns whether
    /// `action` is a name of [`PointerAction::NAMES`].
    pub fn play_area_pointer(&mut self, action: &str, x: i32, y: i32, time_ms: f64) -> bool {
        let Some(action) = PointerAction::from_name(action) else {
            return false;
        };
        self.play.pointer(PointerEvent {
            device: Device::MOUSE,
            action,
            x: x + PLAY_AREA.left,
            y: y + PLAY_AREA.top,
            time: duration(time_ms),
        });
        self.take_requests();
        true
    }

    /// In the mode `modern`: walks the hero to the tile under (`x`, `y`), a pixel of
    /// [`WebGame::play_area`], with the steps of the held mouse button. The walk ends at
    /// the tile, at a bump, when the hero cannot go on, at a text, at a zone change, and
    /// at new input (a key, a pad button, a pointer event, `walk_to`, `cancel_walk`).
    pub fn walk_to(&mut self, x: i32, y: i32, time_ms: f64) {
        self.play.walk_to(x, y, duration(time_ms));
        self.take_requests();
    }

    /// Ends the walk of [`WebGame::walk_to`].
    pub fn cancel_walk(&mut self) {
        self.play.cancel_walk();
    }

    /// The window parts other than the play area.
    #[must_use]
    pub fn hud(&self) -> Hud {
        let hud = self.play.hud();
        let item = |index: usize, item: u16| self.item(index, item);
        Hud {
            health_level: hud.health_level,
            health_points: hud.health_points,
            weapon: hud.weapon,
            inventory: hud
                .inventory
                .iter()
                .enumerate()
                .map(|(index, &tile)| item(index, tile))
                .collect(),
            inventory_scroll: hud.inventory_scroll,
            selected: hud
                .selected
                .map(|selected| item(selected.index, selected.item)),
            arrow_up: hud.arrows.up,
            arrow_down: hud.arrows.down,
            arrow_left: hud.arrows.left,
            arrow_right: hud.arrows.right,
            score: hud.score,
            text: hud.text.map(|text| TextBubble {
                text: text.text,
                anchor_x: text.anchor_x,
                anchor_y: text.anchor_y,
                scroll: count(text.scroll),
                last_scroll: count(text.last_scroll),
            }),
            found_item: hud.found_item,
            carried: hud.carried.map(|carried| CarriedItem {
                item: carried.item,
                x: carried.x,
                y: carried.y,
            }),
            map: hud.map,
            ended: hud.ended.map(|end| {
                match end {
                    GameEnd::Won => "won",
                    GameEnd::Lost => "lost",
                }
                .to_owned()
            }),
            dialog: hud.dialog.unwrap_or_default(),
            paused: self.play.paused(),
        }
    }

    /// The game is paused ("Pausa", the action `pause`).
    #[must_use]
    pub fn paused(&self) -> bool {
        self.play.paused()
    }

    /// The tile of `item` (32 × 32 pixels), with transparent pixels where the game draws
    /// nothing. Each tile works, also the tile of a speaker or of a person of the map.
    ///
    /// # Errors
    /// Returns an error when the tile does not exist.
    pub fn item_picture(&self, item: u16) -> Result<Picture, JsError> {
        Picture::new(self.play.item_picture(item)?)
    }

    /// The name of the tile `item` in the game data; empty when it has none.
    #[must_use]
    pub fn item_name(&self, item: u16) -> String {
        self.play.item_name(item).to_owned()
    }

    /// In the mode `modern`: selects the inventory item at `index`, or puts it back when
    /// it is the selected item.
    pub fn select_item(&mut self, index: u32) {
        self.play.select_item(place(index));
    }

    pub fn deselect_item(&mut self) {
        self.play.deselect_item();
    }

    /// Selects the item after the selected item, around the end of the inventory (the
    /// action `next-item`).
    pub fn select_next_item(&mut self, time_ms: f64) {
        self.tap(UiAction::NextItem, time_ms);
    }

    /// Selects the item before the selected item, around the start of the inventory (the
    /// action `previous-item`).
    pub fn select_previous_item(&mut self, time_ms: f64) {
        self.tap(UiAction::PreviousItem, time_ms);
    }

    /// Uses the selected item at (`x`, `y`), a pixel of [`WebGame::play_area`]. Without a
    /// selected item nothing happens: give the click to [`WebGame::play_area_pointer`].
    pub fn use_selected_at(&mut self, x: i32, y: i32, time_ms: f64) {
        self.play.use_selected_at(x, y, duration(time_ms));
        self.take_requests();
    }

    /// Uses the selected item on the hero.
    pub fn use_selected_on_hero(&mut self, time_ms: f64) {
        self.play.use_selected_on_hero(duration(time_ms));
        self.take_requests();
    }

    /// Uses the inventory item at `index` at (`x`, `y`), a pixel of
    /// [`WebGame::play_area`]: the end of a drag of the item.
    pub fn use_item_at(&mut self, index: u32, x: i32, y: i32, time_ms: f64) {
        self.play.use_item_at(place(index), x, y, duration(time_ms));
        self.take_requests();
    }

    /// Uses the inventory item at `index` on the hero.
    pub fn use_item_on_hero(&mut self, index: u32, time_ms: f64) {
        self.play.use_item_on_hero(place(index), duration(time_ms));
        self.take_requests();
    }

    /// Starts (`down`) or ends the action `name` of [`WebGame::bindings`], as its control
    /// does: for the buttons of the page, for example the walk pad and the attack button
    /// of a touch screen. Hold actions (walk, push) last until the end. Returns whether an
    /// action has the name.
    pub fn ui_action(&mut self, name: &str, down: bool, time_ms: f64) -> bool {
        let Some(action) = UiAction::from_name(name) else {
            return false;
        };
        self.play.input(Transition {
            device: PAGE,
            action: action.play_action(),
            change: if down { Change::Down } else { Change::Up },
            time: duration(time_ms),
        });
        self.take_requests();
        true
    }

    /// The number of texts in the journal: it changes when a text comes, and goes to 0 at
    /// a new world.
    #[must_use]
    pub fn journal_len(&self) -> u32 {
        count(self.play.journal().len())
    }

    /// Each text bubble of the current game, oldest first.
    #[must_use]
    pub fn journal(&self) -> Vec<JournalLine> {
        self.play.journal().iter().map(journal_line).collect()
    }

    /// The requests of gate puzzles in the journal, newest first, each with the state of
    /// its puzzle now.
    #[must_use]
    pub fn journal_requests(&self) -> Vec<JournalRequest> {
        self.play
            .journal_requests()
            .into_iter()
            .map(|request| JournalRequest {
                cell: count(request.cell),
                entry: count(request.entry),
                done: request.done,
            })
            .collect()
    }

    /// The current game comes from a world file without the journal of the port (for
    /// example, a file of the original game): the page shows a short note.
    #[must_use]
    pub fn opened_without_journal(&self) -> bool {
        self.play.opened_without_journal()
    }

    /// The page shows the journal, or not: the journal actions then have an effect, and
    /// the game pauses while it shows (as for [`WebGame::set_overlay_open`]).
    pub fn set_journal_open(&mut self, open: bool) {
        self.play.set_journal_open(open);
    }

    /// The page shows the options or the map over the game, or not. The game pauses while
    /// a screen or the journal shows. This pause is not "Pausa": `paused` does not change,
    /// and a pause of the action `pause` stays after the screen closes.
    pub fn set_overlay_open(&mut self, open: bool, time_ms: f64) {
        self.play.set_overlay_open(open, duration(time_ms));
    }

    /// The player has the map item. Before that, the map button is disabled and the
    /// action `map` does not come from [`WebGame::take_ui_actions`].
    #[must_use]
    pub fn has_map(&self) -> bool {
        self.play.has_map()
    }

    /// The debug tool `reveal-map` is on: [`WebGame::world_map`] shows each cell with a
    /// zone as visited.
    #[must_use]
    pub fn map_revealed(&self) -> bool {
        self.play.map_revealed()
    }

    /// The world map of the current game; none on the start-up image, and for a game
    /// that started in a zone.
    pub fn world_map(&mut self) -> Option<WorldMap> {
        let map = self.play.world_map()?;
        let cells = map
            .cells
            .iter()
            .map(|cell| self.world_map_cell(cell))
            .collect();
        Some(WorldMap {
            side: count(da_engine::generator::SIDE),
            cells,
            hero_x: count(map.hero.x),
            hero_y: count(map.hero.y),
            hero_cell: count(map.hero.index()),
            has_map: map.has_map,
        })
    }

    /// A small picture of `zone` as the game data has it: `pixels_per_tile` ×
    /// `pixels_per_tile` pixels for each tile (1 to 32), each the mean color of its part
    /// of the tile. None when the zone does not exist.
    #[must_use]
    pub fn zone_miniature(&self, zone: u16, pixels_per_tile: u32) -> Option<Picture> {
        let picture = self.play.zone_miniature(zone, place(pixels_per_tile))?;
        Picture::new(picture).ok()
    }

    /// The terrain of `zone` (`forest`, `scrub`, `sand` or `water`), from the mean color of
    /// its tiles.
    /// None when the zone does not exist.
    pub fn zone_terrain(&mut self, zone: u16) -> Option<String> {
        self.terrain(zone).map(|terrain| terrain.name().to_owned())
    }

    /// The terrain colors of the maps.
    #[must_use]
    pub fn terrains() -> Vec<TerrainColor> {
        Terrain::ALL
            .into_iter()
            .map(|terrain| TerrainColor {
                name: terrain.name().to_owned(),
                rgb: terrain.rgb().to_vec(),
            })
            .collect()
    }

    /// The actions of the new user interface with their chords, in the order of a list
    /// for the player. `key_style` is `names` (style B: Esc, Enter, Shift) or
    /// `mac-symbols` (style D: ⎋ ↩ ⇧); `gamepad_id` is the W3C `Gamepad.id` of the
    /// gamepad whose button names show, or empty for names by place.
    ///
    /// # Errors
    /// Returns an error for another key style.
    pub fn bindings(&self, key_style: &str, gamepad_id: &str) -> Result<Vec<Binding>, JsError> {
        let styles = Styles::new(key_style, gamepad_id)?;
        let table = self.play.binding_table();
        Ok(table
            .entries()
            .map(|(action, chords)| {
                let of_kind = |kind| {
                    chords
                        .iter()
                        .filter(|chord| chord.control.kind() == kind)
                        .map(|&chord| styles.chord(chord))
                        .collect()
                };
                let prompt = |kind| {
                    table
                        .prompt_chord(action, kind)
                        .map(|chord| styles.chord(chord))
                };
                Binding {
                    action: action.name(),
                    description: action.description(),
                    contexts: action
                        .contexts()
                        .iter()
                        .map(|&context| context_name(context).to_owned())
                        .collect(),
                    keyboard: of_kind(ControlKind::Keyboard),
                    gamepad: of_kind(ControlKind::Gamepad),
                    keyboard_prompt: prompt(ControlKind::Keyboard),
                    gamepad_prompt: prompt(ControlKind::Gamepad),
                    is_default: table.is_default(action),
                }
            })
            .collect())
    }

    /// Gives the action `action` the chords with the stable names `symbols`, in this
    /// order; the profile keeps them.
    ///
    /// # Errors
    /// Returns an error, and changes nothing, for an unknown action or chord name.
    pub fn set_binding(&mut self, action: &str, symbols: Vec<String>) -> Result<(), JsError> {
        let action = ui_action(action)?;
        let chords = symbols
            .into_iter()
            .map(|symbol| {
                Chord::from_symbol(&symbol)
                    .ok_or_else(|| JsError::new(&format!("no chord {symbol}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.play.set_ui_binding(action, &chords);
        Ok(())
    }

    /// Gives the action `action` its default chords again.
    ///
    /// # Errors
    /// Returns an error for an unknown action.
    pub fn reset_binding(&mut self, action: &str) -> Result<(), JsError> {
        self.play.reset_ui_binding(ui_action(action)?);
        Ok(())
    }

    /// Gives all actions their default chords again.
    pub fn reset_bindings(&mut self) {
        self.play.reset_ui_bindings();
    }

    /// Each pair of actions that have a chord and a context in common.
    ///
    /// # Errors
    /// Returns an error for an unknown key style (see [`WebGame::bindings`]).
    pub fn binding_conflicts(
        &self,
        key_style: &str,
        gamepad_id: &str,
    ) -> Result<Vec<BindingConflict>, JsError> {
        let styles = Styles::new(key_style, gamepad_id)?;
        Ok(self
            .play
            .binding_table()
            .conflicts()
            .into_iter()
            .map(|conflict| BindingConflict {
                chord: styles.chord(conflict.chord),
                first: conflict.first.name(),
                second: conflict.second.name(),
            })
            .collect())
    }

    /// The chord of a key event, for a settings row that waits for a key: `code` is the
    /// W3C `KeyboardEvent.code`, with the state of Ctrl and Shift. A Shift or Ctrl key
    /// is the control of the chord, not its modifier (Push is Shift). None for a key that
    /// the game does not know.
    ///
    /// # Errors
    /// Returns an error for an unknown key style (see [`WebGame::bindings`]).
    pub fn key_chord(
        code: &str,
        ctrl: bool,
        shift: bool,
        key_style: &str,
    ) -> Result<Option<WebChord>, JsError> {
        let styles = Styles::new(key_style, "")?;
        Ok(KeyCode::from_code(code).map(|key| {
            let shift_key = matches!(key, KeyCode::ShiftLeft | KeyCode::ShiftRight);
            let ctrl_key = matches!(key, KeyCode::ControlLeft | KeyCode::ControlRight);
            styles.chord(Chord {
                modifiers: KeyModifiers {
                    ctrl: ctrl && !ctrl_key,
                    shift: shift && !shift_key,
                },
                control: Control::Key(key),
            })
        }))
    }

    /// The chord of the button `button` of the W3C standard gamepad mapping (its index in
    /// `Gamepad.buttons`), with the names of the gamepad `gamepad_id`. None for an index
    /// out of the mapping.
    #[must_use]
    pub fn gamepad_chord(button: u32, gamepad_id: &str) -> Option<WebChord> {
        let styles = Styles {
            key: KeyStyle::Names,
            gamepad: GamepadStyle::from_name(gamepad_id),
        };
        STANDARD_BUTTONS
            .get(place(button))
            .map(|&button| styles.chord(Chord::new(Control::Gamepad(button))))
    }

    /// The caps of the chord with the stable name `symbol` (see [`WebGame::bindings`]).
    ///
    /// # Errors
    /// Returns an error for an unknown chord name or key style.
    pub fn chord(symbol: &str, key_style: &str, gamepad_id: &str) -> Result<WebChord, JsError> {
        let chord = Chord::from_symbol(symbol)
            .ok_or_else(|| JsError::new(&format!("no chord {symbol}")))?;
        Ok(Styles::new(key_style, gamepad_id)?.chord(chord))
    }

    /// Debug mode: in the mode `modern`, the debug keys (with Ctrl+Shift) work only in
    /// debug mode. The profile does not keep it.
    #[must_use]
    pub fn debug_mode(&self) -> bool {
        self.play.debug_mode()
    }

    pub fn set_debug_mode(&mut self, on: bool) {
        self.play.set_debug_mode(on);
    }

    /// The debug tools, for the buttons of the debug panel.
    #[must_use]
    pub fn debug_tools() -> Vec<WebDebugTool> {
        DebugTool::all()
            .into_iter()
            .map(|tool| WebDebugTool {
                name: tool.name(),
                description: tool.description(),
            })
            .collect()
    }

    /// Does the debug tool `name` of [`WebGame::debug_tools`], also out of debug mode.
    /// Returns false, and does nothing, for an unknown name.
    pub fn debug_action(&mut self, name: &str, time_ms: f64) -> bool {
        let done = self.play.debug_action(name, duration(time_ms));
        self.take_requests();
        done
    }

    /// Where the actions have an effect now: `game`, `text` (a text or a dialog is open)
    /// or `journal`.
    #[must_use]
    pub fn ui_context(&self) -> String {
        context_name(self.play.ui_context()).to_owned()
    }

    /// The names of the actions for the page to do (for example `journal`, `options`,
    /// `scroll-down`, `journal-next-page`) that started since the last call, in order.
    pub fn take_ui_actions(&mut self) -> Vec<String> {
        self.play
            .take_ui_actions()
            .into_iter()
            .map(UiAction::name)
            .collect()
    }
}

impl WebGame {
    fn item(&self, index: usize, item: u16) -> Item {
        let kind = self.play.item_kind(item);
        Item {
            index: count(index),
            tile: item,
            name: self.play.item_name(item).to_owned(),
            kind: item_kind_name(kind).to_owned(),
            label: kind.label().to_owned(),
        }
    }

    /// A press and a release of `action`.
    fn tap(&mut self, action: UiAction, time_ms: f64) {
        for change in [Change::Down, Change::Up] {
            self.play.input(Transition {
                device: PAGE,
                action: action.play_action(),
                change,
                time: duration(time_ms),
            });
        }
        self.take_requests();
    }

    /// The terrain of `zone`, kept after the first time: the game data does not change.
    fn terrain(&mut self, zone: u16) -> Option<Terrain> {
        *self
            .terrains
            .entry(zone)
            .or_insert_with(|| self.play.zone_terrain(zone))
    }

    fn world_map_cell(&mut self, cell: &MapCell) -> WorldMapCell {
        let (mark, mark_done, mark_direction) = cell.mark.map_or((None, false, None), mark_parts);
        WorldMapCell {
            zone: cell.zone,
            kind: cell.kind,
            visited: cell.visited,
            terrain: cell
                .zone
                .and_then(|zone| self.terrain(zone))
                .map(|terrain| terrain.name().to_owned()),
            mark: mark.map(str::to_owned),
            mark_done,
            mark_direction: mark_direction.map(str::to_owned),
            locator_tile: cell.locator_tile,
            text: cell.text.clone(),
            needed_item: cell.needed_item,
            people: cell.people.clone(),
        }
    }
}

/// The key style and the gamepad style of the chord caps.
struct Styles {
    key: KeyStyle,
    gamepad: GamepadStyle,
}

impl Styles {
    fn new(key_style: &str, gamepad_id: &str) -> Result<Self, JsError> {
        let key = match key_style {
            "names" => KeyStyle::Names,
            "mac-symbols" => KeyStyle::MacSymbols,
            _ => return Err(JsError::new(&format!("no key style {key_style}"))),
        };
        Ok(Self {
            key,
            gamepad: GamepadStyle::from_name(gamepad_id),
        })
    }

    fn chord(&self, chord: Chord) -> WebChord {
        WebChord {
            symbol: chord.symbol(),
            caps: chord.key_caps(self.key, self.gamepad),
            device: match chord.control.kind() {
                ControlKind::Keyboard => "keyboard",
                ControlKind::Gamepad => "gamepad",
            }
            .to_owned(),
        }
    }
}

fn ui_action(name: &str) -> Result<UiAction, JsError> {
    UiAction::from_name(name).ok_or_else(|| JsError::new(&format!("no action {name}")))
}

fn journal_line(entry: &JournalEntry) -> JournalLine {
    let (speaker, speaker_id) = match entry.speaker {
        Speaker::Hero => ("hero", None),
        Speaker::Character(number) => ("character", Some(number)),
        Speaker::Tile(tile) => ("tile", Some(tile)),
        Speaker::Unknown => ("unknown", None),
    };
    JournalLine {
        sequence: entry.sequence,
        talk: entry.talk,
        zone: entry.zone,
        map_cell: entry.map_cell.map(count),
        speaker: speaker.to_owned(),
        speaker_id,
        name: entry.name.clone(),
        text: entry.text.clone(),
        request: entry.request,
    }
}

/// The name, the done state and the direction of a locator mark.
fn mark_parts(mark: CellMark) -> (Option<&'static str>, bool, Option<&'static str>) {
    let (name, done, direction) = match mark {
        CellMark::Plain => ("plain", false, None),
        CellMark::Town => ("town", false, None),
        CellMark::Puzzle { solved } => ("puzzle", solved, None),
        CellMark::Passage { open } => ("passage", open, None),
        CellMark::Edge { direction, open } => ("edge", open, Some(direction_name(direction))),
        CellMark::Goal { done } => ("goal", done, None),
        CellMark::Unvisited => ("unvisited", false, None),
        CellMark::Teleporter => ("teleporter", false, None),
        CellMark::TeleportTarget => ("teleport-target", false, None),
    };
    (Some(name), done, direction)
}

fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Up => "up",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Right => "right",
    }
}

fn ui_mode_name(mode: UiMode) -> &'static str {
    match mode {
        UiMode::Classic => "classic",
        UiMode::Modern => "modern",
    }
}

fn ring_style_name(style: RingStyle) -> &'static str {
    match style {
        RingStyle::Fog => "fog",
        RingStyle::ZoneChange => "zone-change",
        RingStyle::BlackBars => "black-bars",
        RingStyle::Empty => "empty",
    }
}

fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::ZoneContinues => "zone-continues",
        Edge::NextZone => "next-zone",
        Edge::Wall => "wall",
        Edge::Closed => "closed",
    }
}

fn context_name(context: UiContext) -> &'static str {
    match context {
        UiContext::Game => "game",
        UiContext::Text => "text",
        UiContext::Journal => "journal",
    }
}

fn item_kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Weapon => "weapon",
        ItemKind::Consumable => "consumable",
        ItemKind::Other => "other",
    }
}

/// A count or a place for the page.
fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// A place from the page.
fn place(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
