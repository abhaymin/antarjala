#!/bin/bash
# Antarjāla on a real iPhone, signed with the account that Xcode is signed in to.
#   [APP_BRAND=jnanadvara] TEAM=<team id> [ID=<app identifier>] [BUILD=<build number>] ios/device.sh [<device id, to install on it>]
#   The build number must go up with each upload; by default it is the count of commits.
#   Device ids: xcrun devicectl list devices
set -e
H=$(cd "$(dirname "$0")" && pwd); R=$H/..; . "$R/os/brand.sh"; B=$H/build$SUB/device; : "${TEAM:?the Apple team id}"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
rustup target add aarch64-apple-ios
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target-dir "$RUST" --target aarch64-apple-ios --crate-type staticlib)
# With a phone named, Xcode also adds it to the account, or the profile would not let it install.
P=(-destination "generic/platform=iOS"); [ -z "${1:-}" ] || P=(-destination "id=$1" -allowProvisioningDeviceRegistration)
xcodebuild -project "$H/Antarjala.xcodeproj" -scheme Antarjala -configuration Release -allowProvisioningUpdates "${P[@]}" \
  SYMROOT="$B" OBJROOT="$B/obj" DEVELOPMENT_TEAM="$TEAM" PRODUCT_BUNDLE_IDENTIFIER="${ID:-$APP_ID}" APP_NAME="$NAME" ASSETCATALOG_COMPILER_APPICON_NAME=$ICON CORE_DIR="$RUST" \
  CURRENT_PROJECT_VERSION="${BUILD:-$(git -C "$H" rev-list --count HEAD)}" build | tail -40
[ "${PIPESTATUS[0]}" = 0 ]
A=$B/Release-iphoneos/Antarjala.app; codesign --verify --strict "$A"; echo "$A"
[ -z "${1:-}" ] || xcrun devicectl device install app --device "$1" "$A"
