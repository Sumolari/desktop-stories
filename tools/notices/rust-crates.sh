#!/usr/bin/env bash
# Writes crates/da-frontend/notices/rust-crates.txt: the license notices of the Rust crates
# in the programs (the web page, the Apple apps and the Windows program), for the About page
# (`da_frontend::notices`). Run it in the development shell after a change to the crates:
# `tools/notices/rust-crates.sh`. A test of da-frontend fails when a crate version of the
# file is not in Cargo.lock, so run the script again after a crate update. It does not find
# a new crate: run the script also after a new dependency.
#
# cargo-about finds the dependencies of each program and their license texts; for the
# crates of the `clarify` settings in about.toml it gets the texts from the network. jq
# joins the lists of the programs, so that each license text shows one time (white space
# does not count), with all the crates that use it. The licenses that ask for no notice in
# a program (0BSD, Unlicense, CC0-1.0, Zlib, BSL-1.0) are not in the file. For MPL-2.0, the
# file tells where the source code is. A crate with no license text of its own gets the
# general text of its license, with a "<year> <copyright holders>" line: jq puts the
# authors of the crate (from its Cargo.toml) in place of that line.
set -euo pipefail

root="${PROJECT_ROOT:?enter the development shell from the project root}"
here="$root/tools/notices"
out="$root/crates/da-frontend/notices/rust-crates.txt"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Each program: its crate and its Rust targets (the targets of tools/apple/build-core.sh).
programs=(
  "da-web wasm32-unknown-unknown"
  "da-ffi aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-tvos aarch64-apple-tvos-sim aarch64-apple-darwin x86_64-apple-darwin"
  "da-viewer x86_64-pc-windows-gnu aarch64-pc-windows-gnullvm"
)
for program in "${programs[@]}"; do
  read -r crate targets <<<"$program"
  target_args=()
  for target in $targets; do
    target_args+=(--target "$target")
  done
  cargo about generate --locked --fail --config "$here/about.toml" \
    --manifest-path "$root/crates/$crate/Cargo.toml" "${target_args[@]}" \
    --format json --output-file "$work/$crate.json"
done

mkdir -p "$(dirname "$out")"
jq --slurp --raw-output '
  def no_notice: ["0BSD", "Unlicense", "CC0-1.0", "Zlib", "BSL-1.0"];
  # A license text in a comment of C (each line starts with //) without the comment marks.
  def uncomment: if (split("\n") | all(test("^//"))) then split("\n") | map(sub("^// ?"; "")) | join("\n") else . end;
  def holders: if (.authors | length) > 0
    then .authors | map(sub("\\s*<[^>]*>"; "")) | join(", ")
    else "the authors of \(.name)" end;
  [.[].licenses[] | select(.id as $id | no_notice | index($id) | not)
    | . as $license | .used_by[].crate | . as $crate | {
        name: $license.name,
        id: $license.id,
        crate: {name, version},
        text: ($license.text | gsub("\r"; "") | gsub("^\\s+|\\s+$"; "") | uncomment
          | sub("<year> <copyright holders>"; $crate | holders))
      }]
  | group_by(.text | gsub("\\s+"; " "))
  | map({name: .[0].name, id: .[0].id, text: .[0].text, crates: (map(.crate) | unique)})
  | sort_by(.id, (.crates[0].name))
  | map(
      "\(.name) (\(.id)), for the crates "
      + (.crates | map("\(.name) \(.version)") | join(", ")) + "."
      + (if .id == "MPL-2.0" then
           " The source code of these crates is at "
           + (.crates | map("https://crates.io/crates/\(.name)/\(.version)") | join(", "))
           + "."
         else "" end)
      + "\n\n" + .text)
  | "The program uses these Rust crates, under their licenses.\n\n" + join("\n\n")
' "$work"/*.json >"$out"
echo "rust-crates.sh: wrote $out"
