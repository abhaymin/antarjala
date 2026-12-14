#!/bin/bash
# Antarjāla on a real iPhone, signed with the account that Xcode is signed in to.
#   TEAM=<team id> [ID=<app identifier>] ios/device.sh [<device id, to install on it>]
#   Device ids: xcrun devicectl list devices
set -e
H=$(cd "$(dirname "$0")" && pwd); B=$H/build/device; : "${TEAM:?the Apple team id}"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
rustup target add aarch64-apple-ios
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target aarch64-apple-ios --crate-type staticlib)
xcodebuild -project "$H/Antarjala.xcodeproj" -target Antarjala -configuration Release -sdk iphoneos -allowProvisioningUpdates \
  SYMROOT="$B" OBJROOT="$B/obj" DEVELOPMENT_TEAM="$TEAM" PRODUCT_BUNDLE_IDENTIFIER="${ID:-antarjala.phone}" build | tail -40
[ "${PIPESTATUS[0]}" = 0 ]
A=$B/Release-iphoneos/Antarjala.app; codesign --verify --strict "$A"; echo "$A"
[ -z "${1:-}" ] || xcrun devicectl device install app --device "$1" "$A"
