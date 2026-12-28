use da_formats::GameData;
use da_formats::character::ITEM_FRAME;
use da_formats::zone::LAYERS;

use crate::controls::{Carried, Heading, Point, view_origin};
use crate::map_view;
use crate::rules::Rules;
use crate::script::Message;
use crate::state::{EDGE_SLIDE_STEP_PIXELS, GameState};
use crate::window;
use crate::world::{GameEnd, Health, Neighbors, Position, SideZones};

/// A tile drawn on a cell above the objects and below the roofs, for example the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprite {
    pub x: usize,
    pub y: usize,
    pub tile: u16,
}

/// What the screen shows for a game state, without pixels. A renderer draws it with the
/// tiles and the palette of the game; it does not need the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub tick: u64,
    /// The step of the palette animation (see [`GameState::palette_step`]).
    pub palette_step: u64,
    pub zone: u16,
    /// The size of the zone, in cells.
    pub width: usize,
    pub height: usize,
    /// The tiles of each cell, row by row, from the floor layer up.
    pub cells: Vec<[Option<u16>; LAYERS]>,
    /// The top left pixel of the zone that the play area shows (see [`view_origin`]).
    pub view: Point,
    /// Where the hero stands, also when the hero is not visible.
    pub hero: Position,
    /// Tiles above the objects and below the roofs: the hero and the weapon.
    pub sprites: Vec<Sprite>,
    /// Tiles that scripts drew on the screen, above everything.
    pub overlays: Vec<Sprite>,
    /// The text on the screen. The game waits for the action button.
    pub message: Option<Message>,
    /// The item that blinks at a cell. The game waits for the action button.
    pub found_item: Option<(u16, Position)>,
    /// As the "health below" condition gives it: 300 is full, 1 is the worst.
    pub health: i16,
    /// The damage that the health meter shows.
    pub meter: Health,
    /// The lit arrows of the main window.
    pub neighbors: Neighbors,
    /// The item tile of the equipped weapon.
    pub weapon: Option<u16>,
    pub inventory: Vec<u16>,
    /// The first item that the inventory shows.
    pub inventory_scroll: u16,
    /// The item that the cursor carries: its place in the inventory, and the top left
    /// window pixel of its tile, 16 pixels left of and above the last cursor position
    /// (`seg4:0x6304`).
    pub carried: Option<(Carried, Point)>,
    pub ended: Option<GameEnd>,
    /// The score that the won screen writes at [`window::SCORE_AT`].
    pub score: Option<u16>,
    /// The world map, when it shows in the play area instead of the zone.
    pub map: Option<MapScene>,
    /// The frame of a zone change (see [`GameState::zone_change_frame`]). Until frame 5,
    /// the zone, the cells, the view and the hero are those of the zone that the hero left.
    pub zone_change_frame: Option<u8>,
    /// The play area shows the start-up image of the game (see
    /// [`GameState::shows_start_up_image`]).
    pub start_up_image: bool,
    /// The slide after a walk over the edge of the zone (see [`crate::EdgeSlide`]).
    pub slide: Option<SlideScene>,
}

/// The picture that slides out of the play area: the zone that the hero left, with the
/// hero, from its view origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideScene {
    pub width: usize,
    pub cells: Vec<[Option<u16>; LAYERS]>,
    pub view: Point,
    pub sprites: Vec<Sprite>,
    /// The direction of the zone change (see [`crate::EdgeSlide`]): the new zone comes in
    /// from that side.
    pub heading: Heading,
    /// The pixels that the new zone has come in.
    pub shift: usize,
    /// The zones next to the zone that the hero left (see [`crate::World::side_zones_of`]), for a
    /// ring around the play area.
    pub sides: SideZones,
}

impl SlideScene {
    fn new(game: &GameData, state: &GameState) -> Option<Self> {
        let slide = state.edge_slide?;
        let (zone, sprites) = state.world.zone_with_hero_at(game, slide.from, slide.at)?;
        Some(Self {
            width: zone.width,
            cells: zone.cells.clone(),
            view: view_origin(zone.width, slide.at),
            sprites,
            heading: slide.heading,
            shift: usize::from(slide.step) * EDGE_SLIDE_STEP_PIXELS,
            sides: state.world.side_zones_of(game, slide.from),
        })
    }
}

/// The world map in the play area (see [`crate::map_view`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapScene {
    /// The icon tile of each world cell, row by row.
    pub icons: Vec<Option<u16>>,
    /// The marker on the current world cell, when the blink is on. `x` and `y` are a world
    /// cell.
    pub marker: Option<Sprite>,
}

impl MapScene {
    fn new(game: &GameData, state: &GameState) -> Option<Self> {
        if !state.controls.map_open {
            return None;
        }
        let marker = state
            .world
            .map
            .as_ref()
            .filter(|_| state.controls.map_blink)
            .map(|map| Sprite {
                x: map.current.x,
                y: map.current.y,
                tile: Rules::of(game.kind).map_marker,
            });
        Some(Self {
            icons: map_view::icons(game, &state.world, state.controls.map_teleport),
            marker,
        })
    }
}

/// The found item while it shows: the original draws it into the zone picture, as a script
/// draws a tile.
fn found_item(state: &GameState) -> Option<Sprite> {
    let (tile, at) = state
        .found_item
        .filter(|_| state.controls.found_item_shown)?;
    Some(Sprite {
        x: at.x,
        y: at.y,
        tile,
    })
}

impl Scene {
    #[must_use]
    pub fn new(game: &GameData, state: &GameState) -> Self {
        let world = &state.world;
        let left = state.leaving.and_then(|(number, hero)| {
            let (zone, sprites) = world.zone_with_hero_at(game, number, hero)?;
            Some((number, zone, hero, sprites, Vec::new()))
        });
        let (number, zone, hero, sprites, overlays) = left.unwrap_or_else(|| {
            (
                world.zone,
                world.current_zone(),
                world.hero.position,
                // Frames 5 to 10 of a zone change draw the zone without the hero, and so
                // does the edge slide (`+0xC38`).
                if matches!(state.zone_change_frame(), Some(5..=10)) || state.edge_slide.is_some() {
                    Vec::new()
                } else {
                    world.sprites(game)
                },
                world
                    .overlay_sprites()
                    .into_iter()
                    .chain(found_item(state))
                    .collect(),
            )
        });
        Self {
            tick: state.tick,
            palette_step: state.palette_step,
            zone: number,
            width: zone.width,
            height: zone.height,
            cells: zone.cells.clone(),
            view: view_origin(zone.width, hero),
            hero,
            sprites,
            overlays,
            message: state.message.clone(),
            found_item: state.found_item,
            health: world.health.value(),
            meter: world.health,
            neighbors: world.neighbors(),
            weapon: world
                .weapon
                .and_then(|number| game.characters.get(&number))
                .and_then(|character| character.frames[ITEM_FRAME]),
            inventory: world.inventory.clone(),
            inventory_scroll: state.controls.inventory_scroll,
            carried: state
                .controls
                .carried
                .zip(state.controls.cursor)
                .map(|(carried, cursor)| {
                    let at = window::from_play_area(cursor);
                    (
                        carried,
                        Point {
                            x: at.x - 16,
                            y: at.y - 16,
                        },
                    )
                }),
            ended: world.ended,
            score: state.controls.end_screen.and_then(|screen| screen.score),
            map: MapScene::new(game, state),
            zone_change_frame: state.zone_change_frame(),
            start_up_image: state.shows_start_up_image(),
            slide: SlideScene::new(game, state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ready;
    use crate::test_game::game;

    #[test]
    fn a_scene_has_the_zone_and_the_hero_of_the_state() {
        let game = game();
        // After frame 10 of the start, the first tick that draws the hero.
        let state = ready(&game, 0, 0).step(&game, crate::Buttons::NONE).state;
        let scene = Scene::new(&game, &state);
        assert_eq!((scene.zone, scene.width, scene.height), (0, 3, 3));
        assert_eq!(scene.cells, state.world.current_zone().cells);
        let hero = state.world.hero.position;
        assert!(
            scene
                .sprites
                .iter()
                .any(|sprite| (sprite.x, sprite.y) == (hero.x, hero.y))
        );
        assert_eq!(scene.health, 300);
    }
}
