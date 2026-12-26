"""Makes the icons of the desktop programs from icon.svg.

Needs Playwright with Chromium, and Pillow: python editor/assets/icon/make.py
"""

import io
import struct
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
# Kinds of pictures in the file for macOS, with their sizes.
MAC = {b"icp4": 16, b"icp5": 32, b"ic11": 32, b"ic12": 64, b"ic07": 128, b"ic13": 256, b"ic08": 256, b"ic14": 512, b"ic09": 512}
WINDOWS = [16, 24, 32, 48, 64, 256]
# Icons of macOS leave some room at each side.
ROOM = 0.09


def draw(page, size, room=0.0):
    svg = (HERE / "icon.svg").read_text()
    page.set_viewport_size({"width": size, "height": size})
    own = f"position:absolute;left:{room:.0%};top:{room:.0%};width:{1 - 2 * room:.0%}"
    page.set_content(f'<body style="margin:0;background:none"><div style="{own}">{svg.replace("<svg", "<svg style=display:block", 1)}</div>')
    return page.screenshot(omit_background=True)


def for_windows(picture, size):
    """Small pictures as bitmaps, which every compiler of resources takes. Only the largest is a PNG."""
    if size == 256:
        return picture
    rows = Image.open(io.BytesIO(picture)).convert("RGBA").transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    # The mask is empty, since the colours say what is transparent.
    mask = bytes((size + 31) // 32 * 4 * size)
    return struct.pack("<IiiHHIIiiII", 40, size, 2 * size, 1, 32, 0, len(rows) + len(mask), 0, 0, 0, 0) + rows + mask


def main():
    with sync_playwright() as play:
        page = play.chromium.launch().new_page()
        (HERE / "icon.png").write_bytes(draw(page, 256))
        parts = b"".join(kind + struct.pack(">I", 8 + len(own)) + own
                         for kind, size in MAC.items() for own in [draw(page, size, ROOM)])
        (HERE / "icon.icns").write_bytes(b"icns" + struct.pack(">I", 8 + len(parts)) + parts)
        pictures = [for_windows(draw(page, size), size) for size in WINDOWS]
    head, place = struct.pack("<HHH", 0, 1, len(WINDOWS)), 6 + 16 * len(WINDOWS)
    for size, own in zip(WINDOWS, pictures):
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(own), place)
        place += len(own)
    (HERE / "icon.ico").write_bytes(head + b"".join(pictures))


if __name__ == "__main__":
    main()
