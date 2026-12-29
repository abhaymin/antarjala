#!/bin/sh
# shared/keepers/rbw.sh against the real rbw and a throwaway Vaultwarden. Your home folder and rbw's own agent are out of its reach.
#   docker run -d --rm --name vw-rbw -p 127.0.0.1:8237:80 -e I_REALLY_WANT_VOLATILE_STORAGE=true vaultwarden/server
# With rbw 1.15.0 and Vaultwarden 1.37.5 it ends in FAIL, as it should: that rbw can't save there (see below).
#   sh keepers-rbw.sh   (needs bubblewrap, and ../../../jnanadvara/tools/selftest/bitwarden.py or BITWARDEN_PY)
set -eu
here=$(cd "$(dirname "$0")" && pwd); at=http://localhost:8237
if [ -z "${INSIDE:-}" ]; then
  master=$(PYTHONPATH="${BITWARDEN_PY:-$here/../../../jnanadvara/tools/selftest}" python3 -c 'import base64, json, bitwarden as b
key, _, token = b.person("rbw@example.local"); who = json.loads(base64.urlsafe_b64decode(token.split(".")[1] + "=="))["sub"]
b.ask("/api/ciphers", {"type": 1, "name": b.lock(key, b"a"), "notes": b.lock(key, b"kept note"), "favorite": False, "reprompt": 0, "encryptedFor": who,
    "login": {"username": b.lock(key, b"al"), "password": b.lock(key, b"p1"), "uris": [{"match": None, "uri": b.lock(key, b"https://a.example/")}]}}, token)
print(b.PASS)' $at)
  exec bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /home --tmpfs /root --tmpfs /run/user --tmpfs /tmp --ro-bind "$(command -v rbw)" /tmp/bin/rbw \
    --ro-bind "$(dirname "$(command -v rbw)")/rbw-agent" /tmp/bin/rbw-agent --ro-bind "$here/../../shared/keepers/rbw.sh" /tmp/rbw.sh --ro-bind "$here/keepers-rbw.sh" /tmp/t.sh \
    --unshare-pid --die-with-parent --clearenv --setenv PATH /tmp/bin:/usr/bin:/bin --setenv HOME /tmp/h --setenv XDG_RUNTIME_DIR /tmp/r --setenv INSIDE "$master" sh /tmp/t.sh
fi
mkdir -p -m 700 /tmp/h /tmp/r
# Answers rbw's own prompt as a person would, so the browser never sees the master password.
printf '#!/bin/sh\necho OK\nwhile read -r a _; do [ "$a" != GETPIN ] || echo "D %s"; echo OK; done\n' "$INSIDE" > /tmp/bin/pin; chmod +x /tmp/bin/pin
rbw config set email rbw@example.local; rbw config set base_url $at; rbw config set pinentry /tmp/bin/pin
is() { [ "$2" = "$3" ] || { echo "FAIL $1: got $2"; exit 1; }; echo "ok $1"; }
k='sh /tmp/rbw.sh'
code=0; $k list https://a.example/ >/dev/null 2>&1 || code=$?; is 'locked says so' $code 3
$k unlock; rbw sync
list=$($k list https://a.example/)
id=$(printf %s "$list" | python3 -c 'import json, sys; i = json.load(sys.stdin); assert len(i) == 1 and i[0]["user"] == "al" and "https://a.example/" in json.dumps(i[0]["uris"]), i; print(i[0]["id"])')
is 'its password' "$($k get "$id")" p1
is 'its note' "$(rbw get -f notes -- "$id")" 'kept note'
# rbw 1.15.0 leaves out a field Vaultwarden 1.37 asks for ("encryptedFor"), so it can change and add nothing there: rbw's own fault, 422.
printf 'p2 "x" %%s' | $k save https://a.example/ al "$id" || { is 'a refused change changes nothing' "$($k get "$id")" p1; echo 'FAIL rbw could not save to this server'; exit 1; }
is 'its new password' "$($k get "$id")" 'p2 "x" %s'
is 'its note, still' "$(rbw get -f notes -- "$id")" 'kept note'
printf p3 | $k save https://b.example/ bo
is 'one more login' "$($k list https://a.example/ | python3 -c 'import json, sys; print(len(json.load(sys.stdin)))')" 2
echo 'DONE keepers-rbw passed'
