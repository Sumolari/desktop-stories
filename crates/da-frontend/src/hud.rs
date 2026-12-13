//! The parts of the main window other than the play area, as values: a shell that draws
//! its own controls (native or in its own style) shows these next to
//! [`crate::Play::play_area`]. A shell that shows the window of the original uses
//! [`crate::Play::picture`] and does not need them.

use da_engine::{GameEnd, Neighbors, Scene};

use crate::selection::SelectedItem;

/// The text that the game shows until the player closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBubble {
    pub text: String,
    /// The play-area pixel where the tail of the bubble points.
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// The first line that shows, of the lines of the bubble of the original.
    pub scroll: usize,
    /// The largest `scroll`: the close button works only when the last line shows.
    pub last_scroll: usize,
    /// The item that the item placeholder of `text` stands for, if the text has it and the
    /// item is known.
    pub item: Option<u16>,
}

/// The item that the pointer carries out of the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedItem {
    pub item: u16,
    /// The top left pixel of the tile, in pixels of the window of the original.
    pub x: i32,
    pub y: i32,
}

/// The state of the window parts for one frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hud {
    /// The items, in the order of the inventory.
    pub inventory: Vec<u16>,
    /// The first item that the inventory list of the original shows.
    pub inventory_scroll: u16,
    /// The item tile of the equipped weapon.
    pub weapon: Option<u16>,
    /// The damage that the health meter shows: `level` 1 to 3, `points` 1 to 100. Level
    /// 1 with 1 point is full health.
    pub health_level: i16,
    pub health_points: i16,
    /// The lit arrows: the world cells on each side that have a zone.
    pub arrows: Neighbors,
    /// The score of the won screen.
    pub score: Option<u16>,
    pub text: Option<TextBubble>,
    /// The item that blinks in the play area until the player takes it.
    pub found_item: Option<u16>,
    pub carried: Option<CarriedItem>,
    /// The play area shows the world map.
    pub map: bool,
    pub ended: Option<GameEnd>,
    /// The lines of the open dialog of the front end (menu questions, options, help).
    pub dialog: Option<Vec<String>>,
    /// The selected inventory item, only in [`crate::UiMode::Modern`].
    pub selected: Option<SelectedItem>,
}

impl Hud {
    pub(crate) fn new(scene: &Scene, text_scroll: usize) -> Self {
        Self {
            inventory: scene.inventory.clone(),
            inventory_scroll: scene.inventory_scroll,
            weapon: scene.weapon,
            health_level: scene.meter.level,
            health_points: scene.meter.points,
            arrows: scene.neighbors,
            score: scene.score,
            text: scene.message.as_ref().map(|message| TextBubble {
                text: message.text.clone(),
                anchor_x: message.anchor.x,
                anchor_y: message.anchor.y,
                scroll: text_scroll,
                last_scroll: da_render::last_scroll(&message.text),
                item: None,
            }),
            found_item: scene.found_item.map(|(item, _)| item),
            carried: scene.carried.map(|(carried, at)| CarriedItem {
                item: carried.item,
                x: at.x,
                y: at.y,
            }),
            map: scene.map.is_some(),
            ended: scene.ended,
            dialog: None,
            selected: None,
        }
    }
}
