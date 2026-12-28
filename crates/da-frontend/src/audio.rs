//! The sounds and the music of the game, as the original plays them.
//!
//! The play function of the original (`seg3:0xE4E8`, view and sound number):
//! - Sounds 0 to 13 and 19 are WAV files. They play with `WaveMix` when `PlaySound` is
//!   set (`+0x1092`). Sound 19 is `EEP.WAV`, which is not in the sound list of the data
//!   file (`seg4:0x4D13`).
//! - Sounds 14 to 18 are MIDI files, which play with MCI (`play ALIAS from 1`) when
//!   `PlayMusic` is set (`+0x1094`) and the file opened: the aliases `FLOURISH`, `THEME`,
//!   `DIED`, `WIN` (the MIDI files of the sound list) and `EERIE` (`EERIE.MID`).
//! - The program start reads the Windows version (`seg3:0xDA3C`): app `+0xB6` (copied to
//!   `+0x56`) is 30 on Windows 3.x and 40 on Windows 95. The front ends play as on
//!   Windows 3.x, as in QEMU, or as on Windows 95 with [`Audio::windows_95`].
//! - On Windows 3.x the theme is `THEMW3.MID`, not the `THEME.MID` of the sound list
//!   (`seg3:0xE30F`). The start of the first game in a run of the program plays the
//!   theme once (`seg4:0x2AD0`, `play THEME from 0`).
//! - The sound set-up (`seg4:0x4C54`) runs at frame 0 of the start frames of the first
//!   game, after the world start. It opens the MCI aliases of the music, so the world
//!   start sound of the first world does not play (QEMU recording, 2026-12-09: on Windows
//!   3.11 the first sound of a run is the theme).
//! - On Windows 95 the theme is `THEME.MID`, and the sound set-up plays it (`seg3:0xE3BD`,
//!   `seg4:0x6DD0`). The start of a game does not play it.
//! - The `WAVE` resource of the program for the bananas plays without a test of
//!   `PlaySound` (`seg4:0x3FFA`).
//! - "Música Activada" off stops all music (`seg3:0xC140`, `seg4:0x6E34`); on, it starts
//!   none. "Sonido Activado" changes only the next sounds (`seg3:0xC0B2`).
//!
//! Yoda Stories has no MIDI files (0x402500): all sounds of its list are WAV files on the 8
//! channels, and [`YODA_MUSIC`] need the music option. A new world stops them, and the menu
//! commands change only the next sounds.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use da_audio::fm::{Bank, Driver};
use da_audio::midi::Arrangement;
use da_audio::{Gains, Mixer, Pcm, Source, Track};
use da_formats::ne::{self, Id};
use da_formats::{GameData, GameKind};

use crate::game_files::FileNames;

/// The rate of the samples that [`Audio::mix`] writes.
pub const AUDIO_RATE: u32 = 22_050;

const FIRST_MUSIC: u16 = 14;
const THEME: u16 = 15;
const EERIE: u16 = 18;
const EXTRA_WAVE: u16 = 19;
/// The theme of Windows 3.x, which takes the place of the theme of the sound list.
const THEME_WINDOWS_3: &str = "themw3.mid";
/// The files that the original opens by name, not from the sound list.
const EXTRA_FILES: [(&str, u16); 3] = [
    ("eep.wav", EXTRA_WAVE),
    (THEME_WINDOWS_3, THEME),
    ("eerie.mid", EERIE),
];
/// The sounds of Yoda Stories that need the music option.
const YODA_MUSIC: [u16; 7] = [55, 58, 59, 60, 61, 62, 63];
/// The first view of the program (0x4023DD).
const YODA_OPENING: u16 = 61;
/// The start of a world (0x427851).
const YODA_WORLD_START: u16 = 58;
/// The sound that does not play while a world starts (view `+0x2F0`).
const YODA_FOUND_ITEM: u16 = 3;
/// The Ad Lib driver of Windows 3.1, with the instrument bank of [`Synthesizer::Windows3`].
const ADLIB_DRIVER_FILE: &str = "msadlib.drv";
/// The Sound Blaster 16 driver of Windows 95, with the instrument bank of
/// [`Synthesizer::Windows95`].
const SB16_DRIVER_FILE: &str = "sb16.vxd";
/// The driver files that give the instrument banks of the FM synthesizers, in lowercase
/// and unpacked. Without its file, an FM synthesizer is not available.
pub const DRIVER_FILES: [&str; 2] = [ADLIB_DRIVER_FILE, SB16_DRIVER_FILE];

/// How the front ends make the samples of the MIDI files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Synthesizer {
    /// As Windows 3.11 with a Sound Blaster in QEMU: the FM arrangement (channels 13 to 16)
    /// on an OPL2 chip with the rules of the Windows Ad Lib driver, and its instruments when
    /// the player gives [`ADLIB_DRIVER_FILE`] (else this synthesizer is not available).
    Windows3,
    /// As Windows 95 with a Sound Blaster 16: all 16 channels (both arrangements at once,
    /// drums only on channel 10) on the 18 channels of an OPL3 chip with the rules of the
    /// Sound Blaster 16 driver, and its instruments when the player gives
    /// [`SB16_DRIVER_FILE`] (else this synthesizer is not available). (QEMU has only an OPL2, and there the
    /// channels 9 to 17 of the driver play on the channels 0 to 8.)
    Windows95,
    /// A modern SoundFont synthesizer (`rustysynth`) with the FluidR3Mono GM SoundFont, with
    /// the General MIDI arrangement (channels 1 to 10).
    Modern,
    /// A small additive synthesizer of this project, with the General MIDI arrangement
    /// (channels 1 to 10).
    Simple,
}

impl Synthesizer {
    pub const ALL: [Self; 4] = [Self::Windows3, Self::Windows95, Self::Modern, Self::Simple];

    /// The name of the synthesizer, also its value in the profile.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Windows3 => "Windows 3.11",
            Self::Windows95 => "Windows 95",
            Self::Modern => "Modern",
            Self::Simple => "Simple",
        }
    }

    /// The synthesizer with `name` (see [`Synthesizer::name`]).
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|synthesizer| synthesizer.name() == name)
    }
}

/// A read SoundFont; `rustysynth` gives it no `Debug`.
#[derive(Clone)]
struct LoadedSoundFont(Arc<da_audio::soundfont::SoundFont>);

impl std::fmt::Debug for LoadedSoundFont {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SoundFont")
    }
}

/// Where a MIDI file plays: a sound number, or the theme of Windows 3.x.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum MusicSlot {
    Number(u16),
    ThemeWindows3,
}

/// A volume control of the front ends; the original has none (Windows sets the volume).
/// Each is a percent: at 100 the sounds are as loud as in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Volume {
    /// All sounds and music.
    Overall,
    Music,
    /// The WAV sounds, also the `WAVE` resources of the program.
    Effects,
}

impl Volume {
    pub const CONTROLS: [Self; 3] = [Self::Overall, Self::Music, Self::Effects];

    /// The name of the control, also its key in the profile.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Overall => "Overall",
            Self::Music => "Music",
            Self::Effects => "Effects",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Overall => 0,
            Self::Music => 1,
            Self::Effects => 2,
        }
    }
}

/// The highest percent of a [`Volume`].
pub const MAX_VOLUME: u8 = 100;

#[expect(
    clippy::struct_excessive_bools,
    reason = "the two sound options of the profile, the Windows version, the set-up and the mute"
)]
#[derive(Debug, Clone)]
pub struct Audio {
    game: GameKind,
    /// The file of each sound number, in lowercase without its folder.
    files: Vec<(String, u16)>,
    waves: HashMap<u16, Arc<Pcm>>,
    /// The music that played with this synthesizer (see [`Audio::music_track`]).
    music: HashMap<u16, Arc<Track>>,
    theme_windows_3: Option<Arc<Track>>,
    /// The bytes of the MIDI files: their samples are made while they play.
    midi_files: HashMap<MusicSlot, Arc<[u8]>>,
    /// The MIDI files that this synthesizer cannot render.
    failed: HashSet<MusicSlot>,
    synthesizer: Synthesizer,
    /// The instrument bank of [`Synthesizer::Windows3`], from [`ADLIB_DRIVER_FILE`].
    adlib_bank: Option<Arc<Bank>>,
    /// The instrument bank of [`Synthesizer::Windows95`], from [`SB16_DRIVER_FILE`].
    sb16_bank: Option<Arc<Bank>>,
    /// The SoundFont of [`Synthesizer::Modern`], read when that synthesizer is first used.
    sound_font: Option<LoadedSoundFont>,
    /// [`Synthesizer::Modern`] was selected before its SoundFont came
    /// ([`Audio::add_sound_font`]).
    modern_waits: bool,
    program_waves: HashMap<u16, Arc<Pcm>>,
    mixer: Mixer,
    pub play_sound: bool,
    pub play_music: bool,
    /// Play as the original on Windows 95, not on Windows 3.x.
    pub windows_95: bool,
    theme: Theme,
    /// The start frames of a new world run.
    world_starting: bool,
    /// The sound set-up ran, so the MCI aliases of the music are open.
    set_up_done: bool,
    /// The percents of [`Volume::CONTROLS`].
    volumes: [u8; 3],
    /// The sound button of the new UI: all output is silent, and the volumes stay.
    muted: bool,
    /// An addition of the new UI: the theme plays at the sound set-up, with no silence at
    /// its start, on Windows 3.x too (the original plays it there after the start frames).
    pub quick_theme: bool,
}

/// The theme plays once, after the start frames of the first game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Theme {
    NoGame,
    GameStarts,
    Played,
}

impl Audio {
    #[must_use]
    pub fn new(game: &GameData) -> Self {
        let mut files: Vec<(String, u16)> = game
            .sounds
            .iter()
            .enumerate()
            .map(|(number, path)| (file_name(path), number))
            .filter(|(name, _)| !name.is_empty())
            .filter_map(|(name, number)| Some((name, u16::try_from(number).ok()?)))
            .collect();
        if game.kind == GameKind::Indy {
            files.extend(EXTRA_FILES.map(|(name, number)| (name.to_owned(), number)));
        }
        Self {
            game: game.kind,
            files,
            waves: HashMap::new(),
            music: HashMap::new(),
            theme_windows_3: None,
            midi_files: HashMap::new(),
            failed: HashSet::new(),
            // Simple needs no data: it plays until the SoundFont of Modern comes.
            synthesizer: Synthesizer::Simple,
            adlib_bank: None,
            sb16_bank: None,
            sound_font: None,
            // Modern is the default synthesizer: it waits for its SoundFont.
            modern_waits: true,
            program_waves: HashMap::new(),
            mixer: Mixer::new(AUDIO_RATE),
            play_sound: true,
            play_music: true,
            windows_95: false,
            theme: Theme::NoGame,
            world_starting: false,
            set_up_done: false,
            volumes: [MAX_VOLUME; 3],
            muted: false,
            quick_theme: true,
        }
    }

    /// The names of the files with sounds and music, in lowercase, unpacked.
    #[must_use]
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = self.files.iter().map(|(name, _)| name.clone()).collect();
        if self.game == GameKind::Indy {
            names.push(FileNames::INDY.program.to_owned());
        }
        names.sort();
        names.dedup();
        names
    }

    /// Takes the sounds of the file `name` (see [`Audio::files`]), packed or not.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn add_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let name = name.to_ascii_lowercase();
        let bytes = da_formats::szdd::expand_if_packed(bytes)
            .map_err(|error| format!("{name}: {error}"))?;
        if name == FileNames::INDY.program {
            for resource in ne::resources(&bytes).map_err(|error| format!("{name}: {error}"))? {
                if let (Id::Name(kind), Id::Number(number)) = (&resource.kind, &resource.id)
                    && kind == "WAVE"
                {
                    let pcm = da_audio::wave::decode(resource.data)
                        .map_err(|error| format!("{name} WAVE {number}: {error}"))?;
                    self.program_waves.insert(*number, Arc::new(pcm));
                }
            }
            return Ok(());
        }
        let numbers: Vec<u16> = self
            .files
            .iter()
            .filter(|(file, _)| *file == name)
            .map(|(_, number)| *number)
            .collect();
        for number in numbers {
            if self.is_midi(number) {
                let slot = if name == THEME_WINDOWS_3 {
                    MusicSlot::ThemeWindows3
                } else {
                    MusicSlot::Number(number)
                };
                da_audio::midi::notes(&bytes).map_err(|error| format!("{name}: {error}"))?;
                self.midi_files.insert(slot, Arc::from(&*bytes));
                self.forget_music(slot);
            } else {
                let pcm =
                    da_audio::wave::decode(&bytes).map_err(|error| format!("{name}: {error}"))?;
                self.waves.insert(number, Arc::new(pcm));
            }
        }
        Ok(())
    }

    fn source(&self, midi: &[u8]) -> Result<Box<dyn Source>, da_audio::Error> {
        match self.synthesizer {
            Synthesizer::Windows3 | Synthesizer::Windows95 => {
                let (bank, arrangement, driver) = if self.synthesizer == Synthesizer::Windows3 {
                    (&self.adlib_bank, Arrangement::Base, Driver::AdLib)
                } else {
                    (&self.sb16_bank, Arrangement::All, Driver::Sb16)
                };
                let bank = bank
                    .clone()
                    .ok_or_else(|| da_audio::Error::Unsupported("no driver file".to_owned()))?;
                da_audio::fm::source(midi, AUDIO_RATE, bank, arrangement, driver)
            }
            Synthesizer::Modern => match &self.sound_font {
                Some(LoadedSoundFont(sound_font)) => {
                    da_audio::soundfont::source(midi, AUDIO_RATE, sound_font)
                }
                None => Err(da_audio::Error::Unsupported("no SoundFont".to_owned())),
            },
            Synthesizer::Simple => da_audio::midi::source(midi, AUDIO_RATE, Arrangement::Extended),
        }
    }

    /// The track of `slot` with this synthesizer, kept after its first play. The track makes
    /// its samples while it plays, so the music starts at once: in a browser, all the samples
    /// of a file at once stop the page (and its sound) for seconds.
    fn music_track(&mut self, slot: MusicSlot) -> Option<Arc<Track>> {
        if self.modern_waits && self.sound_font.is_none() {
            // The bundled SoundFont is read when the first music plays, not at the start.
            self.set_synthesizer(Synthesizer::Modern);
        }
        let kept = match slot {
            MusicSlot::ThemeWindows3 => self.theme_windows_3.clone(),
            MusicSlot::Number(number) => self.music.get(&number).cloned(),
        };
        if kept.is_some() {
            return kept;
        }
        let Ok(source) = self.source(self.midi_files.get(&slot)?) else {
            self.failed.insert(slot);
            return None;
        };
        let track = Arc::new(Track::made_while_playing(AUDIO_RATE, source));
        match slot {
            MusicSlot::ThemeWindows3 => self.theme_windows_3 = Some(Arc::clone(&track)),
            MusicSlot::Number(number) => {
                self.music.insert(number, Arc::clone(&track));
            }
        }
        Some(track)
    }

    fn forget_music(&mut self, slot: MusicSlot) {
        self.failed.remove(&slot);
        match slot {
            MusicSlot::ThemeWindows3 => self.theme_windows_3 = None,
            MusicSlot::Number(number) => {
                self.music.remove(&number);
            }
        }
    }

    /// The synthesizer or its instruments changed: the music that plays now is made again at
    /// once and goes on from the same time; the other music is made at its next play.
    fn remake_all_music(&mut self) {
        self.failed.clear();
        self.music.clear();
        self.theme_windows_3 = None;
        for (id, seconds) in self.mixer.music_times() {
            if let Ok(number) = u16::try_from(id)
                && let Some((track, _)) = self.music_to_play(number)
            {
                self.mixer.play_music_from(id, track, seconds);
            }
        }
    }

    /// The selected synthesizer: Modern also while it waits for its SoundFont (and the
    /// last synthesizer plays).
    #[must_use]
    pub fn synthesizer(&self) -> Synthesizer {
        if self.modern_waits {
            Synthesizer::Modern
        } else {
            self.synthesizer
        }
    }

    /// Whether `synthesizer` can play: the FM synthesizers need their driver files (see
    /// [`Audio::add_driver_file`]). Modern can always be selected: it waits for its
    /// SoundFont.
    #[must_use]
    pub fn available(&self, synthesizer: Synthesizer) -> bool {
        match synthesizer {
            Synthesizer::Windows3 => self.adlib_bank.is_some(),
            Synthesizer::Windows95 => self.sb16_bank.is_some(),
            Synthesizer::Modern | Synthesizer::Simple => true,
        }
    }

    /// Selects the synthesizer of the MIDI files. The music that plays now goes on with the
    /// new synthesizer. A synthesizer that is not [`Audio::available`] is not selected.
    /// Without a SoundFont (see [`Audio::add_sound_font`]), [`Synthesizer::Modern`] waits for
    /// it, and the last synthesizer plays.
    pub fn set_synthesizer(&mut self, synthesizer: Synthesizer) {
        if !self.available(synthesizer) {
            return;
        }
        self.modern_waits = false;
        if synthesizer == Synthesizer::Modern && self.sound_font.is_none() {
            self.sound_font = bundled_sound_font();
            if self.sound_font.is_none() {
                self.modern_waits = true;
                return;
            }
        }
        if synthesizer != self.synthesizer {
            self.synthesizer = synthesizer;
            self.remake_all_music();
        }
    }

    /// Whether [`Synthesizer::Modern`] waits for its SoundFont: then the front end gives the
    /// file [`da_audio::soundfont::FLUID_FILE_NAME`] to [`Audio::add_sound_font`].
    #[must_use]
    pub fn sound_font_wanted(&self) -> bool {
        self.modern_waits && !cfg!(feature = "bundled-soundfont")
    }

    /// Takes the SoundFont of [`Synthesizer::Modern`], packed by [`da_audio::sf2_pack`] or
    /// not.
    ///
    /// # Errors
    /// Returns an error when the data is not a SoundFont 2 file.
    pub fn add_sound_font(&mut self, bytes: &[u8]) -> Result<(), String> {
        let sound_font = da_audio::soundfont::load(bytes).map_err(|error| error.to_string())?;
        self.sound_font = Some(LoadedSoundFont(sound_font));
        if self.modern_waits {
            self.set_synthesizer(Synthesizer::Modern);
        }
        Ok(())
    }

    /// Takes the instrument bank of a driver file of [`DRIVER_FILES`], packed or not:
    /// - [`ADLIB_DRIVER_FILE`]: its resources 256 (the bank) and 257 (the drum map);
    /// - [`SB16_DRIVER_FILE`]: see [`Bank::from_sb16_vxd`].
    ///
    /// # Errors
    /// Returns an error when the file is not that driver, or not one of [`DRIVER_FILES`].
    pub fn add_driver_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let name = name.to_ascii_lowercase();
        let error = |error: &dyn std::fmt::Display| format!("{name}: {error}");
        let bytes = da_formats::szdd::expand_if_packed(bytes).map_err(|e| error(&e))?;
        let (bank, synthesizer) = match name.as_str() {
            ADLIB_DRIVER_FILE => (&mut self.adlib_bank, Synthesizer::Windows3),
            SB16_DRIVER_FILE => (&mut self.sb16_bank, Synthesizer::Windows95),
            _ => return Err(error(&"not a driver file")),
        };
        *bank = Some(Arc::new(if synthesizer == Synthesizer::Windows3 {
            adlib_bank(&bytes).map_err(|e| error(&e))?
        } else {
            Bank::from_sb16_vxd(&bytes).map_err(|e| error(&e))?
        }));
        if self.synthesizer == synthesizer {
            self.remake_all_music();
        }
        Ok(())
    }

    /// The samples of music file `number` as they play: the theme of the Windows 3.11 sound
    /// set-up in its place, with no lead silence in the quick theme.
    /// The track of music `number`, and the time in seconds where it starts to play: the
    /// quick theme starts at its first sound.
    fn music_to_play(&mut self, number: u16) -> Option<(Arc<Track>, f64)> {
        let slot = if number == THEME && !self.windows_95 {
            MusicSlot::ThemeWindows3
        } else {
            MusicSlot::Number(number)
        };
        let track = self.music_track(slot)?;
        let start = if number == THEME && self.quick_theme {
            #[allow(clippy::cast_precision_loss)]
            let first = track.first_sound(SILENCE) as f64;
            first / f64::from(track.rate())
        } else {
            0.0
        };
        Some((track, start))
    }

    /// Plays sound `number`, as the play function of the original does.
    pub fn sound(&mut self, number: u16) {
        if self.game == GameKind::Yoda {
            self.yoda_sound(number);
        } else if self.is_midi(number) {
            if !self.play_music || !self.set_up_done {
                return;
            }
            if let Some((track, start)) = self.music_to_play(number) {
                self.mixer
                    .play_music_from(usize::from(number), track, start);
            }
        } else if self.play_sound
            && let Some(pcm) = self.waves.get(&number)
        {
            self.mixer.play_wave(Arc::clone(pcm));
        }
    }

    fn yoda_sound(&mut self, number: u16) {
        let Some(pcm) = self.waves.get(&number).cloned() else {
            return;
        };
        if YODA_MUSIC.contains(&number) {
            if self.play_music {
                self.mixer.play_music_wave(pcm);
            }
        } else if self.play_sound && !(self.world_starting && number == YODA_FOUND_ITEM) {
            self.mixer.play_wave(pcm);
        }
    }

    fn is_midi(&self, number: u16) -> bool {
        self.game == GameKind::Indy && (FIRST_MUSIC..=EERIE).contains(&number)
    }

    /// Plays a `WAVE` resource of the program.
    pub fn program_wave(&mut self, resource: u16) {
        if let Some(pcm) = self.program_waves.get(&resource) {
            self.mixer.play_wave(Arc::clone(pcm));
        }
    }

    /// A new world replaces the game: Yoda Stories stops its sounds (0x40D110).
    pub fn world_ends(&mut self) {
        if self.game == GameKind::Yoda {
            self.mixer.stop_waves();
        }
    }

    /// A game starts: its start frames (timer mode 11) run. Frame 0 runs the sound set-up.
    pub fn game_starts(&mut self) {
        self.world_starting = true;
        self.set_up();
        if self.theme == Theme::NoGame {
            self.theme = Theme::GameStarts;
        }
    }

    /// A saved world opens. The original starts a game when the program starts, so the
    /// theme and the sound set-up are done before any world opens. The front ends can open
    /// a world first: then the theme does not play.
    pub fn world_opens(&mut self) {
        self.set_up_done = true;
        if self.theme == Theme::NoGame {
            self.theme = Theme::Played;
        }
    }

    /// A tick ended outside the frames of a game start or a zone change: at the end of
    /// the start of the first game in a run of the program, the theme plays on Windows
    /// 3.x.
    pub fn start_frames_ended(&mut self) {
        self.world_starting = false;
        if self.theme != Theme::GameStarts {
            return;
        }
        self.theme = Theme::Played;
        if self.game == GameKind::Indy && !self.windows_95 && !self.quick_theme {
            self.sound(THEME);
        }
    }

    /// The sound set-up (`seg4:0x4C54`, from frame 0 of the start frames): it opens the MCI
    /// aliases of the music, and on Windows 95 the theme plays. It returns at once when it
    /// ran before.
    fn set_up(&mut self) {
        if self.set_up_done {
            return;
        }
        self.set_up_done = true;
        if self.game == GameKind::Yoda {
            self.sound(YODA_OPENING);
        } else if self.windows_95 || self.quick_theme {
            self.sound(THEME);
        }
    }

    /// The end of the world start effect (`seg5:0x0ED0`): the music stops
    /// (`seg4:0x6E34`) and sound 14 plays.
    pub fn world_starts(&mut self) {
        if self.game == GameKind::Yoda {
            if self.set_up_done {
                self.sound(YODA_WORLD_START);
            }
            return;
        }
        self.mixer.stop_music();
        self.sound(FIRST_MUSIC);
    }

    /// The `WM_ACTIVATE` handler of the frame (`seg4:0xB94E`) calls `WaveMixActivate(FALSE)`
    /// when the window is minimized and `WaveMixActivate(TRUE)` at its restore.
    pub fn set_minimized(&mut self, minimized: bool) {
        self.mixer.activate_waves(!minimized);
    }

    /// The pause of the game: the sounds and the music wait (see `Mixer::set_paused`).
    pub fn set_paused(&mut self, paused: bool) {
        self.mixer.set_paused(paused);
    }

    #[cfg(test)]
    #[must_use]
    pub const fn paused(&self) -> bool {
        self.mixer.paused()
    }

    /// "Música Activada": off also stops the music.
    pub fn set_play_music(&mut self, on: bool) {
        self.play_music = on;
        if !on {
            self.mixer.stop_music();
        }
    }

    #[must_use]
    pub fn volume(&self, control: Volume) -> u8 {
        self.volumes[control.index()]
    }

    /// Sets a volume, up to [`MAX_VOLUME`]; the sounds that play change at once.
    pub fn set_volume(&mut self, control: Volume, percent: u8) {
        self.volumes[control.index()] = percent.min(MAX_VOLUME);
        self.apply_gains();
    }

    #[must_use]
    pub const fn muted(&self) -> bool {
        self.muted
    }

    /// Silences all output (`true`) or gives it back at the volumes; the sounds that play
    /// go on.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_gains();
    }

    fn apply_gains(&mut self) {
        let factor = |control: Volume| f32::from(self.volume(control)) / f32::from(MAX_VOLUME);
        let overall = if self.muted {
            0.0
        } else {
            factor(Volume::Overall)
        };
        self.mixer.set_gains(Gains {
            music: overall * factor(Volume::Music),
            waves: overall * factor(Volume::Effects),
        });
    }

    /// Writes the next samples, at [`AUDIO_RATE`], into `out`.
    pub fn mix(&mut self, out: &mut [f32]) {
        self.mixer.mix(out);
    }
}

/// The SoundFont in the program, with the feature `bundled-soundfont`: read once for the
/// process, and early by [`prefetch_sound_font`] on a thread at launch (a call before the
/// end waits).
#[cfg(feature = "bundled-soundfont")]
static BUNDLED: std::sync::OnceLock<Option<Arc<da_audio::soundfont::SoundFont>>> =
    std::sync::OnceLock::new();

#[cfg(feature = "bundled-soundfont")]
fn read_bundled() -> Option<Arc<da_audio::soundfont::SoundFont>> {
    da_audio::soundfont::load(da_audio::soundfont::FLUID).ok()
}

fn bundled_sound_font() -> Option<LoadedSoundFont> {
    #[cfg(feature = "bundled-soundfont")]
    {
        BUNDLED
            .get_or_init(read_bundled)
            .clone()
            .map(LoadedSoundFont)
    }
    #[cfg(not(feature = "bundled-soundfont"))]
    None
}

/// Starts to read the bundled SoundFont on a thread (see [`bundled_sound_font`]). Does
/// nothing without the feature `bundled-soundfont`, on the web (no threads) and after the
/// first call.
pub fn prefetch_sound_font() {
    #[cfg(all(feature = "bundled-soundfont", not(target_arch = "wasm32")))]
    if BUNDLED.get().is_none() {
        let _ = std::thread::Builder::new()
            .name("sound font".into())
            .spawn(|| BUNDLED.get_or_init(read_bundled));
    }
}

/// Waits until the bundled SoundFont is read (see [`prefetch_sound_font`]); reads it when no
/// thread does. Does nothing without the feature `bundled-soundfont`.
pub fn wait_for_sound_font() {
    #[cfg(feature = "bundled-soundfont")]
    BUNDLED.get_or_init(read_bundled);
}

/// The bank of the Windows 3.1 Ad Lib driver: its resources 256 (the bank) and 257 (the
/// drum map).
fn adlib_bank(driver: &[u8]) -> Result<Bank, String> {
    let resources = ne::resources(driver).map_err(|error| error.to_string())?;
    let resource = |kind: u16| {
        resources
            .iter()
            .find(|resource| resource.kind == Id::Number(kind) && resource.id == Id::Number(1))
            .map(|resource| resource.data)
            .ok_or_else(|| format!("no resource {kind}"))
    };
    Bank::from_adlib(resource(256)?, resource(257)?)
        .and_then(|bank| bank.with_adlib_transpose(driver))
        .map_err(|error| error.to_string())
}

/// A sample level that is not heard.
const SILENCE: f32 = 0.001;

/// `C:\INDY\MASTER\PUSH.WAV` → `push.wav`.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/', ':'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(samples: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend([1, 0, 1, 0]);
        bytes.extend(AUDIO_RATE.to_le_bytes());
        bytes.extend([0, 0, 0, 0, 1, 0, 8, 0]);
        bytes.extend(b"data");
        bytes.extend(u32::try_from(samples.len()).unwrap().to_le_bytes());
        bytes.extend(samples);
        bytes
    }

    fn audio() -> Audio {
        let mut game = da_engine::test_game::game();
        game.sounds = (0..18)
            .map(|number| {
                format!(
                    "C:\\INDY\\S{number}.{}",
                    if number < 14 { "WAV" } else { "MID" }
                )
            })
            .collect();
        // Simple needs no data, so the tests of the music do not wait for a SoundFont.
        let mut audio = Audio::new(&game);
        audio.set_synthesizer(Synthesizer::Simple);
        audio
    }

    /// A MIDI file with one note.
    fn midi() -> Vec<u8> {
        let track = [
            0x00, 0x90, 0x3C, 0x40, 0x60, 0x80, 0x3C, 0x00, 0x00, 0xFF, 0x2F, 0x00,
        ];
        let mut bytes = b"MThd".to_vec();
        bytes.extend([0, 0, 0, 6, 0, 0, 0, 1, 0, 0x60]);
        bytes.extend(b"MTrk");
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend(track);
        bytes
    }

    #[test]
    #[cfg(feature = "bundled-soundfont")]
    fn music_is_made_at_its_first_play_and_the_playing_music_again_after_a_new_synthesizer() {
        let mut audio = audio();
        audio.add_file("s14.mid", &midi()).unwrap();
        assert!(
            audio.music.is_empty(),
            "no music is made when its file comes"
        );
        assert!(audio.add_file("s16.mid", b"not a MIDI file").is_err());
        audio.set_up_done = true;
        audio.sound(FIRST_MUSIC);
        assert!(audio.music.contains_key(&FIRST_MUSIC));
        let before = Arc::clone(&audio.music[&FIRST_MUSIC]);
        audio.set_synthesizer(Synthesizer::Modern);
        let after = audio
            .music
            .get(&FIRST_MUSIC)
            .expect("a new synthesizer makes the music that plays again at once");
        assert!(!Arc::ptr_eq(&before, after));
        audio.mixer.stop_music();
        audio.set_synthesizer(Synthesizer::Simple);
        assert!(
            audio.music.is_empty(),
            "the music that does not play is made at its next play"
        );
        audio.sound(FIRST_MUSIC);
        assert!(audio.music.contains_key(&FIRST_MUSIC));
    }

    #[test]
    fn the_fm_synthesizers_need_their_driver_files() {
        let mut audio = audio();
        for synthesizer in [Synthesizer::Windows3, Synthesizer::Windows95] {
            assert!(!audio.available(synthesizer));
            audio.set_synthesizer(synthesizer);
            assert_eq!(audio.synthesizer(), Synthesizer::Simple);
        }
        assert!(audio.available(Synthesizer::Modern) && audio.available(Synthesizer::Simple));
        assert!(audio.add_driver_file("msadlib.drv", b"MZ").is_err());
        assert!(!audio.available(Synthesizer::Windows3));
    }

    fn music(level: f32) -> Arc<Track> {
        Arc::new(Track::whole(Pcm {
            rate: AUDIO_RATE,
            samples: vec![level; 4],
        }))
    }

    /// Without the bundled SoundFont (the web build), the modern synthesizer waits for the
    /// SoundFont file, and the last synthesizer plays until it comes.
    #[test]
    #[cfg(not(feature = "bundled-soundfont"))]
    fn the_modern_synthesizer_waits_for_its_sound_font() {
        let mut audio = audio();
        audio.set_synthesizer(Synthesizer::Modern);
        assert!(audio.sound_font_wanted());
        assert_eq!(audio.synthesizer(), Synthesizer::Modern, "the selected one");
        assert_eq!(audio.synthesizer, Synthesizer::Simple, "the one that plays");
        assert!(audio.add_sound_font(b"RIFF").is_err());
        assert!(audio.sound_font_wanted());
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../da-audio/banks")
            .join(da_audio::soundfont::FLUID_FILE_NAME);
        audio.add_sound_font(&std::fs::read(path).unwrap()).unwrap();
        assert!(!audio.sound_font_wanted());
        assert_eq!(audio.synthesizer(), Synthesizer::Modern);
    }

    #[test]
    fn the_files_are_those_of_the_sound_list_with_the_themes_of_both_systems() {
        let files = audio().files();
        assert!(files.contains(&"s1.wav".to_owned()));
        assert!(files.contains(&"s14.mid".to_owned()));
        assert!(files.contains(&"s15.mid".to_owned()), "{files:?}");
        for name in ["themw3.mid", "eep.wav", "eerie.mid", "deskadv.exe"] {
            assert!(files.contains(&name.to_owned()), "{name}");
        }
    }

    #[test]
    fn on_windows_95_the_set_up_plays_the_theme_of_the_sound_list() {
        let mut audio = audio();
        audio.music.insert(THEME, music(0.25));
        audio.theme_windows_3 = Some(music(0.5));
        let mut out = [0.0; 1];
        audio.windows_95 = true;
        audio.game_starts();
        audio.mix(&mut out);
        assert_eq!(out, [0.25]);
        audio.set_play_music(false);
        audio.set_play_music(true);
        audio.game_starts();
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(
            out,
            [0.0],
            "the set-up runs once; no play at the start of a game"
        );
        audio.sound(THEME);
        audio.mix(&mut out);
        assert_eq!(out, [0.25]);
        audio.windows_95 = false;
        audio.sound(THEME);
        audio.mix(&mut out);
        assert_eq!(out, [0.5]);
    }

    #[test]
    fn the_music_waits_for_the_set_up_of_the_first_start_frames() {
        let mut audio = audio();
        audio.music.insert(FIRST_MUSIC, music(0.25));
        let mut out = [0.0; 1];
        audio.world_starts();
        audio.mix(&mut out);
        assert_eq!(
            out,
            [0.0],
            "the first world start: the aliases are not open"
        );
        audio.game_starts();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "no music at the set-up on Windows 3.x");
        audio.world_starts();
        audio.mix(&mut out);
        assert_eq!(out, [0.25]);
    }

    #[test]
    fn the_quick_theme_plays_at_the_set_up_from_its_first_sound() {
        let mut audio = audio();
        audio.quick_theme = true;
        audio.theme_windows_3 = Some(Arc::new(Track::whole(Pcm {
            rate: AUDIO_RATE,
            samples: vec![0.0, 0.0, 0.5, 0.5],
        })));
        let mut out = [0.0; 1];
        audio.game_starts();
        audio.mix(&mut out);
        assert_eq!(out, [0.5], "the theme at the set-up, with no silence first");
        audio.mix(&mut out);
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "it does not play again after the start frames");
    }

    /// The user: the music took seconds to load in the browser, and sometimes never came
    /// (2026-12-13). A play makes no samples; the mix makes only the samples that it needs.
    #[test]
    fn music_starts_at_once_and_is_made_while_it_plays() {
        for synthesizer in [
            Synthesizer::Windows3,
            Synthesizer::Windows95,
            Synthesizer::Simple,
        ] {
            let mut audio = audio();
            audio.add_file("s14.mid", &midi()).unwrap();
            audio.set_synthesizer(synthesizer);
            audio.set_up_done = true;
            audio.sound(FIRST_MUSIC);
            let track = Arc::clone(&audio.music[&FIRST_MUSIC]);
            assert_eq!(track.made(), 0, "{synthesizer:?}");
            let mut out = [0.0; 100];
            audio.mix(&mut out);
            let made = track.made();
            assert!((100..=4096).contains(&made), "{synthesizer:?}: {made}");
        }
    }

    #[test]
    fn the_theme_plays_once_after_the_start_of_the_first_game() {
        let mut audio = audio();
        audio.music.insert(THEME, music(0.25));
        audio.theme_windows_3 = Some(music(0.5));
        let mut out = [0.0; 1];
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "no game started");
        audio.game_starts();
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(out, [0.5]);
        audio.set_play_music(false);
        audio.set_play_music(true);
        audio.game_starts();
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "only once");
    }

    #[test]
    fn a_world_that_opens_before_the_first_game_does_not_play_the_theme() {
        for windows_95 in [false, true] {
            let mut audio = audio();
            audio.windows_95 = windows_95;
            audio.music.insert(THEME, music(0.25));
            audio.theme_windows_3 = Some(music(0.5));
            let mut out = [0.0; 1];
            audio.world_opens();
            audio.game_starts();
            audio.start_frames_ended();
            audio.mix(&mut out);
            assert_eq!(out, [0.0]);
        }
    }

    #[test]
    fn play_sound_off_keeps_the_waves_silent() {
        let mut audio = audio();
        audio.add_file("S1.WAV", &wave(&[255, 255])).unwrap();
        audio.play_sound = false;
        audio.sound(1);
        let mut out = [0.0; 2];
        audio.mix(&mut out);
        assert_eq!(out, [0.0, 0.0]);
        audio.play_sound = true;
        audio.sound(1);
        audio.mix(&mut out);
        assert!(out[0] > 0.9);
    }
}
