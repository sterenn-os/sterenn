#!/usr/bin/env python3
"""The sites that a virtual machine contacted, against the Privacy page.

Usage: network.py <capture of the machine's network>  (QEMU's filter-dump)
       network.py --self-test

Reads the names that the machine asked for and the addresses that it opened a
connection to. tests/system/network.toml says which line of the Privacy page
tells of each name. An address that no name led to is told apart.
"""
import fnmatch
import ipaddress
import re
import struct
import sys
import tempfile
import time
import tomllib
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
LIST = HERE / "network.toml"
PAGE = HERE.parents[1] / "website/guide/en/privacy.txt"
SITES = HERE.parents[1] / "build_files/first_steps/src/parental_sites.rs"
# QEMU's own network: the host, its name server, and the machine's addresses
QEMU = [ipaddress.ip_network(net) for net in ("10.0.2.0/24", "fec0::/64")]
TCP, UDP, A, CNAME, AAAA = 6, 17, 1, 5, 28
# The network gives the machine its address (DHCP)
DHCP = (67, 68)


def packets(capture):
    """The network packets of a capture file, with their time"""
    with open(capture, "rb") as file:
        magic, *_ = struct.unpack("<IHHiIII", file.read(24))
        if magic != 0xA1B2C3D4:
            sys.exit(f"{capture} is not a capture")
        while len(head := file.read(16)) == 16:
            seconds, _, size, _ = struct.unpack("<IIII", head)
            data = file.read(size)
            if len(data) > 34:
                yield seconds, data


def opened(frame):
    """Protocol, source, target, ports, flags of TCP and content of a packet"""
    kind = struct.unpack("!H", frame[12:14])[0]
    if kind == 0x0800:
        start = 14 + (frame[14] & 15) * 4
        proto, source, target = frame[23], frame[26:30], frame[30:34]
    elif kind == 0x86DD and len(frame) > 54:
        start, proto, source, target = 54, frame[20], frame[22:38], frame[38:54]
    else:
        return None
    if proto not in (TCP, UDP) or len(frame) < start + 14:
        return None
    ports = struct.unpack("!HH", frame[start:start + 4])
    body = frame[start + 8:] if proto == UDP else b""
    return proto, ipaddress.ip_address(source), ipaddress.ip_address(target), ports, frame[start + 13], body


def name_at(message, at):
    """A name of a DNS message, and where it ends"""
    labels, end = [], None
    for _ in range(64):
        size = message[at]
        if size == 0:
            return ".".join(labels).lower(), end or at + 1
        if size >= 192:
            end = end or at + 2
            at = struct.unpack("!H", message[at:at + 2])[0] & 0x3FFF
        else:
            labels.append(message[at + 1:at + 1 + size].decode("ascii", "replace"))
            at += 1 + size
    raise IndexError(at)


def answered(message):
    """The name that a DNS message is about, the addresses it gives, and the
    other names that this one stands for"""
    questions, answers = struct.unpack("!HH", message[4:8])
    if questions != 1:
        return None, [], []
    asked, at = name_at(message, 12)
    at += 4
    found, others = [], []
    for _ in range(answers):
        _, at = name_at(message, at)
        kind, _, _, size = struct.unpack("!HHIH", message[at:at + 10])
        at += 10
        if (kind, size) in ((A, 4), (AAAA, 16)):
            found.append(ipaddress.ip_address(message[at:at + size]))
        elif kind == CNAME:
            others.append(name_at(message, at)[0])
        at += size
    return asked, found, others


def contacted(capture):
    """The names asked for with their count, the connections to an address
    that no name led to, and when each came first. A name that another one
    stands for (a site's host) is left out: the site is told"""
    names, known, others, first, hosts = Counter(), set(), Counter(), {}, set()
    for seconds, frame in packets(capture):
        packet = opened(frame)
        if not packet:
            continue
        proto, source, target, (from_port, port), flags, body = packet
        if proto == UDP and 53 in (from_port, port):
            try:
                asked, found, stands_for = answered(body)
            except (IndexError, struct.error):
                continue
            if asked and port == 53:
                names[asked] += 1
                first.setdefault(asked, seconds)
            known.update(found)
            hosts.update(stands_for)
        # A connection that the machine opens: the first packet of TCP, any of UDP
        elif any(source in net for net in QEMU) or source.is_link_local or source.is_unspecified:
            if any(target in net for net in QEMU) or proto == TCP and flags & 0x12 != 2 or port in DHCP:
                continue
            others[f"{target} port {port}", target] += 1
            first.setdefault(f"{target} port {port}", seconds)
    for name in hosts:
        names.pop(name, None)
    return names, Counter({name: count for (name, target), count in others.items() if target not in known}), first


def compare(names, others, first, told, page):
    """What the page does not tell, and lines of the list that lead nowhere"""
    problems = [f"no line of the page starts with: {line}" for line in dict.fromkeys(told.values())
                if f"- **{line}" not in page]
    for name, count in sorted((names + others).items()):
        lines = [line for pattern, line in told.items() if fnmatch.fnmatch(name, pattern)]
        at = time.strftime("%T", time.gmtime(first.get(name, 0)))
        print(f"{at} {count:4} {name}: {lines[0] if lines else 'NOT TOLD'}")
        if not lines:
            problems.append(f"not on the page: {name}")
    return problems


def told_to_a_child(contacts, sites):
    """The names that the browser and the mail app look up on their own, and
    that a child who only opens the sites allowed would be told of. www.google.com is left out: a child also opens it on
    purpose, so the app tells of it"""
    quiet = [name for found in re.findall(r"const (?:TECHNICAL|BACKGROUND): &\[&str\] = &\[(.*?)\n\];", sites, re.S)
             for name in re.findall(r'^    "(.*)",$', found, re.M)]
    own = [name.removeprefix("*.") for name, line in contacts.items() if line in ("Firefox", "Thunderbird", "uBlock Origin")]
    assert quiet and own
    return [name for name in own if name != "www.google.com" and not any(f".{name}".endswith(f".{other}") for other in quiet)]


def self_test():
    contacts, sites = tomllib.loads(LIST.read_text(encoding="utf-8"))["contacts"], SITES.read_text(encoding="utf-8")
    assert told_to_a_child(contacts, sites) == []
    assert told_to_a_child(contacts, sites.replace('    "openh264.org",\n', "")) == ["ciscobinary.openh264.org"]
    question = b"\0\1\1\0\0\1\0\0\0\0\0\0\3www\7example\0\0\1\0\1"
    assert answered(question) == ("www.example", [], [])
    answer = b"\0\1\1\0\0\1\0\2\0\0\0\0\3www\7example\0\0\1\0\1" \
        b"\xc0\x0c\0\5\0\1\0\0\0\x09\0\6\3cdn\xc0\x10" b"\xc0\x29\0\1\0\1\0\0\0\x09\0\4\xc0\0\2\7"
    assert answered(answer) == ("www.example", [ipaddress.ip_address("192.0.2.7")], ["cdn.example"])
    host = question.replace(b"\3www", b"\3cdn")
    computer, server = bytes([10, 0, 2, 15]), bytes([10, 0, 2, 3])

    def packet(proto, source, target, ports, rest):
        frame = bytes(12) + b"\x08\0" + b"\x45" + bytes(8) + bytes([proto]) + bytes(2) + source + target \
            + struct.pack("!HH", *ports) + rest
        return struct.pack("<IIII", 60, 0, len(frame), len(frame)) + frame

    opens = bytes(9) + b"\2" + bytes(6)
    with tempfile.NamedTemporaryFile() as file:
        file.write(struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 1600, 1)
                   + packet(UDP, computer, server, (4000, 53), bytes(4) + question)
                   + packet(UDP, server, computer, (53, 4000), bytes(4) + answer)
                   + packet(UDP, computer, server, (4000, 53), bytes(4) + host)
                   + packet(TCP, computer, b"\xc0\0\2\7", (4001, 443), opens)
                   + packet(TCP, computer, b"\xc0\0\2\x08", (4002, 443), opens))
        file.flush()
        assert contacted(file.name) == (Counter({"www.example": 1}), Counter({"192.0.2.8 port 443": 1}),
                                        {"www.example": 60, "cdn.example": 60, "192.0.2.7 port 443": 60, "192.0.2.8 port 443": 60})
    told, page = {"*.example": "Updates"}, "- **Updates**, once a day"
    assert compare(Counter({"www.example": 1}), Counter(), {}, told, page) == []
    assert compare(Counter({"www.other": 1}), Counter({"192.0.2.7 port 80": 1}), {}, told, page) \
        == ["not on the page: 192.0.2.7 port 80", "not on the page: www.other"]
    assert compare(Counter(), Counter(), {}, told, "") == ["no line of the page starts with: Updates"]
    print("network.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    told = tomllib.loads(LIST.read_text(encoding="utf-8"))["contacts"]
    problems = compare(*contacted(sys.argv[1]), told, PAGE.read_text(encoding="utf-8"))
    print("\n".join(problems) or "The Privacy page tells of every site")
    return sys.exit(bool(problems))


if __name__ == "__main__":
    main()
