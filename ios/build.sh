#!/bin/bash
# The iPhone proof, for the simulator. On a Mac with Xcode and Rust:  [APP_BRAND=jnanadvara] ios/build.sh [--selftest]
# For a real iPhone, whose signing needs the Xcode project: ios/device.sh
set -e
H=$(cd "$(dirname "$0")" && pwd); R=$H/..; . "$R/os/brand.sh"; B=$H/build$SUB; O=$B/Antarjala.app; T=aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=17.0
rustup target add $T
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target-dir "$RUST" --target $T --crate-type staticlib)
# The build number: BUILD=<n>, or by default the count of commits, which only goes up.
N=${BUILD:-$(git -C "$H" rev-list --count HEAD)}
# The version every system shares.
V=$(sed -n 's/^MARKETING_VERSION = //p' "$H/../os/app.properties"); : "${V:?no MARKETING_VERSION in os/app.properties}"
rm -rf "$O"; mkdir -p "$O"; cp "$H/PrivacyInfo.xcprivacy" "$O/"
sed -e 's/$(PRODUCT_BUNDLE_IDENTIFIER)/'"$APP_ID/" -e "s/\$(CURRENT_PROJECT_VERSION)/$N/" -e "s/\$(MARKETING_VERSION)/$V/" -e "s/\$(APP_NAME)/$NAME/" "$H/Info.plist" > "$O/Info.plist"
xcrun actool "$H/Assets.xcassets" --compile "$O" --platform iphonesimulator --minimum-deployment-target 17.0 --target-device iphone \
  --app-icon $ICON --output-partial-info-plist "$B/icon.plist" > /dev/null
/usr/libexec/PlistBuddy -c "Merge $B/icon.plist" "$O/Info.plist" > /dev/null
# A simulator app says who it is in a section of its own, as Xcode has it: without one the Keychain takes nothing from it.
cat > "$B/simulated.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>application-identifier</key><string>SIMULATOR.$APP_ID</string></dict></plist>
P
D=(); [ "${1:-}" = --selftest ] && D=(-D SELFTEST)
xcrun -sdk iphonesimulator swiftc -O -swift-version 5 -target arm64-apple-ios17.0-simulator -module-name Antarjala \
  "${D[@]}" -import-objc-header "$H/core.h" "$H"/*.swift \
  "$RUST/$T/release/libantarjala_core.a" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker "$B/simulated.plist" -o "$O/Antarjala"
codesign -s - "$O"
echo "$O"
