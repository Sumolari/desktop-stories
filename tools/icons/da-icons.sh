#!/usr/bin/env bash
# Makes the pictures of the app icons from app-icons/ (app-icons/README.md). Only on a Mac with
# Xcode 26 or later: Icon Composer draws the glass. With names, it makes only those icons.
set -euo pipefail

root="${PROJECT_ROOT:?enter the development shell from the project root}"
sources="$root/app-icons"
default="$(cat "$sources/default")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

ictool="$(env -u DEVELOPER_DIR /usr/bin/xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool"
srgb="/System/Library/ColorSync/Profiles/sRGB Profile.icc"
info='"info": { "author": "xcode", "version": 1 }'

# The groups of an icon from front to back. The scenery fills a wide icon; the other groups keep
# their place in the middle.
groups() { jq -r ".groups[] | select($2) | .layers[].\"image-name\" | rtrimstr(\".png\")" "$1/icon.json"; }
scenery='.name == "stars" or .name == "art"'

# draw SVG WIDTH OUT: the pictures in the SVG are files of $work.
draw() { resvg --resources-dir "$work" --width "$2" "$1" "$3"; }

# The background of an icon as an SVG gradient with the id `sky`.
sky() {
  jq -r '.fill."linear-gradient" | map(ltrimstr("srgb:") | split(",")[:3] | map(tonumber * 255 | round) | "rgb(\(join(",")))")
    | "<linearGradient id=\"sky\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"\(.[0])\"/><stop offset=\"1\" stop-color=\"\(.[1])\"/></linearGradient>"' \
    "$1/icon.json"
}

svg() { # WIDTH HEIGHT CONTENT
  echo "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 $1 $2\">$3</svg>"
}

# The Icon Composer file of an icon, with its layers as pictures.
compose() { # NAME OUT
  mkdir -p "$2/Assets"
  cp "$sources/$1/icon.json" "$2/icon.json"
  for layer in "$sources/$1"/*.svg; do
    draw "$layer" 1024 "$2/Assets/$(basename "$layer" .svg).png"
  done
}

# $work/NAME.png: the icon with round corners. $work/NAME-square.png: with full corners.
render() {
  local name="$1" dir="$sources/$1" round="$work/$1.png"
  if [ -f "$dir/icon.json" ]; then
    compose "$name" "$work/$name.icon"
    "$ictool" "$work/$name.icon" --export-image --output-file "$round" --platform iOS \
      --rendition Default --width 512 --height 512 --scale 2 >/dev/null
    /usr/bin/sips --matchTo "$srgb" "$round" >/dev/null
    svg 1024 1024 "$(sky "$dir")<rect width=\"1024\" height=\"1024\" fill=\"url(#sky)\"/><image width=\"1024\" height=\"1024\" xlink:href=\"$name.png\"/>" >"$work/$name-square.svg"
    draw "$work/$name-square.svg" 1024 "$work/$name-square.png"
  else
    draw "$dir/flat.svg" 1024 "$work/$name-square.png"
    svg 1024 1024 "<clipPath id=\"c\"><rect width=\"1024\" height=\"1024\" rx=\"230\"/></clipPath><image width=\"1024\" height=\"1024\" clip-path=\"url(#c)\" xlink:href=\"$name-square.png\"/>" >"$work/$name.svg"
    draw "$work/$name.svg" 1024 "$round"
  fi
}

# resize NAME SIDE OUT. Not with resvg: it skips pixels when it makes a picture much smaller,
# so the edges get steps.
resize() {
  /usr/bin/sips --resampleHeightWidth "$2" "$2" "$work/$1.png" --out "$3" >/dev/null
}

little_endian() { # VALUE BYTES
  local value="$1" at
  for ((at = 0; at < $2; at++)); do
    printf "\\x$(printf %02x "$((value >> (8 * at) & 255))")"
  done
}

# An .ico file with PNG pictures, whose sides are their names.
ico() { # OUT PNG...
  local out="$1" png side size offset
  shift
  offset=$((6 + 16 * $#))
  {
    little_endian 0 2
    little_endian 1 2
    little_endian $# 2
    for png in "$@"; do
      side="$(basename "$png" .png)"
      size="$(($(wc -c <"$png")))"
      little_endian "$side" 1
      little_endian "$side" 1
      little_endian 0 2
      little_endian 1 2
      little_endian 32 2
      little_endian "$size" 4
      little_endian "$offset" 4
      offset=$((offset + size))
    done
    cat "$@"
  } >"$out"
}

ios() {
  local name="$1" set="$root/apple/iOS/Assets.xcassets/$1.appiconset" side
  mkdir -p "$set"
  for side in 120 152 167 180; do
    resize "$name-square" "$side" "$set/$side.png"
  done
  cat >"$set/Contents.json" <<JSON
{
  "images": [
    { "filename": "120.png", "idiom": "iphone", "scale": "2x", "size": "60x60" },
    { "filename": "180.png", "idiom": "iphone", "scale": "3x", "size": "60x60" },
    { "filename": "152.png", "idiom": "ipad", "scale": "2x", "size": "76x76" },
    { "filename": "167.png", "idiom": "ipad", "scale": "2x", "size": "83.5x83.5" }
  ],
  $info
}
JSON
}

# wide NAME LAYER WIDTH HEIGHT OUT: one layer (front, middle, back) of a wide icon, or all of it.
wide() {
  local name="$1" layer="$2" width="$3" height="$4" dir="$sources/$1" content="" group all middle
  all="$(groups "$dir" "($scenery) | not")"
  middle="$(jq -r "[.groups[] | select(($scenery) | not)] | last | .layers[].\"image-name\" | rtrimstr(\".png\")" "$dir/icon.json")"
  place() { # GROUPS SIDE
    for group in $(echo "$1" | /usr/bin/tail -r); do
      draw "$dir/$group.svg" "$2" "$work/$name-$group-$2.png"
      content+="<image x=\"$((($width - $2) / 2))\" y=\"$((($height - $2) / 2))\" width=\"$2\" height=\"$2\" xlink:href=\"$name-$group-$2.png\"/>"
    done
  }
  case "$layer" in
    back | all)
      content="$(sky "$dir")<rect width=\"$width\" height=\"$height\" fill=\"url(#sky)\"/>"
      place "$(groups "$dir" "$scenery")" "$width"
      ;;
  esac
  case "$layer" in
    all) place "$all" "$((height * 11 / 10))" ;;
    middle) place "$middle" "$((height * 11 / 10))" ;;
    front) place "$(echo "$all" | grep -vxF "$middle")" "$((height * 11 / 10))" ;;
  esac
  svg "$width" "$height" "$content" >"$5.svg"
  draw "$5.svg" "$width" "$5"
  rm "$5.svg"
}

imagestack() { # NAME STACK WIDTH HEIGHT SCALES
  local stack="$2" layer scale images folder
  mkdir -p "$stack"
  echo "{ \"layers\": [{ \"filename\": \"Front.imagestacklayer\" }, { \"filename\": \"Middle.imagestacklayer\" }, { \"filename\": \"Back.imagestacklayer\" }], $info }" | jq . >"$stack/Contents.json"
  for layer in Front Middle Back; do
    folder="$stack/$layer.imagestacklayer/Content.imageset"
    mkdir -p "$folder"
    echo "{ $info }" | jq . >"$stack/$layer.imagestacklayer/Contents.json"
    images=""
    for scale in $5; do
      wide "$1" "$(echo "$layer" | tr '[:upper:]' '[:lower:]')" "$(($3 * scale))" "$(($4 * scale))" "$folder/$scale.png"
      images+="${images:+,}{ \"filename\": \"$scale.png\", \"idiom\": \"tv\", \"scale\": \"${scale}x\" }"
    done
    echo "{ \"images\": [$images], $info }" | jq . >"$folder/Contents.json"
  done
}

tvos_default() {
  local set="$root/apple/tvOS/Assets.xcassets/AppIcon.brandassets"
  imagestack "$default" "$set/App Icon.imagestack" 400 240 "1 2"
  imagestack "$default" "$set/App Icon - App Store.imagestack" 1280 768 1
  wide "$default" all 1920 720 "$set/Top Shelf Image.imageset/shelf.png"
  wide "$default" all 3840 1440 "$set/Top Shelf Image.imageset/shelf@2x.png"
  wide "$default" all 2320 720 "$set/Top Shelf Image Wide.imageset/wide.png"
  wide "$default" all 4640 1440 "$set/Top Shelf Image Wide.imageset/wide@2x.png"
}

# The default icon has its own places: the Apple apps, the Windows program and the web page.
default_icon() {
  render "$default"
  rm -rf "$root/apple/AppIcon.icon"
  compose "$default" "$root/apple/AppIcon.icon"
  tvos_default
  mkdir -p "$root/crates/da-viewer/icon"
  for side in 16 32 64 128 256; do
    resize "$default" "$side" "$root/crates/da-viewer/icon/$side.png"
  done
  resize "$default" 192 "$root/web/favicon.png"
  ico "$root/web/favicon.ico" "$root/crates/da-viewer/icon/16.png" "$root/crates/da-viewer/icon/32.png"
  resize "$default-square" 180 "$root/web/apple-touch-icon.png"
}

one() {
  local name="$1"
  render "$name"
  mkdir -p "$root/crates/da-app-icon/pictures"
  resize "$name" 256 "$root/crates/da-app-icon/pictures/$name.png"
  [ "$name" != "$default" ] || return 0
  ios "$name"
  # tvOS draws no glass: there, the flat icon is the same as the leather one.
  [ ! -f "$sources/$name/icon.json" ] ||
    imagestack "$name" "$root/apple/tvOS/Assets.xcassets/$name.imagestack" 400 240 "1 2"
}

if [ "${1:-}" = --one ]; then
  one "$2"
  exit
fi
if [ $# -eq 0 ]; then
  default_icon
  set -- $(cd "$sources" && ls -d */ | tr -d /)
fi
printf '%s\n' "$@" | xargs -P 4 -n 1 "$0" --one
echo "da-icons: made $# icons"
