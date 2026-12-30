#!/bin/sh
# shared/keepers/pass.sh against the real pass, with a key and a store of its own: nothing of yours is read.
set -eu
cd "$(dirname "$0")/../.."
t=$(mktemp -d); export GNUPGHOME="$t/g" PASSWORD_STORE_DIR="$t/s" HOME="$t"; mkdir -m 700 "$GNUPGHOME"
trap 'gpgconf --kill all; rm -rf "$t"' EXIT
gpg --batch --quiet --passphrase '' --quick-gen-key keeper-test 2>/dev/null
pass init keeper-test >/dev/null 2>&1
k='sh shared/keepers/pass.sh'
is() { [ "$2" = "$3" ] || { echo "FAIL $1: got $2"; exit 1; }; }
printf 'new-1' | $k save https://a.example/in al
is 'a new login' "$(pass show a.example/al)" new-1
printf 'old\nuser: al\notpauth://totp/x?secret=GEZD\n' | pass insert -m -f a.example/al >/dev/null
printf 'p\\n%%s "2"' | $k save https://a.example/in al a.example/al
is 'its password' "$($k get a.example/al)" 'p\n%s "2"'
is 'its notes and code' "$(pass show a.example/al | sed 1d)" "$(printf 'user: al\notpauth://totp/x?secret=GEZD')"
echo broken > "$PASSWORD_STORE_DIR/a.example/bad.gpg"
if printf 'x' | $k save https://a.example/in bad a.example/bad 2>/dev/null; then echo 'FAIL wrote over one that does not open'; exit 1; fi
is 'one that does not open' "$(cat "$PASSWORD_STORE_DIR/a.example/bad.gpg")" broken
is 'the list' "$($k list https://a.example/in | grep -c 'a.example/al')" 1
echo 'DONE keepers passed'
