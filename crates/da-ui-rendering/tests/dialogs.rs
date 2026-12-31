//! The dialogs (`da_ui_model::screens::dialog_view`), drawn on the CPU at 1440 × 900 over a
//! plain page, compared with golden pictures. The state comes from a fake core.
//!
//! With `DA_UI_SIDE_BY_SIDE=1`, the test also writes each picture next to the reference
//! screenshot of the deleted JS UI into `docs/ui-rework/reference/side-by-side/`, for a check
//! by eye (answer 52). The references show the HUD behind the dialog; these pictures do not.

mod common;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use da_engine::GameEnd;
use da_formats::GameKind;
use da_formats::help::Help;
use da_frontend::{AppIcon, ItemKind, Statistics, WorldSummary};
use da_input::{Control, GamepadButton};
use da_ui_model::dialogs::{
    DialogButton, DialogCore, DialogId, Dialogs, GameView, SeedKey, SeedPad, ShareForm, ShareState,
    dialog_placement,
};
use da_ui_model::focus_look::{self, FocusLook};
use da_ui_model::hologram::paint_dialog;
use da_ui_model::hud::HudItem;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::input::prompts::PromptSymbol;
use da_ui_model::input::symbols::{KeyCap, gamepad_glyph};
use da_ui_model::layout::{Insets, Viewport, compute_layout};
use da_ui_model::save_name::NameClock;
use da_ui_model::saves::{PICTURE_SIDE, SaveFile, SavePicture};
use da_ui_model::screens::dialog_view::icon_choice::{IconChoice, IconPicture, icon_id};
use da_ui_model::screens::dialog_view::{self, DialogExtras, widget_id};
use da_ui_model::screens::files::Given;
use da_ui_model::screens::sheet::{SheetCtx, unit};
use da_ui_model::screens::{ScreenCore, ScreenStack};
use da_ui_model::skin::Skin;
use da_ui_model::ui::Platform;
use da_ui_model::{
    CacheKey, Damage, DrawItem, Image, IntRect, Layer, Part, PartId, Scene, TextureId, WidgetId,
    theme,
};
use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text, Texture};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

/// The state of the game that the dialogs read.
#[derive(Default)]
struct FakeCore {
    view: GameView,
    can_save: bool,
}

impl ScreenCore for FakeCore {
    fn set_journal_open(&mut self, _open: bool) {}
    fn set_overlay_open(&mut self, _open: bool, _time: Duration) {}
}

impl DialogCore for FakeCore {
    fn game_kind(&self) -> GameKind {
        GameKind::Indy
    }
    fn game_view(&self) -> GameView {
        self.view.clone()
    }
    fn answer_dialog(&mut self, _ok: bool, _time: Duration) {}
    fn new_world_command(&mut self, _time: Duration) {}
    fn new_world_from_seed_command(&mut self, _seed: i32, _time: Duration) {}
    fn seed_makes_world(&self, _seed: i32, _world_size: u16) -> bool {
        true
    }
    fn replay_story_command(&mut self, _time: Duration) {}
    fn world_size(&self) -> u16 {
        2
    }
    fn set_world_size(&mut self, _size: u16) {}
    fn can_save_world(&self) -> bool {
        self.can_save
    }
    fn save_world_command(&mut self, _time: Duration) {}
    fn open_world(&mut self, _bytes: &[u8], _time: Duration) {}
    fn opened_without_journal(&self) -> bool {
        true
    }
    fn help_file(&self) -> Option<&Help> {
        None
    }
}

/// The dialogs with `dialog` open, as the game would open it.
fn dialogs(dialog: DialogId, can_save: bool) -> Dialogs {
    let mut core = FakeCore {
        can_save,
        ..FakeCore::default()
    };
    let mut stack = ScreenStack::new();
    let mut dialogs = Dialogs::new();
    let time = Duration::ZERO;
    match dialog {
        DialogId::StoryComplete => {
            core.view.ended = Some(GameEnd::Won);
            core.view.score = Some(1234);
            dialogs.follow_game(&mut core, &mut stack, time);
        }
        DialogId::GameMessage => {
            core.view.dialog = vec![
                "¿Quieres empezar una nueva aventura?".to_owned(),
                "Se perderá la partida actual.".to_owned(),
                da_frontend::QUESTION_KEYS.to_owned(),
            ];
            dialogs.follow_game(&mut core, &mut stack, time);
        }
        DialogId::SaveGame | DialogId::OpenGame => {
            dialogs.saves_mut().set_clock(NameClock {
                now_ms: || 1_798_648_925_000,
                utc_offset_minutes: 60,
            });
            dialogs.saves_mut().set(saves(), 60);
            let summaries = [
                Some(WorldSummary {
                    world_size: Some(2),
                    puzzles: 12,
                    solved: 7,
                }),
                Some(WorldSummary {
                    world_size: None,
                    puzzles: 9,
                    solved: 0,
                }),
                None,
            ];
            for (index, summary) in summaries.iter().enumerate() {
                dialogs.saves_mut().read(index, summary.as_ref(), None);
            }
            let _ = dialogs.open(&mut core, &mut stack, dialog, time);
        }
        DialogId::ShareFiles | DialogId::ShareCode => {
            let _ = dialogs.open(&mut core, &mut stack, dialog, time);
            dialogs.set_share(ShareState::Running {
                url: "http://192.168.1.20:8080".to_owned(),
                code: "925372".to_owned(),
            });
        }
        _ => {
            let _ = dialogs.open(&mut core, &mut stack, dialog, time);
        }
    }
    dialogs
}

/// Three saves: two with a thumbnail (stripes of two colors), the last one broken.
fn saves() -> Vec<SaveFile> {
    let thumb = |a: [u8; 3], b: [u8; 3]| {
        let side = PICTURE_SIDE as usize;
        let rgba = (0..side * side)
            .flat_map(|at| {
                let [r, g, bl] = if ((at % side) / 24).is_multiple_of(2) {
                    a
                } else {
                    b
                };
                [r, g, bl, 255]
            })
            .collect();
        Some(SavePicture {
            width: PICTURE_SIDE,
            height: PICTURE_SIDE,
            rgba,
        })
    };
    let file = |name: &str, modified_ms, picture| SaveFile {
        name: name.to_owned(),
        modified_ms,
        bytes: vec![1, 2, 3],
        picture,
    };
    vec![
        file(
            "Desktop Adventures 2026-12-23 00.30.00.WLD",
            1_797_982_200_000,
            thumb([180, 140, 60], [70, 110, 40]),
        ),
        file(
            "SAVE0002.WLD",
            1_797_900_000_000,
            thumb([60, 90, 150], [200, 190, 160]),
        ),
        file("SAVE0001.WLD", 1_797_000_000_000, None),
    ]
}

/// The files of Game files: all but the help.
fn files() -> Given {
    Given {
        game: Some(da_formats::GameKind::Indy),
        data: Some("desktop.daw".to_owned()),
        program: Some("deskadv.exe".to_owned()),
        sounds: 15,
        music: 6,
        help: None,
    }
}

/// A tile atlas with a diamond in each tile, a shade for each tile number (as `tests/hud.rs`).
fn tiles() -> Texture {
    common::tiles(9)
}

/// The first `count` items of a long inventory.
fn items(count: usize) -> Vec<HudItem> {
    const NAMES: [&str; 24] = [
        "Whip",
        "Locket",
        "Map fragment",
        "Torch",
        "Rope",
        "Shovel",
        "Gold coin",
        "Ancient key",
        "Lantern",
        "Compass",
        "Idol",
        "Rusty sword",
        "Medicine",
        "Bread",
        "Water skin",
        "Old letter",
        "Crowbar",
        "Dynamite",
        "Gem",
        "Scroll",
        "Mirror",
        "Bell",
        "Feather",
        "Skull",
    ];
    NAMES
        .iter()
        .take(count)
        .zip(500..)
        .map(|(name, tile)| HudItem {
            tile,
            name: (*name).to_owned(),
            kind: ItemKind::Other,
        })
        .collect()
}

/// Draws `dialog` on a plain page with the keyboard prompts, the focus on the primary
/// button.
fn draw(dialog: DialogId, can_save: bool) -> Pixmap {
    draw_items(dialog, can_save, 5, widget_id::CONTINUE)
}

/// [`draw`] with `count` items in the Items list and the focus on `focus`.
fn draw_items(dialog: DialogId, can_save: bool, count: usize, focus: WidgetId) -> Pixmap {
    draw_on(
        Viewport::new(1440.0, 900.0, 1.0),
        dialog,
        can_save,
        count,
        focus,
        false,
        false,
    )
}

/// [`draw_items`] on `viewport`.
fn draw_on(
    viewport: Viewport,
    dialog: DialogId,
    can_save: bool,
    count: usize,
    focus: WidgetId,
    xbox: bool,
    over_the_hud: bool,
) -> Pixmap {
    let state = dialogs(dialog, can_save);
    let picture = Picture {
        viewport,
        dialog,
        can_save,
        count,
        focus,
        xbox,
        over_the_hud,
        seed_spotlight: false,
        lifted: false,
        game: GameKind::Indy,
    };
    draw_picture(&picture, &state)
}

/// What a dialog picture shows.
#[expect(clippy::struct_excessive_bools, reason = "test switches")]
struct Picture {
    viewport: Viewport,
    dialog: DialogId,
    can_save: bool,
    count: usize,
    focus: WidgetId,
    xbox: bool,
    over_the_hud: bool,
    seed_spotlight: bool,
    /// The focus look of tvOS, with the thumb a little to the right.
    lifted: bool,
    /// The game in play, for a dialog with no picked game.
    game: GameKind,
}

const STATISTICS: Statistics = Statistics {
    high_score: 812,
    last_score: 640,
    games_won: 7,
    games_lost: 3,
};

/// The focus look with the thumb a little to the right of the place of the last focus step.
const THUMB_RIGHT: FocusLook = FocusLook {
    pull: (0.4, 0.0),
    rise: 1.0,
};

/// The HUD picture, or the page color.
fn under_the_dialog(window: IntRect, over_the_hud: bool) -> DrawItem {
    if over_the_hud {
        DrawItem::Image(Image {
            texture: TextureId::Art,
            source: window,
            dest: window,
            rotation_deg: 0.0,
            opacity: u8::MAX,
        })
    } else {
        DrawItem::FillRect {
            rect: window,
            color: theme::PAGE,
        }
    }
}

fn icon_choice(viewport: Viewport) -> IconChoice {
    let platform = if viewport.tv {
        Platform::TvOs
    } else {
        Platform::Ios
    };
    IconChoice {
        icons: platform.app_icons(),
        chosen: AppIcon::default(),
        shown: usize::MAX,
    }
}

/// `picture` of the dialogs in `state`, with the letters of `text`.
fn picture_scene(picture: &Picture, state: &Dialogs, text: &Rc<Text>) -> Scene {
    let Picture {
        viewport,
        dialog,
        can_save,
        count,
        focus,
        xbox,
        over_the_hud,
        seed_spotlight,
        lifted,
        game: _,
    } = *picture;
    let layout = compute_layout(viewport);
    let pad = |button| {
        gamepad_glyph(Control::Gamepad(button), PadFamily::Xbox)
            .map(PromptSymbol::Pad)
            .filter(|_| xbox)
    };
    let painter = Painter::new(Rc::clone(text));
    let game = match dialog {
        DialogId::OpenGame | DialogId::DeleteSave => state.saves().shown_game(),
        _ => state
            .game_choice()
            .map_or(picture.game, |choice| choice.picked),
    };
    let placement = dialog_placement(Some(layout.options_popup));
    let hologram = game == GameKind::Yoda;
    let ctx = SheetCtx {
        layout: &layout,
        painter: &painter,
        placement,
        focus: Some(focus),
        hover: None,
        continue_prompt: if xbox {
            pad(GamepadButton::South)
        } else {
            Some(PromptSymbol::Keys(vec![vec![KeyCap::Text("E".to_owned())]]))
        },
        back_prompt: pad(GamepadButton::East),
        second_prompt: pad(GamepadButton::West),
        focus_look: lifted.then_some(THUMB_RIGHT),
        hologram,
    };
    let extras = DialogExtras {
        icon_choice: icon_choice(viewport),
        can_save,
        menu_keys: !xbox,
        link_pads: xbox.then_some(PadFamily::Xbox),
        save_keys: vec!["⌃".to_owned(), "G".to_owned()],
        open_keys: vec!["⌃".to_owned(), "A".to_owned()],
        close_button: false,
        has_map: true,
        items: if dialog == DialogId::Items {
            items(count)
        } else {
            Vec::new()
        },
        selected: (dialog == DialogId::Items).then_some(2),
        items_scroll: None,
        seed_spotlight,
        statistics: STATISTICS,
        files: files(),
        save_export: if viewport.tv {
            None
        } else {
            Platform::MacOs.save_export()
        },
        file_server: viewport.tv,
    };
    let sheet = dialog_view::build(&ctx, state, dialog, &extras).expect("a dialog sheet");
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test screen sizes"
    )]
    let (width, height) = (viewport.width as u32, viewport.height as u32);
    let window = IntRect::new(0, 0, width, height);
    let mut scene = Scene {
        width,
        height,
        parts: vec![
            Part {
                id: PartId(1),
                bounds: window,
                items: vec![under_the_dialog(window, over_the_hud)],
            },
            Part {
                id: PartId(200),
                bounds: window,
                items: sheet.items,
            },
        ],
    };
    if hologram {
        paint_dialog(&mut scene.parts[1].items, unit(&layout));
    } else {
        Skin::of(game).paint(&mut scene.parts[1..]);
    }
    focus_look::resolve(&mut scene.parts, ctx.focus_look);
    scene
}

fn text() -> Rc<Text> {
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(1.0);
    text
}

fn draw_picture(picture: &Picture, state: &Dialogs) -> Pixmap {
    let text = text();
    let scene = picture_scene(picture, state, &text);
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(1.0);
    renderer.set_text(Rc::clone(&text));
    set_textures(&mut renderer, state);
    if picture.dialog == DialogId::AppIcon {
        set_icon_textures(&mut renderer, &scene);
    }
    if picture.over_the_hud {
        renderer.set_texture(TextureId::Art, hud_picture());
    }
    renderer
        .render(&scene, &Damage::full(scene.width, scene.height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

fn set_icon_textures(renderer: &mut impl Renderer, scene: &Scene) {
    let versions = scene.parts.iter().flat_map(|part| &part.items);
    let versions = versions.filter_map(|item| match item {
        DrawItem::Image(image) => match image.texture {
            TextureId::Picture { version, .. } => Some((image.texture, version)),
            _ => None,
        },
        _ => None,
    });
    for (texture, version) in versions {
        let [side, lifted] = [version, version >> 32]
            .map(|sides| u32::try_from(sides & u64::from(u32::MAX)).expect("32 bits"));
        for icon in AppIcon::all() {
            let picture = IconPicture {
                icon,
                side,
                lifted: (lifted > 0).then_some(lifted),
            };
            if picture.texture() == texture {
                let pixels = da_ui_host::icon::texture(picture).expect("an icon");
                renderer.set_texture(texture, pixels);
            }
        }
    }
}

fn set_textures(renderer: &mut impl Renderer, state: &Dialogs) {
    renderer.set_texture(TextureId::Tiles, tiles());
    renderer.set_texture(TextureId::Holocron, common::holocron());
    for index in 0..state.saves().rows().len() {
        let Some(TextureId::Picture { id, .. }) = state.saves().texture(index) else {
            continue;
        };
        let picture = state.saves().picture(id).expect("the picture of a texture");
        let texture =
            Texture::new(picture.width, picture.height, picture.rgba).expect("a thumbnail size");
        renderer.set_texture(picture.texture, texture);
    }
}

/// With `DA_UI_SIDE_BY_SIDE=1`: the reference screenshot on the left, the Rust picture on the
/// right, into the internal folder `docs/ui-rework/reference/side-by-side/`.
fn side_by_side(name: &str, pixels: &Pixmap) {
    if !std::env::var("DA_UI_SIDE_BY_SIDE").is_ok_and(|value| value == "1") {
        return;
    }
    let docs: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "docs",
        "ui-rework",
        "reference",
    ]
    .iter()
    .collect();
    let left =
        Pixmap::load_png(docs.join("dialogs").join(format!("{name}.png"))).expect("the reference");
    let gap = 16;
    let size = IntSize::from_wh(
        left.width() + gap + pixels.width(),
        left.height().max(pixels.height()),
    )
    .expect("a size");
    let mut out = Pixmap::new(size.width(), size.height()).expect("a pixmap");
    out.fill(tiny_skia::Color::WHITE);
    out.draw_pixmap(
        0,
        0,
        left.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    #[expect(clippy::cast_possible_wrap, reason = "a screenshot width")]
    let x = (left.width() + gap) as i32;
    out.draw_pixmap(
        x,
        0,
        pixels.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    let folder = docs.join("side-by-side");
    std::fs::create_dir_all(&folder).expect("the folder");
    out.save_png(folder.join(format!("dialog-{name}.png")))
        .expect("the side-by-side picture");
}

fn check(dialog: DialogId, can_save: bool, name: &str) {
    let pixels = draw(dialog, can_save);
    check_golden(&format!("dialog-{name}-1440x900"), &pixels);
    side_by_side(&format!("{name}-1440x900"), &pixels);
}

#[test]
fn new_game() {
    check(DialogId::NewGame, true, "new-game");
}

#[test]
fn quit() {
    check(DialogId::Quit, true, "quit");
}

#[test]
fn replay_story() {
    check(DialogId::Replay, true, "replay");
}

#[test]
fn game_files() {
    check(DialogId::GameFiles, true, "game-files");
}

#[test]
fn save_game() {
    check(DialogId::SaveGame, true, "save-game");
}

#[test]
fn save_game_when_the_game_cannot_save() {
    let pixels = draw(DialogId::SaveGame, false);
    check_golden("dialog-cannot-save-1440x900", &pixels);
}

#[test]
fn open_game() {
    check(DialogId::OpenGame, true, "open-game");
}

#[test]
fn share_files() {
    check(DialogId::ShareFiles, true, "share-files");
}

/// The save picker on the TV, with Share files and the focus on the second save.
#[test]
fn open_game_on_tv() {
    let tv = Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        });
    let picture = Picture {
        viewport: tv,
        dialog: DialogId::OpenGame,
        can_save: true,
        count: 5,
        focus: dialog_view::save_list::row_id(1),
        xbox: true,
        over_the_hud: false,
        seed_spotlight: false,
        lifted: true,
        game: GameKind::Indy,
    };
    check_golden(
        "dialog-open-game-tv-1920x1080",
        &draw_picture(&picture, &dialogs(DialogId::OpenGame, true)),
    );
}

/// The choice of the app icon in both games. The iPad in portrait and the small phones have
/// other forms.
#[test]
fn the_choice_of_the_app_icon() {
    let [desktop, phone, low, tv] = load_game_windows();
    let small = ("small-phone", Viewport::new(320.0, 548.0, 1.0));
    let small_low = ("small-phone-on-its-side", Viewport::new(568.0, 320.0, 1.0));
    for (window, viewport) in [desktop, phone, low, tv, small, small_low] {
        for (game, name) in [(GameKind::Indy, "indy"), (GameKind::Yoda, "yoda")] {
            let picture = Picture {
                viewport,
                dialog: DialogId::AppIcon,
                can_save: true,
                count: 0,
                focus: icon_id(AppIcon::from_name("yoda-stars").expect("an icon")),
                xbox: viewport.tv,
                over_the_hud: false,
                seed_spotlight: false,
                lifted: viewport.tv,
                game,
            };
            check_golden(
                &format!("dialog-app-icon-{name}-{window}"),
                &draw_picture(&picture, &dialogs(DialogId::AppIcon, true)),
            );
        }
    }
}

/// Share files of iOS and its large QR code on a phone, a phone on its side and an iPad.
#[test]
fn share_the_link() {
    check_share_link("");
}

#[test]
fn share_the_link_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    check_share_link("-es");
}

fn check_share_link(suffix: &str) {
    for (dialog, name) in [
        (DialogId::ShareFiles, "share-link"),
        (DialogId::ShareCode, "share-code"),
    ] {
        let mut state = dialogs(dialog, true);
        state.set_share_form(ShareForm::Link);
        let windows = load_game_windows();
        for (window, viewport) in windows.into_iter().filter(|(_, viewport)| !viewport.tv) {
            let picture = Picture {
                viewport,
                dialog,
                can_save: true,
                count: 0,
                focus: dialog_view::widget_id::CONTINUE,
                xbox: false,
                over_the_hud: false,
                seed_spotlight: false,
                lifted: false,
                game: GameKind::Indy,
            };
            check_golden(
                &format!("dialog-{name}-{window}{suffix}"),
                &draw_picture(&picture, &state),
            );
        }
    }
}

/// Share files on the TV, in Spanish (its texts are longer): the whole sheet fits in the
/// safe area of 1080p.
#[test]
fn share_files_on_tv() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let tv = Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        });
    let picture = Picture {
        viewport: tv,
        dialog: DialogId::ShareFiles,
        can_save: true,
        count: 0,
        focus: dialog_view::widget_id::CLOSE,
        xbox: true,
        over_the_hud: false,
        seed_spotlight: false,
        lifted: true,
        game: GameKind::Indy,
    };
    check_golden(
        "dialog-share-files-tv-1920x1080",
        &draw_picture(&picture, &dialogs(DialogId::ShareFiles, true)),
    );
}

#[test]
fn no_journal() {
    check(DialogId::NoJournal, true, "no-journal");
}

#[test]
fn story_complete() {
    check(DialogId::StoryComplete, true, "story-complete");
}

#[test]
fn game_over() {
    check(DialogId::GameOver, true, "game-over");
}

#[test]
fn game_message() {
    check(DialogId::GameMessage, true, "game-message");
}

#[test]
fn pause_menu() {
    check(DialogId::Pause, true, "pause");
}

#[test]
fn pause_menu_items() {
    check(DialogId::Items, true, "pause-items");
}

/// A long Items list: it scrolls to keep the focused row in view, with the fade and the
/// scroll bar.
#[test]
fn pause_menu_items_scroll() {
    let focus = WidgetId(widget_id::ITEM_FIRST.0 + 16);
    check_golden(
        "dialog-pause-items-many-1440x900",
        &draw_items(DialogId::Items, true, 24, focus),
    );
}

/// tvOS: the dialogs use the scale of the sidebar (answer D7).
#[test]
fn pause_menu_on_tv() {
    let tv = Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        });
    check_golden(
        "dialog-pause-tv-1920x1080",
        &draw_on(
            tv,
            DialogId::Pause,
            true,
            5,
            widget_id::CONTINUE,
            false,
            false,
        ),
    );
}

/// tvOS with the Siri Remote: the focused row lifts, its letters stay sharp, and the light of
/// the thumb stays under them (decision 74).
#[test]
fn pause_menu_on_tv_with_the_focus_look() {
    let tv = Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        });
    let picture = Picture {
        viewport: tv,
        dialog: DialogId::Pause,
        can_save: true,
        count: 5,
        focus: widget_id::PAUSE_JOURNAL,
        xbox: true,
        over_the_hud: false,
        seed_spotlight: false,
        lifted: true,
        game: GameKind::Indy,
    };
    check_golden(
        "dialog-pause-tv-lifted-1920x1080",
        &draw_picture(&picture, &dialogs(DialogId::Pause, true)),
    );
}

fn tv() -> Viewport {
    Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        })
}

/// New game where one column does not fit: two columns on the TV, and two columns with the
/// world sizes in one row on a phone in landscape.
#[test]
fn new_game_in_two_columns_on_short_screens() {
    let phone = Viewport::new(956.0, 330.0, 1.0);
    for (viewport, name) in [(tv(), "tv-1920x1080"), (phone, "956x330")] {
        check_golden(
            &format!("dialog-new-game-{name}"),
            &draw_on(
                viewport,
                DialogId::NewGame,
                true,
                5,
                widget_id::CONTINUE,
                true,
                false,
            ),
        );
    }
}

/// New game with the files of both games: the cards where they fit, else the switch. The
/// window has the look of the picked game, and its form does not change with the game.
#[test]
fn new_game_with_two_games() {
    let phone = Viewport::new(440.0, 956.0, 1.0);
    let small_phone = Viewport::new(375.0, 667.0, 1.0);
    let phone_on_its_side = Viewport::new(844.0, 390.0, 1.0);
    let cases = [
        ("1440x900", Viewport::new(1440.0, 900.0, 1.0)),
        ("tv", tv()),
        ("phone", phone),
        ("small-phone", small_phone),
        ("phone-on-its-side", phone_on_its_side),
    ];
    check_two_games(&cases);
}

/// The narrowest phone in Spanish: the names of the statistics stay whole.
#[test]
fn game_over_on_the_narrowest_phone_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let pixels = draw_on(
        Viewport::new(320.0, 568.0, 1.0),
        DialogId::GameOver,
        true,
        5,
        widget_id::CONTINUE,
        false,
        false,
    );
    check_golden("dialog-game-over-narrow-phone-es", &pixels);
}

/// The small forms of New game in Spanish: its texts are longer.
#[test]
fn new_game_with_two_games_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    check_two_games(&[
        ("phone-es", Viewport::new(390.0, 844.0, 1.0)),
        ("small-phone-es", Viewport::new(375.0, 667.0, 1.0)),
        ("phone-on-its-side-es", Viewport::new(844.0, 390.0, 1.0)),
    ]);
}

fn check_two_games(cases: &[(&str, Viewport)]) {
    for &(name, viewport) in cases {
        for picked in [GameKind::Indy, GameKind::Yoda] {
            let mut state = dialogs(DialogId::NewGame, true);
            state.set_both_games(true);
            state.set_last_played("Last played Dec 27".to_owned());
            let mut core = FakeCore::default();
            let mut stack = ScreenStack::new();
            let _ = state.open(&mut core, &mut stack, DialogId::NewGame, Duration::ZERO);
            state.set_seed_text("0003772472");
            state.press(
                &mut core,
                &mut stack,
                DialogButton::Game(picked),
                Duration::ZERO,
            );
            let picture = Picture {
                viewport,
                dialog: DialogId::NewGame,
                can_save: true,
                count: 5,
                focus: widget_id::CONTINUE,
                xbox: viewport.tv,
                over_the_hud: false,
                seed_spotlight: false,
                lifted: false,
                game: GameKind::Indy,
            };
            let game = if picked == GameKind::Indy {
                "indy"
            } else {
                "yoda"
            };
            check_golden(
                &format!("dialog-new-game-two-{name}-{game}"),
                &draw_picture(&picture, &state),
            );
        }
    }
}

/// Load game with saves of both games: `both_files` when the files of Yoda Stories are there,
/// `hidden` with its saves not shown yet.
fn load_game(both_files: bool, hidden: bool, tab: GameKind) -> Dialogs {
    let mut state = Dialogs::new();
    let mut core = FakeCore::default();
    let mut stack = ScreenStack::new();
    let time = Duration::ZERO;
    state.set_game_in_play(GameKind::Indy);
    state.set_both_games(both_files);
    let mut files = saves();
    files.truncate(2);
    "Desktop Adventures autosave 2026-12-22 21.10.33.WLD".clone_into(&mut files[0].name);
    let mut yoda = saves();
    yoda.truncate(2);
    for (file, name) in yoda.iter_mut().zip([
        "Yoda Stories autosave 2026-12-21 20.05.10.WLD",
        "SAVE0009.WLD",
    ]) {
        name.clone_into(&mut file.name);
        file.bytes = b"YODASAV44".to_vec();
        file.modified_ms -= 90_000_000;
    }
    files.extend(yoda);
    state.saves_mut().set(files, 60);
    let _ = state.open(&mut core, &mut stack, DialogId::OpenGame, time);
    if !hidden && !both_files {
        state.press(&mut core, &mut stack, DialogButton::UnusableSaves, time);
    }
    for index in 0..state.saves().rows().len() {
        let summary = WorldSummary {
            world_size: Some(if index == 0 { 2 } else { 3 }),
            puzzles: 12,
            solved: 7,
        };
        state.saves_mut().read(index, Some(&summary), None);
    }
    if !hidden {
        state.press(&mut core, &mut stack, DialogButton::Game(tab), time);
    }
    state
}

fn check_load_game(name: &str, viewport: Viewport, state: &Dialogs) {
    let picture = Picture {
        viewport,
        dialog: DialogId::OpenGame,
        can_save: true,
        count: 5,
        focus: da_ui_model::screens::dialog_view::save_list::row_id(0),
        xbox: viewport.tv,
        over_the_hud: false,
        seed_spotlight: false,
        lifted: viewport.tv,
        game: GameKind::Indy,
    };
    check_golden(
        &format!("dialog-open-game-{name}"),
        &draw_picture(&picture, state),
    );
}

/// The tabs show with saves of both games, and the window has the colors of the game of its tab.
/// Saves of a game with no files show only with the switch on.
#[test]
fn open_game_with_the_saves_of_two_games() {
    for (name, viewport) in load_game_windows() {
        for (kind, both_files, hidden, tab) in [
            ("tabs-indy", true, false, GameKind::Indy),
            ("tabs-yoda", true, false, GameKind::Yoda),
            ("hidden", false, true, GameKind::Indy),
            ("no-files", false, false, GameKind::Yoda),
        ] {
            let state = load_game(both_files, hidden, tab);
            check_load_game(&format!("{kind}-{name}"), viewport, &state);
        }
    }
}

#[test]
fn open_game_with_the_saves_of_two_games_in_spanish() {
    da_i18n::set_current(da_i18n::Language::Spanish);
    let state = load_game(false, false, GameKind::Yoda);
    for (name, viewport) in load_game_windows() {
        check_load_game(&format!("no-files-{name}-es"), viewport, &state);
    }
    let small = Viewport::new(320.0, 568.0, 1.0);
    let state = load_game(true, false, GameKind::Indy);
    check_load_game("tabs-indy-small-phone-es", small, &state);
}

fn load_game_windows() -> [(&'static str, Viewport); 4] {
    [
        ("desktop", Viewport::new(1440.0, 900.0, 1.0)),
        ("phone", Viewport::new(402.0, 796.0, 1.0)),
        ("phone-on-its-side", Viewport::new(844.0, 390.0, 1.0)),
        ("tv", tv()),
    ]
}

/// The seed field with the focus: a dark layer covers the dialog, and the legend, the
/// field and the digit pad show over it. The pad is under the field on a wide window, and
/// at the bottom of a narrow one; the gamepad picture has the focus on a key, and a
/// complete field turns Done on. A seed over the largest one shows red.
#[test]
fn the_seed_field_in_the_spotlight_with_its_pad() {
    let wide = Viewport::new(1440.0, 900.0, 1.0);
    let phone = Viewport::new(440.0, 796.0, 1.0);
    let cases = [
        ("desktop-keyboard", wide, "038190", None, false),
        (
            "desktop-pad",
            wide,
            "0381",
            Some(SeedPad { focus: None }),
            false,
        ),
        (
            "desktop-gamepad-full",
            wide,
            "0381904275",
            Some(SeedPad {
                focus: Some(SeedKey::Done),
            }),
            true,
        ),
        (
            "phone-pad",
            phone,
            "038190",
            Some(SeedPad { focus: None }),
            false,
        ),
        (
            "phone-too-large",
            phone,
            "9999999999",
            Some(SeedPad { focus: None }),
            false,
        ),
    ];
    for (name, viewport, digits, pad, xbox) in cases {
        let mut state = dialogs(DialogId::NewGame, true);
        state.set_seed_text(digits);
        if let Some(pad) = pad {
            state.open_seed_pad(pad.focus.is_some());
            if let Some(key) = pad.focus {
                for _ in 0..4 {
                    state.move_seed_pad(da_ui_model::hit::FocusDirection::Down);
                    state.move_seed_pad(da_ui_model::hit::FocusDirection::Right);
                }
                assert_eq!(state.seed_pad().and_then(|pad| pad.focus), Some(key));
            }
        }
        let picture = Picture {
            viewport,
            dialog: DialogId::NewGame,
            can_save: true,
            count: 5,
            focus: widget_id::SEED,
            xbox,
            over_the_hud: false,
            seed_spotlight: true,
            lifted: false,
            game: GameKind::Indy,
        };
        check_golden(
            &format!("dialog-new-game-seed-{name}"),
            &draw_picture(&picture, &state),
        );
    }
}

/// Task T1: the game under a dialog blurs, and a dark layer covers it. The HUD golden
/// picture stands for the game.
#[test]
fn a_dialog_blurs_the_game_under_it() {
    check_golden(
        "dialog-pause-over-the-hud-1440x900",
        &draw_on(
            Viewport::new(1440.0, 900.0, 1.0),
            DialogId::Pause,
            true,
            5,
            widget_id::CONTINUE,
            false,
            true,
        ),
    );
}

/// The dialogs of *Yoda Stories* are holograms above a holocron, over the blurred game; a warning
/// is red. In a low window there is no room for the holocron.
#[test]
fn the_dialogs_of_yoda_stories_are_holograms() {
    let desktop = Viewport::new(1440.0, 900.0, 1.0);
    let low = Viewport::new(1000.0, 620.0, 1.0);
    let phone = Viewport::new(390.0, 844.0, 1.0);
    let wide_phone = Viewport::new(844.0, 390.0, 1.0);
    let resume = widget_id::CONTINUE;
    let cases = [
        ("pause", desktop, DialogId::Pause, resume),
        ("items", desktop, DialogId::Items, resume),
        ("quit", desktop, DialogId::Quit, resume),
        ("quit-low", low, DialogId::Quit, resume),
        ("save-game-low", low, DialogId::SaveGame, resume),
        ("save-game", desktop, DialogId::SaveGame, resume),
        ("game-files", desktop, DialogId::GameFiles, resume),
        ("game-over", desktop, DialogId::GameOver, resume),
        ("story-complete", desktop, DialogId::StoryComplete, resume),
        ("new-game-phone", phone, DialogId::NewGame, resume),
        ("save-game-phone", phone, DialogId::SaveGame, resume),
        ("items-phone", phone, DialogId::Items, resume),
        (
            "story-complete-phone",
            phone,
            DialogId::StoryComplete,
            resume,
        ),
        ("new-game-wide-phone", wide_phone, DialogId::NewGame, resume),
        ("pause-tv", tv(), DialogId::Pause, widget_id::PAUSE_JOURNAL),
        ("quit-tv", tv(), DialogId::Quit, resume),
        (
            "share-files-tv",
            tv(),
            DialogId::ShareFiles,
            widget_id::CLOSE,
        ),
    ];
    for (name, viewport, dialog, focus) in cases {
        check_yoda(name, viewport, dialog, focus, &dialogs(dialog, true));
    }
    let state = load_game(true, false, GameKind::Yoda);
    check_yoda("delete-save", desktop, DialogId::DeleteSave, resume, &state);
    check_yoda(
        "delete-save-phone",
        phone,
        DialogId::DeleteSave,
        resume,
        &state,
    );
    check_yoda(
        "open-game-focus-delete-phone",
        phone,
        DialogId::OpenGame,
        widget_id::SAVE_DELETE,
        &state,
    );
    for (name, viewport) in [("desktop", desktop), ("phone", phone), ("tv", tv())] {
        check_yoda(
            &format!("open-game-focus-tab-{name}"),
            viewport,
            DialogId::OpenGame,
            widget_id::GAME_YODA,
            &state,
        );
    }
}

fn check_yoda(name: &str, viewport: Viewport, dialog: DialogId, focus: WidgetId, state: &Dialogs) {
    let picture = Picture {
        viewport,
        dialog,
        can_save: true,
        count: 5,
        focus,
        xbox: viewport.tv,
        over_the_hud: name == "pause",
        seed_spotlight: false,
        lifted: viewport.tv,
        game: GameKind::Yoda,
    };
    check_golden(
        &format!("dialog-yoda-{name}"),
        &draw_picture(&picture, state),
    );
}

/// The golden picture of the HUD at 1440 × 900, as a texture.
fn hud_picture() -> Texture {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "golden",
        "hud-1440x900.png",
    ]
    .iter()
    .collect();
    let picture = Pixmap::load_png(&path).expect("the HUD golden picture loads");
    Texture::new(picture.width(), picture.height(), picture.data().to_vec())
        .expect("a valid texture")
}

/// Answer D3 with a gamepad: Cancel shows B, the second button of Game over shows X.
#[test]
fn gamepad_prompts_on_the_buttons() {
    let viewport = Viewport::new(1440.0, 900.0, 1.0);
    for (dialog, name) in [
        (DialogId::SaveGame, "save"),
        (DialogId::GameOver, "game-over"),
    ] {
        check_golden(
            &format!("dialog-{name}-xbox-1440x900"),
            &draw_on(viewport, dialog, true, 5, widget_id::CONTINUE, true, false),
        );
    }
}

const EDGE_PIXELS: usize = 16;

/// While the focus moves in a dialog of the Apple TV, the GPU draws only the area of the
/// changed controls: each frame has the pixels of a whole draw, also after the first one, a kept
/// picture of the dialog. As in `remote_menus.rs`, a kept picture rounds a color by up to 2, and
/// [`EDGE_PIXELS`] can differ more.
#[test]
fn a_move_of_the_focus_leaves_no_old_pixels() {
    use dialog_view::save_list::row_id;
    let text = text();
    let gpu = || {
        let Headless { device, queue, .. } =
            pollster::block_on(headless()).expect("the adapter gives a device")?;
        let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
        gpu.set_device_pixel_ratio(1.0);
        gpu.set_text(Rc::clone(&text));
        Some(gpu)
    };
    let (Some(mut kept), Some(mut whole)) = (gpu(), gpu()) else {
        println!("no wgpu adapter: GPU compare skipped");
        return;
    };
    let mut key = 0;
    let new_game = [
        widget_id::CONTINUE,
        widget_id::SEED,
        widget_id::WORLD_SIZE_FIRST,
        widget_id::CLOSE,
        widget_id::CONTINUE,
    ];
    let rows = [
        row_id(0),
        row_id(1),
        widget_id::CONTINUE,
        widget_id::CLOSE,
        row_id(1),
    ];
    for (dialog, moves) in [
        (DialogId::NewGame, new_game),
        (DialogId::OpenGame, rows),
        (DialogId::SaveGame, rows),
    ] {
        for game in [GameKind::Yoda, GameKind::Indy] {
            let state = dialogs(dialog, true);
            set_textures(&mut kept, &state);
            set_textures(&mut whole, &state);
            key += 1;
            let mut last: Option<Scene> = None;
            for (step, focus) in moves.into_iter().enumerate() {
                let picture = Picture {
                    viewport: tv(),
                    dialog,
                    can_save: true,
                    count: 5,
                    focus,
                    xbox: true,
                    over_the_hud: false,
                    seed_spotlight: false,
                    lifted: true,
                    game,
                };
                let mut scene = picture_scene(&picture, &state, &text);
                split_blur(&mut scene);
                if step == 0 {
                    keep_picture(&mut scene.parts[2].items, CacheKey(key));
                }
                let full = Damage::full(scene.width, scene.height);
                let damage = last
                    .as_ref()
                    .map_or_else(|| full.clone(), |last| scene.damage_since(last));
                kept.render(&scene, &damage).expect("a frame");
                whole
                    .render(&Scene::new(8, 8), &Damage::full(8, 8))
                    .expect("an empty frame");
                whole.render(&scene, &full).expect("a whole frame");
                let (got, want) = (kept.read_pixels().unwrap(), whole.read_pixels().unwrap());
                let other = got
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(want.as_chunks::<4>().0)
                    .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 2))
                    .count();
                assert!(
                    other <= EDGE_PIXELS,
                    "{dialog:?} {game:?} step {step}: {other} pixels differ"
                );
                last = Some(scene);
            }
        }
    }
}

/// Puts the blur under the dialog in a part of its own, as `Ui` does.
fn split_blur(scene: &mut Scene) {
    let dialog = &mut scene.parts[1];
    let after = dialog
        .items
        .iter()
        .position(|item| matches!(item, DrawItem::Backdrop(_)))
        .expect("the blur of the game under the dialog")
        + 1;
    let blur = Part {
        id: PartId(10_000),
        bounds: dialog.bounds,
        items: dialog.items.drain(..after).collect(),
    };
    scene.parts.insert(1, blur);
}

/// Puts `items` in a layer that the renderer keeps.
fn keep_picture(items: &mut Vec<DrawItem>, key: CacheKey) {
    items.insert(
        0,
        DrawItem::PushLayer(Layer {
            opacity: u8::MAX,
            filter: None,
            cache: Some(key),
            transform: None,
            fade: None,
        }),
    );
    items.push(DrawItem::PopLayer);
}
