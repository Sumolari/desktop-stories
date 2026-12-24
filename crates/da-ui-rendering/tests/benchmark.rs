//! A repeatable benchmark of the frames of the new UI, as the web page makes them on a phone:
//! one minute of play of the scripted player (`da_frontend::Autoplay`: talks, items, a
//! weapon, fights, pushes, zone changes) in each world of `da_frontend::BENCHMARK_SEEDS`, on
//! the screens of an iPhone 16 Pro Max (portrait and landscape, touch) and of an Apple TV HD
//! (1080p, the tvOS layout), with the GPU renderer (headless) and with the CPU renderer. The web page runs the same play with
//! `?bench` (see `web/main.js`).
//!
//! Run it with the original game files in `binary/`:
//!
//! ```text
//! nix develop -c cargo test --release -p da-ui-rendering --test benchmark -- --ignored --nocapture
//! ```
//!
//! `BENCH_SECONDS` sets the play time of each seed (default 60); `BENCH_FILTER` keeps only
//! the cases whose name has the text (for example `gpu-portrait`). `BENCH_SLOW` prints what each
//! frame with a draw over 4 ms has in its scene. `BENCH_SHOTS` (for example `11:3455,11:3471`)
//! saves the GPU frames of those seeds and frame numbers as
//! `target/benchmark/<case>-<seed>-<frame>.png`, to look at a frame. `BENCH_SEEDS` (for example
//! `2,13`) plays other seeds. Each case prints one line and
//! writes `target/benchmark/<case>.json`. The times are of this machine: a phone in Safari
//! is many times slower, so compare runs on one machine, before and after a change.
//!
//! A "picture frame" is a frame where the game makes a new picture. These frames do the most
//! work, and a display frame drops when one takes longer than the frame time of the phone.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use da_ui_model::layout::{Insets, Viewport};
use da_ui_model::ui::{GameRing, HostRequest, Platform, Ui};
use da_ui_model::{Damage, TextureId};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{AnyRenderer, CpuRenderer, Renderer, Text, Texture};

/// The frame time of the page: the display of the phone at 60 Hz.
const FRAME: Duration = Duration::from_micros(16_667);
/// The frames before the report starts: they warm the caches up.
const WARM_FRAMES: u32 = 120;

struct Screen {
    name: &'static str,
    viewport: Viewport,
    tv: bool,
}

fn screens() -> [Screen; 3] {
    [
        Screen {
            name: "portrait",
            viewport: Viewport::new(440.0, 796.0, 3.0),
            tv: false,
        },
        Screen {
            name: "landscape",
            viewport: Viewport::new(956.0, 330.0, 3.0).with_safe_area(Insets {
                top: 0.0,
                right: 62.0,
                bottom: 20.0,
                left: 62.0,
            }),
            tv: false,
        },
        Screen {
            name: "tv",
            viewport: Viewport::new(1920.0, 1080.0, 1.0).with_safe_area(Insets {
                top: 60.0,
                right: 80.0,
                bottom: 60.0,
                left: 80.0,
            }),
            tv: true,
        },
    ]
}

/// The times of one part of the frames.
#[derive(Default)]
struct Times(Vec<Duration>);

impl Times {
    fn add(&mut self, time: Duration) {
        self.0.push(time);
    }

    fn sorted(&self) -> Vec<f64> {
        let mut ms: Vec<f64> = self
            .0
            .iter()
            .map(|time| time.as_secs_f64() * 1000.0)
            .collect();
        ms.sort_by(f64::total_cmp);
        ms
    }

    fn mean(&self) -> f64 {
        let ms = self.sorted();
        #[expect(clippy::cast_precision_loss, reason = "frame counts are small")]
        let count = ms.len().max(1) as f64;
        ms.iter().sum::<f64>() / count
    }

    fn at(&self, part: f64) -> f64 {
        let ms = self.sorted();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "an index into a short list"
        )]
        let index = ((ms.len() as f64 * part) as usize).min(ms.len().saturating_sub(1));
        ms.get(index).copied().unwrap_or(0.0)
    }

    fn json(&self) -> String {
        format!(
            "{{\"count\":{},\"mean\":{:.4},\"p50\":{:.4},\"p95\":{:.4},\"max\":{:.4}}}",
            self.0.len(),
            self.mean(),
            self.at(0.5),
            self.at(0.95),
            self.at(1.0)
        )
    }
}

/// The times of a case. Each time is one frame, or one picture frame.
#[derive(Default)]
struct Report {
    /// `Ui::frame` of each frame.
    ui: Times,
    /// The play-area picture (fog, ring, walls) of each picture frame.
    picture: Times,
    /// `Renderer::render` of each frame with a scene.
    draw: Times,
    /// All the work of each frame.
    frame: Times,
    /// All the work of each picture frame.
    picture_frame: Times,
    /// All the work of each picture frame, by what the frame did: the ring from steps on
    /// the GPU or as a CPU picture, a scene drawn all or in part.
    kinds: std::collections::BTreeMap<String, Times>,
    /// The slowest frames: all, ui, picture and draw in ms, the seed and the frame number.
    worst: Vec<([f64; 4], i32, usize)>,
}

struct Host {
    renderer: AnyRenderer,
    fog: Option<FogRenderer>,
}

impl Host {
    /// Waits for the GPU after a frame, outside the measured time: an app waits for the
    /// display between frames, so the GPU work of the frames does not pile up.
    fn wait_for_gpu(&self) {
        if let AnyRenderer::Gpu(gpu) = &self.renderer {
            gpu.wait_for_gpu();
        }
    }

    /// The play-area picture of a frame with [`HostRequest::UploadGamePicture`], as
    /// `WebUi::upload_picture` of `da-web` makes it.
    fn upload_picture(&mut self, ui: &mut Ui, play: &da_frontend::Play) -> String {
        let (Some(canvas), Some(ring)) = (ui.play_canvas(), ui.take_game_ring()) else {
            return "none".to_owned();
        };
        let kind = match &ring {
            GameRing::Steps(tiles) => match tiles.ring.picture {
                da_ui_model::fog::RingPicture::Steps(_) => "steps",
                da_ui_model::fog::RingPicture::Frame(_) => "frame",
            },
            GameRing::Picture(_) => "picture",
        }
        .to_owned();
        if self.fog.as_ref().is_none_or(|fog| *fog.canvas() != canvas) {
            self.fog = FogRenderer::new(canvas);
        }
        let Some(fog) = self.fog.as_mut() else {
            return kind;
        };
        let id = ui.game_view_texture();
        let on_gpu = match &ring {
            GameRing::Steps(tiles) => self.renderer.draw_fog_tiles(id, fog.masks(), tiles),
            GameRing::Picture(ring) => self.renderer.draw_fog(id, fog.masks(), ring),
        };
        if !on_gpu {
            let made;
            let picture = match &ring {
                GameRing::Picture(ring) => Some(ring),
                GameRing::Steps(_) => {
                    made = play.play_area_ring(false).ok();
                    made.as_ref()
                }
            };
            if let Some(texture) = picture.and_then(|ring| fog.texture(ring)) {
                self.renderer.set_texture(id, texture);
            }
        }
        kind
    }
}

/// The tile atlas of the HUD for a new renderer, as `upload_art` of `da-ui-host`.
fn upload_atlas(host: &mut Host, ui: &Ui, play: &da_frontend::Play) {
    if let Some(tiles) = ui.tile_atlas(play)
        && let Some(texture) = Texture::new(tiles.width, tiles.height, tiles.rgba)
    {
        host.renderer.set_texture(tiles.texture, texture);
    }
}

/// The new tiles of the atlas, as `UiHost` of `da-ui-host` puts them in.
fn upload_new_tiles(host: &mut Host, ui: &mut Ui, play: &da_frontend::Play) {
    for (origin, tile) in ui.take_new_tiles(play) {
        if let Some(texture) = Texture::new(tile.width, tile.height, tile.rgba) {
            host.renderer
                .set_texture_part(tile.texture, origin, texture);
        }
    }
}

fn game() -> Option<da_formats::GameData> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).ok();
    da_formats::GameData::from_bytes(&read("desktop.da_")?, &read("deskadv.ex_")?).ok()
}

fn renderer(gpu: bool, dpr: f32, text: &Rc<Text>, play: &da_frontend::Play) -> Option<AnyRenderer> {
    if !gpu {
        let mut cpu = CpuRenderer::new();
        cpu.set_text(Rc::clone(text));
        cpu.set_device_pixel_ratio(dpr);
        return Some(AnyRenderer::Cpu(Box::new(cpu)));
    }
    let Headless { device, queue, .. } = pollster::block_on(headless()).ok()??;
    let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
    gpu.set_text(Rc::clone(text));
    gpu.set_device_pixel_ratio(dpr);
    let atlas = play.tile_indexes(64);
    gpu.set_tile_indexes(
        u32::try_from(atlas.width).ok()?,
        u32::try_from(atlas.height).ok()?,
        &atlas.pixels,
    );
    Some(AnyRenderer::Gpu(Box::new(gpu)))
}

/// With `BENCH_SLOW`: what a frame with a draw over 4 ms has in its scene.
/// Saves the frame of `renderer` as a PNG file when `BENCH_SHOTS` names `seed` and `frame`.
fn save_shot(case: &str, seed: i32, frame: u32, renderer: &AnyRenderer, size: (u32, u32)) {
    let Ok(shots) = std::env::var("BENCH_SHOTS") else {
        return;
    };
    if !shots
        .split(',')
        .any(|shot| shot.trim() == format!("{seed}:{frame}"))
    {
        return;
    }
    let AnyRenderer::Gpu(gpu) = renderer else {
        return;
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/benchmark/{case}-{seed}-{frame}.png"));
    let saved = gpu
        .read_pixels()
        .and_then(|rgba| {
            tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(size.0, size.1)?)
        })
        .map(|pixmap| pixmap.save_png(&path));
    println!("shot {}: {saved:?}", path.display());
}

/// The seeds of `BENCH_SEEDS`, else `da_frontend::BENCHMARK_SEEDS`.
fn seeds() -> Vec<i32> {
    std::env::var("BENCH_SEEDS").map_or_else(
        |_| da_frontend::BENCHMARK_SEEDS.to_vec(),
        |seeds| {
            seeds
                .split(',')
                .filter_map(|seed| seed.trim().parse().ok())
                .collect()
        },
    )
}

fn print_slow(seed: i32, frame: u32, draw: Option<Duration>, out: &da_ui_model::ui::FrameOut) {
    if !draw.is_some_and(|draw| draw.as_secs_f64() > 0.004) {
        return;
    }
    let scene = out.scene.as_ref().expect("a scene");
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for part in &scene.parts {
        for item in &part.items {
            let name = format!("{item:?}");
            let name = name.split(['(', ' ', '{']).next().unwrap_or("").to_owned();
            *kinds.entry(name).or_default() += 1;
        }
    }
    let parts: Vec<_> = scene
        .parts
        .iter()
        .map(|part| format!("{:?}", part.id))
        .collect();
    eprintln!(
        "SLOW seed {seed} frame {frame} draw {:.2} damage {:?} kinds {kinds:?} parts {parts:?}",
        draw.unwrap_or_default().as_secs_f64() * 1000.0,
        out.damage.rects()
    );
}

/// The game of one seed in one case, before its first frame.
fn start(
    game: &da_formats::GameData,
    gpu: bool,
    screen: &Screen,
    seed: i32,
) -> Option<(da_frontend::Play, da_frontend::Autoplay, Host, Ui)> {
    let mut play = da_frontend::Play::new(game.clone(), 0);
    play.set_world_seed(seed);
    play.start_world().ok()?;
    let player = da_frontend::Autoplay::new(seed.unsigned_abs());
    let text = Rc::new(Text::new());
    #[expect(clippy::cast_possible_truncation, reason = "a screen scale of 1 to 3")]
    let dpr = screen.viewport.dpr as f32;
    let mut host = Host {
        renderer: renderer(gpu, dpr, &text, &play)?,
        fog: None,
    };
    let platform = if screen.tv {
        Platform::TvOs
    } else {
        Platform::Web {
            name: "iPhone".to_owned(),
        }
    };
    let mut ui = Ui::new(platform, Box::new(Painter::new(Rc::clone(&text))));
    ui.set_fine_pointer(false);
    ui.set_ring_steps(gpu);
    ui.set_viewport(screen.viewport);
    let art = tiny_skia::Pixmap::decode_png(include_bytes!("../art/journal.png")).ok()?;
    let art = Texture::premultiplied(art.width(), art.height(), art.data().to_vec())?;
    host.renderer.set_texture(TextureId::Art, art);
    upload_atlas(&mut host, &ui, &play);
    Some((play, player, host, ui))
}

/// Plays `frames` frames of one seed in one case into `report`; gives what the player did.
fn run(
    game: &da_formats::GameData,
    gpu: bool,
    screen: &Screen,
    seed: i32,
    frames: u32,
    report: &mut Report,
) -> Option<da_frontend::AutoplayStats> {
    let case = format!("{}-{}", if gpu { "gpu" } else { "cpu" }, screen.name);
    let (mut play, mut player, mut host, mut ui) = start(game, gpu, screen, seed)?;
    let mut time = Duration::ZERO;
    for frame in 0..WARM_FRAMES + frames {
        time += FRAME;
        let start = Instant::now();
        play.autoplay(&mut player, time);
        let out = ui.frame(&mut play, time);
        let ui_end = Instant::now();
        let mut picture = None;
        for request in &out.requests {
            match request {
                HostRequest::UploadGamePicture => {
                    let kind = host.upload_picture(&mut ui, &play);
                    picture = Some((ui_end.elapsed(), kind));
                }
                HostRequest::UploadTiles => upload_new_tiles(&mut host, &mut ui, &play),
                _ => {}
            }
        }
        let draw_start = Instant::now();
        let mut draw = out.scene.as_ref().map(|scene| {
            let _: Option<Damage> = host.renderer.render(scene, &out.damage).ok();
            draw_start.elapsed()
        });
        if let Some(warm) = &out.warm {
            host.renderer.warm(warm);
            while host.renderer.warm_step() {}
            draw = Some(draw_start.elapsed());
        }
        if let Some(scene) = &out.scene {
            save_shot(
                &case,
                seed,
                frame,
                &host.renderer,
                (scene.width, scene.height),
            );
        }
        let all = start.elapsed();
        host.wait_for_gpu();
        if frame < WARM_FRAMES {
            continue;
        }
        if std::env::var("BENCH_SLOW").is_ok() {
            print_slow(seed, frame, draw, &out);
        }
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        report.worst.push((
            [
                ms(all),
                ms(ui_end - start),
                picture.as_ref().map_or(0.0, |(time, _)| ms(*time)),
                draw.map_or(0.0, ms),
            ],
            seed,
            report.frame.0.len(),
        ));
        report.worst.sort_by(|a, b| b.0[0].total_cmp(&a.0[0]));
        report.worst.truncate(5);
        report.ui.add(ui_end - start);
        report.frame.add(all);
        if let Some(draw) = draw {
            report.draw.add(draw);
        }
        if let Some((picture, mut kind)) = picture {
            report.picture.add(picture);
            report.picture_frame.add(all);
            let full = out.scene.as_ref().is_some_and(|scene| {
                out.damage.rects() == [da_ui_model::IntRect::new(0, 0, scene.width, scene.height)]
            });
            kind.push_str(if full { "+full" } else { "+part" });
            report.kinds.entry(kind).or_default().add(all);
        }
    }
    Some(player.stats().clone())
}

#[test]
#[ignore = "a benchmark: needs the original game files in binary/"]
fn benchmark() {
    let Some(game) = game() else {
        println!("no original game files in binary/: the benchmark is skipped");
        return;
    };
    let seconds: u32 = std::env::var("BENCH_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let frames = seconds * 60;
    let filter = std::env::var("BENCH_FILTER").unwrap_or_default();
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/benchmark");
    std::fs::create_dir_all(&out).expect("the benchmark folder");
    println!(
        "{:<16} {:>8} {:>8} {:>8} {:>8} | picture frame ms: {:>6} {:>6} {:>6}",
        "case", "ui", "picture", "draw", "frame", "p50", "p95", "max"
    );
    for gpu in [true, false] {
        for screen in screens() {
            let name = format!("{}-{}", if gpu { "gpu" } else { "cpu" }, screen.name);
            if !name.contains(&filter) {
                continue;
            }
            let mut report = Report::default();
            let mut played = Vec::new();
            for seed in seeds() {
                match run(&game, gpu, &screen, seed, frames, &mut report) {
                    Some(stats) => played.push((seed, stats)),
                    None => println!("{name}: no GPU adapter or no world of seed {seed}"),
                }
            }
            if played.is_empty() {
                continue;
            }
            println!(
                "{:<16} {:>8.3} {:>8.3} {:>8.3} {:>8.3} | {:>24.3} {:>6.3} {:>6.3}  ({} pictures)",
                name,
                report.ui.mean(),
                report.picture.mean(),
                report.draw.mean(),
                report.frame.mean(),
                report.picture_frame.at(0.5),
                report.picture_frame.at(0.95),
                report.picture_frame.at(1.0),
                report.picture.0.len(),
            );
            for (seed, stats) in &played {
                println!(
                    "  seed {seed:>6}: {} texts, {} items, {} zone changes ({} zones), {} attacks, {} pushes, weapon {}",
                    stats.texts,
                    stats.items,
                    stats.zone_changes,
                    stats.zones.len(),
                    stats.attacks,
                    stats.pushes,
                    stats.armed
                );
            }
            let over = |limit: f64| {
                report
                    .frame
                    .sorted()
                    .iter()
                    .filter(|&&ms| ms > limit)
                    .count()
            };
            println!(
                "  frames over 8.3 ms: {}, over 16.7 ms: {} (of {})",
                over(8.33),
                over(16.67),
                report.frame.0.len()
            );
            for ([all, ui, picture, draw], seed, frame) in &report.worst {
                println!(
                    "  worst: seed {seed:>6} frame {frame:>6} all {all:>7.3} ui {ui:>7.3} picture {picture:>7.3} draw {draw:>7.3}"
                );
            }
            for (kind, times) in &report.kinds {
                println!(
                    "  {kind:<24} {:>6} frames, ms p50 {:>7.3} p95 {:>7.3} max {:>7.3}",
                    times.0.len(),
                    times.at(0.5),
                    times.at(0.95),
                    times.at(1.0)
                );
            }
            let json = format!(
                "{{\"case\":\"{name}\",\"seconds\":{seconds},\"ui\":{},\"picture\":{},\"draw\":{},\"frame\":{},\"picture_frame\":{}}}\n",
                report.ui.json(),
                report.picture.json(),
                report.draw.json(),
                report.frame.json(),
                report.picture_frame.json(),
            );
            std::fs::write(out.join(format!("{name}.json")), json).expect("the report file");
        }
    }
}

/// The steps of the journal benchmark: a key and its name. Each step then waits
/// [`JOURNAL_STEP_FRAMES`] frames, for the animations.
const JOURNAL_STEPS: [(&str, &str); 12] = [
    ("KeyJ", "open"),
    ("Digit2", "hints"),
    ("ArrowDown", "scroll 1"),
    ("ArrowDown", "scroll 2"),
    ("Digit3", "map"),
    ("Digit1", "people"),
    ("ArrowRight", "page 2"),
    ("ArrowRight", "page 3"),
    ("ArrowLeft", "page 2 back"),
    ("Escape", "close"),
    ("KeyJ", "open again"),
    ("Escape", "close again"),
];
const JOURNAL_STEP_FRAMES: u32 = 40;

fn key(code: &str, down: bool) -> da_ui_model::input::InputEvent {
    da_ui_model::input::InputEvent::Key {
        code: code.to_owned(),
        key: String::new(),
        down,
        repeat: false,
        mods: da_ui_model::input::Mods::default(),
    }
}

/// The work of one frame with no play: the UI, the uploads that it asks for and the draw.
fn journal_frame(
    host: &mut Host,
    ui: &mut Ui,
    play: &mut da_frontend::Play,
    time: Duration,
) -> [Duration; 3] {
    let start = Instant::now();
    let out = ui.frame(play, time);
    let ui_end = Instant::now();
    for request in &out.requests {
        match request {
            HostRequest::UploadGamePicture => {
                host.upload_picture(ui, play);
            }
            HostRequest::UploadTiles => upload_new_tiles(host, ui, play),
            _ => {}
        }
    }
    let draw_start = Instant::now();
    if let Some(scene) = &out.scene {
        let _: Option<Damage> = host.renderer.render(scene, &out.damage).ok();
    }
    if let Some(warm) = &out.warm {
        host.renderer.warm(warm);
        while host.renderer.warm_step() {}
    }
    let draw = draw_start.elapsed();
    host.wait_for_gpu();
    [ui_end - start, draw_start - ui_end, draw]
}

/// The journal: the scripted player plays each seed for `BENCH_SECONDS` (default 60), so that
/// the journal has people and hints; then the keys of [`JOURNAL_STEPS`] open the journal, go
/// through its sections and pages, and close it. For each step it prints the work of the
/// first frame after the key, of the slowest frame of the step, and of all its frames, in ms.
/// `BENCH_FILTER` keeps only the cases whose name has the text, as in [`benchmark`].
#[test]
#[ignore = "a benchmark: needs the original game files in binary/"]
fn benchmark_journal() {
    let Some(game) = game() else {
        println!("no original game files in binary/: the benchmark is skipped");
        return;
    };
    let seconds: u32 = std::env::var("BENCH_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let filter = std::env::var("BENCH_FILTER").unwrap_or_default();
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    for gpu in [true, false] {
        for screen in screens() {
            let name = format!("{}-{}", if gpu { "gpu" } else { "cpu" }, screen.name);
            if !name.contains(&filter) {
                continue;
            }
            for seed in seeds() {
                let Some((mut play, mut player, mut host, mut ui)) =
                    start(&game, gpu, &screen, seed)
                else {
                    println!("{name}: no GPU adapter or no world of seed {seed}");
                    continue;
                };
                let mut time = Duration::ZERO;
                for _ in 0..seconds * 60 {
                    time += FRAME;
                    play.autoplay(&mut player, time);
                    let _: [Duration; 3] = journal_frame(&mut host, &mut ui, &mut play, time);
                }
                println!(
                    "{name} seed {seed}: {:<12} {:>7} {:>7} {:>7}   (ui / uploads / draw of the first and the slowest frame)",
                    "step", "first", "max", "all"
                );
                for (code, step) in JOURNAL_STEPS {
                    ui.event(&mut play, key(code, true), time);
                    ui.event(&mut play, key(code, false), time);
                    let frames: Vec<[Duration; 3]> = (0..JOURNAL_STEP_FRAMES)
                        .map(|_| {
                            time += FRAME;
                            journal_frame(&mut host, &mut ui, &mut play, time)
                        })
                        .collect();
                    let all = |parts: &[Duration; 3]| ms(parts.iter().sum());
                    let split = |parts: &[Duration; 3]| {
                        parts.map(|part| format!("{:.2}", ms(part))).join(" / ")
                    };
                    let slowest = frames
                        .iter()
                        .max_by(|a, b| all(a).total_cmp(&all(b)))
                        .expect("frames");
                    println!(
                        "  {step:<12} {:>7.3} {:>7.3} {:>7.3}   ({}) ({})",
                        all(&frames[0]),
                        all(slowest),
                        frames.iter().map(all).sum::<f64>(),
                        split(&frames[0]),
                        split(slowest),
                    );
                    let journal = ui.screens() == [da_ui_model::screens::ScreenId::Journal];
                    if journal == step.starts_with("close") {
                        println!("  the journal does not show as the steps ask: seed skipped");
                        break;
                    }
                }
            }
        }
    }
}

/// The steps of the TV journal benchmark: a Siri Remote button and its name.
const TV_STEPS: [(usize, &str); 12] = [
    (TV_BACK, "pause"),
    (TV_DOWN, "to items"),
    (TV_DOWN, "to journal"),
    (TV_PRESS, "open"),
    (TV_UP, "to the tabs"),
    (TV_DOWN, "tab 2"),
    (TV_DOWN, "tab 3"),
    (TV_UP, "tab 2 back"),
    (TV_RIGHT, "to the page"),
    (TV_DOWN, "page focus"),
    (TV_LEFT, "to the tabs 2"),
    (TV_UP, "tab 1"),
];
const TV_PRESS: usize = 0;
const TV_BACK: usize = 9;
const TV_UP: usize = 12;
const TV_DOWN: usize = 13;
const TV_LEFT: usize = 14;
const TV_RIGHT: usize = 15;

fn remote(buttons: &[usize]) -> da_ui_model::input::InputEvent {
    let mut pressed = vec![0.0; 17];
    for &button in buttons {
        pressed[button] = 1.0;
    }
    da_ui_model::input::InputEvent::Gamepad {
        index: 0,
        id: da_ui_model::input::gamepad_ids::SIRI_REMOTE_ID.to_owned(),
        buttons: pressed,
        axes: vec![0.0; 4],
    }
}

/// The journal on the TV with the Siri Remote: as [`benchmark_journal`], with the steps of
/// [`TV_STEPS`] (the focus look: each move lifts the new control). For each step it prints
/// the UI work of the first and the slowest frame, of all frames, and the frames with UI
/// work, in ms. `BENCH_SECONDS` (default 60) as in [`benchmark_journal`].
#[test]
#[ignore = "a benchmark: needs the original game files in binary/"]
fn benchmark_tv_journal() {
    let Some(game) = game() else {
        println!("no original game files in binary/: the benchmark is skipped");
        return;
    };
    let seconds: u32 = std::env::var("BENCH_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    let screen = screens()
        .into_iter()
        .find(|screen| screen.tv)
        .expect("a TV screen");
    for seed in seeds() {
        let Some((mut play, mut player, mut host, mut ui)) = start(&game, true, &screen, seed)
        else {
            println!("tv: no GPU adapter or no world of seed {seed}");
            continue;
        };
        let mut time = Duration::ZERO;
        for _ in 0..seconds * 60 {
            time += FRAME;
            play.autoplay(&mut player, time);
            let _: [Duration; 3] = journal_frame(&mut host, &mut ui, &mut play, time);
        }
        println!(
            "tv seed {seed}: {:<14} {:>7} {:>7} {:>7} {:>6}   (ui ms)",
            "step", "first", "max", "all", "built"
        );
        let mut totals = [0.0_f64; 2];
        for (button, step) in TV_STEPS {
            ui.event(&mut play, remote(&[button]), time);
            ui.event(&mut play, remote(&[]), time + Duration::from_millis(1));
            let frames: Vec<f64> = (0..JOURNAL_STEP_FRAMES)
                .map(|_| {
                    time += FRAME;
                    ms(journal_frame(&mut host, &mut ui, &mut play, time)[0])
                })
                .collect();
            let built = frames.iter().filter(|&&frame| frame > 0.3).count();
            let all: f64 = frames.iter().sum();
            if step.contains("tab") || step.contains("page") {
                totals[0] += all;
                totals[1] += frames.iter().copied().fold(0.0, f64::max);
            }
            println!(
                "  {step:<14} {:>7.3} {:>7.3} {:>7.3} {built:>6}",
                frames[0],
                frames.iter().copied().fold(0.0, f64::max),
                all,
            );
        }
        println!(
            "  focus moves: all {:.3} ms, sum of the slowest frames {:.3} ms",
            totals[0], totals[1]
        );
        // BENCH_REPEAT more moves between tab 1 and tab 2: a stable mean, and samples for a
        // profiler.
        let repeat: u32 = std::env::var("BENCH_REPEAT")
            .ok()
            .and_then(|repeat| repeat.parse().ok())
            .unwrap_or(0);
        let mut moves = Vec::new();
        for index in 0..repeat * 2 {
            let button = if index % 2 == 0 { TV_DOWN } else { TV_UP };
            ui.event(&mut play, remote(&[button]), time);
            ui.event(&mut play, remote(&[]), time + Duration::from_millis(1));
            let frames: Vec<f64> = (0..JOURNAL_STEP_FRAMES)
                .map(|_| {
                    time += FRAME;
                    ms(journal_frame(&mut host, &mut ui, &mut play, time)[0])
                })
                .collect();
            moves.push(frames);
        }
        if let Some(count) = (repeat > 0).then_some(f64::from(repeat * 2)) {
            let first = moves.iter().map(|frames| frames[0]).sum::<f64>() / count;
            let all = moves
                .iter()
                .map(|frames| frames.iter().sum::<f64>())
                .sum::<f64>()
                / count;
            println!(
                "  {count} tab moves: first frame {first:.4} ms, all frames {all:.4} ms (mean)"
            );
        }
        journal_builds(&mut host, &mut ui, &mut play, &screen, &mut time);
    }
}

/// `BENCH_BUILDS` frames that each build the journal: the viewport takes one of 20 heights
/// in turn, more than the kept builds (`Ui::journal_out_of`). The mean UI time, and
/// samples for a profiler.
fn journal_builds(
    host: &mut Host,
    ui: &mut Ui,
    play: &mut da_frontend::Play,
    screen: &Screen,
    time: &mut Duration,
) {
    let builds: u32 = std::env::var("BENCH_BUILDS")
        .ok()
        .and_then(|builds| builds.parse().ok())
        .unwrap_or(0);
    if builds == 0 {
        return;
    }
    let mut all = 0.0;
    for index in 0..builds {
        let mut viewport = screen.viewport;
        viewport.height -= f64::from(index % 20);
        ui.set_viewport(viewport);
        *time += FRAME;
        all += journal_frame(host, ui, play, *time)[0].as_secs_f64() * 1000.0;
    }
    ui.set_viewport(screen.viewport);
    println!(
        "  {builds} frames with a journal build: {:.4} ms of UI (mean)",
        all / f64::from(builds)
    );
}
