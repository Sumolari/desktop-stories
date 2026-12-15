//! Complete animations ([`crate::Toggle::CompleteAnimations`]): in each tick in which the
//! hero moved one cell, the hero shows a walking frame, and the two walking frames take
//! turns. The original chooses the frame from the step counter (see
//! `da_engine::controls`): steps 1 and 3 show the two walking frames, steps 2 and 0 the
//! standing frame, so the hero moves every second cell in the standing frame.

use da_engine::{Scene, World, hero_frame};
use da_formats::GameData;

use crate::motion::Cells;

/// Counts the ticks in a row in which the hero moved one cell in its zone.
pub(crate) fn walk_ticks(before: Option<&Cells>, now: Option<&Cells>, ticks: u32) -> u32 {
    let moved = before.zip(now).is_some_and(|(before, now)| {
        before.zone == now.zone
            && before.hero != now.hero
            && before.hero.x.abs_diff(now.hero.x) <= 1
            && before.hero.y.abs_diff(now.hero.y) <= 1
    });
    if moved { ticks.saturating_add(1) } else { 0 }
}

/// Changes the hero sprite of `scene` to the walking frame of `ticks` (see
/// [`walk_ticks`]): the first walking frame in odd ticks, the second in even ticks. Other
/// hero sprites (for example an attack) do not change.
pub(crate) fn complete_walk(scene: &mut Scene, game: &GameData, world: &World, ticks: u32) {
    if ticks == 0 {
        return;
    }
    let pose = world.hero.pose;
    let row = if ticks % 2 == 1 { 1 } else { 2 };
    let (Some(shown), Some(walking)) = (
        hero_frame(game, pose.heading, pose.frame_row()),
        hero_frame(game, pose.heading, row),
    ) else {
        return;
    };
    let at = world.hero.position;
    if let Some(sprite) = scene
        .sprites
        .iter_mut()
        .find(|sprite| sprite.tile == shown && (sprite.x, sprite.y) == (at.x, at.y))
    {
        sprite.tile = walking;
    }
}
