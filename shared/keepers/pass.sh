#!/bin/sh
# The standard Unix password manager (pass, or gopass's pass mode), browserpass's layout:
# <store>/.../<host>/<user>.gpg, the password on its first line. gpg-agent asks for the key.
set -u
command -v pass >/dev/null 2>&1 || exit 4
store=${PASSWORD_STORE_DIR:-$HOME/.password-store}
[ -d "$store" ] || exit 4
json() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
case "${1:-}" in
  list)
    host=${2#*://}; host=${host%%/*}; host=${host%%:*}
    printf '['; sep=''
    cd "$store" && find . -path "*$host*" -name '*.gpg' | sed 's|^\./||; s|\.gpg$||' | while IFS= read -r id; do
      dir=${id%/*}; [ "$dir" = "$id" ] && dir=''
      site=${dir##*/}; user=${id##*/}
      [ -n "$site" ] || { site=$user; user=''; }
      printf '%s{"id":"%s","user":"%s","uris":["https://%s/"]}' "$sep" "$(json "$id")" "$(json "$user")" "$(json "$site")"; sep=','
    done
    printf ']\n' ;;
  get) pass show -- "$2" | head -n 1 ;;
  code) pass otp -- "$2" ;;   # with the pass-otp extension
  unlock) exit 0 ;;
  save)
    host=${2#*://}; host=${host%%/*}; host=${host%%:*}
    id=${4:-$host/${3:-login}}
    head -n 1 | pass insert -m -f -- "$id" >/dev/null ;;
  *) exit 2 ;;
esac
