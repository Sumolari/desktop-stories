//! The thread of [`super::Text::make_later`]: it shapes lines and makes the images of their
//! glyphs with a [`State`] of its own, and sends them back, so that the thread of the UI
//! does not make them (2 or 3 lines took 4 to 6 ms of a frame on the Apple TV HD).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use da_ui_model::TextLine;
use rustc_hash::FxHashSet as HashSet;

use super::{GlyphImage, GlyphKey, LineShape, RunKey};

/// A line, its shape, and the images of its glyphs.
pub(super) type Made = (
    RunKey,
    Arc<LineShape>,
    Vec<(GlyphKey, Option<Arc<GlyphImage>>)>,
);

pub(super) struct GlyphMaker {
    jobs: Sender<TextLine>,
    done: Receiver<Made>,
    /// The glyphs that the thread makes now.
    pub(super) waiting: HashSet<GlyphKey>,
    /// The lines that the thread shapes now, with the count of each.
    lines: rustc_hash::FxHashMap<RunKey, usize>,
}

impl GlyphMaker {
    #[cfg(target_family = "wasm")]
    pub(super) fn start() -> Result<Self, ()> {
        Err(())
    }

    /// Starts the thread. `Err` where there is no thread for it.
    #[cfg(not(target_family = "wasm"))]
    pub(super) fn start() -> Result<Self, ()> {
        use super::{State, glyph_keys, line_key};
        let (jobs, todo) = std::sync::mpsc::channel::<TextLine>();
        let (made, done) = std::sync::mpsc::channel::<Made>();
        std::thread::Builder::new()
            .name("glyph images".to_owned())
            .spawn(move || {
                let mut state = State::new();
                for line in todo {
                    let key = line_key(&line);
                    let shape = state.line(&key);
                    let images = glyph_keys(&shape, &line)
                        .map(|glyph| (glyph, state.glyph(glyph)))
                        .collect();
                    if made.send((key, shape, images)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ())?;
        Ok(Self {
            jobs,
            done,
            waiting: HashSet::default(),
            lines: rustc_hash::FxHashMap::default(),
        })
    }

    /// True when the thread shapes a line of `key` now.
    pub(super) fn shapes(&self, key: &RunKey) -> bool {
        self.lines.contains_key(key)
    }

    /// Sends `line`, whose glyphs are `glyphs` when it is shaped. False when the thread has
    /// ended.
    pub(super) fn send(&mut self, line: &TextLine, key: RunKey, glyphs: &[GlyphKey]) -> bool {
        if self.jobs.send(line.clone()).is_err() {
            return false;
        }
        *self.lines.entry(key).or_default() += 1;
        self.waiting.extend(glyphs);
        true
    }

    /// The lines that are ready, and whether more are to come: `None` when the thread has
    /// ended.
    pub(super) fn take(&mut self) -> (Vec<Made>, Option<bool>) {
        let mut ready = Vec::new();
        loop {
            match self.done.try_recv() {
                Ok(made) => {
                    if let Some(count) = self.lines.get_mut(&made.0) {
                        *count -= 1;
                        if *count == 0 {
                            self.lines.remove(&made.0);
                        }
                    }
                    for (glyph, _) in &made.2 {
                        self.waiting.remove(glyph);
                    }
                    ready.push(made);
                }
                Err(TryRecvError::Empty) => return (ready, Some(!self.lines.is_empty())),
                Err(TryRecvError::Disconnected) => return (ready, None),
            }
        }
    }
}
