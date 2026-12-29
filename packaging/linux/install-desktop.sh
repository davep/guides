#!/usr/bin/env bash
set -euo pipefail

# Install the Freedesktop .desktop entry and hicolor icons for Linux (X11 & Wayland).
# Usage: ./packaging/linux/install-desktop.sh [SHARE_DIR]
# Defaults to ~/.local/share (user install). Pass /usr/local/share or /usr/share for system installs.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
SHARE_DIR="${1:-${XDG_DATA_HOME:-$HOME/.local/share}}"

install -Dm644 \
  "$REPO_ROOT/packaging/linux/org.davep.guides.desktop" \
  "$SHARE_DIR/applications/org.davep.guides.desktop"

for size in 16 32 48 128 256 512; do
  install -Dm644 \
    "$REPO_ROOT/assets/icons/hicolor/${size}x${size}/apps/org.davep.guides.png" \
    "$SHARE_DIR/icons/hicolor/${size}x${size}/apps/org.davep.guides.png"
done

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$SHARE_DIR/icons/hicolor" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$SHARE_DIR/applications" || true
fi

echo "Installed Guides desktop entry and hicolor icons into $SHARE_DIR"
