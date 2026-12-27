#!/bin/bash
# The iPhone proof, for the simulator. On a Mac with Xcode and Rust:  ios/build.sh [--selftest]
# For a real iPhone, whose signing needs the Xcode project: ios/device.sh
set -e
H=$(cd "$(dirname "$0")" && pwd); O=$H/build/Antarjala.app; T=aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=17.0
rustup target add $T
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target $T --crate-type staticlib)
# The build number: BUILD=<n>, or by default the count of commits, which only goes up.
N=${BUILD:-$(git -C "$H" rev-list --count HEAD)}
# The version every system shares.
V=$(sed -n 's/^MARKETING_VERSION = //p' "$H/../os/app.properties"); : "${V:?no MARKETING_VERSION in os/app.properties}"
rm -rf "$O"; mkdir -p "$O"; cp "$H/PrivacyInfo.xcprivacy" "$O/"
sed -e 's/$(PRODUCT_BUNDLE_IDENTIFIER)/com.abhaymenon.antarjala/' -e "s/\$(CURRENT_PROJECT_VERSION)/$N/" -e "s/\$(MARKETING_VERSION)/$V/" "$H/Info.plist" > "$O/Info.plist"
xcrun actool "$H/Assets.xcassets" --compile "$O" --platform iphonesimulator --minimum-deployment-target 17.0 --target-device iphone \
  --app-icon AppIcon --output-partial-info-plist "$H/build/icon.plist" > /dev/null
/usr/libexec/PlistBuddy -c "Merge $H/build/icon.plist" "$O/Info.plist" > /dev/null
# A simulator app says who it is in a section of its own, as Xcode has it: without one the Keychain takes nothing from it.
cat > "$H/build/simulated.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>application-identifier</key><string>SIMULATOR.com.abhaymenon.antarjala</string></dict></plist>
P
D=(); [ "${1:-}" = --selftest ] && D=(-D SELFTEST)
xcrun -sdk iphonesimulator swiftc -O -swift-version 5 -target arm64-apple-ios17.0-simulator -module-name Antarjala \
  "${D[@]}" -import-objc-header "$H/core.h" "$H"/*.swift \
  "$H/../target/$T/release/libantarjala_core.a" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker "$H/build/simulated.plist" -o "$O/Antarjala"
codesign -s - "$O"
echo "$O"
