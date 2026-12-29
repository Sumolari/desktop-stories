use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{Changes, FileServer, Folders, GameFolder, GameStatus, Page};

fn root(test: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("da-file-server-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// One test server at a time: each server takes the fixed port when it is free, so a
/// server of another test took the port that a stopped server gave back.
static TURN: Mutex<()> = Mutex::new(());

/// A server on the loopback address; game files are good when they start with "GOOD". The
/// guard is the turn of the test: keep it to the end of the test.
fn server(test: &str) -> (FileServer, PathBuf, MutexGuard<'static, ()>) {
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let root = root(test);
    let folders = Folders {
        saves: root.join("Saves"),
        thumbnails: root.join("Thumbnails"),
        games: {
            let root = root.clone();
            Arc::new(move || {
                vec![
                    GameFolder {
                        id: "indy",
                        folder: root.join("Indy"),
                        bundled: Some(root.join("Bundled")),
                        playing: true,
                    },
                    GameFolder {
                        id: "yoda",
                        folder: root.join("Yoda"),
                        bundled: None,
                        playing: false,
                    },
                ]
            })
        },
        status: |_, names| GameStatus {
            data: names.iter().find(|name| name.contains(".da")).cloned(),
            ..GameStatus::default()
        },
        check: Arc::new(|name: &str, bytes: &[u8]| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension == "daw")
                .then(|| bytes.starts_with(b"GOOD"))
        }),
        game_of_file: |name| (name == "yoda.daw").then_some("yoda"),
        game_of_save: |bytes| bytes.starts_with(b"WORLD").then_some("indy"),
    };
    std::fs::create_dir_all(&folders.saves).expect("a folder");
    let page = Page {
        lang: "en".to_owned(),
        texts: vec![("title".to_owned(), "Files <of> the game".to_owned())],
        colors: vec![("page", "#15161a".to_owned())],
        assets: vec![("text.ttf", b"FONT")],
        ..Page::default()
    };
    let server =
        FileServer::start_at(IpAddr::V4(Ipv4Addr::LOCALHOST), folders, page).expect("a server");
    (server, root, turn)
}

/// The status and the body of a request to `server`.
fn ask(
    server: &FileServer,
    method: &str,
    path: &str,
    code: Option<&str>,
    body: &[u8],
) -> (u16, Vec<u8>) {
    let address = server.url().trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).expect("a connection");
    let code = code.map_or_else(String::new, |code| format!("X-Code: {code}\r\n"));
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\n{code}Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).expect("the head");
    stream.write_all(body).expect("the body");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("an answer");
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a head");
    let status = std::str::from_utf8(&answer[9..12])
        .expect("text")
        .parse()
        .expect("a status");
    (status, answer[split + 4..].to_vec())
}

#[test]
fn the_page_shows_with_no_code_and_its_texts_are_escaped() {
    let (server, _, _turn) = server("page");
    let (status, body) = ask(&server, "GET", "/", None, b"");
    assert_eq!(status, 200);
    let page = String::from_utf8(body).expect("text");
    assert!(page.contains("<title>Files &lt;of&gt; the game</title>"));
    assert!(page.contains(r#""title":"Files \u003cof> the game""#));
    assert!(!page.contains("{{"));
    assert!(page.contains("--page: #15161a;"));
    assert_eq!(
        ask(&server, "GET", "/assets/text.ttf", None, b"").1,
        b"FONT"
    );
    assert_eq!(ask(&server, "GET", "/assets/other.ttf", None, b"").0, 404);
}

#[test]
fn the_api_needs_the_code() {
    let (server, _, _turn) = server("code");
    assert_eq!(ask(&server, "GET", "/api/files", None, b"").0, 403);
    assert_eq!(
        ask(&server, "GET", "/api/files", Some("000000x"), b"").0,
        403
    );
    let code = server.code().to_owned();
    assert_eq!(code.len(), 6);
    assert_eq!(
        ask(
            &server,
            "GET",
            &format!("/api/files?code={code}"),
            None,
            b""
        )
        .0,
        200
    );
    assert!(server.link().ends_with(&format!("/?code={code}")));
}

#[test]
fn saves_go_in_come_out_and_go_away() {
    let (server, root, _turn) = server("saves");
    let code = server.code().to_owned();
    let code = Some(code.as_str());
    assert_eq!(server.take_changes(), Changes::default());
    let (status, _) = ask(
        &server,
        "PUT",
        "/api/saves/Mi%20partida.wld",
        code,
        b"WORLD",
    );
    assert_eq!(status, 200);
    assert_eq!(
        std::fs::read(root.join("Saves/Mi partida.wld")).expect("the save"),
        b"WORLD"
    );
    assert_eq!(
        server.take_changes(),
        Changes {
            saves: true,
            game_files: false
        }
    );
    let (_, list) = ask(&server, "GET", "/api/files", code, b"");
    let list = String::from_utf8(list).expect("json");
    assert!(list.contains(r#""name":"Mi partida.wld","size":5"#));
    assert!(
        list.contains(r#""readOnly":false,"game":"indy"}"#),
        "{list}"
    );
    assert_eq!(
        ask(&server, "GET", "/api/saves/Mi%20partida.wld", code, b"").1,
        b"WORLD"
    );
    assert_eq!(
        ask(&server, "PUT", "/api/saves/..%2Fx.wld", code, b"x").0,
        422
    );
    assert_eq!(
        ask(&server, "PUT", "/api/saves/notes.txt", code, b"x").0,
        422
    );
    assert_eq!(
        ask(&server, "DELETE", "/api/saves/Mi%20partida.wld", code, b"").0,
        200
    );
    assert!(!root.join("Saves/Mi partida.wld").exists());
    assert_eq!(
        ask(&server, "GET", "/api/saves/Mi%20partida.wld", code, b"").0,
        404
    );
}

#[test]
fn a_game_file_goes_in_only_when_the_game_can_read_it() {
    let (server, root, _turn) = server("game");
    let code = server.code().to_owned();
    let code = Some(code.as_str());
    assert_eq!(
        ask(&server, "PUT", "/api/game/indy/DESKTOP.DAW", code, b"BAD").0,
        422
    );
    assert_eq!(
        ask(&server, "PUT", "/api/game/indy/readme.txt", code, b"GOOD").0,
        422
    );
    assert!(!root.join("Indy/desktop.daw").exists());
    assert_eq!(server.take_changes(), Changes::default());
    assert_eq!(
        ask(
            &server,
            "PUT",
            "/api/game/indy/DESKTOP.DAW",
            code,
            b"GOOD data"
        )
        .0,
        200
    );
    assert_eq!(
        std::fs::read(root.join("Indy/desktop.daw")).expect("lowercase name"),
        b"GOOD data"
    );
    assert_eq!(
        server.take_changes(),
        Changes {
            saves: false,
            game_files: true
        }
    );
    assert_eq!(
        ask(&server, "DELETE", "/api/game/indy/desktop.daw", code, b"").0,
        200
    );
}

#[test]
fn each_game_keeps_its_own_files() {
    let (server, root, _turn) = server("games");
    let code = server.code().to_owned();
    let put = |path: &str| {
        let path = format!("/api/game/{path}");
        ask(&server, "PUT", &path, Some(&code), b"GOOD").0
    };
    assert_eq!(put("indy/a.daw"), 200);
    assert_eq!(put("yoda/a.daw"), 200);
    assert_eq!(put("indy/YODA.DAW"), 200);
    assert_eq!(put("other/a.daw"), 404);
    assert_eq!(put("a.daw"), 404);
    assert!(root.join("Indy/a.daw").exists() && root.join("Yoda/a.daw").exists());
    assert!(
        root.join("Yoda/yoda.daw").exists(),
        "the name tells its game"
    );
    assert!(!root.join("Indy/yoda.daw").exists());
    let (_, list) = ask(&server, "GET", "/api/files", Some(&code), b"");
    let list = String::from_utf8(list).expect("json");
    assert!(
        list.contains(r#"{"id":"indy","playing":true,"ready":false,"data":"a.daw","program":null"#)
    );
}

#[test]
fn the_game_files_inside_the_app_can_be_downloaded_but_not_deleted() {
    let (server, root, _turn) = server("bundled");
    let code = server.code().to_owned();
    let code = Some(code.as_str());
    std::fs::create_dir_all(root.join("Bundled")).expect("a folder");
    std::fs::write(root.join("Bundled/DESKTOP.DA_"), b"inside").expect("a file");
    let (_, list) = ask(&server, "GET", "/api/files", code, b"");
    assert!(
        String::from_utf8(list)
            .expect("json")
            .contains(r#""name":"desktop.da_","size":6"#)
    );
    assert_eq!(
        ask(&server, "GET", "/api/game/indy/desktop.da_", code, b"").1,
        b"inside"
    );
    assert_eq!(
        ask(&server, "DELETE", "/api/game/indy/desktop.da_", code, b"").0,
        404
    );
    assert!(root.join("Bundled/DESKTOP.DA_").exists());
    std::fs::create_dir_all(root.join("Indy")).expect("a folder");
    std::fs::write(root.join("Indy/desktop.da_"), b"given").expect("a file");
    let (_, list) = ask(&server, "GET", "/api/files", code, b"");
    let list = String::from_utf8(list).expect("json");
    assert_eq!(list.matches(r#""name":"desktop.da_""#).count(), 1);
    assert!(list.contains(r#""readOnly":false"#));
    assert_eq!(
        ask(&server, "GET", "/api/game/indy/desktop.da_", code, b"").1,
        b"given"
    );
}

#[test]
fn a_stopped_server_answers_no_more() {
    let (mut server, _, _turn) = server("stop");
    let address = server.url().trim_start_matches("http://").to_owned();
    server.stop();
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn a_url_decodes_its_escapes() {
    assert_eq!(super::http::decode("a%20b+c%2F%zz%"), "a b c/%zz%");
}
