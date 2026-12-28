//! The choice of a zone for a world cell (`seg3:0x7F26`), the checks of each zone kind,
//! and the choice of puzzles (`seg3:0x7B72`).

use da_formats::GameKind;
use da_formats::tile::flags;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

use super::{Find, Run};

/// The goal puzzle kind of [`Run::pick_puzzle`].
pub const GOAL: u16 = 9999;
/// The goal puzzle when the history has no goals (`MysteryGO`).
pub const FIRST_GOAL: u16 = 134;
/// Games that the player must win before puzzle [`FIRST_GOAL`] can be the goal.
const GAMES_BEFORE_FIRST_GOAL: u16 = 10;
/// Characters that the first gate never needs ("Chico", "Conchita", "Lola").
const NOT_FOR_THE_FIRST_GATE: [u16; 3] = [540, 542, 543];

/// Hotspot kinds that the generator uses, in addition to [`hotspot_kind`].
pub(super) mod kind {
    /// The place for an item that a zone gives.
    pub const ITEM: u32 = 0;
    /// The place for a character item (IZX3).
    pub const CHARACTER: u32 = 1;
    pub const WEAPON: u32 = 2;
    /// The door to the other end of a tunnel.
    pub const TUNNEL: u32 = 3;
    pub const MAP: u32 = 5;
    /// Kinds whose argument is an item that the zone needs.
    pub const LOCKS: [u32; 3] = [6, 7, 8];
    /// The place for the item that a zone needs.
    pub const NEED: u32 = 12;
    /// An arrival point.
    pub const ARRIVAL: u32 = 13;
}

/// A hotspot argument that the original takes as a number of 0 or more.
fn argument(hotspot: &Hotspot) -> Option<u16> {
    hotspot
        .argument
        .filter(|&value| i16::try_from(value).is_ok())
}

impl Run<'_> {
    fn zone_exists(&self, zone: u16) -> bool {
        usize::from(zone) < self.data.zones.len()
    }

    fn zone_kind(&self, zone: u16) -> Option<u16> {
        let zone = self.data.zones.get(usize::from(zone))?;
        (zone.unknown == 0 || self.data.kind == GameKind::Yoda).then_some(zone.kind)
    }

    /// Yoda Stories only: the second list of items that a goal zone needs.
    fn second_needs(&self, zone: u16) -> &[u16] {
        self.data
            .zone_extras
            .get(usize::from(zone))
            .map_or(&[], |extras| extras.goal_items.as_slice())
    }

    pub(super) fn hotspots(&self, zone: u16) -> &[Hotspot] {
        self.zones.hotspots.get(&zone).map_or(&[], Vec::as_slice)
    }

    fn needs(&self, zone: u16) -> &[u16] {
        self.data
            .zone_extras
            .get(usize::from(zone))
            .map_or(&[], |extras| extras.zaux_items.as_slice())
    }

    fn gives(&self, zone: u16) -> &[u16] {
        self.data
            .zone_extras
            .get(usize::from(zone))
            .map_or(&[], |extras| extras.zax2_items.as_slice())
    }

    fn characters(&self, zone: u16) -> &[u16] {
        self.data
            .zone_extras
            .get(usize::from(zone))
            .map_or(&[], |extras| extras.zax3_npcs.as_slice())
    }

    /// The zones that the door hotspots (kind 9) of `zone` lead to, in hotspot order.
    fn doors(&self, zone: u16) -> Vec<u16> {
        self.hotspots(zone)
            .iter()
            .filter(|hotspot| hotspot.kind == hotspot_kind::DOOR_IN)
            .filter_map(argument)
            .collect()
    }

    /// The same, also for a door without an argument (`seg3:0x6124` and `seg3:0x627A`
    /// do not check it). Such a door leads to no zone here.
    fn all_doors(&self, zone: u16) -> Vec<Option<u16>> {
        self.hotspots(zone)
            .iter()
            .filter(|hotspot| hotspot.kind == hotspot_kind::DOOR_IN)
            .map(argument)
            .collect()
    }

    pub(super) fn hotspots_of_kind(&self, zone: u16, kind: u32) -> Vec<usize> {
        self.hotspots(zone)
            .iter()
            .enumerate()
            .filter(|(_, hotspot)| hotspot.kind == kind)
            .map(|(index, _)| index)
            .collect()
    }

    pub(super) fn put_on_hotspot(&mut self, zone: u16, index: usize, item: u16) {
        if let Some(hotspot) = self
            .zones
            .hotspots
            .get_mut(&zone)
            .and_then(|hotspots| hotspots.get_mut(index))
        {
            hotspot.argument = Some(item);
            hotspot.enabled = 1;
        }
    }

    pub(super) fn has_arrival_point(&self, zone: u16) -> bool {
        self.hotspots(zone)
            .iter()
            .any(|hotspot| hotspot.kind == kind::ARRIVAL)
    }

    /// The argument of the first tunnel hotspot. A tunnel hotspot without an argument
    /// counts as none; the original data has no such hotspot.
    pub(super) fn first_tunnel_door(&self, zone: u16) -> Option<u16> {
        self.hotspots(zone)
            .iter()
            .find(|hotspot| hotspot.kind == kind::TUNNEL)
            .and_then(argument)
    }

    /// `seg3:0x6BDA`: the zone does not exist or is used.
    pub(super) fn zone_taken(&self, zone: u16) -> bool {
        !self.zone_exists(zone) || self.used_zones.contains(&zone)
    }

    pub(super) fn item_used(&self, item: u16) -> bool {
        self.used_items.contains(&item)
    }

    /// `seg3:0x6B42`: adds the item to the used items, once.
    pub(super) fn use_item(&mut self, item: Option<u16>) {
        if let Some(item) = item
            && !self.item_used(item)
        {
            self.used_items.push(item);
        }
    }

    /// `seg3:0x6AC8`: removes the first entry of the item from the used items.
    pub(super) fn release_item(&mut self, item: Option<u16>) {
        if let Some(position) = self.used_items.iter().position(|&used| Some(used) == item) {
            self.used_items.remove(position);
        }
    }

    pub(super) fn puzzle_item(&self, puzzle: Option<u16>) -> Option<u16> {
        self.data.puzzles.get(&puzzle?).map(|puzzle| puzzle.item)
    }

    /// `seg3:0x83D6`: no item that the zone (or a zone behind its doors) locks with is
    /// used yet.
    pub(super) fn locks_free(&self, zone: u16) -> bool {
        if !self.zone_exists(zone) {
            return false;
        }
        self.hotspots(zone)
            .iter()
            .all(|hotspot| match argument(hotspot) {
                Some(item) if kind::LOCKS.contains(&hotspot.kind) => !self.item_used(item),
                Some(door) if hotspot.kind == hotspot_kind::DOOR_IN => self.locks_free(door),
                _ => true,
            })
    }

    /// `seg3:0x849C`: marks the lock items of the zone, and of the zones behind its
    /// doors, used.
    pub(super) fn use_locks(&mut self, zone: u16) {
        let hotspots = self.hotspots(zone).to_vec();
        for hotspot in hotspots {
            match argument(&hotspot) {
                Some(item) if kind::LOCKS.contains(&hotspot.kind) => self.use_item(Some(item)),
                Some(door) if hotspot.kind == hotspot_kind::DOOR_IN && self.zone_exists(door) => {
                    self.use_locks(door);
                }
                _ => {}
            }
        }
    }

    /// `seg3:0x7DC4`.
    pub(super) fn shuffle(&mut self, values: &mut Vec<u16>) {
        let count = values.len();
        let mut source: Vec<Option<u16>> = values.iter().copied().map(Some).collect();
        let mut target: Vec<Option<u16>> = vec![None; count];
        for value in &mut source {
            let index = self.dice.below(count);
            if target[index].is_none() {
                target[index] = value.take();
            }
        }
        for value in source.iter_mut().rev() {
            let skipped = value.is_none() && self.data.kind == GameKind::Indy;
            while !skipped && target.contains(&None) {
                let index = self.dice.below(count);
                if target[index].is_none() {
                    target[index] = value.take();
                    break;
                }
            }
        }
        *values = target.into_iter().flatten().collect();
    }

    /// `seg3:0x7B72`: a random puzzle of `kind` (10, 15, 16 or [`GOAL`]) that is not used;
    /// for the gate kinds its item must be `item`.
    pub(super) fn pick_puzzle(&mut self, kind: u16, item: Option<u16>) -> Option<u16> {
        let puzzle_type = match kind {
            10 => 2,
            15 => 1,
            16 => 0,
            _ => 3,
        };
        let fits = |run: &Self, number: u16| {
            run.data
                .puzzles
                .get(&number)
                .is_some_and(|puzzle| puzzle.kind & 0xFFFF == puzzle_type && puzzle.kind >> 16 == 0)
        };
        let mut candidates: Vec<u16> = self
            .data
            .puzzles
            .keys()
            .copied()
            .filter(|&number| fits(self, number))
            .filter(|&number| kind == GOAL || !self.used_puzzles.contains(&number))
            .filter(|&number| kind != GOAL || self.can_be_goal(number))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        self.shuffle(&mut candidates);
        candidates.into_iter().find(|&number| {
            !self.used_puzzles.contains(&number)
                && fits(self, number)
                && (kind == GOAL || self.puzzle_item(Some(number)) == item)
        })
    }

    fn can_be_goal(&self, puzzle: u16) -> bool {
        let is_new = self.options.fixed_goal.is_some() || !self.recent_goals.contains(&puzzle);
        is_new
            && match self.data.kind {
                GameKind::Indy => {
                    puzzle != FIRST_GOAL || self.options.games_won >= GAMES_BEFORE_FIRST_GOAL
                }
                GameKind::Yoda => super::yoda::goals(self.options.planet).contains(&puzzle),
            }
    }

    /// A random zone that passes the check of its `kind`. `item` and `gate` are for the kind
    /// checks.
    pub(super) fn choose_zone(
        &mut self,
        ring: usize,
        item: Option<u16>,
        gate: Option<usize>,
        kind: u16,
    ) -> Option<u16> {
        self.choose_zone_that(kind, |run, zone| {
            run.zone_fits(ring, item, gate, kind, zone)
        })
    }

    /// `seg3:0x7F26`: a random zone of `kind` that is not used and that `fits`. In Yoda
    /// Stories it is a zone of the planet of the world.
    pub(super) fn choose_zone_that(
        &mut self,
        kind: u16,
        mut fits: impl FnMut(&mut Self, u16) -> bool,
    ) -> Option<u16> {
        if !matches!(kind, 1..=7 | 10 | 11 | 15 | 16 | 17) {
            return None;
        }
        let mut candidates: Vec<u16> = (0..self.data.zones.len())
            .filter_map(|zone| u16::try_from(zone).ok())
            .filter(|&zone| {
                let found = &self.data.zones[usize::from(zone)];
                let has_kind =
                    found.kind == kind || (kind == 17 && self.zone_kind(zone) == Some(18));
                has_kind && self.is_on_planet(zone)
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        self.shuffle(&mut candidates);
        let replay = self.options.fixed_goal.is_some_and(|goal| goal > 0);
        candidates
            .into_iter()
            .find(|&zone| (!self.zone_taken(zone) || (kind == 10 && replay)) && fits(self, zone))
    }

    fn is_on_planet(&self, zone: u16) -> bool {
        self.data.kind == GameKind::Indy
            || self
                .data
                .zone_extras
                .get(usize::from(zone))
                .is_some_and(|extras| extras.planet == self.options.planet)
    }

    /// Yoda Stories only: a random item of the second list of a goal zone that is not used.
    pub(super) fn pick_second_needed(&mut self, zone: u16) -> Option<u16> {
        self.behind_doors(zone, &mut |run, zone| {
            let candidates: Vec<u16> = run
                .second_needs(zone)
                .iter()
                .copied()
                .filter(|&item| !run.item_used(item))
                .collect();
            (!candidates.is_empty()).then(|| candidates[run.dice.below(candidates.len())])
        })
    }

    /// Yoda Stories only: the zone has `item` in its second list.
    pub(super) fn needs_second_item(&mut self, item: Option<u16>, zone: u16) -> bool {
        self.behind_doors(zone, &mut |run, zone| {
            item.filter(|item| run.second_needs(zone).contains(item))
        })
        .is_some()
    }

    fn zone_fits(
        &mut self,
        ring: usize,
        item: Option<u16>,
        gate: Option<usize>,
        kind: u16,
        zone: u16,
    ) -> bool {
        match kind {
            1 => !self.zones.bare_walkthru || self.hotspots(zone).is_empty(),
            2..=7 => self.zone_kind(zone) == Some(kind) && self.take_tunnel_item(ring, zone),
            10 | 15 | 16 => self.gate_fits(item, gate.unwrap_or(0), kind, zone),
            17 => self.find_fits(item, zone),
            _ => true,
        }
    }

    /// `seg3:0x6806`: takes a random item that the zone needs and adds it to the finds.
    fn take_tunnel_item(&mut self, ring: usize, zone: u16) -> bool {
        if self.needs(zone).is_empty() || !self.locks_free(zone) {
            return false;
        }
        let candidates: Vec<u16> = self
            .needs(zone)
            .iter()
            .copied()
            .filter(|&item| !self.item_used(item))
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let item = candidates[self.dice.below(candidates.len())];
        if let [entry] = *self.gives(zone) {
            if self.used_entries.contains(&entry) {
                return false;
            }
            self.used_entries.push(entry);
        }
        let ring = if self.zone_kind(zone) == Some(6) {
            super::TUNNEL_RING
        } else {
            ring
        };
        self.finds.insert(0, Find { ring, item });
        self.use_item(Some(item));
        self.last.needed = Some(item);
        self.use_locks(zone);
        true
    }

    /// The check of kinds 10, 15 and 16: the gate zone gives `item` and needs the item of
    /// a new puzzle, which becomes entry `gate` of the gate puzzles.
    fn gate_fits(&mut self, item: Option<u16>, gate: usize, kind: u16, zone: u16) -> bool {
        if self.zone_kind(zone) != Some(kind) || !self.gives_item(item, zone) {
            return false;
        }
        let Some(needed) = self.pick_needed(gate, zone) else {
            return false;
        };
        let Some(puzzle) = self.pick_puzzle(kind, Some(needed)) else {
            return false;
        };
        self.gate_puzzles[gate] = Some(puzzle);
        let fits = match kind {
            10 => self.last_gate_fits(gate, zone),
            15 => self.lock_gate_fits(gate, zone),
            _ => self.character_gate_fits(gate, zone),
        };
        if !fits {
            if kind == 10 {
                self.gate_puzzles[gate] = None;
            }
            return false;
        }
        self.used_puzzles.push(puzzle);
        self.use_item(Some(needed));
        true
    }

    /// `seg3:0x7A42`: a random item that the zone needs and that is not used.
    pub(super) fn pick_needed(&mut self, gate: usize, zone: u16) -> Option<u16> {
        let candidates: Vec<u16> = self
            .needs(zone)
            .iter()
            .copied()
            .filter(|&item| !self.item_used(item))
            .filter(|item| {
                gate != 0
                    || self.data.kind == GameKind::Yoda
                    || !NOT_FOR_THE_FIRST_GATE.contains(item)
            })
            .collect();
        if !candidates.is_empty() {
            return Some(candidates[self.dice.below(candidates.len())]);
        }
        self.doors(zone)
            .into_iter()
            .find_map(|door| self.pick_needed(gate, door))
    }

    /// Looks in the zone, and then behind its doors, until `look` gives a result.
    fn behind_doors<T>(
        &mut self,
        zone: u16,
        look: &mut impl FnMut(&mut Self, u16) -> Option<T>,
    ) -> Option<T> {
        if !self.zone_exists(zone) {
            return None;
        }
        if let Some(found) = look(self, zone) {
            return Some(found);
        }
        self.doors(zone)
            .into_iter()
            .find_map(|door| self.behind_doors(door, look))
    }

    /// `seg3:0x5580`.
    pub(super) fn needs_item(&mut self, item: Option<u16>, zone: u16) -> bool {
        self.behind_doors(zone, &mut |run, zone| {
            item.filter(|item| run.needs(zone).contains(item))
        })
        .is_some()
    }

    /// `seg3:0x565C`.
    pub(super) fn gives_item(&mut self, item: Option<u16>, zone: u16) -> bool {
        self.behind_doors(zone, &mut |run, zone| {
            item.filter(|item| run.gives(zone).contains(item))
        })
        .is_some()
    }

    /// `seg3:0x585C`.
    fn has_character(&mut self, item: u16, zone: u16) -> bool {
        self.behind_doors(zone, &mut |run, zone| {
            run.characters(zone).contains(&item).then_some(())
        })
        .is_some()
    }

    /// `seg3:0x5738`: a random character item (IZX3) that is not used.
    pub(super) fn pick_character(&mut self, zone: u16) -> Option<u16> {
        self.behind_doors(zone, &mut |run, zone| {
            let candidates: Vec<u16> = run
                .characters(zone)
                .iter()
                .copied()
                .filter(|&item| !run.item_used(item))
                .collect();
            (!candidates.is_empty()).then(|| candidates[run.dice.below(candidates.len())])
        })
    }

    /// `seg3:0x5A2E` (`ITEM` hotspots for the items that a zone gives) and `seg3:0x5BF6`
    /// (`CHARACTER` hotspots for its character items): puts `item` on a random hotspot of
    /// the kind.
    pub(super) fn place_on_random_hotspot(
        &mut self,
        item: Option<u16>,
        zone: u16,
        hotspot: u32,
    ) -> Option<u16> {
        let item = item?;
        self.behind_doors(zone, &mut |run, zone| {
            let list = if hotspot == kind::ITEM {
                run.gives(zone)
            } else {
                run.characters(zone)
            };
            let entries = list.iter().filter(|&&entry| entry == item).count();
            (0..entries).find_map(|_| {
                let places = run.hotspots_of_kind(zone, hotspot);
                if places.is_empty() {
                    return None;
                }
                let place = places[run.dice.below(places.len())];
                run.put_on_hotspot(zone, place, item);
                Some(item)
            })
        })
    }

    /// `seg3:0x5DC6`: the zone of the last gate, which gives the goal item.
    fn last_gate_fits(&mut self, gate: usize, zone: u16) -> bool {
        if self.zone_kind(zone) != Some(10) {
            return false;
        }
        let need = self.puzzle_item(self.gate_puzzles[gate]);
        let give = self.puzzle_item(self.gate_puzzles.get(gate + 1).copied().flatten());
        if !self.locks_free(zone) {
            return false;
        }
        let character = self.pick_character(zone);
        let has_character = character.is_some_and(|item| self.has_character(item, zone));
        if !self.needs_item(need, zone) || !self.gives_item(give, zone) {
            return false;
        }
        if has_character {
            if self
                .place_on_random_hotspot(character, zone, kind::CHARACTER)
                .is_none()
            {
                return false;
            }
            self.last.hotspot_item = character;
        } else {
            if self.needed_in_zone(need, zone).is_none()
                || self
                    .place_on_random_hotspot(give, zone, kind::ITEM)
                    .is_none()
            {
                return false;
            }
            self.last.hotspot_item = None;
            self.use_item(need);
            self.use_item(give);
        }
        self.last.given = give;
        self.last.needed = need;
        self.last.gate = Some(gate);
        self.use_locks(zone);
        true
    }

    /// `seg3:0x5958`.
    fn needed_in_zone(&mut self, item: Option<u16>, zone: u16) -> Option<u16> {
        self.behind_doors(zone, &mut |run, zone| {
            item.filter(|item| run.needs(zone).contains(item))
        })
    }

    /// `seg3:0x5F80`: a gate zone where a character wants the item.
    fn character_gate_fits(&mut self, gate: usize, zone: u16) -> bool {
        if self.zone_kind(zone) != Some(16) || !self.locks_free(zone) {
            return false;
        }
        let puzzle = self.gate_puzzles[gate];
        let next = if gate + 1 < self.gate_puzzles.len() {
            self.gate_puzzles[gate + 1]
        } else {
            None
        };
        if self.puzzle_item(puzzle).is_none() {
            return false;
        }
        let need = self.puzzle_item(puzzle);
        let give = self.puzzle_item(next);
        let Some(character) = self.pick_character(zone) else {
            return false;
        };
        if !self.needs_item(need, zone) || (give.is_some() && !self.gives_item(give, zone)) {
            return false;
        }
        if self
            .place_on_random_hotspot(Some(character), zone, kind::CHARACTER)
            .is_none()
        {
            return false;
        }
        self.last.hotspot_item = Some(character);
        self.last.given = give;
        self.last.needed = need;
        self.last.gate = Some(gate);
        self.use_item(Some(character));
        self.use_locks(zone);
        true
    }

    /// `seg3:0x643C`: a gate zone with a lock: the needed item goes on its `NEED`
    /// hotspot, the given item on a random `ITEM` hotspot.
    fn lock_gate_fits(&mut self, gate: usize, zone: u16) -> bool {
        if self.zone_kind(zone) != Some(15) || !self.characters(zone).is_empty() {
            return false;
        }
        let need = self.puzzle_item(self.gate_puzzles[gate]);
        let give = self.puzzle_item(self.gate_puzzles.get(gate + 1).copied().flatten());
        self.use_item(need);
        self.use_item(give);
        if !self.locks_free(zone) {
            // The original releases `need` two times and keeps `give` used.
            self.release_item(need);
            self.release_item(need);
            return false;
        }
        if !self.put_needed(need, zone) || !self.put_given(give, zone) {
            return false;
        }
        self.last.gate = Some(gate);
        self.use_locks(zone);
        true
    }

    /// `seg3:0x6124`: puts the item on the first `NEED` hotspot of a zone that needs it.
    fn put_needed(&mut self, item: Option<u16>, zone: u16) -> bool {
        if let Some(item) = item
            && self.needs(zone).contains(&item)
            && let Some(&place) = self.hotspots_of_kind(zone, kind::NEED).first()
        {
            self.put_on_hotspot(zone, place, item);
            self.use_item(Some(item));
            self.last.needed = Some(item);
            return true;
        }
        self.all_doors(zone)
            .into_iter()
            .any(|door| door.is_some_and(|door| self.put_needed(item, door)))
    }

    /// `seg3:0x627A`: puts the item on a random `ITEM` hotspot of a zone that gives it.
    fn put_given(&mut self, item: Option<u16>, zone: u16) -> bool {
        if let Some(item) = item
            && self.gives(zone).contains(&item)
        {
            let places = self.hotspots_of_kind(zone, kind::ITEM);
            if !places.is_empty() {
                let place = places[self.dice.below(places.len())];
                self.put_on_hotspot(zone, place, item);
                self.use_item(Some(item));
                self.last.given = Some(item);
                return true;
            }
        }
        self.all_doors(zone)
            .into_iter()
            .any(|door| door.is_some_and(|door| self.put_given(item, door)))
    }

    /// `seg3:0x659A`: a zone with no needs and no characters that gives the item on a
    /// hotspot of the kind of the item.
    fn find_fits(&mut self, item: Option<u16>, zone: u16) -> bool {
        if !self.locks_free(zone)
            || !self.needs(zone).is_empty()
            || !self.characters(zone).is_empty()
        {
            return false;
        }
        let Some(item) = item else {
            return false;
        };
        if !self.gives(zone).contains(&item) {
            let found = self
                .doors(zone)
                .into_iter()
                .any(|door| self.find_fits(Some(item), door));
            if found && self.data.kind == GameKind::Yoda {
                self.use_locks(zone);
            }
            return found;
        }
        let tile_flags = self
            .data
            .tiles
            .get(usize::from(item))
            .map_or(0, |tile| tile.flags);
        let hotspot = if tile_flags & flags::WEAPON != 0 {
            kind::WEAPON
        } else if tile_flags & flags::MAP != 0 {
            kind::MAP
        } else {
            kind::ITEM
        };
        let places = self.hotspots_of_kind(zone, hotspot);
        if places.is_empty() {
            return false;
        }
        let place = places[self.dice.below(places.len())];
        self.put_on_hotspot(zone, place, item);
        self.use_item(Some(item));
        self.last.given = Some(item);
        self.use_locks(zone);
        true
    }
}
