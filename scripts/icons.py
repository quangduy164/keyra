"""Regenerate the two bundled Windows icons with Pillow and resvg-py."""
from io import BytesIO
from pathlib import Path

import resvg_py
from PIL import Image

assets = Path(__file__).resolve().parents[1] / "crates/keyra-app/assets"
sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]


def export(name, svg):
    frames = []
    for n in sizes:
        data = resvg_py.svg_to_bytes(svg_string=svg, width=n * 4, height=n * 4)
        image = Image.open(BytesIO(data)).convert("RGBA")
        frames.append(image.resize((n, n), Image.Resampling.LANCZOS))
    frames[-1].save(
        assets / name, sizes=[(n, n) for n in sizes], append_images=frames[:-1]
    )


logo = (assets / "keyra.svg").read_text(encoding="utf8")
export("keyra.ico", logo)
for blue, gray in {
    "338BFF": "8391A6",
    "174DD4": "455268",
    "73B9FF": "9FAFC4",
    "C5F4FF": "DFE5ED",
}.items():
    logo = logo.replace(blue, gray)
export("keyra-off.ico", logo)
