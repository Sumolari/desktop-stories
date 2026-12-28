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

## Other platforms

A host needs three things: call `Pilot::start` with the folder of the play, call
`Pilot::frame` in place of `UiHost::frame`, and stop when `Pilot::done` is true. See
`playtest_start` in `crates/da-ffi` and `--playtest` in `apple/Common/Playtest.swift`.
