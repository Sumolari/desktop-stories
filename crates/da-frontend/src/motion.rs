//! Smooth movement ([`crate::Toggle::SmoothMovement`]): the hero and the characters
//! that moved one cell in the last tick are drawn between their two cells. When the step
//! moves the view, the view moves with the hero. The edge slide moves on between its steps.

use da_engine::{
    EDGE_SLIDE_STEP_PIXELS, OBJECT_LAYER, Position, Scene, Sprite, World, view_origin,
};
use da_formats::tile::TILE_SIZE;
use da_render::Shift;

/// The cells of the things that move, after a tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cells {
    pub(crate) zone: u16,
    pub(crate) hero: Position,
    /// The width of the zone, in cells, for the view.
    zone_width: usize,
    /// By index in the zone; `None` for a character that is dead or disabled.
    characters: Vec<Option<Position>>,
}

impl Cells {
    pub(crate) fn of(world: &World) -> Self {
        let characters = world
            .zone_state()
            .characters
            .iter()
            .map(|placed| (placed.character.is_some() && placed.enabled).then_some(placed.position))
            .collect();
        Self {
            zone: world.zone,
            hero: world.hero.position,
            zone_width: world.current_zone().width,
            characters,
        }
    }
}

/// How far the moving things are from their cells at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Motion {
    pub(crate) hero: Shift,
    /// The shift of the view origin, with the hero when the step moved the view.
    view: Shift,
    /// Each moving character, with its cell after the tick.
    characters: Vec<(Position, Shift)>,
    /// The pixels of the edge slide step that are still to come: the slide moves on between
    /// its steps.
    pub(crate) slide_back: usize,
}

impl Motion {
    /// The motion from `before` to `now` when `progress` of the tick (0 to 1) went by.
    /// Only steps of one cell inside one zone move; anything else shows at once.
    pub(crate) fn between(before: &Cells, now: &Cells, progress: f64) -> Self {
        if before.zone != now.zone {
            return Self::default();
        }
        let left = 1.0 - ease_in_out(progress);
        let characters = before
            .characters
            .iter()
            .zip(&now.characters)
            .filter_map(|(&before, &now)| {
                let (before, now) = (before?, now?);
                let shift = step_shift(before, now, left);
                (shift != Shift::NONE).then_some((now, shift))
            })
            .collect();
        let hero = step_shift(before.hero, now.hero, left);
        let origin_before = view_origin(before.zone_width, before.hero);
        let origin_now = view_origin(now.zone_width, now.hero);
        let view = Shift {
            x: if origin_before.x == origin_now.x {
                0
            } else {
                hero.x
            },
            y: if origin_before.y == origin_now.y {
                0
            } else {
                hero.y
            },
        };
        Self {
            hero,
            view,
            characters,
            slide_back: 0,
        }
    }

    /// Moves the tiles of the moving characters from the cells of `scene` to its sprites,
    /// below the hero, moves the view, and returns the shift of each sprite.
    pub(crate) fn apply(&self, scene: &mut Scene) -> Vec<Shift> {
        if let Some(slide) = &mut scene.slide {
            slide.shift = slide.shift.saturating_sub(self.slide_back);
        }
        let pixels = |shift: isize| i32::try_from(shift).unwrap_or(0);
        scene.view.x += pixels(self.view.x);
        scene.view.y += pixels(self.view.y);
        let mut sprites = Vec::with_capacity(self.characters.len() + scene.sprites.len());
        let mut shifts = Vec::with_capacity(sprites.capacity());
        for &(at, shift) in &self.characters {
            let cell = scene.cells.get_mut(at.y * scene.width + at.x);
            let Some(tile) = cell.and_then(|cell| cell[OBJECT_LAYER].take()) else {
                continue;
            };
            sprites.push(Sprite {
                x: at.x,
                y: at.y,
                tile,
            });
            shifts.push(shift);
        }
        shifts.extend(std::iter::repeat_n(self.hero, scene.sprites.len()));
        sprites.append(&mut scene.sprites);
        scene.sprites = sprites;
        shifts
    }
}

/// The pixels of an edge slide step still to come when `progress` (0 to 1) of its wait went by.
pub(crate) fn slide_back(progress: f64) -> usize {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a part of one step of 16 pixels"
    )]
    let done = (progress.clamp(0.0, 1.0) * EDGE_SLIDE_STEP_PIXELS as f64).round() as usize;
    EDGE_SLIDE_STEP_PIXELS - done
}

/// The shift back to `before` for a step of one cell from `before` to `now`, also a
/// diagonal one, with `left` of the step still to go; no shift for other moves.
fn step_shift(before: Position, now: Position, left: f64) -> Shift {
    let dx = before.x.cast_signed() - now.x.cast_signed();
    let dy = before.y.cast_signed() - now.y.cast_signed();
    if dx.abs().max(dy.abs()) != 1 {
        return Shift::NONE;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "values of at most one tile, 32 pixels"
    )]
    let pixels = |cells: isize| (cells as f64 * TILE_SIZE as f64 * left).round() as isize;
    Shift {
        x: pixels(dx),
        y: pixels(dy),
    }
}

/// The smooth movement curve: the part of a step that is done at `progress` of the tick
/// (both from 0 to 1). It starts and ends slowly (cubic "smoothstep", `3t² − 2t³`), so a
/// step looks like a stride and not like a slide; at a progress of 1/2, half of the step
/// is done.
fn ease_in_out(progress: f64) -> f64 {
    let t = progress.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use da_formats::zone::LAYERS;

    use super::*;

    fn at(x: usize, y: usize) -> Position {
        Position { x, y }
    }

    #[test]
    fn the_edge_slide_moves_on_between_its_steps() {
        assert_eq!(slide_back(0.0), EDGE_SLIDE_STEP_PIXELS);
        assert_eq!(slide_back(0.5), EDGE_SLIDE_STEP_PIXELS / 2);
        assert_eq!(slide_back(1.0), 0);
    }

    fn cells(zone: u16, hero: Position, characters: Vec<Option<Position>>) -> Cells {
        Cells {
            zone,
            hero,
            zone_width: 9,
            characters,
        }
    }

    #[test]
    fn characters_that_stepped_one_cell_move_and_the_others_do_not() {
        let before = cells(
            7,
            at(1, 1),
            vec![
                Some(at(0, 0)),
                Some(at(2, 2)),
                Some(at(0, 2)),
                None,
                Some(at(3, 3)),
            ],
        );
        let now = cells(
            7,
            at(2, 2),
            vec![
                Some(at(1, 0)),
                Some(at(2, 2)),
                Some(at(2, 2)),
                Some(at(1, 2)),
                Some(at(4, 2)),
            ],
        );
        let motion = Motion::between(&before, &now, 0.0);
        assert_eq!(motion.hero, Shift { x: -32, y: -32 }, "a diagonal step");
        assert_eq!(
            motion.characters,
            [
                (at(1, 0), Shift { x: -32, y: 0 }),
                (at(4, 2), Shift { x: -32, y: 32 }),
            ],
            "only the one-cell steps; not a jump, not a new character"
        );
        let elsewhere = cells(8, now.hero, now.characters.clone());
        assert_eq!(Motion::between(&before, &elsewhere, 0.0), Motion::default());
    }

    #[test]
    fn the_view_moves_with_the_hero_when_the_step_moves_it() {
        let wide = |x| Cells {
            zone: 7,
            hero: at(x, 9),
            zone_width: 18,
            characters: Vec::new(),
        };
        let motion = Motion::between(&wide(4), &wide(5), 0.0);
        assert_eq!(
            motion.view,
            Shift { x: -32, y: 0 },
            "the origin goes from 0 to 32"
        );
        assert_eq!(motion.view, motion.hero);
        let motion = Motion::between(&wide(2), &wide(3), 0.0);
        assert_eq!(motion.view, Shift::NONE, "the origin stays at 0");
        let game = da_engine::test_game::game();
        let state = da_engine::GameState::new(&game, 0, 0).unwrap();
        let mut scene = Scene::new(&game, &state);
        scene.view = da_engine::Point { x: 32, y: 0 };
        Motion::between(&wide(4), &wide(5), 0.5).apply(&mut scene);
        assert_eq!(scene.view, da_engine::Point { x: 16, y: 0 }, "half way");
    }
    #[test]
    fn a_moving_character_leaves_its_cell_for_a_sprite_below_the_hero() {
        let mut scene_cells = vec![[None; LAYERS]; 4];
        scene_cells[1][OBJECT_LAYER] = Some(55);
        let hero = Sprite {
            x: 0,
            y: 1,
            tile: 9,
        };
        let mut scene = Scene {
            tick: 0,
            palette_step: 0,
            zone: 0,
            width: 2,
            height: 2,
            cells: scene_cells,
            view: da_engine::Point::default(),
            hero: at(0, 1),
            sprites: vec![hero],
            overlays: Vec::new(),
            message: None,
            found_item: None,
            health: 300,
            meter: da_engine::Health::FULL,
            neighbors: da_engine::Neighbors::default(),
            weapon: None,
            inventory: Vec::new(),
            inventory_scroll: 0,
            carried: None,
            ended: None,
            score: None,
            map: None,
            zone_change_frame: None,
            start_up_image: false,
            slide: None,
        };
        let motion = Motion {
            hero: Shift { x: 0, y: -5 },
            view: Shift::NONE,
            characters: vec![(at(1, 0), Shift { x: -16, y: 0 })],
            slide_back: 0,
        };
        let shifts = motion.apply(&mut scene);
        assert_eq!(scene.cells[1][OBJECT_LAYER], None);
        assert_eq!(
            scene.sprites,
            [
                Sprite {
                    x: 1,
                    y: 0,
                    tile: 55
                },
                hero
            ]
        );
        assert_eq!(shifts, [Shift { x: -16, y: 0 }, Shift { x: 0, y: -5 }]);
    }

    #[test]
    fn the_curve_starts_and_ends_slowly() {
        assert!(ease_in_out(0.25) < 0.25 && ease_in_out(0.75) > 0.75);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-12);
        assert!((ease_in_out(1.0) - 1.0).abs() < 1e-12);
    }
}
