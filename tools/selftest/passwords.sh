#!/bin/bash
# Runs passwords.test against a test Vaultwarden through rbw.
#   RBW_ENV=<file exporting rbw's XDG dirs> tools/selftest/passwords.sh <binary> <out-dir>
# rbw must already be logged in to the test server and unlocked; never point this at your own vault.
set -u
D=$(cd "$(dirname "$0")" && pwd); B=$1; R=$2
. "${RBW_ENV:?set RBW_ENV to the test rbw environment}"
rbw unlocked || { echo "rbw is locked"; exit 1; }
# A fresh carol for the page, and no dave yet.
for id in $(rbw list --raw | tr -d '\n ' | grep -o '"id":"[^"]*","name":"127.0.0.1","user":"\(carol\|dave\)"' | cut -d'"' -f4); do rbw remove "$id"; done
printf 'pw-carol\n' | sh "$D/../../shared/keepers/rbw.sh" save http://127.0.0.1:8765/ carol || exit 1
rbw sync
( cd "$D/login" && exec python3 -m http.server 8765 --bind 127.0.0.1 ) >/dev/null 2>&1 & SERVER=$!
trap 'kill $SERVER' EXIT
sleep 1
TEST=passwords bash "$D/run-linux.sh" "$B" "$R" antarjala
cat "$R/report.txt"
