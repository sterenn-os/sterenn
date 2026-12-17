#!/usr/bin/env python3
"""sitemap.xml of the built site: every page at its canonical address, with
the time it last changed (<lastmod>, which Bing and Google use to choose what
to crawl again).

Usage: sitemap.py OUT PAGE...  (PAGE: path of a page in OUT, like fr/why/index.html)

A page keeps the time the live sitemap gives it while its title, description
and <main> are the same as on the live site; a new or changed page gets the
time of this build. Without the live site (offline), every page gets it."""

import concurrent.futures
import html
import re
import sys
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

CANONICAL = re.compile(r'<link rel="canonical" href="([^"]+)"')
# What a reader of the page sees change, not the header, menu or footer
CONTENT = re.compile(r"<title>.*?</title>|<meta name=\"description\" content=\"[^\"]*\">|<main\b.*?</main>", re.S)
# Picture addresses carry the screenshot version (?v=), which moves at every
# stable even when the picture does not
VERSION = re.compile(r"\?v=[^\"'\s,&]*")
ENTRY = re.compile(r"<url>\s*<loc>([^<]+)</loc>\s*<lastmod>([^<]+)</lastmod>\s*</url>")


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "sterenn-website-build"})
    # (the site's own https pages)
    with urllib.request.urlopen(request, timeout=20) as answer:  # nosec B310
        return answer.read().decode("utf-8")


def content(text):
    return [VERSION.sub("", part) for part in CONTENT.findall(text)]


def live_page(url):
    try:
        return content(fetch(url))
    except (OSError, UnicodeDecodeError):
        return None


def main(args):
    if len(args) < 2:
        print(__doc__.split("\n\n")[1])
        return 2
    out, pages = Path(args[0]), args[1:]
    built = {}
    for page in pages:
        text = (out / page).read_text(encoding="utf-8")
        canonical = CANONICAL.search(text)
        if not canonical:
            print(f"::error::{page}: no canonical address for the sitemap")
            return 1
        built[html.unescape(canonical[1])] = content(text)

    site = next(iter(built))
    site = site[:site.index("/", len("https://")) + 1]
    now = datetime.now(timezone.utc).replace(microsecond=0).isoformat()
    try:
        known = {html.unescape(loc): when for loc, when in ENTRY.findall(fetch(site + "sitemap.xml"))}
    except (OSError, UnicodeDecodeError) as error:
        print(f"::warning::live sitemap unreadable ({error}): every page is dated {now}")
        known = {}
    # Only the pages the live sitemap dates are worth comparing
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        live = dict(zip(known, pool.map(live_page, known)))

    lastmod = {url: known[url] if url in known and live[url] == parts else now for url, parts in built.items()}
    unread = sum(1 for url in built if url in known and live[url] is None)
    if unread:
        print(f"::warning::{unread} live pages unreadable: dated {now} as if changed")
    changed = [url for url in built if lastmod[url] == now]
    print(f"sitemap: {len(built)} pages, {len(changed)} new or changed")

    lines = ['<?xml version="1.0" encoding="UTF-8"?>',
             '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">']
    lines += [f"  <url><loc>{html.escape(url)}</loc><lastmod>{lastmod[url]}</lastmod></url>" for url in built]
    lines.append("</urlset>")
    (out / "sitemap.xml").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
