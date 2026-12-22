#!/usr/bin/env python3
"""A macOS .icns from one square PNG, without iconutil (for building
Warpzone.app on Linux): png-to-icns.py IN.png OUT.icns. PNG-coded entries of
16 to 512 px; scaled with Pillow when it is there, else the PNG as it is (256)."""
import io, struct, sys

src, out = sys.argv[1], sys.argv[2]
raw = open(src, "rb").read()
# (type, size): the PNG-coded types macOS 10.7+ reads.
TYPES = [("icp4", 16), ("icp5", 32), ("ic07", 128), ("ic08", 256), ("ic09", 512), ("ic11", 32), ("ic12", 64), ("ic13", 256), ("ic14", 512)]
entries = []
try:
    from PIL import Image
    img = Image.open(io.BytesIO(raw)).convert("RGBA")
    for t, s in TYPES:
        b = io.BytesIO()
        img.resize((s, s), Image.LANCZOS).save(b, "PNG")
        entries.append((t, b.getvalue()))
except ImportError:
    entries.append(("ic08", raw))
body = b"".join(t.encode() + struct.pack(">I", 8 + len(d)) + d for t, d in entries)
with open(out, "wb") as f:
    f.write(b"icns" + struct.pack(">I", 8 + len(body)) + body)
