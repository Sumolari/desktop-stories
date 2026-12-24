//! Free target textures of the scene size, for the levels, the kept layers and the bands of
//! a picture. A thread makes new ones before they are needed: a new 1080p texture took 1
//! to 10 ms of a frame on the Apple TV HD.

use std::sync::mpsc::{Receiver, Sender};

use super::images::new_target;

/// The textures that the thread keeps ready for the scene size: the two of the bands of a
/// picture.
const READY: usize = 2;

/// The most free textures; the oldest go first.
const MAX_FREE: usize = 4;

type Sized = (wgpu::TextureView, (u32, u32));

pub struct Spares {
    free: Vec<Sized>,
    /// The textures that went in this frame: passes of the frame may still read them, so
    /// they are free from the next frame.
    retired: Vec<Sized>,
    maker: Option<Maker>,
}

struct Maker {
    jobs: Sender<(u32, u32)>,
    done: Receiver<Sized>,
    asked: usize,
}

impl Maker {
    #[cfg(target_family = "wasm")]
    fn start(_: &wgpu::Device) -> Option<Self> {
        None
    }

    #[cfg(not(target_family = "wasm"))]
    fn start(device: &wgpu::Device) -> Option<Self> {
        let device = device.clone();
        let (jobs, todo) = std::sync::mpsc::channel::<(u32, u32)>();
        let (made, done) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("gpu textures".to_owned())
            .spawn(move || {
                for size in todo {
                    if made
                        .send((new_target(&device, size.0, size.1), size))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            jobs,
            done,
            asked: 0,
        })
    }
}

impl Spares {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            free: Vec::new(),
            retired: Vec::new(),
            maker: Maker::start(device),
        }
    }

    /// Starts a frame of the scene `size`: the textures that went in the last frame and
    /// those that the thread made are free, and the thread makes more for `size`.
    pub fn begin_frame(&mut self, size: (u32, u32)) {
        self.free.append(&mut self.retired);
        if let Some(maker) = &mut self.maker {
            while let Ok(made) = maker.done.try_recv() {
                maker.asked -= 1;
                self.free.push(made);
            }
        }
        if let Some(extra) = self.free.len().checked_sub(MAX_FREE) {
            self.free.drain(..extra);
        }
        if let Some(maker) = &mut self.maker {
            let ready = self.free.iter().filter(|(_, of)| *of == size).count();
            for _ in ready + maker.asked..READY {
                if maker.jobs.send(size).is_err() {
                    self.maker = None;
                    break;
                }
                maker.asked += 1;
            }
        }
    }

    /// A free texture of `size`, or a new one.
    pub fn take(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        match self.free.iter().rposition(|(_, of)| *of == size) {
            Some(at) => self.free.remove(at).0,
            None => new_target(device, size.0, size.1),
        }
    }

    /// `view`, of `size`, is free now: no pass of this frame reads it.
    pub fn give(&mut self, view: wgpu::TextureView, size: (u32, u32)) {
        self.free.push((view, size));
    }

    /// `gone` is free from the next frame.
    pub fn retire(&mut self, gone: impl IntoIterator<Item = Sized>) {
        self.retired.extend(gone);
    }
}

#[cfg(test)]
mod tests {
    use super::Spares;
    use crate::gpu::{Headless, headless};

    const SIZE: (u32, u32) = (64, 32);

    fn device() -> Option<wgpu::Device> {
        let Headless { device, .. } = pollster::block_on(headless()).ok()??;
        Some(device)
    }

    /// Waits until the thread made the textures that it was asked for.
    fn settle(spares: &mut Spares, size: (u32, u32)) {
        for _ in 0..1000 {
            spares.begin_frame(size);
            if spares.maker.as_ref().is_none_or(|maker| maker.asked == 0) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the thread made no textures");
    }

    #[test]
    fn a_texture_that_went_is_free_only_from_the_next_frame() {
        let Some(device) = device() else { return };
        let mut spares = Spares::new(&device);
        spares.maker = None;
        let view = spares.take(&device, SIZE);
        spares.retire([(view.clone(), SIZE)]);
        assert_ne!(
            spares.take(&device, SIZE),
            view,
            "a pass of this frame may read it"
        );
        spares.begin_frame(SIZE);
        assert_eq!(spares.take(&device, SIZE), view);
    }

    #[test]
    fn the_thread_keeps_textures_of_the_scene_size_ready() {
        let Some(device) = device() else { return };
        let mut spares = Spares::new(&device);
        settle(&mut spares, SIZE);
        let ready: Vec<_> = spares.free.iter().map(|(_, size)| *size).collect();
        assert_eq!(ready, vec![SIZE; super::READY]);
        let first = spares.take(&device, SIZE);
        assert!(!spares.free.iter().any(|(view, _)| *view == first));
        settle(&mut spares, SIZE);
        assert_eq!(
            spares.free.len(),
            super::READY,
            "one more for the one taken"
        );
    }

    #[test]
    fn the_free_textures_stay_under_the_most() {
        let Some(device) = device() else { return };
        let mut spares = Spares::new(&device);
        spares.maker = None;
        for _ in 0..super::MAX_FREE + 3 {
            spares.give(super::new_target(&device, SIZE.0, SIZE.1), SIZE);
        }
        spares.begin_frame(SIZE);
        assert_eq!(spares.free.len(), super::MAX_FREE);
    }
}
