#!/usr/bin/python3 -I
"""Chrome (Flatpak) keeps a cookie encrypted with the key it has in the
session's password store: set one, or read it back after a restart.

Usage: vm-chrome-cookie.py set VALUE | get
"""
import base64
import json
import os
import socket
import struct
import subprocess
import sys
import time
import urllib.request

APP = "com.google.Chrome"
PORT = 9333
profile = os.path.expanduser(f"~/.var/app/{APP}/config/rehearsal")
chrome = subprocess.Popen(
    ["flatpak", "run", APP, f"--user-data-dir={profile}", f"--remote-debugging-port={PORT}",
     "--remote-allow-origins=*", "--no-first-run", "--no-default-browser-check", "about:blank"],
    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=open("/tmp/chrome.log", "ab"))
for _ in range(90):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json/version", timeout=2) as answer:
            url = json.load(answer)["webSocketDebuggerUrl"]
        break
    except OSError:
        time.sleep(1)
else:
    sys.exit("Chrome did not answer")
wire = socket.create_connection(("127.0.0.1", PORT), timeout=60)
wire.sendall((f"GET /{url.split('/', 3)[3]} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nUpgrade: websocket\r\n"
              f"Connection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\n"
              "Sec-WebSocket-Version: 13\r\n\r\n").encode())
stream = wire.makefile("rb")
while stream.readline().strip():
    pass


def call(number, method, params):
    data = json.dumps({"id": number, "method": method, "params": params}).encode()
    mask = os.urandom(4)
    size = struct.pack(">BH", 0xFE, len(data)) if len(data) > 125 else bytes([0x80 | len(data)])
    wire.sendall(b"\x81" + size + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))
    while True:
        length = stream.read(2)[1]
        if length == 126:
            length = struct.unpack(">H", stream.read(2))[0]
        elif length == 127:
            length = struct.unpack(">Q", stream.read(8))[0]
        answer = json.loads(stream.read(length))
        if answer.get("id") == number:
            return answer.get("result", answer)


if sys.argv[1] == "set":
    print("set", call(1, "Storage.setCookies", {"cookies": [{
        "name": "signed-in", "value": sys.argv[2], "domain": "example.com", "path": "/",
        "secure": True, "httpOnly": True, "expires": time.time() + 86400 * 300}]}))
    time.sleep(3)
print("cookie", [c["value"] for c in call(2, "Storage.getCookies", {})["cookies"]
                 if c["name"] == "signed-in"])
call(3, "Browser.close", {})
chrome.wait(60)
time.sleep(2)
