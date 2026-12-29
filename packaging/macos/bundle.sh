#!/usr/bin/env bash
set -euo pipefail

# Build and assemble a macOS Guides.app bundle (and optional .dmg) in target/bundle/.
# Usage: ./packaging/macos/bundle.sh [--universal] [--dmg] [--skip-build]
#
# Options:
#   --universal   Build arm64 + x86_64 binaries and combine with `lipo`
#   --dmg         Also package target/bundle/Guides-<version>-macos-<arch>.dmg
#   --skip-build  Reuse existing target/release/guides (ignored if --universal)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BUNDLE_ROOT="$REPO_ROOT/target/bundle"
APP_DIR="$BUNDLE_ROOT/Guides.app"

UNIVERSAL=0
BUILD_DMG=0
SKIP_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --universal) UNIVERSAL=1 ;;
    --dmg) BUILD_DMG=1 ;;
    --skip-build) SKIP_BUILD=1 ;;
    -h|--help)
      sed -n '3,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
if [[ -z "$VERSION" ]]; then
  echo "Failed to read package version from Cargo.toml" >&2
  exit 1
fi

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

if [[ "$UNIVERSAL" -eq 1 ]]; then
  ARCH_LABEL="universal"
  cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml" --target aarch64-apple-darwin
  cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml" --target x86_64-apple-darwin
  lipo -create \
    "$REPO_ROOT/target/aarch64-apple-darwin/release/guides" \
    "$REPO_ROOT/target/x86_64-apple-darwin/release/guides" \
    -output "$APP_DIR/Contents/MacOS/guides"
else
  ARCH_LABEL="$(uname -m)"
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
  fi
  cp "$REPO_ROOT/target/release/guides" "$APP_DIR/Contents/MacOS/guides"
fi

chmod +x "$APP_DIR/Contents/MacOS/guides"
cp "$REPO_ROOT/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$REPO_ROOT/assets/icons/Guides.icns" "$APP_DIR/Contents/Resources/Guides.icns"

# Keep bundled Info.plist version in sync with Cargo.toml.
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" "$APP_DIR/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VERSION" "$APP_DIR/Contents/Info.plist"

# Ad-hoc sign so Apple Silicon accepts the bundle once quarantine is cleared.
codesign --force --deep --sign - "$APP_DIR"
echo "Built ad-hoc signed macOS app bundle at $APP_DIR (version $VERSION, $ARCH_LABEL)"

if [[ "$BUILD_DMG" -eq 1 ]]; then
  DMG_NAME="Guides-${VERSION}-macos-${ARCH_LABEL}.dmg"
  DMG_PATH="$BUNDLE_ROOT/$DMG_NAME"
  STAGING_DIR="$BUNDLE_ROOT/dmg-staging"

  rm -rf "$STAGING_DIR" "$DMG_PATH"
  mkdir -p "$STAGING_DIR"
  cp -R "$APP_DIR" "$STAGING_DIR/Guides.app"
  ln -s /Applications "$STAGING_DIR/Applications"

  hdiutil create \
    -volname "Guides $VERSION" \
    -srcfolder "$STAGING_DIR" \
    -ov \
    -format UDZO \
    "$DMG_PATH"

  rm -rf "$STAGING_DIR"
  echo "Built macOS disk image at $DMG_PATH"
fi
