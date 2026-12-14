#!/bin/bash
# Builds the committed source and runs every self-test on fresh Arch, Debian and Fedora containers.
#   tools/selftest/distros.sh <out-dir> [arch|debian|fedora ...]      (ENGINE=docker for Docker; kiri by default)
set -u
D=$(realpath -m "$1"); shift; R=$(cd "$(dirname "$0")/../.." && pwd); E=${ENGINE:-kiri}
mkdir -p "$D"; git -C "$R" archive --format=tar -o "$D/src.tar" HEAD
cat > "$D/in.sh" <<'IN'
sh -c "$1" >/tmp/pkg.log 2>&1 || { tail -20 /tmp/pkg.log; exit 1; }
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/tmp/rust.log 2>&1; . $HOME/.cargo/env
mkdir /a && tar -xf /t/src.tar -C /a && cd /a
cargo build --release 2>&1 | grep -E "^error" -A5 | head -20
ls -l target/release/antarjala
xvfb-run -a dbus-run-session -- cargo test --release --workspace 2>&1 | grep -E "test result|FAILED"
for t in full extensions input split inspect; do
  TEST=$t xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- bash tools/selftest/run-linux.sh ./target/release/antarjala /tmp/a-$t antarjala >/dev/null 2>&1
  echo "$t: $(grep DONE /tmp/a-$t/report.txt || echo 'no report')"; grep FAIL /tmp/a-$t/report.txt
done
IN
for d in ${@:-arch debian fedora}; do
  case $d in
    arch) I=archlinux P="pacman -Syu --noconfirm base-devel git cmake clang curl webkit2gtk-4.1 gtk3 libsoup3 libsecret openssl libxkbcommon libxkbcommon-x11 wayland vulkan-icd-loader vulkan-swrast fontconfig freetype2 libxcb alsa-lib zstd xorg-server-xvfb xorg-xauth xorg-xwininfo imagemagick dbus ttf-dejavu which";;
    debian) I=debian:stable P="apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y build-essential pkg-config curl git cmake clang libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libsecret-1-dev libssl-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev mesa-vulkan-drivers libfontconfig-dev libfreetype-dev libx11-xcb-dev libxcb1-dev libasound2-dev libzstd-dev xvfb xauth x11-utils imagemagick dbus fonts-dejavu";;
    fedora) I=fedora P="dnf install -y gcc gcc-c++ make git cmake clang curl webkit2gtk4.1-devel gtk3-devel libsoup3-devel libsecret-devel openssl-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel vulkan-loader-devel mesa-vulkan-drivers fontconfig-devel freetype-devel libxcb-devel alsa-lib-devel libzstd-devel xorg-x11-server-Xvfb xorg-x11-xauth xwininfo ImageMagick dbus-daemon dejavu-sans-fonts which";;
    *) echo "unknown: $d"; continue;;
  esac
  echo "== $d"; $E run --rm -v "$D:/t:ro" $I sh /t/in.sh "$P" 2>&1 | tee "$D/$d.log"
done
