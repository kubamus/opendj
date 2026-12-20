#!/bin/sh
# Builds openDJ Lite for the Mac App Store around a binary built with
# `--features lite`, and packages it as dist/openDJ-Lite.pkg for App Store
# Connect. Usage: scripts/bundle-macos-appstore.sh BINARY VERSION BUILD
# VERSION is the marketing version (e.g. 0.9.7); BUILD a number that grows
# with every upload (the workflow's run number).
#
# Signing needs, in the keychain, the "Apple Distribution" and "3rd Party Mac
# Developer Installer" (Mac Installer Distribution) identities, and the Mac
# App Store provisioning profile at $APPSTORE_PROFILE. See
# docs/macos-signing.md. Without a profile it makes a test build instead,
# dist/openDJ-Lite-macos.zip: signed with $MACOS_SIGN_IDENTITY (Developer
# ID, for the nightly) when that is set, otherwise ad-hoc.
set -eu
binary=$1
version=$2
build=$3

bundle=dist/openDJ\ Lite.app
app="$bundle/Contents"
rm -rf "$bundle" dist/openDJ-Lite.pkg
mkdir -p "$app/MacOS" "$app/Resources/controllers"
cp "$binary" "$app/MacOS/opendj"
# The plugin helper, only in a Lite built with `lite-au` (Audio Units in the
# sandbox; a manual Release run with "lite_au" ticked): LITE_PLUGIN_HOST
# names it. Without it, Lite hosts no plugins.
helper="$app/MacOS/opendj-plugin-host"
if [ -n "${LITE_PLUGIN_HOST:-}" ]; then
  cp "$LITE_PLUGIN_HOST" "$helper"
fi
# Signs the helper first, on its own, so it inherits Lite's sandbox.
sign_helper() {
  if [ -f "$helper" ]; then
    codesign --force "$@" --entitlements res/macos/lite-plugin-host.entitlements "$helper"
  fi
}
# Only openDJ's own controller
# mappings, listed in res/macos/lite-controllers.txt (no Mixxx mappings).
if [ -f res/macos/lite-controllers.txt ]; then
  grep -v '^#' res/macos/lite-controllers.txt | grep -v '^$' | while IFS= read -r f; do
    mkdir -p "$(dirname "$app/Resources/controllers/$f")"
    cp "res/controllers/$f" "$app/Resources/controllers/$f"
  done
  # Lite's own mappings (its DDJ-FLX4, and the standard mappings made from
  # device files by scripts/generate-lite-mappings.py), which the full app
  # doesn't ship, and the device files version 2 mappings are written for.
  find res/macos/lite -maxdepth 1 -type f -exec cp {} "$app/Resources/controllers/" \;
  cp res/macos/lite/mappings/*.opendj-mapping "$app/Resources/controllers/"
  cp -R res/controllers/devices "$app/Resources/controllers/devices"
  # Under the name every mapping loads first.
  cp res/macos/lite-common-controller-scripts.js \
    "$app/Resources/controllers/common-controller-scripts.js"
fi
# Credits under About openDJ Lite: the source, and Slint's attribution,
# which its royalty-free licence asks for.
cp res/macos/lite-Credits.html "$app/Resources/Credits.html"
if [ -d res/demo ]; then cp -R res/demo "$app/Resources/demo"; fi

icons=dist/openDJ-Lite.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size res/macos/opendj-1024.png --out "$icons/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) res/macos/opendj-1024.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Resources/openDJ.icns"

cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>openDJ Lite</string>
  <key>CFBundleDisplayName</key><string>openDJ Lite</string>
  <key>CFBundleIdentifier</key><string>app.opendj.lite</string>
  <key>CFBundleExecutable</key><string>opendj</string>
  <key>CFBundleIconFile</key><string>openDJ</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$build</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>openDJ Lite plays your microphone and other inputs through the mixer.</string>
  <key>ITSAppUsesNonExemptEncryption</key><false/>
</dict>
</plist>
PLIST

# The App Store wants the profile inside the app and everything signed with
# Apple Distribution (no hardened runtime or timestamp needed).
if [ -n "${APPSTORE_PROFILE:-}" ]; then
  cp "$APPSTORE_PROFILE" "$app/embedded.provisionprofile"
  # The App Store (and TestFlight) want the app's identifier and team signed
  # in, matching the profile's (ITMS-90886), so they are added from the
  # profile to a copy of the entitlements. Only here: without the profile,
  # an application identifier would stop the test build from opening.
  profile=$(mktemp)
  entitlements=$(mktemp)
  security cms -D -i "$APPSTORE_PROFILE" > "$profile"
  app_id=$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.application-identifier' "$profile")
  team_id=$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.developer.team-identifier' "$profile")
  cp res/macos/lite.entitlements "$entitlements"
  /usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $app_id" "$entitlements"
  /usr/libexec/PlistBuddy -c "Add :com.apple.developer.team-identifier string $team_id" "$entitlements"
  sign_helper --sign "Apple Distribution"
  codesign --force --sign "Apple Distribution" \
    --entitlements "$entitlements" "$bundle"
  rm "$profile" "$entitlements"
  # Fail here, not in App Store Connect, if they didn't make it in.
  codesign -d --entitlements - "$bundle" 2>/dev/null | grep -q "$app_id"
  codesign --verify --strict --verbose=2 "$bundle"
  productbuild --component "$bundle" /Applications \
    --sign "3rd Party Mac Developer Installer" dist/openDJ-Lite.pkg
else
  if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
    # A test build to download (the nightly): Developer ID with the
    # hardened runtime, ready for notarization, sandbox on as in the Store.
    sign_helper --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY"
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" \
      --entitlements res/macos/lite.entitlements "$bundle"
    codesign --verify --strict --verbose=2 "$bundle"
  else
    # Unsigned try-out: ad-hoc signed with the sandbox on, to see what the
    # sandbox blocks before an upload.
    sign_helper --sign -
    codesign --force --sign - --entitlements res/macos/lite.entitlements "$bundle"
  fi
  rm -f dist/openDJ-Lite-macos.zip
  (cd dist && ditto -c -k --keepParent "openDJ Lite.app" openDJ-Lite-macos.zip)
fi
