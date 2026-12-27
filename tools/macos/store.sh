#!/bin/bash
# Antarjāla for TestFlight and the Mac App Store: the app and its installer package. It uploads nothing.
#   tools/macos/store.sh [<out-dir>]    a trial without any account: signed ad hoc, the package unsigned
#   SIGN=<"Apple Distribution: …"> INSTALLER=<"3rd Party Mac Developer Installer: …"> PROFILE=<file.provisionprofile> tools/macos/store.sh
#     signed for the store, with certificates and a Mac App Store profile that are already on this Mac. All three or none.
#   APP_BRAND=jnanadvara makes Jñānadvāra.
#   BUILD=<n> is the build number, which must go up with each upload; by default the count of commits.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); R=$(cd "$H/../.." && pwd); OWN=macos; . "$R/os/brand.sh"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$RUST}
O=${1:-$RUST/store}; A=$O/$PLAIN.app; ID=$APP_ID; export ID
export BUILD=${BUILD:-$(git -C "$R" rev-list --count HEAD)}
wrong() { echo "$1" >&2; exit 1; }
if [ -n "${SIGN:-}${INSTALLER:-}${PROFILE:-}" ]; then
  [ -n "${SIGN:-}" ] && [ -n "${INSTALLER:-}" ] && [ -f "${PROFILE:-}" ] || wrong "SIGN, INSTALLER and PROFILE go together."
  # What is sent must be a commit, or nobody can tell later what was in it.
  [ -z "$(git -C "$R" status --porcelain)" ] || wrong "Commit your changes first."
fi
export MACOSX_DEPLOYMENT_TARGET=$(sed -n 's/^MACOSX_DEPLOYMENT_TARGET = //p' "$R/os/macos.properties")
# Without the default features none of Apple's private names is in it.
(cd "$R" && cargo build -q --locked --release --no-default-features)
mkdir -p "$O"; rm -f "$O"/$PLAIN*.pkg; bash "$H/package.sh" "$R" "$O" > /dev/null

says() { /usr/libexec/PlistBuddy -c "Print :$1" "$A/Contents/Info.plist"; }
V=$(says CFBundleShortVersionString)
[ "$(says CFBundleVersion)" = "$BUILD" ] || wrong "The app says another build number than $BUILD."
! nm -u "$A/Contents/MacOS/$SMALL" | grep -E '_(CGS|SLS)' || wrong "Apple's private names are in it."
if [ -z "${SIGN:-}" ]; then
  P=$O/$PLAIN-$V-$BUILD-unsigned.pkg; productbuild --component "$A" /Applications "$P" > /dev/null
  echo "$NAME $V ($BUILD), a trial only: $P"; exit
fi

# The store wants the profile inside, and the app to name itself and its team as the profile does.
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
openssl smime -inform der -verify -noverify -in "$PROFILE" -out "$W/profile.plist" 2> /dev/null || wrong "The profile can't be read."
of() { /usr/libexec/PlistBuddy -c "Print :$1" "$W/profile.plist"; }
APP=$(of Entitlements:com.apple.application-identifier); TEAM=$(of TeamIdentifier:0)
[ "$APP" = "$TEAM.$ID" ] || wrong "The profile is for another app."
! of ProvisionedDevices > /dev/null 2>&1 || wrong "The profile is for named Macs, not for the store."
cp "$H/entitlements.plist" "$W/e.plist"
/usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $APP" -c "Add :com.apple.developer.team-identifier string $TEAM" "$W/e.plist"
cp "$PROFILE" "$A/Contents/embedded.provisionprofile"; xattr -cr "$A"
codesign --force --sign "$SIGN" --entitlements "$W/e.plist" --options runtime "$A"; codesign --verify --strict "$A"
P=$O/$PLAIN-$V-$BUILD.pkg; productbuild --component "$A" /Applications --sign "$INSTALLER" "$P" > /dev/null; pkgutil --check-signature "$P" > /dev/null
echo "$NAME $V ($BUILD), signed, not uploaded: $P"
