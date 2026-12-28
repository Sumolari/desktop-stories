//! The thoughts of the hero at a lock: an addition to the original, which has no text for
//! the lock puzzles (gate zones of kind 15). The texts are in `locks.toml` of
//! `da-enhancements`. When the hero first bumps into the lock of a world cell that is not
//! solved, he thinks the request; when the lock of that cell opens, he thinks the thanks
//! text. The journal records both, so each shows one time for each cell.

use da_engine::{Event, GameState, Message, Outcome, Position, World};
use da_formats::GameData;

use crate::JournalEntry;

/// The kind of a world cell with a lock gate.
const LOCK_CELL: u16 = 15;
/// The hotspot kind of the place for the item that a zone needs: the lock.
const NEED_HOTSPOT: u32 = 12;

/// The lock texts of the world cell of the hero, if that cell is a lock gate.
fn lock_texts(
    game: &GameData,
    world: &World,
) -> Option<(usize, &'static da_enhancements::LockTexts)> {
    let map = world.map.as_ref()?;
    let cell = map.current_cell();
    if cell.kind != Some(LOCK_CELL) {
        return None;
    }
    let puzzle = map.gate_puzzles.get(cell.gate?).copied().flatten()?;
    Some((map.current.index(), da_enhancements::of(game).lock(puzzle)?))
}

/// What the thoughts of the hero at a lock remember between frames.
#[derive(Debug, Default)]
pub(crate) struct LockThoughts {
    /// The world cell where the hero bumped into the lock. A bump starts the bump scripts
    /// of the zone, so the request waits until no script and no message are open.
    bumped: Option<usize>,
}

impl LockThoughts {
    /// The text that the hero must think now, after `outcomes`, if any.
    pub(crate) fn thought(
        &mut self,
        game: &GameData,
        outcomes: &[Outcome],
        journal: &[JournalEntry],
    ) -> Option<String> {
        let state = &outcomes.last()?.state;
        let world = &state.world;
        let Some((index, texts)) = lock_texts(game, world) else {
            self.bumped = None;
            return None;
        };
        let bumped = outcomes.iter().any(|outcome| {
            outcome.events.iter().any(|event| {
                matches!(event, Event::Blocked { heading }
                    if is_lock(&outcome.state.world, ahead(&outcome.state.world, heading.dx, heading.dy)))
            })
        });
        if bumped {
            self.bumped = Some(index);
        }
        if state.message.is_some() || state.script.is_some() {
            return None;
        }
        let said = |text: &str| {
            journal
                .iter()
                .any(|entry| entry.map_cell == Some(index) && entry.text == text)
        };
        let cell = world.map.as_ref()?.current_cell();
        if cell.solved {
            self.bumped = None;
            return (said(&texts.request) && !said(&texts.thanks)).then(|| texts.thanks.clone());
        }
        let waiting = self.bumped.take() == Some(index);
        (waiting && !said(&texts.request)).then(|| texts.request.clone())
    }
}

/// The text of the request of the lock of the world cell of the hero, for the journal.
pub(crate) fn is_lock_request(game: &GameData, world: &World, text: &str) -> bool {
    lock_texts(game, world).is_some_and(|(_, texts)| texts.request == text)
}

/// Shows `text` as a thought of the hero.
pub(crate) fn think(state: &mut GameState, text: String) {
    let anchor = state.world.hero_anchor();
    state.message = Some(Message {
        anchor,
        text,
        game_dialog: true,
        gives: None,
    });
}

fn ahead(world: &World, dx: i8, dy: i8) -> Option<Position> {
    let from = world.hero.position;
    Some(Position {
        x: from.x.checked_add_signed(isize::from(dx))?,
        y: from.y.checked_add_signed(isize::from(dy))?,
    })
}

fn is_lock(world: &World, cell: Option<Position>) -> bool {
    cell.is_some_and(|cell| {
        world.zone_state().hotspots.iter().any(|hotspot| {
            hotspot.kind == NEED_HOTSPOT
                && usize::from(hotspot.x) == cell.x
                && usize::from(hotspot.y) == cell.y
        })
    })
}
