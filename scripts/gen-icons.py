"""Generate the Riffle icon set from assets/icon-source.webp.

Usage:
    python -m pip install pillow
    python scripts/gen-icons.py

Outputs:
    src-tauri/icons/32x32.png
    src-tauri/icons/128x128.png
    src-tauri/icons/128x128@2x.png
    src-tauri/icons/icon.png          (1024 master, used by bundlers / README)
    src-tauri/icons/icon.ico          (multi-size 16..256, PNG-compressed entries)
    src/assets/app-icon.png           (128, shown inside the settings UI)
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "assets" / "icon-source.webp"
OUT_DIR = ROOT / "src-tauri" / "icons"
UI_DIR = ROOT / "src" / "assets"

ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
MASTER_SIZE = 1024
PADDING_RATIO = 0.02


def load_master() -> Image.Image:
    im = Image.open(SOURCE).convert("RGBA")
    alpha = im.getchannel("A")
    # Ignore negligible alpha fringes when computing the artwork bounds.
    bbox = alpha.point(lambda v: 255 if v > 4 else 0).getbbox()
    if bbox:
        im = im.crop(bbox)
    inner = round(MASTER_SIZE * (1 - PADDING_RATIO * 2))
    scale = min(inner / im.width, inner / im.height)
    w, h = max(1, round(im.width * scale)), max(1, round(im.height * scale))
    resized = im.resize((w, h), Image.Resampling.LANCZOS)
    canvas = Image.new("RGBA", (MASTER_SIZE, MASTER_SIZE), (0, 0, 0, 0))
    canvas.alpha_composite(resized, ((MASTER_SIZE - w) // 2, (MASTER_SIZE - h) // 2))
    return canvas


def resize(master: Image.Image, size: int) -> Image.Image:
    return master.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    UI_DIR.mkdir(parents=True, exist_ok=True)
    master = load_master()

    master.save(OUT_DIR / "icon.png", optimize=True)
    for name, size in [
        ("32x32.png", 32),
        ("128x128.png", 128),
        ("128x128@2x.png", 256),
    ]:
        resize(master, size).save(OUT_DIR / name, optimize=True)

    frames = [resize(master, s) for s in ICO_SIZES]
    # Pillow writes each supplied frame as a PNG-compressed ICO entry.
    frames[-1].save(
        OUT_DIR / "icon.ico",
        format="ICO",
        sizes=[(s, s) for s in ICO_SIZES],
        append_images=frames[:-1],
    )

    resize(master, 128).save(UI_DIR / "app-icon.png", optimize=True)
    print(f"Generated Riffle icons in {OUT_DIR} and {UI_DIR}")


if __name__ == "__main__":
    main()
