#!/bin/bash
# The two browsers with one sync folder: what each adds or deletes reaches the other.
#   tools/selftest/both.sh <antarjala> <jnanadvara> <folder with libantarjala_core.so>
A=$(realpath "$1") J=$(realpath "$2") C=$(realpath "$3"); k=$(mktemp -d "${TMPDIR:-$HOME/.cache}/both.XXXXXX"); mkdir -p $k/{data,run,config,cache,a,j,sync,home/Downloads,home/.local/lib}; chmod 700 $k/run
export HOME=$k/home XDG_DATA_HOME=$k/data XDG_RUNTIME_DIR=$k/run XDG_CONFIG_HOME=$k/config XDG_CACHE_HOME=$k/cache LC_ALL=C.UTF-8; unset WAYLAND_DISPLAY DISPLAY LANGUAGE
ln -s "$C" $k/home/.local/lib/antarjala
for h in a j; do echo '{"space":0,"spaces":[{"name":"Home","active":1,"tabs":[{"url":"","title":""}]}]}' > $k/$h/session.json; done
echo '{"theme":"light","shield":false,"sync_device_name":"A","keywords":[{"keyword":"fromrust","template":"https://a.example/%s"}]}' > $k/a/settings.json
echo '{"theme":"light","shield":false,"sync_device_name":"J","keywords":[{"keyword":"fromv","template":"https://v.example/%s"}]}' > $k/j/settings.json
echo '[{"url":"https://only-rust.example/","title":"Rust","folder":"Work/अ"}]' > $k/a/bookmarks.json
echo '[{"url":"https://only-v.example/","title":"V","folder":"Home"}]' > $k/j/bookmarks.json
s='settings\nsection sync\n' an='click button Sync now\nwait 2500\n' jn='click sync-save\nwait 2500\n'
printf "${s}click choice sync-mode Folder\nwait 600\ndblclick sync_folder\npress mod-a\ntype $k/sync\ndblclick sync_passphrase\npress mod-a\ntype correct-horse-battery\nclick button Save & sync\nwait 2500\nquit\n" > $k/a1
printf "${s}click choice sync-mode Folder\nwait 600\nput sync_folder => $k/sync\nput sync_passphrase => correct-horse-battery\n${jn}quit\n" > $k/j1
printf "$s${an}quit\n" > $k/a2
printf "key Bookmarks\nwait 700\nclick bm-delete\nwait 700\npress Escape\n$s${jn}quit\n" > $k/j2
printf "$s${an}key Bookmarks\nwait 700\nclick button Delete\nwait 700\npress Escape\n$s${an}quit\n" > $k/a3
printf "$s${jn}quit\n" > $k/j3
cat > $k/in.sh <<IN
exec > $k/out 2>&1
printf 'test\n' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; sleep 1; unset WAYLAND_DISPLAY; export GDK_BACKEND=x11
run(){ SEARCH_HOME=$k/\$1 SEARCH_TEST=$k/\$3 timeout 30 "\$2" > $k/\$3.log 2>&1; grep FAIL $k/\$1/test-report.txt; python3 -I -c 'import json,sys
k,step,want=sys.argv[1:]
got=" ".join("+".join(sorted(b["title"] for b in json.load(open(f"{k}/{h}/bookmarks.json")))) or "-" for h in "aj")
keys=" ".join("+".join(sorted(x["keyword"] for x in json.load(open(f"{k}/{h}/settings.json")).get("keywords",[]))) for h in "aj")
print("PASS" if got==want and (step.endswith("up") or "fromrust+fromv" in keys.split()[1]) and (step.endswith("up") or step.endswith("joins it") or keys=="fromrust+fromv fromrust+fromv") else "FAIL",step,got,keys)' $k "\$4" "\$5"; }
run a "$A" a1 "Antarjāla sets sync up" "Rust V"
run j "$J" j1 "Jñānadvāra joins it" "Rust Rust+V"
run a "$A" a2 "Antarjāla gets the other's" "Rust+V Rust+V"
run j "$J" j2 "Jñānadvāra deletes one" "Rust+V V"
run a "$A" a3 "Antarjāla lets it go, deletes the other" "- V"
run j "$J" j3 "Jñānadvāra lets it go" "- -"
IN
timeout 170 dbus-run-session -- kwin_wayland --virtual --width 1600 --height 1000 --socket both-$$ --xwayland --exit-with-session "bash $k/in.sh" > $k/kwin.log 2>&1
cat $k/out; [ "$(grep -c ^PASS $k/out)" = 6 ] && ! grep -q ^FAIL $k/out && echo "DONE all passed" || { echo "DONE with failures ($k)"; exit 1; }
