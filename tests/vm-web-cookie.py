#!/usr/bin/python3 -I
"""A site on this computer that says which cookie the browser sends, and
gives it one when it has none: whether a browser kept its profile.

Usage: vm-web-cookie.py VALUE COMMAND...   (the browser, with the address added)
Prints "browser sent X", or "browser sent nothing".
"""
import http.server
import subprocess
import sys
import threading
import time

sent = []


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
            sent.append(self.headers.get("Cookie", "nothing"))
        self.send_response(200)
        if "Cookie" not in self.headers:
            self.send_header("Set-Cookie", f"rehearsal={sys.argv[1]}; Max-Age=8640000; Path=/; SameSite=Lax")
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<title>Rehearsal</title><h1>Rehearsal</h1>")

    def log_message(self, *_):
        pass


site = http.server.ThreadingHTTPServer(("127.0.0.1", 8765), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
with open("/tmp/browser.log", "ab") as log:
    subprocess.Popen(sys.argv[2:] + ["http://127.0.0.1:8765/"], stdin=subprocess.DEVNULL, stdout=log, stderr=log)
for _ in range(90):
    if sent:
        break
    time.sleep(1)
print("browser sent", sent[0].removeprefix("rehearsal=") if sent else "no request", flush=True)
# (its cookies are written a little later)
time.sleep(35)
