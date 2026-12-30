//! The goals of the player: each thing in the world that can bring the game forward now.

use std::collections::{BTreeSet, HashMap, HashSet};

use da_engine::{
    OBJECT_LAYER, PlacedCharacter, Position, Rules, Trigger, WHIP_ITEM, ZoneState, gives_goal,
    hit_cells, yoda,
};
use da_formats::action::Action;
use da_formats::character::{Character, ITEM_FRAME};
use da_formats::opcode::{conditions as c, instructions as i};
use da_formats::tile::flags;
use da_formats::zone_extras::{CharacterPlacement, LeftItem, hotspot_kind};
use da_formats::{GameData, GameKind};

use crate::fight::is_enemy;
use crate::route::{
    Atlas, HEADINGS, Node, Routes, Spot, hero_cell, moves_hero_to, position, sits, stays_at_bump,
    trigger_at,
};
use da_engine::Heading;

/// The hotspot that takes the item that the world cell needs.
const NEEDS_ITEM: u32 = 12;
/// The hotspot with the item that a zone gives.
const ZONE_ITEM: u32 = 0;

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
    /// Goes with the ship of Yoda Stories to the other world map.
    Fly {
        zone: u16,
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
    /// Swings the weapon of this item in this direction: the whip at a thing two cells
    /// away, or a weapon of Yoda Stories on the target of a script.
    Swing {
        item: u16,
        heading: Heading,
    },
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
            | Self::Fly { zone }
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
    pub const FLY: u32 = 100;
    pub const FLY_BACK: u32 = 400;
    /// A switch that puts back what it did, before the hero looked at the other zones.
    pub const PUT_BACK: u32 = 300;
    /// The only item of its kind, when a zone of the end of the game can use it too.
    pub const KEEP: u32 = 400;
    /// The ship, before Yoda gave his item.
    pub const TOO_EARLY: u32 = 5000;
}

/// All goals that the hero can reach now.
pub fn goals(atlas: &Atlas, routes: &Routes) -> Vec<Goal> {
    let mut goals: Vec<Goal> = routes
        .zones()
        .flat_map(|zone| zone_goals(atlas, routes, zone))
        .collect();
    let last_zones = atlas.last_zones();
    for goal in &mut goals {
        if let Deed::Use { item, .. } = goal.deed
            && !last_zones.contains(&goal.key.zone())
            && atlas.count(item) == 1
            && last_zones.iter().any(|&zone| atlas.uses_item(zone, item))
        {
            goal.cost += preference::KEEP;
        }
    }
    goals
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
    if here.is_ship_too_early() {
        for goal in &mut goals {
            if matches!(goal.key, Key::Script { .. } | Key::Fly { .. }) {
                goal.cost += preference::TOO_EARLY;
            }
        }
    }
    goals
}

/// The enemies of a zone in which the hero could not do his goals: they stand in the way.
pub fn guards(atlas: &Atlas, routes: &Routes, zone: u16) -> Vec<Goal> {
    let mut goals = Vec::new();
    if let Some((state, (_, nearest))) = atlas.zone(zone).zip(routes.nearest(zone)) {
        let here = Here {
            atlas,
            routes,
            state,
            spot: nearest.spot,
        };
        here.kills(living_enemies(atlas.game, state), &mut goals);
    }
    goals
}

/// The enemies of a zone that the hero can kill.
pub fn living_enemies<'a>(
    game: &'a GameData,
    state: &'a ZoneState,
) -> impl Iterator<Item = usize> + 'a {
    state
        .characters
        .iter()
        .enumerate()
        .filter(|(_, placed)| {
            placed.enabled
                && placed.character.is_some()
                && is_enemy(game, placed)
                && can_die(game, placed)
        })
        .map(|(index, _)| index)
}

struct Here<'a> {
    atlas: &'a Atlas<'a>,
    routes: &'a Routes,
    state: &'a ZoneState,
    spot: Spot,
}

impl Here<'_> {
    /// The zone has the ship, and a cell of Dagobah still has the item of Yoda: the first
    /// one of the main chain of puzzles.
    fn is_ship_too_early(&self) -> bool {
        self.atlas.map().is_some_and(|map| {
            map.yoda.as_ref().is_some_and(|yoda| yoda.on_dagobah)
                && map
                    .cells
                    .iter()
                    .any(|cell| cell.given_item.is_some() && !cell.finished)
        }) && self
            .state
            .hotspots
            .iter()
            .any(|hotspot| yoda::SHIP_KINDS.contains(&hotspot.kind))
    }

    /// Where the hero starts `action` with a deed on `target`: the cell that the script asks
    /// for, or the nearest cell next to the target.
    fn next_to_for(
        &self,
        action: &Action,
        target: Position,
        diagonal: bool,
    ) -> Option<(usize, Node, Heading)> {
        let Some(cell) = hero_cell(action) else {
            return self.next_to(target, diagonal);
        };
        let (index, node) = self.routes.node(self.spot.zone, cell)?;
        HEADINGS
            .into_iter()
            .find(|heading| heading.from(cell) == Some(target))
            .map(|heading| (index, node, heading))
    }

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

    /// The nearest cell from which a swing of `weapon` hits `target`, and the direction. The
    /// Force goes through all objects (0x403AF0).
    fn attack_from(&self, target: Position, weapon: &Character) -> Option<(usize, Node, Heading)> {
        let is_force = self.atlas.game.kind == GameKind::Yoda
            && weapon.frames[ITEM_FRAME] == Some(yoda::weapon::FORCE);
        let shift = |at: Position, (dx, dy): (i32, i32)| {
            Some(Position {
                x: at.x.checked_add_signed(isize::try_from(dx).ok()?)?,
                y: at.y.checked_add_signed(isize::try_from(dy).ok()?)?,
            })
        };
        HEADINGS[..4]
            .iter()
            .flat_map(|&heading| {
                hit_cells(weapon, (i32::from(heading.dx), i32::from(heading.dy)))
                    .into_iter()
                    .map(move |hit| (hit, heading))
            })
            .filter_map(|(((dx, dy), clear), heading)| {
                let from = shift(target, (-dx, -dy))?;
                let open = is_force
                    || clear.into_iter().all(|cell| {
                        shift(from, cell)
                            .is_some_and(|at| self.state.tile(at, OBJECT_LAYER).is_none())
                    });
                let (index, node) = open
                    .then(|| self.routes.node(self.spot.zone, from))
                    .flatten()?;
                Some((index, node, heading))
            })
            .min_by_key(|(_, node, _)| node.cost)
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
                        .map(|(node, way, _)| (node, way, Some(item)))
                })
        };
        self.next_to(at, false)
            .map(|(node, way, _)| (node, way))
            .or_else(|| {
                let (node, way, _) = self.attack_from(at, in_hand?)?;
                Some((node, way))
            })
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
            let chooses_room = self.atlas.chooses_room(action, zone);
            if self.state.actions_enabled.get(index) != Some(&true)
                || !(is_useful(action) || self.rolls_for_another(action) || chooses_room)
            {
                continue;
            }
            let wins = has_instruction(action, i::WIN_GAME);
            let puts_back = if self.puts_sector_back(action) {
                preference::PUT_BACK
            } else if chooses_room && !self.atlas.opens_once(action, zone) {
                preference::ENTER_AGAIN
            } else {
                0
            };
            let cost = |node: Node, preference: u32| {
                node.cost + puts_back + if wins { preference::WIN } else { preference }
            };
            let key = Key::Script {
                zone,
                action: index,
            };
            if let Some((item, at)) = self.atlas.item_use(action, self.spot.map) {
                goals.extend(self.use_on(action, item, at).map(|(node, way, deed)| Goal {
                    key,
                    node,
                    deed,
                    cost: cost(way, preference::USE),
                    again: false,
                }));
                continue;
            }
            if let Some(cell) = self.opened_by_arrival(action) {
                // A way that a script made can shut when the hero leaves, as the wall panel
                // of zone 377: that arrival comes with the other scripts.
                let is_open_now =
                    |deed: Deed| self.atlas.world.yoda.is_some() && matches!(deed, Deed::Bump(_));
                goals.extend(self.arrival_at(cell).map(|(node, way, deed)| Goal {
                    key,
                    node,
                    deed,
                    cost: way.cost
                        + if is_open_now(deed) {
                            preference::SCRIPT
                        } else {
                            preference::ENTER_AGAIN
                        },
                    again: !is_open_now(deed),
                }));
                continue;
            }
            if let Some((trigger, cell, bump)) = trigger_at(action) {
                if !self.can_run(action, &trigger)
                    || self.counts_back(&trigger)
                    || self.atlas.starts_ride(action, zone)
                    || self.atlas.only_talks(action, zone)
                    || self.atlas.changes_way(action, zone, false)
                {
                    continue;
                }
                let start = if bump {
                    self.next_to_for(action, cell, false)
                        .or_else(|| self.next_to_for(action, cell, true))
                        .map(|(node, way, heading)| (node, way, Deed::Bump(heading)))
                } else {
                    self.routes
                        .node(zone, cell)
                        .map(|(node, way)| (node, way, Deed::Stand))
                };
                let Some((node, way, deed)) = start else {
                    continue;
                };
                goals.push(if self.atlas.boards_ship(action, zone) {
                    self.flight(node, way, deed)
                } else {
                    Goal {
                        key,
                        node,
                        deed,
                        cost: cost(way, preference::SCRIPT),
                        again: false,
                    }
                });
                continue;
            }
            self.entry_or_fight(action, key, goals);
        }
    }

    /// `action` of Yoda Stories rolls a random number, and a useful script waits for it, as
    /// at the locked door of the sandcrawler (zone 269).
    fn rolls_for_another(&self, action: &Action) -> bool {
        self.atlas.world.yoda.is_some()
            && has_instruction(action, i::ROLL_RANDOM)
            && self
                .atlas
                .actions(self.spot.zone)
                .iter()
                .zip(&self.state.actions_enabled)
                .filter(|(waiting, enabled)| **enabled && is_useful(waiting))
                .filter(|(waiting, _)| {
                    [
                        i::ADD_TO_SECTOR_COUNTER,
                        i::SET_SECTOR_COUNTER,
                        i::TAKE_ITEM_AT,
                    ]
                    .iter()
                    .any(|&opcode| has_instruction(waiting, opcode))
                })
                .filter_map(|(waiting, _)| {
                    let roll =
                        |condition: &&da_formats::action::Command| condition.opcode == c::RANDOM_IS;
                    waiting
                        .conditions
                        .iter()
                        .position(|condition| roll(&condition))
                        .map(|index| {
                            let mut rest = Action {
                                conditions: waiting.conditions.clone(),
                                instructions: Vec::new(),
                            };
                            rest.conditions.remove(index);
                            rest
                        })
                })
                .any(|rest| trigger_at(&rest).is_none() && self.can_run(&rest, &Trigger::default()))
    }

    /// How the hero uses `item` on the cell `at` for `action`.
    fn use_on(&self, action: &Action, item: u16, at: Position) -> Option<(usize, Node, Deed)> {
        let trigger = Trigger {
            used_item: Some((at, item)),
            ..Trigger::default()
        };
        if !self.can_run(action, &trigger) || self.counts_back(&trigger) {
            return None;
        }
        let swing = |(node, way, heading)| (node, way, Deed::Swing { item, heading });
        if let Some(weapon) = self.atlas.swung_weapon(item) {
            return self.attack_from(at, weapon).map(swing);
        }
        self.next_to_for(action, at, true)
            .map(|(node, way, _)| (node, way, Deed::Use { item, at }))
            .or_else(|| {
                (item == WHIP_ITEM)
                    .then(|| self.two_cells_from(at))
                    .flatten()
                    .map(swing)
            })
    }

    /// The deed of `trigger` brings the counter of the zone away from the value that a
    /// script waits for, as a lamp of Yoda Stories that must stay off.
    fn counts_back(&self, trigger: &Trigger) -> bool {
        let actions = self.atlas.actions(self.spot.zone);
        let enabled = || {
            actions
                .iter()
                .zip(&self.state.actions_enabled)
                .filter(|(_, enabled)| **enabled)
                .map(|(action, _)| action)
        };
        let step: i32 = enabled()
            .filter(|action| {
                (trigger_at(action).is_some()
                    || self.atlas.item_use(action, self.spot.map).is_some())
                    && has_instruction(action, i::ADD_TO_COUNTER)
                    && self.can_run(action, trigger)
            })
            .flat_map(|action| &action.instructions)
            .filter(|command| command.opcode == i::ADD_TO_COUNTER)
            .map(|command| i32::from(command.arguments[0]))
            .sum();
        let away = |wanted: i16| {
            let missing = i32::from(wanted) - i32::from(self.state.counter);
            missing.signum() == -step.signum()
        };
        let mut wanted = enabled()
            .flat_map(|action| &action.conditions)
            .filter(|condition| condition.opcode == c::COUNTER_IS)
            .map(|condition| condition.arguments[0])
            .peekable();
        step != 0 && wanted.peek().is_some() && wanted.all(away)
    }

    /// The action sets the counter for the other zones of the cell to 0 again.
    fn puts_sector_back(&self, action: &Action) -> bool {
        self.state.sector_counter != 0
            && action
                .instructions
                .iter()
                .any(|command| command.opcode == i::SET_SECTOR_COUNTER && command.arguments[0] == 0)
    }

    /// How the hero arrives at `cell` from another zone: as the last step of a way, or with
    /// a bump in the other zone when a script moves him on from `cell` at once.
    fn arrival_at(&self, cell: Position) -> Option<(usize, Node, Deed)> {
        let zone = self.spot.zone;
        let arrives = self
            .routes
            .node(zone, cell)
            .filter(|&(node, _)| self.routes.comes_from_other_zone(node))
            .map(|(node, way)| (node, way, Deed::Stand));
        arrives.or_else(|| {
            self.atlas
                .bumps_to(zone, cell)
                .flat_map(|(outside, bumped, only)| {
                    HEADINGS[..4].iter().filter_map(move |&heading| {
                        let opposite = Heading::new(-heading.dx, -heading.dy);
                        let from = opposite
                            .from(bumped)
                            .filter(|&from| only.is_none_or(|only| only == from))?;
                        let (node, way) = self.routes.node(outside, from)?;
                        Some((node, way, Deed::Bump(heading)))
                    })
                })
                .min_by_key(|(_, way, _)| way.cost)
        })
    }

    /// The cell where the hero must arrive from another zone for a script that takes
    /// objects out of his way, as at the roof of the palace of Jabba.
    fn opened_by_arrival(&self, action: &Action) -> Option<Position> {
        let arrives = Trigger {
            after_zone_change: true,
            ..Trigger::default()
        };
        let cell = hero_cell(action).filter(|_| {
            action
                .conditions
                .iter()
                .any(|condition| condition.opcode == c::AFTER_ZONE_CHANGE)
        })?;
        let useful = action.instructions.iter().any(|command| {
            let [x, y, layer, tile, _] = command.arguments;
            let Some(at) = position(x, y).filter(|&at| at != cell) else {
                return false;
            };
            let now = self.state.tile(at, OBJECT_LAYER);
            usize::try_from(layer).ok() == Some(OBJECT_LAYER)
                && match command.opcode {
                    i::REMOVE_TILE => now.is_some(),
                    i::PLACE_TILE => {
                        now != u16::try_from(tile).ok() && self.takes_item_with(at, tile)
                    }
                    _ => false,
                }
        });
        (useful && self.can_run(action, &arrives)).then_some(cell)
    }

    /// A script takes an item of the hero when `tile` is at `at`, as a merchant.
    fn takes_item_with(&self, at: Position, tile: i16) -> bool {
        self.atlas
            .actions(self.spot.zone)
            .iter()
            .zip(&self.state.actions_enabled)
            .filter(|(action, enabled)| {
                // In Yoda Stories another script can take it, as at the throne of zone 376.
                **enabled
                    && (has_instruction(action, i::REMOVE_ITEM)
                        || has_instruction(action, i::SET_RANDOM))
            })
            .any(|(action, _)| {
                self.atlas
                    .item_use(action, self.spot.map)
                    .is_some_and(|(_, target)| target == at)
                    && action.conditions.iter().any(|condition| {
                        condition.opcode == c::USE_ITEM_ON && condition.arguments[3] == tile
                    })
            })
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

    /// The flight with the ship to the other world map.
    fn flight(&self, node: usize, way: Node, deed: Deed) -> Goal {
        let map = self.atlas.map().and_then(|map| map.yoda.as_ref());
        let back = map.is_some_and(|map| !map.on_dagobah);
        Goal {
            key: Key::Fly {
                zone: self.spot.zone,
            },
            node,
            deed,
            cost: way.cost
                + if back {
                    preference::FLY_BACK
                } else {
                    preference::FLY
                },
            again: back,
        }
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
            if yoda::SHIP_KINDS.contains(&hotspot.kind)
                && self.atlas.world.yoda.is_some()
                && let Some((node, way)) = self.routes.node(zone, at)
            {
                goals.push(self.flight(node, way, Deed::Stand));
            }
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
    /// hotspot. In zone 400 of Yoda Stories, the scripts only look whether the hero has it.
    fn scripts_use_needed_item(&self) -> bool {
        let Some(item) = self.cell().and_then(|cell| cell.needed_item) else {
            return false;
        };
        let item = i16::try_from(item).unwrap_or(-1);
        self.atlas
            .actions(self.spot.zone)
            .iter()
            .flat_map(|action| &action.conditions)
            .any(|condition| {
                condition.opcode == c::USE_ITEM_ON && condition.arguments[4] == item
                    || self.atlas.world.yoda.is_some()
                        && condition.opcode == c::HAS_ITEM
                        && condition.arguments[0] == item
            })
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
                cost: way.cost
                    + if self.opens_without_item(at) {
                        preference::KEEP
                    } else {
                        preference::USE
                    },
                again: false,
            });
        }
    }

    /// A bump on the lock at `at` opens it: the item is for something else, as in zone 363
    /// with a chest behind the door.
    fn opens_without_item(&self, at: Position) -> bool {
        self.atlas.world.yoda.is_some()
            && self
                .atlas
                .actions(self.spot.zone)
                .iter()
                .zip(&self.state.actions_enabled)
                .filter(|(action, enabled)| **enabled && has_instruction(action, i::REMOVE_TILE))
                .filter(|(action, _)| {
                    trigger_at(action).is_some_and(|(_, cell, bump)| bump && cell == at)
                })
                .any(|(action, _)| {
                    action.conditions.iter().all(|condition| {
                        condition.opcode != c::SECTOR_COUNTER_IS
                            || condition.arguments[0] == self.state.sector_counter
                    })
                })
    }

    /// The character of Yoda Stories leaves an item for a puzzle when it dies.
    fn leaves_useful_item(&self, character: usize) -> bool {
        let zone = self.spot.zone;
        let game = self.atlas.game;
        let left = game
            .zone_extras
            .get(usize::from(zone))
            .and_then(|extras| extras.characters.get(character))
            .and_then(CharacterPlacement::left_item);
        match left {
            Some(LeftItem::OfZone) => self
                .state
                .hotspots
                .iter()
                .any(|hotspot| hotspot.kind == ZONE_ITEM && hotspot.argument > Some(0)),
            Some(LeftItem::Item(item)) => {
                !self.atlas.tile_has(item, flags::WEAPON | flags::HEALING)
            }
            None => false,
        }
    }

    /// The character of Yoda Stories stands on a cell with a door hotspot.
    fn in_door(&self, placed: &PlacedCharacter) -> bool {
        self.atlas.world.yoda.is_some()
            && self.state.hotspots.iter().any(|hotspot| {
                hotspot.kind == hotspot_kind::DOOR_IN
                    && (usize::from(hotspot.x), usize::from(hotspot.y))
                        == (placed.position.x, placed.position.y)
            })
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
            if on_item || self.leaves_useful_item(index) {
                wanted.insert(index);
            }
        }
        for (index, action) in self.atlas.actions(zone).iter().enumerate() {
            // In zone 514 the next enemy comes with a roll after the death of the others.
            let rolls = world.yoda.is_some() && has_instruction(action, i::ROLL_RANDOM);
            if self.state.actions_enabled.get(index) != Some(&true) || !(is_useful(action) || rolls)
            {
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
        // object that hides a switch. An enemy can also stand in a door.
        wanted.extend((0..all).filter(|&character| {
            self.state.characters.get(character).is_some_and(|placed| {
                is_enemy(self.atlas.game, placed)
                    && (sits(self.atlas.game, self.state, placed) || self.in_door(placed))
            })
        }));
        let alive = |character: usize| {
            self.state
                .characters
                .get(character)
                .filter(|placed| placed.enabled && placed.character.is_some())
                .filter(|placed| can_die(self.atlas.game, placed))
        };
        // Other enemies can stand in the way, as a guard on the only cell in reach.
        if wanted.iter().any(|&character| {
            alive(character).is_some_and(|placed| self.fight_from(placed).is_none())
        }) {
            wanted.extend(living_enemies(self.atlas.game, self.state));
        }
        self.kills(
            wanted
                .into_iter()
                .filter(|&character| alive(character).is_some()),
            goals,
        );
    }

    fn kills(&self, characters: impl Iterator<Item = usize>, goals: &mut Vec<Goal>) {
        for character in characters {
            let placed = &self.state.characters[character];
            if let Some((node, way, with)) = self.fight_from(placed) {
                goals.push(Goal {
                    key: Key::Kill {
                        zone: self.spot.zone,
                        character,
                    },
                    node,
                    deed: Deed::Kill { character, with },
                    cost: way.cost + preference::KILL,
                    again: false,
                });
            }
        }
    }

    /// The giver of the goal, and the character of a gate.
    fn people(&self, goals: &mut Vec<Goal>) {
        let Some(cell) = self.cell().filter(|cell| !cell.solved) else {
            return;
        };
        let game = self.atlas.game;
        let gate_character = cell.gate.and(cell.hotspot_item);
        let goal = self
            .atlas
            .map()
            .filter(|_| cell.kind == Some(Rules::of(game.kind).goal_giver_kind))
            .map(|map| map.goal);
        let zone = &self.state.zone;
        for y in 0..zone.height {
            for x in 0..zone.width {
                let at = Position { x, y };
                let tile = self.state.tile(at, OBJECT_LAYER);
                let gives = tile
                    .zip(goal)
                    .is_some_and(|(tile, goal)| gives_goal(game, goal, tile));
                if tile.is_none() || (tile != gate_character && !gives) {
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

/// Some characters of Yoda Stories, as machines, cannot be hurt (0x422860).
pub fn can_die(game: &GameData, placed: &PlacedCharacter) -> bool {
    const CANNOT_BE_HURT: u16 = 0xFFFF;
    game.kind == GameKind::Indy
        || placed
            .character
            .and_then(|number| game.characters.get(&number))
            .is_some_and(|character| character.health != CANNOT_BE_HURT)
}

fn has_instruction(action: &Action, opcode: u16) -> bool {
    action
        .instructions
        .iter()
        .any(|command| command.opcode == opcode)
}

/// The weapon that the item `item` puts in the hand of the hero, if it kills enemies.
#[must_use]
pub fn weapon_of(game: &GameData, item: u16) -> Option<&Character> {
    let kills = game.kind == GameKind::Indy
        || !matches!(item, yoda::weapon::FORCE | yoda::weapon::DETONATOR);
    let is_weapon = kills
        && game
            .tiles
            .get(usize::from(item))
            .is_some_and(|tile| tile.has(flags::WEAPON));
    game.characters
        .values()
        .filter(|_| is_weapon)
        .find(|character| character.frames[ITEM_FRAME] == Some(item))
}

/// The action moves the person or the object on which the hero uses an item, as a guard who
/// goes away for the Force.
fn moves_target_of_item(action: &Action) -> bool {
    action
        .conditions
        .iter()
        .filter(|condition| condition.opcode == c::USE_ITEM_ON)
        .any(|condition| {
            action.instructions.iter().any(|command| {
                command.opcode == i::MOVE_TILE && command.arguments[..3] == condition.arguments[..3]
            })
        })
}

/// The action changes something that can bring the game forward, and does not end it as
/// lost.
fn is_useful(action: &Action) -> bool {
    const USEFUL: [u16; 19] = [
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
        i::SET_SECTOR_COUNTER,
        i::ADD_TO_SECTOR_COUNTER,
        i::SET_RANDOM,
    ];
    /// With only these, an action that moves the hero is a part of a way.
    const MORE_THAN_A_WAY: [u16; 10] = [
        i::ENABLE_HOTSPOT,
        i::SET_COUNTER,
        i::WIN_GAME,
        i::ADD_ITEM,
        i::TAKE_ITEM_AT,
        i::MARK_PUZZLE_SOLVED,
        i::ADD_TO_COUNTER,
        i::SET_SECTOR_COUNTER,
        i::ADD_TO_SECTOR_COUNTER,
        i::SET_RANDOM,
    ];
    let only_moves = moves_hero_to(action, 0).is_some()
        && !walks_on(action)
        && !stays_at_bump(action)
        && !moves_target_of_item(action)
        && !MORE_THAN_A_WAY
            .iter()
            .any(|&opcode| has_instruction(action, opcode));
    !only_moves && USEFUL.iter().any(|&opcode| has_instruction(action, opcode))
}

/// The hero walks from his cell and then walks again, as in the scene with Darth Vader in
/// zone 316: that is a scene and not a way.
fn walks_on(action: &Action) -> bool {
    let from_here = |command: &&da_formats::action::Command| {
        command.opcode == i::WALK_HERO && command.arguments[0] == -1
    };
    action.instructions.iter().filter(from_here).count() > 1
}

/// How often the player tried each goal, and the mark of its zone at the last try.
#[derive(Debug, Default)]
pub struct Tries {
    tried: HashMap<Key, (u32, u64)>,
    /// How often the player tried each goal with the same zone and items. A new permission
    /// does not clear it, so scripts that only talk do not start again for ever.
    same: HashMap<(Key, u64), u32>,
    /// How often the hero went for a goal since the last progress: a script on the way can
    /// take him away before the deed each time.
    pub chosen: HashMap<Key, u32>,
    /// The player counts them: many scripts of Yoda Stories only talk.
    pub strict: bool,
    /// Few tries of each goal brought nothing: the player permits more.
    pub patient: bool,
    /// The scripts that open a way that shuts behind the hero, as the buttons of lifts.
    pub ways: HashSet<Key>,
}

impl Tries {
    const IN_ALL: u32 = 12;
    /// An item that does not work now can work after another script.
    const USES: u32 = 40;
    /// Each hit is a progress.
    const FIGHTS: u32 = 60;
    const SAME: u32 = 3;
    const PATIENT_SAME: u32 = 10;
    const CHOSEN: u32 = 6;
    const PATIENT_CHOSEN: u32 = 15;
    const CHOSEN_FIGHTS: u32 = 30;
    const WAYS: u32 = 25;

    pub fn patient() -> Self {
        Self {
            patient: true,
            ..Self::default()
        }
    }

    pub fn choose(&mut self, key: Key) {
        *self.chosen.entry(key).or_default() += 1;
    }

    /// Many goals in a row brought no progress: now and then a push comes first.
    pub fn is_time_to_push(&self) -> bool {
        const EACH: u32 = 25;
        self.strict && self.chosen.values().sum::<u32>() % EACH == EACH - 1
    }

    pub fn allow(&self, key: Key, mark: u64) -> bool {
        if self.ways.contains(&key) {
            return self
                .tried
                .get(&key)
                .is_none_or(|&(count, _)| count < Self::WAYS);
        }
        let same = self.same.get(&(key, mark)).copied().unwrap_or(0);
        let most_same = if self.patient {
            Self::PATIENT_SAME
        } else {
            Self::SAME
        };
        if matches!(key, Key::Script { .. }) && same >= most_same {
            return false;
        }
        let chosen = if matches!(key, Key::Kill { .. }) {
            Self::CHOSEN_FIGHTS
        } else if self.patient {
            Self::PATIENT_CHOSEN
        } else {
            Self::CHOSEN
        };
        if self.chosen.get(&key).is_some_and(|&count| count >= chosen) {
            return false;
        }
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

    /// The hero went into the zone of `goal` for its script often enough.
    pub fn is_tired_of(&self, goal: &Goal) -> bool {
        const MOST: u32 = 5;
        goal.again
            && self
                .tried
                .get(&goal.key)
                .is_some_and(|&(count, _)| count >= MOST)
    }

    /// Two scripts can undo each other, for example two switches: a script that ran some
    /// times already comes after other goals.
    pub fn price(&self, key: Key, mark: u64) -> u32 {
        const PRICE: u32 = 60;
        /// Nothing changed since such a try: other goals are better.
        const SAME_PRICE: u32 = 400;
        let count = self.tried.get(&key).map_or(0, |&(count, _)| count);
        let same = self.same.get(&(key, mark)).copied().unwrap_or(0);
        if matches!(key, Key::Script { .. }) {
            count * PRICE + same * SAME_PRICE
        } else {
            0
        }
    }

    /// Permits all the tries again in a zone, after the death of an enemy there.
    pub fn forget(&mut self, zone: u16) {
        self.tried
            .retain(|key, _| key.zone() != zone || matches!(key, Key::Kill { .. }));
    }

    /// Permits a new try of each goal, also when nothing changed: a character or a random
    /// number can make a difference.
    pub fn forgive(&mut self) {
        for (count, mark) in self.tried.values_mut() {
            *count = 0;
            *mark = !*mark;
        }
    }

    pub fn count(&mut self, key: Key, mark: u64) {
        let entry = self.tried.entry(key).or_default();
        *entry = (entry.0 + 1, mark);
        *self.same.entry((key, mark)).or_default() += 1;
    }
}

/// The script `action` of `zone` starts with a bump on a person who gives a healing item
/// to a hurt hero, as José in the town: next to the cell where a script of the zone puts
/// the item. In Yoda Stories, a droid of each planet heals the hero himself, after a bump
/// in which he says who he is.
pub fn heals(atlas: &Atlas, zone: u16, action: usize) -> bool {
    let actions = atlas.actions(zone);
    if atlas.world.yoda.is_some() {
        let bumps = |action: &Action| trigger_at(action).filter(|&(_, _, bump)| bump);
        let Some((_, droid, _)) = actions.get(action).and_then(bumps) else {
            return false;
        };
        return actions.iter().any(|other| {
            bumps(other).is_some_and(|(_, cell, _)| cell == droid)
                && other
                    .instructions
                    .iter()
                    .any(|command| command.opcode == i::ADD_HEALTH && command.arguments[0] > 0)
        });
    }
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
    use crate::route::tests::{command, yoda_game, yoda_world};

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

    /// The droid says who he is, and heals at the next bump.
    #[test]
    fn a_droid_of_yoda_stories_heals_at_a_bump() {
        let bump = |x: i16, y: i16, instruction| Action {
            conditions: vec![command(c::BUMP_INTO, &[x, y, 1])],
            instructions: vec![instruction],
        };
        let talk = || command(i::HERO_SAYS, &[]);
        let game = yoda_game(
            vec![
                bump(2, 1, talk()),
                bump(2, 1, command(i::ADD_HEALTH, &[300])),
                bump(0, 1, talk()),
                bump(0, 2, command(i::ADD_HEALTH, &[-50])),
            ],
            Vec::new(),
        );
        let world = yoda_world(&game);
        let atlas = Atlas::new(&game, &world);
        let droids: Vec<bool> = (0..4).map(|action| heals(&atlas, 0, action)).collect();
        assert_eq!(droids, [true, true, false, false]);
    }

    #[test]
    fn a_script_that_changes_nothing_comes_later_and_then_not_at_all() {
        let key = Key::Script { zone: 1, action: 2 };
        let tries_until_no = |mut tries: Tries| {
            let mut count = 0;
            // The state of the zone goes to and fro, as with a switch.
            while tries.allow(key, count % 2) && count < 100 {
                let before = tries.price(key, count % 2);
                tries.count(key, count % 2);
                assert!(tries.price(key, count % 2) > before);
                count += 1;
            }
            count
        };
        let first = tries_until_no(Tries::default());
        assert_eq!(first, u64::from(2 * Tries::SAME));
        assert!(tries_until_no(Tries::patient()) > first);
    }

    #[test]
    fn a_scene_with_two_walks_is_not_only_a_way() {
        let walk = || command(i::WALK_HERO, &[-1, -1, 2, 2]);
        let mut scene = Action {
            conditions: Vec::new(),
            instructions: vec![walk(), command(i::REMOVE_TILE, &[1, 1, 1]), walk()],
        };
        assert!(is_useful(&scene));
        scene.instructions.pop();
        assert!(!is_useful(&scene));
    }
}
