#!/bin/bash
# Builds DeluxePaint.app from this checkout. By default for this Mac's own
# processor, into /Applications; the release workflow builds it for Apple
# silicon and Intel both and makes a disk image of it:
#
#   tools/make_mac_app.sh                      # into /Applications
#   tools/make_mac_app.sh ~/Applications
#   tools/make_mac_app.sh --universal --dmg target/packages
#
# The app opens IFF pictures and animations from the Finder, and is offered
# for PNG, GIF and the other formats under Open With. It signs the app with
# this Mac's Developer ID or Apple Development identity (or
# DELUXEPAINT_SIGN_IDENTITY), or else ad hoc.
#
# Written for the bash 3.2 that comes with macOS.
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
    echo "make_mac_app.sh makes a Mac app, so it runs on a Mac." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
universal=false
dmg=""
dest="/Applications"
while [ $# -gt 0 ]; do
    case "$1" in
        --universal) universal=true ;;
        --dmg) dmg="$2"; shift ;;
        *) dest="$1" ;;
    esac
    shift
done
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/DeluxePaint.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"

if $universal; then
    cargo build --release --locked --target aarch64-apple-darwin
    cargo build --release --locked --target x86_64-apple-darwin
    lipo -create -output "$app/MacOS/DeluxePaint" \
        target/aarch64-apple-darwin/release/DeluxePaint \
        target/x86_64-apple-darwin/release/DeluxePaint
else
    cargo build --release --locked
    cp target/release/DeluxePaint "$app/MacOS/DeluxePaint"
fi
sed "s/VERSION/$version/g" packaging/macos/Info.plist > "$app/Info.plist"

cargo run --release --locked -q -p deluxepaint --example make_icons -- "$work/icons"
iconset="$work/DeluxePaint.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    cp "$work/icons/icon_$size.png" "$iconset/icon_${size}x${size}.png"
    cp "$work/icons/icon_$((size * 2)).png" "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Resources/DeluxePaint.icns"

identity="${DELUXEPAINT_SIGN_IDENTITY:-}"
if [ -z "$identity" ]; then
    identities=$(security find-identity -v -p codesigning 2>/dev/null || true)
    for kind in "Developer ID Application" "Apple Development"; do
        identity=$(printf '%s\n' "$identities" | grep -o "\"$kind: [^\"]*\"" | head -n 1 | tr -d '"' || true)
        [ -n "$identity" ] && break
    done
fi
if [ -n "$identity" ]; then
    codesign --force --sign "$identity" "$work/DeluxePaint.app"
    echo "Signed by $identity"
else
    codesign --force --sign - "$work/DeluxePaint.app"
    echo "No signing identity: signed ad hoc"
fi

if [ -n "$dmg" ]; then
    # A disk image with the app and a link to Applications to drag it to.
    mkdir -p "$dmg" "$work/image"
    ditto "$work/DeluxePaint.app" "$work/image/DeluxePaint.app"
    ln -s /Applications "$work/image/Applications"
    file="$dmg/DeluxePaint-$version-macOS.dmg"
    rm -f "$file"
    hdiutil create -volname "DeluxePaint $version" -srcfolder "$work/image" -ov -format UDZO "$file"
    echo "Made $file"
    exit 0
fi

mkdir -p "$dest"
rm -rf "$dest/DeluxePaint.app"
ditto "$work/DeluxePaint.app" "$dest/DeluxePaint.app"
# So Finder and Launchpad notice the new version, its icon and file types.
touch "$dest/DeluxePaint.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$dest/DeluxePaint.app" || true
echo "DeluxePaint $version is in $dest/DeluxePaint.app"
