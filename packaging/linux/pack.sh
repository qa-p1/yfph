#!/usr/bin/env bash
# Makes the .tar.gz, the .deb and the AppImage of a built yfph.
#   packaging/linux/pack.sh <bundle> <version> <where to>
# It needs dpkg-dev and curl. The AppImage tool comes from its own releases, always the same one, and is checked.
set -euo pipefail

bundle=$(realpath "$1")
version=$2
mkdir -p "$3"
out=$(realpath "$3")
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
id=io.github.qap1.yfph

for part in yfph yfph-engine yfph-screen; do
  [ -x "$bundle/$part" ] || { echo "$part is not in $bundle" >&2; exit 1; }
done

app=$work/yfph
cp -a "$bundle" "$app"
cp "$root/LICENSE" "$app/"
cp "$root/linux/packaging/yfph.png" "$app/"

# The word for a terminal is the engine under its other name.
mkdir -p "$app/bin"
ln -sf ../yfph-engine "$app/bin/yfph"
# Comes along with a library for Android, and would want Java here.
rm -f "$app/lib/libdartjni.so"

# ---- .tar.gz ----

cp "$here/README.txt" "$app/"
tar -C "$work" --owner=0 --group=0 -czf "$out/yfph-linux-x64.tar.gz" yfph
rm "$app/README.txt"

# ---- .deb ----

deb=$work/deb
mkdir -p "$deb/DEBIAN" "$deb/usr/lib" "$deb/usr/bin" "$deb/usr/share/applications" "$deb/usr/share/doc/yfph" \
  "$deb/usr/share/icons/hicolor/512x512/apps"
cp -a "$app" "$deb/usr/lib/yfph"
ln -s ../lib/yfph/bin/yfph "$deb/usr/bin/yfph"
sed 's,^Exec=yfph,Exec=/usr/lib/yfph/yfph,' "$root/linux/packaging/$id.desktop" > "$deb/usr/share/applications/$id.desktop"
cp "$root/linux/packaging/yfph.png" "$deb/usr/share/icons/hicolor/512x512/apps/$id.png"
cp "$root/LICENSE" "$deb/usr/share/doc/yfph/copyright"
chmod -R u+rwX,go+rX,go-w "$deb"

# What it needs, read from what was built. Names that changed since are given as both.
mkdir -p "$work/debian"
printf 'Source: yfph\n\nPackage: yfph\nArchitecture: amd64\n' > "$work/debian/control"
mapfile -t built < <(find "$app" -type f \( -name '*.so' -o -name '*.so.*' -o -name yfph -o -name yfph-engine -o -name yfph-screen \))
needs=$(cd "$work" && dpkg-shlibdeps --ignore-missing-info -O -l"$app/lib" "${built[@]}" 2> "$work/deps.log" | sed -n 's/^shlibs:Depends=//p') \
  || { cat "$work/deps.log" >&2; exit 1; }
cat > "$deb/DEBIAN/control" <<CONTROL
Package: yfph
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $needs
Recommends: pulseaudio-utils, policykit-1 | pkexec, gnome-keyring | kwalletmanager
Suggests: v4l2loopback-dkms, adb
Maintainer: qa-p1 <https://github.com/qa-p1/yfph>
Homepage: https://github.com/qa-p1/yfph
Description: Your phone is the hardware your computer is missing
 yfph turns phones and tablets into the webcam, microphone, touchpad, keyboard,
 controller, control deck and second screen of this computer. Everything goes
 straight from one to the other, without an account and without a server.
CONTROL
# What yfph set up as administrator goes with it, when it is removed for good.
cat > "$deb/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
if [ "$1" = remove ]; then pkill -x yfph-engine || true; pkill -x yfph || true; fi
PRERM
cat > "$deb/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
if [ "$1" = remove ] || [ "$1" = purge ]; then
  rm -f /etc/udev/rules.d/60-yfph.rules /etc/modules-load.d/yfph-input.conf \
    /etc/modprobe.d/yfph-camera.conf /etc/modules-load.d/yfph-camera.conf
  udevadm control --reload-rules 2> /dev/null || true
fi
POSTRM
chmod 755 "$deb/DEBIAN/prerm" "$deb/DEBIAN/postrm"
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/yfph-linux-amd64.deb" > /dev/null

# ---- AppImage ----

tools=${YFPH_TOOLS:-$root/tool/cache}
mkdir -p "$tools"
get() { # file, address, SHA-256
  [ -f "$tools/$1" ] || curl -fsSL --retry 5 -o "$tools/$1" "$2"
  echo "$3  $tools/$1" | sha256sum -c --quiet || { rm -f "$tools/$1"; echo "$1 is not the file that was checked" >&2; exit 1; }
}
get appimagetool https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
  ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
get appimage-runtime https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
  2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$tools/appimagetool"

image=$work/yfph.AppDir
mkdir -p "$image/usr/lib" "$image/usr/share/applications" "$image/usr/share/icons/hicolor/512x512/apps"
cp -a "$app" "$image/usr/lib/yfph"
cp "$here/AppRun" "$image/AppRun"
chmod 755 "$image/AppRun"
cp "$root/linux/packaging/$id.desktop" "$image/"
cp "$root/linux/packaging/$id.desktop" "$image/usr/share/applications/"
cp "$root/linux/packaging/yfph.png" "$image/$id.png"
cp "$root/linux/packaging/yfph.png" "$image/usr/share/icons/hicolor/512x512/apps/$id.png"
ln -s "$id.png" "$image/.DirIcon"
# Machines that build have no FUSE, which an AppImage opens itself with.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tools/appimagetool" --no-appstream --runtime-file "$tools/appimage-runtime" \
  "$image" "$out/yfph-linux-x86_64.AppImage" > "$work/image.log" 2>&1 || { cat "$work/image.log" >&2; exit 1; }
chmod +x "$out/yfph-linux-x86_64.AppImage"

ls -l "$out"
