# Play test

This tool plays whole games, as a player does, and reports the problems that it finds. Use
it for some minutes after a change, or for a full night.

A computer player (`crates/da-player`) reads the state of the game and decides what to do.
The pilot (`crates/da-pilot`) turns each decision into key and mouse events, and gives them
to the UI of the program. At random times it also opens the journal, the map, the options
and the help, or pauses the game. It does not use other programs or the real keyboard.

The tool plays each world two times:

- **solve**: the player tries to win. It finds the shortest ways over the whole world map
  (a search of the cells and the zones), gives each item to the puzzle that needs it, pushes
  and pulls objects to open ways, fights, and uses healing items. When the hero is hurt and
  has no healing item, he goes back to José in the town for herbs. When he has no weapon, or
  he is hurt, he keeps away from zones with enemies if he can. In Yoda Stories he goes back
  to Dagobah or to a medical droid for that, and looks some steps ahead in copies of the
  game to open locks of floor plates and switches.
- **roam**: the player makes random choices. It walks to random places, uses random items
  at random places, attacks, and takes random goals. This play is shorter (a quarter of the
  tick limit). It finds problems that a good play does not find.

The player does not win each world. "Not finished" in the report is a world that nobody can
finish, or a limit of the player. Only the solve plays count there.

## Run it

Put the original game files in `binary/`. In the development shell:

```sh
cargo build --profile playtest -p da-playtest

# Without a window, 40 worlds, some minutes:
target/playtest/da-playtest run

# The same for Yoda Stories:
target/playtest/da-playtest run --game yoda

# In the macOS app, as fast as possible, for 8 hours:
da-apple playtest
target/playtest/da-playtest run --hours 8 \
  --app "apple/build/playtest/Build/Products/Debug/Desktop Stories.app/Contents/MacOS/Desktop Stories"

# The same, at the speed of a player:
... --real-time
```

`da-playtest` without arguments shows all the options. The report is `report.md` in the
folder of the run (`target/playtest/<time>`, or `--out`). The tool writes it again after each
play, so you can read it during a run.

The app plays the game whose files the debug build holds: `DA_GAME` in `apple/project.yml`
is the name of their folder in `binary/`.

The app is a debug build of the same sources: a release build does not have the play test.
The Rust code in it is optimized, and it also checks number overflows. The app keeps its
files in the folder of the play. Your options and games do not change. It makes no sound, and
it does not take the focus. The Mac stays awake during the run. You can use it for other work.

## What it finds

- Crashes: the text of the error, the line of the code, and the crash report of macOS.
- Hangs: no progress for 90 seconds. The tool writes what each thread does (`sample.txt`),
  and stops the program.
- A game that stays paused, a text or a screen that does not close, a hero who cannot move,
  and a clock that stops.
- Errors in the log, and script instructions that the game does not know.
- World files that do not open again, or that open as a different world.
- Plays that are different when the tool plays them again.
- Memory that grows, and slow frames in real time.
- Worlds that did not end.

## Play a problem again

Each problem in the report has up to three examples. Each example has its folder:

| File | Contents |
|---|---|
| `plan.txt` | the seed and the options |
| `record.txt` | all the inputs and the times, with the state each 20 ticks |
| `log.txt` | the log of the game, and the decisions of the player |
| `result.txt` | the end of the play and its problems |
| `output.txt`, `errors.txt` | what the program wrote |

`da-playtest replay FOLDER` plays the record again without a window, in some seconds, and
shows the last state. The record gives the same play each time, also a record of the app. It
shows where the states are different after a change in the game, so a fix can make a
record old. `da-playtest replay FOLDER ZONE...` also shows each zone as the player sees it,
what a search for pushes finds there, and the world map. The tool deletes the folders of the plays that the report does not name
(`--keep-all` keeps them).

The record has the keys, and the cells of the zone that the mouse clicks. It has no places on
the screen, so it is good for a window of any size. The log of a demo (below) names no
problems: a demo does not look for them.

## Demo mode

All the native programs have a demo mode, also the release builds. The same player plays
small random worlds, one after the other. The program picks one of the games that have their
files, by chance, for each world. A game ends when the hero wins or dies, or after 60 000
ticks (about 3 hours). The end of a won or lost game shows for 12 seconds. When the player knows nothing more to
do, it forgets what it tried, and goes on.

| Argument | Effect |
|---|---|
| `--demo` | starts the demo |
| `--demo-game GAME` | only this game: `indy` or `yoda` |
| `--demo-size SIZE` | `small` (without this argument), `medium`, `large` or `random` |
| `--demo-seed NUMBER` | the world of this seed, again and again: 0 to 2147483647 |
| `--demo-difficulty N` | 1 to 100; without it, the seed chooses the difficulty |
| `--demo-ticks NUMBER` | the next game starts after this number of ticks, about 7 in a second: 1 to 60000 |
| `--demo-record FOLDER` | each game gets its folder in FOLDER, for example `0003-yoda-1063047585`: number, game, seed |
| `--replay FOLDER` | shows the game of one of these folders again in the program, at its own speed, then ends the program |

Each `--demo-…` argument also starts the demo, and they work together:

```sh
desktop-stories --demo-game yoda --demo-size large --demo-seed 42
```

A replay ignores them: its folder has the parameters. To play the world of a record with
`--demo-seed`, give also the size in its `plan.txt` (`world-size` 1 is `small`, 2 `medium`, 3
`large`).

- The player reads each text at 24 letters in a second, and scrolls it line by line. It also
  waits before it takes a found item or closes the map.
- A demo uses the default options (also the default keys). It does not read or change the
  options, the statistics or the saves, and it makes no autosave.
- A demo takes no input, and it does not stop when the window loses the focus. Close the
  window to end it.
- The player thinks on its own thread. The game waits for it for 0.4 seconds, then the hero
  stands still until the player knows what to do.
- A record needs game files of the same game and language: `plan.txt` names them.
- `da-playtest replay FOLDER` also plays the record of a demo, without a window and as fast as
  possible.

On iOS and tvOS, a FOLDER with no `/` at its start is in the Documents folder of the app (iOS)
or in its Caches folder (tvOS). Give the arguments with `devicectl`:

```sh
xcrun devicectl device process launch --device DEVICE is.llu.desktop-stories --demo
xcrun devicectl device process launch --device DEVICE is.llu.desktop-stories \
    --demo-game yoda --demo-size medium
```

The code is `Demo`, `LiveReplay` and `Program` in `crates/da-pilot`.

## Other platforms

A host needs three things: call `Pilot::start` with the folder of the play, call
`Pilot::frame` in place of `UiHost::frame`, and stop when `Pilot::done` is true. See
`playtest_start` in `crates/da-ffi` and `--playtest` in `apple/Common/Playtest.swift`.
