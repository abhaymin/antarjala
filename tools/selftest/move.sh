#!/bin/bash
# Moving in and out: bookmarks from a Chrome and a Firefox on the same computer and from the other of ours, by its button;
# bookmarks and passwords by a file, each browser's read by the other. All of it made up, in a home of its own.
#   tools/selftest/move.sh <antarjala> <jnanadvara> <folder with libantarjala_core.so> [folder for pictures]
A=$(realpath "$1") J=$(realpath "$2") C=$(realpath "$3") P=$4; k=$(mktemp -d "${TMPDIR:-$HOME/.cache}/move.XXXXXX"); mkdir -p $k/{data,run,config,cache,a,j,home/Downloads,home/.local/lib}; chmod 700 $k/run
export HOME=$k/home XDG_DATA_HOME=$k/data XDG_RUNTIME_DIR=$k/run XDG_CONFIG_HOME=$k/config XDG_CACHE_HOME=$k/cache LC_ALL=C.UTF-8; unset WAYLAND_DISPLAY DISPLAY LANGUAGE
ln -s "$C" $k/home/.local/lib/antarjala
for h in a j; do echo '{"space":0,"spaces":[{"name":"Home","active":1,"tabs":[{"url":"","title":""}]}]}' > $k/$h/session.json; echo '{"theme":"light","shield":false}' > $k/$h/settings.json; done
c=$k/home/.config/google-chrome/Default f=$k/home/.mozilla/firefox/x.default/bookmarkbackups; mkdir -p $c $f $k/data/antarjala $k/data/jnanadvara
echo '{"roots":{"bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[{"type":"url","name":"From Chrome","url":"https://chrome.example/"}]}}}' > $c/Bookmarks
echo '{"root":"placesRoot","children":[{"root":"toolbarFolder","title":"toolbar","children":[{"uri":"https://fox.example/","title":"From Firefox"}]}]}' > $f/bookmarks-2026-01-01_1.json
echo '[{"url":"https://a.example/","title":"From A","folder":"Home"}]' > $k/data/antarjala/bookmarks.json
echo '[{"url":"https://j.example/","title":"From J","folder":"Home"}]' > $k/data/jnanadvara/bookmarks.json
printf 'name,url,username,password\nOne,https://one.example/,ann,made-up-1\n' > $k/a.csv
printf 'name,url,username,password\nTwo,https://two.example/,ben,"made,up ""2"""\n' > $k/j.csv
see='settings\nsection general\nclick find-setting\ntype bookmarks\nwait 1200\nmark near\n' pass='settings\nsection passwords\nclick find-setting\ntype passwords\nwait 1200\n'
printf "marksout $k/none.html\nloginsout $k/none.csv\nwait 600\n${see}click button Bring in from Chrome\nwait 900\nclick button Bring in from Firefox\nwait 900\nclick button Bring in from Jñānadvāra\nwait 900\nmarksout $k/a-out.html\nquit\n" > $k/a1
printf "marksout $k/none.html\nloginsout $k/none.csv\nwait 600\n${see}click marks Chrome\nwait 900\nclick marks Firefox\nwait 900\nclick marks Antarjāla\nwait 900\nmarksout $k/j-out.html\nquit\n" > $k/j1
printf "marksin $k/j-out.html\nwait 600\n${pass}import $k/a.csv\nwait 1200\nclick button Add\nwait 2000\nloginsout $k/a-out.csv\nwait 600\nquit\n" > $k/a2
printf "marksin $k/a-out.html\nwait 600\n${pass}import $k/a-out.csv\nwait 1200\nclick bring-add\nwait 2000\nclick bring-keep\nwait 600\nimport $k/j.csv\nwait 1200\nclick bring-add\nwait 2000\nloginsout $k/j-out.csv\nwait 600\nquit\n" > $k/j2
printf "${pass}import $k/j-out.csv\nwait 1200\nclick button Add\nwait 2000\nloginsout $k/a-last.csv\nwait 600\nquit\n" > $k/a3
cat > $k/check.py <<'PY'
import csv, json, os, sys
k = sys.argv[1]
def marks(h): return sorted((b["title"], b["folder"]) for b in json.load(open(f"{k}/{h}/bookmarks.json")))
def logins(f): return sorted((r["Username"], r["Password"]) for r in csv.DictReader(open(f"{k}/{f}"))) if os.path.exists(f"{k}/{f}") else "no file"
def judge(ok, what, got=""): print("PASS" if ok else "FAIL", what, "" if ok else got)
both = [("ann", "made-up-1"), ("ben", 'made,up "2"')]
a, j = marks("a"), marks("j")
judge({"From Chrome", "From Firefox", "From J"} <= {t for t, _ in a}, "Antarjāla brings in the browsers beside it", a)
judge({"From Chrome", "From Firefox", "From A"} <= {t for t, _ in j}, "Jñānadvāra brings in the browsers beside it", j)
judge({t for t, _ in a} == {t for t, _ in j} and len(a) == len(j) == 4, "each reads the other's bookmarks file, nothing twice", (a, j))
judge(logins("a-out.csv") == both[:1], "Antarjāla's passwords go out", logins("a-out.csv") == "no file")
judge(logins("j-out.csv") == both, "Jñānadvāra reads them and adds its own", len(logins("j-out.csv")))
judge(logins("a-last.csv") == both, "Antarjāla reads those", len(logins("a-last.csv")))
judge(not os.path.exists(f"{k}/none.html") and not os.path.exists(f"{k}/none.csv"), "nothing to save writes no file")
judge(all(os.stat(f"{k}/{f}").st_mode & 0o777 == 0o600 for f in ("a-out.html", "j-out.html", "a-out.csv", "j-out.csv", "a-last.csv") if os.path.exists(f"{k}/{f}")), "the files are the user's alone")
PY
cat > $k/in.sh <<IN
exec > $k/out 2>&1
printf 'test\n' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; sleep 1; unset WAYLAND_DISPLAY; export GDK_BACKEND=x11
shot(){ while read -r l; do case "\$l" in MARK*) [ -n "$P" ] || continue; sleep 1; i=\$(xwininfo -root -tree | grep -E '13[0-9]{2}x[89][0-9]{2}|1288x828|1280x820' | head -1 | awk '{print \$1}'); timeout 8 import -window "\$i" "$P/\$1-\${l#MARK }.png";; esac; done; }
run(){ SEARCH_HOME=$k/\$1 SEARCH_TEST=$k/\$3 timeout 45 "\$2" 2> $k/\$3.log | shot \$3; grep FAIL $k/\$1/test-report.txt | sed "s/^/\$3: /"; }
run a "$A" a1; run j "$J" j1; run a "$A" a2; run j "$J" j2; run a "$A" a3
python3 -I $k/check.py $k
IN
timeout 170 dbus-run-session -- kwin_wayland --virtual --width 1600 --height 1000 --socket move-$$ --xwayland --exit-with-session "bash $k/in.sh" > $k/kwin.log 2>&1
cat $k/out; [ "$(grep -c ^PASS $k/out)" = 8 ] && ! grep -q FAIL $k/out && echo "DONE all passed" || { echo "DONE with failures ($k)"; exit 1; }
