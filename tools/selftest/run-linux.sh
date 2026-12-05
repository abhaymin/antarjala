#!/bin/bash
# Runs the full self-test on Linux in a fresh profile, screenshotting each MARK.
#   tools/selftest/run-linux.sh <binary> <out-dir> <window class>
B=$1; R=$2; CLASS=${3:-antarjala}; IN=${4:-20}
rm -rf "$R"; mkdir -p "$R/home"
echo '{"space":0,"spaces":[{"name":"Home","active":1,"tabs":[{"url":"","title":""}]}]}' > "$R/home/session.json"
echo '{"theme":"light","shield":false}' > "$R/home/settings.json"
T=$(cd "$(dirname "$0")" && pwd)/full.test
SEARCH_HOME="$R/home" SEARCH_TEST="$T" timeout 240 "$B" 2>"$R/err.log" | while IFS= read -r line; do
  echo "$line"
  case "$line" in MARK*)
    n=${line#MARK }; sleep 1
    W=$(xwininfo -root -tree | grep -F "(\"$CLASS\" \"$CLASS\")" | grep -E '1320x860|1370x910' | head -1)
    ABS=$(echo "$W" | grep -oE '\+-?[0-9]+\+-?[0-9]+' | tail -1)
    spectacle -b -n -f -o "$R/s.png" 2>/dev/null; sleep 1
    convert "$R/s.png" -crop 1280x820+$(( $(echo $ABS | cut -d+ -f2) + IN ))+$(( $(echo $ABS | cut -d+ -f3) + IN )) +repage "$R/$n.png";;
  esac
done
cp "$R/home/test-report.txt" "$R/report.txt" 2>/dev/null; rm -f "$R/s.png"
