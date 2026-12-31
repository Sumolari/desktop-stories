#!/usr/bin/env bash
# Makes vendor/wgpu (not in git): the wgpu repository at $commit, with vendor/wgpu.patch
# applied. vendor/README.md tells how the patched dependencies work; the top of the patch
# tells what it changes and why.
#
# All wgpu crates come from the clone, not only wgpu-hal: in the repository, wgpu-hal takes
# wgpu-types and naga from the same tree, and two copies of wgpu-types do not fit together.
#
# At a wgpu update: put the commit of the new crates (`.cargo_vcs_info.json` in each
# crate) in $commit and run the script. When the patch does not apply, make the change in
# vendor/wgpu by hand and write the patch again (vendor/README.md). Then do the checks at
# the top of the patch.
set -euo pipefail

url=https://github.com/gfx-rs/wgpu.git
# The commit of the wgpu 31.0.1 crates on crates.io (their .cargo_vcs_info.json).
commit=c1581b33f57e9fa48a2fa9dcaa2f7d367abd4951

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
dir="$root/vendor/wgpu"
patch="$root/vendor/wgpu.patch"
applied="$dir/.git/desktop-stories.patch"

if [ -d "$dir/.git" ] && [ "$(git -C "$dir" rev-parse HEAD)" = "$commit" ]; then
  if [ -f "$applied" ] && cmp -s "$patch" "$applied"; then
    exit 0
  fi
  if [ -f "$applied" ]; then
    git -C "$dir" apply --reverse "$applied"
    rm "$applied"
  fi
else
  rm -rf "$dir"
  echo "wgpu.sh: getting wgpu $commit"
  git init --quiet "$dir"
  git -C "$dir" fetch --quiet --depth 1 "$url" "$commit"
  git -C "$dir" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
fi
git -C "$dir" apply "$patch"
cp "$patch" "$applied"
echo "wgpu.sh: vendor/wgpu has wgpu $commit with vendor/wgpu.patch"
