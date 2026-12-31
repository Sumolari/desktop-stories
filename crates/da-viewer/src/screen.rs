//! The window and what shows the frames of the UI in it: the GPU, or the CPU with the
//! window surface of SDL.

use da_frontend::AppIcon;
use da_ui_host::UiHost;
use da_ui_model::layout::{Insets, SMALLEST_LANDSCAPE, Viewport};
use da_ui_model::{IntRect, Rgba};
use sdl3::EventPump;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::rect::Rect;
use sdl3::render::BlendMode;
use sdl3::surface::Surface;
use sdl3::video::{FullscreenType, Window, WindowPos};
use tiny_skia::Pixmap;

use crate::place::Place;

pub const TITLE: &str = "Desktop Stories";
/// The Linux desktops find the name and the icon of the window in the desktop entry with this
/// name (`linux/`, installed by `tools/linux/install.sh`).
pub const APP_ID: &str = "is.llu.desktop-stories";
/// The first size of the window in points, as in the macOS app.
const FIRST_SIZE: (f64, f64) = (1100.0, 804.0);
/// The part of the free screen that the first window takes at most: the rest is for its
/// title bar and borders, which SDL does not count in the window size.
const SCREEN_PART: f64 = 0.92;

pub struct Screen {
    window: Window,
    /// The size in pixels and the scale of the last viewport.
    last: Option<((u32, u32), f32)>,
    /// The last place of the window that was not maximized or in full screen.
    place: Option<Place>,
}

/// The side of the window icon: the taskbars show 24 to 64 px.
const ICON_SIDE: u32 = 64;

fn set_window_icon(window: &mut Window, icon: AppIcon) {
    let Some(picture) = da_ui_host::icon::pixmap(icon, ICON_SIDE) else {
        return;
    };
    let mut pixels: Vec<u8> = picture
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    let side = ICON_SIDE;
    let set = Surface::from_data(&mut pixels, side, side, side * 4, PixelFormat::RGBA32)
        .is_ok_and(|surface| window.set_icon(surface));
    if !set {
        eprintln!("window icon: {}", sdl3::get_error());
    }
}

impl Screen {
    /// Opens the window at `place` (of the last run) if a screen is there, else at its first
    /// size in the middle.
    pub fn open(
        video: &sdl3::VideoSubsystem,
        place: Option<Place>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut builder = video.window(TITLE, 1, 1);
        builder.resizable().high_pixel_density().hidden();
        let mut window = builder.build()?;
        // The Windows program has the default icon in its resources, in more sizes.
        if !cfg!(windows) {
            set_window_icon(&mut window, AppIcon::default());
        }
        let screens: Vec<Rect> = video
            .displays()?
            .iter()
            .filter_map(|display| display.get_usable_bounds().ok())
            .collect();
        if let Some(place) = place.filter(|place| place.is_on(&screens)) {
            let (x, y) = (place.x, place.y);
            window.set_size(place.width, place.height)?;
            window.set_position(WindowPos::Positioned(x), WindowPos::Positioned(y));
            if place.maximized {
                window.maximize();
            }
            window.show();
            return Ok(Self {
                window,
                last: None,
                place: Some(place),
            });
        }
        let units = units_for_each_point(&window);
        let (mut width, mut height) = FIRST_SIZE;
        if let Ok(free) = window
            .get_display()
            .and_then(|display| display.get_usable_bounds())
        {
            width = width.min(f64::from(free.width()) / units * SCREEN_PART);
            height = height.min(f64::from(free.height()) / units * SCREEN_PART);
        }
        window.set_size(whole(width * units), whole(height * units))?;
        window.set_position(WindowPos::Centered, WindowPos::Centered);
        window.show();
        Ok(Self {
            window,
            last: None,
            place: None,
        })
    }

    pub fn set_icon(&mut self, icon: AppIcon) {
        set_window_icon(&mut self.window, icon);
    }

    /// Keeps the place of the window, after the events of a frame. The place of a window
    /// that is maximized, minimized or in full screen is the place from before.
    pub fn note_place(&mut self) {
        let window = &self.window;
        if window.is_minimized() || self.is_fullscreen() {
            return;
        }
        if window.is_maximized() {
            if let Some(place) = &mut self.place {
                place.maximized = true;
            }
            return;
        }
        let (x, y) = window.position();
        let (width, height) = window.size();
        self.place = Some(Place {
            x,
            y,
            width,
            height,
            maximized: false,
        });
    }

    pub const fn place(&self) -> Option<Place> {
        self.place
    }

    pub const fn window(&self) -> &Window {
        &self.window
    }

    /// The viewport, when the size or the scale of the window changed.
    pub fn new_viewport(&mut self) -> Option<Viewport> {
        let now = (self.window.size_in_pixels(), self.window.display_scale());
        if self.last == Some(now) || now.1 <= 0.0 || now.0.0 == 0 || now.0.1 == 0 {
            return None;
        }
        if self
            .last
            .is_none_or(|(_, scale)| scale.to_bits() != now.1.to_bits())
        {
            let units = units_for_each_point(&self.window);
            let minimum = self.window.set_minimum_size(
                whole(SMALLEST_LANDSCAPE.w * units),
                whole(SMALLEST_LANDSCAPE.h * units),
            );
            if let Err(error) = minimum {
                eprintln!("window: {error}");
            }
        }
        self.last = Some(now);
        let ((width, height), scale) = now;
        let scale = f64::from(scale);
        Some(Viewport::from_device_pixels(
            width,
            height,
            scale,
            Insets::default(),
            false,
            false,
        ))
    }

    /// The time between two refreshes of the screen of the window.
    pub fn refresh_time(&self) -> std::time::Duration {
        let rate = self
            .window
            .get_display()
            .and_then(|display| display.get_mode())
            .map_or(0.0, |mode| mode.refresh_rate);
        std::time::Duration::from_secs_f32(1.0 / if rate >= 1.0 { rate } else { 60.0 })
    }

    pub fn is_fullscreen(&self) -> bool {
        self.window.fullscreen_state() != FullscreenType::Off
    }

    pub fn set_fullscreen(&mut self, on: bool) {
        if let Err(error) = self.window.set_fullscreen(on) {
            eprintln!("window: {error}");
        }
    }

    /// Shows the window, or hides it while the files window shows.
    pub fn set_visible(&mut self, visible: bool) {
        if visible {
            self.window.show();
            self.window.raise();
        } else {
            self.window.hide();
        }
    }

    pub fn minimize(&mut self) {
        self.window.minimize();
    }

    /// Shows the changed parts of the last CPU frame; `all` shows the whole frame.
    pub fn show_cpu_frame(
        &self,
        host: &UiHost,
        events: &EventPump,
        all: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Some(frame) = host.cpu_frame() else {
            return Ok(());
        };
        let rects: Vec<Rect> = host.dirty().iter().map(rect).collect();
        let changed = (!all).then_some(rects.as_slice());
        let page = host.ui().page_color();
        show_picture(&self.window, events, frame, host.scale(), page, changed)
    }
}

/// Shows `picture` in `window` at `scale`, on the color `page`: the rects `changed`, or all
/// of it.
pub fn show_picture(
    window: &Window,
    events: &EventPump,
    picture: &Pixmap,
    scale: f64,
    page: Rgba,
    changed: Option<&[Rect]>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height) = (picture.width(), picture.height());
    let mut pixels = picture.data().to_vec();
    let mut picture =
        Surface::from_data(&mut pixels, width, height, width * 4, PixelFormat::RGBA32)?;
    picture.set_blend_mode(BlendMode::None)?;
    let mut surface = window.surface(events)?;
    let (shown_width, shown_height) = da_ui_host::scaled((width, height), scale);
    if (shown_width, shown_height) != (width, height) {
        // "Continue with smaller tiles": the whole scene, smaller.
        picture.blit_scaled(
            None,
            &mut surface,
            Rect::new(0, 0, shown_width, shown_height),
            sdl3::sys::surface::SDL_SCALEMODE_LINEAR,
        )?;
        surface.update_window()?;
    } else if let Some(rects) = changed {
        for &rect in rects {
            picture.blit(rect, &mut surface, rect)?;
        }
        surface.update_window_rects(rects)?;
    } else {
        // The window can have a pixel more than the picture.
        surface.fill_rect(None, Color::RGB(page.r, page.g, page.b))?;
        picture.blit(None, &mut surface, None)?;
        surface.update_window()?;
    }
    Ok(())
}

/// Writes a picture of the window for a test.
pub fn write_picture(picture: Option<Pixmap>, path: &std::path::Path) {
    let written = picture
        .ok_or_else(|| "no frame".to_owned())
        .and_then(|picture| picture.save_png(path).map_err(|error| error.to_string()));
    match written {
        Ok(()) => println!("UI: snapshot {}", path.display()),
        Err(error) => eprintln!("UI: no snapshot: {error}"),
    }
}

/// The units of the window size for each point: 1 on macOS; on Windows the units are
/// pixels, so they are the scale of the screen (for example 1.25).
pub fn units_for_each_point(window: &Window) -> f64 {
    let (scale, density) = (window.display_scale(), window.pixel_density());
    if scale > 0.0 && density > 0.0 {
        f64::from(scale / density)
    } else {
        1.0
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a window size"
)]
pub fn whole(size: f64) -> u32 {
    size.round().max(1.0) as u32
}

fn rect(rect: &IntRect) -> Rect {
    Rect::new(rect.x, rect.y, rect.width, rect.height)
}

#[cfg(test)]
mod tests {
    use super::{APP_ID, TITLE};

    #[test]
    fn the_desktop_entry_has_the_name_and_the_identifier_of_the_window() {
        let file = format!("{}/linux/{APP_ID}.desktop", env!("CARGO_MANIFEST_DIR"));
        let entry = std::fs::read_to_string(file).expect("the entry with the name of the app");
        for (key, value) in [
            ("Name", TITLE),
            ("Icon", APP_ID),
            ("StartupWMClass", APP_ID),
        ] {
            let line = format!("{key}={value}");
            assert!(entry.lines().any(|other| other == line), "{line}");
        }
    }
}
