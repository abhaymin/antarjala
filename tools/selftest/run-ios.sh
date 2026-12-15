#!/bin/bash
# Plays phone.test on an iPhone simulator that is open, and keeps a picture at each MARK.
#   ios/build.sh --selftest && [TEST=phone-tabs.test] [KEEP=1, the app and what it saved] [ARGS="-AppleLanguages (ur)"] tools/selftest/run-ios.sh <out-dir>
set -u
R=$1; D=$(cd "$(dirname "$0")" && pwd); P=antarjala.phone; rm -rf "$R"; mkdir -p "$R"
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$D/phone" >/dev/null 2>&1 & WEB=$!
trap 'kill $WEB 2>/dev/null; xcrun simctl terminate booted $P 2>/dev/null' EXIT
[ -n "${KEEP:-}" ] || xcrun simctl uninstall booted $P 2>/dev/null
xcrun simctl install booted "$D/../../ios/build/Antarjala.app" || exit 1
export SIMCTL_CHILD_SCRIPT=$D/${TEST:-phone.test}
while IFS= read -r line; do
  line=${line%$'\r'}
  case "$line" in
    PASS*|FAIL*|TIME*|MEMORY*|PLACE*) echo "$line" | tee -a "$R/report.txt";;
    LAYOUT*) N=${line#LAYOUT }; while IFS= read -r l; do l=${l%$'\r'}; [ "$l" = END ] && break; echo "$l" >> "$R/$N.layout"; done;;
    MARK*) sleep 1; xcrun simctl io booted screenshot "$R/${line#MARK }.png" >/dev/null 2>&1;;
    DONE*) echo "$line" | tee -a "$R/report.txt"; break;;
  esac
done < <(xcrun simctl launch --console-pty booted $P ${ARGS:-} 2>&1)
grep -q "DONE.* 0 failed" "$R/report.txt"
