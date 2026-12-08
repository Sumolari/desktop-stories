//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_formats::ne::{self, Id};
use da_formats::{help, szdd};

fn program() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary/deskadv.ex_");
    let packed = std::fs::read(path).expect("original game file");
    szdd::expand_if_packed(&packed)
        .expect("expanded program")
        .into_owned()
}

/// The world commands of the File menu and the texts that their handlers show.
#[test]
#[ignore = "needs the original game files"]
fn the_menu_and_the_strings_of_the_world_commands() {
    let program = program();
    let resources = ne::resources(&program).unwrap();
    let menu = resources
        .iter()
        .find(|resource| resource.kind == Id::Number(ne::MENU))
        .map(|resource| ne::menu(resource.data).unwrap())
        .unwrap();
    let file: Vec<_> = menu[0]
        .items
        .iter()
        .filter_map(|item| Some((item.command?, item.text.as_str())))
        .collect();
    assert_eq!(
        file[..4],
        [
            (0x8008, "&Nuevo Mundo\tCtrl+N"),
            (0x800B, "&Repetir Historia\tCtrl+R"),
            (0x800A, "&Abrir Mundo\tCtrl+A"),
            (0xE103, "&Guardar Mundo\tCtrl+G"),
        ]
    );
    let strings = ne::strings(&resources).unwrap();
    assert_eq!(strings[&0xE005], "Generando el Mundo del Juego...");
    assert!(strings[&0xE009].ends_with("¿Quieres repetirlo?"));
    assert!(strings[&0xE01C].starts_with("Lo siento, no hay historias grabadas"));
}

#[test]
#[ignore = "needs the original game files"]
fn the_world_control_dialog() {
    let program = program();
    let resources = ne::resources(&program).unwrap();
    let dialog = resources
        .iter()
        .find(|resource| resource.kind == Id::Number(ne::DIALOG) && resource.id == Id::Number(218))
        .map(|resource| ne::dialog(resource.data).unwrap())
        .unwrap();
    assert_eq!(dialog.caption, "Control del Mundo");
    let texts: Vec<_> = dialog
        .controls
        .iter()
        .filter_map(|control| match &control.text {
            Id::Name(text) if !text.is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Aceptar",
            "Cancelar",
            "Más pequeño",
            "Más grande",
            "Crear el SIGUIENTE Mundo..."
        ]
    );
}

/// The arrow icons of the main window (`seg4:0x9C32`): pairs of an unlit and a lit arrow
/// for down, left, up and right.
#[test]
#[ignore = "needs the original game files"]
fn the_arrow_icons() {
    use da_formats::icon::{IconPixel, icons};
    use da_formats::palette::Rgb;
    let icons = icons(&ne::resources(&program()).unwrap()).unwrap();
    let green = Rgb { r: 0, g: 255, b: 0 };
    let black = Rgb { r: 0, g: 0, b: 0 };
    for id in 196..=203 {
        let icon = &icons[&id];
        assert_eq!((icon.width, icon.height), (32, 32));
        assert!(
            icon.pixels
                .iter()
                .all(|pixel| !matches!(pixel, IconPixel::Screen(color) if *color != black)),
            "masked pixels keep the screen"
        );
        let lit = icon.pixels.contains(&IconPixel::Color(green));
        assert_eq!(lit, id % 2 == 1, "icon {id}");
    }
}

/// Dialog 100, the box of "Acerca de" (Ctrl+C).
#[test]
#[ignore = "needs the original game files"]
fn the_about_dialog() {
    let program = program();
    let dialogs = ne::dialogs(&ne::resources(&program).unwrap()).unwrap();
    let dialog = &dialogs[&100];
    assert_eq!(dialog.caption, "Sobre las Aventuras de Despacho");
    let texts: Vec<_> = dialog
        .controls
        .iter()
        .filter_map(|control| match &control.text {
            Id::Name(text) if !text.is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Indiana Jones y sus Aventuras de Despacho",
            "© 1996 LucasArts Entertainment Company",
            "Aceptar",
            "El Equipo de las Aventuras de Despacho\n\n Hal Barwood    Wayne Cline  \nMark Crowley   Reed Derleth\nPaul LeFevre   Tom Payne   ",
            "Versión 1.00",
        ]
    );
    assert_eq!(dialog.controls[0].text, Id::Number(101), "the icon");
}

/// The help of "Cómo Jugar" (F1): the first topic is the contents, and each of its links
/// goes to a topic.
#[test]
#[ignore = "needs the original game files"]
fn the_help_file() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary/deskadv.hl_");
    let packed = std::fs::read(path).expect("original help file");
    let help = help::read(&szdd::expand_if_packed(&packed).unwrap()).unwrap();
    assert_eq!(help.title, "Guia de Indy's Desktop Adventures");
    assert_eq!(help.topics.len(), 34);
    assert_eq!(help.topics[0].title, "Help Contents");
    assert_eq!(
        help.pictures.keys().copied().collect::<Vec<_>>(),
        (0..16).collect::<Vec<_>>()
    );
    assert!(
        help.pictures
            .values()
            .all(|picture| picture.pixels.len() == picture.width * picture.height)
    );
    let links: Vec<_> = help.topics[0]
        .paragraphs
        .iter()
        .flatten()
        .filter_map(|span| match span {
            help::Span::Link {
                text,
                topic,
                popup: false,
            } => Some((text.as_str(), topic.unwrap())),
            _ => None,
        })
        .collect();
    assert_eq!(links.len(), 10);
    for (text, topic) in links {
        assert_eq!(
            help.topics[topic].title, text,
            "a link goes to the topic of its text"
        );
    }
    assert_eq!(
        help.topics[20].paragraphs[1],
        [help::Span::Text(
            "Cómo Jugar - activa esta guía.".to_owned()
        )]
    );
}
