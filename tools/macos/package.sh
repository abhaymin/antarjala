#!/bin/bash
# tools/macos/package.sh <repo> <out-dir> [ID=<bundle id>] [BUILD=<build number>]: wraps target/release/antarjala in Antarjala.app,
# or with APP_BRAND=jnanadvara target/jnanadvara/release/antarjala in Jnanadvara.app, and signs it ad hoc in the App
# Sandbox (no Apple account), to try the app as the Mac App Store would run it. The store's own: store.sh
set -eu
R=$1; O=$2; H=$(cd "$(dirname "$0")" && pwd); OWN=macos; . "$R/os/brand.sh"; A="$O/$PLAIN.app"
V=$(sed -n 's/^MARKETING_VERSION = //p' "$R/os/app.properties"); : "${V:?no MARKETING_VERSION in os/app.properties}"
rm -rf "$A"; mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp "${CARGO_TARGET_DIR:-$RUST}/release/antarjala" "$A/Contents/MacOS/$SMALL"
I=$(mktemp -d)/a.iconset; mkdir -p "$I"
for s in 16 32 128 256 512; do cp "$R/icons/$SMALL-$s.png" "$I/icon_${s}x${s}.png"; done
cp "$R/icons/$SMALL-32.png" "$I/icon_16x16@2x.png"; cp "$R/icons/$SMALL-64.png" "$I/icon_32x32@2x.png"
cp "$R/icons/$SMALL-256.png" "$I/icon_128x128@2x.png"; cp "$R/icons/$SMALL-512.png" "$I/icon_256x256@2x.png"
# The store wants the largest one too, 1024 across.
L=$R/icons/$SMALL-1024.png; [ -f "$L" ] || L=$R/icons/$SMALL-full.svg
sips -s format png -z 1024 1024 "$L" --out "$I/icon_512x512@2x.png" > /dev/null
iconutil -c icns "$I" -o "$A/Contents/Resources/$PLAIN.icns"
cat > "$A/Contents/Info.plist" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>${ID:-$APP_ID}</string>
<key>CFBundleName</key><string>$PLAIN</string>
<key>CFBundleDisplayName</key><string>$NAME</string>
<key>CFBundleExecutable</key><string>$SMALL</string>
<key>CFBundleIconFile</key><string>$PLAIN</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>${BUILD:-1}</string>
<key>CFBundleSupportedPlatforms</key><array><string>MacOSX</string></array>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
</dict></plist>
PL
codesign --force --sign - --entitlements "$H/entitlements.plist" --options runtime "$A"
codesign -d --entitlements - "$A" 2>/dev/null | grep -o 'com.apple.security[a-z.-]*' | sort -u
echo "$A"
