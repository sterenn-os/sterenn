#!/usr/bin/env python3
"""Writes the website's pages in every language: one template per page
(website/templates/) and one translation file per language (website/i18n/).

  python3 website/render.py OUT       write every page into the folder OUT
  python3 website/render.py --pages   the pages, as OUT would hold them
  python3 website/render.py --check   fail when a text has no translation,
                                      or a translation no page uses (lint)
  python3 website/render.py --update  add the new texts to every translation
                                      file, drop the ones no page uses

English is at the root of the site, every other language in its folder
(fr/, de/...), at the same addresses. A new language is a new
i18n/<folder>.po and its guide (website/guide/<folder>/).

The templates are the English pages, inside templates/layout.html (404.html
is a page of its own: its text, once, is written in every language). What
gets translated (long comment: the rules every template follows):
- Each text between two block tags, with its inline tags (a, strong, code,
  kbd, span...): a paragraph, a title, a list item, a caption. A tag around
  the whole text stays out of it, so a link's address is not translated.
- The alt, title, aria-label and placeholder attributes, the page's
  description, and what the picture of its link preview shows.
- Never what is in <pre> (but its # comments), <script>, <style>, <svg> or
  an element with translate="no", nor a text with no letter in it.
A text's msgid is the English, its spaces reduced to one. The same English
translated two ways gets a context: data-msgctxt="menu" on an element gives
it to the texts inside (the attribute does not reach the page). Links are
written as from the English page. Every language gets them in its own
folder, and pictures, fonts and scripts are shared by all. In a page,
{{ release }} and {{ fedora }} are the release the image is built for
(Polaris, 45) and {{ sky }} its star chart (sky.py).
"""
import difflib
import functools
import json
import re
import sys
from html import unescape
from html.parser import HTMLParser
from pathlib import Path
from posixpath import join, normpath, relpath

HERE = Path(__file__).resolve().parent
TEMPLATES = HERE / "templates"
I18N = HERE / "i18n"
SITE_URL = "https://sterenn-os.org/"
# Each page: its template, and the English page's address
PAGES = {"index": "/", "install": "/install/", "screenshots": "/screenshots/",
         "why": "/why/", "apps": "/apps/", "legal": "/legal/"}
# The layout's links are written as from a page one folder down
LAYOUT_AT = "/page/"
# What every language shares: a link to it never gets a language's folder
SHARED = re.compile(r"^/(img/|fonts/|style\.css|site\.js|sw\.js)")
ENGLISH = {"Language": "en", "X-Language-Name": "English", "X-Locale": "en_US"}

INLINE = {"a", "abbr", "b", "br", "cite", "code", "data", "dfn", "em", "i", "kbd", "mark",
          "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u", "var", "wbr"}
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
        "source", "track", "wbr"}
KEEP = {"pre", "script", "style", "svg"}
TEXT_ATTR = re.compile(r'(\s(?:alt|title|aria-label|placeholder)=")([^"]*)(")')
META = re.compile(r'(<meta (?:name="description"|property="og:image:alt") content=")([^"]*)(")')
SLOT = re.compile(r"\{\{ (\w+) \}\}")
LETTER = re.compile(r"[^\W\d_]")
# Spaces between words (a no-break space is part of the text)
SPACE = " \t\r\n\f"
URL = re.compile(r'(\s(?:href|src|srcset)=")([^"]*)(")')
CONTEXT = re.compile(r'\sdata-msgctxt="([^"]*)"')
# A shell comment in a command
COMMENT = re.compile(r"(?<=[ \t])# [^\n]*")
# What a translation must keep from its English: the links, and the places
# the build fills
KEPT = re.compile(r'href="[^"]*"|\{\{ \w+ \}\}|\{\}')
# Its kinds of tags too (a translation may use one more often), each one
# closed in the order it was opened
TAG = re.compile(r"<(/?)([a-z][a-z0-9]*)\b[^>]*>")


def tags(text):
    """The kinds of tags of a text, or None when one is left open or closed
    out of order"""
    found, opened = [], []
    for closing, name in TAG.findall(text):
        found.append(closing + name)
        if name in VOID:
            continue
        if not closing:
            opened.append(name)
        elif not opened or opened.pop() != name:
            return None
    return None if opened else sorted(set(found))


class Text(str):
    """A text to translate, as the template writes it"""

    def __new__(cls, text, context=None):
        new = super().__new__(cls, text)
        new.context = context
        return new

    @property
    def msgid(self):
        return re.sub(f"[{SPACE}]+", " ", self).strip(SPACE)

    @property
    def key(self):
        """As in a compiled catalog: the context, then the msgid"""
        return f"{self.context}\x04{self.msgid}" if self.context else self.msgid


def has_text(raw):
    return bool(LETTER.search(SLOT.sub("", re.sub(r"<[^>]*>|&#?\w+;", "", raw))))


class Tokens(HTMLParser):
    """A template's tags and texts, as written: (kind, tag, raw, keep)"""

    def __init__(self, source):
        super().__init__(convert_charrefs=False)
        self.out = []
        self.feed(source)
        self.close()

    def handle_starttag(self, tag, attrs):
        keep = tag in KEEP or ("translate", "no") in attrs
        self.out.append(("start", tag, self.get_starttag_text(), keep))

    def handle_startendtag(self, tag, attrs):
        self.out.append(("void", tag, self.get_starttag_text(), False))

    def handle_endtag(self, tag):
        self.out.append(("end", tag, f"</{tag}>", False))

    def handle_data(self, data):
        self.out.append(("text", None, data, False))

    def handle_entityref(self, name):
        self.out.append(("text", None, f"&{name};", False))

    def handle_charref(self, name):
        self.out.append(("text", None, f"&#{name};", False))

    def handle_comment(self, data):
        self.out.append(("other", None, f"<!--{data}-->", False))

    def handle_decl(self, decl):
        self.out.append(("other", None, f"<!{decl}>", False))


def attributes(raw, context=None):
    """A tag with its text attributes as Text"""
    pattern = META if raw.startswith("<meta ") else TEXT_ATTR
    pieces, end = [], 0
    for m in pattern.finditer(raw):
        if not has_text(m[2]):
            continue
        pieces += [raw[end:m.end(1)], Text(m[2], context)]
        end = m.start(3)
    return pieces + [raw[end:]]


def groups(tokens):
    """A run of inline tags and text, as the texts it holds (lists) and the
    tokens between them: a tag closed or opened outside the run, and a line
    break between two tags or none at all (links on their own lines, or
    side by side, are not one sentence)"""
    cut, open_at = set(), []
    for i, (kind, tag, _, _) in enumerate(tokens):
        if kind == "start" and tag not in VOID:
            open_at.append(i)
        elif kind == "end":
            if open_at and tokens[open_at[-1]][1] == tag:
                open_at.pop()
            else:
                cut.add(i)
    cut.update(open_at)
    depth, after = 0, set()
    for i, (kind, tag, raw, _) in enumerate(tokens):
        if i in cut:
            continue
        if kind == "start" and tag not in VOID:
            depth += 1
        elif kind == "end":
            depth -= 1
            # Two tags side by side, nothing between them
            if depth == 0 and i + 1 < len(tokens) and tokens[i + 1][0] == "start":
                after.add(i)
        elif kind == "text" and depth == 0 and "\n" in raw and not raw.strip(SPACE):
            cut.add(i)
    out, current = [], []
    for i, token in enumerate(tokens):
        if i in cut:
            out += [current] if current else []
            out.append(token)
            current = []
        else:
            current.append(token)
            if i in after:
                out.append(current)
                current = []
    return out + ([current] if current else [])


def split(source):
    """A template as literal strings and the Texts between them"""
    pieces, run, kept, open_tags = [], [], [], []

    def literal(token):
        kind, _, raw, context = token
        pieces.extend(attributes(raw, context) if kind in ("start", "void") else [raw])

    def flush():
        tokens = list(run)
        run.clear()
        for group in groups(tokens):
            if isinstance(group, tuple):
                literal(group)
            else:
                text(group)

    def text(tokens):
        if not has_text("".join(token[2] for token in tokens)):
            for token in tokens:
                literal(token)
            return
        before, after = [], []
        while True:
            # Spaces around the text, then a tag around all of it
            while tokens and tokens[0][0] == "text" and not tokens[0][2].strip(SPACE):
                before.append(tokens.pop(0)[2])
            while tokens and tokens[-1][0] == "text" and not tokens[-1][2].strip(SPACE):
                after.insert(0, tokens.pop()[2])
            if tokens and tokens[0][0] == "text":
                kind, tag, raw, context = tokens[0]
                tokens[0] = (kind, tag, raw.lstrip(SPACE), context)
                before.append(raw[:len(raw) - len(raw.lstrip(SPACE))])
            if tokens and tokens[-1][0] == "text":
                kind, tag, raw, context = tokens[-1]
                tokens[-1] = (kind, tag, raw.rstrip(SPACE), context)
                after.insert(0, raw[len(raw.rstrip(SPACE)):])
            if len(tokens) < 2 or tokens[0][0] != "start" or tokens[-1][:2] != ("end", tokens[0][1]):
                break
            depth = 0
            for i, (kind, tag, _, _) in enumerate(tokens):
                depth += (kind == "start" and tag == tokens[0][1]) - (kind == "end" and tag == tokens[0][1])
                if depth == 0:
                    break
            if i != len(tokens) - 1:
                break
            before += attributes(tokens[0][2], tokens[0][3])
            tokens.pop(0)
            after.insert(0, tokens.pop()[2])
        pieces.extend(before)
        inside = groups(tokens)
        if len(inside) == 1:
            pieces.append(Text("".join(token[2] for token in tokens), tokens[0][3]))
        else:
            # Links on their own lines inside the tag
            for group in inside:
                if isinstance(group, tuple):
                    literal(group)
                else:
                    text(group)
        pieces.extend(after)

    for kind, tag, raw, keep in Tokens(source).out:
        # The context of the texts inside an element
        if kind == "start" and tag not in VOID:
            found = CONTEXT.search(raw)
            raw = CONTEXT.sub("", raw)
            open_tags.append((tag, found[1] if found else open_tags[-1][1] if open_tags else None))
        elif kind == "end" and any(t == tag for t, _ in open_tags):
            while open_tags.pop()[0] != tag:
                pass
        context = open_tags[-1][1] if open_tags else None
        if kept:
            # Inside <pre>, <script>... every tag is kept as it is, and a
            # command's comments are translated
            if kind == "text" and kept[0] == "pre":
                end = 0
                for m in COMMENT.finditer(raw):
                    pieces += [raw[end:m.start()], Text(m[0], context)]
                    end = m.end()
                pieces.append(raw[end:])
            else:
                pieces.append(raw)
            if kind == "start" and tag not in VOID:
                kept.append(tag)
            elif kind == "end" and tag == kept[-1]:
                kept.pop()
            continue
        if kind == "start" and keep and tag not in VOID:
            flush()
            pieces.extend(attributes(raw, context))
            kept.append(tag)
        elif kind in ("start", "void", "end") and tag in INLINE:
            run.append((kind, tag, raw, context))
        elif kind == "text":
            run.append((kind, tag, raw, context))
        else:
            flush()
            pieces.extend(attributes(raw, context) if kind in ("start", "void") else [raw])
    flush()
    return [piece for piece in pieces if piece]


# Translation files

PO_ENTRY = re.compile(r'^((?:#.*\n)*)(?:msgctxt "((?:[^"\\]|\\.)*)"\n)?'
                      r'msgid "((?:[^"\\]|\\.)*)"\n((?:"(?:[^"\\]|\\.)*"\n)*)'
                      r'msgstr "((?:[^"\\]|\\.)*)"\n((?:"(?:[^"\\]|\\.)*"\n)*)', re.M)


def po_string(first, more):
    text = first + "".join(re.findall(r'"((?:[^"\\]|\\.)*)"', more))
    return re.sub(r'\\(.)', lambda m: {"n": "\n", "t": "\t"}.get(m[1], m[1]), text)


def po_quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


class Language:
    def __init__(self, folder, header, texts, path=None, fuzzy=None):
        self.folder, self.texts, self.path = folder, texts, path
        # Translations of an English that changed since, to check: their
        # former English
        self.fuzzy = fuzzy or {}
        self.code = header["Language"].replace("_", "-")  # pt-BR
        self.name = header["X-Language-Name"]
        self.locale = header["X-Locale"]
        self.header = header
        self.missing = set()

    @property
    def prefix(self):
        return "" if self.folder == "en" else f"{self.folder}/"

    def __call__(self, text):
        """A text in this language (English when it has no translation)"""
        if self.folder == "en":
            return text
        key = text.key if isinstance(text, Text) else text
        found = self.texts.get(key)
        if not found or key in self.fuzzy:
            self.missing.add(key)
            return text
        return found


def read_po(path):
    header, texts, fuzzy = {}, {}, {}
    for m in PO_ENTRY.finditer(path.read_text(encoding="utf-8")):
        msgid, msgstr = po_string(m[3], m[4]), po_string(m[5], m[6])
        key = f"{po_string(m[2], '')}\x04{msgid}" if m[2] is not None else msgid
        if not key:
            header = dict(line.split(": ", 1) for line in msgstr.splitlines() if ": " in line)
            continue
        texts[key] = msgstr
        if re.search(r"^#,.*\bfuzzy\b", m[1], re.M):
            former = re.search(r'^#\| msgid "((?:[^"\\]|\\.)*)"', m[1], re.M)
            fuzzy[key] = po_string(former[1], "") if former else ""
    return Language(path.stem, header, texts, path, fuzzy)


def languages():
    """Every language, by folder: English first"""
    found = {"en": Language("en", ENGLISH, {})}
    for path in sorted(I18N.glob("*.po")):
        found[path.stem] = read_po(path)
    return found


# Pages

def relink(text, written_at, lang, page_at):
    """Links written as from the English page `written_at`, made relative to
    the page `page_at` of language `lang` (from the site's root without it)"""
    here = page_at and (page_at.rstrip("/") or "/")

    def one(url):
        if not url or re.match(r"[a-z][a-z0-9+.-]*:|//|#|@|\{\{", url):
            return url
        path, mark, rest = re.match(r"([^?#]*)([?#]?)(.*)", url).groups()
        folder = path == "" or path.endswith("/") or path.rsplit("/", 1)[-1] in (".", "..")
        target = normpath(join(written_at, path)) if path else written_at.rstrip("/") or "/"
        if not SHARED.match(target + ("/" if folder else "")):
            target = normpath(f"/{lang.prefix}{target.lstrip('/')}")
        if not here:
            return target + ("/" if folder and target != "/" else "") + mark + rest
        link = relpath(target, here)
        if folder:
            link = "./" if link == "." else link + "/"
        return link + mark + rest

    def attribute(m):
        if m[1].strip().startswith("srcset"):
            value = ", ".join(" ".join([one(part.split()[0]), *part.split()[1:]])
                              for part in m[2].split(","))
        else:
            value = one(m[2])
        return m[1] + value + m[3]

    return URL.sub(attribute, text)


def translate(pieces, lang):
    return "".join(lang(piece) if isinstance(piece, Text) else piece for piece in pieces)


def fill(text, slots, where):
    def one(m):
        if m[1] not in slots:
            sys.exit(f"{where}: no {{{{ {m[1]} }}}} here")
        return slots[m[1]]
    return SLOT.sub(one, text)


def page_parts(text, where):
    """A page template's title, description and <main>"""
    m = re.fullmatch(r'\s*<title>(.*?)</title>\s*<meta name="description" content="([^"]*)">\s*(<main\b.*</main>)\s*',
                     text, re.S)
    if not m:
        sys.exit(f"{where}: a page template is its <title>, its <meta name=\"description\"> and its <main>")
    return m.groups()


def page(lang, langs, at, title, description, main):
    """A whole page of language `lang` at the English address `at`, with its
    <main> already in that language and linked for that page"""
    page_at = f"/{lang.prefix}{at.lstrip('/')}"
    layout = translate(template("layout"), lang)
    slots = {
        "lang": lang.code, "locale": lang.locale, "language": lang.name,
        "code": lang.code.split("-")[0].upper(), "title": title, "description": description,
        "url": SITE_URL + page_at.lstrip("/"),
        # The page's own download panel, or the home page's
        "download": "#download" if 'id="download"' in main else "../#download",
    }
    blocks = {"main": main.strip("\n"), "search": "", "languages": ""}
    layout = fill(layout, {**slots, **{name: f"{{{{ {name} }}}}" for name in blocks}}, "templates/layout.html")
    layout = relink(layout, LAYOUT_AT, lang, page_at)
    # The menu's link to this page, or to the part of the site it is in
    # (the guide's home for each page of the guide)
    section = re.match(r"/[^/]*/?", at)[0]
    own = normpath(f"/{lang.prefix}{section.lstrip('/')}") + "/"

    def current(m):
        here = section != "/" and normpath(join(page_at, m[2])) + "/" == own
        return m[1] + (' aria-current="page"' if here else "")

    layout = re.sub(r'(<a class="(?:text|item)" href="([^"]*)")', current, layout)
    alternates, menu = [], []
    for other in langs.values():
        other_at = f"/{other.prefix}{at.lstrip('/')}"
        alternates.append((other.code, SITE_URL + other_at.lstrip("/")))
        current = ' aria-current="page"' if other is lang else ""
        link = relpath(other_at.rstrip("/") or "/", page_at.rstrip("/") or "/")
        link = "./" if link == "." else link + "/"
        menu.append((other.folder, f'<li><a href="{link}" hreflang="{other.code}" lang="{other.code}"{current}>{other.name}</a></li>'))
    alternates.sort()
    alternates.append(("x-default", SITE_URL + at.lstrip("/")))
    # What search engines read: the page in every language, and its own
    # language as Bing reads it first (before lang)
    search = [f'<link rel="alternate" hreflang="{code}" href="{url}">' for code, url in alternates]
    search.append(f'<meta http-equiv="content-language" content="{lang.code}">')
    if at == "/":
        search.append(structured_data(langs, slots["url"], description))
    blocks["search"] = "\n  ".join(search)
    blocks["languages"] = "\n            ".join(item for _, item in sorted(menu))
    out = fill(layout, blocks, "templates/layout.html")
    # Letters only in the fonts' other files (Polish ą, ł...): they load first too
    if LATIN_EXT.search(title + main):
        out = re.sub(r'( *)(<link rel="preload" href="[^"]*)(inter|manrope)-latin\.woff2(".*\n)',
                     r"\1\2\3-latin.woff2\4\1\2\3-latin-ext.woff2\4", out)
    return out


def structured_data(langs, url, description):
    """What search engines read of the project, on each language's home page:
    the site (the name search results give it, read on the root page) and
    the system. build.sh fills in the version and the ISOs' addresses."""
    languages = sorted(lang.code for lang in langs.values())
    graph = [
        {"@type": "WebSite", "@id": SITE_URL + "#website", "name": "Sterenn OS",
         "url": SITE_URL, "inLanguage": languages, "about": {"@id": SITE_URL + "#software"}},
        {"@type": "SoftwareApplication", "@id": SITE_URL + "#software", "name": "Sterenn OS",
         "softwareVersion": "@VERSION@", "description": unescape(description), "url": url,
         "applicationCategory": "OperatingSystem", "operatingSystem": "Linux",
         "processorRequirements": "x86-64", "inLanguage": languages,
         "downloadUrl": ["@ISO_URL@", "@ISO_NVIDIA_URL@"],
         "screenshot": SITE_URL + "img/screenshots/first-steps-1.webp",
         "releaseNotes": "https://github.com/sterenn-os/sterenn/releases",
         "license": "https://www.apache.org/licenses/LICENSE-2.0",
         "isAccessibleForFree": True,
         "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"},
         "isBasedOn": [
             {"@type": "SoftwareApplication", "name": "Fedora Atomic",
              "url": "https://fedoraproject.org/atomic-desktops/"},
             {"@type": "SoftwareApplication", "name": "Universal Blue",
              "url": "https://universal-blue.org/"}],
         "sameAs": "https://github.com/sterenn-os/sterenn"},
    ]
    data = json.dumps({"@context": "https://schema.org", "@graph": graph},
                      ensure_ascii=False, separators=(",", ":"))
    # Nothing in it can end the script element
    data = data.replace("<", "\\u003c").replace(">", "\\u003e").replace("&", "\\u0026")
    return f'<script type="application/ld+json">{data}</script>'


# The letters of the fonts' latin-ext files (style.css), less those of their
# latin files
LATIN_EXT = re.compile("[\u0100-\u0130\u0132-\u0151\u0154-\u024f]")


LOST = re.compile(r'( *)<div data-lost="en" lang="en">\n.*?\n\1</div>\n', re.S)


def lost_page(langs):
    """The page for an address that has none: one for the whole site, with
    the header, the text of templates/404.html and the footer in every
    language (site.js shows those of the folder asked for, English
    otherwise). Its links start at the site's root, and its language menu
    leads to each language's home page."""
    source = read(TEMPLATES / "404.html")
    block = LOST.search(source)
    bodies = []
    for lang in langs.values():
        text = translate(split(block[0]), lang).replace(' data-lost="en" lang="en"', "", 1)
        text = relink(text, "/", lang, None)
        main = f'<main id="main" class="lost">\n{text}  </main>'
        title = LOST_TITLE.search(text)[1]
        html = page(lang, langs, "/404/", title, "", main)
        body = html[html.index("<body>\n") + 7:html.index('  <script src="')]
        at = f"/{lang.prefix}404/"
        body = URL.sub(lambda m: m[1] + absolute(m[2], at) + m[3], body)
        if lang.folder == "en":
            bodies.insert(0, body)
        else:
            bodies.append(f'  <template data-lost="{lang.folder}" lang="{lang.code}">\n{body}  </template>\n')
    return source[:block.start()] + "".join(bodies) + source[block.end():]


# The title of the text of 404.html
LOST_TITLE = re.compile(r"<h1>(.*?)</h1>")


def absolute(link, at):
    """A link of the page at `at` (/fr/404/), from the site's root. The
    language menu's links to a page 404/ lead to that language's home"""
    if not link or link.startswith(("#", "/", "http:", "https:", "mailto:")):
        return link
    path = normpath(join(at, link))
    if link.endswith("/") and path != "/":
        path += "/"
    return re.sub(r"(^|/)404/", r"\1", path)


def read(path):
    return path.read_text(encoding="utf-8")


@functools.cache
def template(name):
    return split(read(TEMPLATES / f"{name}.html"))


@functools.cache
def guide():
    """website/guide/build.py"""
    sys.path.insert(0, str(HERE / "guide"))
    import build
    return build


@functools.cache
def release_slots():
    """What a page template may hold of the release"""
    sys.path.insert(0, str(HERE))
    import sky
    name = guide().release()
    return {"release": name, "fedora": guide().fedora(), "sky": sky.chart(name)}


def render(langs):
    """Every page: {path in the site: HTML}"""
    out = {}
    for lang in langs.values():
        for name, at in PAGES.items():
            where = f"website/templates/{name}.html"
            text = fill(translate(template(name), lang), release_slots(), where)
            title, description, main = page_parts(text, where)
            main = relink(main, at, lang, f"/{lang.prefix}{at.lstrip('/')}")
            if lang.prefix:
                main = guide().in_english(main)
            out[f"{lang.prefix}{at.lstrip('/')}index.html"] = page(lang, langs, at, title, description, main)
        for at, title, description, main in guide().build(lang):
            main = relink(main, at, lang, f"/{lang.prefix}{at.lstrip('/')}")
            out[f"{lang.prefix}{at.lstrip('/')}index.html"] = page(lang, langs, at, title, description, main)
    out["404.html"] = lost_page(langs)
    return out


# The texts to translate, and the translation files

def texts():
    """Every text to translate, in the order of the pages"""
    found = {}
    for name in ["layout", *PAGES]:
        for piece in template(name):
            if isinstance(piece, Text):
                found.setdefault(piece.key)
    for piece in split(LOST.search(read(TEMPLATES / "404.html"))[0]):
        if isinstance(piece, Text):
            found.setdefault(piece.key)
    for text in guide().TEXTS.values():
        found.setdefault(text)
    return list(found)


def write_po(lang, msgids):
    head = [f"# The Sterenn OS website in {lang.name} (website/templates/ and the words",
            "# of website/guide/build.py). Each msgid is the English text.",
            'msgid ""', 'msgstr ""']
    head += [po_quote(f"{key}: {lang.header[key]}\n")
             for key in ("Language", "Content-Type", "X-Language-Name", "X-Locale")]
    entries = []
    for key in msgids:
        context, _, msgid = key.rpartition("\x04")
        flags = ""
        if key in lang.fuzzy:
            flags = "#, fuzzy\n" + (f"#| msgid {po_quote(lang.fuzzy[key])}\n" if lang.fuzzy[key] else "")
        entries.append(flags + (f"msgctxt {po_quote(context)}\n" if context else "")
                       + f"msgid {po_quote(msgid)}\nmsgstr {po_quote(lang.texts.get(key, ''))}")
    return "\n".join(head) + "\n\n" + "\n\n".join(entries) + "\n"


def main(args):
    langs = languages()
    if args == ["--pages"]:
        print(*render(langs), sep="\n")
        return 0
    if args in (["--check"], ["--update"]):
        msgids, errors = texts(), 0
        for lang in list(langs.values())[1:]:
            if args == ["--update"]:
                # A text whose English changed a little keeps its translation,
                # marked fuzzy for a check (as gettext's msgmerge does)
                gone = [key for key in lang.texts if key not in msgids and lang.texts[key]]
                for key in msgids:
                    close = not lang.texts.get(key) and difflib.get_close_matches(key, gone, n=1, cutoff=0.6)
                    if close:
                        lang.texts[key] = lang.texts[close[0]]
                        lang.fuzzy[key] = close[0].rpartition("\x04")[2]
                        gone.remove(close[0])
            wanted = write_po(lang, msgids)
            if args == ["--update"]:
                if read(lang.path) != wanted:
                    lang.path.write_text(wanted, encoding="utf-8")
                    print(f"wrote website/i18n/{lang.path.name}")
                continue
            for key in msgids:
                if not lang.texts.get(key):
                    print(f"::error file=website/i18n/{lang.path.name}::no translation of "
                          f"{key.replace(chr(4), ' | ')!r} (python3 website/render.py --update adds it)")
                    errors += 1
                elif key in lang.fuzzy:
                    print(f"::error file=website/i18n/{lang.path.name}::the translation of "
                          f"{key.replace(chr(4), ' | ')!r} is fuzzy: its English changed, check it, then "
                          "remove its #, fuzzy line")
                    errors += 1
            for key, msgstr in lang.texts.items():
                english = key.rpartition("\x04")[2]
                if msgstr and sorted(KEPT.findall(msgstr)) != sorted(KEPT.findall(english)):
                    print(f"::error file=website/i18n/{lang.path.name}::the translation of {english[:60]!r} "
                          f"has other links or places than its English: {', '.join(KEPT.findall(english))}")
                    errors += 1
                elif msgstr and tags(msgstr) != tags(english):
                    print(f"::error file=website/i18n/{lang.path.name}::the translation of {english[:60]!r} "
                          "has other tags than its English, or one left open")
                    errors += 1
            for key in sorted(lang.texts.keys() - set(msgids)):
                print(f"::error file=website/i18n/{lang.path.name}::{key.replace(chr(4), ' | ')!r} is no longer "
                      "on any page: python3 website/render.py --update drops it")
                errors += 1
        return 1 if errors else 0
    if len(args) != 1 or args[0].startswith("-"):
        print(__doc__.split("\n\n")[1])
        return 2
    out = Path(args[0])
    for path, text in render(langs).items():
        (out / path).parent.mkdir(parents=True, exist_ok=True)
        (out / path).write_text(text, encoding="utf-8")
    for lang in langs.values():
        for key in sorted(lang.missing):
            print(f"::warning file=website/i18n/{lang.folder}.po::no translation (or a fuzzy one), shown in English: "
                  f"{key.replace(chr(4), ' | ')!r}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
