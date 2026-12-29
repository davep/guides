#!/usr/bin/env bash
set -euo pipefail

# Build a Linux release tarball containing the binary, desktop entry, icons, and installer script.
# Usage: ./packaging/linux/build-tarball.sh
#
# Expects target/release/guides to already be built.
# Outputs target/dist/guides-<version>-linux-<arch>.tar.gz.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

BIN_PATH="$REPO_ROOT/target/release/guides"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Missing release binary: $BIN_PATH (run cargo build --release first)" >&2
  exit 1
fi

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
PKG_NAME="guides-${VERSION}-linux-${ARCH}"
OUT_DIR="$REPO_ROOT/target/dist"
STAGE_ROOT="$REPO_ROOT/target/tarball"
STAGE_DIR="$STAGE_ROOT/$PKG_NAME"
OUT_FILE="$OUT_DIR/${PKG_NAME}.tar.gz"

rm -rf "$STAGE_DIR"
mkdir -p "$OUT_DIR" "$STAGE_DIR"

cp "$BIN_PATH" "$STAGE_DIR/guides"
chmod 755 "$STAGE_DIR/guides"
cp "$REPO_ROOT/packaging/linux/org.davep.guides.desktop" "$STAGE_DIR/"
cp "$REPO_ROOT/packaging/linux/org.davep.guides.metainfo.xml" "$STAGE_DIR/"
cp "$REPO_ROOT/packaging/linux/install-desktop.sh" "$STAGE_DIR/"
chmod 755 "$STAGE_DIR/install-desktop.sh"
cp -R "$REPO_ROOT/assets/icons/hicolor" "$STAGE_DIR/hicolor"
cp "$REPO_ROOT/README.md" "$REPO_ROOT/LICENSE" "$REPO_ROOT/assets/fonts/LICENSE-DejaVu.txt" "$STAGE_DIR/"

tar -C "$STAGE_ROOT" -czf "$OUT_FILE" "$PKG_NAME"
rm -rf "$STAGE_DIR"
echo "Built Linux release tarball at $OUT_FILE"
