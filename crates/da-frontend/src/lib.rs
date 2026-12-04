//! What the front ends share. A front end changes its own key events into [`Key`]
//! values and gives them to [`Play`] with their times, shows the picture and the status
//! line, and shows the log lines to the player. The meaning of each key is only here.

pub mod frame_stats;
mod motion;
pub mod toggles;

use std::fmt::Write as _;
use std::time::Duration;

use da_engine::{
    Buttons, Command, DEFAULT_TICK_LENGTH, Event, GameEnd, GameState, MouseAction, MouseEvent,
    Outcome, Point,
};
use da_formats::GameData;
use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::tile::TILE_SIZE;
use da_render::MissingTile;
use da_session::Session;

pub use crate::frame_stats::{FrameRates, FrameStats};
use crate::motion::{Cells, Motion};
pub use crate::toggles::{TOGGLES, Toggle, ToggleInfo, Toggles};

/// The debug text of [`Toggle::FrameStats`] changes at most this often, so that it can
/// be read.
const FRAME_STATS_UPDATE: Duration = Duration::from_millis(250);

/// A picture with 4 bytes (red, green, blue, alpha) for each pixel, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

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
    /// A button of the game. The original game uses the arrows, and Home, Page Up, End
    /// and Page Down for the diagonals, to walk (also the number pad with Num Lock off);
    /// Shift to push and pull; and Space or Insert to attack and to take a found item.
    /// Texts close in a window of their own; the engine closes them with the action
    /// button.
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
    /// Starts a new game in the next or previous zone (N, P).
    NextZone,
    PreviousZone,
    /// Shows the start-up image (H).
    StartupImage,
    /// Turns a toggle on or off (the key of the toggle in [`TOGGLES`]).
    FlipToggle(Toggle),
}

/// The usual keys of all [`Key`] values, for the help text of a front end.
#[must_use]
pub fn key_help() -> String {
    let toggles = TOGGLES.iter().fold(String::new(), |mut text, info| {
        let default = if info.default { "on" } else { "off" };
        let key = info.key.to_ascii_uppercase();
        let _ = write!(
            text,
            ", {key} = {} on or off (default {default})",
            info.name
        );
        text
    });
    format!(
        "arrows, and Home, Page Up, End or Page Down for the diagonals = walk (hold to keep \
         walking; also leave the start-up image), left mouse button = walk towards the \
         cursor, right mouse button = attack, Shift + walk = push and pull, Space = attack, \
         close a text or take a found item (as in the original game), Enter = close a text, \
         Insert or A = attack (with Num Lock off, the number pad walks and 0 attacks), W = \
         equip the next weapon (no inventory check), G = give test items (Hierbabuena, \
         Botiquín, Plátanos, Tequila), I = show the inventory, 1 to 9 = drop that inventory \
         item on the hero, + or - = faster or slower game (tick length 96 to 185 ms, default \
         140 ms, as in the original \"Velocidad del Juego\" option), P or N = previous or next \
         zone, H = start-up image{toggles}"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyChange {
    Down,
    /// The key stays down, and the system sends the key again. A button ignores it: the
    /// engine repeats the last key itself.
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
    toggles: Toggles,
    /// The cells of the hero and the characters before and after the last tick.
    cells_before: Option<Cells>,
    cells_now: Option<Cells>,
    /// The smooth movement at the last [`Play::advance_to`].
    motion: Motion,
    frame_stats: FrameStats,
    /// The debug text of [`Toggle::FrameStats`], and when it changed last.
    frame_stats_text: String,
    frame_stats_time: Option<Duration>,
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
            toggles: Toggles::default(),
            cells_before: None,
            cells_now: None,
            motion: Motion::default(),
            frame_stats: FrameStats::default(),
            frame_stats_text: String::new(),
            frame_stats_time: None,
        }
    }

    /// Records that the front end presents a frame at `now`, of any clock that has a
    /// precision of a millisecond or better. Call it once for each frame, before
    /// [`Play::advance_to`].
    pub fn count_frame(&mut self, now: Duration) {
        self.frame_stats.record(now);
        if !self.toggles.is_on(Toggle::FrameStats) {
            return;
        }
        let due = self
            .frame_stats_time
            .is_none_or(|time| now.saturating_sub(time) >= FRAME_STATS_UPDATE);
        if !due {
            return;
        }
        self.frame_stats_time = Some(now);
        let text = self.frame_stats.rates().map_or_default(|rates| {
            format!(
                "fps {:.1}  avg {:.1}  1% low {:.1}",
                rates.now, rates.average, rates.one_percent_low
            )
        });
        if text != self.frame_stats_text {
            self.frame_stats_text = text;
            self.redraw = true;
        }
    }

    #[must_use]
    pub fn frame_rates(&self) -> Option<FrameRates> {
        self.frame_stats.rates()
    }

    #[must_use]
    pub fn toggles(&self) -> Toggles {
        self.toggles
    }

    pub fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        self.toggles.set(toggle, on);
        self.redraw = true;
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
        self.cells_before = None;
        self.cells_now = Some(Cells::of(&state.world));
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
        let motion = self.current_motion();
        if motion != self.motion {
            self.motion = motion;
            self.redraw = true;
        }
        std::mem::take(&mut self.redraw)
    }

    /// With [`Toggle::SmoothMovement`], the motion of the hero and the characters for the
    /// part of the tick that went by.
    fn current_motion(&self) -> Motion {
        match (&self.session, &self.cells_before, &self.cells_now) {
            (Some(session), Some(before), Some(now))
                if self.toggles.is_on(Toggle::SmoothMovement) =>
            {
                Motion::between(before, now, session.tick_progress())
            }
            _ => Motion::default(),
        }
    }

    /// Gives a mouse message at `time` of the front-end clock, with the cursor at pixel
    /// (`x`, `y`) of [`Play::picture`]. Nothing happens on the start-up image.
    pub fn mouse(&mut self, action: MouseAction, x: i32, y: i32, time: Duration) {
        let Some(session) = &mut self.session else {
            return;
        };
        let zone = session.state().world.current_zone();
        let (left, top) = da_render::zone_origin(zone.width * TILE_SIZE, zone.height * TILE_SIZE);
        let pixel = |origin: usize| i32::try_from(origin).unwrap_or(i32::MAX);
        let at = Point {
            x: x.saturating_sub(pixel(left)),
            y: y.saturating_sub(pixel(top)),
        };
        // As for a key: the ticks that were due before the message run first.
        let outcomes = session.advance_to(&self.game, time);
        session.mouse(MouseEvent { action, at });
        self.report(&outcomes);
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
    pub fn picture(&self) -> Result<Picture, MissingTile> {
        let (image, palette) = match &self.session {
            None => (self.game.startup_image.clone(), self.game.palette.clone()),
            Some(session) => {
                let mut scene = session.scene(&self.game);
                let shifts = self.motion.apply(&mut scene);
                (
                    da_render::frame_shifted(&self.game, &scene, &shifts)?,
                    da_render::scene_palette(&self.game, &scene),
                )
            }
        };
        let mut rgba = image.to_rgba(&palette);
        if self.toggles.is_on(Toggle::FrameStats) && !self.frame_stats_text.is_empty() {
            let lines = std::slice::from_ref(&self.frame_stats_text);
            da_render::draw_debug_lines(&mut rgba, image.width, lines);
        }
        Ok(Picture {
            width: image.width,
            height: image.height,
            rgba,
        })
    }

    fn button(&mut self, button: Buttons, change: KeyChange, time: Duration) {
        let Some(session) = &mut self.session else {
            const WALK_KEYS: [Buttons; 8] = [
                Buttons::UP,
                Buttons::DOWN,
                Buttons::LEFT,
                Buttons::RIGHT,
                Buttons::UP_LEFT,
                Buttons::UP_RIGHT,
                Buttons::DOWN_LEFT,
                Buttons::DOWN_RIGHT,
            ];
            if change == KeyChange::Down && WALK_KEYS.contains(&button) {
                self.start_or_log(self.zone);
            }
            return;
        };
        // The ticks that were due before the event run first, so that the event reaches
        // the first tick after it.
        let outcomes = session.advance_to(&self.game, time);
        match change {
            KeyChange::Down => session.press(button),
            KeyChange::Repeat => {}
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
            Key::FlipToggle(toggle) => {
                let on = !self.toggles.is_on(toggle);
                self.toggles.set(toggle, on);
                self.log
                    .push(format!("{toggle}: {}", if on { "on" } else { "off" }));
            }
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
            Key::Button(_)
            | Key::StartupImage
            | Key::NextZone
            | Key::PreviousZone
            | Key::FlipToggle(_) => {}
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
            if let Command::Tick(_) = outcome.command {
                self.cells_before = self.cells_now.take();
                self.cells_now = Some(Cells::of(&outcome.state.world));
            }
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
    use da_formats::tile::TILE_SIZE;
    use da_render::Shift;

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
    fn smooth_movement_draws_the_hero_between_the_two_cells_of_a_step() {
        let mut play = playing();
        play.key(
            Key::FlipToggle(Toggle::SmoothMovement),
            KeyChange::Down,
            Duration::ZERO,
        );
        assert_eq!(play.take_log(), ["smooth-movement: on"]);
        let mut time = Duration::from_secs(1);
        // The entry script of the zone runs first; the hero cannot walk then.
        for _ in 0..=10 {
            play.advance_to(time);
            time += TICK;
        }
        // A step through a door changes the zone; the test needs a step inside a zone.
        let arrows = [Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT, Buttons::UP];
        let step = arrows.into_iter().cycle().take(40).find(|&arrow| {
            let before = play.cells_now.clone();
            // The release of a key before the tick stops the walk, so it comes after it.
            play.key(Key::Button(arrow), KeyChange::Down, time);
            time += TICK;
            play.advance_to(time);
            play.key(Key::Button(arrow), KeyChange::Up, time);
            let (Some(before), Some(now)) = (before, &play.cells_now) else {
                return false;
            };
            before.zone == now.zone && before.hero != now.hero
        });
        let step = step.expect("the hero can walk in a test zone");
        let full = TILE_SIZE.cast_signed();
        let expected = |part: isize| match step {
            Buttons::UP => Shift { x: 0, y: part },
            Buttons::DOWN => Shift { x: 0, y: -part },
            Buttons::LEFT => Shift { x: part, y: 0 },
            _ => Shift { x: -part, y: 0 },
        };
        assert_eq!(play.motion.hero, expected(full), "right after the tick");
        play.advance_to(time + TICK / 4);
        // The curve starts slowly: after 1/4 of the tick, 5/32 of the step is done.
        assert_eq!(play.motion.hero, expected(27), "a quarter of a tick later");
        assert!(play.advance_to(time + TICK / 2), "the picture changes");
        assert_eq!(play.motion.hero, expected(full / 2), "half a tick later");
        play.set_toggle(Toggle::SmoothMovement, false);
        play.advance_to(time + TICK / 2);
        assert_eq!(play.motion.hero, Shift::NONE, "without the toggle");
    }

    #[test]
    fn frame_stats_make_a_text_only_with_the_toggle() {
        // The test game has no hero tiles, so this test checks the text, not the picture;
        // `da-render` checks the drawing of the text.
        let mut play = playing();
        let mut now = Duration::ZERO;
        for _ in 0..30 {
            now += Duration::from_millis(10);
            play.count_frame(now);
            play.advance_to(now);
        }
        assert_eq!(play.frame_stats_text, "", "no text without the toggle");
        assert!(
            play.frame_rates()
                .is_some_and(|rates| (rates.average - 100.0).abs() < 0.01)
        );
        play.set_toggle(Toggle::FrameStats, true);
        play.advance_to(now);
        now += Duration::from_millis(10);
        play.count_frame(now);
        assert!(play.advance_to(now), "the new text needs a new picture");
        assert_eq!(play.frame_stats_text, "fps 100.0  avg 100.0  1% low 100.0");
        now += Duration::from_millis(10);
        play.count_frame(now);
        assert!(
            !play.advance_to(now),
            "the text changes at most every 250 ms"
        );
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
