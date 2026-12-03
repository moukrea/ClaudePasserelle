#!/usr/bin/env python3
"""Build the repository's brand images from the app's mark, app/ui/logo.svg (black glyph):
the glyph in white, centred in a squircle of the default accent (coral), as in the title bar.

    python3 tools/make-icons.py      # needs Playwright for Python (pip install playwright; playwright install chromium)

Writes assets/logo.svg (the glyph), assets/icon.svg (the whole icon, any size),
assets/icon-256.png (README and release archive) and the app's window and bundle icons in
app/icons/ (PNG sizes Tauri reads, icon.ico for Windows and icon.icns for macOS; both need
Pillow).
"""
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORAL = "#e0532d"  # the default accent (app.js ACCENTS.coral, style.css --accent)
N = 3.0  # |x|^3 + |y|^3 = 1: a full squircle, the shape of app/ui/squircle.svg
GLYPH = 0.68  # the glyph's share of the mark, as in style.css (.mark .glyph)


def squircle_path(size=100, margin=0.0, steps=360):
    r = size / 2 - margin
    c = size / 2
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        ct, st = math.cos(t), math.sin(t)
        x = math.copysign(abs(ct) ** (2 / N), ct)
        y = math.copysign(abs(st) ** (2 / N), st)
        pts.append((c + r * x, c + r * y))
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + " Z"


def render_png(svg, png, size):
    """The SVG at size x size on a transparent background."""
    from playwright.sync_api import sync_playwright
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": size, "height": size})
        page.set_content(f'<style>html,body{{margin:0;background:transparent}}svg{{width:{size}px;height:{size}px;display:block}}</style>{svg.read_text()}')
        page.screenshot(path=str(png), omit_background=True)
        browser.close()


def main():
    assets = ROOT / "assets"
    assets.mkdir(exist_ok=True)
    logo = (ROOT / "app/ui/logo.svg").read_text()
    (assets / "logo.svg").write_text(logo)
    start = logo.index("<path")
    glyph = logo[start:logo.index("/>", start) + 2]
    glyph = glyph.replace('fill="#000"', 'fill="#fff"') if 'fill="#000"' in glyph else glyph.replace("<path", '<path fill="#fff"', 1)
    k = GLYPH * 94 / 100
    o = (100 - 100 * k) / 2
    (assets / "icon.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill="{CORAL}" d="{squircle_path(100, 3)}"/>'
        f'<g transform="translate({o:.3f} {o:.3f}) scale({k:.4f})">{glyph}</g></svg>\n')
    render_png(assets / "icon.svg", assets / "icon-256.png", 256)
    icons = ROOT / "app/icons"
    for name, size in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256),
                       ("256x256.png", 256), ("512x512.png", 512), ("icon.png", 1024)):
        render_png(assets / "icon.svg", icons / name, size)
    from PIL import Image
    Image.open(icons / "icon.png").save(icons / "icon.ico", sizes=[(s, s) for s in (16, 32, 48, 64, 128, 256)])
    Image.open(icons / "icon.png").save(icons / "icon.icns", format="ICNS")  # the macOS bundle
    print("written: assets/logo.svg assets/icon.svg assets/icon-256.png app/icons/*")


if __name__ == "__main__":
    main()
