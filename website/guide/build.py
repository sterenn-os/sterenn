#!/usr/bin/env python3
"""Builds the guide (website/[<lang>/]docs/) from its sources: one text file
per page and language, website/guide/<lang>/<page>.txt.

  python3 website/guide/build.py [lang...]   write the pages
  python3 website/guide/build.py --check     fail when a page is not what
                                              its source gives (lint)
  python3 website/guide/build.py --pages     the pages, in their order

Markup, blocks separated by blank lines (long comment: a file format):
  title: / nav: / head: / description: / lead:   at the top of the file
  ## Title {#id | Short name}   a section, its id and its name in the side nav
  ### Title                     a sub-heading
  1. Step                       numbered steps (go on with 3 spaces)
  - Item                        a list (go on with 2 spaces)
  !shot name | alt | caption    an image of images.txt
  > note: text  or  > warn: …   a note, a first **Bold** is its title
  ::: expert  …  :::            folded part "For experienced users"
  ::: topics  …  :::            the cards of the guide home
  ```  …  ```                   commands, with a Copy button
  | a | b |                     a table, its first row is the header
  <…>                           raw HTML, only its text gets the typography
  related:                      the "See also" links, as a list
Inline: **bold**, *em*, `code`, [text](link), [[Key]], {{label}}.

The header and the footer of a language's pages come from its guide home
(docs/index.html): change them there, then run this script.
"""
import html
import re
import sys
from pathlib import Path
from urllib.parse import quote

HERE = Path(__file__).resolve().parent
SITE = HERE.parent
ROOT = SITE.parent
SITE_URL = "https://sterenn-os.org/"
# Problems with a page: the issue form of the guide, with the page filled in
REPORT_URL = "https://github.com/sterenn-os/sterenn/issues/new?template=guide.yml&page="
PAGES = ["start", "switch", "apps", "family", "parental", "kids", "files", "updates",
         "devices", "look", "accessibility", "privacy", "advanced", "troubleshooting"]
# Folder of each language on the site; French and Italian get typographic
# apostrophes
LANGS = {
    "en": dict(folder="", typo=False),
    "fr": dict(folder="fr/", typo=True),
    "de": dict(folder="de/", typo=False),
    "es": dict(folder="es/", typo=False),
    "it": dict(folder="it/", typo=True),
    "pt-br": dict(folder="pt-br/", typo=False),
}
# The words of the page frame
WORDS = {
    "en": dict(guide="Guide", home="Guide home", crumbs="Breadcrumb", expert="For experienced users",
               related="See also", copy="Copy", enlarge="Enlarge the image", previous="Previous", next="Next",
               pager="Previous and next pages", describes="This guide describes Sterenn OS {}.",
               report="Report a problem with this page", english="in English"),
    "fr": dict(guide="Guide", home="Accueil du guide", crumbs="Fil d’Ariane",
               expert="Pour les initiés", related="Voir aussi", copy="Copier", enlarge="Agrandir l’image", previous="Précédent", next="Suivant",
               pager="Pages précédente et suivante", describes="Ce guide décrit Sterenn OS {}.",
               report="Signaler un problème sur cette page", english="en anglais",
               shots="Les images montrent Sterenn OS en anglais. Le texte donne les noms des boutons "
                     "tels que vous les voyez en français."),
    "de": dict(guide="Anleitung", home="Start der Anleitung", crumbs="Brotkrümelnavigation",
               expert="Für Erfahrene", related="Siehe auch", copy="Kopieren", enlarge="Bild vergrößern", previous="Zurück", next="Weiter",
               pager="Vorherige und nächste Seite", describes="Diese Anleitung beschreibt Sterenn OS {}.",
               report="Ein Problem auf dieser Seite melden", english="auf Englisch",
               shots="Die Bilder zeigen Sterenn OS auf Englisch. Der Text nennt die Schaltflächen so, "
                     "wie Sie sie auf Deutsch sehen."),
    "es": dict(guide="Guía", home="Inicio de la guía", crumbs="Ruta de navegación",
               expert="Para usuarios avanzados", related="Ver también", copy="Copiar",
               enlarge="Ampliar la imagen", previous="Anterior", next="Siguiente",
               pager="Páginas anterior y siguiente", describes="Esta guía describe Sterenn OS {}.",
               report="Informar de un problema en esta página", english="en inglés",
               shots="Las imágenes muestran Sterenn OS en inglés. El texto da los nombres de los botones "
                     "tal como los ves en español."),
    "it": dict(guide="Guida", home="Inizio della guida", crumbs="Percorso", expert="Per utenti esperti",
               related="Vedi anche", copy="Copia", enlarge="Ingrandisci l’immagine", previous="Precedente", next="Successiva",
               pager="Pagine precedente e successiva", describes="Questa guida descrive Sterenn OS {}.",
               report="Segnala un problema in questa pagina", english="in inglese",
               shots="Le immagini mostrano Sterenn OS in inglese. Il testo riporta i nomi dei pulsanti "
                     "come li vedi in italiano."),
    "pt-br": dict(guide="Guia", home="Início do guia", crumbs="Trilha de navegação",
                  expert="Para usuários experientes", related="Veja também", copy="Copiar",
                  enlarge="Ampliar a imagem", previous="Anterior", next="Próxima",
                  pager="Páginas anterior e próxima", describes="Este guia descreve o Sterenn OS {}.",
                  report="Informar um problema nesta página", english="em inglês",
                  shots="As imagens mostram o Sterenn OS em inglês. O texto dá os nomes dos botões "
                        "como você os vê em português."),
}
IND = "      "


def release():
    """The name of the release the image is built for (Polaris): the Fedora
    release of the Containerfile, in build_files/release-names"""
    fedora = re.search(r'^ARG BASE_TAG="(\d+)"$', (ROOT / "Containerfile").read_text(), re.M)[1]
    names = (ROOT / "build_files/release-names").read_text().splitlines()
    return next(line.split()[1] for line in names if line.split()[:1] == [fedora])


def typographic(text, lang):
    """The typographic apostrophe between letters, and in French the spaces
    that keep : ; ! ? % » on the line of the word before (and « on the next)"""
    if LANGS[lang]["typo"]:
        text = re.sub(r"(?<=\w)'(?=\w)", "’", text)
    if lang == "fr":
        # A plain no-break space: the site's font has no narrow one
        text = re.sub(r" ([:;!?%»])", "\u00a0\\1", text).replace("« ", "«\u00a0")
    return text


def inline(text, lang, strong_first=False):
    """A line of text with its inline markup, as HTML"""
    out = []
    # Nothing inside `code` is markup
    for i, part in enumerate(re.split(r"(`[^`]+`)", text)):
        if i % 2:
            out.append(f"<code>{html.escape(part[1:-1], quote=False)}</code>")
            continue
        part = html.escape(part, quote=False)
        part = typographic(part, lang)
        part = re.sub(r"\[\[([^\]]+)\]\]", r"<kbd>\1</kbd>", part)
        part = re.sub(r"\{\{(.+?)\}\}", r'<span class="here">\1</span>', part)
        # Other sites are in English: said on the translated pages
        if lang != "en":
            part = re.sub(r"\[([^\]]+)\]\((https?://[^)\s]+)\)",
                          rf'<a href="\2" hreflang="en">\1</a> ({WORDS[lang]["english"]})', part)
        part = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", r'<a href="\2">\1</a>', part)
        if strong_first and i == 0:
            part = re.sub(r"^\*\*(.+?)\*\*", r"<strong>\1</strong>", part)
        part = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", part)
        part = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", part)
        out.append(part)
    return "".join(out)


def attr(text, lang):
    text = typographic(text, lang)
    return html.escape(text, quote=False).replace('"', "&quot;")


def code_block(lines, lang, ind):
    text = "\n".join(html.escape(line, quote=False) for line in lines)
    return [f'{ind}<div class="code">',
            f'{ind}  <pre tabindex="0"><code>{text}</code></pre>',
            f'{ind}  <button type="button" class="copy" data-copy>{WORDS[lang]["copy"]}</button>',
            f"{ind}</div>"]


def take_until(lines, i, end):
    """The lines from i up to the one starting with `end`, and the index after it"""
    block = []
    while not lines[i].startswith(end):
        block.append(lines[i])
        i += 1
    return block, i + 1


def continued(lines, i, item, indent):
    """An item and its continuation lines"""
    while i < len(lines) and lines[i].startswith(indent) and lines[i].strip():
        item += " " + lines[i].strip()
        i += 1
    return item, i


class Page:
    def __init__(self, lang, name, text):
        self.lang, self.name = lang, name
        self.meta = {}
        self.sections = []  # (id, title, name in the side nav)
        lines = text.split("\n")
        while lines and re.match(r"^[a-z]+: ", lines[0]):
            key, _, value = lines.pop(0).partition(": ")
            self.meta[key] = value.strip()
        self.lines = lines
        self.title = self.meta["title"]
        self.nav = self.meta.get("nav", self.title)
        self.related = []

    def where(self):
        return f"website/guide/{self.lang}/{self.name}.txt"

    def body(self, depth):
        """The page's sections, as HTML; `depth` folders below the site root"""
        lang, w = self.lang, WORDS[self.lang]
        self.img = "../" * depth + "img/guide/"
        out = ['    <section class="block">']
        if self.name != "index":
            out += [f'{IND}<ol class="crumbs" aria-label="{w["crumbs"]}">',
                    f'{IND}  <li><a href="../">{w["guide"]}</a></li>',
                    f'{IND}  <li><a href="./" aria-current="page">{inline(self.nav, lang)}</a></li>',
                    f"{IND}</ol>"]
        out.append(f"{IND}<h1>{inline(self.title, lang)}</h1>")
        if "lead" in self.meta:
            out.append(f'{IND}<p class="lead">{inline(self.meta["lead"], lang)}</p>')
        # The pictures are in English in every language (one boot test)
        if "shots" in w and any(line.startswith("!shot ") for line in self.lines):
            out.append(f'{IND}<p class="shots-lang">{w["shots"]}</p>')
        out += self.blocks(self.lines)
        out.append("    </section>")
        if self.related:
            out += ["", '    <nav class="block related" aria-labelledby="related">',
                    f'      <h2 id="related">{w["related"]}</h2>', "      <ul>"]
            out += [f"        <li>{inline(item, lang)}</li>" for item in self.related]
            out += ["      </ul>", "    </nav>"]
        return "\n".join(out)

    def blocks(self, lines, ind=IND, nested=False):
        lang = self.lang
        out, para, i = [], [], 0

        def flush():
            if para:
                out.append(f"{ind}<p>{inline(' '.join(para), lang)}</p>")
                para.clear()

        while i < len(lines):
            line = lines[i].rstrip()
            if not line.strip():
                flush()
                i += 1
                continue
            if not nested:
                handled = self.outer_block(lines, i, out, flush)
                if handled is not None:
                    i = handled
                    continue
            if line.startswith("```"):
                flush()
                code, i = take_until(lines, i + 1, "```")
                out += code_block(code, lang, ind)
                continue
            para.append(line.strip())
            i += 1
        flush()
        return out

    def outer_block(self, lines, i, out, flush):
        """A block that only shows outside "For experienced users": the index
        after it, or None when the line starts no such block"""
        lang, w, line = self.lang, WORDS[self.lang], lines[i].rstrip()
        m = re.match(r"^(##|###) (.+?)(?: \{#([a-z0-9-]+)(?: \| (.+))?\})?$", line)
        if m:
            flush()
            level, title, ident, short = m.groups()
            if level == "##":
                if not ident:
                    sys.exit(f"{self.where()}: a ## title needs an id: {line}")
                self.sections.append((ident, title, short or title))
                out += ["    </section>", "", '    <section class="block">',
                        f'{IND}<h2 id="{ident}">{inline(title, lang)}</h2>']
            else:
                idattr = f' id="{ident}"' if ident else ""
                out.append(f"{IND}<h3{idattr}>{inline(title, lang)}</h3>")
            return i + 1
        if line == "related:":
            flush()
            i += 1
            while i < len(lines) and lines[i].startswith("- "):
                self.related.append(lines[i][2:])
                i += 1
            return i
        if re.match(r"^\d+\. ", line) or line.startswith("- "):
            flush()
            steps = line[0].isdigit()
            pattern, indent = (r"^\d+\. ", "   ") if steps else (r"^- ", "  ")
            out.append(f'{IND}<ol class="do">' if steps else f"{IND}<ul>")
            while i < len(lines) and re.match(pattern, lines[i]):
                item, i = continued(lines, i + 1, re.sub(pattern, "", lines[i]), indent)
                out.append(f"{IND}  <li>{inline(item, lang)}</li>")
            out.append(f"{IND}</ol>" if steps else f"{IND}</ul>")
            return i
        if line.startswith("!shot "):
            flush()
            name, alt, caption = [p.strip() for p in line[6:].split(" | ")]
            src = f"{self.img}{name}.webp"
            # The link has its own words: around the image, it would be named
            # by the whole description. build.sh drops the figure while the
            # image does not exist.
            enlarge = f'<a class="enlarge" href="{src}">{WORDS[lang]["enlarge"]}</a>'
            out += [f"{IND}<!-- shot:{name} -->",
                    f'{IND}<figure class="shot">',
                    f'{IND}  <img src="{src}" loading="lazy" alt="{attr(alt, lang)}">',
                    f"{IND}  <figcaption>{inline(caption, lang)} {enlarge}</figcaption>",
                    f"{IND}</figure>",
                    f"{IND}<!-- /shot -->"]
            return i + 1
        m = re.match(r"^> (note|warn): (.+)$", line)
        if m:
            flush()
            kind, text = m.groups()
            text, i = continued(lines, i + 1, text, "  ")
            cls = "note" if kind == "note" else "note warn"
            out.append(f'{IND}<p class="{cls}">{inline(text, lang, strong_first=True)}</p>')
            return i
        if line == "::: topics":
            flush()
            cards, i = take_until(lines, i + 1, ":::")
            out += self.topics(cards)
            return i
        if line == "::: expert":
            flush()
            inner, i = take_until(lines, i + 1, ":::")
            out += [f'{IND}<details class="switch expert">',
                    f"{IND}  <summary><strong>{w['expert']}</strong></summary>",
                    f"{IND}  <div>"]
            out += self.blocks(inner, IND + "    ", nested=True)
            out += [f"{IND}  </div>", f"{IND}</details>"]
            return i
        if line.startswith("| "):
            flush()
            rows = []
            while i < len(lines) and lines[i].startswith("| "):
                rows.append([c.strip() for c in lines[i].strip().strip("|").split(" | ")])
                i += 1
            head = "".join(f"<th>{inline(c, lang)}</th>" for c in rows[0])
            out += [f'{IND}<div class="table">', f"{IND}  <table>",
                    f"{IND}    <thead><tr>{head}</tr></thead>", f"{IND}    <tbody>"]
            names = [attr(re.sub(r"[*`]", "", c), lang) for c in rows[0]]
            for row in rows[1:]:
                # (one element in the cell: on a phone the cell is a grid of
                # its label and its content)
                cells = "".join(f'<td data-label="{n}"><span>{inline(c, lang)}</span></td>'
                                for n, c in zip(names, row))
                out.append(f"{IND}    <tr>{cells}</tr>")
            out += [f"{IND}    </tbody>", f"{IND}  </table>", f"{IND}</div>"]
            return i
        if line.startswith("<"):
            flush()
            line = re.sub(r">([^<]+)", lambda m: ">" + typographic(m[1], self.lang), line)
            out.append(f"{IND}{line}")
            return i + 1
        return None

    def topics(self, lines):
        """The cards of the guide home: `page | Title | what it covers`, then
        its links as a list"""
        out, card = [f'{IND}<div class="topics">'], None
        for item in (line.strip() for line in lines):
            if not item:
                continue
            if item.startswith("- "):
                out.append(f"{IND}    <li>{inline(item[2:], self.lang)}</li>")
                continue
            if card:
                out += [f"{IND}  </ul>", f"{IND}  </section>"]
            card, title, what = [p.strip() for p in item.split(" | ")]
            out += [f'{IND}  <section class="topic" aria-labelledby="topic-{card}">',
                    f'{IND}  <h2 id="topic-{card}"><a href="{card}/">{inline(title, self.lang)}</a></h2>',
                    f"{IND}  <p>{inline(what, self.lang)}</p>",
                    f"{IND}  <ul>"]
        if card:
            out += [f"{IND}  </ul>", f"{IND}  </section>"]
        out.append(f"{IND}</div>")
        return out


def frame(home, page_path, depth):
    """The header and the footer of the guide home `home`, for a page
    `depth` folders below it, at docs/`page_path`"""
    head, rest = home.split('  <main id="main"', 1)
    foot = "  </main>" + rest.split("  </main>", 1)[1]
    if depth:
        up = "../" * depth

        def relink(text):
            text = re.sub(r'(href|src)="(?!https?:|#|mailto:)([^"]+)"',
                          lambda m: f'{m.group(1)}="{up}{m.group(2)}"', text)
            return text

        head, foot = relink(head), relink(foot)
    # The language menu and the page's addresses lead to this page
    if page_path:
        head = re.sub(r'(<a href="[^"]*docs/)(" hreflang=)', rf"\g<1>{page_path}\2", head)
        head = re.sub(r'((?:href|content)="https://sterenn-os\.org/(?:[a-z-]+/)?docs/)(")',
                      rf"\g<1>{page_path}\2", head)
    return head, foot


def nav(lang, pages, current):
    """The side nav: every page, and the sections of this one"""
    w = WORDS[lang]
    # Its title is not a heading: it would come before the page's own
    out = [f'      <nav id="doc-nav" class="doc-nav" aria-labelledby="doc-nav-title">',
           f'        <p id="doc-nav-title" class="nav-title">{w["guide"]}</p>',
           "        <ul>"]
    for name, page in pages.items():
        if current == "index":
            href = "./" if name == "index" else f"{name}/"
        else:
            href = "../" if name == "index" else ("./" if name == current else f"../{name}/")
        label = w["home"] if name == "index" else inline(page.nav, lang)
        if name != current:
            out.append(f'          <li><a href="{href}">{label}</a></li>')
            continue
        out.append(f'          <li><a href="{href}" aria-current="page">{label}</a>')
        if page.sections:
            out.append("            <ul>")
            out += [f'              <li><a href="#{ident}">{inline(short, lang)}</a></li>'
                    for ident, _title, short in page.sections]
            out.append("            </ul>")
        out.append("          </li>")
    out += ["        </ul>", "      </nav>"]
    return "\n".join(out)


def pager(lang, pages, current):
    """The bottom of a page: the previous and the next pages of the guide, the
    release it describes and a link to report a problem with the page"""
    w, order = WORDS[lang], list(pages)
    i = order.index(current)

    def href(name):
        if current == "index":
            return f"{name}/"
        return "../" if name == "index" else f"../{name}/"

    out = ["", f'    <nav class="block pager" aria-label="{w["pager"]}">']
    for rel, j in (("prev", i - 1), ("next", i + 1)):
        if 0 <= j < len(order):
            name = order[j]
            label = w["home"] if name == "index" else inline(pages[name].nav, lang)
            word = w["previous"] if rel == "prev" else w["next"]
            out.append(f'      <a class="{rel}" rel="{rel}" href="{href(name)}"><small>{word}</small>{label}</a>')
    out.append("    </nav>")
    address = f'{SITE_URL}{LANGS[lang]["folder"]}docs/{"" if current == "index" else current + "/"}'
    report = REPORT_URL + quote(address, safe="")
    english = "" if lang == "en" else f' ({w["english"]})'
    out += [f'    <p class="block doc-meta">{w["describes"].format(release())} '
            f'<a href="{html.escape(report)}" hreflang="en">{w["report"]}</a>{english}</p>']
    return "\n".join(out)


def build(lang):
    """Every page of a language: {path: HTML}"""
    folder = LANGS[lang]["folder"]
    pages = {}
    for name in ["index"] + PAGES:
        path = HERE / lang / f"{name}.txt"
        if not path.exists():
            sys.exit(f"website/guide/{lang}/{name}.txt is missing: every page exists in every language")
        pages[name] = Page(lang, name, path.read_text(encoding="utf-8"))
    home_path = SITE / folder / "docs" / "index.html"
    home = home_path.read_text(encoding="utf-8")
    # The search button and the menu button of the side, before the nav
    side = re.search(r'    <aside class="doc-side">\n(.*?)      <nav id="doc-nav"', home, re.S).group(1)
    bodies = {name: page.body(depth=(0 if name == "index" else 1) + 1 + bool(folder))
              for name, page in pages.items()}
    built = {}
    for name, page in pages.items():
        depth = 0 if name == "index" else 1
        head, foot = frame(home, "" if name == "index" else f"{name}/", depth)
        title = attr(page.meta.get("head", page.title), lang)
        desc = attr(page.meta["description"], lang)
        head = re.sub(r"<title>[^<]*</title>", f"<title>{title}</title>", head)
        head = re.sub(r'(<meta property="og:title" content=")[^"]*', rf"\g<1>{title}", head)
        for key in ('name="description"', 'property="og:description"'):
            head = re.sub(rf'(<meta {key} content=")[^"]*', lambda m: m.group(1) + desc, head)
        label = inline(WORDS[lang]["guide"] if name == "index" else page.nav, lang)
        page_side = re.sub(r'(class="doc-toggle".*?<span>)[^<]*(</span>)',
                           lambda m: m.group(1) + label + m.group(2), side, flags=re.S)
        # It opens every page of the guide, not only this one's parts
        page_side = re.sub(r'(class="doc-toggle"[^>]*><small>)[^<]*(</small>)',
                           lambda m: m.group(1) + WORDS[lang]["guide"] + m.group(2), page_side)
        main = ['  <main id="main" class="docs doc-layout">',
                '    <aside class="doc-side">',
                page_side.rstrip("\n"),
                nav(lang, pages, name),
                "    </aside>",
                '    <div class="doc-body" data-pagefind-body>',
                bodies[name],
                pager(lang, pages, name),
                "    </div>"]
        target = SITE / folder / "docs" / ("" if name == "index" else name) / "index.html"
        built[target] = head + "\n".join(main) + "\n" + foot
    return built


def main(args):
    if args == ["--pages"]:
        print(*PAGES, sep="\n")
        return 0
    check = "--check" in args
    langs = [a for a in args if a != "--check"] or list(LANGS)
    stale = []
    for lang in langs:
        for target, text in build(lang).items():
            current = target.read_text(encoding="utf-8") if target.exists() else None
            if current == text:
                continue
            if check:
                stale.append(target.relative_to(SITE.parent))
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(text, encoding="utf-8")
                print(f"wrote {target.relative_to(SITE.parent)}")
    if stale:
        for path in stale:
            print(f"::error file={path}::not what its source in website/guide/ gives: "
                  "edit the source, then run python3 website/guide/build.py")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
