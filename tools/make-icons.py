#!/usr/bin/env python3
"""Build the app's mark and the repository's brand images from the drawings in assets/brand/.

    python3 tools/make-icons.py      # needs numpy and Pillow; Playwright for Python for the PNGs
                                     # (pip install playwright; playwright install chromium)

assets/brand/ holds the artwork, 1516 px square, every layer in the same frame:
  glyph.png       the bridge and the spark, white on transparent
  squircle.png    the squircle, in the default accent (coral)
  icon-light.png  the whole logo, white glyph (reference for the proportions)
  icon-dark.png   the whole logo, black glyph (reference)

Both layers are traced into vector paths in the same 100 x 100 frame, so the glyph keeps its
place and size inside the squircle at any scale:
  app/ui/logo.svg      the glyph; the app paints it white or black (style.css --on-accent)
  app/ui/squircle.svg  the squircle; the app paints it in the chosen accent (--accent)
  assets/logo.svg, assets/icon.svg (the whole icon in coral with a white glyph, a small margin
  around it), assets/icon-256.png, and the window and bundle icons in app/icons/ (PNG sizes Tauri
  reads, icon.ico for Windows, icon.icns for macOS).
"""
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets/brand"
CORAL = "#e0532d"  # the default accent (app.js ACCENTS.coral, style.css --accent), as in squircle.png
MARGIN = 0.03  # room around the squircle in the icon files, so it is not cut by the dock or taskbar
TOLERANCE = 0.3  # how far, in source pixels, a traced path may stray from the drawing


def alpha(png):
    """The drawing's coverage, 0 to 1, padded with an empty border so every outline closes."""
    a = np.asarray(Image.open(png).convert("RGBA"), dtype=np.float64)[..., 3] / 255.0
    return np.pad(a, 1)


def outlines(f, level=0.5):
    """Marching squares: the closed outlines where the coverage crosses `level`, with sub-pixel
    positions read from the anti-aliased edge. Points are (x, y) in the unpadded frame."""
    h, w = f.shape
    tl, tr, br, bl = f[:-1, :-1], f[:-1, 1:], f[1:, 1:], f[1:, :-1]
    case = (tl > level) * 8 + (tr > level) * 4 + (br > level) * 2 + (bl > level) * 1
    centre = (tl + tr + br + bl) / 4 > level
    # Edges of a cell: 0 top, 1 right, 2 bottom, 3 left. Pairs to join, by case.
    table = {1: [(3, 2)], 2: [(2, 1)], 3: [(3, 1)], 4: [(1, 0)], 6: [(2, 0)], 7: [(3, 0)],
             8: [(0, 3)], 9: [(0, 2)], 11: [(0, 1)], 12: [(1, 3)], 13: [(1, 2)], 14: [(2, 3)]}

    def key(i, j, e):  # the same crossing seen from both cells that share the edge
        return {0: ("h", i, j), 1: ("v", i, j + 1), 2: ("h", i + 1, j), 3: ("v", i, j)}[e]

    nxt = {}
    for i, j in zip(*np.nonzero((case > 0) & (case < 15))):
        c = int(case[i, j])
        if c == 5:
            pairs = [(3, 0), (1, 2)] if centre[i, j] else [(3, 2), (1, 0)]
        elif c == 10:
            pairs = [(0, 1), (2, 3)] if centre[i, j] else [(0, 3), (2, 1)]
        else:
            pairs = table[c]
        for a, b in pairs:  # oriented: the drawing stays on the same side of every outline
            nxt[key(i, j, a)] = key(i, j, b)

    def point(k):
        kind, i, j = k
        if kind == "h":  # between (i, j) and (i, j + 1)
            a, b = f[i, j], f[i, j + 1]
            return (j + (level - a) / (b - a) - 1, i - 1)
        a, b = f[i, j], f[i + 1, j]
        return (j - 1, i + (level - a) / (b - a) - 1)

    loops, seen = [], set()
    for start in nxt:
        if start in seen:
            continue
        loop, k = [], start
        while k not in seen:
            seen.add(k)
            loop.append(point(k))
            k = nxt[k]
        if len(loop) > 8:
            loops.append(np.array(loop))
    return loops


def simplify(pts, tol):
    """Ramer-Douglas-Peucker on a closed outline."""
    def rdp(p):
        if len(p) < 3:
            return p
        a, b = p[0], p[-1]
        d = b - a
        n = np.hypot(*d)
        dist = np.abs(d[0] * (p[:, 1] - a[1]) - d[1] * (p[:, 0] - a[0])) / n if n else np.hypot(*(p - a).T)
        i = int(np.argmax(dist))
        if dist[i] <= tol:
            return np.array([a, b])
        return np.vstack([rdp(p[: i + 1])[:-1], rdp(p[i:])])
    # Split the loop at its farthest pair of points so both halves are open curves.
    far = int(np.argmax(np.hypot(*(pts - pts[0]).T)))
    first = rdp(pts[: far + 1])
    second = rdp(np.vstack([pts[far:], pts[:1]]))
    return np.vstack([first[:-1], second[:-1]])


def trace(png, size):
    """The drawing as one SVG path, scaled from its pixel frame to 0..size."""
    f = alpha(png)
    scale = size / (f.shape[1] - 2)
    parts = []
    for loop in outlines(f):
        pts = simplify(loop, TOLERANCE) * scale
        parts.append("M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + "Z")
    return "".join(parts)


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
    glyph = trace(BRAND / "glyph.png", 100)
    squircle = trace(BRAND / "squircle.png", 100)
    svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill="{fill}" d="{d}"/></svg>\n'
    (ROOT / "app/ui/logo.svg").write_text(svg.format(fill="#000", d=glyph))
    (ROOT / "app/ui/squircle.svg").write_text(svg.format(fill="#000", d=squircle))

    assets = ROOT / "assets"
    (assets / "logo.svg").write_text(svg.format(fill="#000", d=glyph))
    k = 1 - 2 * MARGIN
    (assets / "icon.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">'
        f'<g transform="translate({50 * (1 - k):.3f} {50 * (1 - k):.3f}) scale({k:.4f})">'
        f'<path fill="{CORAL}" d="{squircle}"/><path fill="#fff" d="{glyph}"/></g></svg>\n')
    render_png(assets / "icon.svg", assets / "icon-256.png", 256)
    icons = ROOT / "app/icons"
    for name, size in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256),
                       ("256x256.png", 256), ("512x512.png", 512), ("icon.png", 1024)):
        render_png(assets / "icon.svg", icons / name, size)
    Image.open(icons / "icon.png").save(icons / "icon.ico", sizes=[(s, s) for s in (16, 32, 48, 64, 128, 256)])
    Image.open(icons / "icon.png").save(icons / "icon.icns", format="ICNS")  # the macOS bundle
    print("written: app/ui/logo.svg app/ui/squircle.svg assets/logo.svg assets/icon.svg assets/icon-256.png app/icons/*")


if __name__ == "__main__":
    main()
