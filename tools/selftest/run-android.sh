#!/bin/bash
# Plays phone.test on a phone or emulator, and pulls a picture at each MARK.
#   [TEST=phone-tabs.test] [KEEP=1, the app and what it saved] [PORTS="more of this computer's ports the test needs"] tools/selftest/run-android.sh <apk> <out-dir> [serial]
#   APP_BRAND=jnanadvara for a Jñānadvāra build.
#   (needs adb, python3; `kill` needs an emulator's root). The runs after the script are phone.test's own.
set -u
APK=$1; R=$2; D=$(cd "$(dirname "$0")" && pwd)
A=${ADB:-$HOME/Android/Sdk/platform-tools/adb}; [ -n "${3:-}" ] && A="$A -s $3"
P=$(sed -n "s/^APPLICATION_ID = //p" "$D/../../os/$([ "${APP_BRAND:-}" = jnanadvara ] && echo jnanadvara || echo android).properties"); rm -rf "$R"; mkdir -p "$R"
python3 -I "$D/serve.py" 8765 "$D/phone" >/dev/null 2>&1 & WEB=$!
trap 'kill $WEB 2>/dev/null' EXIT
$A root >/dev/null 2>&1; $A wait-for-device
if [ -n "${KEEP:-}" ]; then $A shell am force-stop $P; else $A uninstall $P >/dev/null 2>&1; $A install -r "$APK" >/dev/null || exit 1; fi
for p in 8765 ${PORTS:-}; do $A reverse tcp:$p tcp:$p >/dev/null; done
[ -n "${NIGHT:-}" ] && $A shell cmd uimode night "$NIGHT" >/dev/null
# An emulator takes the computer's keyboard for its own, and then keeps the one on its screen away.
[ "$($A shell getprop ro.boot.qemu)" = 1 ] && $A shell settings put secure show_ime_with_hard_keyboard 1
$A shell input keyevent HOME; sleep 2   # another app's open keyboard would shift the first layout
$A logcat -c
$A shell "am start -W -n $P/antarjala.phone.MainActivity --es script '$(sed "s/'/'\\\\''/g" "$D/${TEST:-phone.test}")'" </dev/null >/dev/null
while IFS= read -r line; do
  case "$line" in
    PASS*|FAIL*|DONE*) echo "$line" | tee -a "$R/report.txt";;
    TAP*) $A shell input tap ${line#TAP } </dev/null;;
    TYPE*) $A shell input text "'${line#TYPE }'" </dev/null;;
    "KEY tap "*) $A shell input tap ${line#KEY tap } </dev/null;;   # a finger on the page, in the screen's own points
    "KEY enter") $A shell input keyevent 66 </dev/null;;
    "KEY back") $A shell input keyevent 4 </dev/null;;
    KILL*) $A shell "kill -9 \$(ps -A -o PID,NAME | grep -i webprocess | awk '{print \$1}')" </dev/null;;   # private tabs have a process of their own
    MARK*) m=${line#MARK }
      # The plain page is white by day and by night, and black once darkened: the pixel itself, for up to 3 seconds.
      case $m in light) want=white;; dark-page) want=black;; *) want=;; esac
      for i in 1 2 3 4 5 6; do
        sleep 0.5; $A exec-out screencap -p </dev/null > "$R/$m.png"
        [ -z "$want" ] && [ $i = 2 ] && break
        [ -n "$want" ] && [ "$(convert "$R/$m.png" -gravity center -crop 1x1+0+0 +repage -fill none +opaque $want -format '%[fx:a]' info:)" = 1 ] && break
      done
      [ -n "$want" ] && { [ $i -lt 6 ] && echo "PASS $m is $want" || echo "FAIL $m is not $want"; } | tee -a "$R/report.txt";;
  esac
  case "$line" in DONE*|"FATAL EXCEPTION"*) break;; esac
done < <(exec timeout "${LIMIT:-300}" $A logcat -s AntarjalaTest:I AndroidRuntime:E -v raw </dev/null)
kill $! 2>/dev/null
if [ -z "${TEST:-}" ]; then
# A name too long for the bar shows its end, which says whose site it is.
$A shell "am start -n $P/antarjala.phone.MainActivity -a android.intent.action.VIEW -d http://a-very-long-name-that-cannot-fit.in-the-bar.of-a-phone.fieldnotes.invalid/ --es script 'expect ends .fieldnotes.invalid'" >/dev/null 2>&1
for i in $(seq 35); do sleep 2; n=$($A logcat -d -s AntarjalaTest:I -v raw | grep -c ^DONE); [ "$n" -ge 2 ] && break; done
$A logcat -d -s AntarjalaTest:I -v raw | grep -q "^DONE 1 passed, 0 failed" && echo "PASS a long name shows its end" | tee -a "$R/report.txt" || echo "FAIL a long name hides its end" | tee -a "$R/report.txt"
$A shell input keyevent BACK; sleep 2
# The loading line: there while a page is on its way (an address that never answers), gone once it is in.
# (The number of the run is counted from the start; the lines below each add one.)
once() {   # <address> <script> <run number> <said if it holds> <said if not>
  $A shell "am start -n $P/antarjala.phone.MainActivity -a android.intent.action.VIEW -d $1 --es script '$2'" >/dev/null 2>&1
  for i in $(seq 35); do sleep 2; [ "$($A logcat -d -s AntarjalaTest:I -v raw | grep -c ^DONE)" -ge $3 ] && break; done
  $A logcat -d -s AntarjalaTest:I -v raw | grep ^DONE | sed -n ${3}p | grep -q "1 passed, 0 failed" && echo "PASS $4" || echo "FAIL $5"
}
{ once http://10.255.255.1/ 'expect line on' 2 "the line shows while a page loads" "no line while a page loads"
  once http://127.0.0.1:8765/phone.html 'expect line off' 3 "the line goes once the page is in" "the line stays after the page is in"
} | tee -a "$R/report.txt"
# A change of the app's language makes its screen again, and the page has to be there still. (Android 13 and later.)
if [ "$($A shell getprop ro.build.version.sdk)" -ge 33 ]; then
  $A shell cmd locale set-app-locales $P --locales ur; sleep 3
  $A shell "am start -n $P/antarjala.phone.MainActivity --es script 'expect url 127.0.0.1:8765/phone.html'" >/dev/null 2>&1
  for i in $(seq 35); do sleep 2; n=$($A logcat -d -s AntarjalaTest:I -v raw | grep -c ^DONE); [ "$n" -ge 5 ] && break; done
  $A logcat -d -s AntarjalaTest:I -v raw | grep ^DONE | sed -n 5p | grep -q "1 passed, 0 failed" && echo "PASS the page stays when the language changes" || echo "FAIL the page is lost when the language changes"
  $A shell cmd locale set-app-locales $P --locales "''"
fi | tee -a "$R/report.txt"
fi
sleep 1; $A logcat -d > "$R/logcat.txt"
grep -q "^FAIL" "$R/report.txt" 2>/dev/null && exit 1
grep -q "DONE.* 0 failed" "$R/report.txt" 2>/dev/null || { [ -s "$R/report.txt" ] || echo "no report"; grep -E "E AndroidRuntime|F DEBUG" "$R/logcat.txt" | head -20; exit 1; }
