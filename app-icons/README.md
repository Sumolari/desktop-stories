# App icons

Each folder is one icon that the player can choose in Options. Its name is the name of the icon in
`crates/da-app-icon`, in the asset catalogs of the Apple apps and in the profile.

- `*.svg`: the layers, 1024 × 1024.
- `icon.json`: how Icon Composer puts the layers together: background, glass, shadows. An icon
  with only `flat.svg` has no glass.
- `default`: the name of the icon that the programs have before a choice.

`tools/icons/da-icons.sh` makes all the pictures from these files, in the development shell on a Mac
with Xcode 26 or later. Git keeps the pictures, because the other systems cannot draw the glass.

The default icon is an Icon Composer file in the iOS and macOS apps (`apple/AppIcon.icon`): the
system draws its glass. The other icons are normal pictures of the same glass, because Xcode adds
about 6 MB to the app for each Icon Composer file. tvOS has no glass: its icons are image stacks with
the layers of the icon, without `indy-flat`.

To add an icon:

1. Add its folder here.
2. Add its name in `crates/da-app-icon/src/lib.rs` and in the two
   `ASSETCATALOG_COMPILER_ALTERNATE_APPICON_NAMES` lists of `apple/project.yml`.
3. Run `tools/icons/da-icons.sh <name>`.
