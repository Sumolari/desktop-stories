#!/usr/bin/env bash
# Fails if the version of a release tag is not the version of the programs:
#
#   tools/release/check-version.sh v0.1.0
set -euo pipefail

[ "$#" -eq 1 ] || { echo "usage: tools/release/check-version.sh <tag>" >&2; exit 2; }
cd "$(dirname "$0")/../.."

cargo="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)"
apple="$(sed -n 's/^ *MARKETING_VERSION: "\(.*\)"$/\1/p' apple/project.yml)"
if [ "$1" != "v$cargo" ] || [ "$1" != "v$apple" ]; then
  echo "check-version.sh: the tag is $1, Cargo.toml has $cargo, apple/project.yml has $apple" >&2
  exit 1
fi
