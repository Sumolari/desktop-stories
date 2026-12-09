# Apple app

The app for iOS 15, tvOS 15 and macOS 12, and later. These are the oldest systems that
Xcode 27 builds for, so the app runs on all the devices that Xcode supports.

## Parts

- `crates/da-ffi`: the Rust core of the app. It gives the game to Swift through UniFFI.
- `apple/Shared`: the SwiftUI app. It is the same for the three platforms.
- `apple/project.yml`: the Xcode project, for XcodeGen.
- `tools/apple`: the build scripts.

These parts are made by the build, and git does not keep them:

- `apple/build/DaFFI.xcframework`: the static libraries of the core, with the C header
  and module map of the bindings.
- `apple/Generated/da_ffi.swift`: the Swift side of the bindings.
- `apple/DeskAdv.xcodeproj`: the Xcode project.

## Build

Use the development shell, on a Mac with Xcode:

```sh
da-apple core          # build the core for all Apple platforms, and the bindings
da-apple project       # make the Xcode project
da-apple build all     # build the three apps without signing (ios, tvos or macos for one)
da-apple open          # open the project in Xcode
```

Build the core again after each change to the Rust code. The tvOS simulator needs an
Apple silicon Mac: Rust has no standard library for an x86_64 tvOS simulator.

Xcode reads environment variables as build settings. Thus `da-apple` runs `xcodebuild`
without the variables of the development shell (`CC`, `SDKROOT`, `DEVELOPER_DIR`).

## Game files

The app does not include the files of the original game.

- Debug builds copy the files of `binary/` into the app (folder `GameFiles`).
- If the app does not find the files, it asks the player for them. It keeps a copy in
  its Application Support folder. Choose `desktop.daw` (or `desktop.da_`),
  `deskadv.exe` (or `deskadv.ex_`), and the sound and help files.
- tvOS has no file picker. On tvOS, use a debug build.

## Presentation

The game gives two kinds of output:

- The classic window: the full window of the original, drawn by the game (`picture`).
- Layers: the play area alone (`play_area`), and a model of the other window parts
  (`hud`), with the item pictures (`item_picture`). The app draws the window parts with
  native controls.

The app has both. On macOS, select the presentation in the menu "Vista". On iOS and tvOS,
use the button at the top right. The native controls are a first version. Each platform
gets its own controls later.

The picture keeps its shape in a window of any size, with black bars. When there is room,
each game pixel is a whole number of screen pixels. All windows can change size,
including the iPad windows of multitasking.

## Volume

The game has three volume controls: overall, music and effects. On macOS they are in the
settings window (Cmd+,). On iOS, use "Volumen…" in the menu at the top right; on tvOS,
use the speaker button. The profile (`DESKADV.INI`, section `[Volume]`) keeps them.

## Input

- Pointer: mouse, trackpad and touch. A touch is a left click. On iPad, a secondary click
  of a mouse or trackpad is a right click.
- Keys: the app gives the keys with their W3C `KeyboardEvent.code` names, as the web page.
- Gamepads: the app reads them with GameController, in the W3C standard order.
- Apple TV remote: the arrows walk, the center button is Space, and Play/Pause is Enter.
