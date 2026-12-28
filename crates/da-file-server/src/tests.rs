use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{Changes, FileServer, Folders, PageTexts};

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
        game: root.join("GameFiles"),
        bundled_game: Some(root.join("Bundled")),
        check: Arc::new(|name: &str, bytes: &[u8]| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension == "daw")
                .then(|| bytes.starts_with(b"GOOD"))
        }),
        replaced: |name| match name {
            "new.daw" => vec!["old.daw".to_owned()],
            _ => Vec::new(),
        },
    };
    std::fs::create_dir_all(&folders.saves).expect("a folder");
    let texts = PageTexts {
        lang: "en".to_owned(),
        texts: vec![("title".to_owned(), "Files <of> the game".to_owned())],
    };
    let server =
        FileServer::start_at(IpAddr::V4(Ipv4Addr::LOCALHOST), folders, texts).expect("a server");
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
    assert!(
        String::from_utf8(list)
            .expect("json")
            .contains(r#""name":"Mi partida.wld","size":5"#)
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
        ask(&server, "PUT", "/api/game/DESKTOP.DAW", code, b"BAD").0,
        422
    );
    assert_eq!(
        ask(&server, "PUT", "/api/game/readme.txt", code, b"GOOD").0,
        422
    );
    assert!(!root.join("GameFiles/desktop.daw").exists());
    assert_eq!(server.take_changes(), Changes::default());
    assert_eq!(
        ask(&server, "PUT", "/api/game/DESKTOP.DAW", code, b"GOOD data").0,
        200
    );
    assert_eq!(
        std::fs::read(root.join("GameFiles/desktop.daw")).expect("lowercase name"),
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
        ask(&server, "DELETE", "/api/game/desktop.daw", code, b"").0,
        200
    );
}

#[test]
fn a_file_of_one_game_removes_only_those_of_the_other_game() {
    let (server, root, _turn) = server("replaced");
    let code = server.code().to_owned();
    let put = |name: &str, body: &[u8]| {
        ask(
            &server,
            "PUT",
            &format!("/api/game/{name}"),
            Some(&code),
            body,
        )
        .0
    };
    let exists = |name: &str| root.join("GameFiles").join(name).exists();
    assert_eq!(put("old.daw", b"GOOD 1"), 200);
    assert_eq!(put("other.daw", b"GOOD 2"), 200);
    assert_ne!(put("new.daw", b"BAD"), 200);
    assert!(exists("old.daw"), "a refused file removes nothing");
    assert_eq!(put("new.daw", b"GOOD 3"), 200);
    assert!(exists("new.daw") && exists("other.daw") && !exists("old.daw"));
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
        ask(&server, "GET", "/api/game/desktop.da_", code, b"").1,
        b"inside"
    );
    assert_eq!(
        ask(&server, "DELETE", "/api/game/desktop.da_", code, b"").0,
        404
    );
    assert!(root.join("Bundled/DESKTOP.DA_").exists());
    std::fs::create_dir_all(root.join("GameFiles")).expect("a folder");
    std::fs::write(root.join("GameFiles/desktop.da_"), b"given").expect("a file");
    let (_, list) = ask(&server, "GET", "/api/files", code, b"");
    let list = String::from_utf8(list).expect("json");
    assert_eq!(list.matches("desktop.da_").count(), 1);
    assert!(list.contains(r#""readOnly":false"#));
    assert_eq!(
        ask(&server, "GET", "/api/game/desktop.da_", code, b"").1,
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
