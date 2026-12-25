#!/bin/sh
# Bitwarden (or a Vaultwarden server) through rbw, for Antarjāla and Jñānadvāra.
# The protocol is SPEC.md's "Password managers": list <url> | get <id> | save <url> <user> [id] | unlock.
# rbw unlocks with its own prompt (pinentry); the browser never sees the master password.
set -u
command -v rbw >/dev/null 2>&1 || exit 4
case "${1:-}" in
  list) rbw unlocked >/dev/null 2>&1 || exit 3; exec rbw list --raw ;;   # id, name, user, uris: no secrets
  get) rbw unlocked >/dev/null 2>&1 || exit 3; exec rbw get -- "$2" ;;
  code) rbw unlocked >/dev/null 2>&1 || exit 3; exec rbw code -- "$2" ;;
  unlock) exec rbw unlock ;;
  save)
    rbw unlocked >/dev/null 2>&1 || exit 3
    # rbw reads the password from stdin when it isn't a terminal: first line the password, the rest notes.
    IFS= read -r pass || [ -n "$pass" ] || exit 2
    if [ -n "${4:-}" ]; then
      notes=$(rbw get -f notes -- "$4") || exit 1
      printf '%s\n%s\n' "$pass" "$notes" | rbw edit -- "$4"
    else
      host=${2#*://}; host=${host%%/*}
      printf '%s\n' "$pass" | rbw add --uri "$2" -- "$host" "$3"
    fi ;;
  *) exit 2 ;;
esac
