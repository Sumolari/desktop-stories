//! "Select an item, then use it": the item rule of the new user interface. In
//! [`UiMode::Modern`], a number key or a tap on an inventory item only selects the item.
//! A click in the play area ([`Play::use_selected_at`]) or the "use on the hero" action
//! ([`Play::use_selected_on_hero`]) then uses it. The same key, the same item or Escape
//! puts it back.
//!
//! The game does not change: a use in the play area gives the game the mouse messages of
//! the original for a drag of the item from its inventory list to that point (a click on
//! the row, then a click on the point), and a use on the hero is the drop on the hero of
//! the number keys of [`UiMode::Classic`].

use std::time::Duration;

use da_engine::inventory::{DOWN_BUTTON, UP_BUTTON};
use da_engine::window::{self, INVENTORY, INVENTORY_ROWS, PLAY_AREA, ROW_HEIGHT, Rect};
use da_engine::{Command, GameState, MouseAction, MouseEvent, Point, Position};
use da_formats::GameData;
use da_formats::tile::flags;

use crate::Play;

/// The user interface that the shell shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiMode {
    /// The window of the original: the number keys drop an item on the hero at once.
    #[default]
    Classic,
    /// The new user interface: the number keys and the inventory select an item, and a
    /// second input uses it.
    Modern,
}

/// What a use of an item on the hero does, for the label of the use action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// The tile has [`flags::WEAPON`]: the item equips its weapon.
    Weapon,
    /// The tile has [`flags::HEALING`] or [`flags::HARMFUL`]: the hero takes the item, and
    /// it goes out of the inventory (a healing item stays when the health is full).
    Consumable,
    Other,
}

impl ItemKind {
    /// The kind of `item`, in the order in which the drop on the hero checks the flags.
    #[must_use]
    pub fn of(game: &GameData, item: u16) -> Self {
        let Some(tile) = game.tiles.get(usize::from(item)) else {
            return Self::Other;
        };
        if tile.has(flags::WEAPON) {
            Self::Weapon
        } else if tile.has(flags::HEALING) || tile.has(flags::HARMFUL) {
            Self::Consumable
        } else {
            Self::Other
        }
    }

    /// The text of the use action.
    #[must_use]
    pub fn label(self) -> &'static str {
        da_i18n::text(match self {
            Self::Weapon => "hud-equip",
            Self::Consumable => "hud-take-it",
            Self::Other => "hud-use-it",
        })
    }

    /// The verb of the use action before the item name ("Take BOTIQUÍN", not "Take it
    /// BOTIQUÍN").
    #[must_use]
    pub fn verb(self) -> &'static str {
        da_i18n::text(match self {
            Self::Weapon => "hud-equip",
            Self::Consumable => "hud-take",
            Self::Other => "hud-use",
        })
    }
}

/// The selected inventory item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedItem {
    /// The place of the item in [`crate::Hud::inventory`].
    pub index: usize,
    pub item: u16,
    pub kind: ItemKind,
}

/// The mode and the selection of [`Play`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ItemSelection {
    mode: UiMode,
    /// The place and the tile of the selected item when it was selected.
    selected: Option<(usize, u16)>,
}

impl Play {
    #[must_use]
    pub fn ui_mode(&self) -> UiMode {
        self.selection.mode
    }

    /// Sets the user interface. A change of the mode puts the selected item back.
    pub fn set_ui_mode(&mut self, mode: UiMode) {
        self.audio.quick_theme = mode == UiMode::Modern;
        if mode == UiMode::Modern {
            self.undo_music_guard();
        }
        if mode != self.selection.mode {
            self.selection = ItemSelection {
                mode,
                selected: None,
            };
            self.redraw = true;
        }
    }

    /// What a use of `item` on the hero does.
    #[must_use]
    pub fn item_kind(&self, item: u16) -> ItemKind {
        ItemKind::of(&self.game, item)
    }

    /// The selected item, if it is still in the inventory. When the inventory changed, the
    /// selection follows the item to its new place.
    #[must_use]
    pub fn selected_item(&self) -> Option<SelectedItem> {
        let (index, item) = self.selection.selected?;
        let inventory = &self.session.as_ref()?.state().world.inventory;
        let index = if inventory.get(index) == Some(&item) {
            index
        } else {
            inventory.iter().position(|&each| each == item)?
        };
        Some(SelectedItem {
            index,
            item,
            kind: self.item_kind(item),
        })
    }

    /// In [`UiMode::Modern`]: selects the inventory item at `index`, or puts it back when
    /// it is the selected item. Nothing happens in [`UiMode::Classic`].
    pub fn select_item(&mut self, index: usize) {
        if self.selection.mode != UiMode::Modern {
            return;
        }
        if self
            .selected_item()
            .is_some_and(|selected| selected.index == index)
        {
            self.deselect_item();
            return;
        }
        match self.inventory().get(index) {
            Some(&item) => {
                self.selection.selected = Some((index, item));
                self.redraw = true;
            }
            None => self.log.push(format!("no item {}", index + 1)),
        }
    }

    /// Puts the selected item back.
    pub fn deselect_item(&mut self) {
        if self.selection.selected.take().is_some() {
            self.redraw = true;
        }
    }

    /// In [`UiMode::Modern`]: uses the selected item at the pixel (`x`, `y`) of
    /// [`Play::play_area`], at `time` of the front-end clock. The selection then goes.
    /// Without a selected item, nothing happens: the shell gives the click to
    /// [`Play::pointer`] then.
    pub fn use_selected_at(&mut self, x: i32, y: i32, time: Duration) {
        if let Some(selected) = self.selected_item() {
            self.use_item_at(selected.index, x, y, time);
        }
    }

    /// In [`UiMode::Modern`]: uses the selected item on the hero, at `time` of the
    /// front-end clock. The selection then goes.
    pub fn use_selected_on_hero(&mut self, time: Duration) {
        if let Some(selected) = self.selected_item() {
            self.use_item_on_hero(selected.index, time);
        }
    }

    /// In [`UiMode::Modern`]: the drop of the inventory item at `index` on the pixel
    /// (`x`, `y`) of [`Play::play_area`], at `time` of the front-end clock. It has the
    /// effect of the drag of the item to that place in the window of the original: on the
    /// hero, next to the hero, or far (sound 8). For the end of a drag of a shell too.
    /// The selection goes.
    pub fn use_item_at(&mut self, index: usize, x: i32, y: i32, time: Duration) {
        if self.selection.mode != UiMode::Modern {
            return;
        }
        self.deselect_item();
        let at = Point { x, y };
        if !PLAY_AREA.contains(window::from_play_area(at)) {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        let state = session.state();
        let line = match state.world.inventory.get(index) {
            None => format!("no item {}", index + 1),
            Some(&item) => {
                let name = self.game.tile_names.get(&item).map_or("", String::as_str);
                let carry = carry_messages(state, index);
                if carries(&self.game, state, &carry, item) {
                    for event in carry.into_iter().chain(click_messages(at)) {
                        session.mouse(event);
                    }
                    format!("use {item} {name}")
                } else {
                    format!("cannot use {item} {name} now")
                }
            }
        };
        self.report(&outcomes);
        self.log.push(line);
    }

    /// In [`UiMode::Modern`]: the drop of the inventory item at `index` on the hero, at
    /// `time` of the front-end clock, as [`crate::Action::DropItem`] in
    /// [`UiMode::Classic`]. A weapon item equips its weapon. The selection goes.
    pub fn use_item_on_hero(&mut self, index: usize, time: Duration) {
        if self.selection.mode != UiMode::Modern {
            return;
        }
        self.deselect_item();
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        let item = session.state().world.inventory.get(index).copied();
        if let Some(item) = item {
            session.queue(Command::DropItemOnHero { item });
        }
        self.report(&outcomes);
        if item.is_none() {
            self.log.push(format!("no item {}", index + 1));
        }
    }

    /// An item that the hero can take lies at the pixel (`x`, `y`) of
    /// [`Play::play_area`]: an item on an item hotspot ([`da_engine::takes_item_at`]),
    /// which the hero takes when he walks onto it, or the found item that blinks on its cell
    /// (the item of Marcus after his speech), which a click takes. For the grab cursor of
    /// the modern UI.
    #[must_use]
    pub fn item_at(&self, x: i32, y: i32) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let state = session.state();
        let world = &state.world;
        let origin = da_engine::view_origin(world.current_zone().width, world.hero.position);
        let cell = |pixel: i32, origin: i32| usize::try_from((pixel + origin) / CELL).ok();
        let (Some(cell_x), Some(cell_y)) = (cell(x, origin.x), cell(y, origin.y)) else {
            return false;
        };
        let at = Position {
            x: cell_x,
            y: cell_y,
        };
        (0..PLAY_AREA_CELLS).contains(&x.div_euclid(CELL))
            && (0..PLAY_AREA_CELLS).contains(&y.div_euclid(CELL))
            && (state.found_item.is_some_and(|(_, cell)| cell == at)
                || da_engine::takes_item_at(world, &self.game, at))
    }

    /// The number key `index` of [`crate::Action::DropItem`] in [`UiMode::Modern`].
    /// Returns false in [`UiMode::Classic`], where the key drops the item.
    pub(crate) fn select_with_key(&mut self, index: usize) -> bool {
        let modern = self.selection.mode == UiMode::Modern;
        if modern {
            self.select_item(index);
        }
        modern
    }
}

/// The play-area pixel of the center of `rect`, a rectangle of window pixels.
fn center(rect: Rect) -> Point {
    window::to_play_area(Point {
        x: rect.left + rect.width() / 2,
        y: rect.top + rect.height() / 2,
    })
}

/// A press and a release of the left button at `at`, after a move there.
fn click_messages(at: Point) -> [MouseEvent; 3] {
    [
        MouseAction::Move,
        MouseAction::LeftDown,
        MouseAction::LeftUp,
    ]
    .map(|action| MouseEvent { action, at })
}

/// The mouse messages that put the inventory item at `index` on the cursor: clicks on
/// the arrows of the scroll bar until the row of the item shows, then a click on the row.
fn carry_messages(state: &GameState, index: usize) -> Vec<MouseEvent> {
    let scroll = usize::from(state.controls.inventory_scroll);
    let first = if index < scroll {
        index
    } else {
        scroll.max((index + 1).saturating_sub(INVENTORY_ROWS))
    };
    let (arrow, steps) = if first < scroll {
        (UP_BUTTON, scroll - first)
    } else {
        (DOWN_BUTTON, first - scroll)
    };
    let press =
        |at| [MouseAction::LeftDown, MouseAction::LeftUp].map(|action| MouseEvent { action, at });
    let mut messages: Vec<MouseEvent> = std::iter::repeat_n(press(center(arrow)), steps)
        .flatten()
        .collect();
    let row = i32::try_from(index - first).unwrap_or(0);
    let row = Rect {
        top: INVENTORY.top + row * ROW_HEIGHT,
        bottom: INVENTORY.top + (row + 1) * ROW_HEIGHT,
        ..INVENTORY
    };
    messages.extend(click_messages(center(row)));
    messages
}

/// The size of a cell in play-area pixels, and the cells across the play area.
const CELL: i32 = 32;
const PLAY_AREA_CELLS: i32 = 9;

/// The `carry` messages put `item` on the cursor in `state`: the game allows the drag
/// now.
fn carries(game: &GameData, state: &GameState, carry: &[MouseEvent], item: u16) -> bool {
    let mut state = state.clone();
    for &event in carry {
        state = state.apply(game, Command::Mouse(event)).state;
    }
    state
        .controls
        .carried
        .is_some_and(|carried| carried.item == item)
}

#[cfg(test)]
mod tests {
    use da_engine::OBJECT_LAYER;
    use da_engine::{Buttons, test_game};
    use da_formats::character::ITEM_FRAME;
    use da_formats::tile::Tile;
    use da_input::{Change, Device, Transition};

    use super::*;
    use crate::Action;

    const WHIP: u16 = 449;
    /// The original heals by 50 with this tile.
    const MINT: u16 = 696;
    const TEQUILA: u16 = 1038;
    const KEY: u16 = 1100;
    const WHIP_WEAPON: u16 = 1;
    const MS: fn(u64) -> Duration = Duration::from_millis;
    /// After the start of the game: the time of the first input of the tests.
    const START: u64 = 5000;

    fn game() -> GameData {
        let mut game = test_game::game();
        let tile = |flags| Tile {
            flags,
            pixels: Box::new([0; da_formats::tile::TILE_PIXELS]),
        };
        game.tiles
            .resize_with(usize::from(KEY) + 1, || tile(flags::ITEM));
        game.tiles[usize::from(WHIP)] = tile(flags::ITEM | flags::WEAPON);
        game.tiles[usize::from(MINT)] = tile(flags::ITEM | flags::HEALING);
        game.tiles[usize::from(TEQUILA)] = tile(flags::ITEM | flags::HARMFUL);
        let mut whip = game.characters[&0].clone();
        whip.frames = [None; da_formats::character::FRAME_COUNT];
        whip.frames[ITEM_FRAME] = Some(WHIP);
        game.characters.insert(WHIP_WEAPON, whip);
        game
    }

    /// A game in normal play, with a hurt hero and `inventory`.
    fn playing(mode: UiMode, inventory: &[u16]) -> Play {
        let mut play = Play::new(game(), 0);
        play.set_ui_mode(mode);
        play.start(0).unwrap();
        for time in (0..START).step_by(20) {
            play.advance_to(MS(time));
        }
        let world = &mut play.session.as_mut().unwrap().state_mut().world;
        world.inventory = inventory.to_vec();
        world.hurt(200);
        play
    }

    fn state(play: &Play) -> &GameState {
        play.session.as_ref().unwrap().state()
    }

    fn health(play: &Play) -> i16 {
        state(play).world.health.value()
    }

    fn tap(play: &mut Play, action: Action) {
        for change in [Change::Down, Change::Up] {
            play.input(Transition {
                device: Device::program(0),
                action,
                change,
                time: MS(START),
            });
        }
    }

    /// Runs the queued commands and a tick.
    fn run(play: &mut Play) {
        play.advance_to(MS(START + 200));
    }

    /// The play-area pixel at the center of the hero cell.
    fn hero_pixel(play: &Play) -> (i32, i32) {
        let state = state(play);
        let hero = state.world.hero.position;
        let origin = da_engine::view_origin(state.world.current_zone().width, hero);
        let center = |cell: usize| i32::try_from(cell).unwrap() * 32 + 16;
        (center(hero.x) - origin.x, center(hero.y) - origin.y)
    }

    /// The hero takes an item on an enabled item hotspot (`da_engine::takes_item_at`); the
    /// same picture with no hotspot is only a part of the scene.
    #[test]
    fn an_item_on_an_item_hotspot_is_under_the_pixels_of_its_cell() {
        let mut play = playing(UiMode::Modern, &[]);
        let (x, y) = hero_pixel(&play);
        let world = &mut play.session.as_mut().unwrap().state_mut().world;
        let hero = world.hero.position;
        let right = Position {
            x: hero.x + 1,
            y: hero.y,
        };
        world
            .zone_state_mut()
            .set_tile(right, OBJECT_LAYER, Some(KEY));
        assert!(!play.item_at(x + 32, y), "no hotspot: a part of the scene");
        let world = &mut play.session.as_mut().unwrap().state_mut().world;
        world
            .zone_state_mut()
            .hotspots
            .push(da_formats::zone_extras::Hotspot {
                kind: 6,
                x: u16::try_from(right.x).unwrap(),
                y: u16::try_from(right.y).unwrap(),
                enabled: 1,
                argument: Some(KEY),
            });
        assert!(play.item_at(x + 32, y));
        assert!(
            play.item_at(x + 16, y - 16),
            "the top left pixel of the cell"
        );
        assert!(!play.item_at(x + 15, y), "the hero cell");
        assert!(!play.item_at(x + 32, y + 300), "out of the play area");
        let world = &mut play.session.as_mut().unwrap().state_mut().world;
        world.zone_state_mut().set_tile(right, OBJECT_LAYER, None);
        assert!(!play.item_at(x + 32, y));
        let state = play.session.as_mut().unwrap().state_mut();
        state.found_item = Some((KEY, right));
        assert!(
            play.item_at(x + 32, y),
            "the found item that blinks on its cell"
        );
    }

    fn selected(play: &Play) -> Option<(usize, u16, &'static str)> {
        play.hud()
            .selected
            .map(|selected| (selected.index, selected.item, selected.kind.label()))
    }

    #[test]
    fn the_kind_of_an_item_gives_the_label_of_its_use() {
        let game = game();
        assert_eq!(ItemKind::of(&game, WHIP), ItemKind::Weapon);
        assert_eq!(ItemKind::of(&game, MINT), ItemKind::Consumable);
        assert_eq!(ItemKind::of(&game, TEQUILA), ItemKind::Consumable);
        assert_eq!(ItemKind::of(&game, KEY), ItemKind::Other);
        assert_eq!(ItemKind::of(&game, 9999), ItemKind::Other);
        let labels = [ItemKind::Weapon, ItemKind::Consumable, ItemKind::Other].map(ItemKind::label);
        assert_eq!(labels, ["Equip", "Take it", "Use it"]);
        let verbs = [ItemKind::Weapon, ItemKind::Consumable, ItemKind::Other].map(ItemKind::verb);
        assert_eq!(verbs, ["Equip", "Take", "Use"]);
    }

    #[test]
    fn the_classic_mode_is_the_default_and_a_number_key_drops_the_item_at_once() {
        let mut play = playing(UiMode::Classic, &[MINT, WHIP]);
        assert_eq!(Play::new(game(), 0).ui_mode(), UiMode::Classic);
        let hurt = health(&play);
        tap(&mut play, Action::DropItem(0));
        assert_eq!(selected(&play), None);
        run(&mut play);
        assert_eq!(health(&play), hurt + 50, "the mint heals");
        assert_eq!(state(&play).world.inventory, [WHIP]);
        play.select_item(0);
        tap(&mut play, Action::UseSelectedItem);
        let (x, y) = hero_pixel(&play);
        play.use_item_at(0, x, y, MS(START));
        play.use_item_on_hero(0, MS(START));
        run(&mut play);
        assert_eq!(selected(&play), None);
        assert_eq!(
            state(&play).world.weapon,
            None,
            "no use in the classic mode"
        );
    }

    #[test]
    fn a_number_key_only_selects_and_the_same_key_or_escape_puts_the_item_back() {
        let mut play = playing(UiMode::Modern, &[MINT, WHIP, KEY]);
        let hurt = health(&play);
        tap(&mut play, Action::DropItem(0));
        run(&mut play);
        assert_eq!(selected(&play), Some((0, MINT, "Take it")));
        assert_eq!(health(&play), hurt, "no use without a second input");
        tap(&mut play, Action::DropItem(1));
        assert_eq!(selected(&play), Some((1, WHIP, "Equip")));
        tap(&mut play, Action::DropItem(1));
        assert_eq!(selected(&play), None, "the same key");
        play.select_item(2);
        assert_eq!(selected(&play), Some((2, KEY, "Use it")));
        play.select_item(2);
        assert_eq!(selected(&play), None, "the same item");
        play.select_item(2);
        tap(&mut play, Action::Button(Buttons::CANCEL));
        assert_eq!(selected(&play), None, "Escape");
        play.select_item(2);
        tap(&mut play, Action::DeselectItem);
        assert_eq!(selected(&play), None);
        tap(&mut play, Action::DropItem(5));
        assert_eq!(selected(&play), None);
        assert!(play.take_log().contains(&"no item 6".to_owned()));
        play.select_item(0);
        play.set_ui_mode(UiMode::Classic);
        play.set_ui_mode(UiMode::Modern);
        assert_eq!(selected(&play), None, "a change of the mode");
        run(&mut play);
        assert_eq!(health(&play), hurt);
        assert_eq!(state(&play).world.weapon, None);
    }

    #[test]
    fn the_use_on_the_hero_takes_a_consumable_and_equips_a_weapon() {
        let mut play = playing(UiMode::Modern, &[MINT, WHIP]);
        let hurt = health(&play);
        tap(&mut play, Action::UseSelectedItem);
        run(&mut play);
        assert_eq!(health(&play), hurt, "nothing is selected");
        play.select_item(0);
        tap(&mut play, Action::UseSelectedItem);
        run(&mut play);
        assert_eq!(health(&play), hurt + 50);
        assert_eq!(state(&play).world.inventory, [WHIP]);
        assert_eq!(selected(&play), None);
        play.select_item(0);
        play.use_selected_on_hero(MS(START + 200));
        play.advance_to(MS(START + 400));
        assert_eq!(state(&play).world.weapon, Some(WHIP_WEAPON));
        assert_eq!(state(&play).world.inventory, [WHIP], "a weapon stays");
        assert_eq!(selected(&play), None);
    }

    #[test]
    fn a_click_in_the_play_area_uses_the_selected_item_there() {
        let mut play = playing(UiMode::Modern, &[KEY, MINT]);
        let hurt = health(&play);
        let (x, y) = hero_pixel(&play);
        play.use_selected_at(x, y, MS(START));
        run(&mut play);
        assert_eq!(health(&play), hurt, "nothing is selected");
        play.select_item(1);
        play.use_selected_at(8 * 32 + 16, 8 * 32 + 16, MS(START));
        run(&mut play);
        assert_eq!(health(&play), hurt, "a far cell");
        assert_eq!(state(&play).world.inventory, [KEY, MINT]);
        assert_eq!(selected(&play), None);
        play.select_item(1);
        play.use_selected_at(-1, y, MS(START));
        run(&mut play);
        assert_eq!(selected(&play), None, "out of the play area");
        assert_eq!(state(&play).world.inventory, [KEY, MINT]);
        play.select_item(1);
        play.use_selected_at(x, y, MS(START));
        run(&mut play);
        assert_eq!(health(&play), hurt + 50, "the hero cell");
        assert_eq!(state(&play).world.inventory, [KEY]);
        assert_eq!(state(&play).controls.carried, None);
        assert_eq!(selected(&play), None, "the selection goes after each use");
    }

    #[test]
    fn a_drop_of_an_item_below_the_rows_that_show_scrolls_the_inventory_first() {
        let mut inventory = [KEY; 9];
        inventory[8] = MINT;
        let mut play = playing(UiMode::Modern, &inventory);
        let hurt = health(&play);
        let (x, y) = hero_pixel(&play);
        play.use_item_at(8, x, y, MS(START));
        run(&mut play);
        assert_eq!(health(&play), hurt + 50);
        assert_eq!(state(&play).world.inventory, [KEY; 8]);
        assert_eq!(
            state(&play).controls.inventory_scroll,
            2,
            "items 2 to 8 show"
        );
        play.session
            .as_mut()
            .unwrap()
            .state_mut()
            .world
            .inventory
            .insert(0, MINT);
        play.use_item_at(0, x, y, MS(START + 200));
        play.advance_to(MS(START + 400));
        assert_eq!(health(&play), hurt + 100, "it scrolls up too");
        assert_eq!(state(&play).controls.inventory_scroll, 0);
    }

    #[test]
    fn no_use_while_a_text_shows_and_the_item_stays() {
        let mut play = playing(UiMode::Modern, &[MINT]);
        let hurt = health(&play);
        play.session.as_mut().unwrap().state_mut().message = Some(da_engine::Message {
            anchor: Point::default(),
            text: "Hola".into(),
            game_dialog: true,
            gives: None,
        });
        let (x, y) = hero_pixel(&play);
        play.select_item(0);
        play.use_selected_at(x, y, MS(START));
        run(&mut play);
        assert_eq!(health(&play), hurt);
        assert!(
            play.take_log()
                .iter()
                .any(|line| line.starts_with("cannot use 696"))
        );
        assert_eq!(state(&play).controls.carried, None);
        assert_eq!(selected(&play), None, "the selection goes after each use");
    }

    #[test]
    fn the_selection_follows_its_item_and_goes_with_it() {
        let mut play = playing(UiMode::Modern, &[KEY, MINT]);
        play.select_item(1);
        let inventory = &mut play.session.as_mut().unwrap().state_mut().world.inventory;
        inventory.remove(0);
        assert_eq!(selected(&play), Some((0, MINT, "Take it")));
        play.session
            .as_mut()
            .unwrap()
            .state_mut()
            .world
            .inventory
            .clear();
        assert_eq!(selected(&play), None);
    }
}
