#!/usr/bin/env bash
set -euo pipefail

# Build a Linux AppImage from target/release/guides using appimagetool.
# Usage: ./packaging/linux/build-appimage.sh [APPIMAGETOOL_BIN]
#
# Expects target/release/guides to already be built.
# Outputs target/dist/Guides-<version>-linux-<arch>.AppImage.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
APPIMAGETOOL="${1:-appimagetool}"

BIN_PATH="$REPO_ROOT/target/release/guides"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Missing release binary: $BIN_PATH (run cargo build --release first)" >&2
  exit 1
fi

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
OUT_DIR="$REPO_ROOT/target/dist"
APPDIR="$REPO_ROOT/target/appimage/Guides.AppDir"
OUT_FILE="$OUT_DIR/Guides-${VERSION}-linux-${ARCH}.AppImage"

rm -rf "$APPDIR"
mkdir -p "$OUT_DIR" "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/metainfo"

cp "$BIN_PATH" "$APPDIR/usr/bin/guides"
chmod 755 "$APPDIR/usr/bin/guides"

cp "$REPO_ROOT/packaging/linux/org.davep.guides.desktop" "$APPDIR/org.davep.guides.desktop"
cp "$REPO_ROOT/packaging/linux/org.davep.guides.desktop" "$APPDIR/usr/share/applications/org.davep.guides.desktop"
cp "$REPO_ROOT/packaging/linux/org.davep.guides.metainfo.xml" "$APPDIR/usr/share/metainfo/org.davep.guides.metainfo.xml"
cp "$REPO_ROOT/assets/icons/hicolor/256x256/apps/org.davep.guides.png" "$APPDIR/org.davep.guides.png"
ln -sf org.davep.guides.png "$APPDIR/.DirIcon"

for size in 16 32 48 128 256 512; do
  mkdir -p "$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps"
  cp "$REPO_ROOT/assets/icons/hicolor/${size}x${size}/apps/org.davep.guides.png" \
     "$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps/org.davep.guides.png"
done

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/guides" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

ARCH="$ARCH" "$APPIMAGETOOL" "$APPDIR" "$OUT_FILE"
chmod 755 "$OUT_FILE"
echo "Built Linux AppImage at $OUT_FILE"
