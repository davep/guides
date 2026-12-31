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

# 3. macOS multi-resolution .icns
# Note: macOS IconServices/Finder decodes `icp4` (16x16) and `icp5` (32x32) as legacy
# PackBits pixel data rather than PNG, causing corrupted rainbow static at small sizes.
# Match Apple's `iconutil` format: premultiplied PackBits ARGB in `ic04`/`ic05` for
# 16x16 and 32x32, and PNG chunks for all larger / @2x representations.
python3 - "$MASTER" "$OUT/Guides.icns" <<'EOF'
import os, struct, subprocess, sys, tempfile

master, dest = sys.argv[1], sys.argv[2]

def rle_encode_channel(channel: bytes) -> bytes:
    out = bytearray()
    i = 0
    n = len(channel)
    while i < n:
        run = 1
        while i + run < n and channel[i + run] == channel[i] and run < 130:
            run += 1
        if run >= 3:
            out.append(run + 125)
            out.append(channel[i])
            i += run
        else:
            lit_start = i
            while i < n and (i - lit_start) < 128:
                if i + 2 < n and channel[i] == channel[i + 1] == channel[i + 2]:
                    break
                i += 1
            lit = channel[lit_start:i]
            out.append(len(lit) - 1)
            out.extend(lit)
    return bytes(out)

def encode_argb_chunk(size: int, td: str) -> bytes:
    raw_path = os.path.join(td, f"{size}.rgba")
    subprocess.run(
        ["magick", master, "-filter", "Lanczos", "-resize", f"{size}x{size}",
         "-depth", "8", f"RGBA:{raw_path}"],
        check=True,
    )
    with open(raw_path, "rb") as f:
        rgba = f.read()
    if len(rgba) != size * size * 4:
        raise RuntimeError(f"Unexpected RGBA byte count for {size}x{size}: {len(rgba)}")
    a = bytearray(size * size)
    r = bytearray(size * size)
    g = bytearray(size * size)
    b = bytearray(size * size)
    for idx in range(size * size):
        sr, sg, sb, sa = rgba[idx * 4 : idx * 4 + 4]
        a[idx] = sa
        r[idx] = (sr * sa + 127) // 255
        g[idx] = (sg * sa + 127) // 255
        b[idx] = (sb * sa + 127) // 255
    return (
        b"ARGB"
        + rle_encode_channel(bytes(a))
        + rle_encode_channel(bytes(r))
        + rle_encode_channel(bytes(g))
        + rle_encode_channel(bytes(b))
    )

argb_entries = [
    (b"ic04", 16),   # 16x16 (premultiplied ARGB)
    (b"ic05", 32),   # 32x32 (premultiplied ARGB)
]

png_entries = [
    (b"ic11", 32),   # 16x16@2x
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
    for code, size in argb_entries:
        data = encode_argb_chunk(size, td)
        chunks.append(code + struct.pack(">I", 8 + len(data)) + data)

    cache = {}
    for code, size in png_entries:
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
