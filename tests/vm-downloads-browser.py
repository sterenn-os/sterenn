#!/usr/bin/env python3
"""Downloads in Firefox, as a person meets them. Runs in the test virtual
machine as the test user, once Firefox (Flatpak) ran once: Firefox starts
headless on a profile of its own with the Sterenn Download Manager
extension (the signed one its policies install, removable as the theme and
uBlock, or one packed from the sources for the session), and downloads from
a web server of the machine: a small file (its line shows: the relay reached
the engine from Firefox's sandbox), a file cut on the way (the extension
resumes it), a large file under the minimum size chosen (it stays in
Firefox), a large file (the engine takes it over, whole and once) and one
from a private window, let in (it shows, then leaves no trace). The button
counts the large file and opens one Downloads window. Prints "all arrived",
else what went wrong.

Usage: vm-downloads-browser.py EXTENSION.xpi|installed [FIREFOX COMMAND...]
       (installed: the policies' own, Firefox's Flatpak by default)
"""
import base64
import http.server
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

FIREFOX = "org.mozilla.firefox"
HOST = "io.github.sterenn_os.downloads"
EXTENSION = "downloads@sterenn-os.github.io"
# Installed with it by the policies, removable as it is (uBlock comes from
# Mozilla's site: checked when it is there)
THEME = "firefox-theme@sterenn-os.github.io"
UBLOCK = "uBlock0@raymondhill.net"
# The button's id in Firefox's toolbar (its makeWidgetId)
BUTTON = re.sub(r"[^a-z0-9_-]", "_", EXTENSION.lower()) + "-browser-action"
# Inside it, the part that is clicked and carries the count
PRESSED = ".unified-extensions-item-action-button"
WINDOW = "/usr/libexec/sterenn-downloads"
MIB = 2**20
# Every file repeats this block: quick to serve and to compare
BLOCK = os.urandom(MIB)
SMALL = "sterenn-browser-small.dat"
AGAIN = "sterenn-browser-again.dat"
KEPT = "sterenn-browser-kept.iso"
LARGE = "sterenn-browser-large.iso"
PRIVATE = "sterenn-browser-private.dat"
SIZES = {SMALL: MIB, AGAIN: 20 * MIB, KEPT: 150 * MIB, LARGE: 150 * MIB, PRIVATE: 20 * MIB}
# The server's paths: anything else is not found
PATHS = {"/" + name: name for name in SIZES}
# Bytes a second on each connection: Firefox slower than the engine, so
# that the large file is handed over well before Firefox would finish it
BROWSER_PACE = 3 * MIB
ENGINE_PACE = 10 * MIB
# Firefox's first try of AGAIN stops there
CUT_AT = 5 * MIB
ETAG = '"sterenn-check"'
MODIFIED = "Tue, 15 Dec 2026 12:00:00 GMT"
MARIONETTE = 2828
PREFS = {
    "marionette.port": MARIONETTE,
    # The extension's and native messaging's errors go to the log
    "devtools.console.stdout.chrome": True,
    "browser.download.useDownloadDir": True,
    "browser.download.always_ask_before_handling_new_types": False,
}
PROXY_PREF = "widget.use-xdg-desktop-portal.native-messaging-proxy"

own = os.path.join(os.path.expanduser("~"), ".var/app", FIREFOX)
app = os.path.join(os.environ["XDG_RUNTIME_DIR"], "sterenn-downloads", "app.sock")
cut = threading.Event()


class Failed(Exception):
    pass


class Site(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_HEAD(self):
        self.answer(False)

    def do_GET(self):
        self.answer(True)

    def answer(self, body):
        name = PATHS.get(self.path)
        if name is None:
            self.send_error(404)
            return
        size = SIZES[name]
        engine = self.headers.get("User-Agent", "").startswith("SterennDownloads/")
        start, end = 0, size
        asked = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", "").strip())
        if asked and int(asked[1]) < size:
            start = int(asked[1])
            end = min(int(asked[2]) + 1, size) if asked[2] else size
            self.send_response(206)
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, end - 1, size))
        else:
            self.send_response(200)
        self.send_header("Content-Length", str(end - start))
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Disposition", 'attachment; filename="%s"' % name)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", ETAG)
        self.send_header("Last-Modified", MODIFIED)
        self.end_headers()
        if not body:
            return
        stop = end
        if name == AGAIN and not engine and not asked and not cut.is_set():
            cut.set()
            stop = CUT_AT
        pace = ENGINE_PACE if engine else BROWSER_PACE
        began = time.monotonic()
        at = start
        try:
            while at < stop:
                offset = at % MIB
                piece = BLOCK[offset : offset + min(MIB - offset, stop - at, 64 * 1024)]
                self.wfile.write(piece)
                at += len(piece)
                ahead = (at - start) / pace - (time.monotonic() - began)
                if ahead > 0:
                    time.sleep(ahead)
            self.wfile.flush()
            if stop < end:
                self.close_connection = True
                self.connection.shutdown(socket.SHUT_RDWR)
        except OSError:
            # Firefox let go of it, or it was the engine's first look
            self.close_connection = True


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, *args):
        pass


class Marionette:
    """Firefox's remote control protocol: length:JSON messages on TCP"""

    def __init__(self, firefox, seconds):
        deadline = time.time() + seconds
        while True:
            if firefox.poll() is not None:
                raise Failed("Firefox stopped as it started")
            try:
                self.socket = socket.create_connection(("127.0.0.1", MARIONETTE), timeout=5)
                break
            except OSError:
                if time.time() > deadline:
                    raise Failed("Firefox's remote control did not answer")
                time.sleep(1)
        self.socket.settimeout(60)
        self.file = self.socket.makefile("rb")
        self.number = 0
        self.read()

    def read(self):
        length = b""
        try:
            while not length.endswith(b":"):
                byte = self.file.read(1)
                if not byte:
                    raise Failed("Firefox's remote control closed")
                length += byte
            return json.loads(self.file.read(int(length[:-1])))
        except TimeoutError:
            raise Failed("Firefox's remote control did not answer in time")

    def ask(self, command, **params):
        self.number += 1
        body = json.dumps([0, self.number, command, params]).encode()
        self.socket.sendall(b"%d:%s" % (len(body), body))
        while True:
            kind, number, error, result = self.read()
            if kind == 1 and number == self.number:
                if error:
                    raise Failed("%s: %s" % (command, error.get("message") or error))
                return result

    def setting(self, name):
        """A number setting of Firefox, for the error messages"""
        try:
            self.ask("Marionette:SetContext", value="chrome")
            value = self.ask(
                "WebDriver:ExecuteScript",
                script="return Services.prefs.getIntPref(arguments[0], -1)",
                args=[name],
            )
            self.ask("Marionette:SetContext", value="content")
            return value.get("value")
        except (Failed, OSError) as error:
            return "unknown (%s)" % error

    def chrome(self, script, *args):
        self.ask("Marionette:SetContext", value="chrome")
        try:
            return self.ask("WebDriver:ExecuteScript", script=script, args=list(args)).get("value")
        finally:
            self.ask("Marionette:SetContext", value="content")

    def button(self):
        """The extension's button: its toolbar, its count, whether it is on"""
        return self.chrome(
            """const place = window.CustomizableUI.getPlacementOfWidget(arguments[0]);
            const node = document.getElementById(arguments[0])?.querySelector(arguments[1]);
            return {area: place ? place.area : null, badge: node ? node.getAttribute("badge") || "" : null,
                    off: node ? node.hasAttribute("disabled") : null};""",
            BUTTON,
            PRESSED,
        )

    def press(self):
        self.chrome("document.getElementById(arguments[0]).querySelector(arguments[1]).doCommand()", BUTTON, PRESSED)

    def removable(self, addon):
        """Whether the person may remove the add-on. None if Firefox lacks it"""
        return self.addon(
            "addon => addon ? Boolean(addon.permissions & AddonManager.PERM_CAN_UNINSTALL) : null", addon
        )

    def allow_private(self, addon):
        """As a person does on the add-on's page: allowed in private windows"""
        return self.addon(
            """async addon => {
                const { ExtensionPermissions } = ChromeUtils.importESModule(
                    "resource://gre/modules/ExtensionPermissions.sys.mjs");
                await ExtensionPermissions.add(addon.id, {
                    permissions: ["internal:privateBrowsingAllowed"], origins: []});
                await addon.reload();
                return true;
            }""",
            addon,
        )

    def addon(self, then, addon):
        """then(the add-on, or null), in Firefox's own code"""
        script = """const [id, resolve] = arguments;
            const { AddonManager } = ChromeUtils.importESModule("resource://gre/modules/AddonManager.sys.mjs");
            AddonManager.getAddonByID(id).then(%s).then(resolve, error => resolve(String(error)));"""
        self.ask("Marionette:SetContext", value="chrome")
        try:
            return self.ask("WebDriver:ExecuteAsyncScript", script=script % then, args=[addon]).get("value")
        finally:
            self.ask("Marionette:SetContext", value="content")

    def active(self, addon):
        """Whether Firefox has the add-on, turned on"""
        self.ask("Marionette:SetContext", value="chrome")
        try:
            return self.ask(
                "WebDriver:ExecuteAsyncScript",
                script="""const [id, resolve] = arguments;
                    const { AddonManager } = ChromeUtils.importESModule(
                        "resource://gre/modules/AddonManager.sys.mjs");
                    AddonManager.getAddonByID(id).then(
                        addon => resolve(Boolean(addon && addon.isActive)), () => resolve(false));""",
                args=[addon],
            ).get("value")
        finally:
            self.ask("Marionette:SetContext", value="content")


def ask(request):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(30)
        s.connect(app)
        s.sendall((json.dumps(request) + "\n").encode())
        return json.loads(s.makefile().readline() or "{}")


def snapshot():
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(30)
        s.connect(app)
        s.sendall(b'{"do": "watch"}\n')
        return json.loads(s.makefile().readline() or "{}")


def watch(found, seconds, what):
    """found(snapshot) once it says something, else Failed(what)"""
    deadline = time.time() + seconds
    last = {}
    while time.time() < deadline:
        try:
            with socket.socket(socket.AF_UNIX) as s:
                s.settimeout(3)
                s.connect(app)
                s.sendall(b'{"do": "watch"}\n')
                for line in s.makefile():
                    last = json.loads(line)
                    result = found(last)
                    if result:
                        return result
                    if time.time() > deadline:
                        break
        except (OSError, ValueError):
            time.sleep(0.5)
    lines = [
        (item.get("name"), item.get("state"), item.get("browser", ""), item.get("mirror", False))
        for item in last.get("items", [])
    ]
    raise Failed("%s. The list: %s. Browsers: %s" % (what, lines, last.get("browsers")))


def done(name, mirror):
    """The line of name once done: Firefox's own (mirror), or the engine's"""

    def found(snapshot):
        for item in snapshot.get("items", []):
            if item.get("name") == name and bool(item.get("mirror")) == mirror:
                if item.get("browser") != FIREFOX:
                    raise Failed("%s: its line does not say it came from Firefox: %s" % (name, item))
                if item.get("state") == "done":
                    return item
        return None

    return found


def whole(item, size):
    """Problems of the file of a done line, if any"""
    path = os.path.join(item["folder"], item["name"])
    try:
        if os.path.getsize(path) != size:
            return "%s: %d bytes, not %d" % (path, os.path.getsize(path), size)
        with open(path, "rb") as f:
            while piece := f.read(MIB):
                if piece != BLOCK[: len(piece)]:
                    return "%s: not the server's bytes" % path
        if os.stat(path).st_mode & 0o111:
            return "%s: runnable" % path
    except OSError as error:
        return "%s: %s" % (path, error)
    return None


def ready():
    """What is missing for Firefox to reach the engine, if anything"""
    relay = os.path.join(own, "data/sterenn-downloads/sterenn-downloads-relay")
    cards = [
        os.path.join(own, folder, "native-messaging-hosts", HOST + ".json")
        for folder in (".mozilla", "config/mozilla")
    ]
    socket_path = os.path.join(os.environ["XDG_RUNTIME_DIR"], "app", FIREFOX, "sterenn-downloads.sock")
    if not os.access(relay, os.X_OK):
        return "no relay in Firefox's folder (%s)" % relay
    for card in cards:
        try:
            with open(card) as f:
                if json.load(f).get("path") != relay:
                    return "%s does not name the relay" % card
        except (OSError, ValueError) as error:
            return "no card for the relay: %s" % error
    if not os.path.exists(socket_path):
        return "no socket for Firefox at %s" % socket_path
    if not os.path.exists(app):
        return "no socket for the engine at %s" % app
    return None


def windows():
    """The Downloads windows of this account"""
    found = subprocess.run(["pgrep", "-u", str(os.getuid()), "-f", "^%s$" % WINDOW], capture_output=True, text=True)
    return [int(pid) for pid in found.stdout.split()]


def counted(marionette, badge, seconds, what):
    """Waits for the button to show badge, else Failed(what)"""
    deadline = time.time() + seconds
    shown = None
    while time.time() < deadline:
        shown = marionette.button()
        if shown and shown.get("badge") == badge:
            return
        time.sleep(0.3)
    raise Failed("%s: the button shows %s" % (what, shown))


def opens(marionette):
    """The button opens the window, and only one however often it is pressed"""
    # One left open by the checks before
    for pid in windows():
        os.kill(pid, signal.SIGTERM)
    time.sleep(2)
    marionette.press()
    deadline = time.time() + 30
    while not windows():
        if time.time() > deadline:
            raise Failed("the button did not open the Downloads window")
        time.sleep(0.5)
    time.sleep(3)
    marionette.press()
    time.sleep(5)
    opened = windows()
    for pid in opened:
        os.kill(pid, signal.SIGTERM)
    if len(opened) != 1:
        raise Failed("pressed twice, the button opened %d Downloads windows" % len(opened))


def check(extension, command, port, log):
    packed = None
    if extension != "installed":
        with open(extension, "rb") as f:
            packed = base64.b64encode(f.read()).decode()
    profile = os.path.join(own, "sterenn-test-profile")
    shutil.rmtree(profile, ignore_errors=True)
    os.makedirs(profile)
    with open(os.path.join(profile, "user.js"), "w") as f:
        for key, value in PREFS.items():
            f.write("user_pref(%s, %s);\n" % (json.dumps(key), json.dumps(value)))
    firefox = subprocess.Popen(
        command + ["--headless", "--marionette", "--no-remote", "--profile", profile],
        env=dict(os.environ, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS="1"),
        stdin=subprocess.DEVNULL,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    marionette = None
    try:
        marionette = Marionette(firefox, 120)
        marionette.ask("WebDriver:NewSession", capabilities={"alwaysMatch": {"pageLoadStrategy": "none"}})
        proxy = marionette.setting(PROXY_PREF)
        if packed:
            marionette.ask("Addon:Install", addon=packed, temporary=True)
        else:
            # The policies install it a little after Firefox starts
            deadline = time.time() + 60
            while not marionette.active(EXTENSION):
                if time.time() > deadline:
                    raise Failed("Firefox's policies did not install the extension")
                time.sleep(2)
            # Installed once, then the person's: removable
            for addon in (EXTENSION, THEME, UBLOCK):
                removable = marionette.removable(addon)
                while removable is None and addon == THEME and time.time() < deadline + 30:
                    time.sleep(2)
                    removable = marionette.removable(addon)
                if removable is not True and (removable is not None or addon != UBLOCK):
                    raise Failed("%s: the person cannot remove it (%s)" % (addon, removable))

        def visit(name):
            # From the page: a navigation that ends as a download never
            # finishes for the remote control
            marionette.ask(
                "WebDriver:ExecuteScript",
                script="location.href = arguments[0]",
                args=["http://127.0.0.1:%d/%s" % (port, name)],
            )

        # Firefox keeps a small file: its line comes through the relay
        visit(SMALL)
        item = watch(
            done(SMALL, True),
            60,
            "The small file's line did not come from Firefox (%s: %s)" % (PROXY_PREF, proxy),
        )
        problem = whole(item, SIZES[SMALL])
        if problem:
            raise Failed(problem)
        # Cut on the way: the extension resumes it
        visit(AGAIN)
        item = watch(done(AGAIN, True), 120, "The file cut on the way did not arrive")
        problem = whole(item, SIZES[AGAIN]) or (None if cut.is_set() else "the file was not cut")
        if problem:
            raise Failed(problem)
        # The button: in the toolbar, on, no count once those arrived
        shown = marionette.button()
        if shown.get("area") != "nav-bar" or shown.get("off"):
            raise Failed("the extension's button is not on in the toolbar: %s" % shown)
        counted(marionette, "", 15, "Nothing downloads")
        stays(visit)
        # Large: the engine takes it over, and the button counts it
        visit(LARGE)
        counted(marionette, "1", 60, "The engine downloads the large file")
        item = watch(done(LARGE, False), 180, "The large file did not arrive through the engine")
        counted(marionette, "", 15, "The large file arrived")
        problem = whole(item, SIZES[LARGE])
        if problem:
            raise Failed(problem)
        copies = sorted(name for name in os.listdir(item["folder"]) if name.startswith(LARGE.split(".")[0]))
        if copies != [LARGE]:
            raise Failed("the large file left more than itself in %s: %s" % (item["folder"], copies))
        state = snapshot()
        if any(line.get("name") == LARGE and line.get("mirror") for line in state.get("items", [])):
            raise Failed("Firefox's own line of the large file stayed in the list")
        if not browsers(state).get(FIREFOX, {}).get("connected"):
            raise Failed("Settings would not say Firefox is connected: %s" % state.get("browsers"))
        opens(marionette)
        private_window(marionette, visit)
    finally:
        if marionette:
            try:
                marionette.ask("Marionette:Quit", flags=["eForceQuit"])
            except (Failed, OSError, ValueError):
                pass
        try:
            firefox.wait(timeout=20)
        except subprocess.TimeoutExpired:
            if command[0] == "flatpak":
                subprocess.run(["flatpak", "kill", FIREFOX], check=False)
            os.killpg(firefox.pid, signal.SIGKILL)
            firefox.wait()
        shutil.rmtree(profile, ignore_errors=True)


def browsers(snapshot):
    return {browser.get("id"): browser for browser in snapshot.get("browsers", [])}


def stays(visit):
    """A large file under the minimum size chosen: Firefox downloads it"""

    def line(state):
        return next((item for item in state.get("items", []) if item.get("name") == KEPT), None)

    def under_way(state):
        item = line(state)
        return item if item and item.get("got", 0) > 2 * BROWSER_PACE else None

    ask({"do": "set", "minimum": 500_000_000})
    try:
        visit(KEPT)
        item = watch(under_way, 60, "The file under the minimum size does not download")
        if item.get("mirror") is not True:
            raise Failed("the engine took a file under the minimum size: %s" % item)
        ask({"do": "stop", "id": item["id"]})
        watch(lambda state: not line(state), 30, "The file under the minimum size did not stop")
    finally:
        ask({"do": "set", "minimum": 100_000_000})


def private_window(marionette, visit):
    """With "Private windows too" on and the extension allowed there: a
    private window's download shows, marked private, then leaves no line, no
    saved trace and no part file"""
    ask({"do": "set", "private": True})
    main = marionette.ask("WebDriver:GetWindowHandle").get("value")
    try:
        allowed = marionette.allow_private(EXTENSION)
        if allowed is not True:
            raise Failed("could not allow the extension in private windows: %s" % allowed)
        watch(lambda state: browsers(state).get(FIREFOX, {}).get("private"), 60, "Allowed in private windows")
        window = marionette.ask("WebDriver:NewWindow", type="window", private=True).get("handle")
        marionette.ask("WebDriver:SwitchToWindow", handle=window)
        visit(PRIVATE)

        def shown(state):
            return next((item for item in state.get("items", []) if item.get("name") == PRIVATE), None)

        item = watch(shown, 60, "The private window's download did not show")
        if item.get("private") is not True:
            raise Failed("the private window's line is not marked private: %s" % item)
        watch(lambda state: not shown(state), 60, "The private window's line stayed once ended")
        marionette.ask("WebDriver:CloseWindow")
    finally:
        marionette.ask("WebDriver:SwitchToWindow", handle=main)
        ask({"do": "set", "private": False})
    problem = whole(item, SIZES[PRIVATE])
    state = os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state")
    try:
        with open(os.path.join(state, "sterenn-downloads", "list.json")) as f:
            if PRIVATE in f.read():
                problem = problem or "the saved list keeps the private window's download"
    except OSError:
        pass
    parts = [name for name in os.listdir(item["folder"]) if name.startswith(".sterenn-private-")]
    try:
        os.remove(os.path.join(item["folder"], PRIVATE))
    except OSError:
        pass
    if problem or parts:
        raise Failed(problem or "part files left: %s" % parts)


def tidy():
    """The test's files and lines go"""
    try:
        for item in snapshot().get("items", []):
            if item.get("name", "").startswith("sterenn-browser-"):
                ask({"do": "forget", "id": item["id"]})
                folder = item.get("folder") or ""
                for name in os.listdir(folder) if os.path.isdir(folder) else []:
                    if name.startswith("sterenn-browser-"):
                        os.remove(os.path.join(folder, name))
    except (OSError, ValueError):
        pass


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    # The remote control may read Firefox's settings (a profile of the
    # test's own, on this machine only)
    command = sys.argv[2:] or ["flatpak", "run", "--env=MOZ_REMOTE_ALLOW_SYSTEM_ACCESS=1", FIREFOX]
    missing = ready()
    if missing:
        print(missing)
        return
    server = Server(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryFile() as log:
        try:
            check(sys.argv[1], command, server.server_address[1], log)
            print("all arrived")
        except Failed as error:
            log.seek(0)
            said = log.read().decode(errors="replace").strip().splitlines()
            print(error)
            print("Firefox said, at the end:\n" + "\n".join(said[-25:]))
        finally:
            server.shutdown()
            tidy()


main()
