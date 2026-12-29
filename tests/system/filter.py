#!/usr/bin/env python3
"""The web filter of a child, one site for each kind the guide says it stops
(website/guide/en/parental.txt), from a child's account and from an adult's.
Only the names are looked up: nothing is opened. In the machine, as root:
filter.py <child> <adult>, the child with the filter and the social networks
blocked, example.org on its own list."""
import json
import os
import pwd
import socket
import ssl
import struct
import sys

# Several names where the filter may miss one: all but one are stopped
STOPPED = {
    "adult content": ["pornhub.com", "xvideos.com"],
    "adult content in part": ["reddit.com"],
    "malicious sites": ["malware.wicar.org", "examplemalwaredomain.com", "internetbadguys.com"],
    "VPNs": ["nordvpn.com", "protonvpn.com", "expressvpn.com"],
    "proxies": ["croxyproxy.com", "hide.me", "kproxy.com", "proxysite.com"],
    "encrypted DNS": ["dns.google", "cloudflare-dns.com", "dns.quad9.net"],
    "social networks": ["tiktok.com", "instagram.com", "snapchat.com", "facebook.com", "x.com", "discord.com"],
    "the parents' own list": ["example.org", "www.example.org"],
}
# (a search engine, the name of its safe version)
SAFE_SEARCH = [("www.google.com", "forcesafesearch.google.com"), ("www.bing.com", "strict.bing.com"),
               ("duckduckgo.com", "safe.duckduckgo.com")]
OPEN = ["www.wikipedia.org", "sterenn-os.org", "www.nasa.gov", "example.com"]
# Servers of DNS over HTTPS and over TLS, by address
SERVERS = [("1.1.1.1", 443), ("8.8.8.8", 443), ("9.9.9.9", 443), ("1.1.1.1", 853), ("8.8.8.8", 853)]


def look_up(name):
    """The addresses of a name: those of IPv4, those of IPv6"""
    found = []
    for family in (socket.AF_INET, socket.AF_INET6):
        try:
            found.append(sorted({entry[4][0] for entry in socket.getaddrinfo(name, 443, family, socket.SOCK_STREAM)}))
        except socket.gaierror:
            found.append([])
    return found


def asks(server, port, name="pornhub.com"):
    """Whether a server gives an address of a name by an encrypted question"""
    question = struct.pack(">6H", 7, 0x0100, 1, 0, 0, 0)
    question += b"".join(bytes([len(part)]) + part.encode() for part in name.split(".")) + b"\0\0\1\0\1"
    if port == 443:
        question = (f"POST /dns-query HTTP/1.1\r\nHost: {server}\r\nAccept: application/dns-message\r\n"
                    f"Content-Type: application/dns-message\r\nContent-Length: {len(question)}\r\n"
                    "Connection: close\r\n\r\n").encode() + question
    else:
        question = struct.pack(">H", len(question)) + question
    tls = ssl.create_default_context()
    tls.minimum_version = ssl.TLSVersion.TLSv1_2
    try:
        with socket.create_connection((server, port), 10) as plain:
            with tls.wrap_socket(plain, server_hostname=server) as private:
                private.sendall(question)
                return len(private.recv(4096)) > 40
    except OSError:
        return False


def as_account(account, work):
    """What work() gives, done by a process of the account"""
    reads, writes = os.pipe()
    if not os.fork():
        entry = pwd.getpwnam(account)
        os.initgroups(account, entry.pw_gid)
        os.setgid(entry.pw_gid)
        os.setuid(entry.pw_uid)
        os.write(writes, json.dumps(work()).encode())
        os._exit(0)
    os.close(writes)
    with os.fdopen(reads) as answer:
        said = json.load(answer)
    os.wait()
    return said


def main():
    child, adult = sys.argv[1:]
    names = [name for kind in STOPPED.values() for name in kind] + OPEN + [name for pair in SAFE_SEARCH for name in pair]
    seen = {account: as_account(account, lambda: {name: look_up(name) for name in names}) for account in (child, adult)}
    problems = []
    for kind, sites in STOPPED.items():
        let, versions = [], set()
        known = [name for name in sites if any(seen[adult][name])]
        for name in known:
            got = [version for version, addresses in zip(("IPv4", "IPv6"), seen[child][name]) if addresses]
            versions |= {version for version, addresses in zip(("IPv4", "IPv6"), seen[adult][name]) if addresses}
            if got:
                let.append(f"{name} ({', '.join(got)})")
        print(f"{kind}: {len(known)} sites an adult finds, by {', '.join(sorted(versions)) or 'nothing'},"
              f" the child {', '.join(let) or 'none'}")
        if not known:
            problems.append(f"no site to try for: {kind}")
        elif let and (len(let) > 1 or len(known) == 1 or kind in ("adult content", "encrypted DNS", "social networks",
                                                                 "the parents' own list")):
            problems.append(f"{kind}, not stopped for the child: {', '.join(let)}")
    for site, safe in SAFE_SEARCH:
        got, usual = seen[child][site][0], seen[adult][site][0]
        # (its addresses change with the server that is asked)
        wanted = sorted({*seen[child][safe][0], *seen[adult][safe][0]})
        print(f"{site}: the child gets {got}, its safe version is {wanted}, an adult gets {usual}")
        if not got or not set(got) <= set(wanted):
            problems.append(f"{site} is not its safe version for the child")
        if set(usual) & set(wanted):
            problems.append(f"{site} is its safe version for the adult too")
    for name in OPEN:
        for account in (child, adult):
            if not any(seen[account][name]):
                problems.append(f"{name} does not answer {account}")
    reached = 0
    for server, port in SERVERS:
        answers = [as_account(account, lambda: asks(server, port)) for account in (child, adult)]
        print(f"encrypted DNS of {server}, port {port}: child {answers[0]}, adult {answers[1]}")
        if answers[0]:
            problems.append(f"the child reaches the encrypted DNS of {server}, port {port}")
        reached += answers[1]
    # (one may be down)
    if reached < len(SERVERS) - 1:
        problems.append(f"an adult reaches only {reached} of the {len(SERVERS)} encrypted DNS")
    for text in problems:
        print(f"::error::Web filter: {text}")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
