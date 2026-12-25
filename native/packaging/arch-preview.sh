#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/../.." && pwd)
binary=$(realpath "${1:?Specify a compiled x86_64 Linux binary}")
output=$(realpath -m "${2:-$repo_root/preview}")
revision=$(git -C "$repo_root" rev-parse --short HEAD)
version=$(awk -F '"' '/^version = "/ {print $2; exit}' "$repo_root/native/Cargo.toml")
version="$version.r$(git -C "$repo_root" rev-list --count HEAD).g$revision"
resource="$repo_root/native/ui/fonts/OFL-Inter.txt"
readelf -h "$binary" | grep -q 'Advanced Micro Devices X86-64'

mkdir -p "$output"
stage=$(mktemp -d "$output/.pulse-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
install -Dm755 "$binary" "$stage/usr/bin/pulse-native"
install -Dm644 "$repo_root/LICENSE" "$stage/usr/share/licenses/pulse-native/LICENSE"
install -Dm644 "$resource" "$stage/usr/share/licenses/pulse-native/OFL-Inter.txt"
install -Dm644 "$repo_root/src-tauri/icons/128x128.png" "$stage/usr/share/icons/hicolor/128x128/apps/pulse-native.png"
mkdir -p "$stage/usr/share/applications"
cat > "$stage/usr/share/applications/cl.pulse.native.preview.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Pulse Native
Comment=Reproduce música de tu biblioteca
Exec=pulse-native
Icon=pulse-native
Terminal=false
Categories=AudioVideo;Audio;Player;
DESKTOP

cat > "$stage/.PKGINFO" <<PKGINFO
pkgname = pulse-native
pkgver = $version-1
pkgdesc = Reproductor Pulse Native para Plex y Navidrome
url = https://github.com/francou-ops/Pulse
builddate = $(date +%s)
packager = Pulse Native Preview
size = $(du -sb "$stage/usr" | cut -f1)
arch = x86_64
license = MIT
depend = glibc
depend = gcc-libs
depend = alsa-lib
depend = dbus
depend = libxkbcommon
depend = libxkbcommon-x11
depend = libx11
depend = libxcb
depend = wayland
optdepend = gnome-keyring: almacenamiento de credenciales mediante Secret Service
PKGINFO
package="$output/pulse-native-$version-1-x86_64.pkg.tar.zst"
tar --zstd --owner=0 --group=0 --numeric-owner -cf "$package" -C "$stage" .PKGINFO usr
printf '%s\n' "$package"
