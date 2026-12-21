//! The goals of the player: each thing in the world that can bring the game forward now.

use std::collections::{BTreeSet, HashMap};

use da_engine::{
    OBJECT_LAYER, PlacedCharacter, Position, Trigger, WHIP_ITEM, ZoneState, hit_cells,
};
use da_formats::GameData;
use da_formats::action::Action;
use da_formats::character::{Character, ITEM_FRAME};
use da_formats::opcode::{conditions as c, instructions as i};
use da_formats::tile::flags;
use da_formats::zone_extras::hotspot_kind;

use crate::fight::is_enemy;
use crate::route::{
    Atlas, HEADINGS, Node, Routes, Spot, moves_hero_to, position, sits, stays_at_bump, trigger_at,
};
use da_engine::Heading;

/// "Mesa de Marcus", where the hero gets the mission and the first item.
const MARCUS_DESK: u16 = 794;
const START_CELL_KIND: u16 = 11;
/// The hotspot that takes the item that the world cell needs.
const NEEDS_ITEM: u32 = 12;

/// Names a goal, to count how often the player tried it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Script {
        zone: u16,
        action: usize,
    },
    Take {
        zone: u16,
        x: usize,
        y: usize,
    },
    Give {
        zone: u16,
        x: usize,
        y: usize,
    },
    Talk {
        zone: u16,
        x: usize,
        y: usize,
    },
    Visit {
        zone: u16,
    },
    Kill {
        zone: u16,
        character: usize,
    },
    /// The place of the objects after the pushes, as a hash.
    Push {
        zone: u16,
        places: u64,
    },
    /// A random goal of a play that roams.
    Roam {
        zone: u16,
    },
}

/// What the hero does at the end of the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Stand,
    Bump(Heading),
    Use {
        item: u16,
        at: Position,
    },
    Whip(Heading),
    /// Goes one cell nearer in this direction and attacks the character, with the weapon of
    /// this item when the weapon in hand cannot hit it.
    Kill {
        character: usize,
        with: Option<u16>,
    },
}

impl Key {
    #[must_use]
    pub const fn zone(self) -> u16 {
        match self {
            Self::Script { zone, .. }
            | Self::Take { zone, .. }
            | Self::Give { zone, .. }
            | Self::Talk { zone, .. }
            | Self::Visit { zone }
            | Self::Kill { zone, .. }
            | Self::Push { zone, .. }
            | Self::Roam { zone } => zone,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Goal {
    pub key: Key,
    pub node: usize,
    pub deed: Deed,
    /// The cost of the way and the preference of the kind of goal.
    pub cost: u32,
    /// Only goes into a zone once more, in the hope of a script.
    pub again: bool,
}

/// How much longer a way may be for a goal of a more useful kind, in ticks.
mod preference {
    pub const WIN: u32 = 0;
    pub const USE: u32 = 5;
    pub const TAKE: u32 = 10;
    pub const SCRIPT: u32 = 25;
    pub const TALK: u32 = 20;
    pub const VISIT: u32 = 40;
    pub const KILL: u32 = 30;
    pub const ENTER_AGAIN: u32 = 150;
}

/// All goals that the hero can reach now.
pub fn goals(atlas: &Atlas, routes: &Routes) -> Vec<Goal> {
    routes
        .zones()
        .flat_map(|zone| zone_goals(atlas, routes, zone))
        .collect()
}

/// The goals in one zone of `routes`.
pub fn zone_goals(atlas: &Atlas, routes: &Routes, zone: u16) -> Vec<Goal> {
    let mut goals = Vec::new();
    let Some((state, (node, nearest))) = atlas.zone(zone).zip(routes.nearest(zone)) else {
        return goals;
    };
    let here = Here {
        atlas,
        routes,
        state,
        spot: nearest.spot,
    };
    here.scripts(&mut goals);
    here.hotspots(&mut goals);
    here.people(&mut goals);
    here.enemies(&mut goals);
    if !state.set_up {
        goals.push(Goal {
            key: Key::Visit { zone },
            node,
            deed: Deed::Stand,
            cost: nearest.cost + preference::VISIT,
            again: false,
        });
    }
    goals
}

struct Here<'a> {
    atlas: &'a Atlas<'a>,
    routes: &'a Routes,
    state: &'a ZoneState,
    spot: Spot,
}

impl Here<'_> {
    /// The nearest cell next to `target` and the direction to it.
    fn next_to(&self, target: Position, diagonal: bool) -> Option<(usize, Node, Heading)> {
        let headings = if diagonal {
            &HEADINGS[..]
        } else {
            &HEADINGS[..4]
        };
        headings
            .iter()
            .filter_map(|&heading| {
                let opposite = Heading::new(-heading.dx, -heading.dy);
                let cell = opposite.from(target)?;
                let (index, node) = self.routes.node(self.spot.zone, cell)?;
                Some((index, node, heading))
            })
            .min_by_key(|(_, node, _)| node.cost)
    }

    /// The nearest cell from which a swing of `weapon` hits `target`.
    fn attack_from(&self, target: Position, weapon: &Character) -> Option<(usize, Node)> {
        let shift = |at: Position, (dx, dy): (i32, i32)| {
            Some(Position {
                x: at.x.checked_add_signed(isize::try_from(dx).ok()?)?,
                y: at.y.checked_add_signed(isize::try_from(dy).ok()?)?,
            })
        };
        HEADINGS[..4]
            .iter()
            .flat_map(|heading| hit_cells(weapon, (i32::from(heading.dx), i32::from(heading.dy))))
            .filter_map(|((dx, dy), clear)| {
                let from = shift(target, (-dx, -dy))?;
                let open = clear.into_iter().all(|cell| {
                    shift(from, cell).is_some_and(|at| self.state.tile(at, OBJECT_LAYER).is_none())
                });
                open.then(|| self.routes.node(self.spot.zone, from))
                    .flatten()
            })
            .min_by_key(|(_, node)| node.cost)
    }

    /// Where the hero fights `placed`: next to it, at the reach of the weapon, or on a
    /// diagonal.
    fn fight_from(&self, placed: &PlacedCharacter) -> Option<(usize, Node, Option<u16>)> {
        let at = placed.position;
        let game = self.atlas.game;
        let world = self.atlas.world;
        let in_hand = world.weapon.and_then(|weapon| game.characters.get(&weapon));
        let other = || {
            world
                .inventory
                .iter()
                .filter_map(|&item| Some((item, weapon_of(game, item)?)))
                .filter(|(_, weapon)| in_hand.is_none_or(|hand| hand.frames != weapon.frames))
                .find_map(|(item, weapon)| {
                    self.attack_from(at, weapon)
                        .map(|(node, way)| (node, way, Some(item)))
                })
        };
        self.next_to(at, false)
            .map(|(node, way, _)| (node, way))
            .or_else(|| in_hand.and_then(|weapon| self.attack_from(at, weapon)))
            .or_else(|| self.next_to(at, true).map(|(node, way, _)| (node, way)))
            .map(|(node, way)| (node, way, None))
            .or_else(other)
    }

    fn cell(&self) -> Option<&da_engine::generator::Cell> {
        self.atlas
            .map()
            .zip(self.spot.map)
            .map(|(map, index)| &map.cells[index])
    }

    fn scripts(&self, goals: &mut Vec<Goal>) {
        let zone = self.spot.zone;
        // One script can start another one that ends the game as lost.
        if self
            .atlas
            .actions(zone)
            .iter()
            .any(|action| has_instruction(action, i::LOSE_GAME))
        {
            return;
        }
        for (index, action) in self.atlas.actions(zone).iter().enumerate() {
            if self.state.actions_enabled.get(index) != Some(&true) || !is_useful(action) {
                continue;
            }
            let wins = has_instruction(action, i::WIN_GAME);
            let cost = |node: Node, preference: u32| {
                node.cost + if wins { preference::WIN } else { preference }
            };
            let key = Key::Script {
                zone,
                action: index,
            };
            if let Some((item, at)) = self.atlas.item_use(action, self.spot.map) {
                let trigger = Trigger {
                    used_item: Some((at, item)),
                    ..Trigger::default()
                };
                if !self.can_run(action, &trigger) {
                    continue;
                }
                if let Some((node, way, _)) = self.next_to(at, true) {
                    goals.push(Goal {
                        key,
                        node,
                        deed: Deed::Use { item, at },
                        cost: cost(way, preference::USE),
                        again: false,
                    });
                } else if item == WHIP_ITEM
                    && let Some((node, way, heading)) = self.two_cells_from(at)
                {
                    goals.push(Goal {
                        key,
                        node,
                        deed: Deed::Whip(heading),
                        cost: cost(way, preference::USE),
                        again: false,
                    });
                }
                continue;
            }
            if let Some((trigger, cell, bump)) = trigger_at(action) {
                if !self.can_run(action, &trigger) {
                    continue;
                }
                if bump {
                    if let Some((node, way, heading)) = self
                        .next_to(cell, false)
                        .or_else(|| self.next_to(cell, true))
                    {
                        goals.push(Goal {
                            key,
                            node,
                            deed: Deed::Bump(heading),
                            cost: cost(way, preference::SCRIPT),
                            again: false,
                        });
                    }
                } else if let Some((node, way)) = self.routes.node(zone, cell) {
                    goals.push(Goal {
                        key,
                        node,
                        deed: Deed::Stand,
                        cost: cost(way, preference::SCRIPT),
                        again: false,
                    });
                }
                continue;
            }
            self.entry_or_fight(action, key, goals);
        }
    }

    /// A script of the entry into the zone, or one that waits for dead characters.
    fn entry_or_fight(&self, action: &Action, key: Key, goals: &mut Vec<Goal>) {
        let entered = Trigger {
            set_up: !self.state.set_up,
            entered: true,
            after_zone_change: true,
            ..Trigger::default()
        };
        let Some((node, way)) = self.routes.nearest(self.spot.zone) else {
            return;
        };
        let on_entry = action.conditions.iter().any(|condition| {
            matches!(
                condition.opcode,
                c::ZONE_SET_UP | c::ZONE_ENTERED | c::AFTER_ZONE_CHANGE
            )
        });
        if on_entry && self.can_run(action, &entered) && self.spot.zone != self.atlas.world.zone {
            goals.push(Goal {
                key,
                node,
                deed: Deed::Stand,
                cost: way.cost + preference::ENTER_AGAIN,
                again: true,
            });
        } else if !on_entry && self.can_run(action, &Trigger::default()) {
            // A script without a trigger runs when the hero stands still in the zone, for
            // example the flight after a counter changed.
            goals.push(Goal {
                key,
                node,
                deed: Deed::Stand,
                cost: way.cost + preference::SCRIPT,
                again: false,
            });
        }
    }

    fn can_run(&self, action: &Action, trigger: &Trigger) -> bool {
        self.atlas
            .can_run(action, trigger, self.spot.zone, self.spot.map)
    }

    /// A cell two cells from `target`, for the whip: it reaches over an object.
    fn two_cells_from(&self, target: Position) -> Option<(usize, Node, Heading)> {
        HEADINGS[..4]
            .iter()
            .filter_map(|&heading| {
                let opposite = Heading::new(-heading.dx, -heading.dy);
                let between = opposite.from(target)?;
                let cell = opposite.from(between)?;
                let (index, node) = self.routes.node(self.spot.zone, cell)?;
                Some((index, node, heading))
            })
            .min_by_key(|(_, node, _)| node.cost)
    }

    fn hotspots(&self, goals: &mut Vec<Goal>) {
        let zone = self.spot.zone;
        for hotspot in self.state.hotspots.iter().filter(|each| each.enabled != 0) {
            let at = Position {
                x: usize::from(hotspot.x),
                y: usize::from(hotspot.y),
            };
            let tile = self.state.tile(at, OBJECT_LAYER);
            let (x, y) = (at.x, at.y);
            if hotspot_kind::GIVES_ITEM.contains(&hotspot.kind) && hotspot.argument.is_some() {
                let blocked = tile.is_some_and(|tile| {
                    self.atlas.tile_has(tile, flags::OBJECT | flags::CHARACTER)
                });
                if blocked {
                    continue;
                }
                let key = Key::Take { zone, x, y };
                let on_it = self.routes.node(zone, at).filter(|_| tile.is_none());
                if let Some((node, way)) = on_it {
                    goals.push(Goal {
                        key,
                        node,
                        deed: Deed::Stand,
                        cost: way.cost + preference::TAKE,
                        again: false,
                    });
                } else if let Some((node, way, heading)) = self.next_to(at, true) {
                    goals.push(Goal {
                        key,
                        node,
                        deed: Deed::Bump(heading),
                        cost: way.cost + preference::TAKE,
                        again: false,
                    });
                }
            }
            if hotspot.kind == NEEDS_ITEM && !self.scripts_use_needed_item() {
                self.give(at, goals);
            }
        }
    }

    /// A script of the zone takes the needed item of the cell by its number. A use of the
    /// item on a hotspot of kind 12 would take it too, without the deeds of those scripts:
    /// the Hacha of zone 170 cuts the tree over the switch of the door that has that
    /// hotspot.
    fn scripts_use_needed_item(&self) -> bool {
        let Some(item) = self.cell().and_then(|cell| cell.needed_item) else {
            return false;
        };
        let item = i16::try_from(item).unwrap_or(-1);
        self.atlas
            .actions(self.spot.zone)
            .iter()
            .flat_map(|action| &action.conditions)
            .any(|condition| condition.opcode == c::USE_ITEM_ON && condition.arguments[4] == item)
    }

    /// The world cell needs an item that the hero has.
    fn give(&self, at: Position, goals: &mut Vec<Goal>) {
        let item = self
            .cell()
            .filter(|cell| !cell.solved)
            .and_then(|cell| cell.needed_item)
            .filter(|item| self.atlas.world.inventory.contains(item));
        if let Some(item) = item
            && let Some((node, way, _)) = self.next_to(at, true)
        {
            goals.push(Goal {
                key: Key::Give {
                    zone: self.spot.zone,
                    x: at.x,
                    y: at.y,
                },
                node,
                deed: Deed::Use { item, at },
                cost: way.cost + preference::USE,
                again: false,
            });
        }
    }

    /// The enemies that must die: they stand on an item, or a script waits for their death.
    fn enemies(&self, goals: &mut Vec<Goal>) {
        // A hit hurts more at a higher difficulty (`Health::change`). Above the health
        // where the hero eats a healing item he cannot get more, so he fights.
        const ENOUGH_HEALTH: i16 = 130;
        let world = self.atlas.world;
        let enough =
            (ENOUGH_HEALTH + i16::try_from(world.difficulty()).unwrap_or(0)).min(crate::LOW_HEALTH);
        if world.weapon.is_none() || world.health.value() < enough {
            return;
        }
        let zone = self.spot.zone;
        let all = self.state.characters.len();
        let mut wanted: BTreeSet<usize> = BTreeSet::new();
        for (index, placed) in self.state.characters.iter().enumerate() {
            let on_item = self.state.hotspots.iter().any(|hotspot| {
                hotspot.enabled != 0
                    && (usize::from(hotspot.x), usize::from(hotspot.y))
                        == (placed.position.x, placed.position.y)
                    && hotspot_kind::GIVES_ITEM.contains(&hotspot.kind)
            });
            if on_item {
                wanted.insert(index);
            }
        }
        for (index, action) in self.atlas.actions(zone).iter().enumerate() {
            if self.state.actions_enabled.get(index) != Some(&true) || !is_useful(action) {
                continue;
            }
            for condition in &action.conditions {
                match condition.opcode {
                    c::CHARACTER_IS_DEAD => {
                        wanted.extend(usize::try_from(condition.arguments[0]).ok());
                    }
                    c::ALL_CHARACTERS_DEAD => wanted.extend(0..all),
                    _ => {}
                }
            }
        }
        // A sitting enemy never leaves its cell, and that cell can be the only way to an
        // object that hides a switch.
        wanted.extend((0..all).filter(|&character| {
            self.state.characters.get(character).is_some_and(|placed| {
                is_enemy(self.atlas.game, placed) && sits(self.atlas.game, self.state, placed)
            })
        }));
        let alive = |character: usize| {
            self.state
                .characters
                .get(character)
                .filter(|placed| placed.enabled && placed.character.is_some())
        };
        // Other enemies can stand in the way, as a guard on the only cell in reach.
        if wanted.iter().any(|&character| {
            alive(character).is_some_and(|placed| self.fight_from(placed).is_none())
        }) {
            wanted.extend((0..all).filter(|&character| {
                alive(character).is_some_and(|placed| is_enemy(self.atlas.game, placed))
            }));
        }
        for character in wanted {
            let Some(placed) = alive(character) else {
                continue;
            };
            if let Some((node, way, with)) = self.fight_from(placed) {
                goals.push(Goal {
                    key: Key::Kill { zone, character },
                    node,
                    deed: Deed::Kill { character, with },
                    cost: way.cost + preference::KILL,
                    again: false,
                });
            }
        }
    }

    /// Marcus, and the character of a gate.
    fn people(&self, goals: &mut Vec<Goal>) {
        let Some(cell) = self.cell().filter(|cell| !cell.solved) else {
            return;
        };
        let gate_character = cell.gate.and(cell.hotspot_item);
        let desk = (cell.kind == Some(START_CELL_KIND)).then_some(MARCUS_DESK);
        let zone = &self.state.zone;
        for y in 0..zone.height {
            for x in 0..zone.width {
                let at = Position { x, y };
                let tile = self.state.tile(at, OBJECT_LAYER);
                if tile.is_none() || (tile != gate_character && tile != desk) {
                    continue;
                }
                if tile == gate_character {
                    self.give(at, goals);
                }
                if let Some((node, way, heading)) = self.next_to(at, false) {
                    goals.push(Goal {
                        key: Key::Talk {
                            zone: self.spot.zone,
                            x,
                            y,
                        },
                        node,
                        deed: Deed::Bump(heading),
                        cost: way.cost + preference::TALK,
                        again: false,
                    });
                }
            }
        }
    }
}

fn has_instruction(action: &Action, opcode: u16) -> bool {
    action
        .instructions
        .iter()
        .any(|command| command.opcode == opcode)
}

/// The weapon that the item `item` gives.
#[must_use]
pub fn weapon_of(game: &GameData, item: u16) -> Option<&Character> {
    let is_weapon = game
        .tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.has(flags::WEAPON));
    game.characters
        .values()
        .filter(|_| is_weapon)
        .find(|character| character.frames[ITEM_FRAME] == Some(item))
}

/// The action changes something that can bring the game forward, and does not end it as
/// lost.
fn is_useful(action: &Action) -> bool {
    const USEFUL: [u16; 16] = [
        i::PLACE_TILE,
        i::MOVE_TILE,
        i::REMOVE_TILE,
        i::ENABLE_HOTSPOT,
        i::SET_COUNTER,
        i::ADD_TO_COUNTER,
        i::MOVE_HERO,
        i::WALK_HERO,
        i::ENABLE_CHARACTER,
        i::DISABLE_CHARACTER,
        i::DISABLE_ALL_CHARACTERS,
        i::WIN_GAME,
        i::ADD_ITEM,
        i::TAKE_ITEM_AT,
        i::MARK_PUZZLE_SOLVED,
        i::CHANGE_ZONE,
    ];
    /// With only these, an action that moves the hero is a part of a way.
    const MORE_THAN_A_WAY: [u16; 7] = [
        i::ENABLE_HOTSPOT,
        i::SET_COUNTER,
        i::WIN_GAME,
        i::ADD_ITEM,
        i::TAKE_ITEM_AT,
        i::MARK_PUZZLE_SOLVED,
        i::ADD_TO_COUNTER,
    ];
    let only_moves = moves_hero_to(action, 0).is_some()
        && !stays_at_bump(action)
        && !MORE_THAN_A_WAY
            .iter()
            .any(|&opcode| has_instruction(action, opcode));
    !only_moves && USEFUL.iter().any(|&opcode| has_instruction(action, opcode))
}

/// How often the player tried each goal, and the mark of its zone at the last try.
#[derive(Debug, Default)]
pub struct Tries {
    tried: HashMap<Key, (u32, u64)>,
}

impl Tries {
    const IN_ALL: u32 = 12;
    /// An item that does not work now can work after another script.
    const USES: u32 = 40;
    /// Each hit is a progress.
    const FIGHTS: u32 = 60;

    pub fn allow(&self, key: Key, mark: u64) -> bool {
        self.tried.get(&key).is_none_or(|&(count, last)| {
            let most = if matches!(key, Key::Kill { .. }) {
                Self::FIGHTS
            } else if matches!(key, Key::Give { .. }) {
                Self::USES
            } else {
                Self::IN_ALL
            };
            count < most && last != mark
        })
    }

    /// Two scripts can undo each other, for example two switches: a script that ran some
    /// times already comes after other goals.
    pub fn price(&self, key: Key) -> u32 {
        const PRICE: u32 = 60;
        let count = self.tried.get(&key).map_or(0, |&(count, _)| count);
        if matches!(key, Key::Script { .. }) {
            count * PRICE
        } else {
            0
        }
    }

    /// Permits a new try of each goal, also when nothing changed: a character or a random
    /// number can make a difference.
    pub fn forgive(&mut self) {
        for (_, mark) in self.tried.values_mut() {
            *mark = !*mark;
        }
    }

    pub fn count(&mut self, key: Key, mark: u64) {
        let entry = self.tried.entry(key).or_default();
        *entry = (entry.0 + 1, mark);
    }
}

/// The script `action` of `zone` starts with a bump on a person who gives a healing item
/// to a hurt hero, as José in the town: next to the cell where a script of the zone puts
/// the item.
pub fn heals(atlas: &Atlas, zone: u16, action: usize) -> bool {
    let actions = atlas.actions(zone);
    let looks_at_health = actions
        .iter()
        .flat_map(|action| &action.conditions)
        .any(|condition| condition.opcode == c::HEALTH_BELOW);
    let Some((_, bumped, true)) = actions.get(action).and_then(trigger_at) else {
        return false;
    };
    looks_at_health
        && actions
            .iter()
            .flat_map(|action| &action.instructions)
            .filter(|command| command.opcode == i::TAKE_ITEM_AT)
            .filter(|command| {
                u16::try_from(command.arguments[0])
                    .is_ok_and(|item| atlas.tile_has(item, flags::HEALING))
            })
            .filter_map(|command| position(command.arguments[1], command.arguments[2]))
            .any(|at| at.x.abs_diff(bumped.x) <= 1 && at.y.abs_diff(bumped.y) <= 1)
}

/// The cells of the scripts of a zone that the hero can start now.
pub fn trigger_cells(atlas: &Atlas, zone: u16, map: Option<usize>) -> Vec<Position> {
    let Some(state) = atlas.zone(zone) else {
        return Vec::new();
    };
    atlas
        .actions(zone)
        .iter()
        .zip(&state.actions_enabled)
        .filter(|(action, enabled)| **enabled && is_useful(action))
        .filter_map(|(action, _)| {
            let (trigger, cell) = match atlas.item_use(action, map) {
                Some((item, at)) => (
                    Trigger {
                        used_item: Some((at, item)),
                        ..Trigger::default()
                    },
                    at,
                ),
                None => trigger_at(action).map(|(trigger, cell, _)| (trigger, cell))?,
            };
            atlas.can_run(action, &trigger, zone, map).then_some(cell)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use da_engine::World;
    use da_formats::GameData;

    use super::*;
    use crate::route::tests::command;

    const HERB: u16 = 4;

    /// A person at the wall (2, 1) of zone 0: a bump on him puts a healing herb at
    /// `herb_at`, when `looks_at_health`.
    fn healer(looks_at_health: bool, herb_at: (i16, i16)) -> GameData {
        let mut game = da_engine::test_game::game();
        let mut herb = game.tiles[0].clone();
        herb.flags = flags::HEALING;
        game.tiles.push(herb);
        let mut conditions = vec![command(c::BUMP_INTO, &[2, 1, 1])];
        if looks_at_health {
            conditions.push(command(c::HEALTH_BELOW, &[202]));
        }
        let (x, y) = herb_at;
        let herb = i16::try_from(HERB).unwrap();
        game.actions.insert(
            0,
            vec![Action {
                conditions,
                instructions: vec![command(i::TAKE_ITEM_AT, &[herb, x, y])],
            }],
        );
        game
    }

    #[test]
    fn a_person_heals_when_a_bump_gives_a_healing_item_next_to_him() {
        for (looks_at_health, herb_at, heals_hero) in [
            (true, (2, 0), true),
            (false, (2, 0), false),
            (true, (0, 0), false),
        ] {
            let game = healer(looks_at_health, herb_at);
            let world = World::new(&game, 0).unwrap();
            let atlas = Atlas::new(&game, &world);
            assert_eq!(
                heals(&atlas, 0, 0),
                heals_hero,
                "health {looks_at_health}, herb at {herb_at:?}"
            );
        }
    }
}
