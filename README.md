<img src="crates/da-viewer/icon/128.png" width="96" alt="">

# Desktop Stories

Desktop Stories is a new engine, written in Rust, for two LucasArts games:

- **Indiana Jones and His Desktop Adventures** (1996)
- **Star Wars: Yoda Stories** (1997)

It runs on macOS, Windows, Linux, iPhone, iPad, Apple TV and in the web browser.

**You need your own copy of a game.** This project includes no file of the original games. The
program asks for the files of your copy, and they stay on your device.

There is no release yet: to play now, build the program from its source.

## What it does

- The game follows the rules of the original programs. An interface for large and small screens
  replaces their windows.
- You can play with a keyboard, a mouse, a touch screen, a gamepad or the Siri Remote.
- On iPhone and iPad, you can show the game on a TV or a monitor, with a cable or AirPlay.
- The world size, the difficulty, the game speed and the keys are your choice.
- A journal keeps the talks, the hints and the map.
- The program saves the game in progress by itself.
- The interface is in English and Spanish. The texts of a game are in the language of your copy.

## Game files

| Game | Necessary files | Languages tested |
| --- | --- | --- |
| Indiana Jones | `desktop.daw`, `deskadv.exe` | English, Spanish |
| Yoda Stories | `yodesk.dta`, `yodesk.exe` | English, Spanish, French, German, Dutch, Portuguese, Japanese |

Add the sound, music and help files (`.wav`, `.mid`, `.hlp`) of the same folder to have all of
the game. The packed files of the Indiana Jones disks, such as `desktop.da_`, work too.

An Apple TV has no file box. The app shows an address there: open it on a phone or a computer in
the same network to send the files.

## Build

You need [Nix](https://nixos.org/download/) with flakes, and git. Nix gets all the
other tools, but not Xcode. Run the commands in the folder of the project.

| System | Command |
| --- | --- |
| Linux: build and install for your user | `nix develop --command tools/linux/install.sh` |
| Linux: make a tar.gz file and an AppImage that need no SDL3 | `tools/linux/package.sh`, as in the [CI](.github/workflows/ci.yml) |
| Windows: make a zip file, on Linux or macOS | `nix develop .#windows --command tools/windows/build.sh` |
| Windows on ARM: make a zip file, on Linux or macOS | `nix develop .#windows-arm --command tools/windows/build.sh` |
| Web browser: build, and serve on port 8000 | `nix develop --command da-web serve` |
| Web browser: make a zip file for a web server | `nix develop --command tools/web/package.sh` |
| macOS, iOS and tvOS, on a Mac with Xcode | see [apple/README.md](apple/README.md) |

`da-web serve` also opens the port to the other devices of your network.

The CI builds the programs for all systems for each push to `main` and for each pull request. They
are in the artifacts of its run, for 90 days. The iOS and tvOS apps there have no signature: sign
them before you install them. A version tag, such as `v0.1.0`, also makes a draft release with the
files.

## The parts of the project

| Folder | Content |
| --- | --- |
| `crates/da-formats`, `crates/da-engine` | the readers of the game files, and the rules of the games |
| `crates/da-ui-model`, `crates/da-ui-rendering`, `crates/da-ui-host` | the interface: logic, drawing and the part that all systems share |
| `crates/da-viewer`, `crates/da-web`, `crates/da-ffi`, `apple` | the programs for each system |
| `crates/da-enhancements` | additions to the game data, such as the names of the speakers |
| `crates/da-pilot`, `crates/da-playtest` | a computer player, for the [demo mode and the tests](crates/da-playtest/README.md) |

## Contribute

Read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

The program has the GNU General Public License, version 3 or later, with an additional permission
for application stores: see [LICENSE](LICENSE) and [COPYING](COPYING). The fonts, the instrument
sounds and the libraries of other projects have their own licenses. The program shows them in
About, Notices.

## Disclaimer

This project is not affiliated with, endorsed by or sponsored by Lucasfilm Ltd., LucasArts or
The Walt Disney Company. Indiana Jones, Star Wars, Yoda Stories and LucasArts are trademarks of
their owners. The names are here only to tell which games the program can play.
