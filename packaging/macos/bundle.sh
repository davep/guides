#!/usr/bin/env bash
set -euo pipefail

# Build and assemble a macOS Guides.app bundle in target/bundle/Guides.app.
# Usage: ./packaging/macos/bundle.sh [--skip-build]

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
APP_DIR="$REPO_ROOT/target/bundle/Guides.app"

if [[ "${1:-}" != "--skip-build" ]]; then
  cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
fi

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$REPO_ROOT/target/release/guides" "$APP_DIR/Contents/MacOS/guides"
cp "$REPO_ROOT/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$REPO_ROOT/assets/icons/Guides.icns" "$APP_DIR/Contents/Resources/Guides.icns"

echo "Built macOS app bundle at $APP_DIR"
