//! The thread of `TextMeasure::prepare`: it shapes lines with a [`State`] of its own and
//! sends them back, so that the thread of the UI does not shape them.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use rustc_hash::FxHashSet as HashSet;

use super::{LineShape, RunKey, State};

type Shaped = (RunKey, Arc<LineShape>);

pub(super) struct Shaper {
    jobs: Sender<RunKey>,
    done: Receiver<Shaped>,
    waiting: HashSet<RunKey>,
}

impl Shaper {
    /// Starts the thread. `Err` where there is no thread for it (the web).
    pub(super) fn start() -> Result<Self, ()> {
        if cfg!(target_family = "wasm") {
            return Err(());
        }
        let (jobs, todo) = mpsc::channel::<RunKey>();
        let (shaped, done) = mpsc::channel::<Shaped>();
        std::thread::Builder::new()
            .name("text shaper".to_owned())
            .spawn(move || {
                let mut state = State::new();
                for key in todo {
                    let shape = state.line(&key);
                    if shaped.send((key, shape)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ())?;
        Ok(Self {
            jobs,
            done,
            waiting: HashSet::default(),
        })
    }

    /// False when the thread has ended.
    pub(super) fn send(&mut self, key: RunKey) -> bool {
        if self.waiting.contains(&key) {
            return true;
        }
        if self.jobs.send(key.clone()).is_err() {
            return false;
        }
        self.waiting.insert(key);
        true
    }

    /// The shapes that are ready, and whether more are to come: `None` when the thread has
    /// ended.
    pub(super) fn take(&mut self) -> (Vec<Shaped>, Option<bool>) {
        let mut shapes = Vec::new();
        loop {
            match self.done.try_recv() {
                Ok((key, shape)) => {
                    self.waiting.remove(&key);
                    shapes.push((key, shape));
                }
                Err(TryRecvError::Empty) => return (shapes, Some(!self.waiting.is_empty())),
                Err(TryRecvError::Disconnected) => return (shapes, None),
            }
        }
    }
}
