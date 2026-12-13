#!/bin/bash
# Runs the full self-test on Linux in a fresh profile, screenshotting each MARK.
# The scripts name things in English, whatever the desktop speaks.
#   tools/selftest/run-linux.sh <binary> <out-dir> <window class>
B=$1; R=$2; CLASS=${3:-antarjala}; IN=${4:-20}
unset LANGUAGE; export LC_ALL=C.UTF-8
rm -rf "$R"; mkdir -p "$R/home"
echo '{"space":0,"spaces":[{"name":"Home","active":1,"tabs":[{"url":"","title":""}]}]}' > "$R/home/session.json"
echo '{"theme":"light","shield":false}' > "$R/home/settings.json"
T=$(cd "$(dirname "$0")" && pwd)/${TEST:-full}.test
SEARCH_HOME="$R/home" SEARCH_TEST="$T" timeout 240 "$B" 2>"$R/err.log" | while IFS= read -r line; do
  echo "$line"
  case "$line" in MARK*)
    n=${line#MARK }; sleep 1
    # 1280x820 is the window without its shadow margin, as it is when nothing composites (Xvfb).
    L=$(xwininfo -root -tree | grep -F "(\"$CLASS\" \"$CLASS\")" | grep -E '1320x860|1370x910|1280x820' | head -1)
    ID=$(echo "$L" | awk '{print $1}'); M=$IN; case "$L" in *1280x820*) M=0;; esac
    # Only this window, read from X (covered or not): nothing else on the screen is captured.
    [ -n "$ID" ] && timeout 10 import -window "$ID" "$R/w.png" && convert "$R/w.png" -crop 1280x820+$M+$M +repage "$R/$n.png";;
  esac
done
cp "$R/home/test-report.txt" "$R/report.txt" 2>/dev/null; rm -f "$R/w.png"
