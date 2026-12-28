//! Conversion between the engine types and the schema types. From the engine to the
//! schema nothing is lost; from the schema to the engine, a missing or bad field is an
//! error that names it.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use da_engine::yoda::{Chain, CharacterMind, YodaMap, YodaState};
use da_engine::{
    Buttons, CRand, Carried, Cheat, Command, Controls, Direction, EdgeSlide, EndScreen, EntryCheck,
    Event, GameEnd, GameState, GameStateParts, Heading, Health, Hero, Message, MouseAction,
    MouseEvent, NextChange, Outcome, PlacedCharacter, Point, Pose, Position, Random, Rng,
    ScoreRecord, ScriptRun, Sequence, Shot, Swing, Trigger, World, WorldMap, WorldParts,
    ZoneChanges, ZoneState, generator, timer::Timer,
};
use da_formats::zone::{LAYERS, Zone};
use da_formats::zone_extras::Hotspot;

use crate::schema as s;

/// A schema value that does not give a valid engine value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    /// The schema field, for example `world.hero`.
    pub field: &'static str,
    pub problem: &'static str,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.problem)
    }
}

impl std::error::Error for DecodeError {}

type Result<T> = std::result::Result<T, DecodeError>;

fn missing(field: &'static str) -> DecodeError {
    DecodeError {
        field,
        problem: "missing",
    }
}

fn out_of_range(field: &'static str) -> DecodeError {
    DecodeError {
        field,
        problem: "out of range",
    }
}

fn required<T>(value: Option<T>, field: &'static str) -> Result<T> {
    value.ok_or_else(|| missing(field))
}

fn number<T: TryFrom<U>, U>(value: U, field: &'static str) -> Result<T> {
    T::try_from(value).map_err(|_| out_of_range(field))
}

/// For numbers that fit by the rules of the game, such as cells and indexes.
fn wide<T: TryFrom<U> + Bounded, U>(value: U) -> T {
    T::try_from(value).unwrap_or(T::MAX)
}

trait Bounded {
    const MAX: Self;
}

impl Bounded for u32 {
    const MAX: Self = u32::MAX;
}

impl Bounded for u64 {
    const MAX: Self = u64::MAX;
}

// Commands and events.

#[must_use]
pub fn command_to_schema(command: Command) -> s::Command {
    use s::command::Kind;
    s::Command {
        kind: Some(match command {
            Command::Tick(buttons) => Kind::Tick(buttons_to_schema(buttons)),
            Command::DropItemOnHero { item } => Kind::DropItemOnHero(u32::from(item)),
            Command::Press(buttons) => Kind::Press(buttons_to_schema(buttons)),
            Command::Release(buttons) => Kind::Release(buttons_to_schema(buttons)),
            Command::OtherKey { down } => Kind::OtherKey(down),
            Command::Active(active) => Kind::Active(active),
            Command::Pause => Kind::Pause(true),
            Command::Cheat(Cheat::Invincible(on)) => Kind::Invincible(on),
            Command::Cheat(Cheat::JediItems) => Kind::JediItems(true),
            Command::Mouse(event) => Kind::Mouse(s::MouseEvent {
                action: mouse_action_to_schema(event.action).into(),
                at: Some(point_to_schema(event.at)),
            }),
        }),
    }
}

/// # Errors
/// Returns an error when a field is missing or out of range.
pub fn command_from_schema(command: s::Command) -> Result<Command> {
    use s::command::Kind;
    Ok(match required(command.kind, "command")? {
        Kind::Tick(buttons) => Command::Tick(buttons_from_schema(buttons)),
        Kind::DropItemOnHero(item) => Command::DropItemOnHero {
            item: number(item, "command.drop_item_on_hero")?,
        },
        Kind::Press(buttons) => Command::Press(buttons_from_schema(buttons)),
        Kind::Release(buttons) => Command::Release(buttons_from_schema(buttons)),
        Kind::OtherKey(down) => Command::OtherKey { down },
        Kind::Active(active) => Command::Active(active),
        Kind::Pause(_) => Command::Pause,
        Kind::Invincible(on) => Command::Cheat(Cheat::Invincible(on)),
        Kind::JediItems(_) => Command::Cheat(Cheat::JediItems),
        Kind::Mouse(event) => Command::Mouse(MouseEvent {
            action: mouse_action_from_schema(event.action, "command.mouse.action")?,
            at: point_from_schema(required(event.at, "command.mouse.at")?),
        }),
    })
}

fn mouse_action_to_schema(action: MouseAction) -> s::MouseAction {
    match action {
        MouseAction::Move => s::MouseAction::Move,
        MouseAction::LeftDown => s::MouseAction::LeftDown,
        MouseAction::LeftUp => s::MouseAction::LeftUp,
        MouseAction::RightDown => s::MouseAction::RightDown,
    }
}

fn mouse_action_from_schema(action: i32, field: &'static str) -> Result<MouseAction> {
    match s::MouseAction::try_from(action) {
        Ok(s::MouseAction::Move) => Ok(MouseAction::Move),
        Ok(s::MouseAction::LeftDown) => Ok(MouseAction::LeftDown),
        Ok(s::MouseAction::LeftUp) => Ok(MouseAction::LeftUp),
        Ok(s::MouseAction::RightDown) => Ok(MouseAction::RightDown),
        _ => Err(out_of_range(field)),
    }
}

fn point_to_schema(point: Point) -> s::Point {
    s::Point {
        x: point.x,
        y: point.y,
    }
}

fn point_from_schema(point: s::Point) -> Point {
    Point {
        x: point.x,
        y: point.y,
    }
}

fn heading_to_schema(heading: Heading) -> s::Heading {
    s::Heading {
        dx: i32::from(heading.dx),
        dy: i32::from(heading.dy),
    }
}

fn heading_from_schema(heading: Option<s::Heading>, field: &'static str) -> Result<Heading> {
    let heading = heading.unwrap_or_default();
    let step = |value: i32| match value {
        -1..=1 => i8::try_from(value).map_err(|_| out_of_range(field)),
        _ => Err(out_of_range(field)),
    };
    Ok(Heading::new(step(heading.dx)?, step(heading.dy)?))
}

fn pose_to_schema(pose: Pose) -> s::Pose {
    s::Pose {
        heading: Some(heading_to_schema(pose.heading)),
        step: u32::from(pose.step),
    }
}

fn pose_from_schema(pose: Option<s::Pose>, field: &'static str) -> Result<Pose> {
    let pose = pose.unwrap_or_default();
    Ok(Pose {
        heading: heading_from_schema(pose.heading, field)?,
        step: number(pose.step, field)?,
    })
}

fn controls_to_schema(controls: &Controls) -> s::Controls {
    s::Controls {
        walking: controls.walking,
        keyboard: controls.keyboard,
        key: controls.key.map(heading_to_schema),
        repeat: controls.repeat.map(buttons_to_schema),
        repeat_held_us: u64::try_from(controls.repeat_held.as_micros()).unwrap_or(u64::MAX),
        repeat_delay_us: u64::try_from(controls.repeat_delay.as_micros()).unwrap_or(u64::MAX),
        pressed: Some(buttons_to_schema(controls.pressed)),
        cursor: controls.cursor.map(point_to_schema),
        left_button: controls.left_button,
        mouse_walk: controls.mouse_walk,
        item_click: controls.item_click,
        take_item: controls.take_item,
        map_open: controls.map_open,
        map_blink: controls.map_blink,
        map_ticks: u32::from(controls.map_ticks),
        found_item_shown: controls.found_item_shown,
        map_teleport: controls.map_teleport,
        step_counter: u32::from(controls.step_counter),
        inventory_press: controls.inventory_press,
        inventory_scroll: u32::from(controls.inventory_scroll),
        carried: controls.carried.map(|carried| s::Carried {
            item: u32::from(carried.item),
            index: u32::from(carried.index),
        }),
        scroll_thumb: controls.scroll_thumb,
        end_screen: controls.end_screen.map(|screen| s::EndScreen {
            end: game_end_to_schema(screen.end).into(),
            score: screen.score.map(u32::from),
            zone: u32::from(screen.zone),
            hero: Some(position_to_schema(screen.hero)),
        }),
        inactive: controls.inactive,
        paused: controls.paused,
    }
}

fn controls_from_schema(controls: Option<s::Controls>) -> Result<Controls> {
    let controls = controls.unwrap_or_default();
    Ok(Controls {
        walking: controls.walking,
        keyboard: controls.keyboard,
        key: controls
            .key
            .map(|key| heading_from_schema(Some(key), "state.controls.key"))
            .transpose()?,
        repeat: controls.repeat.map(buttons_from_schema),
        repeat_held: Duration::from_micros(controls.repeat_held_us),
        repeat_delay: Duration::from_micros(controls.repeat_delay_us),
        pressed: buttons_from_schema(controls.pressed.unwrap_or_default()),
        cursor: controls.cursor.map(point_from_schema),
        left_button: controls.left_button,
        mouse_walk: controls.mouse_walk,
        item_click: controls.item_click,
        take_item: controls.take_item,
        map_open: controls.map_open,
        map_blink: controls.map_blink,
        map_ticks: number(controls.map_ticks, "state.controls.map_ticks")?,
        found_item_shown: controls.found_item_shown,
        map_teleport: controls.map_teleport,
        step_counter: number(controls.step_counter, "state.controls.step_counter")?,
        inventory_press: controls.inventory_press,
        inventory_scroll: number(controls.inventory_scroll, "state.controls.inventory_scroll")?,
        carried: controls
            .carried
            .map(|carried| -> Result<Carried> {
                Ok(Carried {
                    item: number(carried.item, "state.controls.carried.item")?,
                    index: number(carried.index, "state.controls.carried.index")?,
                })
            })
            .transpose()?,
        scroll_thumb: controls.scroll_thumb,
        end_screen: controls
            .end_screen
            .map(|screen| -> Result<EndScreen> {
                let field = "state.controls.end_screen";
                Ok(EndScreen {
                    end: game_end_from_schema(screen.end, field)?,
                    score: screen.score.map(|score| number(score, field)).transpose()?,
                    zone: number(screen.zone, field)?,
                    hero: optional_position(screen.hero.as_ref(), field)?
                        .ok_or_else(|| missing(field))?,
                })
            })
            .transpose()?,
        inactive: controls.inactive,
        paused: controls.paused,
    })
}

const BUTTONS: [Buttons; 13] = [
    Buttons::UP,
    Buttons::DOWN,
    Buttons::LEFT,
    Buttons::RIGHT,
    Buttons::ACTION,
    Buttons::PUSH,
    Buttons::ATTACK,
    Buttons::UP_LEFT,
    Buttons::UP_RIGHT,
    Buttons::DOWN_LEFT,
    Buttons::DOWN_RIGHT,
    Buttons::MAP,
    Buttons::CANCEL,
];

fn buttons_to_schema(buttons: Buttons) -> s::Buttons {
    let [
        up,
        down,
        left,
        right,
        action,
        push,
        attack,
        up_left,
        up_right,
        down_left,
        down_right,
        map,
        cancel,
    ] = BUTTONS.map(|button| buttons.contains(button));
    s::Buttons {
        up,
        down,
        left,
        right,
        action,
        push,
        attack,
        up_left,
        up_right,
        down_left,
        down_right,
        map,
        cancel,
    }
}

fn buttons_from_schema(buttons: s::Buttons) -> Buttons {
    let held = [
        buttons.up,
        buttons.down,
        buttons.left,
        buttons.right,
        buttons.action,
        buttons.push,
        buttons.attack,
        buttons.up_left,
        buttons.up_right,
        buttons.down_left,
        buttons.down_right,
        buttons.map,
        buttons.cancel,
    ];
    BUTTONS
        .iter()
        .zip(held)
        .filter(|(_, held)| *held)
        .fold(Buttons::NONE, |all, (button, _)| all.with(*button))
}

#[must_use]
pub fn event_to_schema(event: &Event) -> s::Event {
    use s::event::Kind;
    let kind = match event {
        Event::Moved { to } => Kind::Moved(position_to_schema(*to)),
        Event::Blocked { heading } => Kind::Blocked(heading_to_schema(*heading)),
        Event::ChangedZone { from, to } => Kind::ChangedZone(s::ZoneChange {
            from: u32::from(*from),
            to: u32::from(*to),
        }),
        Event::Pushed { from, to } => Kind::Pushed(s::Push {
            from: Some(position_to_schema(*from)),
            to: Some(position_to_schema(*to)),
        }),
        Event::ItemShown { item, at } => Kind::ItemShown(item_at_to_schema(*item, *at)),
        Event::ActionStarted { zone, action } => Kind::ActionStarted(s::ActionStarted {
            zone: u32::from(*zone),
            action: wide(*action),
        }),
        Event::Said { text } => Kind::Said(text.clone()),
        Event::Sound { sound } => Kind::Sound(u32::from(*sound)),
        Event::ProgramWave { resource } => Kind::ProgramWave(u32::from(*resource)),
        Event::ItemAdded { item } => Kind::ItemAdded(u32::from(*item)),
        Event::ItemRemoved { item } => Kind::ItemRemoved(u32::from(*item)),
        Event::NotImplemented { opcode } => Kind::NotImplemented(u32::from(*opcode)),
        Event::GameEnded { end } => Kind::GameEnded(game_end_to_schema(*end).into()),
        Event::Wait { time, state } => Kind::Wait(s::Wait {
            time_ns: wide(time.as_nanos()),
            state: Some(state_to_schema(state)),
        }),
    };
    s::Event { kind: Some(kind) }
}

/// # Errors
/// Returns an error when a field is missing or out of range.
pub fn event_from_schema(event: s::Event) -> Result<Event> {
    use s::event::Kind;
    Ok(match required(event.kind, "event")? {
        Kind::Moved(to) => Event::Moved {
            to: position_from_schema(to, "event.moved")?,
        },
        Kind::Blocked(heading) => Event::Blocked {
            heading: heading_from_schema(Some(heading), "event.blocked")?,
        },
        Kind::ChangedZone(change) => Event::ChangedZone {
            from: number(change.from, "event.changed_zone.from")?,
            to: number(change.to, "event.changed_zone.to")?,
        },
        Kind::Pushed(push) => Event::Pushed {
            from: optional_position(push.from.as_ref(), "event.pushed.from")?
                .ok_or_else(|| missing("event.pushed.from"))?,
            to: optional_position(push.to.as_ref(), "event.pushed.to")?
                .ok_or_else(|| missing("event.pushed.to"))?,
        },
        Kind::ItemShown(shown) => {
            let (item, at) = item_at_from_schema(&shown, "event.item_shown")?;
            Event::ItemShown { item, at }
        }
        Kind::ActionStarted(started) => Event::ActionStarted {
            zone: number(started.zone, "event.action_started.zone")?,
            action: number(started.action, "event.action_started.action")?,
        },
        Kind::Said(text) => Event::Said { text },
        Kind::Sound(sound) => Event::Sound {
            sound: number(sound, "event.sound")?,
        },
        Kind::ProgramWave(resource) => Event::ProgramWave {
            resource: number(resource, "event.program_wave")?,
        },
        Kind::ItemAdded(item) => Event::ItemAdded {
            item: number(item, "event.item_added")?,
        },
        Kind::ItemRemoved(item) => Event::ItemRemoved {
            item: number(item, "event.item_removed")?,
        },
        Kind::NotImplemented(opcode) => Event::NotImplemented {
            opcode: number(opcode, "event.not_implemented")?,
        },
        Kind::GameEnded(end) => Event::GameEnded {
            end: game_end_from_schema(end, "event.game_ended")?,
        },
        Kind::Wait(wait) => Event::Wait {
            time: Duration::from_nanos(wait.time_ns),
            state: Box::new(state_from_schema(required(
                wait.state,
                "event.wait.state",
            )?)?),
        },
    })
}

#[must_use]
pub fn outcome_to_schema(outcome: &Outcome) -> s::Outcome {
    s::Outcome {
        command: Some(command_to_schema(outcome.command)),
        events: outcome.events.iter().map(event_to_schema).collect(),
        state: Some(state_to_schema(&outcome.state)),
    }
}

/// # Errors
/// Returns an error when a field is missing or out of range.
pub fn outcome_from_schema(outcome: s::Outcome) -> Result<Outcome> {
    Ok(Outcome {
        command: command_from_schema(required(outcome.command, "outcome.command")?)?,
        events: outcome
            .events
            .into_iter()
            .map(event_from_schema)
            .collect::<Result<_>>()?,
        state: state_from_schema(required(outcome.state, "outcome.state")?)?,
    })
}

// The game state.

#[must_use]
pub fn state_to_schema(state: &GameState) -> s::GameState {
    let GameStateParts {
        tick,
        palette_step,
        tick_length,
        timer,
        leaving,
        zone_change_frame,
        random,
        world,
        previous_input,
        script,
        wait,
        message,
        found_item,
        controls,
        replay,
        edge_slide,
    } = state.to_parts();
    s::GameState {
        tick,
        tick_length_us: wide(tick_length.as_micros()),
        random: Some(random_to_schema(&random)),
        world: Some(world_to_schema(&world)),
        previous_input: Some(buttons_to_schema(previous_input)),
        script: script.as_ref().map(script_to_schema),
        wait,
        message: message.map(|message| s::Text {
            anchor: Some(point_to_schema(message.anchor)),
            text: message.text,
            game_dialog: message.game_dialog,
            gives: message.gives.map(|(item, at)| item_at_to_schema(item, at)),
        }),
        found_item: found_item.map(|(item, at)| item_at_to_schema(item, at)),
        controls: Some(controls_to_schema(&controls)),
        replay,
        edge_slide: edge_slide.map(|slide| s::EdgeSlide {
            from: u32::from(slide.from),
            at: Some(position_to_schema(slide.at)),
            heading: Some(heading_to_schema(slide.heading)),
            step: u32::from(slide.step),
        }),
        palette_step,
        timer_due: timer.due,
        timer_free: timer.free,
        zone_change_frame: zone_change_frame.map(u32::from),
        leaving: leaving.map(|(zone, position)| s::ZoneAt {
            zone: u32::from(zone),
            position: Some(position_to_schema(position)),
        }),
    }
}

/// # Errors
/// Returns an error when a field is missing or out of range.
pub fn state_from_schema(state: s::GameState) -> Result<GameState> {
    Ok(GameState::from_parts(GameStateParts {
        tick: state.tick,
        palette_step: state.palette_step,
        tick_length: Duration::from_micros(state.tick_length_us),
        timer: Timer {
            due: state.timer_due,
            free: state.timer_free,
        },
        zone_change_frame: state
            .zone_change_frame
            .map(|frame| number(frame, "state.zone_change_frame"))
            .transpose()?,
        leaving: state
            .leaving
            .map(|left| -> Result<(u16, Position)> {
                let field = "state.leaving";
                Ok((
                    number(left.zone, field)?,
                    optional_position(left.position.as_ref(), field)?
                        .ok_or_else(|| missing(field))?,
                ))
            })
            .transpose()?,
        random: random_from_schema(required(state.random, "state.random")?)?,
        world: world_from_schema(required(state.world, "state.world")?)?,
        previous_input: buttons_from_schema(state.previous_input.unwrap_or_default()),
        script: state.script.map(script_from_schema).transpose()?,
        wait: state.wait,
        message: state
            .message
            .map(|message| {
                Ok(Message {
                    anchor: point_from_schema(required(message.anchor, "state.message.anchor")?),
                    text: message.text,
                    game_dialog: message.game_dialog,
                    gives: message
                        .gives
                        .as_ref()
                        .map(|gives| item_at_from_schema(gives, "state.message.gives"))
                        .transpose()?,
                })
            })
            .transpose()?,
        found_item: state
            .found_item
            .map(|found| item_at_from_schema(&found, "state.found_item"))
            .transpose()?,
        controls: controls_from_schema(state.controls)?,
        replay: state.replay,
        edge_slide: state
            .edge_slide
            .map(|slide| -> Result<EdgeSlide> {
                let field = "state.edge_slide";
                Ok(EdgeSlide {
                    from: number(slide.from, field)?,
                    at: optional_position(slide.at.as_ref(), field)?
                        .ok_or_else(|| missing(field))?,
                    heading: heading_from_schema(slide.heading, field)?,
                    step: number(slide.step, field)?,
                })
            })
            .transpose()?,
    }))
}

fn random_to_schema(random: &Random) -> s::Random {
    use s::random::Kind;
    s::Random {
        kind: Some(match random {
            Random::CLibrary(generator) => Kind::CLibrary(generator.state()),
            Random::SplitMix(generator) => Kind::SplitMix(generator.state()),
            Random::Sequence(generator) => Kind::Sequence(s::Sequence {
                values: generator.values().iter().copied().map(u32::from).collect(),
                position: wide(generator.position()),
            }),
        }),
    }
}

fn random_from_schema(random: s::Random) -> Result<Random> {
    use s::random::Kind;
    Ok(match required(random.kind, "state.random")? {
        Kind::CLibrary(state) => Random::new(CRand::from_state(state)),
        Kind::SplitMix(state) => Random::new(Rng::new(state)),
        Kind::Sequence(sequence) => Random::new(Sequence::at(
            sequence
                .values
                .into_iter()
                .map(|value| number(value, "state.random.sequence.values"))
                .collect::<Result<_>>()?,
            number(sequence.position, "state.random.sequence.position")?,
        )),
    })
}

fn world_to_schema(world: &World) -> s::World {
    let WorldParts {
        zone,
        ending,
        ended,
        health,
        character_ticks,
        difficulty,
        hero,
        weapon,
        swing,
        inventory,
        zones,
        zone_changes,
        map,
        overlays,
        score,
        yoda,
    } = world.to_parts();
    s::World {
        zone: u32::from(zone),
        ending: ending.map(|end| game_end_to_schema(end).into()),
        ended: ended.map(|end| game_end_to_schema(end).into()),
        health: Some(s::Health {
            level: i32::from(health.level),
            points: i32::from(health.points),
        }),
        character_ticks: u32::from(character_ticks),
        difficulty: u32::from(difficulty),
        hero: Some(s::Hero {
            position: Some(position_to_schema(hero.position)),
            visible: hero.visible,
            heading: Some(heading_to_schema(hero.heading)),
            pose: Some(pose_to_schema(hero.pose)),
        }),
        weapon: weapon.map(u32::from),
        swing: swing.map(|swing| s::Swing {
            facing: direction_to_schema(swing.facing).into(),
            step: u32::from(swing.step),
        }),
        inventory: inventory.into_iter().map(u32::from).collect(),
        zones: zones
            .iter()
            .map(|(&number, state)| zone_state_to_schema(number, state))
            .collect(),
        overlays: overlays
            .into_iter()
            .map(|(position, tile)| s::Overlay {
                position: Some(position_to_schema(position)),
                tile: u32::from(tile),
            })
            .collect(),
        zone_changes: Some(zone_changes_to_schema(&zone_changes)),
        map: map.as_ref().map(map_to_schema),
        score: Some(s::ScoreRecord {
            played_ns: wide(score.played.as_nanos()),
            difficulty_count: u32::from(score.difficulty_count),
            difficulty_sum: u32::from(score.difficulty_sum),
        }),
        yoda: yoda.map(|yoda| s::YodaState {
            games_won: u32::from(yoda.games_won),
            charges: numbers_to_schema(&yoda.charges),
            mean_difficulty: u32::from(yoda.mean_difficulty),
            frames: numbers_to_schema(&yoda.frames),
            hints: u32::from(yoda.hints),
            silent_items: yoda.silent_items,
            invincible: yoda.invincible,
        }),
    }
}

fn numbers_to_schema<M: FromIterator<(u32, u32)>>(numbers: &BTreeMap<u16, u16>) -> M {
    numbers
        .iter()
        .map(|(&key, &value)| (u32::from(key), u32::from(value)))
        .collect()
}

fn numbers_from_schema(
    numbers: impl IntoIterator<Item = (u32, u32)>,
    field: &'static str,
) -> Result<BTreeMap<u16, u16>> {
    numbers
        .into_iter()
        .map(|(key, value)| Ok((number(key, field)?, number(value, field)?)))
        .collect()
}

fn yoda_from_schema(yoda: s::YodaState) -> Result<YodaState> {
    Ok(YodaState {
        games_won: number(yoda.games_won, "world.yoda.games_won")?,
        charges: numbers_from_schema(yoda.charges, "world.yoda.charges")?,
        mean_difficulty: number(yoda.mean_difficulty, "world.yoda.mean_difficulty")?,
        frames: numbers_from_schema(yoda.frames, "world.yoda.frames")?,
        hints: number(yoda.hints, "world.yoda.hints")?,
        silent_items: yoda.silent_items,
        invincible: yoda.invincible,
    })
}

fn world_from_schema(world: s::World) -> Result<World> {
    let health = required(world.health, "world.health")?;
    let hero = required(world.hero, "world.hero")?;
    let parts = WorldParts {
        zone: number(world.zone, "world.zone")?,
        ending: world
            .ending
            .map(|end| game_end_from_schema(end, "world.ending"))
            .transpose()?,
        ended: world
            .ended
            .map(|end| game_end_from_schema(end, "world.ended"))
            .transpose()?,
        health: Health {
            level: number(health.level, "world.health.level")?,
            points: number(health.points, "world.health.points")?,
        },
        character_ticks: number(world.character_ticks, "world.character_ticks")?,
        difficulty: number(world.difficulty, "world.difficulty")?,
        hero: Hero {
            position: optional_position(hero.position.as_ref(), "world.hero.position")?
                .ok_or_else(|| missing("world.hero.position"))?,
            heading: heading_from_schema(hero.heading, "world.hero.heading")?,
            pose: pose_from_schema(hero.pose, "world.hero.pose")?,
            visible: hero.visible,
        },
        weapon: world
            .weapon
            .map(|weapon| number(weapon, "world.weapon"))
            .transpose()?,
        swing: world
            .swing
            .map(|swing| {
                Ok(Swing {
                    facing: direction_from_schema(swing.facing, "world.swing.facing")?,
                    step: number(swing.step, "world.swing.step")?,
                })
            })
            .transpose()?,
        inventory: world
            .inventory
            .into_iter()
            .map(|item| number(item, "world.inventory"))
            .collect::<Result<_>>()?,
        zones: world
            .zones
            .into_iter()
            .map(zone_state_from_schema)
            .collect::<Result<BTreeMap<_, _>>>()?,
        overlays: world
            .overlays
            .iter()
            .map(|overlay| {
                Ok((
                    optional_position(overlay.position.as_ref(), "world.overlays.position")?
                        .ok_or_else(|| missing("world.overlays.position"))?,
                    number(overlay.tile, "world.overlays.tile")?,
                ))
            })
            .collect::<Result<_>>()?,
        zone_changes: zone_changes_from_schema(world.zone_changes.unwrap_or_default())?,
        map: world.map.as_ref().map(map_from_schema).transpose()?,
        score: {
            let score = world.score.unwrap_or_default();
            ScoreRecord {
                played: Duration::from_nanos(score.played_ns),
                difficulty_count: number(score.difficulty_count, "world.score.difficulty_count")?,
                difficulty_sum: number(score.difficulty_sum, "world.score.difficulty_sum")?,
            }
        },
        yoda: world.yoda.map(yoda_from_schema).transpose()?,
    };
    World::from_parts(parts).ok_or(DecodeError {
        field: "world.zones",
        problem: "no state for the current zone",
    })
}

fn cell_to_schema(cell: &generator::Cell) -> s::MapCell {
    s::MapCell {
        zone: cell.zone.map(u32::from),
        has_zone_pointer: cell.has_zone_pointer,
        kind: cell.kind.map(u32::from),
        gate: cell.gate.map(wide),
        needed_item: cell.needed_item.map(u32::from),
        given_item: cell.given_item.map(u32::from),
        hotspot_item: cell.hotspot_item.map(u32::from),
        visited: cell.visited,
        solved: cell.solved,
        finished: cell.finished,
        second_needed_item: cell.second_needed_item.map(u32::from),
        second_given_item: cell.second_given_item.map(u32::from),
        second_gate: cell.second_gate.map(wide),
        chain: match cell.chain {
            None => 0,
            Some(Chain::First) => 1,
            Some(Chain::Second) => 2,
        },
        second_solved: cell.second_solved,
        second_finished: cell.second_finished,
    }
}

fn cell_from_schema(cell: &s::MapCell) -> Result<generator::Cell> {
    let field = "world.map.cells";
    let item = |item: Option<u32>| item.map(|item| number(item, field)).transpose();
    let gate = |gate: Option<u32>| gate.map(|gate| number(gate, field)).transpose();
    Ok(generator::Cell {
        zone: item(cell.zone)?,
        has_zone_pointer: cell.has_zone_pointer,
        kind: item(cell.kind)?,
        gate: gate(cell.gate)?,
        needed_item: item(cell.needed_item)?,
        given_item: item(cell.given_item)?,
        hotspot_item: item(cell.hotspot_item)?,
        visited: cell.visited,
        solved: cell.solved,
        finished: cell.finished,
        second_needed_item: item(cell.second_needed_item)?,
        second_given_item: item(cell.second_given_item)?,
        second_gate: gate(cell.second_gate)?,
        chain: match cell.chain {
            0 => None,
            1 => Some(Chain::First),
            2 => Some(Chain::Second),
            _ => return Err(out_of_range("world.map.cells.chain")),
        },
        second_solved: cell.second_solved,
        second_finished: cell.second_finished,
    })
}

fn cells_from_schema(cells: &[s::MapCell]) -> Result<Vec<generator::Cell>> {
    cells.iter().map(cell_from_schema).collect()
}

fn puzzles_to_schema(puzzles: &[Option<u16>]) -> Vec<s::GatePuzzle> {
    puzzles
        .iter()
        .map(|puzzle| s::GatePuzzle {
            puzzle: puzzle.map(u32::from),
        })
        .collect()
}

fn puzzles_from_schema(puzzles: &[s::GatePuzzle]) -> Result<Vec<Option<u16>>> {
    puzzles
        .iter()
        .map(|gate| {
            gate.puzzle
                .map(|puzzle| number(puzzle, "world.map.gate_puzzles"))
                .transpose()
        })
        .collect()
}

fn yoda_map_from_schema(yoda: &s::YodaMap) -> Result<YodaMap> {
    let planet_cells = cells_from_schema(&yoda.planet_cells)?;
    if planet_cells.len() != generator::CELLS {
        return Err(DecodeError {
            field: "world.map.yoda.planet_cells",
            problem: "not one entry for each cell of the planet",
        });
    }
    Ok(YodaMap {
        planet: number(yoda.planet, "world.map.yoda.planet")?,
        second_puzzles: puzzles_from_schema(&yoda.second_puzzles)?,
        on_dagobah: yoda.on_dagobah,
        dagobah: cells_from_schema(&yoda.dagobah)?
            .try_into()
            .map_err(|_| DecodeError {
                field: "world.map.yoda.dagobah",
                problem: "not one entry for each cell of Dagobah",
            })?,
        planet_cells,
    })
}

fn map_to_schema(map: &WorldMap) -> s::WorldMap {
    s::WorldMap {
        seed: map.seed,
        cells: map.cells.iter().map(cell_to_schema).collect(),
        current_x: wide(map.current.x),
        current_y: wide(map.current.y),
        goal: u32::from(map.goal),
        goal_item: map.goal_item.map(u32::from),
        gate_puzzles: puzzles_to_schema(&map.gate_puzzles),
        score_weight: u32::from(map.score_weight),
        yoda: map.yoda.as_ref().map(|yoda| s::YodaMap {
            planet: u32::from(yoda.planet),
            second_puzzles: puzzles_to_schema(&yoda.second_puzzles),
            on_dagobah: yoda.on_dagobah,
            dagobah: yoda.dagobah.iter().map(cell_to_schema).collect(),
            planet_cells: yoda.planet_cells.iter().map(cell_to_schema).collect(),
        }),
    }
}

fn map_from_schema(map: &s::WorldMap) -> Result<WorldMap> {
    let side = |value: u32, field| {
        number::<usize, _>(value, field)
            .ok()
            .filter(|&value| value < generator::SIDE)
            .ok_or_else(|| out_of_range(field))
    };
    Ok(WorldMap {
        seed: map.seed,
        score_weight: number(map.score_weight, "world.map.score_weight")?,
        cells: cells_from_schema(&map.cells)?
            .try_into()
            .map_err(|_| DecodeError {
                field: "world.map.cells",
                problem: "not one entry for each cell of the world",
            })?,
        current: generator::Point {
            x: side(map.current_x, "world.map.current_x")?,
            y: side(map.current_y, "world.map.current_y")?,
        },
        goal: number(map.goal, "world.map.goal")?,
        goal_item: map
            .goal_item
            .map(|item| number(item, "world.map.goal_item"))
            .transpose()?,
        gate_puzzles: puzzles_from_schema(&map.gate_puzzles)?,
        yoda: map.yoda.as_ref().map(yoda_map_from_schema).transpose()?,
    })
}

fn hotspot_to_schema(hotspot: &Hotspot) -> s::Hotspot {
    s::Hotspot {
        kind: hotspot.kind,
        x: u32::from(hotspot.x),
        y: u32::from(hotspot.y),
        enabled: u32::from(hotspot.enabled),
        argument: hotspot.argument.map(u32::from),
    }
}

fn zone_changes_to_schema(changes: &ZoneChanges) -> s::ZoneChanges {
    s::ZoneChanges {
        hotspots: changes
            .hotspots
            .iter()
            .map(|(&zone, hotspots)| s::ZoneHotspots {
                zone: u32::from(zone),
                hotspots: hotspots.iter().map(hotspot_to_schema).collect(),
            })
            .collect(),
        object_tiles: changes
            .object_tiles
            .iter()
            .map(|(&(zone, x, y), &tile)| s::ObjectTile {
                zone: u32::from(zone),
                x: u32::from(x),
                y: u32::from(y),
                tile: u32::from(tile),
            })
            .collect(),
    }
}

fn zone_changes_from_schema(changes: s::ZoneChanges) -> Result<ZoneChanges> {
    let field = "world.zone_changes.hotspots";
    Ok(ZoneChanges {
        hotspots: changes
            .hotspots
            .into_iter()
            .map(|zone| {
                let hotspots = zone
                    .hotspots
                    .iter()
                    .map(|hotspot| {
                        Ok(Hotspot {
                            kind: hotspot.kind,
                            x: number(hotspot.x, field)?,
                            y: number(hotspot.y, field)?,
                            enabled: number(hotspot.enabled, field)?,
                            argument: hotspot
                                .argument
                                .map(|argument| number(argument, field))
                                .transpose()?,
                        })
                    })
                    .collect::<Result<_>>()?;
                Ok((number(zone.zone, field)?, hotspots))
            })
            .collect::<Result<_>>()?,
        object_tiles: changes
            .object_tiles
            .iter()
            .map(|tile| {
                let field = "world.zone_changes.object_tiles";
                Ok((
                    (
                        number(tile.zone, field)?,
                        number(tile.x, field)?,
                        number(tile.y, field)?,
                    ),
                    number(tile.tile, field)?,
                ))
            })
            .collect::<Result<_>>()?,
    })
}

fn zone_state_to_schema(number: u16, state: &ZoneState) -> s::ZoneState {
    let zone = &state.zone;
    s::ZoneState {
        number: u32::from(number),
        zone: Some(s::Zone {
            width: wide(zone.width),
            height: wide(zone.height),
            kind: u32::from(zone.kind),
            unknown: u32::from(zone.unknown),
            cells: zone
                .cells
                .iter()
                .map(|&[floor, object, roof]| s::Cell {
                    floor: floor.map(u32::from),
                    object: object.map(u32::from),
                    roof: roof.map(u32::from),
                })
                .collect(),
        }),
        hotspots: state.hotspots.iter().map(hotspot_to_schema).collect(),
        actions_enabled: state.actions_enabled.clone(),
        characters: state
            .characters
            .iter()
            .map(|placed| s::PlacedCharacter {
                character: placed.character.map(u32::from),
                position: Some(position_to_schema(placed.position)),
                enabled: placed.enabled,
                damage: u32::from(placed.damage),
                shot: Some(s::Shot {
                    position: Some(position_to_schema(placed.shot.position)),
                    dx: placed.shot.dx,
                    dy: placed.shot.dy,
                    ticks: u32::from(placed.shot.ticks),
                }),
                counter: u32::from(placed.counter),
                retreating: placed.retreating,
                rolling: placed.rolling,
                roll_frame: u32::from(placed.roll_frame),
                mind: (placed.mind != CharacterMind::default()).then(|| s::CharacterMind {
                    approach: u32::from(placed.mind.approach),
                    wait: i32::from(placed.mind.wait),
                    heading: i32::from(placed.mind.heading),
                    first_draw: placed.mind.first_draw,
                    index: i32::from(placed.mind.index),
                }),
            })
            .collect(),
        counter: i32::from(state.counter),
        random: i32::from(state.random),
        set_up: state.set_up,
        door: Some(position_to_schema(state.door)),
        sector_counter: i32::from(state.sector_counter),
    }
}

fn zone_state_from_schema(state: s::ZoneState) -> Result<(u16, ZoneState)> {
    let zone = required(state.zone, "world.zones.zone")?;
    let tile = |tile: Option<u32>| {
        tile.map(|tile| number(tile, "world.zones.zone.cells"))
            .transpose()
    };
    let cells = zone
        .cells
        .iter()
        .map(|cell| {
            Ok::<[Option<u16>; LAYERS], DecodeError>([
                tile(cell.floor)?,
                tile(cell.object)?,
                tile(cell.roof)?,
            ])
        })
        .collect::<Result<Vec<_>>>()?;
    let width: usize = number(zone.width, "world.zones.zone.width")?;
    let height: usize = number(zone.height, "world.zones.zone.height")?;
    if cells.len() != width * height {
        return Err(DecodeError {
            field: "world.zones.zone.cells",
            problem: "not width × height cells",
        });
    }
    let characters = state
        .characters
        .iter()
        .map(|placed| {
            let shot = required(placed.shot.as_ref(), "world.zones.characters.shot")?;
            Ok(PlacedCharacter {
                character: placed
                    .character
                    .map(|character| number(character, "world.zones.characters.character"))
                    .transpose()?,
                position: optional_position(
                    placed.position.as_ref(),
                    "world.zones.characters.position",
                )?
                .ok_or_else(|| missing("world.zones.characters.position"))?,
                enabled: placed.enabled,
                damage: number(placed.damage, "world.zones.characters.damage")?,
                shot: Shot {
                    position: optional_position(
                        shot.position.as_ref(),
                        "world.zones.characters.shot.position",
                    )?
                    .ok_or_else(|| missing("world.zones.characters.shot.position"))?,
                    dx: shot.dx,
                    dy: shot.dy,
                    ticks: number(shot.ticks, "world.zones.characters.shot.ticks")?,
                },
                counter: number(placed.counter, "world.zones.characters.counter")?,
                retreating: placed.retreating,
                rolling: placed.rolling,
                roll_frame: number(placed.roll_frame, "world.zones.characters.roll_frame")?,
                mind: placed
                    .mind
                    .map(mind_from_schema)
                    .transpose()?
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_>>()?;
    let hotspots = state
        .hotspots
        .iter()
        .map(|hotspot| {
            Ok(Hotspot {
                kind: hotspot.kind,
                x: number(hotspot.x, "world.zones.hotspots.x")?,
                y: number(hotspot.y, "world.zones.hotspots.y")?,
                enabled: number(hotspot.enabled, "world.zones.hotspots.enabled")?,
                argument: hotspot
                    .argument
                    .map(|argument| number(argument, "world.zones.hotspots.argument"))
                    .transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    Ok((
        number(state.number, "world.zones.number")?,
        ZoneState {
            zone: Zone {
                width,
                height,
                kind: number(zone.kind, "world.zones.zone.kind")?,
                unknown: number(zone.unknown, "world.zones.zone.unknown")?,
                cells,
            },
            hotspots,
            actions_enabled: state.actions_enabled,
            characters,
            counter: number(state.counter, "world.zones.counter")?,
            random: number(state.random, "world.zones.random")?,
            set_up: state.set_up,
            door: optional_position(state.door.as_ref(), "world.zones.door")?
                .unwrap_or(Position { x: 0, y: 0 }),
            sector_counter: number(state.sector_counter, "world.zones.sector_counter")?,
        },
    ))
}

fn mind_from_schema(mind: s::CharacterMind) -> Result<CharacterMind> {
    let field = "world.zones.characters.mind";
    Ok(CharacterMind {
        approach: number(mind.approach, field)?,
        wait: number(mind.wait, field)?,
        heading: number(mind.heading, field)?,
        first_draw: mind.first_draw,
        index: number(mind.index, field)?,
    })
}

fn script_to_schema(script: &ScriptRun) -> s::ScriptRun {
    let trigger = &script.trigger;
    s::ScriptRun {
        zone: u32::from(script.zone),
        trigger: Some(s::Trigger {
            set_up: trigger.set_up,
            entered: trigger.entered,
            after_zone_change: trigger.after_zone_change,
            standing: trigger.standing.map(position_to_schema),
            bumped: trigger.bumped.map(position_to_schema),
            used_item: trigger
                .used_item
                .map(|(position, item)| item_at_to_schema(item, position)),
        }),
        action: wide(script.action),
        instruction: script.instruction.map(wide),
        entry: script.entry.map(|entry| {
            match entry {
                EntryCheck::Arrival => s::EntryCheck::Arrival,
                EntryCheck::FirstLook => s::EntryCheck::FirstLook,
                EntryCheck::SecondLook => s::EntryCheck::SecondLook,
                EntryCheck::Edge => s::EntryCheck::Edge,
            }
            .into()
        }),
        disable_action: script.disable_action,
        end_action: script.end_action,
        last_action: script.last_action,
        found_item: script
            .found_item
            .map(|(item, position)| item_at_to_schema(item, position)),
        walking: script.walking.map(position_to_schema),
        next_zone: script.next_zone.map(u32::from),
        push: script.push.map(|push| direction_to_schema(push).into()),
        prevents_push: script.prevents_push,
        played_sound: script.played_sound,
        moved_hero: script.moved_hero,
        drop_sound: script.drop_sound.map(u32::from),
        next_change: match script.next_change {
            NextChange::GoesOn => s::NextChange::Unspecified,
            NextChange::RestartsAfterLook => s::NextChange::RestartsAfterLook,
            NextChange::Restarts => s::NextChange::Restarts,
        }
        .into(),
    }
}

fn script_from_schema(script: s::ScriptRun) -> Result<ScriptRun> {
    let trigger = required(script.trigger, "state.script.trigger")?;
    Ok(ScriptRun {
        zone: number(script.zone, "state.script.zone")?,
        trigger: Trigger {
            set_up: trigger.set_up,
            entered: trigger.entered,
            after_zone_change: trigger.after_zone_change,
            standing: optional_position(
                trigger.standing.as_ref(),
                "state.script.trigger.standing",
            )?,
            bumped: optional_position(trigger.bumped.as_ref(), "state.script.trigger.bumped")?,
            used_item: trigger
                .used_item
                .map(|used| {
                    item_at_from_schema(&used, "state.script.trigger.used_item")
                        .map(|(item, position)| (position, item))
                })
                .transpose()?,
        },
        action: number(script.action, "state.script.action")?,
        instruction: script
            .instruction
            .map(|instruction| number(instruction, "state.script.instruction"))
            .transpose()?,
        entry: script
            .entry
            .map(|entry| match s::EntryCheck::try_from(entry) {
                Ok(s::EntryCheck::Arrival) => Ok(EntryCheck::Arrival),
                Ok(s::EntryCheck::FirstLook) => Ok(EntryCheck::FirstLook),
                Ok(s::EntryCheck::SecondLook) => Ok(EntryCheck::SecondLook),
                Ok(s::EntryCheck::Edge) => Ok(EntryCheck::Edge),
                _ => Err(out_of_range("state.script.entry")),
            })
            .transpose()?,
        disable_action: script.disable_action,
        end_action: script.end_action,
        last_action: script.last_action,
        found_item: script
            .found_item
            .map(|found| item_at_from_schema(&found, "state.script.found_item"))
            .transpose()?,
        walking: optional_position(script.walking.as_ref(), "state.script.walking")?,
        next_zone: script
            .next_zone
            .map(|zone| number(zone, "state.script.next_zone"))
            .transpose()?,
        push: script
            .push
            .map(|push| direction_from_schema(push, "state.script.push"))
            .transpose()?,
        prevents_push: script.prevents_push,
        played_sound: script.played_sound,
        moved_hero: script.moved_hero,
        drop_sound: script
            .drop_sound
            .map(|sound| number(sound, "state.script.drop_sound"))
            .transpose()?,
        next_change: match s::NextChange::try_from(script.next_change) {
            Ok(s::NextChange::Unspecified) => NextChange::GoesOn,
            Ok(s::NextChange::RestartsAfterLook) => NextChange::RestartsAfterLook,
            Ok(s::NextChange::Restarts) => NextChange::Restarts,
            Err(_) => return Err(out_of_range("state.script.next_change")),
        },
    })
}

// Small values.

fn position_to_schema(position: Position) -> s::Position {
    s::Position {
        x: wide(position.x),
        y: wide(position.y),
    }
}

fn position_from_schema(position: s::Position, field: &'static str) -> Result<Position> {
    Ok(Position {
        x: number(position.x, field)?,
        y: number(position.y, field)?,
    })
}

fn optional_position(
    position: Option<&s::Position>,
    field: &'static str,
) -> Result<Option<Position>> {
    position
        .map(|position| position_from_schema(*position, field))
        .transpose()
}

fn item_at_to_schema(item: u16, position: Position) -> s::ItemAt {
    s::ItemAt {
        item: u32::from(item),
        position: Some(position_to_schema(position)),
    }
}

fn item_at_from_schema(item_at: &s::ItemAt, field: &'static str) -> Result<(u16, Position)> {
    Ok((
        number(item_at.item, field)?,
        optional_position(item_at.position.as_ref(), field)?.ok_or_else(|| missing(field))?,
    ))
}

fn direction_to_schema(direction: Direction) -> s::Direction {
    match direction {
        Direction::Up => s::Direction::Up,
        Direction::Down => s::Direction::Down,
        Direction::Left => s::Direction::Left,
        Direction::Right => s::Direction::Right,
    }
}

fn direction_from_schema(direction: i32, field: &'static str) -> Result<Direction> {
    match s::Direction::try_from(direction) {
        Ok(s::Direction::Up) => Ok(Direction::Up),
        Ok(s::Direction::Down) => Ok(Direction::Down),
        Ok(s::Direction::Left) => Ok(Direction::Left),
        Ok(s::Direction::Right) => Ok(Direction::Right),
        _ => Err(out_of_range(field)),
    }
}

fn game_end_to_schema(end: GameEnd) -> s::GameEnd {
    match end {
        GameEnd::Won => s::GameEnd::Won,
        GameEnd::Lost => s::GameEnd::Lost,
    }
}

fn game_end_from_schema(end: i32, field: &'static str) -> Result<GameEnd> {
    match s::GameEnd::try_from(end) {
        Ok(s::GameEnd::Won) => Ok(GameEnd::Won),
        Ok(s::GameEnd::Lost) => Ok(GameEnd::Lost),
        _ => Err(out_of_range(field)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cheats_go_through_the_schema() {
        for cheat in [
            Cheat::Invincible(true),
            Cheat::Invincible(false),
            Cheat::JediItems,
        ] {
            let command = Command::Cheat(cheat);
            assert_eq!(command_from_schema(command_to_schema(command)), Ok(command));
        }
    }
}
