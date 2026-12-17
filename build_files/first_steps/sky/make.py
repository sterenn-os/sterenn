#!/usr/bin/python3
"""Makes the data of Tonight's sky (sky.rs) from Wikidata, whose data is
CC0: stars.txt, the stars to magnitude 5.0 and those of our figures, and
towns.txt, the towns of 100,000 people and the capitals. figures.txt is
ours, written by hand.

Run by hand, rarely: python3 make.py CACHE_DIR. The answers of the query
service are kept in CACHE_DIR; a query already answered there is not sent
again. The service takes one query a minute from a program like this one.
"""

import collections
import json
import pathlib
import re
import sys
import time
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
LANGS = ("en", "fr", "de", "es", "it", "pt", "nl", "pl")
VARS = " ".join(f"?{lang}" for lang in LANGS)
# Portuguese as written in Brazil (the interface's pt_BR), else Portugal's
LABELS = "\n".join(
    f'  OPTIONAL {{ ?c rdfs:label ?{lang} FILTER(lang(?{lang}) = "{lang}") }}' for lang in LANGS if lang != "pt"
) + """
  OPTIONAL { ?c rdfs:label ?ptbr FILTER(lang(?ptbr) = "pt-br") }
  OPTIONAL { ?c rdfs:label ?ptpt FILTER(lang(?ptpt) = "pt") }
  BIND(COALESCE(?ptbr, ?ptpt) AS ?pt)"""
# Stars of the Bright Star catalogue (Q499138): its number, position,
# constellation, magnitudes, designations, spectral class
STAR = "?star p:P528 ?c . ?c pq:P972 wd:Q499138"
QUERIES = {
    "pos": f"""SELECT ?star ?hr ?ra ?dec ?con WHERE {{
  {STAR} ; ps:P528 ?hr .
  OPTIONAL {{ ?star wdt:P6257 ?ra . }}
  OPTIONAL {{ ?star wdt:P6258 ?dec . }}
  OPTIONAL {{ ?star wdt:P59 ?con . }}
}}""",
    "mag": f"""SELECT ?star ?mag ?band ?rank WHERE {{
  {STAR} .
  ?star p:P1215 ?m . ?m ps:P1215 ?mag ; wikibase:rank ?rank .
  OPTIONAL {{ ?m pq:P1227 ?band . }}
}}""",
    "bayer": f"""SELECT ?star ?bayer WHERE {{
  {STAR} .
  ?star p:P528 ?b . ?b pq:P972 wd:Q105616 ; ps:P528 ?bayer .
}}""",
    "codes": f"""SELECT ?star ?code WHERE {{
  {STAR} .
  ?star wdt:P528 ?code .
  FILTER(REGEX(?code, "^(\\\\* )?[a-zα-ω]"))
}}""",
    "names": f"""SELECT ?star ?en WHERE {{
  {STAR} .
  ?star rdfs:label ?en FILTER(lang(?en) = "en")
}}""",
    "alt": f"""SELECT ?star ?alt WHERE {{
  {STAR} .
  ?star skos:altLabel ?alt FILTER(lang(?alt) = "en")
}}""",
    "sp": f"""SELECT ?star ?sp WHERE {{
  {STAR} .
  ?star wdt:P215 ?sp .
}}""",
    # Towns of 100,000 people, and the capitals of the countries
    "cities": f"""SELECT ?c ?pop ?lat ?lon ?cc ?links {VARS} WHERE {{
  ?c wdt:P31/wdt:P279* wd:Q515 ; wdt:P1082 ?pop .
  FILTER(?pop >= 100000)
  ?c wikibase:sitelinks ?links .
  ?c p:P625/psv:P625 ?node . ?node wikibase:geoLatitude ?lat ; wikibase:geoLongitude ?lon .
  ?c wdt:P17 ?country . ?country wdt:P297 ?cc .
{LABELS}
}}""",
    "capitals": f"""SELECT ?c ?pop ?lat ?lon ?cc ?links {VARS} WHERE {{
  ?country wdt:P31 wd:Q3624078 ; wdt:P36 ?c ; wdt:P297 ?cc .
  OPTIONAL {{ ?c wdt:P1082 ?pop . }}
  OPTIONAL {{ ?c wikibase:sitelinks ?links . }}
  ?c p:P625/psv:P625 ?node . ?node wikibase:geoLatitude ?lat ; wikibase:geoLongitude ?lon .
{LABELS}
}}""",
    # (and the Netherlands, rather than the kingdom of four countries)
    "countries": f"""SELECT ?c ?cc {VARS} WHERE {{
  {{ ?c wdt:P31 wd:Q3624078 ; wdt:P297 ?cc . }} UNION {{ VALUES ?c {{ wd:Q55 }} BIND("NL" AS ?cc) }}
{LABELS}
}}""",
}


def fetch(cache, name):
    """The answer of a query, from the cache or the query service"""
    path = cache / f"{name}.json"
    if path.exists():
        return json.loads(path.read_text())
    data = urllib.parse.urlencode({"query": QUERIES[name], "format": "json"}).encode()
    request = urllib.request.Request(
        "https://query.wikidata.org/sparql",
        data=data,
        headers={
            "User-Agent": "sky-chart-data/1.0 (offline star list builder)",
            "Accept": "application/sparql-results+json",
        },
    )
    for attempt in range(4):
        time.sleep(65)
        try:
            # (Wikidata's https address, above)
            with urllib.request.urlopen(request, timeout=180) as answer:  # nosec B310
                rows = json.load(answer)["results"]["bindings"]
            path.write_text(json.dumps(rows))
            print(f"{name}: {len(rows)} rows", flush=True)
            return rows
        except OSError as error:
            print(f"{name}: {error}, again in a minute", flush=True)
    sys.exit(f"{name}: no answer")


def item(row, key):
    return row[key]["value"].rsplit("/", 1)[-1]


# Designations, as figures.txt writes them: ("alf", "", "UMi"), ("mu", "1", "Sco")
GREEK = dict(zip("αβγδεζηθικλμνξοπρστυφχψω",
                 "alf bet gam del eps zet eta the iot kap lam mu nu xi omi pi rho sig tau ups phi chi psi ome".split()))
WORDS = dict(zip("alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho "
                 "sigma tau upsilon phi chi psi omega".split(), GREEK.values()))
SUPERSCRIPT = str.maketrans("¹²³⁴⁵⁶⁷⁸⁹", "123456789")
GENITIVES = {
    "Andromedae": "And", "Aquarii": "Aqr", "Aquilae": "Aql", "Arietis": "Ari", "Aurigae": "Aur",
    "Boötis": "Boo", "Bootis": "Boo", "Cancri": "Cnc", "Canis Majoris": "CMa", "Canis Minoris": "CMi",
    "Canum Venaticorum": "CVn", "Capricorni": "Cap", "Carinae": "Car", "Cassiopeiae": "Cas",
    "Centauri": "Cen", "Cephei": "Cep", "Ceti": "Cet", "Coronae Borealis": "CrB", "Corvi": "Crv",
    "Crucis": "Cru", "Cygni": "Cyg", "Delphini": "Del", "Draconis": "Dra", "Eridani": "Eri",
    "Geminorum": "Gem", "Herculis": "Her", "Hydrae": "Hya", "Leonis": "Leo", "Leporis": "Lep",
    "Librae": "Lib", "Lyrae": "Lyr", "Ophiuchi": "Oph", "Orionis": "Ori", "Pegasi": "Peg",
    "Persei": "Per", "Piscium": "Psc", "Piscis Austrini": "PsA", "Sagittae": "Sge",
    "Sagittarii": "Sgr", "Scorpii": "Sco", "Tauri": "Tau", "Trianguli": "Tri",
    "Ursae Majoris": "UMa", "Ursae Minoris": "UMi", "Virginis": "Vir",
}


def designations(text):
    text = re.sub(r"^\* ", "", text.strip().translate(SUPERSCRIPT))
    found = set()
    match = re.fullmatch(r"([α-ω])\s*(\d?)\s+([A-Z][A-Za-z]{2})(?:\s+[A-Z]{1,3})?", text)
    if match and match[1] in GREEK:
        found.add((GREEK[match[1]], match[2], match[3]))
    match = re.fullmatch(r"([a-z]{2,3})\.?0?(\d?)\s+([A-Z][A-Za-z]{2})(?:\s+[A-Z]{1,3})?", text)
    if match and match[1] in GREEK.values():
        found.add((match[1], match[2], match[3]))
    match = re.fullmatch(r"([A-Za-z]+?)[\s-]?(\d?)\s+(.+?)(?:\s+[A-D]{1,2})?", text)
    if match and match[1].lower() in WORDS and match[3] in GENITIVES:
        found.add((WORDS[match[1].lower()], match[2], GENITIVES[match[3]]))
    return found


# Bright Star numbers of novae and of a supernova: not stars to draw
NOVAE = {92, 95, 182, 1057, 1841, 2472, 2496, 3515, 3671, 6309, 6515, 7189, 7539, 8296}
V_BAND, GAIA_G = "Q4892529", "Q66659648"


def stars(cache):
    rows = collections.defaultdict(lambda: {"hr": set(), "ra": [], "dec": [], "v": [], "g": None})
    for row in fetch(cache, "pos"):
        star = rows[item(row, "star")]
        number = re.fullmatch(r"HR\s*(\d+)", row["hr"]["value"].strip())
        if number:
            star["hr"].add(int(number[1]))
        for key in ("ra", "dec"):
            if key in row and float(row[key]["value"]) not in star[key]:
                star[key].append(float(row[key]["value"]))
    for row in fetch(cache, "mag"):
        star = rows[item(row, "star")]
        band = row.get("band", {}).get("value", "")
        deprecated = row["rank"]["value"].endswith("DeprecatedRank")
        if band.endswith("/" + V_BAND) and not deprecated:
            star["v"].append((row["rank"]["value"].endswith("PreferredRank"), float(row["mag"]["value"])))
        if band.endswith("/" + GAIA_G) and star["g"] is None:
            star["g"] = float(row["mag"]["value"])
    names = collections.defaultdict(set)
    for name, key in (("bayer", "bayer"), ("codes", "code"), ("names", "en"), ("alt", "alt")):
        for row in fetch(cache, name):
            names[item(row, "star")] |= designations(row[key]["value"])
    spectra = {}
    for row in fetch(cache, "sp"):
        spectra.setdefault(item(row, "star"), row["sp"]["value"])
    best = {}
    for star_id, star in rows.items():
        magnitude = sorted(star["v"], reverse=True)[0][1] if star["v"] else None
        if magnitude is None and star["g"] is not None:
            magnitude = round(star["g"] + 0.1, 2)  # close enough for a dot's size
        if magnitude is None or not star["hr"] or not star["ra"] or not star["dec"] or magnitude < -1.5:
            continue
        number = min(star["hr"])
        if number in NOVAE:
            continue
        found = dict(hr=number, ra=sum(star["ra"]) / len(star["ra"]), dec=sum(star["dec"]) / len(star["dec"]),
                     v=magnitude, names=names.get(star_id, set()), sp=spectra.get(star_id, ""))
        known = best.get(number)
        if known is None or (len(found["names"]), -found["v"]) > (len(known["names"]), -known["v"]):
            best[number] = found
    return best


def resolve(best, index, token, constellation):
    """The star a token of figures.txt names, None when none"""
    if token.startswith("HR"):
        return best.get(int(token[2:]))
    if "_" in token:
        token, constellation = token.split("_")
    letter, number = re.fullmatch(r"([a-z]+)(\d?)", token).groups()
    hits = index.get((letter, number, constellation)) or (
        index.get((letter, "1", constellation)) if not number else None
    )
    return min(hits, key=lambda star: star["v"]) if hits else None


def write_stars(cache):
    best = stars(cache)
    figures = []
    for line in (HERE / "figures.txt").read_text().splitlines():
        line = line.split("#")[0].strip()
        if line:
            constellation, chains = line.split(None, 1)
            figures += [(constellation, token) for token in chains.split() if token != "|"]
    index = collections.defaultdict(list)
    for star in best.values():
        for name in star["names"]:
            index[name].append(star)
    needed = {}
    for constellation, token in figures:
        star = resolve(best, index, token, constellation)
        if star is None:
            sys.exit(f"figures.txt: no star {token} in {constellation}")
        name = token if token.startswith("HR") else token.split("_")[0]
        where = token.split("_")[1] if "_" in token else constellation
        needed[star["hr"]] = f"{name} {where}" if not name.startswith("HR") else ""
    lines = []
    for star in sorted(best.values(), key=lambda star: star["hr"]):
        if star["v"] > 5.0 and star["hr"] not in needed:
            continue
        # The designation figures.txt uses, else the first one known
        bayer = needed.get(star["hr"]) or next(
            (f"{letter}{number} {where}" for letter, number, where in sorted(star["names"])), ""
        )
        spectrum = star["sp"][:1] if star["sp"][:1] in "OBAFGKM" else "-"
        lines.append(f"{star['hr']}\t{star['ra']:.4f}\t{star['dec']:.4f}\t{star['v']:.2f}\t{spectrum}\t{bayer}".rstrip())
    header = (
        "# The stars of Tonight's sky, made by make.py from Wikidata (CC0): Bright Star\n"
        "# number, right ascension and declination (degrees, J2000), V magnitude,\n"
        "# spectral class, a Bayer designation as figures.txt writes it\n"
    )
    (HERE / "stars.txt").write_text(header + "\n".join(lines) + "\n")
    print(f"stars.txt: {len(lines)} stars")


def label(row, lang):
    return row[lang]["value"] if lang in row else ""


# Wikidata often keeps a town twice: the municipality, and an item for its
# city ("Madrid city", "City of Valencia", "Ville de Madrid") with few links
DECORATIONS = re.compile(r"^(?i:city of |ville d[e'] ?|ciudad de |città di |cidade de |stadt |stad |miasto )|(?: city| City| Stadt)$")


def decorated(row):
    """Whether this item is such a city item rather than the town itself"""
    name = label(row, "en")
    links = int(row.get("links", {}).get("value", 99))
    return name.endswith(" city") or name.startswith("City of ") or (
        name.endswith(" City") and links < 10
        and any(DECORATIONS.match(label(row, lang)) for lang in LANGS[1:])
    )


def town_names(row):
    """The town's names, without the city item's words, without the
    brackets and commas Wikidata adds to tell towns apart"""
    found = {}
    for lang in LANGS:
        name = re.sub(r",.*$|\s*\(.*\)$", "", label(row, lang))
        if decorated(row) or (lang != "en" and "City" not in found["en"]):
            name = DECORATIONS.sub("", name)
        found[lang] = name
    return found


def write_towns(cache):
    countries = {}
    for row in fetch(cache, "countries"):
        names = {lang: label(row, lang) for lang in LANGS}
        if item(row, "c") == "Q55":
            countries[row["cc"]["value"]] = names
        else:
            countries.setdefault(row["cc"]["value"], names)
    towns = {}
    for source in ("capitals", "cities"):
        for row in fetch(cache, source):
            town_id = item(row, "c")
            if row["cc"]["value"] not in countries or "en" not in row:
                continue
            found = towns.setdefault(town_id, dict(
                cc=row["cc"]["value"], lat=float(row["lat"]["value"]), lon=float(row["lon"]["value"]),
                pop=0.0, capital=source == "capitals", plain=not decorated(row),
                links=0, names=town_names(row)))
            found["pop"] = max(found["pop"], float(row.get("pop", {}).get("value", 0)))
            found["links"] = max(found["links"], int(row.get("links", {}).get("value", 0)))
    # One town per name and country, and none right next to a kept one:
    # capitals first, then the towns themselves before their city items,
    # then the ones most written about
    kept = {}
    for town in sorted(towns.values(), key=lambda town: (not town["capital"], not town["plain"], -town["links"])):
        key = (town["cc"], town["names"]["en"].lower())
        near = any(
            abs(other["lat"] - town["lat"]) < 0.3 and abs(other["lon"] - town["lon"]) < 0.3
            for other in kept.values() if other["cc"] == town["cc"]
        )
        if key not in kept and not near:
            kept[key] = town
    lines = []
    for town in sorted(kept.values(), key=lambda town: (-town["pop"], town["names"]["en"])):
        names = [town["names"]["en"]] + [
            "" if town["names"][lang] in ("", town["names"]["en"]) else town["names"][lang] for lang in LANGS[1:]
        ]
        lines.append(f"{town['lat']:.2f}\t{town['lon']:.2f}\t{town['cc']}\t" + "\t".join(names).rstrip("\t"))
    country_lines = [
        f"{code}\t" + "\t".join(names.get(lang, "") for lang in LANGS).rstrip("\t")
        for code, names in sorted(countries.items())
    ]
    header = (
        "# The towns of Tonight's sky, made by make.py from Wikidata (CC0). First the\n"
        f"# countries: code, then the name in {' '.join(LANGS)}. Then the towns, most\n"
        "# people first: latitude, longitude, country, then the names (empty: as in English)\n"
    )
    (HERE / "towns.txt").write_text(header + "\n".join(country_lines) + "\n\n" + "\n".join(lines) + "\n")
    print(f"towns.txt: {len(countries)} countries, {len(lines)} towns")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    cache = pathlib.Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    write_stars(cache)
    write_towns(cache)
