#!/usr/bin/env python3
"""Render the README images: assets/header-{light,dark}.png and assets/screenshot-{light,dark}.png.

    python3 tools/readme-shots.py [preview URL]      # needs Playwright for Python and Pillow

The screenshots come from a running preview of app/ui backed by a daemon (default
http://127.0.0.1:18803/): they show that daemon's real hosts, models and usage. Look at every
image before committing it: no keys, emails, account names or other personal data.
"""
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageFilter
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets"
URL = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:18803/"
PAGE = "tiers"  # the page shown in the README
LOAD_MS = 13000  # the preview needs time to read the daemon's data


def with_shadow(png, dark):
    """The window on a transparent canvas with a soft shadow, as on a desktop."""
    win = Image.open(png).convert("RGBA")
    pad = 120
    canvas = Image.new("RGBA", (win.width + 2 * pad, win.height + 2 * pad), (0, 0, 0, 0))
    shadow = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    alpha = win.getchannel("A").point(lambda a: int(a * (0.55 if dark else 0.28)))
    shadow.paste(Image.new("RGBA", win.size, (0, 0, 0, 255)), (pad, pad + 36), alpha)
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(48)))
    canvas.alpha_composite(win, (pad, pad))
    canvas.save(png, optimize=True)


def screenshot(browser, theme):
    page = browser.new_page(viewport={"width": 1080, "height": 700}, device_scale_factor=2)
    page.goto(URL)
    page.evaluate(
        "([theme, page]) => { const s = (k, v) => localStorage.setItem('passerelle.' + k, v);"
        " s('theme', theme); s('lang', 'en'); s('accent', 'coral'); s('wcorder', 'macos'); s('wcside', 'left'); s('page', page); }",
        [theme, PAGE])
    page.reload()
    page.wait_for_timeout(LOAD_MS)
    # Bring the first tier row card to the top of the page, under the title bar.
    page.evaluate("""() => {
        const title = [...document.querySelectorAll('#page *')].find((e) => e.children.length === 0 && /^Passerelle: \\w+ tier/.test(e.textContent));
        const scroller = document.getElementById('page');
        if (!title || !scroller) return;
        let card = title; while (card.parentElement && !card.classList.contains('card')) card = card.parentElement;
        scroller.scrollTop += card.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 24;
    }""")
    page.wait_for_timeout(800)
    png = OUT / f"screenshot-{theme}.png"
    page.screenshot(path=str(png), omit_background=True)
    page.close()
    with_shadow(png, theme == "dark")


def header(browser, theme):
    """The icon and the name in the app's font."""
    ink = "#f2f2f0" if theme == "dark" else "#141414"
    font = (ROOT / "app/ui/fonts/ibm-plex-sans-latin-600-normal.woff2").as_uri()
    icon = (OUT / "icon.svg").as_uri()
    with tempfile.TemporaryDirectory() as d:
        html = Path(d) / "header.html"
        html.write_text(f"""<!doctype html><meta charset="utf-8"><style>
@font-face {{ font-family: Plex; src: url({font}); font-weight: 600; }}
html, body {{ margin: 0; background: transparent; }}
.h {{ display: flex; align-items: center; justify-content: center; gap: 26px; height: 160px; font: 600 60px Plex; letter-spacing: -.03em; color: {ink}; }}
img {{ width: 104px; height: 104px; }}
</style><div class="h"><img src="{icon}"><span>Claude Passerelle</span></div>""")
        page = browser.new_page(viewport={"width": 640, "height": 160}, device_scale_factor=2)
        page.goto(html.as_uri())
        page.wait_for_timeout(500)
        hp = OUT / f"header-{theme}.png"
        page.screenshot(path=str(hp), omit_background=True)
        page.close()
    im = Image.open(hp)
    im.crop(im.getchannel("A").getbbox()).save(hp, optimize=True)


def main():
    with sync_playwright() as p:
        browser = p.chromium.launch(args=["--allow-file-access-from-files"])
        for theme in ("light", "dark"):
            header(browser, theme)
            screenshot(browser, theme)
        browser.close()
    print("written:", *sorted(p.name for p in OUT.glob("*-*.png")))


if __name__ == "__main__":
    main()
