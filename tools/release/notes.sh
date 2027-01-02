#!/usr/bin/env bash
# Prints the text of a release: the file notes/<tag>.md, if there is one, and the features,
# corrections and speed improvements since the version tag before it, from the commit messages:
#
#   tools/release/notes.sh --tag v0.2.0 [--since v0.1.0]
#
# The first release has no tag before it, and so only the file.
set -euo pipefail

usage() { echo "usage: tools/release/notes.sh --tag <tag> [--since <tag or commit>]" >&2; exit 2; }

tag="" since=""
while [ "$#" -gt 0 ]; do
  [ "$#" -ge 2 ] || usage
  case "$1" in
    --tag) tag="$2" ;;
    --since) since="$2" ;;
    *) usage ;;
  esac
  shift 2
done
[ -n "$tag" ] || usage
cd "$(dirname "$0")/../.."

introduction="tools/release/notes/$tag.md"
if [ -z "$since" ]; then
  since="$(git describe --tags --abbrev=0 --match 'v*' "$tag^" 2>/dev/null || true)"
fi
if [ ! -f "$introduction" ] && [ -z "$since" ]; then
  echo "notes.sh: no version tag before $tag, and no file $introduction" >&2
  exit 1
fi

# "feat(ios): show the game" becomes "- **ios**: show the game".
section() {
  local title="$1" type="$2" lines
  lines="$(sed -nE -e "s/^$type\(([^)]*)\)!?: /- **\1**: /p" -e "s/^$type!?: /- /p" <<<"$subjects")"
  [ -z "$lines" ] || printf '## %s\n\n%s\n\n' "$title" "$lines"
}

if [ -f "$introduction" ]; then
  cat "$introduction"
  echo
fi
if [ -n "$since" ]; then
  subjects="$(git log --no-merges --format=%s "$since..$tag")"
  section "New features" feat
  section "Corrections" fix
  section "Speed" perf
fi
