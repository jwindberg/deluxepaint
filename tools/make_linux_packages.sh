#!/bin/bash
# Packages a built DeluxePaint for Linux: a .deb (Debian, Ubuntu, Mint,
# Raspberry Pi OS), which puts it in the app menu and opens IFF files with
# it, and an AppImage (any distro) when appimagetool is on the PATH or in
# $APPIMAGETOOL. The release workflow runs it; it works by hand too:
#
#   cargo build --release
#   tools/make_linux_packages.sh [output folder]
#
# The version comes from Cargo.toml, the architecture from uname.
# DP_BINARY names another built program, DP_ICONS a folder of icons
# already made by the make_icons example.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:-target/packages}"
bin="${DP_BINARY:-target/release/DeluxePaint}"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(uname -m)
case "$arch" in
    x86_64) deb_arch=amd64 ;;
    aarch64) deb_arch=arm64 ;;
    *) deb_arch="$arch" ;;
esac
id=io.github.jwindberg.DeluxePaint

if [ ! -x "$bin" ]; then
    echo "$bin isn't built; run cargo build --release first." >&2
    exit 1
fi
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The icons: made here, or already made ($DP_ICONS, as the release does).
if [ -n "${DP_ICONS:-}" ]; then
    cp -r "$DP_ICONS" "$work/icons"
else
    cargo run --release --locked -q -p deluxepaint --example make_icons -- "$work/icons"
fi

# The files as installed, under a root of $1 and a prefix of /usr.
lay_out() {
    local root="$1"
    install -D -m 755 "$bin" "$root/usr/bin/deluxepaint"
    install -D -m 644 packaging/linux/$id.desktop "$root/usr/share/applications/$id.desktop"
    install -D -m 644 packaging/linux/$id.appdata.xml "$root/usr/share/metainfo/$id.appdata.xml"
    install -D -m 644 packaging/linux/deluxepaint-mime.xml "$root/usr/share/mime/packages/deluxepaint.xml"
    for size in 16 32 48 64 128 256 512; do
        install -D -m 644 "$work/icons/icon_$size.png" "$root/usr/share/icons/hicolor/${size}x${size}/apps/deluxepaint.png"
    done
}

# The .deb.
deb="$work/deb"
lay_out "$deb"
install -D -m 644 README.md "$deb/usr/share/doc/deluxepaint/README.md"
mkdir -p "$deb/DEBIAN"
size=$(du -sk "$deb/usr" | cut -f1)
cat > "$deb/DEBIAN/control" <<EOF
Package: deluxepaint
Version: $version
Architecture: $deb_arch
Maintainer: jwindberg <noreply@users.noreply.github.com>
Installed-Size: $size
Depends: libc6 (>= 2.17)
Recommends: xdg-desktop-portal
Section: graphics
Priority: optional
Description: Paint and animate pictures, after the Amiga's DeluxePaint
 DeluxePaint re-creates Electronic Arts' DeluxePaint for the Amiga as a
 modern desktop program: palette painting with brushes, stencils and
 color cycling, perspective, and animation. It opens and saves IFF
 pictures and animations, PNG, GIF, JPEG, BMP, WebP, TIFF and PCX.
EOF
# Menus, file types and icons notice the new files.
cat > "$deb/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-mime-database >/dev/null && update-mime-database /usr/share/mime || true
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
EOF
cp "$deb/DEBIAN/postinst" "$deb/DEBIAN/postrm"
chmod 755 "$deb/DEBIAN/postinst" "$deb/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$deb" "$out/deluxepaint_${version}_${deb_arch}.deb" >/dev/null
echo "Made $out/deluxepaint_${version}_${deb_arch}.deb"

# The AppImage.
tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [ -z "$tool" ]; then
    echo "No appimagetool: no AppImage made."
    exit 0
fi
app="$work/AppDir"
lay_out "$app"
cp packaging/linux/$id.desktop "$app/"
cp "$work/icons/icon_256.png" "$app/deluxepaint.png"
ln -s usr/bin/deluxepaint "$app/AppRun"
# appimagetool's own AppStream check fetches the homepage, which a private
# repository refuses: check here without the network instead.
if command -v appstreamcli >/dev/null; then
    appstreamcli validate --no-net "packaging/linux/$id.appdata.xml"
fi
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$arch" "$tool" --no-appstream "$app" "$out/DeluxePaint-$version-$arch.AppImage"
echo "Made $out/DeluxePaint-$version-$arch.AppImage"
