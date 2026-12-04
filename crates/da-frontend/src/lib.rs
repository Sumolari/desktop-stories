//! What the front ends share. A front end changes its own key events into [`Key`]
//! values and gives them to [`Play`] with their times, shows the picture and the status
//! line, and shows the log lines to the player. The meaning of each key is only here.

use std::time::Duration;

use da_engine::{Buttons, Command, DEFAULT_TICK_LENGTH, Event, GameEnd, GameState, Outcome};
use da_formats::GameData;
use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::image::IndexedImage;
use da_render::MissingTile;
use da_session::Session;

/// Seed of the random parts of the game. Fixed, so that two sessions with the same keys
/// play the same.
const SEED: u64 = 0;
/// How much one press of + or - changes the tick length.
const SPEED_STEP: Duration = Duration::from_millis(10);
/// The items of [`Key::TestItems`]: three healing items and one harmful item.
const TEST_ITEMS: [u16; 4] = [696, 1085, 1133, 1038];

/// The keys that mean something to [`Play`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A button of the game. The original game uses the arrows to walk, Shift to push,
    /// Space or Enter for action, and Space or Insert to attack.
    Button(Buttons),
    /// Equips the next weapon of the game (W). It does not check the inventory.
    NextWeapon,
    /// Adds [`TEST_ITEMS`] to the inventory (G).
    TestItems,
    /// Writes the inventory to the log (I).
    Inventory,
    /// Drops the inventory item at this index on the hero (1 to 9).
    DropItem(usize),
    /// Makes the game faster (+) or slower (-).
    Faster,
    Slower,
    /// Starts a new game in the next or previous zone (Page Down, Page Up).
    NextZone,
    PreviousZone,
    /// Shows the start-up image (Home).
    StartupImage,
}

/// The usual keys of all [`Key`] values, for the help text of a front end.
pub const KEY_HELP: &str = "arrows = walk (hold to keep walking; also leave the start-up \
image), Shift + arrow = push, Space or Enter = close a text or take an item, Insert or A = \
attack, W = equip the next weapon (no inventory check), G = give test items (Hierbabuena, \
Botiquín, Plátanos, Tequila), I = show the inventory, 1 to 9 = drop that inventory item on \
the hero, + or - = faster or slower game (tick length 96 to 185 ms, default 140 ms, as in \
the original \"Velocidad del Juego\" option), Page Up or Page Down = previous or next zone, \
Home = start-up image";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyChange {
    Down,
    /// The key stays down, and the system sends the key again.
    Repeat,
    Up,
}

#[derive(Debug)]
pub struct Play {
    game: GameData,
    /// No session shows the start-up image.
    session: Option<Session>,
    /// The zone of the last game, also when the start-up image shows.
    zone: u16,
    /// The tick length of the last game, for the next game.
    tick_length: Duration,
    /// Lines for the player: texts of the game and results of the keys.
    log: Vec<String>,
    redraw: bool,
}

impl Play {
    /// Shows the start-up image. The arrows then start a game in `first_zone`.
    #[must_use]
    pub fn new(game: GameData, first_zone: u16) -> Self {
        Self {
            game,
            session: None,
            zone: first_zone,
            tick_length: DEFAULT_TICK_LENGTH,
            log: Vec::new(),
            redraw: true,
        }
    }

    #[must_use]
    pub fn game(&self) -> &GameData {
        &self.game
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        u16::try_from(self.game.zones.len().saturating_sub(1)).unwrap_or(u16::MAX)
    }

    /// The zone of the current game, or of the next game when the start-up image shows.
    #[must_use]
    pub fn zone(&self) -> u16 {
        self.zone
    }

    /// Starts a new game in `zone`, with the tick length of the last game.
    ///
    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), String> {
        let mut state = GameState::new(&self.game, zone, SEED)
            .ok_or_else(|| format!("zone {zone} does not exist or has no free cell"))?;
        state.set_tick_length(self.tick_length);
        self.session = Some(Session::new(state));
        self.zone = zone;
        self.redraw = true;
        Ok(())
    }

    /// Gives a key event at `time` of the front-end clock. Returns whether the key means
    /// something here, so that the front end does not also use it (for example to scroll
    /// a page).
    pub fn key(&mut self, key: Key, change: KeyChange, time: Duration) -> bool {
        if let Key::Button(button) = key {
            self.button(button, change, time);
        } else if change == KeyChange::Down {
            self.action(key);
        }
        true
    }

    /// Sets the buttons whose keys are down now, for a front end that can read the
    /// keyboard: then a lost key event, for example when the window lost the focus,
    /// does not leave a button down.
    pub fn set_held(&mut self, buttons: Buttons) {
        if let Some(session) = &mut self.session {
            session.set_held(buttons);
        }
    }

    /// Runs the ticks that are due at `time` of the front-end clock. Returns whether the
    /// picture changed since the last call.
    pub fn advance_to(&mut self, time: Duration) -> bool {
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        std::mem::take(&mut self.redraw)
    }

    /// Drops `item` on the hero before the next tick.
    pub fn drop_item(&mut self, item: u16) {
        if let Some(session) = &mut self.session {
            session.queue(Command::DropItemOnHero { item });
        }
    }

    #[must_use]
    pub fn inventory(&self) -> Vec<u16> {
        self.session
            .as_ref()
            .map_or_default(|session| session.state().world.inventory.clone())
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> &str {
        self.game.tile_names.get(&item).map_or("", String::as_str)
    }

    /// One line about the game: zone, hero cell, health, weapon and tick length.
    #[must_use]
    pub fn status(&self) -> String {
        let Some(session) = &self.session else {
            return "start-up image".to_owned();
        };
        let state = session.state();
        let world = &state.world;
        let weapon = world
            .weapon
            .and_then(|number| self.game.characters.get(&number))
            .map_or("none", |character| character.name.as_str());
        let end = match world.ended {
            None => "",
            Some(GameEnd::Won) => " · game won",
            Some(GameEnd::Lost) => " · game lost",
        };
        format!(
            "zone {} of {} · hero at {}, {} · health {} · weapon {weapon} · tick {} ms{end}",
            world.zone,
            self.last_zone(),
            world.hero.position.x,
            world.hero.position.y,
            world.health.value(),
            state.tick_length().as_millis(),
        )
    }

    /// The lines for the player since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// The picture of the current page. The game picture is the same as in the videos of
    /// `da-cli render`.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn picture(&self) -> Result<IndexedImage, MissingTile> {
        match &self.session {
            None => Ok(self.game.startup_image.clone()),
            Some(session) => da_render::frame(&self.game, &session.scene(&self.game)),
        }
    }

    fn button(&mut self, button: Buttons, change: KeyChange, time: Duration) {
        let Some(session) = &mut self.session else {
            const ARROWS: [Buttons; 4] =
                [Buttons::UP, Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT];
            if change == KeyChange::Down && ARROWS.contains(&button) {
                self.start_or_log(self.zone);
            }
            return;
        };
        // The ticks that were due before the event run first, so that the event reaches
        // the first tick after it.
        let outcomes = session.advance_to(&self.game, time);
        match change {
            KeyChange::Down | KeyChange::Repeat => session.press(button),
            KeyChange::Up => session.release(button),
        }
        self.report(&outcomes);
    }

    fn action(&mut self, key: Key) {
        self.redraw = true;
        match key {
            Key::StartupImage => self.session = None,
            Key::NextZone => self.start_or_log(self.zone.saturating_add(1).min(self.last_zone())),
            Key::PreviousZone => self.start_or_log(self.zone.saturating_sub(1)),
            _ => self.game_action(key),
        }
    }

    /// The keys that change the current game outside the rules.
    fn game_action(&mut self, key: Key) {
        let Some(session) = &mut self.session else {
            return;
        };
        let state = session.state_mut();
        match key {
            Key::NextWeapon => {
                let line = equip_next_weapon(&self.game, state);
                self.log.push(line);
            }
            Key::TestItems => {
                state.world.inventory.extend(TEST_ITEMS);
                self.log_inventory();
            }
            Key::Inventory => self.log_inventory(),
            Key::DropItem(index) => match state.world.inventory.get(index) {
                Some(&item) => session.queue(Command::DropItemOnHero { item }),
                None => self.log.push(format!("no item {}", index + 1)),
            },
            Key::Faster | Key::Slower => {
                let length = state.tick_length();
                state.set_tick_length(if key == Key::Faster {
                    length.saturating_sub(SPEED_STEP)
                } else {
                    length + SPEED_STEP
                });
                self.tick_length = state.tick_length();
                self.log
                    .push(format!("tick length: {} ms", self.tick_length.as_millis()));
            }
            Key::Button(_) | Key::StartupImage | Key::NextZone | Key::PreviousZone => {}
        }
    }

    fn start_or_log(&mut self, zone: u16) {
        if let Err(error) = self.start(zone) {
            self.log.push(error);
        }
    }

    fn log_inventory(&mut self) {
        let items: Vec<String> = self
            .inventory()
            .iter()
            .enumerate()
            .map(|(index, &item)| format!("{} = {item} {}", index + 1, self.item_name(item)))
            .collect();
        self.log.push(format!("inventory: {}", items.join(", ")));
    }

    fn report(&mut self, outcomes: &[Outcome]) {
        for outcome in outcomes {
            self.redraw = true;
            if let Command::DropItemOnHero { item } = outcome.command {
                let name = self.item_name(item);
                let line = if outcome.events.is_empty() {
                    format!("cannot drop {item} {name} now")
                } else {
                    format!("dropped {item} {name}")
                };
                self.log.push(line);
            }
            let said = outcome
                .events
                .iter()
                .any(|event| matches!(event, Event::Said { .. }));
            if let (true, Some(message)) = (said, &outcome.state.message) {
                self.log
                    .push(format!("{} (press Space or Enter)", message.text));
            }
        }
    }
}

/// Equips the next weapon of the game, after the last one none. Returns a log line.
fn equip_next_weapon(game: &GameData, state: &mut GameState) -> String {
    let weapons: Vec<(u16, u16)> = game
        .characters
        .iter()
        .filter(|(_, character)| character.kind == CharacterKind::Weapon)
        .filter_map(|(number, character)| Some((*number, character.frames[ITEM_FRAME]?)))
        .collect();
    let next = match state.world.weapon {
        None => weapons.first(),
        Some(current) => weapons
            .iter()
            .skip_while(|(number, _)| *number != current)
            .nth(1),
    };
    if let Some(&(number, item)) = next {
        state.world.equip_weapon(game, item);
        format!("weapon: {}", game.characters[&number].name)
    } else {
        state.world.weapon = None;
        "weapon: none".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use da_engine::{MIN_TICK_LENGTH, test_game};

    use super::*;

    const TICK: Duration = DEFAULT_TICK_LENGTH;

    fn playing() -> Play {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        play
    }

    fn down(play: &mut Play, key: Key) {
        play.key(key, KeyChange::Down, Duration::ZERO);
    }

    #[test]
    fn an_arrow_leaves_the_start_up_image() {
        let mut play = Play::new(test_game::game(), 0);
        assert_eq!(play.status(), "start-up image");
        play.key(
            Key::Button(Buttons::ACTION),
            KeyChange::Down,
            Duration::ZERO,
        );
        assert_eq!(play.status(), "start-up image");
        play.key(Key::Button(Buttons::UP), KeyChange::Down, Duration::ZERO);
        assert!(play.status().starts_with("zone 0 "), "{}", play.status());
        down(&mut play, Key::StartupImage);
        assert_eq!(play.status(), "start-up image");
    }

    #[test]
    fn a_tap_between_two_ticks_reaches_the_next_tick() {
        let mut play = playing();
        let start = Duration::from_secs(3);
        let up = Key::Button(Buttons::UP);
        assert!(play.advance_to(start), "a new game must be drawn");
        play.key(up, KeyChange::Down, start + TICK / 4);
        play.key(up, KeyChange::Up, start + TICK / 2);
        assert!(play.advance_to(start + TICK));
        assert!(!play.advance_to(start + TICK + TICK / 2));
    }

    #[test]
    fn a_drop_is_reported_at_the_next_tick() {
        let mut play = playing();
        play.drop_item(9999);
        play.advance_to(Duration::ZERO);
        play.advance_to(TICK);
        assert_eq!(play.take_log(), ["cannot drop 9999  now"]);
        assert_eq!(play.take_log(), Vec::<String>::new());
        down(&mut play, Key::DropItem(0));
        assert_eq!(play.take_log(), ["no item 1"]);
    }

    #[test]
    fn the_speed_stays_in_the_limits_of_the_original_and_in_the_next_game() {
        let mut play = playing();
        for _ in 0..20 {
            down(&mut play, Key::Faster);
        }
        play.key(Key::Slower, KeyChange::Repeat, Duration::ZERO);
        let fastest = format!("tick {} ms", MIN_TICK_LENGTH.as_millis());
        assert!(play.status().ends_with(&fastest), "{}", play.status());
        play.start(0).unwrap();
        assert!(play.status().ends_with(&fastest), "{}", play.status());
    }

    #[test]
    fn the_zone_keys_stay_in_the_zones_of_the_game() {
        let mut play = playing();
        down(&mut play, Key::PreviousZone);
        assert_eq!(play.zone(), 0);
        down(&mut play, Key::NextZone);
        assert_eq!(play.zone(), play.last_zone());
        assert_eq!(play.take_log(), Vec::<String>::new());
    }
}
