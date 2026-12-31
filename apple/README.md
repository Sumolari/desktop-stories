# Apple app

The app for iOS 15, tvOS 15 and macOS 12, and later. These are the oldest systems that
Xcode 27 builds for, so the app runs on all the devices that Xcode supports.

## Parts

- `crates/da-ffi`: the Rust core of the app. It gives the game and the Rust UI to Swift
  through UniFFI. The part of the UI host that is the same on all platforms is in
  `crates/da-ui-host`.
- `apple/Common`: the Swift parts of all platforms: the shared part of the host
  (`GameSession`), audio, game files, key names, gamepads.
- `apple/macOS`: the macOS app. It is an AppKit app: the Rust UI draws all of the window
  with Metal, and the app has only the standard menu.
- `apple/iOS`: the iOS and iPadOS app. It is a UIKit app: the Rust UI draws all of the
  screen with Metal. UIKit shows only the file boxes and the alerts.
- `apple/tvOS`: the Apple TV app. It is a UIKit app: the Rust UI draws all of the
  screen with Metal. The Siri Remote and the gamepads go to the Rust UI as gamepads.
- `apple/project.yml`: the Xcode project, for XcodeGen.
- `tools/apple`: the build scripts.

These parts are made by the build, and git does not keep them:

- `apple/build/DaFFI.xcframework`: the static libraries of the core, with the C header
  and module map of the bindings.
- `apple/Generated/da_ffi.swift`: the Swift side of the bindings.
- `apple/DesktopStories.xcodeproj`: the Xcode project.
- `apple/iOS/Info.plist`: the Info.plist of the iOS app, which XcodeGen writes from
  `project.yml`.

## Build

Use the development shell, on a Mac with Xcode:

```sh
da-apple core          # build the core for all Apple platforms, and the bindings
da-apple project       # make the Xcode project
da-apple build all     # build the three apps without signing (ios, tvos or macos for one)
da-apple release       # build the release apps of macOS, for each architecture
da-apple release ios   # build the release app as an ipa file without signing (or tvos)
da-apple open          # open the project in Xcode
```

Build the core again after each change to the Rust code. For a quick change on one
platform, `TARGETS="aarch64-apple-darwin x86_64-apple-darwin" da-apple core` builds only
those Rust targets. The other platforms then keep the libraries of the last full build,
and they cannot link when the bindings changed: build them all again before you build
those platforms. The tvOS simulator needs an
Apple silicon Mac: Rust has no standard library for an x86_64 tvOS simulator.

Xcode reads environment variables as build settings. Thus `da-apple` runs `xcodebuild`
without the variables of the development shell (`CC`, `SDKROOT`, `DEVELOPER_DIR`).

## Game files

The app does not include the files of the original game.

- Debug builds copy the files of the folder `DA_GAME` of `binary/` (see `project.yml`) into the
  app (folder `GameFiles`).
- If the app does not find the files, it asks the player for them. It keeps a copy in
  its Application Support folder. Choose `desktop.daw` and
  `deskadv.exe` (Indiana Jones), or `yodesk.dta` and `yodesk.exe` (Yoda Stories), and the
  sound and help files. The packed files (`desktop.da_`, `deskadv.ex_`) work too.
- On iOS, the files screen can also receive the files from a computer: "Receive from a
  computer" starts the file server (`crates/da-file-server`) while its sheet shows.
- The player can change the files: Settings, Game files, Change files. The new files replace
  all the files of the copy. The copy wins over the files of a debug build.
- tvOS has no file box. Without game files, the app shows an address and a code: open the
  address on a device in the same network to add the files (`crates/da-file-server`). Later,
  Share files in the settings does the same, also for the saved games.
- tvOS gives an app only its Caches folder for files, and the system can empty it when it
  needs room: then the options and the saves go.
- To test the question for the files in a debug build, give it the argument
  `--ask-for-files`. The app then uses neither its own files nor the copies of an earlier
  choice. It keeps the chosen files in an empty test folder (`TestGameFiles`), which the
  next run with the argument empties again.

## Debug snapshot

A debug build writes the frame to a PNG file when `DA_SNAPSHOT` names the file, 4 seconds
after the first frame (`DA_SNAPSHOT_DELAY` changes the delay in ms). A name with no `/` at its
start goes into the Caches folder of the app: use that on a real iPhone or Apple TV, where each
install gives the app a new folder. The log names the file, or the step that failed.

```sh
DA_SNAPSHOT=/tmp/frame.png NSUnbufferedIO=YES \
  "apple/build/DerivedData/Build/Products/Debug/Desktop Stories.app/Contents/MacOS/Desktop Stories"
```

In the iOS simulator, give the variables with the prefix `SIMCTL_CHILD_`:

```sh
xcrun simctl install booted "apple/build/DerivedData/Build/Products/Debug-iphonesimulator/Desktop Stories.app"
SIMCTL_CHILD_DA_SNAPSHOT=/tmp/frame.png xcrun simctl launch --console-pty booted is.llu.desktop-stories --muted
```

The GPU of the simulator does not meet WebGPU, so there the CPU draws (see
`crates/da-ffi/src/ui.rs`). Real devices draw with the GPU.

On tvOS the arguments `--perf-journal`, `--perf-screens`, `--perf-dialogs` and
`--perf-options-dialogs` (the dialogs over Options) open the screens
with a scripted remote and log their frame times (`apple/Common/Bench.swift`). With
`--perf-pictures` each screen also writes a picture into Caches.

## Autosave

Each game that starts has one autosave in the saves folder (`AUTO` and 8 hexadecimal
digits), with the world file of "Guardar Mundo" (with the journal). The app writes it every
5 seconds when the game changed, and at once when the app leaves the screen or ends. A won
game loses its autosave. The game cannot be saved during a speech, with the map open, during
a zone change or at the end of a world: then the last file stays. This is not in the
original. The newest autosave of the game goes on at the next start; the original starts a new
world. With new game files, a new world starts. The rules are in `crates/da-ui-model/src/autosave.rs`.

## Demo mode

With `--demo` (and `--demo-game`, `--demo-size`, `--demo-seed`, `--demo-difficulty`,
`--demo-ticks`, `--demo-record`) or `--replay FOLDER`, the app plays by itself, in all builds and on
all the platforms (`apple/Common/Demo.swift`). See `crates/da-playtest/README.md`.

## Play test (macOS)

`da-apple playtest` builds the macOS app for the play test in `apple/build/playtest`: a debug
build with the feature `playtest` of `da-ffi` and the Cargo profile `playtest`. Then the
release core goes back into `apple/build/DaFFI.xcframework` for the other builds. With
`--playtest FOLDER` the app plays the plan in the folder by itself and stops. Start it with
`da-playtest run --app` (see `crates/da-playtest/README.md`).

## Benchmark (iOS)

A debug build plays the benchmark seeds with the scripted player of the web benchmark
(`?bench`) when it gets `--bench`. It measures the frames, the CPU time, the memory, the
battery and the heat, and writes `Documents/bench-<label>.json`. Arguments:
`--bench-seconds N` (the seconds of each seed, default 60), `--bench-label NAME` and
`--fps N` (the highest frame rate).

`tools/apple/bench-ios.sh` runs it on a device at 120 and 60 Hz, with Game Mode on and
off, while Instruments records Power Profiler and Activity Monitor;
`tools/apple/bench-report.mjs` prints the summary. Run both outside the development shell:

```sh
tools/apple/bench-ios.sh <device UDID> /tmp/bench
node tools/apple/bench-report.mjs /tmp/bench
```

A device on its cable charges: then the battery level does not go down, and the system
power use reads 0. For the battery, connect the device over the network and unplug it.

## Release builds and architectures

Release builds have no symbols. The `.dSYM` file next to the app (or in the archive) keeps
them: keep it for each release, because the crash reports need it.

The architectures of each platform:

- iOS and tvOS: the device build has one architecture, `arm64`. The core for the simulators
  is in other parts of `DaFFI.xcframework`, and does not go into the app.
- macOS: `da-apple release` writes three apps to `apple/build/release`, each with a zip
  file. Use `universal` for the Mac App Store: it can refuse an app that has no `x86_64`
  part (error ITMS-90869). Use `arm64` and `x86_64` for other downloads.

The apps of `da-apple release` have an ad hoc signature. Before you give them to other
persons, sign them with a Developer ID certificate and notarize them.

## Signing

The iOS and tvOS apps have automatic signing. For a build for a device, write the ID of your
team (<https://developer.apple.com/account>, Membership details) into `apple/Local.xcconfig`.
Git ignores this file:

```
DEVELOPMENT_TEAM = YOUR_TEAM_ID
```

`da-apple build` builds for the simulators, without signing, and does not need the file.

## Apple TV device

Pair the Apple TV with Xcode one time: on the Apple TV, open Settings, Remotes and
Devices, Remote App and Devices; in Xcode, open Window, Devices and Simulators, and
select Pair. The Mac and the Apple TV must be on the same network. Then, outside the
development shell, build the debug app for the device, install it and start it:

```sh
cd apple
device="$(xcrun devicectl list devices | awk '/AppleTV/ && /physical/' | grep -oE '[0-9a-f]{40}')"
xcodebuild -quiet -project DesktopStories.xcodeproj -scheme DesktopStories-tvOS -configuration Debug \
  -destination "id=$device" -derivedDataPath build/DerivedData \
  -allowProvisioningUpdates -allowProvisioningDeviceRegistration build
xcrun devicectl device install app --device "$device" \
  "build/DerivedData/Build/Products/Debug-appletvos/Desktop Stories.app"
xcrun devicectl device process launch --device "$device" --terminate-existing \
  is.llu.desktop-stories --muted
```

The first build adds the Apple TV to the devices of the team. The debug build has the
game files of `binary/`: tvOS has no file picker, and TestFlight would send the files
of the original game to Apple, so do not use TestFlight for tvOS.

## Muted run (macOS, iOS and tvOS)

A debug build keeps the sound off for the whole run with the argument `--muted` or with
`DA_MUTED=1`. The sound setting of the game does not change:

```sh
open "apple/build/DerivedData/Build/Products/Debug/Desktop Stories.app" --args --muted
```

## Volume

The game has three volume controls: overall, music and effects. On macOS they are in
Options and in the sound button of the Rust UI. The profile (`DESKADV.INI`, section `[Volume]`) keeps them.

## Input

- Pointer: mouse, trackpad, touch and Apple Pencil. On iOS each touch has its own id, so
  the walk pad and the buttons work at the same time. On iPad, a mouse or trackpad is one
  pointer with hover and scroll, and its secondary click is a right click. The hover of a
  Pencil acts as a mouse.
- Keys: the app gives the keys with their W3C `KeyboardEvent.code` names, as the web page.
- Gamepads: the app reads them with GameController, in the W3C standard order. On macOS
  it gives the button values (0 to 1) and a name with the kind and the maker of the pad,
  for the button symbols of the prompts.
- macOS: a trackpad scroll gives points, a mouse wheel gives lines.
- Siri Remote (tvOS): the app gives it to the Rust UI as a gamepad with the ids and the
  slots of `docs/ui-rework/decisions/input-siri-remote.md`: the press is South, Play/Pause
  is West, Back or MENU is Start, and the place of the thumb on the touch surface is the
  left stick. The hero walks while the thumb rests away from the middle, and stops when the
  thumb lifts. The remote events do not go to UIKit (`GCEventViewController`), so MENU
  opens the pause menu and does not close the app.
