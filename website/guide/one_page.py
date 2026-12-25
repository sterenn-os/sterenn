#!/usr/bin/python3
"""The guide as one page per language, for the computer itself: the image
carries it (10-system-files.sh) and sterenn-docs opens it when the website
does not answer.

Usage: one_page.py OUTPUT_DIR    (writes en.html, fr.html, pt-br.html...)

It has every page of website/guide/<language>/ in their order, without the
pictures, and needs no other file: its style and its search are in it. A
part of a page is named after both: docs/kids/#for-you is #kids-for-you,
docs/kids/ is #kids. sterenn-docs counts on these names.
"""
import re
import sys
from pathlib import Path
from urllib.parse import urljoin

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]
import build as guide  # noqa: E402
import render  # noqa: E402

PICTURES = re.compile(r"\s*<!-- shot:.*?<!-- /shot -->", re.S)
# Only of use on the website: the way back to the guide's first page, the
# notes on the pictures' language and on a page not kept, the button to copy
# a command. The guide's own introduction speaks of the pictures
LEFT_OUT = re.compile(r'\s*(?:<ol class="crumbs".*?</ol>|<p class="shots-lang">.*?</p>'
                      r'|<p class="note" id="offline".*?</p>|<button type="button" class="copy".*?</button>)', re.S)
NAMES = re.compile(r'(\s(?:id|aria-labelledby|aria-describedby)=")([^"]+)"')
LINKS = re.compile(r'(<a\b[^>]*?\shref=")([^"]+)"')
STYLE = """
:root { color-scheme: light dark; --bg: light-dark(#fff, #132044); --alt: light-dark(#f2f4f8, #0f1a3a);
  --text: light-dark(#0a1430, #eef5ff); --muted: light-dark(#4a5672, #a9bbdc);
  --rule: light-dark(#b3bdcf, rgb(143 196 255 / .34)); --link: light-dark(#1f5ad8, #8fc4ff); }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--text); font: 1.03rem/1.65 Inter, system-ui, sans-serif; }
a { color: var(--link); }
:focus-visible { outline: 2px solid var(--link); outline-offset: 2px; }
.layout { max-width: 1040px; margin: auto; padding: 32px 24px 96px; display: grid;
  grid-template-columns: 230px minmax(0, 640px); gap: 64px; }
nav.pages { position: sticky; top: 0; align-self: start; max-height: 100vh; overflow: auto; padding: 24px 4px; }
nav.pages ul { list-style: none; margin: 16px 0 0; padding: 0; font-size: .94rem; }
nav.pages a { display: block; padding: 4px 0; color: inherit; text-decoration: none; }
nav.pages a:hover { color: var(--link); text-decoration: underline; }
input { width: 100%; padding: 9px 12px; font: inherit; color: inherit; background: var(--bg);
  border: 1px solid var(--rule); border-radius: 8px; }
h1, h2 { font-size: 2rem; line-height: 1.2; }
h3, #index h2 { margin-top: 2.4rem; font-size: 1.45rem; line-height: 1.3; }
h4, #index .topic h2 { margin-top: 1.8rem; font-size: 1.1rem; }
article { padding-bottom: 32px; margin-bottom: 32px; border-bottom: 1px solid var(--rule); }
.lead { font-size: 1.18rem; color: var(--muted); }
.note { padding: 12px 16px; border-left: 3px solid var(--link); background: var(--alt); }
pre { padding: 12px 16px; overflow: auto; background: var(--alt); border-radius: 8px; }
kbd { padding: 1px 6px; font: .85em Inter, system-ui, sans-serif; border: 1px solid var(--rule); border-radius: 5px; }
li { margin: 6px 0; }
details { padding: 8px 16px; border: 1px solid var(--rule); border-radius: 8px; }
summary { cursor: pointer; }
.table { overflow: auto; }
th, td { padding: 8px 16px 8px 0; text-align: left; vertical-align: top; border-bottom: 1px solid var(--rule); }
[hidden] { display: none; }
@media (max-width: 800px) { .layout { display: block; } nav.pages { position: static; max-height: none; } }
"""
# Keeps the parts that hold every word typed, their accents or not. The
# address can bring the words: #search=wi-fi
SCRIPT = """
const field = document.querySelector("input"), none = document.getElementById("none");
const plain = (text) => text.toLowerCase().normalize("NFD").replace(/\\p{M}/gu, "").replaceAll("ß", "ss").replaceAll("ł", "l").replace(/[-\u2010\u2011'’]/g, "");
const pages = [...document.querySelectorAll("article")].map((page) => [page,
  [...page.querySelectorAll("section.block, nav.related")].map((part) => [part, plain(part.textContent)])]);
const search = () => {
  const words = plain(field.value).split(/\\s+/).filter(Boolean);
  let found = false;
  for (const [page, parts] of pages) {
    let any = false;
    for (const [part, text] of parts) {
      part.hidden = !words.every((word) => text.includes(word));
      any ||= !part.hidden;
    }
    page.hidden = !any;
    found ||= any;
  }
  none.hidden = found;
  scrollTo(0, 0);
};
const asked = () => {
  const words = /^#search=(.*)$/.exec(location.hash);
  if (!words && !field.value) return;
  field.value = words ? decodeURIComponent(words[1]) : "";
  search();
  if (!words) document.getElementById(location.hash.slice(1))?.scrollIntoView();
};
field.addEventListener("input", search);
addEventListener("hashchange", asked);
asked();
"""


def article(name, at, main, places):
    """A page of the guide, from its <main> on the website. `at` is its
    address there, `places` that of each page of the guide in this language"""
    body = re.search(r'<div class="doc-body"[^>]*>\n(.*?)\n    <nav class="block pager"', main, re.S)[1]
    body = LEFT_OUT.sub("", PICTURES.sub("", body))
    if name == "index":
        body = re.sub(r'\s*<p class="lead">.*?</p>', "", body, count=1)

    def link(m):
        address, _, part = urljoin(at, m[2]).partition("#")
        page = places.get(address)
        return m[1] + (address + (part and f"#{part}") if page is None else f"#{page}" + (part and f"-{part}")) + '"'

    body = LINKS.sub(link, NAMES.sub(lambda m: f'{m[1]}{name}-{m[2]}"', body))
    if name != "index":
        # The document has one <h1>, the guide's own title
        body = re.sub(r"(</?h)([1-3])\b", lambda m: f"{m[1]}{int(m[2]) + 1}", body)
    return f'<article id="{name}">\n{body}\n</article>'


def document(lang):
    """The guide in a language, as one page"""
    built = guide.build(lang)
    words = guide.WORDS[lang.folder]
    # (the website's pages, in the order of the guide)
    names = ["index", *guide.PAGES]
    home = f"{guide.SITE_URL}{lang.prefix}docs/"
    places = {home + ("" if name == "index" else f"{name}/"): name for name in names}
    articles = [article(name, at, main, places)
                for (at, name), (_, _, _, main) in zip(places.items(), built, strict=True)]
    items = []
    for name in names:
        label = words["home"] if name == "index" else guide.Page(
            lang.folder, name, (HERE / lang.folder / f"{name}.txt").read_text(encoding="utf-8")).nav
        items.append(f'<li><a href="#{name}">{guide.inline(label, lang.folder)}</a></li>')
    text = "\n".join([
        "<!doctype html>", f'<html lang="{lang.code}">', "<head>", '<meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        f"<title>{built[0][1]}</title>", f"<style>{STYLE}</style>", "</head>", "<body>", '<div class="layout">',
        f'<nav class="pages" aria-label="{words["guide"]}">',
        f'<input type="search" placeholder="{words["search"]}" aria-label="{words["find"]}">',
        "<ul>", *items, "</ul>", "</nav>", "<main>",
        f'<p class="note">{words["carried"]} <a href="{home}">{words["online"]}</a></p>',
        f'<p id="none" role="status" hidden>{words["nothing"]}</p>',
        *articles, "</main>", "</div>", f"<script>{SCRIPT}</script>", "</body>", "</html>", ""])
    known = set(re.findall(r'\sid="([^"]+)"', text))
    lost = sorted(set(re.findall(r'href="#([^"]+)"', text)) - known)
    if lost:
        sys.exit(f"website/guide/{lang.folder}: links to parts that are not in the guide: {', '.join(lost)}")
    return text


def main(args):
    if len(args) != 1 or args[0].startswith("-"):
        print(__doc__.split("\n\n")[1])
        return 2
    out = Path(args[0])
    out.mkdir(parents=True, exist_ok=True)
    for folder, lang in render.languages().items():
        (out / f"{folder}.html").write_text(document(lang), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
