#!/usr/bin/env python3
"""Draws every picture of Alpona that is not a plain screenshot: Store art and tiles, the README banner, the
social preview and the feature pictures. All use the drawing and the fonts of the site.

    python3 packaging/store/art.py [name ...]      only pictures whose path contains one of the names

Needs Google Chrome (or CHROME=path), rsvg-convert and cwebp. Screenshots come from site/static/img.
"""
import os, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
IMG = REPO / "site/static/img"
sys.path.insert(0, str(REPO / "site"))
from build import alpona  # noqa: E402

CHROME = os.environ.get("CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
ICON = REPO / "packaging/icon.svg"
STYLE = f"""
@font-face {{ font-family: Baloo; src: url(file://{REPO}/site/static/fonts/baloo-da-2.woff2); font-weight: 500 800 }}
@font-face {{ font-family: Name; src: url(file://{REPO}/site/static/fonts/baloo-da-2-name.woff2) }}
@font-face {{ font-family: Hind; src: url(file://{REPO}/site/static/fonts/hind-siliguri-400.woff2) }}
* {{ box-sizing: border-box; margin: 0 }}
body {{ background: #24105c; color: #fff; overflow: hidden; position: relative; width: 100vw; height: 100vh;
  font: 400 26px/1.4 Hind; }}
.alpona {{ position: absolute; translate: -50% -50%; overflow: visible }}
.paste {{ fill: none; stroke: #fff; stroke-width: 2.6; stroke-linejoin: round; stroke-linecap: round }}
.dots {{ fill: #fff }}
h1, h2, b {{ font-family: Baloo; font-weight: 700; line-height: 1.04; letter-spacing: -.015em; text-wrap: balance }}
b {{ letter-spacing: 0; line-height: 1 }}
i {{ font: 400 1em/1 Name; opacity: .72 }}
p {{ color: #e6defc; text-wrap: balance }}
.name {{ display: flex; align-items: center; gap: .35em }}
.name img {{ height: 1.35em }}
.at {{ position: absolute }}
.shot {{ position: absolute; border-radius: 14px; box-shadow: 0 30px 70px -10px #0c0428d0 }}
"""


def drawing(x, y, size):
    return alpona().replace('<svg class="alpona"', f'<svg class="alpona" style="left:{x}px;top:{y}px;width:{size}px"')


def name(style, bengali=True):
    return (f'<div class="at name" style="{style}"><img src="file://{ICON}"><b>Alpona</b>'
            + ("<i>আলপনা</i>" if bengali else "") + "</div>")


def feature(title, text, shot):
    """A headline beside a screenshot that runs off the edge."""
    return (1600, 900, drawing(170, 1130, 1100) + f'<div class="at" style="left:90px;top:120px;width:500px">'
            f'<h2 style="font-size:76px">{title}</h2><p style="font-size:31px;margin-top:28px">{text}</p></div>'
            f'<img class="shot" src="file://{IMG}/{shot}" style="left:660px;top:120px;height:860px">')


SAY = "See what fills your disk.<br>Sweep out what you choose."
WHERE = "Free software for macOS, Linux and Windows"
poster = (720, 1080, drawing(360, 455, 760) + name("left:0;right:0;justify-content:center;top:890px;font-size:92px", False))
box = (1080, 1080, drawing(540, 445, 850) + name("left:0;right:0;justify-content:center;top:898px;font-size:110px", False))
hero = (1920, 1080, drawing(960, 455, 1500))  # the Store covers the lower third and allows no text here

# path: (width, height, html, scale)
PICTURES = {
    HERE / "images/hero-1920x1080.png": (*hero, 1),
    HERE / "images/hero-3840x2160.png": (*hero, 2),
    HERE / "images/poster-720x1080.png": (*poster, 1),
    HERE / "images/poster-1440x2160.png": (*poster, 2),
    HERE / "images/box-1080x1080.png": (*box, 1),
    HERE / "images/box-2160x2160.png": (*box, 2),
    # GitHub and link previews show 2:1 and crop the sides a little.
    IMG / "social.png": (1280, 640, drawing(1090, 320, 860) + name("left:80px;top:78px;font-size:44px")
                         + f'<h1 class="at" style="left:80px;top:190px;font-size:73px;width:640px">{SAY}</h1>'
                         f'<p class="at" style="left:80px;top:515px;font-size:29px">{WHERE}</p>', 1),
    IMG / "banner.webp": (1600, 560, drawing(1290, 280, 1060) + name("left:90px;top:70px;font-size:52px")
                          + f'<h1 class="at" style="left:90px;top:170px;font-size:68px;width:640px">{SAY}</h1>'
                          f'<p class="at" style="left:90px;top:474px;font-size:30px">{WHERE}</p>', 1),
    IMG / "feature.png": (1024, 500, drawing(870, 250, 700) + name("left:60px;top:58px;font-size:40px", False)
                          + f'<h1 class="at" style="left:60px;top:165px;font-size:54px;width:440px">{SAY}</h1>', 1),
    IMG / "feature-map.webp": (*feature("Your whole disk in one picture", "Each ring goes one folder deeper. "
                               "A wide slice is a big folder.", "map.webp"), 1),
    IMG / "feature-review.webp": (*feature("Nothing goes before you have seen it", "Dry run is on from the start: "
                                  "every path, every reason, no changes.", "review.webp"), 1),
    IMG / "feature-smart-scan.webp": (*feature("Finds what is safe to clear", "Caches, logs, old installers and "
                                      "build files, each marked by risk.", "smart-scan.webp"), 1),
    IMG / "feature-apps.webp": (*feature("Uninstall, then clear what stayed", "Knows where thousands of apps leave "
                                "their files.", "apps-windows.webp"), 1),
}
# Windows shows tile files by these names: https://learn.microsoft.com/windows/apps/design/style/iconography
TILES = {"StoreLogo": 50, "Square44x44Logo": 44, "Square44x44Logo.scale-200": 88, "Square71x71Logo": 71,
         "Square150x150Logo": 150, "Square150x150Logo.scale-200": 300,
         **{f"Square44x44Logo.targetsize-{n}{form}": n for n in (16, 24, 32, 48, 256)
            for form in ("", "_altform-unplated", "_altform-lightunplated")}}


def draw(path, w, h, body, scale):
    with tempfile.TemporaryDirectory() as t:
        page, png = Path(t, "p.html"), Path(t, "p.png")
        page.write_text(f"<!doctype html><meta charset=utf-8><style>{STYLE}</style><body>{body}", encoding="utf-8")
        subprocess.run([CHROME, "--headless=new", f"--user-data-dir={t}/c", "--hide-scrollbars", "--no-first-run",
                        "--allow-file-access-from-files", f"--force-device-scale-factor={scale}",
                        f"--window-size={w},{h}", "--virtual-time-budget=3000", f"--screenshot={png}", page.as_uri()],
                       check=True, capture_output=True, timeout=60)
        if path.suffix == ".webp":
            subprocess.run(["cwebp", "-quiet", "-q", "88", "-sharp_yuv", png, "-o", path], check=True)
        else:
            path.write_bytes(png.read_bytes())
    print(path.relative_to(REPO), f"{path.stat().st_size // 1024} KB")


if __name__ == "__main__":
    want = lambda p: not sys.argv[1:] or any(a in str(p) for a in sys.argv[1:])
    icons = {HERE / f"images/icon-{n}.png": n for n in (300, 150, 71)}
    icons |= {HERE / f"tiles/{k}.png": n for k, n in TILES.items()}
    for path, size in icons.items():
        if want(path):
            subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), ICON, "-o", path], check=True)
    for path, picture in PICTURES.items():
        if want(path):
            draw(path, *picture)
