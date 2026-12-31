# Contributing to Desktop Stories

Thank you for your help. For a large change, open an issue first, so that we can agree on it
before you do the work.

## Terms of a contribution

You keep the copyright of your work. When you send a contribution, you agree that:

1. You made the work, or you have the right to give it under these terms. Work of other people
   in your contribution keeps its own license: see the next section.
2. You give your work under the [MIT license](https://spdx.org/licenses/MIT.html). Everybody can
   then use it, also in commercial and closed-source programs and in application stores, if they
   keep the copyright notice and the license text.
3. The notice "Copyright (c) the Desktop Stories contributors" is sufficient for your work.

The project as a whole, with your work in it, has the license in [LICENSE](LICENSE): the GNU
General Public License, version 3 or later, with an additional permission for application
stores.

The template of the pull request has a box for this agreement: "I agree to the terms in
CONTRIBUTING.md." We can accept a pull request only when you tick it.

## What we cannot accept

- **Files of the original games**, or parts of them: data, pictures, sounds, texts or code. The
  program reads them from the copy that the player owns.
- **Work of other people** with a license that does not allow commercial use, or with an unknown
  license. This applies to code, fonts, pictures, sounds and data. Tell the source and the license
  of all such work in the pull request.
- **Dependencies** with a license that is not in the `accepted` list of
  [tools/notices/about.toml](tools/notices/about.toml). GPL dependencies are not possible: the
  permission for application stores does not apply to them.

## AI tools

You can use AI tools. Tell in the pull request which parts they made, and about how much. You
must understand and check all that you send.

## Prepare your computer

You need [Nix](https://nixos.org/download/) with flakes, and git 2.49 or later. This command
opens a shell with all the tools, installs the git hooks and gets the patched dependencies:

```sh
nix develop
```

To build the Apple apps, see [apple/README.md](apple/README.md).

Most tests need no original game files. Some of them use game files with made-up content, which
`crates/da-test-files` builds when the tests run. The tests that need the original files are
ignored, and the comments in `crates/da-test-data/src/lib.rs` tell where the files must be. The
template of the pull request asks if you ran them. Never add original game files to the
repository.

## Before you send a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- --deny warnings
cargo test --workspace
```

- **Behavior:** the rules of the games must be the same as in the original programs, with their
  errors. Additions belong in the data files of `crates/da-enhancements`, not in the engine.
- **Tests:** add a test for each change of behavior.
- **Code:** write code that is clear without comments. Write a comment only for what the reader
  cannot know from the code.
- **Interface texts:** put them in `crates/da-i18n/locales`, in English and in Spanish.
- **Commits:** use [Conventional Commits](https://www.conventionalcommits.org), for example
  `fix(journal): keep the page after a talk`. A git hook checks this.
