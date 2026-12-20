//! The place of the game window, kept between two runs.

use std::path::{Path, PathBuf};

use sdl3::rect::Rect;

/// The part of the top of the window that must be on a screen, so that the player can take
/// its title bar: the width, and the height under the top edge.
const GRIP: (u32, u32) = (100, 20);

/// The place of a window that is not maximized, in the units of SDL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The window was maximized over this place.
    pub maximized: bool,
}

impl Place {
    fn file(folder: &Path) -> PathBuf {
        folder.join("window.txt")
    }

    /// The place of the last run, if it has a correct file.
    pub fn read(folder: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(Self::file(folder)).ok()?)
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::write(Self::file(folder), self.text())
    }

    fn text(&self) -> String {
        let Self {
            x,
            y,
            width,
            height,
            maximized,
        } = self;
        format!("{x} {y} {width} {height} {}\n", u8::from(*maximized))
    }

    fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        Some(Self {
            x: words.next()?.parse().ok()?,
            y: words.next()?.parse().ok()?,
            width: words.next()?.parse().ok().filter(|width| *width > 0)?,
            height: words.next()?.parse().ok().filter(|height| *height > 0)?,
            maximized: words.next()? == "1",
        })
    }

    /// Whether the player can reach the window on one of `screens`: the screen of the last
    /// run can be gone.
    pub fn is_on(&self, screens: &[Rect]) -> bool {
        let top = Rect::new(self.x, self.y, self.width, GRIP.1);
        screens.iter().any(|screen| {
            screen.intersection(top).is_some_and(|seen| {
                seen.width() >= GRIP.0.min(self.width) && seen.height() == GRIP.1
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place {
        x: -1200,
        y: 40,
        width: 1100,
        height: 804,
        maximized: true,
    };

    #[test]
    fn the_file_gives_the_same_place() {
        assert_eq!(Place::parse(&PLACE.text()), Some(PLACE));
        for wrong in ["", "1 2 3", "1 2 0 4 0", "a b c d e", "1 2 -3 4 0"] {
            assert_eq!(Place::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_place_must_be_on_a_screen() {
        let main = Rect::new(0, 0, 1920, 1080);
        let left = Rect::new(-1920, 0, 1920, 1080);
        assert!(PLACE.is_on(&[main, left]));
        assert!(!PLACE.is_on(&[main]), "the left screen is gone");
        let above = Place {
            x: 0,
            y: -30,
            ..PLACE
        };
        assert!(!above.is_on(&[main]), "no title bar");
    }
}
