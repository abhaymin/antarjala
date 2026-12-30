#!/bin/bash
# Passwords kept in the app itself are never lost to a key that can't be read. Needs an emulator's root.
#   tools/selftest/phone-vault.sh <apk> <out-dir> <serial>
set -u
D=$(cd "$(dirname "$0")" && pwd); A="${ADB:-$HOME/Android/Sdk/platform-tools/adb} -s $3"
P=$(sed -n "s/^APPLICATION_ID = //p" "$D/../../os/$([ "${APP_BRAND:-}" = jnanadvara ] && echo jnanadvara || echo android).properties"); bad=0
run() { printf '%s\n' "$2" > "$D/tmp-$1.test"; KEEP=${3:-} TEST=tmp-$1.test LIMIT=100 bash "$D/run-android.sh" "$APK" "$O/$1" "$S" || bad=1; rm -f "$D/tmp-$1.test"; }
APK=$1; O=$2; S=$3; mkdir -p "$O"
In='tap menu
choose Settings
choose Passwords'
run saved "expect shield ready
$In
choose Show
choose Add login
fill https://example.org | Example | someone | not-a-real-one
choose Save
wait 800
choose Back
mark one
choose Master password
fill first words here
choose Save
expect note Master password updated
choose Lock
wait 500
choose Master password
fill wrong words here
choose Save
wait 2500
expect pressable Master password
choose Master password
fill first words here
choose Save
expect note Master password updated
mark removed"
V=$($A shell "find /data/data/$P -name vault.enc" | tr -d '\r'); echo "vault: $V"
sum() { $A shell "sha256sum $V" | cut -c1-16; }
# The app starts again with the kept key alone.
run again "expect shield ready
$In
expect pressable Master password
mark again" 1
before=$(sum); $A shell am force-stop $P; $A shell "rm /data/data/$P/shared_prefs/antarjala_vault.xml"
run closed "expect shield ready
$In
wait 1000
expect pressable Lock
mark closed" 1
[ "$before" = "$(sum)" ] && echo "PASS the file is as it was" || { echo "FAIL the file changed"; bad=1; }
$A shell "ls /data/data/$P/shared_prefs/antarjala_vault.xml" 2>/dev/null | grep -q xml && { echo "FAIL a new key was made"; bad=1; } || echo "PASS no new key was made"
exit $bad
