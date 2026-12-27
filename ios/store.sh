#!/bin/bash
# Antarjāla for TestFlight and the App Store: the archive, and with a team the signed .ipa. It uploads nothing.
#   ios/store.sh                                        a trial without any account: the archive, unsigned, and checked
#   TEAM=<team id> [NEW_PROFILES=1] ios/store.sh        signed with the account that Xcode is signed in to
#   NEW_PROFILES=1 lets Xcode make what is missing in that account: the app's identifier, a certificate, a profile.
#   APP_BRAND=jnanadvara makes Jñānadvāra.
#   BUILD=<n> is the build number, which must go up with each upload; by default the count of commits.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); R=$H/..; . "$R/os/brand.sh"; B=$H/build$SUB/store; A=$B/Antarjala.xcarchive; T=aarch64-apple-ios
V=$(sed -n 's/^MARKETING_VERSION = //p' "$H/../os/app.properties"); : "${V:?no MARKETING_VERSION in os/app.properties}"
N=${BUILD:-$(git -C "$H" rev-list --count HEAD)}
S=(CODE_SIGNING_ALLOWED=NO); P=()
if [ -n "${TEAM:-}" ]; then
  # What is sent must be a commit, or nobody can tell later what was in it.
  [ -z "$(git -C "$H" status --porcelain)" ] || { echo "Commit your changes first." >&2; exit 1; }
  S=(DEVELOPMENT_TEAM="$TEAM"); [ -z "${NEW_PROFILES:-}" ] || P=(-allowProvisioningUpdates)
fi
export IPHONEOS_DEPLOYMENT_TARGET=17.0
(cd "$H/.." && cargo rustc -q --locked --release -p antarjala-core --lib --target-dir "$RUST" --target $T --crate-type staticlib)
rm -rf "$B"; mkdir -p "$B"
xcodebuild -project "$H/Antarjala.xcodeproj" -scheme Antarjala -configuration Release -destination "generic/platform=iOS" \
  -archivePath "$A" -derivedDataPath "$B/derived" ${P[@]+"${P[@]}"} "${S[@]}" CURRENT_PROJECT_VERSION="$N" \
  PRODUCT_BUNDLE_IDENTIFIER="$APP_ID" APP_NAME="$NAME" ASSETCATALOG_COMPILER_APPICON_NAME=$ICON CORE_DIR="$RUST" archive > "$B/archive.log" 2>&1 \
  || { grep -E 'error:' "$B/archive.log" >&2 || tail -20 "$B/archive.log" >&2; exit 1; }

app=$A/Products/Applications/Antarjala.app
says() { /usr/libexec/PlistBuddy -c "Print :$1" "$app/Info.plist"; }
wrong() { echo "$1" >&2; exit 1; }
[ "$(says CFBundleShortVersionString)" = "$V" ] || wrong "The app says another version than $V."
[ "$(says CFBundleVersion)" = "$N" ] || wrong "The app says another build number than $N."
[ "$(says CFBundleIdentifier)" = "$APP_ID" ] && [ "$(says CFBundleName)" = "$NAME" ] || wrong "The app is not $NAME."
[ -f "$app/PrivacyInfo.xcprivacy" ] || wrong "The privacy manifest is missing."
[ -f "$app/Assets.car" ] || wrong "The icon is missing."
[ "$(lipo -archs "$app/Antarjala")" = arm64 ] || wrong "Not built for a real iPhone."
if [ -z "${TEAM:-}" ]; then echo "$NAME $V ($N), unsigned, a trial only: $A"; exit; fi

cat > "$B/export.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>method</key><string>app-store-connect</string>
<key>destination</key><string>export</string>
<key>teamID</key><string>$TEAM</string>
<key>signingStyle</key><string>automatic</string>
<key>manageAppVersionAndBuildNumber</key><false/>
<key>uploadSymbols</key><true/>
</dict></plist>
P
xcodebuild -exportArchive -archivePath "$A" -exportOptionsPlist "$B/export.plist" -exportPath "$B/export" ${P[@]+"${P[@]}"} > "$B/export.log" 2>&1 \
  || { grep -E 'error:' "$B/export.log" >&2 || tail -20 "$B/export.log" >&2; exit 1; }
echo "$NAME $V ($N), signed, not uploaded: $(ls "$B"/export/*.ipa)"
