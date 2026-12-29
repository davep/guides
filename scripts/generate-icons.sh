#!/usr/bin/env bash
set -euo pipefail

# Regenerate all platform icons from assets/icons/icon-1024.png.
# Requires: ImageMagick (`magick`) and `python3`.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT="$REPO_ROOT/assets/icons"
MASTER="$OUT/icon-1024.png"

if [[ ! -f "$MASTER" ]]; then
  echo "Missing master icon: $MASTER" >&2
  exit 1
fi

# 1. Embedded runtime PNG (256x256)
magick "$MASTER" -filter Lanczos -resize 256x256 -strip "PNG32:$OUT/icon-256.png"

# 2. Windows multi-size .ico
magick "$MASTER" -filter Lanczos \
  \( -clone 0 -resize 16x16 \) \
  \( -clone 0 -resize 24x24 \) \
  \( -clone 0 -resize 32x32 \) \
  \( -clone 0 -resize 48x48 \) \
  \( -clone 0 -resize 64x64 \) \
  \( -clone 0 -resize 128x128 \) \
  \( -clone 0 -resize 256x256 \) \
  -delete 0 -strip "$OUT/guides.ico"

# 3. macOS multi-resolution .icns (standard Apple PNG-in-ICNS format)
python3 - "$MASTER" "$OUT/Guides.icns" <<'EOF'
import os, struct, subprocess, sys, tempfile

master, dest = sys.argv[1], sys.argv[2]
entries = [
    (b"icp4", 16),   # 16x16
    (b"ic11", 32),   # 16x16@2x
    (b"icp5", 32),   # 32x32
    (b"ic12", 64),   # 32x32@2x
    (b"ic07", 128),  # 128x128
    (b"ic13", 256),  # 128x128@2x
    (b"ic08", 256),  # 256x256
    (b"ic14", 512),  # 256x256@2x
    (b"ic09", 512),  # 512x512
    (b"ic10", 1024), # 512x512@2x
]

chunks = []
with tempfile.TemporaryDirectory() as td:
    cache = {}
    for code, size in entries:
        if size not in cache:
            out_png = os.path.join(td, f"{size}.png")
            subprocess.run(
                ["magick", master, "-filter", "Lanczos",
                 "-resize", f"{size}x{size}", "-strip", f"PNG32:{out_png}"],
                check=True,
            )
            with open(out_png, "rb") as f:
                cache[size] = f.read()
        data = cache[size]
        chunks.append(code + struct.pack(">I", 8 + len(data)) + data)

body = b"".join(chunks)
with open(dest, "wb") as f:
    f.write(b"icns" + struct.pack(">I", 8 + len(body)) + body)
EOF

# 4. Linux Freedesktop hicolor icon sizes
for size in 16 32 48 128 256 512; do
  dir="$OUT/hicolor/${size}x${size}/apps"
  mkdir -p "$dir"
  magick "$MASTER" -filter Lanczos -resize "${size}x${size}" -strip "PNG32:$dir/org.davep.guides.png"
done

echo "Regenerated platform icons in $OUT"
