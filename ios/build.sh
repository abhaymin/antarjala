#!/bin/bash
# The iPhone proof, for the simulator. On a Mac with Xcode and Rust:  ios/build.sh [--selftest]
# ponytail: swiftc and no Xcode project, which signing for a real iPhone will need.
set -e
H=$(cd "$(dirname "$0")" && pwd); O=$H/build/Antarjala.app; T=aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=17.0
rustup target add $T
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target $T --crate-type staticlib)
rm -rf "$O"; mkdir -p "$O"; cp "$H/Info.plist" "$O/"
D=(); [ "${1:-}" = --selftest ] && D=(-D SELFTEST)
xcrun -sdk iphonesimulator swiftc -O -swift-version 5 -target arm64-apple-ios17.0-simulator -module-name Antarjala \
  "${D[@]}" -import-objc-header "$H/core.h" "$H"/*.swift \
  "$H/../target/$T/release/libantarjala_core.a" -o "$O/Antarjala"
codesign -s - "$O"
echo "$O"
