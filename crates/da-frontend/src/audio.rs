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
//! - On Windows 95 the theme is `THEME.MID`, and the sound set-up at the program start
//!   plays it (`seg3:0xE3BD`, `seg4:0x6DD0`). The start of a game does not play it.
//! - The `WAVE` resource of the program for the bananas plays without a test of
//!   `PlaySound` (`seg4:0x3FFA`).
//! - "Música Activada" off stops all music (`seg3:0xC140`, `seg4:0x6E34`); on, it starts
//!   none. "Sonido Activado" changes only the next sounds (`seg3:0xC0B2`).

use std::collections::HashMap;
use std::sync::Arc;

use da_audio::{Gains, Mixer, Pcm};
use da_formats::GameData;
use da_formats::ne::{self, Id};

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
/// The name of the program file, which has the `WAVE` resources.
const PROGRAM_FILE: &str = "deskadv.exe";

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

#[derive(Debug, Clone)]
pub struct Audio {
    /// The file of each sound number, in lowercase without its folder.
    files: Vec<(String, u16)>,
    waves: HashMap<u16, Arc<Pcm>>,
    music: HashMap<u16, Arc<Pcm>>,
    theme_windows_3: Option<Arc<Pcm>>,
    program_waves: HashMap<u16, Arc<Pcm>>,
    mixer: Mixer,
    pub play_sound: bool,
    pub play_music: bool,
    /// Play as the original on Windows 95, not on Windows 3.x.
    pub windows_95: bool,
    theme: Theme,
    /// The percents of [`Volume::CONTROLS`].
    volumes: [u8; 3],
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
            .filter_map(|(number, path)| Some((file_name(path), u16::try_from(number).ok()?)))
            .collect();
        files.extend(EXTRA_FILES.map(|(name, number)| (name.to_owned(), number)));
        Self {
            files,
            waves: HashMap::new(),
            music: HashMap::new(),
            theme_windows_3: None,
            program_waves: HashMap::new(),
            mixer: Mixer::new(AUDIO_RATE),
            play_sound: true,
            play_music: true,
            windows_95: false,
            theme: Theme::NoGame,
            volumes: [MAX_VOLUME; 3],
        }
    }

    /// The names of the files with sounds and music, in lowercase, unpacked.
    #[must_use]
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = self.files.iter().map(|(name, _)| name.clone()).collect();
        names.push(PROGRAM_FILE.to_owned());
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
        if name == PROGRAM_FILE {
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
            if is_music(number) {
                let pcm = Arc::new(
                    da_audio::midi::render(&bytes, AUDIO_RATE)
                        .map_err(|error| format!("{name}: {error}"))?,
                );
                if name == THEME_WINDOWS_3 {
                    self.theme_windows_3 = Some(pcm);
                } else {
                    self.music.insert(number, pcm);
                }
            } else {
                let pcm =
                    da_audio::wave::decode(&bytes).map_err(|error| format!("{name}: {error}"))?;
                self.waves.insert(number, Arc::new(pcm));
            }
        }
        Ok(())
    }

    /// Plays sound `number`, as the play function of the original does.
    pub fn sound(&mut self, number: u16) {
        if is_music(number) {
            let pcm = if number == THEME {
                self.theme_file()
            } else {
                self.music.get(&number)
            };
            if self.play_music
                && let Some(pcm) = pcm
            {
                self.mixer.play_music(usize::from(number), Arc::clone(pcm));
            }
        } else if self.play_sound
            && let Some(pcm) = self.waves.get(&number)
        {
            self.mixer.play_wave(Arc::clone(pcm));
        }
    }

    /// Plays a `WAVE` resource of the program.
    pub fn program_wave(&mut self, resource: u16) {
        if let Some(pcm) = self.program_waves.get(&resource) {
            self.mixer.play_wave(Arc::clone(pcm));
        }
    }

    /// A game starts: its start frames (timer mode 11) run.
    pub fn game_starts(&mut self) {
        if self.theme == Theme::NoGame {
            self.theme = Theme::GameStarts;
        }
    }

    /// A tick ended outside the frames of a game start or a zone change: at the end of
    /// the start of the first game in a run of the program, the theme plays on Windows
    /// 3.x.
    pub fn start_frames_ended(&mut self) {
        if self.theme != Theme::GameStarts {
            return;
        }
        self.theme = Theme::Played;
        if !self.windows_95 {
            self.sound(THEME);
        }
    }

    /// The sound set-up at the program start: on Windows 95 the theme plays. Call it
    /// once, after [`Audio::add_file`] got the files.
    pub fn set_up(&mut self) {
        if self.windows_95 {
            self.sound(THEME);
        }
    }

    fn theme_file(&self) -> Option<&Arc<Pcm>> {
        if self.windows_95 {
            self.music.get(&THEME)
        } else {
            self.theme_windows_3.as_ref()
        }
    }

    /// The end of the world start effect (`seg5:0x0ED0`): the music stops
    /// (`seg4:0x6E34`) and sound 14 plays.
    pub fn world_starts(&mut self) {
        self.mixer.stop_music();
        self.sound(FIRST_MUSIC);
    }

    /// The `WM_ACTIVATE` handler of the frame (`seg4:0xB94E`) calls `WaveMixActivate(FALSE)`
    /// when the window is minimized and `WaveMixActivate(TRUE)` at its restore.
    pub fn set_minimized(&mut self, minimized: bool) {
        self.mixer.activate_waves(!minimized);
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
        let factor = |control: Volume| f32::from(self.volume(control)) / f32::from(MAX_VOLUME);
        let overall = factor(Volume::Overall);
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

fn is_music(number: u16) -> bool {
    (FIRST_MUSIC..=EERIE).contains(&number)
}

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
        Audio::new(&game)
    }

    fn music(level: f32) -> Arc<Pcm> {
        Arc::new(Pcm {
            rate: AUDIO_RATE,
            samples: vec![level; 4],
        })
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
        audio.set_up();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "Windows 3.x");

        audio.windows_95 = true;
        audio.set_up();
        audio.mix(&mut out);
        assert_eq!(out, [0.25]);
        audio.set_play_music(false);
        audio.set_play_music(true);
        audio.game_starts();
        audio.start_frames_ended();
        audio.mix(&mut out);
        assert_eq!(out, [0.0], "no play at the start of a game");
        audio.sound(THEME);
        audio.mix(&mut out);
        assert_eq!(out, [0.25]);
        audio.windows_95 = false;
        audio.sound(THEME);
        audio.mix(&mut out);
        assert_eq!(out, [0.5]);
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
