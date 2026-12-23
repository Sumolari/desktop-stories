# Patched dependencies

Some dependencies need a change that their published version does not have. The
repository does not keep a copy of their code: for each one it keeps only the change.

For a dependency `NAME`:
- `vendor/NAME.patch` is the change, as a `git diff` of the source repository of
  `NAME`. The text above its first `diff --git` line tells what the patch changes, why,
  and how to check it; `git apply` does not read that text.
- `tools/vendor/NAME.sh` gives the repository and the commit that the patch applies to.
  It makes `vendor/NAME/` (not in git): a shallow clone of that commit with the patch
  applied. When the folder has the commit and the patch already, it does nothing. After a
  change to the patch, it takes the old patch out and applies the new one, with no
  download. Its header tells how to update to a new commit.
- `[patch.crates-io]` in the workspace `Cargo.toml` takes the crates of `NAME` from
  `vendor/NAME/`, and `exclude` keeps that folder out of the workspace (no format check
  and no lints on it).

Cargo cannot read the workspace without these folders, so the scripts run before cargo:
at each entry to the development shells (`flake.nix`) and in
`tools/apple/build-core.sh` (the Apple job of the CI has no development shell). The first
run needs the network and git 2.49 or later (`git clone --revision`).

To change a patch: edit the code in `vendor/NAME/`, then write the patch again with its
text and the new diff:

```sh
{ sed "/^diff --git/,\$d" vendor/NAME.patch; git -C vendor/NAME diff; } > NAME.patch.new
mv NAME.patch.new vendor/NAME.patch
```

To add a dependency: write `vendor/NAME.patch` and `tools/vendor/NAME.sh` (as
`tools/vendor/wgpu.sh`), add the folder to `.gitignore`, `exclude` and
`[patch.crates-io]`, and run the script from the development shells and
`tools/apple/build-core.sh`.
