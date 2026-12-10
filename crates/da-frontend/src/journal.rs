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

use da_engine::{Event, GameState, OBJECT_LAYER, Outcome, Point, Position, World, WorldMap};
use da_formats::GameData;

use crate::Play;

/// The first line of [`Play::journal_text`], with the version of the format.
const HEADER: &str = "DA-JOURNAL 1";
const FIELD_COUNT: usize = 8;

/// Who says a text. The engine knows only the play-area pixel where the bubble points,
/// so the speaker is the thing at that cell when the bubble opens.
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
    /// The text is the request of the gate puzzle of `map_cell`: a person of a gate cell
    /// says it while the cell is not solved.
    pub request: bool,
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
        let speaker = speaker(world, message.anchor);
        let name = match speaker {
            Speaker::Tile(tile) => game.tile_names.get(&tile).cloned(),
            _ => None,
        };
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
            request: is_request(world, message, speaker),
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
                escape(&entry.text),
            ];
            text.push_str(&fields.join("\t"));
            text.push('\n');
        }
        text
    }

    fn load(&mut self, text: &str) -> Result<(), String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(format!("the journal does not start with {HEADER:?}"));
        }
        let entries = lines
            .enumerate()
            .filter(|(_, line)| !line.is_empty())
            .map(|(index, line)| parse_entry(line).ok_or(format!("bad journal line {}", index + 2)))
            .collect::<Result<_, _>>()?;
        self.entries = entries;
        self.talk_open = false;
        Ok(())
    }
}

/// The thing at the cell where the bubble at `anchor` points.
fn speaker(world: &World, anchor: Point) -> Speaker {
    if anchor == world.hero_anchor() {
        return Speaker::Hero;
    }
    let zone = world.current_zone();
    let anchor_of = |cell: Position| {
        let number = |value| i32::try_from(value).unwrap_or(i32::MAX);
        world.cell_anchor(number(cell.x), number(cell.y))
    };
    let Some(cell) = (0..zone.height)
        .flat_map(|y| (0..zone.width).map(move |x| Position { x, y }))
        .find(|&cell| anchor_of(cell) == anchor)
    else {
        return Speaker::Unknown;
    };
    let zone_state = world.zone_state();
    let character = zone_state
        .characters
        .iter()
        .find(|placed| placed.enabled && placed.position == cell)
        .and_then(|placed| placed.character);
    match (character, zone_state.tile(cell, OBJECT_LAYER)) {
        (Some(character), _) => Speaker::Character(character),
        (None, Some(tile)) => Speaker::Tile(tile),
        (None, None) => Speaker::Unknown,
    }
}

/// The same conditions as the talk of a gate cell in `da_engine` (`talk.rs`): the person
/// of the gate cell speaks in the text dialog of the game while the cell is not solved.
fn is_request(world: &World, message: &da_engine::Message, speaker: Speaker) -> bool {
    let Some(cell) = world.map.as_ref().map(WorldMap::current_cell) else {
        return false;
    };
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

fn parse_entry(line: &str) -> Option<JournalEntry> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [sequence, talk, zone, map_cell, speaker, request, name, text] =
        <[&str; FIELD_COUNT]>::try_from(fields).ok()?;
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
    })
}

impl Play {
    /// Each text bubble of the current game, oldest first. A new game starts an empty
    /// journal.
    #[must_use]
    pub fn journal(&self) -> &[JournalEntry] {
        self.journal.entries()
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
    /// line is `DA-JOURNAL 1`; then each entry is one line of 8 fields with a tab between
    /// them: sequence, talk, zone, world map cell (empty for none), speaker (`hero`,
    /// `character:N`, `tile:N` or `unknown`), request (`0` or `1`), name (empty for none)
    /// and text. In the name and the text, a backslash, a tab, a line feed and a carriage return are `\\`, `\t`, `\n` and `\r`.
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
    use da_engine::test_game::{ROCK, game};
    use da_engine::{Buttons, Command, Message, PlacedCharacter, ScriptRun, Shot, Trigger};

    use super::*;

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

    #[test]
    fn a_character_of_the_zone_is_the_speaker_at_its_cell() {
        let mut state = state();
        let at = Position { x: 2, y: 0 };
        state
            .world
            .zone_state_mut()
            .characters
            .push(PlacedCharacter {
                character: Some(7),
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
                retreating: false,
                rolling: false,
                roll_frame: 0,
            });
        say(&mut state, Some(at), "hola");
        let mut journal = Journal::default();
        journal.record(&game(), &outcome(&state, true));
        assert_eq!(texts(&journal), [(0, Speaker::Character(7), "hola")]);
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
        use da_formats::action::{Action as Script, Command as ScriptCommand};
        use da_formats::opcode::{conditions as c, instructions as i};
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
                text: "¡Hola!\tUno\\dos\r\ntres".into(),
                request: true,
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
}
