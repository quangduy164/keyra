#!/bin/sh
set -eu
cd "$(dirname "$0")"
arch=$(dpkg --print-architecture)
core=${KEYRA_CORE:-../target/release/keyra-linux}
if [ -z "${KEYRA_CORE:-}" ]; then
    cargo build --release --locked -p keyra-linux
fi
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
chmod 755 "$stage"
ext="$stage/usr/share/gnome-shell/extensions/keyra@keyra.local"
install -d "$stage/DEBIAN" "$ext/schemas" "$stage/usr/bin" ../target
install -m 644 gnome/*.js gnome/metadata.json gnome/scan.py "$ext/"
install -m 644 gnome/schemas/*.xml "$ext/schemas/"
glib-compile-schemas --strict "$ext/schemas"
share="$stage/usr/share/keyra"
install -d "$share/xkb/rules" "$share/xkb/symbols" "$share/schemas"
install -m 644 xkb/rules/evdev "$share/xkb/rules/"
install -m 644 xkb/symbols/keyra "$share/xkb/symbols/"
install -m 644 launcher.py "$share/"
install -m 755 "$core" "$share/keyra-linux"
"$share/keyra-linux" --shell-data > "$ext/core.js"
install -Dm644 README.md "$stage/usr/share/doc/keyra/README.md"
install -m 644 "$ext/schemas/gschemas.compiled" "$share/schemas/"
install -m 755 keyra "$stage/usr/bin/keyra"
cat > "$stage/DEBIAN/control" <<EOF
Package: keyra
Version: 0.1.0~preview4
Architecture: $arch
Maintainer: Keyra <keyra@keyra.local>
Depends: gnome-shell (>= 46), gnome-shell (<< 47), python3, python3-gi, gir1.2-atspi-2.0, gir1.2-gtk-3.0, at-spi2-core, xkb-data
Description: Keyboard navigation and launcher for GNOME Shell 46
 Search applications and files, select controls and scroll with Caps Lock.
EOF
dpkg-deb --root-owner-group --build "$stage" ../target/keyra-ubuntu24.04-preview4_$arch.deb
