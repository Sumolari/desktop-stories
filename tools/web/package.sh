#!/usr/bin/env bash
# Builds the web page and puts it in target/web/Desktop-Stories-web.zip, with index.html at the
# top, for a web server. Run it from the project root:
#
#   nix develop --command tools/web/package.sh
#
# web/game and web/metrics (made by `da-web serve`) stay out: they have the files of the
# original game and the uploads of the tests.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
site="$root/target/web/site"
zip="$root/target/web/Desktop-Stories-web.zip"

da-web
rm -rf "$site" "$zip"
mkdir -p "$site"
cd "$root/web"
# da-web makes links in pkg: the copy has the files.
cp -RL index.html main.js favicon.ico favicon.png apple-touch-icon.png app pkg "$site"
install -m 644 "$root/LICENSE" "$site/LICENSE.txt"
install -m 644 "$root/COPYING" "$site/COPYING.txt"
(cd "$site" && zip --quiet --recurse-paths "$zip" . --exclude '*.DS_Store')
ls -l "$zip"
