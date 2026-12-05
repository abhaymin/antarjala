#!/bin/bash
# Screenshot one port in one board's pose, cropped to the 1280×820 the board shows.
#   tools/match/shoot.sh rs|v <board>        → tools/match/shots/<board>-<port>.png
# Uses spectacle and xwininfo only (never xdotool). Kills only the process it started.
set -e
M=$(cd "$(dirname "$0")" && pwd); ROOT=$(cd "$M/../../.." && pwd)
port=$1; board=$2; mkdir -p "$M/shots"
H=$(mktemp -d); cp -r "$M/seeds/$board/." "$H/"
sed -i "s|@SEEDS@|$M/seeds/$board|g" "$H"/*.json
case $port in
  rs) BIN=$ROOT/antarjala/target/release/antarjala; CLASS='("antarjala" "antarjala")'; IN=20 ;;
  v)  BIN=$ROOT/jnanadvara/jnanadvara; CLASS='("jnanadvara" "jnanadvara")'; IN=46 ;;
esac
SEARCH_HOME=$H SEARCH_POSE=${POSE:-} "$BIN" >"$M/shots/$board-$port.log" 2>&1 & pid=$!
sleep ${WAIT:-7}
W=$(xwininfo -root -tree | grep -F "$CLASS" | grep -E '1320x860|1370x910' | head -1)
ABS=$(echo "$W" | grep -oE '\+-?[0-9]+\+-?[0-9]+' | tail -1); X=$(echo $ABS | cut -d+ -f2); Y=$(echo $ABS | cut -d+ -f3)
spectacle -b -n -f -o "$H/screen.png" 2>/dev/null; sleep 1.5
convert "$H/screen.png" -crop 1280x820+$((X+IN))+$((Y+IN)) +repage "$M/shots/$board-$port.png"
kill $pid 2>/dev/null; wait $pid 2>/dev/null || true; rm -rf "$H"
echo "$M/shots/$board-$port.png"
