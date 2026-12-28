//! The journal: a record of each text bubble of the game, for a shell that shows the
//! past talks. The original game has no journal.
//!
//! The record gets an entry when a bubble opens, not when it scrolls or shows again. It
//! does not get the texts of the world map (the map is open), or the dialogs, menus, help
//! and log lines of the front end, because those are not game texts.
//!
//! A talk is a series of bubbles with no free play between them: a new talk starts at a
//! bubble when, after the last bubble, the game had a state with no text and no script
//! check in progress. Thus the bubbles of one script check are one talk.
//!
//! The fields of the original world file cannot hold the journal, so the journal has its
//! own text format: see [`Play::journal_text`]. "Guardar Mundo" puts this text in the
//! extension block of the world file (`da_formats::save_extension`), and "Abrir Mundo"
//! reads it back.

use da_engine::{Event, GameState, OBJECT_LAYER, Outcome, Position, World, WorldMap};
use da_formats::GameData;
use da_formats::action::{Action, Command};
use da_formats::character::CharacterKind;
use da_formats::opcode::{conditions as c, instructions as i};

use crate::Play;
use crate::speakers::{cell_speaker, goal_speaker, is_invisible, shown_speaker, speaker_name};

/// The first line of [`Play::journal_text`], with the version of the format.
const HEADER: &str = "DA-JOURNAL 2";
/// The first line of a journal of version 1, which has no item field.
const HEADER_1: &str = "DA-JOURNAL 1";
const FIELD_COUNT: usize = 9;
/// The frame of a character that faces down.
const FACING_DOWN: usize = 1;

/// Who says a text. The engine knows only the play-area pixel where the bubble points,
/// so the speaker comes from that cell and from the action that shows the text (see
/// `speaker`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    /// The bubble points at the hero.
    Hero,
    /// A character of the zone, by its number in the `CHAR` section.
    Character(u16),
    /// The tile on the object layer of the cell, for example a person that does not move
    /// (tile 447 "Bonifacio").
    Tile(u16),
    /// The bubble points at a cell with no hero, character or object tile.
    Unknown,
}

/// One text bubble of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    /// The place in the journal: 0 for the first text, then 1 more for each text.
    pub sequence: u32,
    /// The talk of the text: 0 for the first talk, then 1 more for each talk.
    pub talk: u32,
    /// The zone where the text showed.
    pub zone: u16,
    /// The world map cell of the game when the text showed (row by row from the top
    /// left), if the game has a world map.
    pub map_cell: Option<usize>,
    pub speaker: Speaker,
    /// The name of the speaker tile in the game data. Only some tiles have a name; the
    /// hero and the characters have none.
    pub name: Option<String>,
    pub text: String,
    /// The text is a request for the item of `map_cell` while the cell is not solved: of
    /// the person of a gate cell, of the hero at a lock, or a text with the item
    /// placeholder.
    pub request: bool,
    /// The item that the placeholder of `text` stands for (the item that the world cell needs), if the
    /// text has the placeholder and the item is known.
    pub item: Option<u16>,
}

/// The item that the item placeholder of `text` stands for in `world`: the item that the
/// world cell of the hero needs. `None` when `text` has no placeholder.
#[must_use]
pub(crate) fn mentioned_item(world: &World, text: &str) -> Option<u16> {
    if !text.contains(da_enhancements::ITEM_PLACEHOLDER) {
        return None;
    }
    world.map.as_ref()?.current_cell().needed_item
}

/// A request of a gate puzzle that the journal has (see [`Play::journal_requests`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalRequest {
    /// The world map cell of the gate puzzle.
    pub cell: usize,
    /// The index in [`Play::journal`] of the last text of the request.
    pub entry: usize,
    /// The puzzle of the cell is solved.
    pub done: bool,
}

/// The journal and what it must know of the last state to see a new bubble.
#[derive(Debug, Clone, Default)]
pub(crate) struct Journal {
    entries: Vec<JournalEntry>,
    /// The open text of the last state.
    last_message: Option<da_engine::Message>,
    /// The talk of the last entry goes on: the game had no free play since that entry.
    talk_open: bool,
    /// The world file of the current game had no valid extension block, so it had no
    /// journal.
    pub(crate) file_had_no_block: bool,
}

impl Journal {
    /// Records the bubble that `outcome` opens, if any.
    pub(crate) fn record(&mut self, game: &GameData, outcome: &Outcome) {
        let state = &outcome.state;
        let said = outcome
            .events
            .iter()
            .any(|event| matches!(event, Event::Said { .. }));
        let opened = state
            .message
            .as_ref()
            .filter(|&message| said || self.last_message.as_ref() != Some(message));
        let new = opened.cloned();
        self.last_message.clone_from(&state.message);
        let Some(message) = new else {
            if state.message.is_none() && state.script.is_none() {
                self.talk_open = false;
            }
            return;
        };
        if state.controls.map_open {
            return;
        }
        self.add(game, state, &message);
    }

    fn add(&mut self, game: &GameData, state: &GameState, message: &da_engine::Message) {
        let world = &state.world;
        let said_by = speaker(game, state, message);
        let request = is_request(game, world, message, said_by);
        let speaker = shown_speaker(game, said_by);
        let name = speaker_name(game, speaker);
        let talk = match self.entries.last() {
            Some(last) if self.talk_open => last.talk,
            Some(last) => last.talk + 1,
            None => 0,
        };
        self.talk_open = true;
        self.entries.push(JournalEntry {
            sequence: self.entries.last().map_or(0, |last| last.sequence + 1),
            talk,
            zone: world.zone,
            map_cell: world.map.as_ref().map(|map| map.current.index()),
            speaker,
            name,
            text: message.text.clone(),
            request,
            item: mentioned_item(world, &message.text),
        });
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }

    fn requests(&self, map: Option<&WorldMap>) -> Vec<JournalRequest> {
        let mut requests: Vec<JournalRequest> = Vec::new();
        for (entry, text) in self.entries.iter().enumerate().rev() {
            let Some(cell) = text.map_cell.filter(|_| text.request) else {
                continue;
            };
            if requests.iter().any(|request| request.cell == cell) {
                continue;
            }
            let done = map
                .and_then(|map| map.cells.get(cell))
                .is_some_and(|cell| cell.solved);
            requests.push(JournalRequest { cell, entry, done });
        }
        requests
    }

    fn text(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for entry in &self.entries {
            let speaker = match entry.speaker {
                Speaker::Hero => "hero".to_owned(),
                Speaker::Character(character) => format!("character:{character}"),
                Speaker::Tile(tile) => format!("tile:{tile}"),
                Speaker::Unknown => "unknown".to_owned(),
            };
            let fields = [
                entry.sequence.to_string(),
                entry.talk.to_string(),
                entry.zone.to_string(),
                entry
                    .map_cell
                    .map_or_else(String::new, |cell| cell.to_string()),
                speaker,
                u8::from(entry.request).to_string(),
                entry.name.as_deref().map_or_else(String::new, escape),
                entry.item.map_or_else(String::new, |item| item.to_string()),
                escape(&entry.text),
            ];
            text.push_str(&fields.join("\t"));
            text.push('\n');
        }
        text
    }

    fn load(&mut self, text: &str) -> Result<(), String> {
        let mut lines = text.lines();
        let has_item = match lines.next() {
            Some(HEADER) => true,
            Some(HEADER_1) => false,
            _ => return Err(format!("the journal does not start with {HEADER:?}")),
        };
        let entries = lines
            .enumerate()
            .filter(|(_, line)| !line.is_empty())
            .map(|(index, line)| {
                parse_entry(line, has_item).ok_or(format!("bad journal line {}", index + 2))
            })
            .collect::<Result<_, _>>()?;
        self.entries = entries;
        self.talk_open = false;
        Ok(())
    }
}

/// The thing that says `message`. A desk text of a goal puzzle of the speaker table has the speaker
/// of that table. Else a bubble of a script points at a cell; the speaker is,
/// in this order: a tile that the same action put on that cell before the text, the
/// object tile that a condition of the action names at that cell (in zone 80 a spider
/// `CHAR` stands on the cells where the people of the bump conditions speak), the tile
/// on the object layer of the cell, a character on the cell, a named tile on another layer
/// of the cell (the statue of zone 284), else unknown. An invisible tile is not a speaker:
/// the tile on the top layer of its cell speaks. The `cell_speakers` table comes before all of
/// this. The journal shows some tiles as another speaker: see [`shown_speaker`].
///
/// The bananas text is the text of the hero: the original points its bubble at another
/// cell (see [`GameData::bananas_text`]).
fn speaker(game: &GameData, state: &GameState, message: &da_engine::Message) -> Speaker {
    let world = &state.world;
    if let Some(speaker) = goal_speaker(game, world, &message.text) {
        return speaker;
    }
    let saying = saying_action(game, state);
    let table_speaker = saying
        .and_then(|(action, said_at)| said_cell(&action.instructions[said_at]))
        .and_then(|cell| cell_speaker(game, world.zone, cell));
    if let Some(speaker) = table_speaker {
        return speaker;
    }
    let bananas = game.bananas_text.as_deref() == Some(&*message.text);
    if message.anchor == world.hero_anchor() || bananas {
        return Speaker::Hero;
    }
    let zone = world.current_zone();
    let anchor_of = |cell: Position| {
        let number = |value| i32::try_from(value).unwrap_or(i32::MAX);
        world.cell_anchor(number(cell.x), number(cell.y))
    };
    let Some(cell) = (0..zone.height)
        .flat_map(|y| (0..zone.width).map(move |x| Position { x, y }))
        .find(|&cell| anchor_of(cell) == message.anchor)
    else {
        return Speaker::Unknown;
    };
    let zone_state = world.zone_state();
    let blocked = zone_state
        .tile(cell, OBJECT_LAYER)
        .is_some_and(|tile| is_invisible(game, tile));
    if blocked && let Some(tile) = zone_state.tile(cell, da_formats::zone::LAYERS - 1) {
        return Speaker::Tile(tile);
    }
    let object_tile = zone_state.tile(cell, OBJECT_LAYER).filter(|_| !blocked);
    if let Some((action, said_at)) = saying {
        let before = &action.instructions[..said_at];
        if let Some(tile) = object_tile.filter(|_| puts_tile_on(before, cell)) {
            return Speaker::Tile(tile);
        }
        let bumped = condition_tile(&action.conditions, cell);
        if let Some(tile) = bumped.filter(|&tile| !is_invisible(game, tile)) {
            return Speaker::Tile(tile);
        }
    }
    if let Some(tile) = object_tile {
        return Speaker::Tile(tile);
    }
    zone_state
        .characters
        .iter()
        .find(|placed| placed.enabled && placed.position == cell)
        .and_then(|placed| placed.character)
        .map(Speaker::Character)
        .or_else(|| {
            (0..da_formats::zone::LAYERS)
                .rev()
                .filter(|&layer| layer != OBJECT_LAYER)
                .filter_map(|layer| zone_state.tile(cell, layer))
                .map(Speaker::Tile)
                .find(|&tile| speaker_name(game, tile).is_some())
        })
        .unwrap_or(Speaker::Unknown)
}

/// The action of the script whose text shows now, and the place of that text in it.
fn saying_action<'a>(game: &'a GameData, state: &GameState) -> Option<(&'a Action, usize)> {
    let script = state.script.as_ref()?;
    let action = game.actions.get(&script.zone)?.get(script.action)?;
    let said_at = script.instruction?.checked_sub(1)?;
    let said = action.instructions.get(said_at)?;
    (said.opcode == i::CHARACTER_SAYS).then_some((action, said_at))
}

/// The cell of a "character says" instruction.
fn said_cell(said: &Command) -> Option<Position> {
    Some(Position {
        x: usize::try_from(said.arguments[0]).ok()?,
        y: usize::try_from(said.arguments[1]).ok()?,
    })
}

/// Whether the last of `instructions` that changes the object layer of `cell` puts a
/// tile there: "place tile" on the cell, or "move tile" to it.
fn puts_tile_on(instructions: &[Command], cell: Position) -> bool {
    instructions
        .iter()
        .rev()
        .filter(|command| is_object_layer(command.arguments[2]))
        .find_map(|command| {
            let a = command.arguments;
            let puts = match command.opcode {
                i::PLACE_TILE => is_cell(a[0], a[1], cell),
                i::MOVE_TILE => is_cell(a[3], a[4], cell),
                _ => false,
            };
            let empties = match command.opcode {
                i::REMOVE_TILE => is_cell(a[0], a[1], cell),
                i::MOVE_TILE => is_cell(a[0], a[1], cell) && !puts,
                _ => false,
            };
            (puts || empties).then_some(puts)
        })
        .unwrap_or(false)
}

/// The object tile that "bump into" or "use item on" of `conditions` names at `cell`.
fn condition_tile(conditions: &[Command], cell: Position) -> Option<u16> {
    conditions.iter().find_map(|condition| {
        let a = condition.arguments;
        let tile = match condition.opcode {
            c::BUMP_INTO if is_cell(a[0], a[1], cell) => a[2],
            c::USE_ITEM_ON if is_cell(a[0], a[1], cell) && is_object_layer(a[2]) => a[3],
            _ => return None,
        };
        u16::try_from(tile).ok()
    })
}

fn is_cell(x: i16, y: i16, cell: Position) -> bool {
    usize::try_from(x).ok() == Some(cell.x) && usize::try_from(y).ok() == Some(cell.y)
}

fn is_object_layer(layer: i16) -> bool {
    usize::try_from(layer).ok() == Some(OBJECT_LAYER)
}

/// A request of a gate cell: the same conditions as the talk of a gate cell in `da_engine`
/// (`talk.rs`), where the person of the gate cell (`speaker`: the tile that says the text,
/// before [`shown_speaker`]) speaks in the text dialog of the game while the cell is not
/// solved; the thought of the hero at the lock of a lock cell (see
/// [`crate::lock_thoughts`]); or a text with the item placeholder (a person or the hero
/// asks for the item that the cell needs) while the cell is not solved.
fn is_request(
    game: &GameData,
    world: &World,
    message: &da_engine::Message,
    speaker: Speaker,
) -> bool {
    let Some(cell) = world.map.as_ref().map(WorldMap::current_cell) else {
        return false;
    };
    if crate::lock_thoughts::is_lock_request(game, world, &message.text)
        || message.text.contains(da_enhancements::ITEM_PLACEHOLDER)
    {
        return !cell.solved;
    }
    message.game_dialog
        && cell.gate.is_some()
        && !cell.solved
        && cell
            .hotspot_item
            .is_some_and(|item| speaker == Speaker::Tile(item))
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn unescape(text: &str) -> Option<String> {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            plain.push(character);
            continue;
        }
        plain.push(match characters.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(plain)
}

fn parse_entry(line: &str, has_item: bool) -> Option<JournalEntry> {
    let mut fields: Vec<&str> = line.split('\t').collect();
    if !has_item && fields.len() == FIELD_COUNT - 1 {
        fields.insert(FIELD_COUNT - 2, "");
    }
    let [
        sequence,
        talk,
        zone,
        map_cell,
        speaker,
        request,
        name,
        item,
        text,
    ] = <[&str; FIELD_COUNT]>::try_from(fields).ok()?;
    let speaker = match speaker.split_once(':') {
        None if speaker == "hero" => Speaker::Hero,
        None if speaker == "unknown" => Speaker::Unknown,
        Some(("character", number)) => Speaker::Character(number.parse().ok()?),
        Some(("tile", number)) => Speaker::Tile(number.parse().ok()?),
        _ => return None,
    };
    Some(JournalEntry {
        sequence: sequence.parse().ok()?,
        talk: talk.parse().ok()?,
        zone: zone.parse().ok()?,
        map_cell: if map_cell.is_empty() {
            None
        } else {
            Some(map_cell.parse().ok()?)
        },
        speaker,
        name: if name.is_empty() {
            None
        } else {
            Some(unescape(name)?)
        },
        text: unescape(text)?,
        request: match request {
            "0" => false,
            "1" => true,
            _ => return None,
        },
        item: if item.is_empty() {
            None
        } else {
            Some(item.parse().ok()?)
        },
    })
}

impl Play {
    /// Each text bubble of the current game, oldest first. A new game starts an empty
    /// journal.
    #[must_use]
    pub fn journal(&self) -> &[JournalEntry] {
        self.journal.entries()
    }

    /// The face of the character `character` of the `CHAR` section, for the journal: its
    /// tile that faces down (frame 1, the column of a step down).
    #[must_use]
    pub fn character_face(&self, character: u16) -> Option<u16> {
        self.game
            .characters
            .get(&character)
            .and_then(|character| character.frames[FACING_DOWN])
    }

    /// The tile of the hero that faces down.
    #[must_use]
    pub fn hero_face(&self) -> Option<u16> {
        self.game
            .characters
            .values()
            .find(|character| character.kind == CharacterKind::Hero)
            .and_then(|hero| hero.frames[FACING_DOWN])
    }

    /// True when the current game comes from a world file with no valid extension block
    /// of the port, so it opened with an empty journal: a file of the original game, or
    /// a file of the port that the original game saved again. The new UI shows a note
    /// for it. A new game sets it back to false.
    #[must_use]
    pub fn opened_without_journal(&self) -> bool {
        self.journal.file_had_no_block
    }

    /// The requests of gate puzzles in the journal, newest first, each with the state of
    /// its puzzle now. The engine knows the requests of the gate puzzles only; the other
    /// puzzles are in the zone scripts, and their texts are not marked.
    #[must_use]
    pub fn journal_requests(&self) -> Vec<JournalRequest> {
        let map = self
            .session
            .as_ref()
            .and_then(|session| session.state().world.map.as_ref());
        self.journal.requests(map)
    }

    /// The journal as text: the payload of the journal chunk of a world file. The first
    /// line is `DA-JOURNAL 2`; then each entry is one line of 9 fields with a tab between
    /// them: sequence, talk, zone, world map cell (empty for none), speaker (`hero`,
    /// `character:N`, `tile:N` or `unknown`), request (`0` or `1`), name (empty for none),
    /// item of the placeholder (empty for none) and text. A journal of version 1 (`DA-JOURNAL 1`)
    /// has no item field. In the name and the text, a backslash, a tab, a line feed and a carriage return are `\\`, `\t`, `\n` and `\r`.
    #[must_use]
    pub fn journal_text(&self) -> String {
        self.journal.text()
    }

    /// Puts back a journal from [`Play::journal_text`]. Call it after the world starts
    /// ([`Play::open_world`] or a new game), because a new world clears the journal.
    ///
    /// # Errors
    /// Returns an error, and keeps the journal, when the text is not a journal.
    pub fn load_journal(&mut self, text: &str) -> Result<(), String> {
        self.journal.load(text)
    }
}

#[cfg(test)]
mod tests {
    use da_engine::generator::{self, CELLS, Cell};
    use da_engine::test_game::{self, ROCK};
    use da_engine::{
        Buttons, CharacterMind, Command, Message, PlacedCharacter, ScriptRun, Shot, Trigger,
    };
    use da_formats::action::{Action as Script, Command as ScriptCommand};

    use super::*;

    fn game() -> GameData {
        let mut game = test_game::game();
        game.language = Some(da_formats::language::TextLanguage::Spanish);
        game
    }

    const NAMED: u16 = ROCK;

    fn state() -> GameState {
        let mut state = GameState::new(&game(), 0, 0).unwrap();
        state.world.hero.position = Position { x: 1, y: 1 };
        state
            .world
            .zone_state_mut()
            .set_tile(Position { x: 0, y: 0 }, OBJECT_LAYER, Some(NAMED));
        state
    }

    fn named_game() -> GameData {
        let mut game = game();
        game.tile_names.insert(NAMED, "Bonifacio".into());
        game
    }

    fn say(state: &mut GameState, cell: Option<Position>, text: &str) {
        let anchor = cell.map_or_else(
            || state.world.hero_anchor(),
            |cell| {
                state.world.cell_anchor(
                    i32::try_from(cell.x).unwrap(),
                    i32::try_from(cell.y).unwrap(),
                )
            },
        );
        state.message = Some(Message {
            anchor,
            text: text.into(),
            game_dialog: false,
            gives: None,
        });
    }

    fn outcome(state: &GameState, said: bool) -> Outcome {
        Outcome {
            command: Command::Tick(Buttons::NONE),
            events: if said {
                vec![Event::Said {
                    text: state.message.clone().unwrap().text,
                }]
            } else {
                Vec::new()
            },
            state: state.clone(),
        }
    }

    fn texts(journal: &Journal) -> Vec<(u32, Speaker, &str)> {
        journal
            .entries()
            .iter()
            .map(|entry| (entry.talk, entry.speaker, entry.text.as_str()))
            .collect()
    }

    #[test]
    fn a_bubble_is_recorded_once_with_its_speaker_and_talk() {
        let game = named_game();
        let mut journal = Journal::default();
        let mut state = state();
        // A script check is in progress between its bubbles.
        state.script = Some(ScriptRun::new(0, Trigger::default()));
        say(&mut state, None, "uno");
        journal.record(&game, &outcome(&state, true));
        journal.record(&game, &outcome(&state, false));
        say(&mut state, Some(Position { x: 0, y: 0 }), "dos");
        journal.record(&game, &outcome(&state, true));
        say(&mut state, Some(Position { x: 0, y: 0 }), "dos");
        journal.record(&game, &outcome(&state, true));
        state.message = None;
        state.script = None;
        journal.record(&game, &outcome(&state, false));
        say(&mut state, Some(Position { x: 2, y: 2 }), "tres");
        journal.record(&game, &outcome(&state, false));
        assert_eq!(
            texts(&journal),
            [
                (0, Speaker::Hero, "uno"),
                (0, Speaker::Tile(NAMED), "dos"),
                (0, Speaker::Tile(NAMED), "dos"),
                (1, Speaker::Unknown, "tres"),
            ]
        );
        let entry = &journal.entries()[1];
        assert_eq!(
            (
                entry.sequence,
                entry.zone,
                entry.name.as_deref(),
                entry.map_cell
            ),
            (1, 0, Some("Bonifacio"), None)
        );
    }

    fn place_character(state: &mut GameState, at: Position, character: u16) {
        state
            .world
            .zone_state_mut()
            .characters
            .push(PlacedCharacter {
                character: Some(character),
                position: at,
                enabled: true,
                damage: 0,
                shot: Shot {
                    position: at,
                    dx: 0,
                    dy: 0,
                    ticks: 0,
                },
                counter: 0,
                mind: CharacterMind::default(),
                retreating: false,
                rolling: false,
                roll_frame: 0,
            });
    }

    #[test]
    fn a_character_of_the_zone_is_the_speaker_at_its_cell() {
        let mut state = state();
        let at = Position { x: 2, y: 0 };
        place_character(&mut state, at, 7);
        say(&mut state, Some(at), "hola");
        let mut journal = Journal::default();
        journal.record(&game(), &outcome(&state, true));
        assert_eq!(texts(&journal), [(0, Speaker::Character(7), "hola")]);
    }

    /// Zone 80: a spider stands on the cell of the person that speaks.
    #[test]
    fn the_object_tile_speaks_before_a_character_on_its_cell() {
        let mut state = state();
        let at = Position { x: 0, y: 0 };
        place_character(&mut state, at, 7);
        say(&mut state, Some(at), "hola");
        let mut journal = Journal::default();
        journal.record(&game(), &outcome(&state, true));
        assert_eq!(texts(&journal), [(0, Speaker::Tile(NAMED), "hola")]);
    }

    /// A script that runs `instructions` and then says a text at (0, 0), after a bump
    /// into the tile `BUMPED` at (0, 0). The state is at that text.
    fn script_says(
        instructions: Vec<ScriptCommand>,
        tile_now: Option<u16>,
    ) -> (GameData, GameState) {
        let command = |opcode, arguments: [i16; 5]| ScriptCommand {
            opcode,
            arguments,
            text: "hola".into(),
        };
        let mut game = game();
        let mut instructions = instructions;
        instructions.push(command(i::CHARACTER_SAYS, [0; 5]));
        let said_after = instructions.len();
        game.actions.insert(
            0,
            vec![Script {
                conditions: vec![command(c::BUMP_INTO, [0, 0, BUMPED, 0, 0])],
                instructions,
            }],
        );
        let mut state = state();
        state
            .world
            .zone_state_mut()
            .set_tile(Position { x: 0, y: 0 }, OBJECT_LAYER, tile_now);
        let mut script = ScriptRun::new(0, Trigger::default());
        script.instruction = Some(said_after);
        state.script = Some(script);
        say(&mut state, Some(Position { x: 0, y: 0 }), "hola");
        (game, state)
    }

    const BUMPED: i16 = 500;
    const PLACED: i16 = 600;

    fn speaker_of(game: &GameData, state: &GameState) -> Speaker {
        let mut journal = Journal::default();
        journal.record(game, &outcome(state, true));
        journal.entries()[0].speaker
    }

    #[test]
    fn a_tile_that_the_action_put_on_the_cell_speaks_first() {
        let place = ScriptCommand {
            opcode: i::PLACE_TILE,
            arguments: [0, 0, 1, PLACED, 0],
            text: String::new(),
        };
        let (game, state) = script_says(vec![place], Some(600));
        assert_eq!(speaker_of(&game, &state), Speaker::Tile(600));
    }

    #[test]
    fn the_tile_of_the_condition_speaks_before_the_object_layer() {
        let remove = ScriptCommand {
            opcode: i::REMOVE_TILE,
            arguments: [0, 0, 1, 0, 0],
            text: String::new(),
        };
        let (game, state) = script_says(vec![remove], None);
        assert_eq!(speaker_of(&game, &state), Speaker::Tile(500));
        let (game, state) = script_says(Vec::new(), Some(NAMED));
        assert_eq!(speaker_of(&game, &state), Speaker::Tile(500));
    }

    #[test]
    fn the_face_of_a_character_is_its_frame_that_faces_down() {
        let mut game = game();
        let hero = game.characters.get_mut(&0).unwrap();
        hero.frames[FACING_DOWN] = Some(42);
        let play = Play::new(game, 0);
        assert_eq!(play.character_face(0), Some(42));
        assert_eq!(play.character_face(9), None);
    }

    /// A named tile on another layer speaks when the cell has no other speaker (the
    /// statue of zone 284); a tile with no name does not.
    #[test]
    fn a_named_tile_on_another_layer_speaks_last() {
        let mut state = state();
        let cell = Position { x: 0, y: 0 };
        say(&mut state, Some(cell), "hola");
        let zone = state.world.zone_state_mut();
        zone.set_tile(cell, OBJECT_LAYER, None);
        zone.set_tile(cell, 0, Some(7));
        zone.set_tile(cell, 2, Some(1005));
        assert_eq!(speaker_of(&game(), &state), Speaker::Tile(1005));
        state.world.zone_state_mut().set_tile(cell, 2, None);
        assert_eq!(speaker_of(&game(), &state), Speaker::Unknown);
    }

    /// Tile 226 (the hero thinks) speaks as the hero, the desk of Marcus as Marcus.
    #[test]
    fn some_tiles_speak_as_another_speaker() {
        for (tile, shown) in [(226, Speaker::Hero), (794, Speaker::Tile(462))] {
            let (game, state) = script_says(Vec::new(), Some(tile));
            let mut game = game;
            game.actions.clear();
            assert_eq!(speaker_of(&game, &state), shown, "tile {tile}");
        }
    }

    /// The original points the bubble of the bananas text at another cell; the journal
    /// gives it to the hero.
    #[test]
    fn the_bananas_text_is_the_text_of_the_hero() {
        let mut state = state();
        let game = game();
        let text = game.bananas_text.as_deref().unwrap();
        say(&mut state, Some(Position { x: 0, y: 0 }), text);
        let mut journal = Journal::default();
        journal.record(&game, &outcome(&state, true));
        assert_eq!(texts(&journal), [(0, Speaker::Hero, text)]);
    }

    /// The entry of the first text that a script of `zone` shows at `cell`, with the tiles
    /// that the zone has at the start.
    fn entry_at(game: &GameData, zone: u16, cell: Position) -> JournalEntry {
        let mut state = GameState::new(game, zone, 0).expect("the zone");
        let (action, said_at) = game.actions[&zone]
            .iter()
            .enumerate()
            .find_map(|(action, script)| {
                let said_at = script.instructions.iter().position(|command| {
                    command.opcode == i::CHARACTER_SAYS && said_cell(command) == Some(cell)
                })?;
                Some((action, said_at))
            })
            .expect("a text at the cell");
        let mut script = ScriptRun::new(zone, Trigger::default());
        script.action = action;
        script.instruction = Some(said_at + 1);
        state.script = Some(script);
        let text = &game.actions[&zone][action].instructions[said_at].text;
        say(&mut state, Some(cell), text);
        let mut journal = Journal::default();
        journal.record(game, &outcome(&state, true));
        journal.entries()[0].clone()
    }

    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_person_behind_an_invisible_tile_speaks_in_yoda_stories() {
        for edition in da_test_data::YODA {
            let read = |name| edition.read(name);
            let game = GameData::from_bytes(&read(edition.data), &read(edition.program)).unwrap();
            let hurt = entry_at(&game, 211, Position { x: 7, y: 2 });
            assert_eq!((hurt.speaker, hurt.name), (Speaker::Tile(1101), None));
            let vader = entry_at(&game, 316, Position { x: 12, y: 4 });
            assert_eq!(vader.speaker, Speaker::Tile(788));
            assert_eq!(vader.name.as_ref(), Some(&game.tile_names[&788]));
            let ben = entry_at(&game, 210, Position { x: 7, y: 7 });
            assert_eq!(ben.speaker, Speaker::Tile(779));
            assert_eq!(ben.name.as_ref(), Some(&game.tile_names[&779]));
        }
    }

    /// The hero walks into the vision of zone 266, and the engine runs its scripts.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn darth_vader_speaks_first_in_the_vision_of_yoda_stories() {
        let edition = da_test_data::YODA_SPANISH;
        let read = |name| edition.read(name);
        let game = GameData::from_bytes(&read(edition.data), &read(edition.program)).unwrap();
        let mut state = GameState::new(&game, 266, 0).unwrap();
        state.world.hero.position = Position { x: 4, y: 6 };
        let mut journal = Journal::default();
        for _ in 0..200 {
            let next = state.apply(&game, Command::Tick(Buttons::UP));
            journal.record(&game, &next);
            if !journal.entries().is_empty() {
                break;
            }
            state = next.state;
        }
        let entry = &journal.entries()[0];
        assert_eq!(entry.speaker, Speaker::Tile(788), "{}", entry.text);
        assert_eq!(entry.name.as_deref(), Some("Darth Vader"));
    }

    #[test]
    fn map_texts_are_not_recorded() {
        let mut state = state();
        state.controls.map_open = true;
        say(&mut state, None, "desconocido..");
        let mut journal = Journal::default();
        journal.record(&game(), &outcome(&state, false));
        assert_eq!(journal.entries(), []);
    }

    #[test]
    fn the_hero_thinks_the_lock_request_once_then_the_thanks_when_it_opens() {
        const GAS_LOCK: u16 = 2;
        let texts = da_enhancements::of(&game()).lock(GAS_LOCK).unwrap();
        let mut state = state();
        let mut cells = [Cell::default(); CELLS];
        cells[0] = Cell {
            kind: Some(15),
            gate: Some(0),
            ..Cell::default()
        };
        state.world.map = Some(WorldMap {
            seed: 0,
            cells,
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: vec![Some(GAS_LOCK)],
            score_weight: 0,
            yoda: None,
        });
        state
            .world
            .zone_state_mut()
            .hotspots
            .push(da_formats::zone_extras::Hotspot {
                kind: 12,
                x: 1,
                y: 0,
                enabled: 1,
                argument: None,
            });
        let mut journal = Journal::default();
        let mut thoughts = crate::lock_thoughts::LockThoughts::default();
        // `Heading::NONE`: a frame with no bump.
        let mut thought = |state: &GameState, journal: &Journal, heading: da_engine::Heading| {
            let events = if heading == da_engine::Heading::NONE {
                Vec::new()
            } else {
                vec![Event::Blocked { heading }]
            };
            let outcome = Outcome {
                command: Command::Tick(Buttons::NONE),
                events,
                state: state.clone(),
            };
            thoughts.thought(&game(), &[outcome], journal.entries())
        };
        // The checks of the zone entry are a script.
        let entry_checks = state.script.take();
        assert!(entry_checks.is_some());
        assert_eq!(thought(&state, &journal, da_engine::Heading::LEFT), None);
        assert_eq!(thought(&state, &journal, da_engine::Heading::NONE), None);
        // A bump while a script runs: the request waits for the end of the script.
        state.script = entry_checks;
        assert_eq!(thought(&state, &journal, da_engine::Heading::UP), None);
        state.script = None;
        let request = thought(&state, &journal, da_engine::Heading::NONE).unwrap();
        assert_eq!(request, texts.request);
        crate::lock_thoughts::think(&mut state, request);
        journal.record(&game(), &outcome(&state, true));
        let entry = &journal.entries()[0];
        assert!(entry.request);
        assert_eq!(entry.speaker, Speaker::Hero);
        state.message = None;
        journal.record(&game(), &outcome(&state, false));
        assert_eq!(thought(&state, &journal, da_engine::Heading::UP), None);
        state.world.map.as_mut().unwrap().cells[0].solved = true;
        assert_eq!(
            thought(&state, &journal, da_engine::Heading::NONE).as_deref(),
            Some(texts.thanks.as_str())
        );
    }

    #[test]
    fn a_script_text_with_the_item_placeholder_is_a_request_while_the_cell_is_not_solved() {
        let mut state = state();
        state.world.map = Some(WorldMap {
            seed: 0,
            cells: [Cell::default(); CELLS],
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        });
        let mut journal = Journal::default();
        say(&mut state, Some(Position { x: 0, y: 0 }), "¿Tienes un ¢?");
        journal.record(&game(), &outcome(&state, true));
        say(&mut state, None, "¿Dónde está mi ¢?");
        journal.record(&game(), &outcome(&state, true));
        say(&mut state, None, "Hola.");
        journal.record(&game(), &outcome(&state, true));
        state.world.map.as_mut().unwrap().cells[0].solved = true;
        say(&mut state, Some(Position { x: 0, y: 0 }), "¿Tienes un ¢?");
        journal.record(&game(), &outcome(&state, true));
        let requests: Vec<bool> = journal
            .entries()
            .iter()
            .map(|entry| entry.request)
            .collect();
        assert_eq!(requests, [true, true, false, false]);
    }

    #[test]
    fn a_gate_request_stays_in_the_requests_and_is_done_when_solved() {
        let mut state = state();
        let mut cells = [Cell::default(); CELLS];
        cells[0] = Cell {
            gate: Some(0),
            hotspot_item: Some(NAMED),
            ..Cell::default()
        };
        state.world.map = Some(WorldMap {
            seed: 0,
            cells,
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        });
        say(&mut state, Some(Position { x: 0, y: 0 }), "request offer");
        state.message.as_mut().unwrap().game_dialog = true;
        let mut journal = Journal::default();
        journal.record(&game(), &outcome(&state, true));
        assert!(journal.entries()[0].request);
        let map = state.world.map.as_mut().unwrap();
        assert_eq!(
            journal.requests(Some(map)),
            [JournalRequest {
                cell: 0,
                entry: 0,
                done: false
            }]
        );
        map.cells[0].solved = true;
        assert!(journal.requests(Some(map))[0].done);
        say(&mut state, Some(Position { x: 0, y: 0 }), "thanks");
        state.message.as_mut().unwrap().game_dialog = true;
        journal.record(&game(), &outcome(&state, true));
        assert!(!journal.entries()[1].request, "the cell is solved");
    }

    /// The bubbles of a script check go into the journal of [`Play`] once each, in one
    /// talk, and a new game clears the journal.
    #[test]
    fn play_records_the_bubbles_of_a_script() {
        use da_input::{Change, Device, Transition};

        use crate::Action;

        let command = |opcode, arguments: [i16; 5], text: &str| ScriptCommand {
            opcode,
            arguments,
            text: text.into(),
        };
        let mut game = named_game();
        game.zones[0].cells[0][OBJECT_LAYER] = Some(NAMED);
        game.actions.insert(
            0,
            vec![Script {
                conditions: vec![command(c::ZONE_SET_UP, [0; 5], "")],
                instructions: vec![
                    command(i::HERO_SAYS, [0; 5], "uno"),
                    command(i::CHARACTER_SAYS, [0; 5], "dos"),
                ],
            }],
        );
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        let tick = da_engine::timer::BIOS_TICK.saturating_mul(3);
        let mut time = std::time::Duration::ZERO;
        let mut advance = |play: &mut Play, ticks: u32| {
            for _ in 0..ticks {
                time += tick;
                play.advance_to(time);
            }
            time
        };
        advance(&mut play, 20);
        assert_eq!(texts(&play.journal), [(0, Speaker::Hero, "uno")]);
        for change in [Change::Down, Change::Up] {
            let time = advance(&mut play, 2);
            play.input(Transition {
                device: Device::program(0),
                action: Action::Button(Buttons::ACTION),
                change,
                time,
            });
        }
        advance(&mut play, 20);
        assert_eq!(
            texts(&play.journal),
            [(0, Speaker::Hero, "uno"), (0, Speaker::Tile(NAMED), "dos")]
        );
        assert_eq!(play.journal()[1].name.as_deref(), Some("Bonifacio"));
        play.start(0).unwrap();
        assert_eq!(play.journal(), []);
    }

    #[test]
    fn the_text_of_the_journal_gives_the_same_journal() {
        let entries = vec![
            JournalEntry {
                sequence: 0,
                talk: 0,
                zone: 12,
                map_cell: Some(45),
                speaker: Speaker::Tile(447),
                name: Some("Bonifacio".into()),
                text: "¡Hola!\tUno\\dos\r\ntres ¢".into(),
                request: true,
                item: Some(510),
            },
            JournalEntry {
                sequence: 1,
                talk: 1,
                zone: 3,
                map_cell: None,
                speaker: Speaker::Hero,
                name: None,
                text: String::new(),
                request: false,
                item: None,
            },
            JournalEntry {
                sequence: 2,
                talk: 1,
                zone: 3,
                map_cell: None,
                speaker: Speaker::Character(9),
                name: None,
                text: "x".into(),
                request: false,
                item: None,
            },
        ];
        let journal = Journal {
            entries,
            ..Journal::default()
        };
        let text = journal.text();
        let mut loaded = Journal::default();
        loaded.load(&text).unwrap();
        assert_eq!(loaded.entries(), journal.entries());
        assert!(loaded.load("bad").is_err());
        assert!(loaded.load("DA-JOURNAL 1\n0\t0").is_err());
        assert_eq!(
            loaded.entries(),
            journal.entries(),
            "an error keeps the journal"
        );
    }

    #[test]
    fn a_journal_of_version_1_loads_with_no_items() {
        let mut loaded = Journal::default();
        loaded
            .load("DA-JOURNAL 1\n0\t0\t12\t45\ttile:447\t1\tBonifacio\t¿Tienes un ¢?\n")
            .unwrap();
        let entry = &loaded.entries()[0];
        assert_eq!((entry.item, entry.text.as_str()), (None, "¿Tienes un ¢?"));
        assert!(entry.request);
    }
}
