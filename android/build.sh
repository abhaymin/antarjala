#!/bin/bash
# The Android app, once wpe.sh has made WebKit: the Rust core, then the app.
#   android/build.sh [arm64-v8a|x86_64] [Debug|Release|Proof]
#   ID=<app name> CODE=<number> android/build.sh arm64-v8a Bundle     what Google Play takes
set -e
H=$(cd "$(dirname "$0")" && pwd); ABI=${1:-arm64-v8a}; T=${2:-Release}; export ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}
case $ABI in arm64-v8a) R=aarch64-linux-android;; x86_64) R=x86_64-linux-android;; *) echo "unknown: $ABI"; exit 1;; esac
NDK_BIN="$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64/bin"
V=$(echo ${R}_LINKER | tr a-z- A-Z_); export CARGO_TARGET_$V="$NDK_BIN/${R}31-clang"
R_US=$(echo $R | tr - _)
export CC_$R_US="$NDK_BIN/${R}31-clang"
export AR_$R_US="$NDK_BIN/llvm-ar"
(cd "$H/.." && cargo rustc -q --release -p antarjala-core --lib --target $R --crate-type cdylib)
L=$H/app/src/main/jniLibs; rm -rf "$L"; mkdir -p "$L/$ABI" "$H/app/src/main/res/drawable-nodpi"
cp "$H/../target/$R/release/libantarjala_core.so" "$L/$ABI/"
cp "$H/../icons/antarjala-256.png" "$H/app/src/main/res/drawable-nodpi/icon.png"
export JAVA_TOOL_OPTIONS="-Djava.net.preferIPv4Stack=true ${JAVA_TOOL_OPTIONS:-}"
G=("${WPE:-$H/../../wpe-android}/gradlew" -p "$H" -Pabi=$ABI -q)
if [ "$T" = Bundle ]; then
  "${G[@]}" :app:bundleRelease -Pid="${ID:?the name the store knows the app by}" -Pcode="${CODE:?a number higher than the last upload}"
  ls -l "$H"/app/build/outputs/bundle/release/*.aab; exit
fi
"${G[@]}" :app:assemble$T
ls -l "$H"/app/build/outputs/apk/$(echo $T | tr A-Z a-z)/*.apk
