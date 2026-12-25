#!/bin/bash
# Installs Antarjāla for this user: the program, its menu entry and its icons.
set -e
A=$(cd "$(dirname "$0")" && pwd); B=$A/target/release
[ -f "$A/antarjala" ] && B=$A   # from a download: all of it beside this script
BIN=${1:-$B/antarjala}
install -Dm755 "$BIN" ~/.local/bin/antarjala
if [ -f "$B/libantarjala_core.so" ]; then
  install -Dm755 "$B/libantarjala_core.so" ~/.local/lib/antarjala/libantarjala_core.so
fi
install -Dm644 "$A/antarjala.desktop" ~/.local/share/applications/antarjala.desktop
for s in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$A/icons/antarjala-$s.png" ~/.local/share/icons/hicolor/${s}x${s}/apps/antarjala.png
done
install -Dm644 "$A/icons/antarjala-full.svg" ~/.local/share/icons/hicolor/scalable/apps/antarjala.svg
gtk-update-icon-cache -q ~/.local/share/icons/hicolor 2>/dev/null || true
update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
echo "installed: ~/.local/bin/antarjala"
