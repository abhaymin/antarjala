#!/bin/bash
# Plays phone.test on an iPhone simulator that is open, and keeps a picture at each MARK.
#   [APP_BRAND=jnanadvara, for both] ios/build.sh --selftest && [TEST=phone-tabs.test] [KEEP=1, the app and what it saved] [ARGS="-AppleLanguages (ur)"] tools/selftest/run-ios.sh <out-dir>
set -u
D=$(cd "$(dirname "$0")" && pwd); R=$D/../..; . "$R/os/brand.sh"; P=$APP_ID; R=$1; rm -rf "$R"; mkdir -p "$R"
python3 -I "$D/serve.py" 8765 "$D/phone" >/dev/null 2>&1 & WEB=$!
trap 'kill $WEB 2>/dev/null; xcrun simctl terminate booted $P 2>/dev/null' EXIT
[ -n "${KEEP:-}" ] || xcrun simctl uninstall booted $P 2>/dev/null
xcrun simctl install booted "$D/../../ios/build$SUB/Antarjala.app" || exit 1
# The tests are written with Antarjāla's name.
sed "s/Antarjāla/$NAME/g" "$D/${TEST:-phone.test}" > "$R/script.test"
export SIMCTL_CHILD_SCRIPT=$(cd "$R" && pwd)/script.test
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
