#!/usr/bin/env python3
"""Builds the site into site/dist: puts each page into the frame, copies static files, checks every link.

    python3 site/build.py            then, to look at it:   python3 -m http.server -d site/dist

A page is site/pages/<name>.html, or site/pages/guides/<name>.html for a guide, and starts with `title:` and `about:` lines. {version} and the numbers of
known apps come from the repository. Standard library only.
"""
import hashlib, html, json, math, re, shutil, subprocess, sys
from pathlib import Path

SITE = Path(__file__).resolve().parent
REPO, DIST = SITE.parent, SITE / "dist"
URL = "https://alpona.dizitart.com"


# Shown on the download page. Keep it true: say what was run, and what was not.
TESTED = [
    ("macOS on Apple silicon", "All automatic tests, whole-disk scans, dry runs on a real Mac."),
    ("macOS on Intel", "Built, not run on a real Intel Mac."),
    ("Ubuntu 26.04 on Arm", "All automatic tests. In use on the desktop: whole-disk scan, removing leftovers, putting them back."),
    ("Windows 11 on Arm", "All automatic tests; used on the desktop: installer, whole-disk scan, Smart Scan, uninstalling an app, removing its leftovers, putting one back."),
    ("Windows on Intel or AMD", "All automatic tests; used on a desktop: installer, updating, disk map, Smart Scan, dry run, duplicates."),
    ("Debian 13 and Fedora", "The packages install and the window opens."),
]


# The front page in plain text, for AI assistants: https://llmstxt.org
LLMS = """# Alpona

> Alpona is a free disk map and cleaner for macOS 13 or later, Windows and Linux, on Intel or AMD and Arm processors. It draws a disk as rings, lists every file a cleanup would remove, and changes nothing until the user confirms. Written in Rust, GPL-3.0-or-later, made by Dizitart. Version {version}, an early release.

- Dry run is on when the app is first opened. While it is on, nothing can be removed.
- Removed items go to the Trash or Recycle Bin unless the user chooses otherwise for that cleanup.
- System folders, whole home folders, keys and password stores are always refused.
- It finds caches, logs, large and old files, exact duplicates, and what over {apps} known apps leave behind.
- No account, no statistics. It goes online only to look for a new version on GitHub, which can be switched off.
- The files are not signed with an Apple or Microsoft certificate yet, so both systems warn the first time.
- Install on a Mac with Homebrew: `brew install --cask dizitart/tap/alpona`

## Pages

{pages}

## Elsewhere

- [Source code](https://github.com/dizitart/alpona): the repository, with the README and the design
- [Releases](https://github.com/dizitart/alpona/releases): downloads and what is new
- [Discord](https://discord.dizitart.com): questions and help
- [Kruftle](https://kruftle.dizitart.com): Dizitart's cleaner for developers' build files
"""


def petal(r1, r2, width, angle):
    """One leaf from radius r1 to r2."""
    mid = (r1 + r2) / 2
    return (f'<path pathLength="1" transform="rotate({angle:.2f})" d="M0 {-r1}C{width} {-mid + (r2 - r1) * .12:.1f} '
            f'{width * .8:.1f} {-r2 + (r2 - r1) * .2:.1f} 0 {-r2}C{-width * .8:.1f} {-r2 + (r2 - r1) * .2:.1f} '
            f'{-width} {-mid + (r2 - r1) * .12:.1f} 0 {-r1}Z"/>')


def arc(r1, r2, a, b):
    p = lambda r, t: f"{r * math.sin(math.radians(t)):.1f} {-r * math.cos(math.radians(t)):.1f}"
    big = int(b - a > 180)
    return f"M{p(r1, a)}L{p(r2, a)}A{r2} {r2} 0 {big} 1 {p(r2, b)}L{p(r1, b)}A{r1} {r1} 0 {big} 0 {p(r1, a)}Z"


def alpona():
    """The drawing of the front page: rings of white paste, and between them one ring that is a disk map."""
    rings = []
    rings.append('<circle pathLength="1" r="30"/>' + "".join(petal(34, 92, 17, i * 45) for i in range(8)))
    rings.append("".join(petal(66, 118, 11, i * 45 + 22.5) for i in range(8)) + '<circle pathLength="1" r="128"/>')
    powders, at = [], 0
    for share, colour in [(34, "#ffb92e"), (24, "#ff5a36"), (15, "#ff5fa2"), (10, "#8d6bff"), (8, "#3aa0ff"),
                          (5, "#2fc7ae"), (4, "#86d95c")]:
        end = at + share * 3.6
        powders.append(f'<path fill="{colour}" d="{arc(136, 172, at + .8, end - .8)}"/>')
        n = max(1, share // 6)
        for k in range(n):
            if (k + share) % 4 != 3:
                a, w = at + (end - at) * k / n, (end - at) / n
                powders.append(f'<path fill="{colour}" fill-opacity=".62" d="{arc(176, 200, a + .8, a + w - .8)}"/>')
        at = end
    rings.append('<circle pathLength="1" r="210"/>' + "".join(petal(214, 282, 17, i * 22.5) for i in range(16)))
    rings.append("".join(petal(252, 312, 9, i * 22.5 + 11.25) for i in range(16)))
    loops = "".join(f'<path pathLength="1" transform="rotate({i * 11.25:.2f})" d="M-16 -322C-20 -352 20 -352 16 -322"/>'
                    for i in range(32))
    rings.append('<circle pathLength="1" r="321"/>' + loops)
    dots = "".join(f'<circle transform="rotate({i * 11.25 + 5.6:.2f})" cy="-354" r="{3.4 if i % 2 else 2}"/>'
                   for i in range(32))
    lines = "".join(f'<g class="ring" style="--n:{i}">{r}</g>' for i, r in enumerate(rings))
    return (f'<svg class="alpona" viewBox="-364 -364 728 728" aria-hidden="true"><g class="powder">{"".join(powders)}</g>'
            f'<g class="paste">{lines}</g><g class="dots">{dots}</g></svg>')


def facts():
    names = {s: [line.split("\t")[0] for line in open(REPO / f"rules/known/{s}.tsv", encoding="utf-8")]
             for s in ("macos", "windows", "linux")}
    count = {s: len(n) for s, n in names.items()}
    apps = len({re.sub(r"\W", "", n.lower()) for ns in names.values() for n in ns})  # many are in more than one
    version = re.search(r'^version = "(.+?)"', (REPO / "Cargo.toml").read_text(), re.M)[1]
    tested = "".join(f"<tr><td>{a}</td><td>{b}</td></tr>" for a, b in TESTED)
    return {"version": version, "tested": tested, "alpona": alpona(), "apps": f"{apps // 100 * 100:,}",
            **{f"apps_{k}": f"{v:,}" for k, v in count.items()}}


def contents(body):
    """The side list of the manual, from its headings."""
    items = re.findall(r'<h([23]) id="([^"]+)">(.*?)</h\1>', body)
    return "".join(f'<li class="l{n}"><a href="#{i}">{t}</a></li>' for n, i, t in items)


def plain(text):
    return " ".join(html.unescape(re.sub(r"<[^>]+>", "", text)).split())


def data(name, url, meta, body, version, day):
    """What search engines read: the makers, the app, where the page belongs, and the questions on it."""
    maker = {"@id": "https://dizitart.com/#organization"}
    graph = [{"@type": "WebSite", "@id": f"{URL}/#website", "url": f"{URL}/", "name": "Alpona", "inLanguage": "en",
              "publisher": maker}]
    if name == "index":
        graph += [{"@type": "Organization", **maker, "name": "Dizitart", "url": "https://dizitart.com/"}, {
            "@type": "SoftwareApplication", "@id": f"{URL}/#app", "name": "Alpona", "url": f"{URL}/",
            "description": meta["about"], "applicationCategory": "UtilitiesApplication",
            "applicationSubCategory": "Disk map and cleaner", "operatingSystem": "macOS 13 or later, Windows, Linux",
            "softwareVersion": version, "downloadUrl": f"{URL}/download/", "softwareHelp": f"{URL}/manual/",
            "releaseNotes": "https://github.com/dizitart/alpona/releases", "screenshot": f"{URL}/img/map.webp",
            "license": "https://www.gnu.org/licenses/gpl-3.0.html", "isAccessibleForFree": True,
            "featureList": [plain(t) for t in re.findall(r"<dt>(.*?)</dt>", body)],
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}, "author": maker, "publisher": maker}]
    else:
        graph += [{"@type": "WebPage", "url": url, "name": meta["title"], "description": meta["about"],
                   "isPartOf": {"@id": f"{URL}/#website"}, "about": {"@id": f"{URL}/#app"}},
                  {"@type": "BreadcrumbList", "itemListElement": [
                      {"@type": "ListItem", "position": i, "name": n, "item": u} for i, (n, u) in enumerate(
                          [("Alpona", f"{URL}/")] + [("Guides", f"{URL}/guides/")] * name.startswith("guides/")
                          + [(meta["title"], url)], 1)]}]
        if name.startswith("guides/"):
            graph.append({"@type": "TechArticle", "headline": meta["title"], "description": meta["about"], "url": url,
                          "inLanguage": "en", "image": f"{URL}/img/social.png", "author": maker, "publisher": maker,
                          **({"dateModified": day} if day else {})})
    questions = re.findall(r"<h3>([^<]*\?)</h3>\n<p>(.*?)</p>", body)
    if questions:
        graph.append({"@type": "FAQPage", "mainEntity": [
            {"@type": "Question", "name": plain(q), "acceptedAnswer": {"@type": "Answer", "text": plain(a)}}
            for q, a in questions]})
    return json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False).replace("</", "<\\/")


def changed(page):
    """The day the page last changed; needs the history, so not a shallow clone."""
    day = subprocess.run(["git", "log", "-1", "--format=%cs", "--", page], cwd=REPO, capture_output=True, text=True)
    return day.stdout.strip()


def build():
    shutil.rmtree(DIST, ignore_errors=True)
    shutil.copytree(SITE / "static", DIST)
    shutil.copytree(REPO / "packaging/store/images", DIST / "pictures")
    frame, known, urls, links = (SITE / "frame.html").read_text(), facts(), [], []
    # Browsers keep these files for a year, so their address changes with their content.
    known |= {k: hashlib.sha256((SITE / "static" / f).read_bytes()).hexdigest()[:8]
              for k, f in (("version_css", "site.css"), ("version_js", "theme.js"))}
    for page in sorted((SITE / "pages").rglob("*.html")):
        head, body = page.read_text().split("\n\n", 1)
        meta = dict(line.split(": ", 1) for line in head.splitlines())
        name, day = page.relative_to(SITE / "pages").with_suffix("").as_posix(), changed(page)
        path = {"index": "/", "404": "/404.html"}.get(name, f"/{name}/")
        fill = {**known, "contents": contents(body), "path": path, "url": URL + path, "name": page.stem,
                **{k: html.escape(v) for k, v in meta.items()}}
        put = lambda text: re.sub(r"\{(\w+)\}", lambda m: fill.get(m[1], m[0]), text)
        fill["index"] = ('<meta name="robots" content="noindex">' if name == "404" else
                         f'<link rel="canonical" href="{URL + path}">')
        body = put(body)
        fill["data"] = data(name, URL + path, {k: put(v) for k, v in meta.items()}, body, known["version"], day)
        out = DIST / ("404.html" if name == "404" else "index.html" if name == "index" else f"{name}/index.html")
        out.parent.mkdir(parents=True, exist_ok=True)
        text = put(frame.replace("{body}", body))
        out.write_text(text.replace(f'<a href="{path}"', f'<a aria-current="page" href="{path}"'))
        if name != "404":
            links.append((URL + path, put(meta["title"]), put(meta["about"])))
            urls.append(f"<url><loc>{URL}{path}</loc>{f'<lastmod>{day}</lastmod>' if day else ''}</url>")
    (DIST / "sitemap.xml").write_text('<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/'
                                      f'schemas/sitemap/0.9">{"".join(urls)}</urlset>\n')


    (DIST / "llms.txt").write_text(LLMS.format(
        version=known["version"], apps=known["apps"],
        pages="\n".join(f"- [{title}]({url}): {about}" for url, title, about in links)))


def check():
    bad, pages = [], list(DIST.rglob("*.html"))
    for page in pages:
        text = page.read_text()
        bad += [f"{page.relative_to(DIST)}: {m} was not filled in" for m in re.findall(r"\{\w+\}", text)]
        for url in re.findall(r'(?:href|src)="([^"]*)"', text):
            if re.match(r"https://|mailto:|data:", url):
                continue
            path, _, part = url.partition("#")
            path = path.partition("?")[0]
            to = DIST / path.lstrip("/") if path else page
            to = to / "index.html" if to.is_dir() else to
            if not to.is_file():
                bad.append(f"{page.relative_to(DIST)}: {url} does not exist")
            elif part and f'id="{part}"' not in to.read_text():
                bad.append(f"{page.relative_to(DIST)}: {url} has no such part")
        bad += [f"{page.relative_to(DIST)}: a picture without alt" for m in re.findall(r"<img[^>]*>", text) if "alt=" not in m]
    if bad:
        sys.exit("\n".join(bad))
    print(f"{len(pages)} pages in {DIST}, every link inside the site works")


if __name__ == "__main__":
    build()
    check()
