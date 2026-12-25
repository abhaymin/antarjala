#!/bin/sh
# Not offered in Settings: a draft, not yet run against the real program.
# KeePassXC through `keepassxc-cli`, for Antarjāla and Jñānadvāra.
# Set KEEPASSXC_DB to your .kdbx path, or keep it at ~/Passwords.kdbx.
# Protocol (SPEC.md "Password managers"): list <url> | get <id> | code <id> | save <url> <user> [id] | unlock.
set -u
command -v keepassxc-cli >/dev/null 2>&1 || exit 4
db="${KEEPASSXC_DB:-}"
if [ -z "$db" ]; then
  for cand in "$HOME/Passwords.kdbx" "$HOME/.local/share/keepassxc/Passwords.kdbx" "$HOME/Documents/Passwords.kdbx"; do
    if [ -f "$cand" ]; then db="$cand"; break; fi
  done
fi
[ -n "$db" ] && [ -f "$db" ] || exit 4
json() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
case "${1:-}" in
  list)
    host=${2#*://}; host=${host%%/*}; host=${host%%:*}
    out=$(keepassxc-cli search -q "$db" "$host" 2>/dev/null) || exit 3
    printf '['; sep=''
    printf '%s\n' "$out" | while IFS= read -r entry; do
      [ -n "$entry" ] || continue
      user=$(keepassxc-cli show -q -a UserName "$db" "$entry" 2>/dev/null || true)
      uri=$(keepassxc-cli show -q -a URL "$db" "$entry" 2>/dev/null || printf 'https://%s/' "$host")
      printf '%s{"id":"%s","user":"%s","uris":["%s"]}' "$sep" "$(json "$entry")" "$(json "$user")" "$(json "$uri")"
      sep=','
    done
    printf ']\n' ;;
  get)
    keepassxc-cli show -q -s -a Password "$db" "$2" 2>/dev/null || exit 3 ;;
  code)
    keepassxc-cli show -q -t "$db" "$2" 2>/dev/null || exit 3 ;;
  unlock)
    exit 0 ;;
  save)
    IFS= read -r pass || [ -n "$pass" ] || exit 2
    host=${2#*://}; host=${host%%/*}; host=${host%%:*}
    if [ -n "${4:-}" ]; then
      printf '%s\n%s\n' "$pass" "$pass" | keepassxc-cli edit -q -p "$db" "$4" >/dev/null 2>&1 || exit 3
    else
      printf '%s\n%s\n' "$pass" "$pass" | keepassxc-cli add -q -u "$3" --url "$2" -p "$db" "$host/${3:-login}" >/dev/null 2>&1 || exit 3
    fi ;;
  *) exit 2 ;;
esac
