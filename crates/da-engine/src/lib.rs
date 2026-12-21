//! The game state and its rules. This crate does not draw, play sound or read input:
//! the front end calls it and shows the result.
//!
//! [`GameState::apply`] gives the next state from the current state and one [`Command`]:
//! the buttons held during one tick, or an action between two ticks. It uses nothing else
//! (no clock, no global random source), so a start state and a list of commands always
//! give the same run.

mod attack;
mod characters;
mod command;
pub mod controls;
pub mod generator;
pub mod input;
pub mod inventory;
mod items;
pub mod map_overview;
pub mod map_view;
pub mod random;
mod rng;
mod scene;
mod score;
mod script;
mod state;
mod talk;
#[cfg(any(test, feature = "test-support"))]
pub mod test_game;
pub mod timer;
pub mod window;
mod world;
pub mod world_file;

pub use attack::{DEATH_SOUND, Swing, WHIP_ITEM, hit_cells};
pub use command::{Command, OTHER_KEY};
pub use controls::{
    Carried, Controls, EndScreen, Heading, MouseAction, MouseEvent, Point, Pose,
    cell_center_in_view, cell_in_view, view_origin,
};
pub use input::Buttons;
pub use items::{BANANA_TEXT, BANANA_WAVE, takes_item_at};
pub use random::{CRand, RAND_MAX, Random, RandomGenerator, RandomKind, Sequence};
pub use rng::Rng;
pub use scene::{MapScene, Scene, SlideScene, Sprite};
pub use score::ScoreRecord;
pub use script::{
    EntryCheck, Message, Place, ScriptRun, Trigger, WAIT_UNIT, ZONE_CHANGE_TICKS_BEFORE_CHECKS,
    ZONE_CHANGE_TICKS_BETWEEN_CHECKS,
};
pub use state::{
    DEFAULT_TICK_LENGTH, EDGE_SLIDE_STEP_PIXELS, EDGE_SLIDE_STEPS, EdgeSlide, Event, GameState,
    GameStateParts, MAX_TICK_LENGTH, MIN_PROFILE_TICK_LENGTH, MIN_TICK_LENGTH, Outcome,
};
pub use world::SideZones;
pub use world::{
    CharacterBump, DEFAULT_DIFFICULTY, Direction, GameEnd, Health, Hero, MAX_DIFFICULTY,
    MIN_DIFFICULTY, MOST_GAMES_WON, Neighbors, OBJECT_LAYER, PlacedCharacter, Position, Push,
    ROOM_KIND, Shot, Step, World, WorldMap, WorldParts, ZoneChanges, ZoneState, hero_frame,
};
