#!/bin/bash
# Turns an unpacked Linux download into packages. The same file is in both browsers' repositories.
#   tools/package-linux.sh <antarjala|jnanadvara> <version> <unpacked download> <out dir> [deb] [flatpak] [appimage]
# deb needs dpkg-deb; flatpak needs flatpak with org.gnome.Platform//51; appimage must run on the Ubuntu the
# download was built on (it carries that WebKit) and needs patchelf, and APPIMAGETOOL and APPIMAGE_RUNTIME set.
set -euo pipefail
n=$1 v=$2 src=$(cd "$3" && pwd); mkdir -p "$4"; out=$(cd "$4" && pwd); shift 4
kinds=${*:-deb flatpak appimage}; id=com.abhaymenon.$n
W=$(mktemp -d); trap 'rm -rf "${W:?}"' EXIT
case $n in
  antarjala) name=Antarjāla; what="Web browser with side tabs, split view and its own password vault"
    needs="libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libsecret-1-0, libvulkan1, libxkbcommon-x11-0, glib-networking, libc6 (>= 2.39)"; also="mesa-vulkan-drivers, gnome-keyring";;
  jnanadvara) name=Jñānadvāra; what="Small web browser with side tabs and split view"
    needs="libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libsecret-1-0, libssl3t64 | libssl3, glib-networking, libc6 (>= 2.39)"; also="gnome-keyring";;
  *) echo "unknown: $n"; exit 1;;
esac

# tree <prefix dir> <desktop and icon name>: the program in lib/<name>, where it also looks for its core.
tree() {
  install -Dm755 "$src/$n" "$1/lib/$n/$n"; mkdir -p "$1/bin"; ln -s "../lib/$n/$n" "$1/bin/$n"
  # Antarjāla has the core inside it; Jñānadvāra loads it.
  [ "$n" = antarjala ] || install -Dm755 "$src/libantarjala_core.so" "$1/lib/$n/libantarjala_core.so"
  install -Dm644 "$src/$n.desktop" "$1/share/applications/$2.desktop"
  sed -i "s/^Icon=.*/Icon=$2/" "$1/share/applications/$2.desktop"
  for s in 16 24 32 48 64 128 256 512; do install -Dm644 "$src/icons/$n-$s.png" "$1/share/icons/hicolor/${s}x$s/apps/$2.png"; done
  install -Dm644 "$src/LICENSE" "$1/share/doc/$n/copyright"
  install -d "$1/share/metainfo"; cat > "$1/share/metainfo/$id.metainfo.xml" <<X
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>$id</id>
  <name>$name</name>
  <summary>$what</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT</project_license>
  <developer id="info.abhaymenon"><name>Abhay Menon</name></developer>
  <description><p>$what. Free and open source, with no account and no tracking.</p></description>
  <launchable type="desktop-id">$2.desktop</launchable>
  <url type="homepage">https://abhaymenon.info/$n/</url>
  <url type="bugtracker">https://github.com/abhaymin/$n/issues</url>
  <screenshots><screenshot type="default"><image>https://abhaymenon.info/images/$n-window.webp</image></screenshot></screenshots>
  <content_rating type="oars-1.1"/>
  <releases><release version="$v" date="$(date -u +%F)"/></releases>
</component>
X
}

deb() {
  local d=$W/deb; tree "$d/usr" "$n"; mkdir "$d/DEBIAN"
  cat > "$d/DEBIAN/control" <<X
Package: $n
Version: $v
Architecture: amd64
Section: web
Priority: optional
Maintainer: Abhay Menon <3757227+abhaymin@users.noreply.github.com>
Homepage: https://abhaymenon.info/$n/
Installed-Size: $(du -sk "$d/usr" | cut -f1)
Depends: $needs
Recommends: $also
Provides: www-browser
Description: $what
 Pages run on WebKitGTK. No account and no tracking.
X
  dpkg-deb --root-owner-group -Zxz --build "$d" "$out/${n}_${v}_amd64.deb"
}

flatpak_() {
  local d=$W/fp p=org.gnome.Platform; flatpak build-init "$d" "$id" $p $p 51; tree "$d/files" "$id"
  # Its windows are X11's; passwords go to the desktop's keyring; Downloads is the only folder it sees.
  flatpak build-finish "$d" --command="$n" --share=network --share=ipc --socket=x11 --socket=pulseaudio --device=dri \
    --filesystem=xdg-download --talk-name=org.freedesktop.secrets
  flatpak build-export -q "$W/repo" "$d" stable
  flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo "$W/repo" "$out/$n-$v-x86_64.flatpak" "$id" stable
}

appimage() {
  local d=$W/$n.AppDir a=lib/x86_64-linux-gnu f m g; tree "$d/usr" "$n"; mkdir -p "$d/usr/$a"
  # WebKit with its helpers, TLS, pictures and media; then every library those need, but for the ones that must be the
  # machine's own (libc, the graphics driver's and the display's).
  cp -r /usr/$a/webkit2gtk-4.1 "$d/usr/$a/"; mkdir -p "$d/usr/$a/gio" "$d/usr/$a/gstreamer1.0"
  cp -r /usr/$a/gio/modules "$d/usr/$a/gio/"; cp -rL /usr/$a/gdk-pixbuf-2.0 "$d/usr/$a/"; cp -r /usr/$a/gstreamer-1.0 "$d/usr/$a/"
  cp /usr/$a/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner "$d/usr/$a/gstreamer1.0/"
  local own='^(ld-linux|libc|libm|libdl|libpthread|librt|libresolv|libutil|libgcc_s|libstdc\+\+|libGL|libEGL|libGLX|libGLdispatch|libOpenGL|libGLESv2|libvulkan|libdrm|libgbm|libwayland.*|libX11|libX11-xcb|libxcb(-dri[23]|-present|-sync|-xfixes)?|libfontconfig|libfreetype|libasound|libjack|libpipewire.*|libselinux)\.so|^libdrm|^libgallium'
  for m in 1 2 3; do   # until a pass brings nothing new
    find "$d" -type f \( -name '*.so*' -o -perm -u+x \) -print0 | xargs -0 -n1 ldd 2>/dev/null | awk '$2=="=>" && $3 ~ /^\//{print $3}' | sort -u |
      while read -r f; do g=$(basename "$f"); [[ $g =~ $own || -e $d/usr/$a/$g ]] || cp -L "$f" "$d/usr/$a/$g"; done
  done
  chmod -R u+w "$d"
  # WebKit's own paths begin with /usr. They become ././ and AppRun starts in the package's usr.
  find "$d/usr/$a" \( -name 'libwebkit2gtk-4.1.so*' -o -path '*/webkit2gtk-4.1/*' \) -type f -exec sed -i 's|/usr/lib|././/lib|g' {} +
  find "$d/usr" -type f \( -name '*.so*' -o -perm -u+x \) | while read -r f; do
    head -c4 "$f" | grep -q ELF && patchelf --set-rpath "\$ORIGIN:\$ORIGIN/$(realpath --relative-to="$(dirname "$f")" "$d/usr/$a")" "$f"; done
  sed "s|/usr/$a/|@USR@/$a/|" /usr/$a/gdk-pixbuf-2.0/2.10.0/loaders.cache > "$d/usr/$a/gdk-pixbuf-2.0/loaders.in"
  mkdir -p "$d/usr/share/glib-2.0"; cp -r /usr/share/glib-2.0/schemas "$d/usr/share/glib-2.0/"; glib-compile-schemas "$d/usr/share/glib-2.0/schemas"
  cp "$src/$n.desktop" "$d/"; cp "$src/icons/$n-256.png" "$d/$n.png"; ln -s "$n.png" "$d/.DirIcon"
  cat > "$d/AppRun" <<X
#!/bin/sh
u="\$(dirname "\$(readlink -f "\$0")")/usr"; l="\$u/$a"
c="\${XDG_CACHE_HOME:-\$HOME/.cache}/$n-appimage"; mkdir -p "\$c"
sed "s|@USR@|\$u|" "\$l/gdk-pixbuf-2.0/loaders.in" > "\$c/loaders.cache"
export GDK_PIXBUF_MODULE_FILE="\$c/loaders.cache" GIO_MODULE_DIR="\$l/gio/modules" GSETTINGS_SCHEMA_DIR="\$u/share/glib-2.0/schemas"
export GST_PLUGIN_SYSTEM_PATH="\$l/gstreamer-1.0" GST_PLUGIN_SCANNER="\$l/gstreamer1.0/gst-plugin-scanner" GST_REGISTRY="\$c/gst.bin"
export XDG_DATA_DIRS="\$u/share:\${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
# A file named on the command line is found before the start folder changes.
i=\$#; while [ \$i -gt 0 ]; do x=\$1; shift; [ -e "\$x" ] && x=\$(readlink -f "\$x"); set -- "\$@" "\$x"; i=\$((i-1)); done
cd "\$u" && exec "./lib/$n/$n" "\$@"
X
  chmod +x "$d/AppRun"
  ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream --runtime-file "$APPIMAGE_RUNTIME" "$d" "$out/$n-$v-x86_64.AppImage"
}

for k in $kinds; do case $k in flatpak) flatpak_;; *) $k;; esac; done
cd "$out"; for f in *; do case $f in *.sha256) ;; *) sha256sum "$f" > "$f.sha256";; esac; done; ls -la
