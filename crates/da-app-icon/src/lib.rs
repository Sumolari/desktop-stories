//! The app icons that the player can choose. Their sources are in `app-icons/` and
//! `tools/icons/da-icons.sh` makes all their pictures. The name of an icon is the name of its
//! source folder, of its picture here, and of its icon in the Apple apps.

/// The games that an icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconGroup {
    BothGames,
    Indy,
    Yoda,
}

impl IconGroup {
    pub const ALL: [Self; 3] = [Self::BothGames, Self::Indy, Self::Yoda];
}

/// One of [`AppIcon::all`]. The default is the icon of the programs before a choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppIcon(usize);

struct Icon {
    name: &'static str,
    group: IconGroup,
    png: &'static [u8],
}

/// The web page has no choice of the icon, so its program does not have the pictures.
macro_rules! icon {
    ($group:ident, $name:literal) => {
        Icon {
            name: $name,
            group: IconGroup::$group,
            #[cfg(not(target_family = "wasm"))]
            png: include_bytes!(concat!("../pictures/", $name, ".png")),
            #[cfg(target_family = "wasm")]
            png: &[],
        }
    };
}

/// The default first, then in the order of the dialog.
static ICONS: [Icon; 22] = [
    icon!(BothGames, "both-space"),
    icon!(BothGames, "both-leather"),
    icon!(BothGames, "both-night"),
    icon!(BothGames, "both-violet"),
    icon!(BothGames, "both-two-worlds"),
    icon!(BothGames, "both-letter"),
    icon!(Indy, "indy-leather"),
    icon!(Indy, "indy-open-band"),
    icon!(Indy, "indy-cream"),
    icon!(Indy, "indy-frosted"),
    icon!(Indy, "indy-night"),
    icon!(Indy, "indy-jungle"),
    icon!(Indy, "indy-teal"),
    icon!(Indy, "indy-flat"),
    icon!(Yoda, "yoda-light"),
    icon!(Yoda, "yoda-glow"),
    icon!(Yoda, "yoda-stars"),
    icon!(Yoda, "yoda-stars-glow"),
    icon!(Yoda, "yoda-night"),
    icon!(Yoda, "yoda-violet"),
    icon!(Yoda, "yoda-ice"),
    icon!(Yoda, "yoda-one-blade"),
];

/// The side of [`AppIcon::png`].
pub const PICTURE_SIDE: u32 = 256;

impl AppIcon {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..ICONS.len()).map(Self)
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|icon| icon.name() == name)
    }

    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        (index < ICONS.len()).then_some(Self(index))
    }

    /// The place in [`Self::all`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        ICONS[self.0].name
    }

    #[must_use]
    pub fn group(self) -> IconGroup {
        ICONS[self.0].group
    }

    /// The icon with round corners, [`PICTURE_SIDE`] px on each side.
    #[must_use]
    pub fn png(self) -> &'static [u8] {
        ICONS[self.0].png
    }

    /// The icon has layers of glass. tvOS draws no glass and has no icon for the one without.
    #[must_use]
    pub fn has_glass(self) -> bool {
        self.name() != "indy-flat"
    }
}

#[cfg(test)]
mod tests {
    use super::{AppIcon, PICTURE_SIDE};
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn folders(path: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root().join(path))
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name())
            .filter_map(|name| name.into_string().ok())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn each_source_folder_is_an_icon() {
        let mut names: Vec<_> = AppIcon::all().map(AppIcon::name).collect();
        names.sort_unstable();
        let mut sources = folders("app-icons");
        sources.retain(|name| root().join("app-icons").join(name).is_dir());
        assert_eq!(names, sources);
    }

    #[test]
    fn the_default_is_the_one_of_the_icon_script() {
        let name = std::fs::read_to_string(root().join("app-icons/default")).expect("the file");
        assert_eq!(AppIcon::default().name(), name.trim());
    }

    #[test]
    fn the_apple_apps_have_each_icon() {
        let project =
            std::fs::read_to_string(root().join("apple/project.yml")).expect("the project");
        let lists: Vec<Vec<&str>> = project
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix("ASSETCATALOG_COMPILER_ALTERNATE_APPICON_NAMES: ")
            })
            .map(|names| names.trim_matches('"').split(' ').collect())
            .collect();
        let others = || AppIcon::all().filter(|&icon| icon != AppIcon::default());
        let ios: Vec<_> = others().map(AppIcon::name).collect();
        let tvos: Vec<_> = others()
            .filter(|icon| icon.has_glass())
            .map(AppIcon::name)
            .collect();
        for name in &ios {
            let set = format!("apple/iOS/Assets.xcassets/{name}.appiconset");
            assert!(root().join(&set).is_dir(), "{set}");
        }
        for name in &tvos {
            let stack = format!("apple/tvOS/Assets.xcassets/{name}.imagestack");
            assert!(root().join(&stack).is_dir(), "{stack}");
        }
        assert_eq!(lists, [ios, tvos]);
    }

    #[test]
    fn the_pictures_have_one_size() {
        for icon in AppIcon::all() {
            let side = |at: usize| {
                let bytes = icon.png()[at..at + 4].try_into().expect("four bytes");
                u32::from_be_bytes(bytes)
            };
            assert_eq!([side(16), side(20)], [PICTURE_SIDE; 2], "{}", icon.name());
        }
    }

    #[test]
    fn a_name_finds_its_icon() {
        for icon in AppIcon::all() {
            assert_eq!(AppIcon::from_name(icon.name()), Some(icon));
            assert_eq!(AppIcon::from_index(icon.index()), Some(icon));
        }
        assert_eq!(AppIcon::from_name(""), None);
    }
}
