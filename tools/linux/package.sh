#!/usr/bin/env bash
# Builds the Linux program (crate da-viewer) with SDL3 in it, for computers without SDL3, and
# puts it in target/linux/package as a tar.gz file and as an AppImage, for the architecture of
# this computer. The program needs the C library of the build system or a later one, so the CI
# (.github/workflows/ci.yml) runs this script in an old Debian; the packages that it installs
# there are the ones that the script needs. The arguments go to `cargo build`.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
architecture="$(uname -m)"
name="Desktop-Stories-linux-$architecture"
id=is.llu.desktop-stories
package="$root/target/linux/package"
tools="$root/target/linux/tools"

# The versions are fixed: a new version needs its new checksums (the "digest" of each file in
# https://api.github.com/repos/AppImage/appimagetool/releases and …/type2-runtime/releases).
appimagetool=1.9.1
runtime=20251108
case "$architecture" in
  x86_64)
    appimagetool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
  aarch64)
    appimagetool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
  *) echo "package.sh: no AppImage tools for $architecture" >&2; exit 1 ;;
esac

# download FILE CHECKSUM URL
download() {
  if ! echo "$2  $tools/$1" | sha256sum --check --status 2>/dev/null; then
    curl --fail --silent --show-error --location --output "$tools/$1" "$3"
    echo "$2  $tools/$1" | sha256sum --check --quiet
  fi
  chmod +x "$tools/$1"
}

rm -rf "$package"
folder="$package/$name"
mkdir -p "$folder" "$tools"
PREFIX="$folder" "$root/tools/linux/install.sh" --features static-sdl "$@"
program="$folder/bin/desktop-stories"
entry="$folder/share/applications/$id.desktop"
install -m 644 "$root/crates/da-viewer/linux/$id.desktop" "$entry"
install -m 644 "$root/LICENSE" "$root/COPYING" "$folder"
strip "$program"
if readelf --dynamic "$program" | grep -i 'NEEDED.*sdl' >&2; then
  echo "package.sh: the program needs the SDL library of the system" >&2
  exit 1
fi
echo "the program needs: $(readelf --dynamic "$program" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')"
echo "and $(readelf --version-info "$program" | grep --only-matching 'GLIBC_[0-9.]*' | sort --version-sort | tail -n 1) or later"
tar --create --gzip --owner=0 --group=0 --directory "$package" --file "$package/$name.tar.gz" "$name"

github=https://github.com/AppImage
download appimagetool "$appimagetool_sum" \
  "$github/appimagetool/releases/download/$appimagetool/appimagetool-$architecture.AppImage"
download runtime "$runtime_sum" \
  "$github/type2-runtime/releases/download/$runtime/runtime-$architecture"
app="$package/AppDir"
mkdir "$app"
cp -R "$folder" "$app/usr"
cp "$entry" "$app/$id.desktop"
cp "$root/crates/da-viewer/icon/256.png" "$app/$id.png"
ln -s usr/bin/desktop-stories "$app/AppRun"
# The tool is an AppImage too: without FUSE (a container), it unpacks itself.
ARCH="$architecture" APPIMAGE_EXTRACT_AND_RUN=1 "$tools/appimagetool" \
  --runtime-file "$tools/runtime" "$app" "$package/$name.AppImage"
rm -rf "$folder" "$app"
ls -l "$package"
