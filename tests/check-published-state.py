#!/usr/bin/env python3
"""What others say of the project, against the last values accepted
(tests/published-state.json):

- each check of OpenSSF Scorecard and its total,
- each level of the OpenSSF Best Practices badge, in percent,
- the end of the domain's registration, which its registrar renews,
- the records of the domain that let it send and get mail,
- the website and mail tests of internet.nl.

A lower value fails. A higher one is said, for the file to follow it. A value
is only lowered there with the reason, in the commit that does it.

Usage: tests/check-published-state.py, from the root of the repository
       (.github/workflows/check-site.yml, every week)
       tests/check-published-state.py --self-test
"""
import contextlib
import datetime
import http.client
import io
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ACCEPTED = Path(__file__).with_name("published-state.json")
DOMAIN = "sterenn-os.org"
SCORECARD = "https://api.scorecard.dev/projects/github.com/sterenn-os/sterenn"
BADGE = "https://www.bestpractices.dev/projects/18523.json"
REGISTRY = f"https://rdap.publicinterestregistry.org/rdap/domain/{DOMAIN}"
# The registrar renews it 30 days before its end, and tries again until then
RENEWED_DAYS = 25
# What the registry says of a domain that its registrar did not renew
LAPSED = {"auto renew period", "redemption period", "pending delete"}
RESOLVER = "https://cloudflare-dns.com/dns-query"
INTERNET_NL = "https://internet.nl"
AGENT = {"User-Agent": "Mozilla/5.0 (compatible; published state check)"}
# The mail records, each with what one of its answers holds
RECORDS = [
    ("MX", DOMAIN, r"\bmail\.protonmail\.ch\.?$"),
    ("MX", DOMAIN, r"\bmailsec\.protonmail\.ch\.?$"),
    ("TXT", DOMAIN, r"^v=spf1 .*include:_spf\.protonmail\.ch .*[~-]all$"),
    ("TXT", f"_dmarc.{DOMAIN}", r"^v=DMARC1;.*\bp=reject\b"),
    *(("TXT", f"{key}._domainkey.{DOMAIN}", r"\.domains\.proton\.ch\.?$")
      for key in ("protonmail", "protonmail2", "protonmail3")),
]
# Each of the three names above leads to a key of the mail provider, which
# changes them in turn: one at least holds a key
KEY = re.compile(r"\bp=\w")


class NoAnswer(Exception):
    """A service that is not ours does not answer."""


def read(address, headers=None, tries=4):
    """What an address answers, after its redirections: (address, text)"""
    for left in reversed(range(tries)):
        try:
            request = urllib.request.Request(address, headers={**AGENT, **(headers or {})})
            with urllib.request.urlopen(request, timeout=60) as answer:
                return answer.url, answer.read().decode("utf-8", "replace")
        except (OSError, ValueError, http.client.HTTPException) as error:
            if not left:
                raise NoAnswer(f"{address}: {error}") from error
        time.sleep(20)


def read_json(address, headers=None):
    """The same, of a service that answers in JSON"""
    text = read(address, headers)[1]
    try:
        return json.loads(text)
    except ValueError as error:
        raise NoAnswer(f"{address}: not JSON, {text[:80]!r}") from error


def scorecard():
    result = read_json(SCORECARD)
    print(f"Scorecard of {result['date']}, commit {result['repo']['commit'][:7]}")
    return {"score": result["score"], **{check["name"]: check["score"] for check in result["checks"]}}


def best_practices():
    return read_json(BADGE)


def registration(look=read_json):
    """What is wrong with the domain's registration."""
    steps = "see \"Continuity\" in docs/maintaining.md"
    try:
        answer = look(REGISTRY)
    except NoAnswer as silent:
        if getattr(silent.__cause__, "code", None) == 404:
            return [f"{DOMAIN} is not registered any more: {steps}"]
        raise
    try:
        status = answer.get("status", [])
        lapsed = LAPSED.intersection(status)
        end = next(event["eventDate"] for event in answer["events"] if event["eventAction"] == "expiration")
        left = (datetime.datetime.fromisoformat(end) - datetime.datetime.now(datetime.UTC)).days
        print(f"{DOMAIN}: registered until {end[:10]}, {left} days ({', '.join(status)})")
    except (AttributeError, LookupError, StopIteration, TypeError, ValueError) as error:
        raise NoAnswer(f"{REGISTRY}: no end of the registration, {error!r}") from error
    if left >= RENEWED_DAYS and not lapsed:
        return []
    return [f"{DOMAIN} ends in {left} days ({', '.join(lapsed) or 'active'}) and was not renewed: {steps}"]


def internet_nl(wait=20, most=600):
    """The score of each test, in percent, run now or in the last minutes."""
    scores = {}
    for name in ("site", "mail"):
        read(f"{INTERNET_NL}/{name}/{DOMAIN}/")
        end = time.monotonic() + most
        while not all(probe["done"] for probe in read_json(f"{INTERNET_NL}/{name}/probes/{DOMAIN}/")):
            if time.monotonic() > end:
                raise NoAnswer(f"{INTERNET_NL}: the {name} test did not end in {most} s")
            time.sleep(wait)
        address, page = read(f"{INTERNET_NL}/{name}/{DOMAIN}/results")
        score = re.search(r"\b(\d{1,3})%", re.sub(r"<[^>]+>", " ", page.partition("<main")[2]))
        if not score:
            raise NoAnswer(f"{address} gives no score")
        print(f"internet.nl, {name}: {score[1]} % ({address})")
        scores[name] = int(score[1])
    return scores


def answers(kind, name):
    query = urllib.parse.urlencode({"name": name, "type": kind})
    answer = read_json(f"{RESOLVER}?{query}", {"Accept": "application/dns-json"})
    # (a long text comes in several quoted parts)
    texts = [record["data"].replace('" "', "").strip('"') for record in answer.get("Answer", [])]
    print(f"{kind} {name}: {' | '.join(text[:80] for text in texts) or 'none'}")
    return texts


def mail_records(resolve=answers):
    """The records that are missing or changed."""
    found = {(kind, name): resolve(kind, name) for kind, name, _ in RECORDS}
    wrong = [f"no {kind} record of {name} like {wanted}: {' | '.join(found[kind, name]) or 'none'}"
             for kind, name, wanted in RECORDS
             if not any(re.search(wanted, value) for value in found[kind, name])]
    if not any(KEY.search(value) for (_, name), values in found.items() if "._domainkey." in name for value in values):
        wrong.append("no key to sign the mails with, under any of the three names")
    return wrong


def compare(name, accepted, now):
    """What is lower than accepted, and what is higher."""
    lost, gained = [], []
    # (-1: could not be told this time, and neither could the score)
    untold = [key for key in accepted if now.get(key) == -1]
    if untold:
        print(f"::warning::{name}: could not be told this week: {', '.join(untold)}")
        untold.append("score")
    for key, floor in accepted.items():
        if key in untold:
            continue
        value = now.get(key)
        if value is None:
            lost.append(f"{name}: {key} is gone (it was {floor})")
        elif value < floor:
            lost.append(f"{name}: {key} went from {floor} down to {value}")
        elif value > floor:
            gained.append(f"{name}: {key} went from {floor} up to {value}: raise it in {ACCEPTED.name}")
    return lost, gained


def self_test():
    accepted = {"score": 7.6, "SAST": 10, "Fuzzing": 10}
    assert compare("S", accepted, dict(accepted, Other=0)) == ([], [])
    lost, gained = compare("S", accepted, {"score": 7.5, "SAST": 10})
    assert lost == ["S: score went from 7.6 down to 7.5", "S: Fuzzing is gone (it was 10)"] and not gained
    assert compare("S", accepted, dict(accepted, score=8.0))[1]
    with contextlib.redirect_stdout(io.StringIO()) as said:
        assert compare("S", accepted, {"score": 6.1, "SAST": -1, "Fuzzing": 9})[0] == ["S: Fuzzing went from 10 down to 9"]
    assert "could not be told this week: SAST" in said.getvalue()
    # (one that never could be told, as Packaging, hides nothing)
    assert compare("S", accepted, dict(accepted, score=6.1, Packaging=-1))[0] == ["S: score went from 7.6 down to 6.1"]
    good = {
        ("MX", DOMAIN): ["10 mail.protonmail.ch.", "20 mailsec.protonmail.ch."],
        ("TXT", DOMAIN): ["v=spf1 include:_spf.protonmail.ch ~all"],
        ("TXT", f"_dmarc.{DOMAIN}"): ["v=DMARC1; p=reject"],
        **{("TXT", f"{key}._domainkey.{DOMAIN}"): [f"{key}.domainkey.d.domains.proton.ch."]
           for key in ("protonmail", "protonmail2", "protonmail3")},
    }
    good["TXT", f"protonmail2._domainkey.{DOMAIN}"].append("v=DKIM1;k=rsa;p=MIIB")
    assert mail_records(lambda *key: good[key]) == []
    # One record gone, or weaker, at a time
    for key, weaker in ((("MX", DOMAIN), good["MX", DOMAIN][:1]), (("TXT", DOMAIN), ["v=spf1 ~all"]),
                        (("TXT", f"_dmarc.{DOMAIN}"), ["v=DMARC1; p=none"]),
                        (("TXT", f"protonmail3._domainkey.{DOMAIN}"), []),
                        (("TXT", f"protonmail2._domainkey.{DOMAIN}"), ["protonmail2.domainkey.d.domains.proton.ch."])):
        assert len(mail_records(lambda *asked, key=key, weaker=weaker: weaker if asked == key else good[asked])) == 1, key
    with contextlib.redirect_stdout(io.StringIO()):
        for days, wrong in ((300, 0), (RENEWED_DAYS + 1, 0), (RENEWED_DAYS - 1, 1), (-3, 1)):
            end = datetime.datetime.now(datetime.UTC) + datetime.timedelta(days=days, hours=1)
            events = [{"eventAction": "registration", "eventDate": "2026-12-04T10:00:00Z"},
                      {"eventAction": "expiration", "eventDate": end.isoformat()}]
            assert len(registration(lambda _, events=events: {"events": events})) == wrong, days
        # (the registry adds a year by itself, which the registrar can still undo)
        end = {"eventAction": "expiration", "eventDate": "2999-12-04T10:00:00Z"}
        for status, wrong in (["client transfer prohibited"], 0), (["auto renew period"], 1):
            assert len(registration(lambda _, status=status: {"status": status, "events": [end]})) == wrong, status
        # What cannot be read hides no other result
        for odd in ([], {}, {"events": None}, {"events": [{}]}, {"events": [dict(end, eventDate="2999-12-04")]}):
            try:
                registration(lambda _, odd=odd: odd)
            except NoAnswer:
                continue
            raise AssertionError(odd)
    print("check-published-state.py: self-test OK")


def main():
    accepted = json.loads(ACCEPTED.read_text(encoding="utf-8"))
    problems = []
    for name, look in (("scorecard", scorecard), ("best_practices", best_practices), ("internet_nl", internet_nl)):
        try:
            lost, gained = compare(name, accepted[name], look())
        except NoAnswer as silent:
            # (theirs to repair, and looked at again next week)
            print(f"::warning::{name} not compared: {silent}")
            continue
        problems += lost
        for line in gained:
            print(f"::notice::{line}")
    for name, look in (("registration", registration), ("mail records", mail_records)):
        try:
            problems += look()
        except NoAnswer as silent:
            print(f"::warning::{name} not compared: {silent}")
    for line in problems:
        print(f"::error::{line}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(self_test() if sys.argv[1:] == ["--self-test"] else main())
