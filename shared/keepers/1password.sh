#!/bin/sh
# Not offered in Settings: a draft, not yet run against the real program.
# 1Password through the official `op` CLI (v2), for Antarjāla and Jñānadvāra.
# Protocol (SPEC.md "Password managers"): list <url> | get <id> | code <id> | save <url> <user> [id] | unlock.
set -u
command -v op >/dev/null 2>&1 || exit 4
signed_in() { op whoami >/dev/null 2>&1; }
case "${1:-}" in
  list)
    signed_in || exit 3
    op item list --categories Login --format json 2>/dev/null || exit 3 ;;
  get)
    signed_in || exit 3
    op item get -- "$2" --fields password --reveal 2>/dev/null ;;
  code)
    signed_in || exit 3
    op item get -- "$2" --otp 2>/dev/null ;;
  unlock)
    exec op signin ;;
  save)
    signed_in || exit 3
    IFS= read -r pass || [ -n "$pass" ] || exit 2
    if [ -n "${4:-}" ]; then
      op item edit -- "$4" "password=$pass" >/dev/null
    else
      host=${2#*://}; host=${host%%/*}
      op item create --category=login --title="$host" --url="$2" "username=$3" "password=$pass" >/dev/null
    fi ;;
  *) exit 2 ;;
esac
