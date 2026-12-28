#!/bin/sh
set -eu
cd "$(dirname "$0")"
arch=$(dpkg --print-architecture)
cargo build --release --locked -p keyra-linux
core="${CARGO_TARGET_DIR:-../target}/release/keyra-linux"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
chmod 755 "$stage"
ext="$stage/usr/share/gnome-shell/extensions/keyra@keyra.local"
install -d "$stage/DEBIAN" "$ext/schemas" "$stage/usr/bin" ../target
install -m 644 gnome/*.js gnome/metadata.json "$ext/"
install -m 644 gnome/schemas/*.xml "$ext/schemas/"
glib-compile-schemas --strict "$ext/schemas"
share="$stage/usr/share/keyra"
install -d "$share/xkb/rules" "$share/xkb/symbols" "$share/schemas"
install -m 644 xkb/rules/evdev "$share/xkb/rules/"
install -m 644 xkb/symbols/keyra "$share/xkb/symbols/"
install -m 755 "$core" "$stage/usr/bin/keyra"
"$core" --shell-data > "$ext/core.js"
install -Dm644 README.md "$stage/usr/share/doc/keyra/README.md"
install -m 644 "$ext/schemas/gschemas.compiled" "$share/schemas/"
cat > "$stage/DEBIAN/control" <<EOF
Package: keyra
Version: 0.1.0~preview7
Architecture: $arch
Maintainer: Keyra <keyra@keyra.local>
Depends: gnome-shell (>= 46), gnome-shell (<< 47), libgtk-4-1 (>= 4.6), libglib2.0-0t64, libatspi2.0-0t64, gnome-shell-common, gsettings-desktop-schemas, at-spi2-core, xkb-data
Description: Keyboard navigation and launcher for GNOME Shell 46
 Search applications and files, select controls and scroll with Caps Lock.
EOF
dpkg-deb --root-owner-group --build "$stage" ../target/keyra-ubuntu24.04-preview7_$arch.deb
