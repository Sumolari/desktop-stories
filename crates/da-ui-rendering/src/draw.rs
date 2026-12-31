//! The drawing interface that both back ends implement (section 3.2 of the plan).
//!
//! The host or the UI registers the pictures that images come from ([`Texture`]) by their
//! [`TextureId`]. Then it gives each new [`Scene`] with its [`Damage`]. The back end draws
//! and tells which rects changed, so that the host shows only them.

use da_ui_model::{Damage, Scene, TextureId};

/// The RGBA8 pixels of a picture, row by row, with straight (not premultiplied) alpha, or
/// premultiplied when `premultiplied` (the back ends then use the pixels as they are).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub premultiplied: bool,
    /// An image of another size mixes the pixels, and does not repeat or skip them as the
    /// pixel art of the game needs.
    pub smooth: bool,
}

impl Texture {
    /// A texture from its pixels (straight alpha); `None` if the byte count is not
    /// `width × height × 4`.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let expected = usize::try_from(u64::from(width) * u64::from(height) * 4).ok()?;
        (rgba.len() == expected && width > 0 && height > 0).then_some(Self {
            width,
            height,
            rgba,
            premultiplied: false,
            smooth: false,
        })
    }

    /// A texture from premultiplied pixels, as [`Self::new`].
    #[must_use]
    pub fn premultiplied(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        Self::new(width, height, rgba).map(|texture| Self {
            premultiplied: true,
            ..texture
        })
    }

    /// This texture, [`Self::smooth`].
    #[must_use]
    pub fn smoothed(self) -> Self {
        Self {
            smooth: true,
            ..self
        }
    }

    /// True when this texture fits in a texture of `size` with its top left corner at
    /// `origin`.
    pub(crate) fn fits_at(&self, origin: (u32, u32), size: (u32, u32)) -> bool {
        origin
            .0
            .checked_add(self.width)
            .is_some_and(|right| right <= size.0)
            && origin
                .1
                .checked_add(self.height)
                .is_some_and(|bottom| bottom <= size.1)
    }

    /// Copies the pixels into `dest`, the pixels of a texture `dest_width` wide, with the top
    /// left corner at `origin`. The caller checks [`Self::fits_at`] first.
    pub(crate) fn copy_into(&self, dest: &mut [u8], dest_width: u32, origin: (u32, u32)) {
        let dest_row = dest_width as usize * 4;
        let row = self.width as usize * 4;
        for (line, source) in self.rgba.chunks_exact(row).enumerate() {
            let start = (origin.1 as usize + line) * dest_row + origin.0 as usize * 4;
            dest[start..start + row].copy_from_slice(source);
        }
    }
}

/// The place of a texture in a back end. A new frame of the game picture or a new version of a
/// picture replaces the texture in the same slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureSlot {
    GameView,
    Tiles,
    Art,
    Holocron,
    Picture(u32),
}

impl From<TextureId> for TextureSlot {
    fn from(id: TextureId) -> Self {
        match id {
            TextureId::GameView { .. } => Self::GameView,
            TextureId::Tiles => Self::Tiles,
            TextureId::Art => Self::Art,
            TextureId::Holocron => Self::Holocron,
            TextureId::Picture { id, .. } => Self::Picture(id),
        }
    }
}

/// A scene that the back end cannot draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The scene breaks a rule of [`Scene::check`].
    Scene(da_ui_model::SceneError),
    /// The scene has no pixel, or it is too large for the back end.
    Size { width: u32, height: u32 },
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scene(error) => write!(f, "the scene is not valid: {error:?}"),
            Self::Size { width, height } => {
                write!(f, "the back end cannot draw a scene of {width} × {height}")
            }
        }
    }
}

impl std::error::Error for RenderError {}

/// One back end: the CPU (`tiny-skia`) or the GPU (`wgpu`).
pub trait Renderer {
    /// Puts `texture` in the slot of `id`. It replaces the texture that was in that slot.
    fn set_texture(&mut self, id: TextureId, texture: Texture);

    /// Puts `texture` into the texture of the slot of `id`, with its top left corner at
    /// `origin`: only that part changes, and the texture keeps its size. Nothing changes when
    /// the slot has no texture or the part does not fit in it.
    fn set_texture_part(&mut self, id: TextureId, origin: (u32, u32), texture: Texture);

    /// Removes the texture of the slot. Images from that slot then draw nothing.
    fn remove_texture(&mut self, slot: TextureSlot);

    /// Draws `scene`. A back end that can draw parts of the frame draws only `damage`; the
    /// first frame and a new size always draw all. Gives the rects that it drew.
    ///
    /// # Errors
    ///
    /// When the scene is not valid or its size is not possible.
    fn render(&mut self, scene: &Scene, damage: &Damage) -> Result<Damage, RenderError>;

    /// Makes what `scene` needs (glyph pictures, shadow masks, path meshes) and keeps it,
    /// but draws nothing: a later frame with these items does not wait for them. Call it
    /// after [`Self::render`], at a time when a longer frame does not show. A back end can
    /// also queue the work for [`Self::warm_step`].
    fn warm(&mut self, _scene: &Scene) {}

    /// Does the next piece of the work that [`Self::warm`] queued. Call it in frames that
    /// draw no scene, so that the work goes into frames with time to spare. False when no
    /// work is left.
    fn warm_step(&mut self) -> bool {
        false
    }
}
