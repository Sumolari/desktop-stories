//! The puzzles of both games.

use da_formats::puzzle::Puzzle;

use crate::tiles::item_class;

/// The puzzle kinds.
pub const FOR_A_PERSON: u32 = 0;
pub const FOR_A_LOCK: u32 = 1;
pub const FOR_THE_LAST_GATE: u32 = 2;
pub const GOAL: u32 = 3;

pub fn puzzle(kind: u32, item: u16) -> Puzzle {
    let extra = match kind {
        GOAL => format!("Your mission: find Goal {item}. Start with this item."),
        _ => String::new(),
    };
    Puzzle {
        kind,
        item_class: item_class(item).0,
        unknown_mask: 0,
        request: format!("I need item {item}."),
        thanks: format!("Thank you for item {item}."),
        offer: format!("Then you can have item {item}."),
        extra,
        fifth_text: String::new(),
        item,
        second_item: None,
    }
}
