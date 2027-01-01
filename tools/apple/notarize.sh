#!/usr/bin/env bash
# Signs the macOS apps of `da-apple release macos` with a Developer ID, and gets the notarization
# of Apple for them, so that macOS opens them after a download. Each zip file is replaced:
#
#   tools/apple/notarize.sh Desktop-Stories-macos-*.zip
#
# It needs a "Developer ID Application" certificate in the keychain, and an App Store Connect API
# key: NOTARY_KEY_FILE (the .p8 file), NOTARY_KEY_ID and NOTARY_ISSUER_ID.
#
# It does not print the signature: that has the name and the team ID of the developer, and the
# logs of the CI are public.
set -euo pipefail

[ "$#" -gt 0 ] || { echo "usage: tools/apple/notarize.sh <zip files of the macOS app>" >&2; exit 2; }
: "${NOTARY_KEY_FILE:?}" "${NOTARY_KEY_ID:?}" "${NOTARY_ISSUER_ID:?}"

notary() {
  xcrun notarytool "$@" --key "$NOTARY_KEY_FILE" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID"
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/apps"

for zip in "$@"; do
  folder="$work/apps/$(basename "$zip" .zip)"
  /usr/bin/ditto -x -k "$zip" "$folder"
  /usr/bin/codesign --force --options runtime --timestamp --preserve-metadata=entitlements \
    --sign "${SIGN_IDENTITY:-Developer ID Application}" "$folder"/*.app
  /usr/bin/codesign --verify --strict --deep "$folder"/*.app
done

# One submission has all the apps.
/usr/bin/ditto -c -k "$work/apps" "$work/submission.zip"
notary submit "$work/submission.zip" --wait --timeout 30m --output-format json >"$work/result.json"
id="$(/usr/bin/plutil -extract id raw "$work/result.json")"
status="$(/usr/bin/plutil -extract status raw "$work/result.json")"
echo "notarize.sh: $status"
if [ "$status" != Accepted ]; then
  notary log "$id"
  exit 1
fi

# The ticket goes into the app, so that macOS can check it with no network.
for zip in "$@"; do
  app="$(echo "$work/apps/$(basename "$zip" .zip)"/*.app)"
  xcrun stapler staple -q "$app"
  xcrun stapler validate -q "$app"
  rm "$zip"
  /usr/bin/ditto -c -k --keepParent "$app" "$zip"
done
echo "notarize.sh: signed and notarized $# files"
