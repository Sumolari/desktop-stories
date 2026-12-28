//! The items that Yoda Stories handles in its own way (0x4097F0, 0x40B770): the weapons with
//! charges, the thermal detonator and the hint item.

use std::time::Duration;

use da_formats::{GameData, GameKind};

use crate::characters::cell;
use crate::random::Random;
use crate::rules::Rules;
use crate::script::Message;
use crate::state::{Event, GameState};
use crate::world::{Position, World, cell_number};

use super::attack::hit;
use super::hints::hint;
use super::{HINT_ITEM, weapon};

const EXPLOSION_SOUND: u16 = 11;
const EXPLOSION_FRAME_TIME: Duration = Duration::from_millis(100);
/// The tiles of the explosion. The last frame shows the cell without them.
const EXPLOSION: [Option<u16>; 5] = [
    Some(weapon::DETONATOR),
    Some(1073),
    Some(1074),
    Some(1075),
    None,
];
/// The explosion damages the enemies at this frame, by the distance from the cell.
const DAMAGE_FRAME: usize = 3;
const EXPLOSION_DAMAGE: [u16; 3] = [10, 8, 6];

/// The sound when the player takes `item` from the inventory with the mouse (0x40B770).
pub(crate) fn carry_sound(game: &GameData, item: u16, random: &mut Random) -> Option<Event> {
    let sound = match item {
        _ if game.kind != GameKind::Yoda => return None,
        weapon::DETONATOR => 33,
        HINT_ITEM => 42 + random.rand() % 2,
        _ => return None,
    };
    Some(Event::Sound { sound })
}

/// The player can drop the item on each cell of the play area, not only near the hero.
pub(crate) const fn takes_any_cell(item: u16) -> bool {
    matches!(item, weapon::DETONATOR | HINT_ITEM)
}

/// Puts the weapon with `item` in the hand. An empty weapon gets its full charge.
pub(crate) fn hold(world: &mut World, weapon: Option<u16>, item: u16, events: &mut Vec<Event>) {
    if let Some(yoda) = &mut world.yoda
        && !weapon::is_saber(item)
    {
        let charge = yoda.charges.entry(item).or_default();
        if *charge == 0 {
            *charge = weapon::full_charge(item);
        }
    }
    world.weapon = weapon;
    events.extend(weapon::equip_sound(item).map(|sound| Event::Sound { sound }));
}

/// The player gives the weapon item to the hero. Nothing happens when the hero has that weapon
/// in the hand.
pub(crate) fn equip(
    world: &mut World,
    game: &GameData,
    item: u16,
    events: &mut Vec<Event>,
) -> bool {
    let number = crate::items::weapon_of(game, item);
    if item == weapon::DETONATOR || number.is_none() {
        if item != weapon::DETONATOR {
            world.weapon = None;
        }
        return false;
    }
    if number != world.weapon {
        hold(world, number, item, events);
    }
    true
}

impl GameState {
    /// What the program does at the start of each timer message (0x406970).
    pub(crate) fn start_yoda_tick(&mut self, game: &GameData, events: &mut Vec<Event>) {
        let difficulty = self.world.difficulty();
        let Some(yoda) = &mut self.world.yoda else {
            return;
        };
        if yoda.mean_difficulty != difficulty {
            yoda.mean_difficulty = u16::midpoint(yoda.mean_difficulty, difficulty);
        }
        if self.tick == 1 && self.world.map.is_some() {
            let sound = Rules::of(game.kind).sounds.new_world;
            events.extend(sound.map(|sound| Event::Sound { sound }));
        }
    }

    /// The player drops an item of [`takes_any_cell`] on `target`, or out of the play area.
    pub(crate) fn drop_on_any_cell(
        &mut self,
        game: &GameData,
        item: u16,
        target: Option<Position>,
        events: &mut Vec<Event>,
    ) {
        let target = target.filter(|at| self.world.current_zone().cell(at.x, at.y).is_some());
        match target {
            Some(at) if item == HINT_ITEM => self.show_hint(game, at, events),
            Some(at) if at != self.world.hero.position => self.explode(game, item, at, events),
            _ => events.push(Event::Sound {
                sound: Rules::of(game.kind).sounds.no_go,
            }),
        }
    }

    fn show_hint(&mut self, game: &GameData, at: Position, events: &mut Vec<Event>) {
        let number = hint(&mut self.world, game, at);
        let text = game.strings.get(&number).cloned().unwrap_or_default();
        events.push(Event::Said { text: text.clone() });
        self.world.overlays.push((at, HINT_ITEM));
        self.message = Some(Message {
            anchor: self.world.cell_anchor(cell_number(at.x), cell_number(at.y)),
            text,
            game_dialog: true,
            gives: None,
        });
    }

    /// The hint item leaves the cell when its text closes.
    pub(crate) fn hide_hint(&mut self) {
        if let Some(&(_, HINT_ITEM)) = self.world.overlays.last() {
            self.world.overlays.pop();
        }
    }

    /// All the frames are in one timer message of the program (0x4078F0), and the palette
    /// turns at each one.
    fn explode(&mut self, game: &GameData, item: u16, at: Position, events: &mut Vec<Event>) {
        crate::items::remove(&mut self.world, item, events);
        events.push(Event::Sound {
            sound: EXPLOSION_SOUND,
        });
        let count = self.world.overlays.len();
        for (index, tile) in EXPLOSION.into_iter().enumerate() {
            self.world.overlays.truncate(count);
            self.world.overlays.extend(tile.map(|tile| (at, tile)));
            if index == DAMAGE_FRAME {
                self.damage_around(game, at, events);
            }
            self.palette_step += 1;
            let time = self.timer.wait(EXPLOSION_FRAME_TIME);
            self.world.score.played += time;
            events.push(Event::Wait {
                time,
                state: Box::new(self.clone()),
            });
        }
    }

    fn damage_around(&mut self, game: &GameData, at: Position, events: &mut Vec<Event>) {
        let (x, y) = cell(at);
        for dy in -1..=1_i32 {
            for dx in -1..=1_i32 {
                let distance = usize::from(dx != 0) + usize::from(dy != 0);
                hit(
                    &mut self.world,
                    game,
                    (x + dx, y + dy),
                    EXPLOSION_DAMAGE[distance],
                    events,
                );
            }
        }
    }
}
