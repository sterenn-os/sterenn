#!/usr/bin/env python3
"""Has Mozilla sign a Firefox add-on as unlisted (no public page), with the
API of addons.mozilla.org, and writes the signed file. Mozilla checks the file
before it takes the version, and takes each version once: one sent earlier, by
a run that stopped waiting for its approval, is fetched and not sent again.

The API: https://mozilla.github.io/addons-server/topics/api/addons.html

Usage: mozilla-sign.py ID ADDON.xpi SIGNED.xpi
         ID: the add-on's id, which the file must have. The API key is in
         AMO_JWT_ISSUER and AMO_JWT_SECRET.
       mozilla-sign.py --self-test
"""
import base64
import hashlib
import hmac
import io
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
import uuid
import zipfile
from http.client import HTTPException
from pathlib import Path
from urllib.parse import urlsplit

API = "https://addons.mozilla.org/api/v5/addons/"
# Seconds between two looks, and seconds before giving up. Mozilla's checks
# take a minute, its approval sometimes more than half an hour.
CHECKS = (5, 10 * 60)
APPROVAL = (30, 40 * 60)


class Refused(Exception):
    """What to tell the person who started the run"""


def token(issuer, secret):
    """A JSON Web Token of one minute (RFC 7519, HMAC with SHA-256)"""
    def part(value):
        return base64.urlsafe_b64encode(value).rstrip(b"=")
    now = int(time.time())
    claims = {"iss": issuer, "jti": str(uuid.uuid4()), "iat": now, "exp": now + 60}
    signed = b".".join(part(json.dumps(each).encode()) for each in ({"alg": "HS256", "typ": "JWT"}, claims))
    return b".".join((signed, part(hmac.new(secret.encode(), signed, hashlib.sha256).digest()))).decode()


def form(channel, content):
    """The upload's form (multipart/form-data), and its Content-Type"""
    line = uuid.uuid4().hex
    body = (f'--{line}\r\nContent-Disposition: form-data; name="channel"\r\n\r\n{channel}\r\n'
            f'--{line}\r\nContent-Disposition: form-data; name="upload"; filename="addon.xpi"\r\n'
            "Content-Type: application/x-xpinstall\r\n\r\n").encode() + content + f"\r\n--{line}--\r\n".encode()
    return body, f"multipart/form-data; boundary={line}"


def one_line(*said):
    """What Mozilla says, on one line: a line of its own could pass for a
    command of GitHub Actions"""
    parts = [" ".join(each) if isinstance(each, list) else str(each) for each in said if each]
    return " ".join(": ".join(parts).split())


class Mozilla:
    def __init__(self, issuer, secret, api=API, checks=CHECKS, approval=APPROVAL):
        self.key, self.api = (issuer, secret), api
        self.checks, self.approval = checks, approval

    def ask(self, url, body=None, content_type="application/json"):
        """The bytes of the answer, None when there is no such thing. A read
        is tried again when Mozilla does not answer. A sending is not: the
        next run sees whether it arrived."""
        if urlsplit(url)[:2] != urlsplit(self.api)[:2]:
            raise Refused(f"Not an address of Mozilla's API: {url}")
        for left in (3, 2, 1, 0) if body is None else (0,):
            request = urllib.request.Request(url, body, {"User-Agent": "sterenn-addon-signing"})
            # A redirection does not get it
            request.add_unredirected_header("Authorization", f"JWT {token(*self.key)}")
            if body is not None:
                request.add_header("Content-Type", content_type)
            try:
                with urllib.request.urlopen(request, timeout=60) as answer:
                    return answer.read()
            except urllib.error.HTTPError as error:
                if error.code == 404 and body is None:
                    return None
                if error.code < 500 or not left:
                    said = one_line(error.read(2000).decode(errors="replace"))
                    raise Refused(f"Mozilla answered {error.code}: {said}") from None
            except (OSError, HTTPException) as error:
                if not left:
                    raise Refused(f"Mozilla did not answer: {error}") from None
            time.sleep(self.checks[0])

    def read(self, url, *body):
        """The answer's fields, None when there is no such thing"""
        answer = self.ask(url, *body)
        try:
            fields = answer and json.loads(answer)
        except ValueError:
            fields = answer
        if fields is not None and not isinstance(fields, dict):
            raise Refused(f"Not an answer of Mozilla's API: {one_line(answer[:200].decode(errors='replace'))}")
        return fields

    def wait(self, url, times, done, late):
        """Looks at an address until `done` finds what it wants there"""
        end = time.monotonic() + times[1]
        while True:
            fields = self.read(url)
            if fields is None:
                raise Refused(f"Mozilla no longer has {url}")
            if found := done(fields):
                return found
            if time.monotonic() > end:
                raise Refused(late)
            time.sleep(times[0])

    def send(self, addon, content):
        upload = self.read(self.api + "upload/", *form("unlisted", content)).get("uuid")
        if not upload:
            raise Refused("Mozilla took the file and gave it no number")

        def checked(answer):
            if not answer.get("processed"):
                return False
            for message in (answer.get("validation") or {}).get("messages") or []:
                print("Mozilla's checks:", one_line(*(message.get(key) for key in (
                    "type", "file", "line", "message", "description"))))
            if not answer.get("valid"):
                raise Refused("Mozilla's checks refused the file. Its version is not used up: correct the add-on "
                              "and run this again")
            return True
        self.wait(f"{self.api}upload/{upload}/", self.checks, checked,
                  "Mozilla has not finished its checks of the file. Its version is not used up: run this again later")
        self.ask(f"{addon}versions/", json.dumps({"upload": upload}).encode())

    def sign(self, name, content):
        with zipfile.ZipFile(io.BytesIO(content)) as xpi:
            manifest = json.loads(xpi.read("manifest.json"))
        found, version = manifest["browser_specific_settings"]["gecko"]["id"], manifest["version"]
        if found != name:
            raise Refused(f"The file is another add-on: {one_line(found)}, not {name}")
        if not re.fullmatch(r"\d{1,9}(\.\d{1,9}){0,3}", version, re.ASCII):
            raise Refused(f"Not a version of an add-on: {one_line(version)}")
        addon = f"{self.api}addon/{name}/"
        # "v" makes Mozilla read it as a version number, not a database id
        address = f"{addon}versions/v{version}/"
        if self.ask(address) is None:
            print(f"Sending version {version} of {name}")
            self.send(addon, content)
        else:
            print(f"Version {version} of {name} was sent before")

        def approved(answer):
            file = answer.get("file") or {}
            if file.get("status") == "disabled":
                raise Refused(f"Mozilla refused or disabled version {version}: raise its number to send another")
            return file.get("status") == "public" and file
        file = self.wait(address, self.approval, approved,
                         f"Mozilla has not approved version {version} yet. Run this again later: the version is then "
                         "fetched, not sent again")
        signed = self.ask(file.get("url") or "")
        if signed is None:
            raise Refused(f"Mozilla approved version {version}, but its file is not there")
        return signed


def self_test():
    """The whole exchange with a stand-in for Mozilla on this computer"""
    from contextlib import redirect_stdout
    from email import message_from_bytes
    from http.server import BaseHTTPRequestHandler, HTTPServer
    from threading import Thread
    issuer, secret = "user:12:34", "not-to-be-shown"
    version, upload = "GET /addon/a@b/versions/v1.2/", "GET /upload/u1/"
    send_file, send_version = "POST /upload/", "POST /addon/a@b/versions/"
    log, state = [], {}

    def allowed(header):
        """Whether the server takes this token: signed, short, used once"""
        head, claims, mark = header.removeprefix("JWT ").split(".")
        wanted = hmac.new(secret.encode(), f"{head}.{claims}".encode(), hashlib.sha256).digest()
        head, claims = (json.loads(base64.urlsafe_b64decode(each + "==")) for each in (head, claims))
        new = claims["jti"] not in state["tokens"]
        state["tokens"].add(claims["jti"])
        return (new and head["alg"] == "HS256" and mark == base64.urlsafe_b64encode(wanted).decode().rstrip("=")
                and claims["iss"] == issuer and claims["exp"] - claims["iat"] <= 300)

    def uploaded(kind, body):
        """Whether the form is the one the server reads"""
        parts = {part.get_param("name", header="Content-Disposition"): part
                 for part in message_from_bytes(f"Content-Type: {kind}\r\n\r\n".encode() + body).get_payload()}
        return (set(parts) == {"channel", "upload"} and parts["channel"].get_payload() == "unlisted"
                and parts["upload"].get_filename().endswith(".xpi")
                and parts["upload"].get_payload(decode=True) == state["content"])

    class Handler(BaseHTTPRequestHandler):
        def answer(self, code, value=b"", **headers):
            value = value if isinstance(value, bytes) else json.dumps(value).encode()
            self.send_response(code)
            for name, content in {"Content-Length": str(len(value)), **headers}.items():
                self.send_header(name, content)
            self.end_headers()
            self.wfile.write(value)

        def handle_any(self):
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            kind = self.headers.get("Content-Type", "")
            asked = f"{self.command} {self.path}"
            log.append(asked)
            if asked == "GET /elsewhere":
                state["leaked"] = "Authorization" in self.headers
                return self.answer(200, b"signed")
            if not allowed(self.headers["Authorization"]):
                return self.answer(401, {"detail": "wrong token"})
            if state["answers"].get(asked):
                return self.answer(*state["answers"][asked].pop(0))
            if asked == send_file:
                return self.answer(201, {"uuid": "u1"}) if uploaded(kind, body) else self.answer(400)
            if asked == upload:
                done = log.count(asked) > 1
                messages = [{"type": "warning", "message": "said by\n::error::the checks", "description": ["A", "B"]}]
                return self.answer(200, {"processed": done, "valid": done and state["valid"],
                                         "validation": {"messages": messages} if done else None})
            if asked == send_version:
                if kind != "application/json" or json.loads(body) != {"upload": "u1"}:
                    return self.answer(400)
                state["versions"] = ["unreviewed", "public"]
                return self.answer(201, {})
            if asked == "GET /file":
                return self.answer(302, Location=f"http://localhost:{server.server_port}/elsewhere")
            if asked != version or not state["versions"]:
                return self.answer(404)
            status = state["versions"][0] if len(state["versions"]) == 1 else state["versions"].pop(0)
            return self.answer(200, {"file": {"status": status, "url": f"{api}file"}})

        do_GET = do_POST = handle_any

        def log_message(self, *_):
            pass

    server = HTTPServer(("127.0.0.1", 0), Handler)
    api = f"http://127.0.0.1:{server.server_port}/"
    Thread(target=server.serve_forever, daemon=True).start()

    def run(versions, valid=True, answers=None, approval=(0, 5), key=secret, number="1.2", name="a@b"):
        """What comes out, and what the run's log shows"""
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w") as xpi:
            xpi.writestr("manifest.json", json.dumps({
                "version": number, "browser_specific_settings": {"gecko": {"id": name}}}))
        log.clear()
        state.update(versions=versions, valid=valid, answers=answers or {}, content=out.getvalue(), leaked=None,
                     tokens=set())
        with redirect_stdout(io.StringIO()) as shown:
            try:
                result = Mozilla(issuer, key, api, (0, 5), approval).sign("a@b", out.getvalue())
            except Refused as error:
                result = str(error)
        for private in (key, issuer, "JWT", "eyJ"):
            assert private not in f"{shown.getvalue()}{result}", "the key or a token is shown"
        return result, shown.getvalue()

    def posted():
        return [asked for asked in log if asked.startswith("POST")]

    result, shown = run([])
    assert result == b"signed" and posted() == [send_file, send_version] and state["leaked"] is False
    assert "Mozilla's checks: warning: said by ::error::the checks: A B\n" in shown
    # Sent by an earlier run: fetched, also after a wait or a server that fails
    assert run(["public"], answers={version: [(503,), (502,)]})[0] == b"signed" and not posted()
    assert run(["unreviewed", "unreviewed", "public"])[0] == b"signed" and not posted()
    assert "Run this again later" in run(["unreviewed"], approval=(0, -1))[0]
    assert "answered 503" in run(["public"], answers={version: [(503,)] * 4})[0]
    # Refused, by the checks (nothing is used up) or by the review
    assert "checks refused the file" in run([], valid=False)[0] and posted() == [send_file]
    assert "refused or disabled version 1.2" in run(["disabled"])[0]
    # Nothing is sent twice, whatever fails
    assert "answered 503" in run([], answers={send_file: [(503,)]})[0] and posted() == [send_file]
    assert "answered 503" in run([], answers={send_version: [(503,)]})[0] and posted() == [send_file, send_version]
    # A key that Mozilla refuses, asked once
    assert "answered 401" in run([], key="another-secret")[0] and log == [version]
    # Another add-on, a version that is none: nothing is asked
    assert "another add-on" in run([], name="x/../../a")[0] and not log
    assert "Not a version" in run([], number="1.2/..")[0] and not log
    # Answers that are not those of the API
    assert "Not an answer" in run([], answers={send_file: [(200, b"<html>")]})[0]
    assert "gave it no number" in run([], answers={send_file: [(200, {})]})[0]
    assert "no longer has" in run([], answers={upload: [(404,)]})[0] and posted() == [send_file]
    elsewhere = {"file": {"status": "public", "url": "http://localhost/file"}}
    assert "Not an address" in run(["public"], answers={version: [(200, elsewhere)] * 2})[0]
    server.shutdown()
    print("mozilla-sign.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    # The log follows the run, which can wait for long
    sys.stdout.reconfigure(line_buffering=True)
    name, addon, output = sys.argv[1:]
    key = [os.environ.get(each, "") for each in ("AMO_JWT_ISSUER", "AMO_JWT_SECRET")]
    if not all(key):
        sys.exit("::error::The secrets AMO_JWT_ISSUER and AMO_JWT_SECRET are missing (environment mozilla)")
    try:
        signed = Mozilla(*key).sign(name, Path(addon).read_bytes())
    except Refused as error:
        sys.exit(f"::error::{error}")
    Path(output).write_bytes(signed)
    print(f"Signed: {output}")


if __name__ == "__main__":
    main()
