#!/bin/bash
# Sets DeluxePaint's version for the next release, everywhere it's written:
# Cargo.toml (and so Cargo.lock, the About box and the packages) and the
# Linux metadata's release list, and starts release-notes/<version>.md.
# Then edit the notes, commit, tag and push (RELEASING.md).
#
#   tools/bump_version.sh 0.2.0
#
# It uses GNU sed, so run it on Linux.
set -euo pipefail
cd "$(dirname "$0")/.."

new="${1:-}"
if ! printf '%s' "$new" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    echo "Usage: tools/bump_version.sh X.Y.Z" >&2
    exit 1
fi
old=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
today=$(date +%Y-%m-%d)

# The workspace's version, the one [workspace.package] line.
sed -i.bak "0,/^version *= *\"$old\"/s//version = \"$new\"/" Cargo.toml && rm Cargo.toml.bak
cargo update --workspace --offline -q 2>/dev/null || cargo update --workspace -q

meta=packaging/linux/io.github.jwindberg.DeluxePaint.appdata.xml
if ! grep -q "release version=\"$new\"" "$meta"; then
    sed -i.bak "s|  <releases>|  <releases>\n    <release version=\"$new\" date=\"$today\"/>|" "$meta" && rm "$meta.bak"
fi

notes="release-notes/$new.md"
if [ ! -f "$notes" ]; then
    cat > "$notes" <<NOTES
DeluxePaint $new.

**New since $old**
- 
NOTES
fi
echo "DeluxePaint is now $new (was $old). Write $notes, then follow RELEASING.md."
