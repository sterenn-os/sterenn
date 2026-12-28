#!/usr/bin/env python3
"""The website and the downloads as they are online: nothing else looks at
them between two releases.

- the certificates of both hosts, for three more weeks at least,
- the pages of the sitemap and of a wrong address, the search, the worker,
- security.txt, which must not expire within a month,
- the browser extensions, with the checksum the browser compares,
- the live ISOs, with their checksum (all of it with --isos: read once,
  never kept) and its signature's file,
- the links to other sites, from these pages and from the documents of the
  repository: only a page or a host that is gone counts. A site may refuse
  a program that reads it.

Usage: tests/check-live-site.py [--isos], from the root of the repository
(.github/workflows/check-site.yml, every week)
"""
import datetime
import hashlib
import json
import re
import socket
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from html import unescape
from pathlib import Path

SITE = "https://sterenn-os.org"
DOWNLOADS = "https://download.sterenn-os.org"
ISOS = ("sterenn-live-amd64.iso", "sterenn-nvidia-live-amd64.iso")
CERTIFICATE_DAYS = 21
SECURITY_DAYS = 30
AGENT = {"User-Agent": "Mozilla/5.0 (compatible; link check)"}
# The repository's own pages on GitHub need no look, nor do examples, nor
# the SPDX name of an attestation type, which is not a page
NOT_READ = re.compile(r"https?://(github\.com/sterenn-os/sterenn/(new|edit|issues/new|security/advisories/new)"
                      r"|localhost|127\.|[^/]*example\.|spdx\.dev/Document/)|[@$<{]")
problems = []


def problem(text):
    problems.append(text)
    print(f"::error::{text}")


def read(address, keep=True, tries=3):
    """What an address answers: (status, content). Status 0: no answer"""
    for left in reversed(range(tries)):
        try:
            with urllib.request.urlopen(urllib.request.Request(address, headers=AGENT), timeout=30) as answer:
                return answer.status, answer.read() if keep else b""
        except urllib.error.HTTPError as error:
            if error.code < 500 and error.code != 429 or not left:
                return error.code, b""
        except (OSError, ValueError) as error:
            if not left:
                gone = isinstance(getattr(error, "reason", None), socket.gaierror)
                return (404 if gone else 0), b""
        time.sleep(10)


def wanted(address):
    status, content = read(address)
    if status != 200:
        problem(f"{address} answers {status or 'nothing'}")
    return content.decode("utf-8", "replace") if status == 200 else ""


def certificate(host):
    tls = ssl.create_default_context()
    tls.minimum_version = ssl.TLSVersion.TLSv1_2
    with socket.create_connection((host, 443), timeout=30) as plain:
        with tls.wrap_socket(plain, server_hostname=host) as secure:
            end = ssl.cert_time_to_seconds(secure.getpeercert()["notAfter"])
    days = int((end - time.time()) / 86400)
    print(f"{host}: certificate for {days} days")
    if days < CERTIFICATE_DAYS:
        problem(f"{host}: the certificate ends in {days} days")


def security():
    text = wanted(f"{SITE}/.well-known/security.txt")
    end = re.search(r"^Expires: (\S+)$", text, re.M)
    if text and not end:
        problem("security.txt has no Expires line")
    elif end:
        left = datetime.datetime.fromisoformat(end[1]) - datetime.datetime.now(datetime.UTC)
        if left.days < SECURITY_DAYS:
            problem(f"security.txt expires in {left.days} days: run the Website workflow")


def extensions():
    for name, extension in json.loads(wanted(f"{SITE}/extensions/updates.json") or '{"addons": {}}')["addons"].items():
        for update in extension["updates"]:
            status, content = read(update["update_link"])
            if status != 200 or f"sha256:{hashlib.sha256(content).hexdigest()}" != update["update_hash"]:
                problem(f"{name}: {update['update_link']} is not the file its checksum names")


def iso(name, whole):
    line = wanted(f"{DOWNLOADS}/{name}.sha256").split()
    signature = wanted(f"{DOWNLOADS}/{name}.sha256.sigstore.json")
    if len(line) != 2 or line[1] != name or not signature:
        problem(f"{name}: no checksum of its own, or no signature")
        return
    digest = hashlib.sha256()
    with urllib.request.urlopen(urllib.request.Request(f"{DOWNLOADS}/{name}", headers=AGENT), timeout=60) as answer:
        size = int(answer.headers["Content-Length"])
        print(f"{name}: {size / 1e9:.2f} GB, of {answer.headers['Last-Modified']}")
        while whole and (part := answer.read(1 << 20)):
            digest.update(part)
    if whole and digest.hexdigest() != line[0]:
        problem(f"{name} is not the file its checksum names")


def pages():
    """Every page of the sitemap: their links to other sites"""
    addresses = re.findall(r"<loc>([^<]+)</loc>", wanted(f"{SITE}/sitemap.xml"))
    if len(addresses) < 100:
        problem(f"sitemap.xml names {len(addresses)} pages")
    with ThreadPoolExecutor(8) as pool:
        texts = list(pool.map(wanted, addresses))
    for path in ("sw.js", "pagefind/pagefind-entry.json"):
        wanted(f"{SITE}/{path}")
    if read(f"{SITE}/no-such-page/")[0] != 404:
        problem(f"{SITE}/no-such-page/ does not answer 404")
    print(f"{len(addresses)} pages")
    links = {}
    for address, text in zip(addresses, texts):
        for link in re.findall(r'<a [^>]*href="(https?://[^"]+)"', text):
            links.setdefault(unescape(link), address)
    return links


def documents():
    files = subprocess.run(["git", "ls-files", "*.md"], capture_output=True, text=True, check=True).stdout.split()
    links = {}
    for file in files:
        for link in re.findall(r"""https?://[^\s)>"'`|\\]+""", Path(file).read_text(encoding="utf-8")):
            links.setdefault(link.rstrip(".,:"), file)
    return links


def others(links):
    addresses = {}
    for link, where in links.items():
        if not link.startswith((SITE, DOWNLOADS)) and not NOT_READ.search(link):
            addresses.setdefault(link.partition("#")[0], where)
    with ThreadPoolExecutor(8) as pool:
        answers = list(pool.map(lambda address: read(address, keep=False, tries=2)[0], addresses))
    unread = 0
    for (address, where), status in zip(addresses.items(), answers):
        if status in (404, 410):
            problem(f"{address} is gone ({where})")
        elif status != 200:
            unread += 1
            print(f"{address}: {status or 'no answer'} ({where})")
    print(f"{len(addresses)} links to other sites, {unread} not read")


def main():
    for host in (SITE, DOWNLOADS):
        try:
            certificate(host.removeprefix("https://"))
        except OSError as error:
            problem(f"{host}: {error}")
    security()
    extensions()
    for name in ISOS:
        iso(name, "--isos" in sys.argv[1:])
    others({**documents(), **pages()})
    print(f"online: {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
