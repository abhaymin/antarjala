#!/bin/bash
# WebKit for Android: Igalia's WPE Android at one commit, with wpe.patch on top, built into libs/wpeview.aar.
#   android/wpe.sh [checkout]      (needs JDK 17, python3 and, under ~/Android/Sdk, the NDK that commit names)
set -e
H=$(cd "$(dirname "$0")" && pwd); W=$(realpath -m "${1:-$H/../../wpe-android}"); C=d640b64543da9e1d04ec8ad723cf862425d7c2a4
if [ ! -d "$W" ]; then
  git clone -q https://github.com/Igalia/wpe-android "$W"
  git -C "$W" checkout -q $C
  git -C "$W" apply "$H/wpe.patch"
  for a in x86_64 arm64; do (cd "$W" && python3 tools/scripts/bootstrap.py --arch $a); done
fi
echo "sdk.dir=${ANDROID_HOME:-$HOME/Android/Sdk}" > "$W/local.properties"
export JAVA_TOOL_OPTIONS="-Djava.net.preferIPv4Stack=true ${JAVA_TOOL_OPTIONS:-}"
# installQATools would put their code checkers into the system's Python.
(cd "$W" && ./gradlew :wpeview:assembleRelease -x installQATools -q)
mkdir -p "$H/libs"; cp "$W/wpeview/build/outputs/aar/wpeview-release.aar" "$H/libs/wpeview.aar"
