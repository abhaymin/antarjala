#!/bin/bash
# Runs the full self-test on Linux in a fresh profile, screenshotting each MARK.
# The scripts name things in English, whatever the desktop speaks.
#   tools/selftest/run-linux.sh <binary> <out-dir> <window class>
B=$1; R=$2; CLASS=${3:-antarjala}; IN=${4:-20}
unset LANGUAGE; export LC_ALL=C.UTF-8
rm -rf "$R"; mkdir -p "$R/home"
echo '{"space":0,"spaces":[{"name":"Home","active":1,"tabs":[{"url":"","title":""}]}]}' > "$R/home/session.json"
echo '{"theme":"light","shield":false}' > "$R/home/settings.json"
# "TEST=one two": the browser is closed after the first and started again in the same profile for the second.
for N in ${TEST:-full}; do
T=$(cd "$(dirname "$0")" && pwd)/$N.test
SEARCH_HOME="$R/home" SEARCH_TEST="$T" timeout ${LIMIT:-240} "$B" 2>"$R/err.log" | while IFS= read -r line; do
  echo "$line"
  case "$line" in MARK*)
    n=${line#MARK }; sleep 1
    # 1280x820 is the window without its shadow margin, as it is when nothing composites (Xvfb).
    L=$(xwininfo -root -tree | grep -F "(\"$CLASS\" \"$CLASS\")" | grep -E '1320x860|1370x910|1280x820' | head -1)
    ID=$(echo "$L" | awk '{print $1}'); C="-crop 1280x820+$IN+$IN +repage"; case "$L" in *1280x820*) C="-crop 1280x820+0+0 +repage";; esac
    # A window the test made another size (`resize`): the whole of it, less its shadow.
    [ -n "$ID" ] || { ID=$(xwininfo -root -tree | grep -F "(\"$CLASS\" \"$CLASS\")" | grep -vE ' (1|10|200)x' | head -1 | awk '{print $1}'); C="-trim +repage"; }
    # Only this window, read from X (covered or not): nothing else on the screen is captured.
    [ -n "$ID" ] && timeout 10 import -window "$ID" "$R/w.png" && convert "$R/w.png" $C "$R/$n.png";;
  esac
done
cat "$R/home/test-report.txt" >> "$R/report.txt" 2>/dev/null
done
rm -f "$R/w.png"
