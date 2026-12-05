#!/bin/bash
# Renders an app's icon SVGs to PNGs (16–512) and a Windows .ico, using headless Chromium.
#   tools/icons.sh <icons-dir> <name>      e.g. tools/icons.sh icons antarjala
set -e
D=$(cd "$1" && pwd); N=$2; T=$(mktemp -d)
pick() { if [ $1 -ge 128 ]; then echo full; elif [ $1 -ge 48 ]; then echo 64; elif [ $1 -ge 24 ]; then echo 32; else echo 16; fi; }
for s in 16 24 32 48 64 128 256 512; do
  v=$(pick $s)
  echo "<html><body style='margin:0;background:transparent'><img src='file://$D/$N-$v.svg' width=$s height=$s style='display:block'></body></html>" > $T/i.html
  chromium --headless=new --no-sandbox --disable-gpu --hide-scrollbars --default-background-color=00000000 \
    --window-size=600,600 --screenshot=$T/s.png file://$T/i.html >/dev/null 2>&1
  convert $T/s.png -crop ${s}x${s}+0+0 +repage "$D/$N-$s.png"
done
convert "$D/$N-16.png" "$D/$N-24.png" "$D/$N-32.png" "$D/$N-48.png" "$D/$N-64.png" "$D/$N-256.png" "$D/$N.ico"
rm -rf $T; ls "$D" | tr '\n' ' '; echo
