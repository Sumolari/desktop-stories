//! A smaller SoundFont 2 file for a fixed set of MIDI files: [`needs`] finds the presets
//! and drum keys that the files play with the SoundFont synthesizer, and [`subset`] keeps
//! only them. The kept presets, instruments, zones and samples do not change, so the files
//! give the same samples with the subset as with the whole SoundFont.
//!
//! The SoundFont 2 tables (`pdta`, specification 2.04, section 7): each preset (`phdr`)
//! has zones (`pbag`), each zone has generators (`pgen`) and modulators (`pmod`); the
//! generator `instrument` of a preset zone names an instrument (`inst`), whose zones
//! (`ibag`, `igen`, `imod`) name samples (`shdr`) with the generator `sampleID`. A zone
//! without that last generator is the global zone of its preset or instrument. Each table
//! ends with a terminal record.

use std::collections::{BTreeMap, BTreeSet};

use crate::Error;
use crate::midi::{self, Arrangement, Kind, Role};
use crate::soundfont::{Chunk, SAMPLE_GAP, SAMPLE_HEADER, riff_lists, write_sf2};

/// The bank of the drum presets.
const DRUM_BANK: u16 = 128;
/// Generator numbers.
const KEY_RANGE: u16 = 43;
const INSTRUMENT: u16 = 41;
const SAMPLE_ID: u16 = 53;
/// Record sizes of the tables.
const PRESET_HEADER: usize = 38;
const INSTRUMENT_HEADER: usize = 22;
const BAG: usize = 4;
const GENERATOR: usize = 4;
const MODULATOR: usize = 10;
/// The sample type bit of a mono sample; other types have a linked sample.
const MONO_SAMPLE: u16 = 1;

/// What a set of MIDI files plays with the SoundFont synthesizer: the programs of the
/// melodic channels (bank 0) and the keys of the drum channel (drum preset 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    pub programs: BTreeSet<u8>,
    pub drum_keys: BTreeSet<u8>,
}

/// The programs and drum keys of the notes of `files` on the channels that the SoundFont
/// synthesizer plays ([`Arrangement::Extended`]). A channel plays program 0 until its
/// first program change.
///
/// # Errors
/// Returns an error when a file is not a MIDI file.
pub fn needs(files: &[&[u8]]) -> Result<Needs, Error> {
    let mut needs = Needs::default();
    for bytes in files {
        let mut programs = [0_u8; 16];
        for event in midi::timed(bytes)? {
            match event.kind {
                Kind::Program { channel, program } => programs[usize::from(channel)] = program,
                Kind::NoteOn { channel, key, .. } => match Arrangement::Extended.role(channel) {
                    Some(Role::Melodic) => {
                        needs.programs.insert(programs[usize::from(channel)]);
                    }
                    Some(Role::Drums) => {
                        needs.drum_keys.insert(key);
                    }
                    None => {}
                },
                _ => {}
            }
        }
    }
    Ok(needs)
}

/// The SoundFont 2 file `sf2` with only the presets, zones and samples of `needs`: the
/// presets of bank 0 of its programs, and the zones of drum preset 0 (bank 128) and of
/// their instruments that play one of its keys.
///
/// # Errors
/// Returns an error when the data is not a SoundFont 2 file, or its tables are damaged.
pub fn subset(sf2: &[u8], needs: &Needs) -> Result<Vec<u8>, Error> {
    let chunks = riff_lists(sf2)?;
    let tables = Tables::read(&chunks)?;
    let mut out = Out::default();

    // The instruments to keep, with the drum keys that they must play (`None`: all keys).
    let mut wanted: BTreeMap<u16, Option<BTreeSet<u8>>> = BTreeMap::new();
    let mut presets = Vec::new();
    for preset in 0..tables.presets.len().saturating_sub(1) {
        let header = tables.presets[preset];
        let (program, bank) = (u16_at(header, 20), u16_at(header, 22));
        let keys = match bank {
            0 if needs
                .programs
                .contains(&u8::try_from(program).unwrap_or(u8::MAX)) =>
            {
                None
            }
            DRUM_BANK if program == 0 && !needs.drum_keys.is_empty() => Some(&needs.drum_keys),
            _ => continue,
        };
        let zones = tables.preset_zones(preset)?;
        let kept: Vec<Zone<'_>> = zones
            .into_iter()
            .filter(|zone| zone.target(INSTRUMENT).is_none() || zone.plays_any(keys))
            .collect();
        for zone in &kept {
            if let Some(instrument) = zone.target(INSTRUMENT) {
                let keys = keys.map(|keys| zone.keys_of(keys));
                let entry = wanted.entry(instrument).or_insert(Some(BTreeSet::new()));
                *entry = match (entry.take(), keys) {
                    (Some(mut all), Some(keys)) => {
                        all.extend(keys);
                        Some(all)
                    }
                    _ => None,
                };
            }
        }
        presets.push((header, kept));
    }

    let mut instruments = Vec::new();
    let mut samples = BTreeSet::new();
    for (&instrument, keys) in &wanted {
        let zones = tables.instrument_zones(usize::from(instrument))?;
        let kept: Vec<Zone<'_>> = zones
            .into_iter()
            .filter(|zone| zone.target(SAMPLE_ID).is_none() || zone.plays_any(keys.as_ref()))
            .collect();
        for zone in &kept {
            if let Some(sample) = zone.target(SAMPLE_ID) {
                samples.insert(sample);
                let header = tables.sample(usize::from(sample))?;
                if u16_at(header, 44) & MONO_SAMPLE == 0 {
                    samples.insert(u16_at(header, 42));
                }
            }
        }
        instruments.push((instrument, kept));
    }
    // An instrument with no zone for the kept keys plays nothing: it goes, with the preset
    // zones that name it.
    instruments.retain(|(_, zones)| zones.iter().any(|zone| zone.target(SAMPLE_ID).is_some()));
    for (_, zones) in &mut presets {
        zones.retain(|zone| {
            zone.target(INSTRUMENT)
                .is_none_or(|instrument| instruments.iter().any(|(kept, _)| *kept == instrument))
        });
    }

    let new_instrument = renumber(instruments.iter().map(|(instrument, _)| *instrument));
    let new_sample = renumber(samples.iter().copied());
    for (header, zones) in &presets {
        out.preset_header(header, out.preset_bags.len());
        for zone in zones {
            out.zone(zone, &Side::Preset, &new_instrument)?;
        }
    }
    for (instrument, zones) in &instruments {
        out.instrument_header(tables.instruments[usize::from(*instrument)]);
        for zone in zones {
            out.zone(zone, &Side::Instrument, &new_sample)?;
        }
    }
    for &sample in &samples {
        out.sample(&tables, tables.sample(usize::from(sample))?, &new_sample)?;
    }
    out.finish(&tables);
    let smpl: Vec<u8> = out.samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    Ok(write_sf2(
        &chunks,
        &[
            (*b"phdr", &out.preset_headers),
            (*b"pbag", &out.preset_bags),
            (*b"pmod", &out.preset_mods),
            (*b"pgen", &out.preset_gens),
            (*b"inst", &out.instrument_headers),
            (*b"ibag", &out.instrument_bags),
            (*b"imod", &out.instrument_mods),
            (*b"igen", &out.instrument_gens),
            (*b"shdr", &out.sample_headers),
            (*b"smpl", &smpl),
        ],
    ))
}

/// The new numbers of the kept items: their places in the order of the old numbers.
fn renumber(kept: impl Iterator<Item = u16>) -> BTreeMap<u16, u16> {
    kept.zip(0..).collect()
}

fn u16_at(record: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([record[at], record[at + 1]])
}

fn u32_at(record: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]])
}

fn number(value: usize) -> Result<u16, Error> {
    u16::try_from(value).map_err(|_| Error::Unsupported("SoundFont table size".to_owned()))
}

/// The records of the tables of a SoundFont 2 file, and its samples.
struct Tables<'a> {
    presets: Vec<&'a [u8]>,
    preset_bags: Vec<&'a [u8]>,
    preset_mods: Vec<&'a [u8]>,
    preset_gens: Vec<&'a [u8]>,
    instruments: Vec<&'a [u8]>,
    instrument_bags: Vec<&'a [u8]>,
    instrument_mods: Vec<&'a [u8]>,
    instrument_gens: Vec<&'a [u8]>,
    samples: Vec<&'a [u8]>,
    data: &'a [u8],
}

impl<'a> Tables<'a> {
    fn read(chunks: &[Chunk<'a>]) -> Result<Self, Error> {
        let records = |id: &[u8; 4], size: usize| -> Result<Vec<&'a [u8]>, Error> {
            let data = chunks
                .iter()
                .find(|chunk| &chunk.id == id)
                .map(|chunk| chunk.data)
                .ok_or(Error::NotThisKind("SoundFont 2"))?;
            if data.len() % size != 0 || data.is_empty() {
                return Err(Error::Truncated("SoundFont table"));
            }
            Ok(data.chunks(size).collect())
        };
        Ok(Self {
            presets: records(b"phdr", PRESET_HEADER)?,
            preset_bags: records(b"pbag", BAG)?,
            preset_mods: records(b"pmod", MODULATOR)?,
            preset_gens: records(b"pgen", GENERATOR)?,
            instruments: records(b"inst", INSTRUMENT_HEADER)?,
            instrument_bags: records(b"ibag", BAG)?,
            instrument_mods: records(b"imod", MODULATOR)?,
            instrument_gens: records(b"igen", GENERATOR)?,
            samples: records(b"shdr", SAMPLE_HEADER)?,
            data: chunks
                .iter()
                .find(|chunk| &chunk.id == b"smpl")
                .map(|chunk| chunk.data)
                .ok_or(Error::NotThisKind("SoundFont 2"))?,
        })
    }

    fn preset_zones(&self, preset: usize) -> Result<Vec<Zone<'_>>, Error> {
        let bags = bag_range(&self.presets, preset, 24)?;
        zones(
            bags,
            &self.preset_bags,
            &self.preset_gens,
            &self.preset_mods,
        )
    }

    fn instrument_zones(&self, instrument: usize) -> Result<Vec<Zone<'_>>, Error> {
        let bags = bag_range(&self.instruments, instrument, 20)?;
        zones(
            bags,
            &self.instrument_bags,
            &self.instrument_gens,
            &self.instrument_mods,
        )
    }
}

/// The zones of header `index`: from its bag number (at `at`) to that of the next one.
fn bag_range(headers: &[&[u8]], index: usize, at: usize) -> Result<std::ops::Range<usize>, Error> {
    {
        let start = headers.get(index).map(|header| u16_at(header, at));
        let end = headers.get(index + 1).map(|header| u16_at(header, at));
        match (start, end) {
            (Some(start), Some(end)) if start <= end => Ok(usize::from(start)..usize::from(end)),
            _ => Err(Error::Truncated("SoundFont table")),
        }
    }
}

impl<'a> Tables<'a> {
    fn sample(&self, index: usize) -> Result<&'a [u8], Error> {
        // The last record is the terminal record.
        self.samples
            .get(index)
            .filter(|_| index + 1 < self.samples.len())
            .copied()
            .ok_or(Error::Truncated("SoundFont sample header"))
    }
}

fn zones<'t>(
    bags: std::ops::Range<usize>,
    bag_table: &'t [&'t [u8]],
    gens: &'t [&'t [u8]],
    mods: &'t [&'t [u8]],
) -> Result<Vec<Zone<'t>>, Error> {
    bags.map(|bag| {
        let (Some(this), Some(next)) = (bag_table.get(bag), bag_table.get(bag + 1)) else {
            return Err(Error::Truncated("SoundFont zone"));
        };
        let gens = gens.get(usize::from(u16_at(this, 0))..usize::from(u16_at(next, 0)));
        let mods = mods.get(usize::from(u16_at(this, 2))..usize::from(u16_at(next, 2)));
        match (gens, mods) {
            (Some(gens), Some(mods)) => Ok(Zone { gens, mods }),
            _ => Err(Error::Truncated("SoundFont zone")),
        }
    })
    .collect()
}

/// The generators and modulators of one zone.
struct Zone<'a> {
    gens: &'a [&'a [u8]],
    mods: &'a [&'a [u8]],
}

impl Zone<'_> {
    /// The instrument or sample of the zone (generator `kind`), none in a global zone.
    fn target(&self, kind: u16) -> Option<u16> {
        self.gens
            .last()
            .filter(|generator| u16_at(generator, 0) == kind)
            .map(|generator| u16_at(generator, 2))
    }

    /// The key range of the zone (all keys when it has none).
    fn key_range(&self) -> std::ops::RangeInclusive<u8> {
        self.gens
            .iter()
            .find(|generator| u16_at(generator, 0) == KEY_RANGE)
            .map_or(0..=127, |generator| generator[2]..=generator[3])
    }

    /// Whether the zone plays one of `keys` (`None`: any key).
    fn plays_any(&self, keys: Option<&BTreeSet<u8>>) -> bool {
        keys.is_none_or(|keys| !self.keys_of(keys).is_empty())
    }

    fn keys_of(&self, keys: &BTreeSet<u8>) -> BTreeSet<u8> {
        let range = self.key_range();
        keys.iter()
            .copied()
            .filter(|key| range.contains(key))
            .collect()
    }
}

enum Side {
    Preset,
    Instrument,
}

/// The new tables.
#[derive(Default)]
struct Out {
    preset_headers: Vec<u8>,
    preset_bags: Vec<u8>,
    preset_mods: Vec<u8>,
    preset_gens: Vec<u8>,
    instrument_headers: Vec<u8>,
    instrument_bags: Vec<u8>,
    instrument_mods: Vec<u8>,
    instrument_gens: Vec<u8>,
    sample_headers: Vec<u8>,
    samples: Vec<i16>,
}

impl Out {
    fn preset_header(&mut self, header: &[u8], bag_bytes: usize) {
        self.preset_headers.extend_from_slice(&header[..24]);
        let bag = u16::try_from(bag_bytes / BAG).unwrap_or(u16::MAX);
        self.preset_headers.extend(bag.to_le_bytes());
        self.preset_headers.extend_from_slice(&header[26..]);
    }

    fn instrument_header(&mut self, header: &[u8]) {
        self.instrument_headers.extend_from_slice(&header[..20]);
        let bag = u16::try_from(self.instrument_bags.len() / BAG).unwrap_or(u16::MAX);
        self.instrument_headers.extend(bag.to_le_bytes());
    }

    /// Adds a zone, with the instrument or sample number changed by `new_number`.
    fn zone(
        &mut self,
        zone: &Zone<'_>,
        side: &Side,
        new_number: &BTreeMap<u16, u16>,
    ) -> Result<(), Error> {
        let (bags, gens, mods, target) = match side {
            Side::Preset => (
                &mut self.preset_bags,
                &mut self.preset_gens,
                &mut self.preset_mods,
                INSTRUMENT,
            ),
            Side::Instrument => (
                &mut self.instrument_bags,
                &mut self.instrument_gens,
                &mut self.instrument_mods,
                SAMPLE_ID,
            ),
        };
        bags.extend(number(gens.len() / GENERATOR)?.to_le_bytes());
        bags.extend(number(mods.len() / MODULATOR)?.to_le_bytes());
        for generator in zone.gens {
            if u16_at(generator, 0) == target {
                let new = new_number
                    .get(&u16_at(generator, 2))
                    .ok_or(Error::Truncated("SoundFont zone"))?;
                gens.extend_from_slice(&generator[..2]);
                gens.extend(new.to_le_bytes());
            } else {
                gens.extend_from_slice(generator);
            }
        }
        for modulator in zone.mods {
            mods.extend_from_slice(modulator);
        }
        Ok(())
    }

    /// Adds a sample and its data, with its places in the new data and its new link.
    fn sample(
        &mut self,
        tables: &Tables<'_>,
        header: &[u8],
        new_number: &BTreeMap<u16, u16>,
    ) -> Result<(), Error> {
        let [start, end, loop_start, loop_end] =
            [20, 24, 28, 32].map(|at| u32_at(header, at) as usize);
        let data = tables
            .data
            .get(start * 2..end * 2)
            .ok_or(Error::Truncated("SoundFont sample data"))?;
        let new_start = self.samples.len();
        self.samples.extend(
            data.as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| i16::from_le_bytes(pair)),
        );
        self.samples.extend([0; SAMPLE_GAP]);
        let place = |value: usize| {
            u32::try_from(new_start + value.saturating_sub(start))
                .map_err(|_| Error::Unsupported("SoundFont size".to_owned()))
        };
        self.sample_headers.extend_from_slice(&header[..20]);
        for value in [start, end, loop_start, loop_end] {
            self.sample_headers.extend(place(value)?.to_le_bytes());
        }
        self.sample_headers.extend_from_slice(&header[36..42]);
        let link = if u16_at(header, 44) & MONO_SAMPLE == 0 {
            *new_number
                .get(&u16_at(header, 42))
                .ok_or(Error::Truncated("SoundFont sample link"))?
        } else {
            u16_at(header, 42)
        };
        self.sample_headers.extend(link.to_le_bytes());
        self.sample_headers.extend_from_slice(&header[44..]);
        Ok(())
    }

    /// Adds the terminal record of each table.
    fn finish(&mut self, tables: &Tables<'_>) {
        let last = |records: &[&[u8]]| {
            records
                .last()
                .map_or_else(Vec::new, |record| record.to_vec())
        };
        let preset_bags = self.preset_bags.len();
        self.preset_header(&last(&tables.presets), preset_bags);
        let instrument_end = last(&tables.instruments);
        self.instrument_header(&instrument_end);
        for (bags, gens, mods) in [
            (
                &mut self.preset_bags,
                &mut self.preset_gens,
                &mut self.preset_mods,
            ),
            (
                &mut self.instrument_bags,
                &mut self.instrument_gens,
                &mut self.instrument_mods,
            ),
        ] {
            let gen_count = u16::try_from(gens.len() / GENERATOR).unwrap_or(u16::MAX);
            let mod_count = u16::try_from(mods.len() / MODULATOR).unwrap_or(u16::MAX);
            bags.extend(gen_count.to_le_bytes());
            bags.extend(mod_count.to_le_bytes());
            gens.extend([0; GENERATOR]);
            mods.extend([0; MODULATOR]);
        }
        self.sample_headers.extend(last(&tables.samples));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soundfont;

    fn name(text: &str, length: usize) -> Vec<u8> {
        let mut out = text.as_bytes().to_vec();
        out.resize(length, 0);
        out
    }

    fn generator(kind: u16, amount: [u8; 2]) -> Vec<u8> {
        let mut out = kind.to_le_bytes().to_vec();
        out.extend(amount);
        out
    }

    fn key_range(low: u8, high: u8) -> Vec<u8> {
        generator(KEY_RANGE, [low, high])
    }

    fn target(kind: u16, number: u16) -> Vec<u8> {
        generator(kind, number.to_le_bytes())
    }

    /// The bag, generator and modulator tables of `zones` (generators of each zone), with
    /// their terminal records. The zones have no modulators.
    fn tables(zones: &[Vec<Vec<u8>>]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let (mut bags, mut gens) = (Vec::new(), Vec::new());
        let mut count = 0_u16;
        for zone in zones {
            bags.extend(count.to_le_bytes());
            bags.extend(0_u16.to_le_bytes());
            for generator in zone {
                gens.extend(generator);
                count += 1;
            }
        }
        bags.extend(count.to_le_bytes());
        bags.extend(0_u16.to_le_bytes());
        gens.extend([0; GENERATOR]);
        (bags, gens, vec![0; MODULATOR])
    }

    /// A SoundFont with four samples (all values 1, 2, 3 and 4), four instruments
    /// (piano: sample 0; strings: sample 1; drums: a global zone, keys 35 to 45 sample 2,
    /// keys 46 to 60 sample 3; toms: keys 60 to 70 sample 0) and three presets (piano,
    /// strings, and drum preset 0: all keys drums, keys 30 to 127 toms).
    fn sound_font() -> Vec<u8> {
        let mut smpl = Vec::new();
        let mut shdr = Vec::new();
        for (index, value) in (1..=4_i16).enumerate() {
            let start = u32::try_from(index * (10 + SAMPLE_GAP)).unwrap();
            shdr.extend(name(&format!("sample {index}"), 20));
            for place in [start, start + 10, start + 2, start + 8, 22_050] {
                shdr.extend(place.to_le_bytes());
            }
            shdr.extend([60, 0, 0, 0, 1, 0]);
            smpl.extend([value; 10].iter().flat_map(|s| s.to_le_bytes()));
            smpl.extend([0; SAMPLE_GAP * 2]);
        }
        shdr.extend(name("EOS", SAMPLE_HEADER));
        let instrument_zones = [
            vec![target(SAMPLE_ID, 0)],
            vec![target(SAMPLE_ID, 1)],
            vec![generator(17, [100, 0])],
            vec![key_range(35, 45), target(SAMPLE_ID, 2)],
            vec![key_range(46, 60), target(SAMPLE_ID, 3)],
            vec![key_range(60, 70), target(SAMPLE_ID, 0)],
        ];
        let (ibag, igen, imod) = tables(&instrument_zones);
        let mut inst = Vec::new();
        for (text, bag) in [
            ("piano", 0_u16),
            ("strings", 1),
            ("drums", 2),
            ("toms", 5),
            ("EOI", 6),
        ] {
            inst.extend(name(text, 20));
            inst.extend(bag.to_le_bytes());
        }
        let preset_zones = [
            vec![target(INSTRUMENT, 0)],
            vec![target(INSTRUMENT, 1)],
            vec![target(INSTRUMENT, 2)],
            vec![key_range(30, 127), target(INSTRUMENT, 3)],
        ];
        let (pbag, pgen, pmod) = tables(&preset_zones);
        let mut phdr = Vec::new();
        for (text, program, bank, bag) in [
            ("Piano", 0_u16, 0_u16, 0_u16),
            ("Strings", 1, 0, 1),
            ("Standard", 0, DRUM_BANK, 2),
            ("EOP", 0, 0, 4),
        ] {
            phdr.extend(name(text, 20));
            for value in [program, bank, bag] {
                phdr.extend(value.to_le_bytes());
            }
            phdr.extend([0; 12]);
        }
        let list = |kind: &[u8; 4], parts: &[(&[u8; 4], &[u8])]| {
            let mut body = kind.to_vec();
            for (id, data) in parts {
                crate::soundfont::push_chunk(&mut body, **id, data);
            }
            body
        };
        let mut form = b"sfbk".to_vec();
        for body in [
            list(b"INFO", &[(b"ifil", &[2, 0, 1, 0])]),
            list(b"sdta", &[(b"smpl", &smpl)]),
            list(
                b"pdta",
                &[
                    (b"phdr", &phdr),
                    (b"pbag", &pbag),
                    (b"pmod", &pmod),
                    (b"pgen", &pgen),
                    (b"inst", &inst),
                    (b"ibag", &ibag),
                    (b"imod", &imod),
                    (b"igen", &igen),
                    (b"shdr", &shdr),
                ],
            ),
        ] {
            crate::soundfont::push_chunk(&mut form, *b"LIST", &body);
        }
        let mut out = Vec::new();
        crate::soundfont::push_chunk(&mut out, *b"RIFF", &form);
        out
    }

    #[test]
    fn the_subset_keeps_the_presets_and_the_drum_zones_of_the_needs() {
        let whole = sound_font();
        assert_eq!(soundfont::load(&whole).unwrap().get_presets().len(), 3);
        let needs = Needs {
            programs: BTreeSet::from([1]),
            drum_keys: BTreeSet::from([40]),
        };
        let small = soundfont::load(&subset(&whole, &needs).unwrap()).unwrap();
        let names = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            names(
                small
                    .get_presets()
                    .iter()
                    .map(rustysynth::Preset::get_name)
                    .collect()
            ),
            ["Strings", "Standard"]
        );
        // The toms have no zone for key 40: they go, with the preset zone that names them.
        assert_eq!(small.get_presets()[1].get_regions().len(), 1);
        assert_eq!(
            names(
                small
                    .get_instruments()
                    .iter()
                    .map(rustysynth::Instrument::get_name)
                    .collect()
            ),
            ["strings", "drums"]
        );
        let drums = &small.get_instruments()[1];
        assert_eq!(drums.get_regions().len(), 1, "the zone of keys 35 to 45");
        assert!(
            (drums.get_regions()[0].get_pan() - 10.0).abs() < 1e-3,
            "the global zone"
        );
        assert_eq!(
            names(
                small
                    .get_sample_headers()
                    .iter()
                    .map(rustysynth::SampleHeader::get_name)
                    .collect()
            ),
            ["sample 1", "sample 2"]
        );
        let header = &small.get_sample_headers()[1];
        let (start, end) = (header.get_start(), header.get_end());
        assert_eq!((start, end, header.get_start_loop()), (56, 66, 58));
        let place = |value: i32| usize::try_from(value).unwrap();
        let data = &small.get_wave_data()[place(start)..place(end)];
        assert!(data.iter().all(|&value| value == 3), "{data:?}");
    }

    #[test]
    fn the_needs_are_the_notes_of_the_general_midi_channels() {
        let track = [
            0x00, 0xC0, 5, // channel 1: program 5
            0x00, 0x90, 60, 100, // a note on channel 1
            0x00, 0x91, 62, 100, // a note on channel 2, still program 0
            0x00, 0x99, 40, 100, // a drum note
            0x00, 0x9C, 64, 100, // channel 13 is not General MIDI
            0x00, 0xC0, 7, // a program change without a note after it
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let mut midi = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
        midi.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        midi.extend(track);
        assert_eq!(
            needs(&[&midi]).unwrap(),
            Needs {
                programs: BTreeSet::from([0, 5]),
                drum_keys: BTreeSet::from([40]),
            }
        );
    }

    #[test]
    fn data_that_is_not_a_soundfont_is_refused() {
        assert!(subset(b"RIFF\0\0\0\0WAVE", &Needs::default()).is_err());
    }
}
