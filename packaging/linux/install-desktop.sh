#!/usr/bin/env bash
set -euo pipefail

# Install the Freedesktop .desktop entry, AppStream metadata, and hicolor icons for Linux (X11 & Wayland).
# Works both from the repository checkout and from an unpacked release tarball.
# Usage: ./install-desktop.sh [SHARE_DIR]
# Defaults to ~/.local/share (user install). Pass /usr/local/share or /usr/share for system installs.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SHARE_DIR="${1:-${XDG_DATA_HOME:-$HOME/.local/share}}"

if [[ -f "$SCRIPT_DIR/org.davep.guides.desktop" && -d "$SCRIPT_DIR/hicolor" ]]; then
  # Running from an unpacked release tarball
  DESKTOP_SRC="$SCRIPT_DIR/org.davep.guides.desktop"
  METAINFO_SRC="$SCRIPT_DIR/org.davep.guides.metainfo.xml"
  HICOLOR_SRC="$SCRIPT_DIR/hicolor"
else
  # Running from the repository checkout
  REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
  DESKTOP_SRC="$REPO_ROOT/packaging/linux/org.davep.guides.desktop"
  METAINFO_SRC="$REPO_ROOT/packaging/linux/org.davep.guides.metainfo.xml"
  HICOLOR_SRC="$REPO_ROOT/assets/icons/hicolor"
fi

install -Dm644 \
  "$DESKTOP_SRC" \
  "$SHARE_DIR/applications/org.davep.guides.desktop"

if [[ -f "$METAINFO_SRC" ]]; then
  install -Dm644 \
    "$METAINFO_SRC" \
    "$SHARE_DIR/metainfo/org.davep.guides.metainfo.xml"
fi

for size in 16 32 48 128 256 512; do
  install -Dm644 \
    "$HICOLOR_SRC/${size}x${size}/apps/org.davep.guides.png" \
    "$SHARE_DIR/icons/hicolor/${size}x${size}/apps/org.davep.guides.png"
done

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$SHARE_DIR/icons/hicolor" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$SHARE_DIR/applications" || true
fi

echo "Installed Guides desktop entry and hicolor icons into $SHARE_DIR"
