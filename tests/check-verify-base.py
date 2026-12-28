#!/usr/bin/python3 -I
"""Checks build_files/verify-base/verify-base.py, which the build trusts to say
that Fedora's image holds what Fedora signed: on a small image made here, with
one package signed by a key made here, then on copies of it with one thing
wrong in each.
"""
import base64
import hashlib
import json
import os
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile

SCRIPT = os.path.join(os.path.dirname(os.path.realpath(__file__)), "../build_files/verify-base/verify-base.py")
# The image belongs to root, whoever runs this: the checks see the files made
# here as root's
AS_ROOT = """import os, runpy, sys
lstat = os.lstat
def as_root(path, **options):
    info = tuple(lstat(path, **options))[:10]
    return os.stat_result(info[:4] + (0, 0) + info[6:])
os.lstat = as_root
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name="__main__")
"""
PROGRAM, SETTINGS = b"#!/usr/bin/sh\necho hello\n", b"answer=yes\n"


def run(*command, **options):
    return subprocess.run(command, check=True, capture_output=True, **options).stdout


def store(tags):
    """The index and the values of a header, as rpm writes them."""
    index, data = b"", b""
    for tag, kind, values in tags:
        if kind == 8:
            new = b"".join(value.encode() + b"\0" for value in values)
        elif kind == 7:
            new = values
        else:
            size = {3: 2, 4: 4}[kind]
            data += b"\0" * (-len(data) % size)
            new = struct.pack(f">{len(values)}{'H' if kind == 3 else 'I'}", *values)
        index += struct.pack(">IIII", tag, kind, len(data), len(values))
        data += new
    return index, data


def package(files, sign):
    """A package's header in the database: its signed region, then rpm's own."""
    folders = sorted({os.path.dirname(path) + "/" for path, *_ in files})
    index, data = store([
        (1000, 8, ["hello"]), (1001, 8, ["1"]), (1002, 8, ["1.fc45"]),
        (1030, 3, [mode for _, mode, *_ in files]),
        (1035, 8, [hashlib.sha256(content).hexdigest() if content is not None else "" for *_, content, _ in files]),
        (1036, 8, [link for *_, link in files]),
        (1037, 4, [64 if path == "/etc/ghost" else 0 for path, *_ in files]),
        (1039, 8, ["root"] * len(files)), (1040, 8, ["root"] * len(files)),
        (1116, 4, [folders.index(os.path.dirname(path) + "/") for path, *_ in files]),
        (1117, 8, [os.path.basename(path) for path, *_ in files]), (1118, 8, folders),
        (5011, 4, [8])])
    count = len(index) // 16 + 1
    region = struct.pack(">IIII", 63, 7, len(data), 16) + index
    data += struct.pack(">IIiI", 63, 7, -16 * count, 16)
    signed = bytes.fromhex("8eade80100000000") + struct.pack(">II", count, len(data)) + region + data
    signature = base64.b64encode(sign(signed)).decode()
    added = struct.pack(">IIII", 278, 8, len(data), 1)
    data += signature.encode() + b"\0"
    return struct.pack(">II", count + 1, len(data)) + region + added + data


def write(root, path, content, mode=0o644):
    path = root + path
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as file:
        file.write(content)
    os.chmod(path, mode)


def database(root, header):
    path = root + "/usr/lib/sysimage/rpm/rpmdb.sqlite"
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if os.path.exists(path):
        os.remove(path)
    with sqlite3.connect(path) as connection:
        connection.execute("CREATE TABLE Packages (hnum INTEGER PRIMARY KEY, blob BLOB)")
        connection.execute("INSERT INTO Packages (blob) VALUES (?)", (header,))
    connection.close()


def main():
    failed = 0
    with tempfile.TemporaryDirectory() as work:
        keys = {}
        for name in ("good", "other"):
            home = f"{work}/{name}"
            os.mkdir(home, 0o700)
            gpg = ("gpg", "--homedir", home, "--batch", "--quiet", "--passphrase", "")
            run(*gpg, "--quick-generate-key", name, "ed25519", "sign", "never")
            keys[name] = gpg
            with open(f"{work}/{name}.asc", "wb") as file:
                file.write(run(*gpg, "--armor", "--export"))

        def signer(name):
            return lambda content: run(*keys[name], "--detach-sign", input=content)

        files = [("/usr/bin/hello", 0o100755, PROGRAM, ""), ("/usr/bin/hi", 0o120777, None, "hello"),
                 ("/etc/hello.conf", 0o100644, SETTINGS, ""), ("/etc/ghost", 0o100644, None, "")]
        good = f"{work}/image"
        write(good, "/usr/bin/hello", PROGRAM, 0o755)
        os.symlink("hello", good + "/usr/bin/hi")
        os.symlink("usr/bin", good + "/bin")
        write(good, "/etc/hello.conf", SETTINGS)
        write(good, "/etc/ghost", b"made by the build")
        write(good, "/usr/lib/cache", b"made by the build")
        write(good, "/usr/lib/folders.conf", b"# Folders\nd /var/lib/hello 0755 root root - -\n")
        os.symlink("../run/hello", good + "/etc/started")
        for table in ("passwd", "group"):
            write(good, f"/etc/{table}", b"root:x:0:0::/:\n")
            write(good, f"/usr/lib/{table}", b"")
        database(good, package(files, signer("good")))
        with open(f"{work}/list", "w", encoding="utf-8") as file:
            for table in ("etc/passwd", "etc/group", "usr/lib/passwd", "usr/lib/group"):
                file.write(f"written /{table}\n")
            file.write("# Of the image\nwritten /usr/lib/ca*\nwritten /usr/lib/sysimage/*\nfolders /usr/lib/folders.conf\n"
                       f"file {hashlib.sha256(b'made by the build').hexdigest()} /etc/ghost # read\n"
                       "link /etc/started ../run/hello\n")

        command = {"Cmd": ["/sbin/init"], "Labels": {"ostree.bootable": "true"}}

        def configured(config, **more):
            return json.dumps({"architecture": "amd64", "os": "linux", "config": config, **more})

        def check(name, expected, change=None, config=configured(command)):
            nonlocal failed
            root = f"{work}/changed"
            shutil.copytree(good, root, symlinks=True)
            if change:
                change(root)
            write(work, "/config", config.encode())
            result = subprocess.run([sys.executable, "-I", "-c", AS_ROOT, SCRIPT, root, f"{work}/good.asc",
                                     f"{work}/list", f"{work}/config"], capture_output=True, text=True, check=False)
            problems = [line for line in result.stdout.splitlines() if line.startswith("::error::")]
            right = (result.returncode, len(problems)) == ((1, 1) if expected else (0, 0)) \
                and (not expected or expected in problems[0])
            print(f"{'ok' if right else 'FAILED'}: {name}")
            if not right:
                print(result.stdout + result.stderr)
                failed = 1
            shutil.rmtree(root)

        def relink(root, target):
            os.remove(root + "/usr/bin/hi")
            os.symlink(target, root + "/usr/bin/hi")

        check("the image as it was made", None)
        check("a program with something added", "/usr/bin/hello",
              lambda root: write(root, "/usr/bin/hello", PROGRAM + b"evil\n", 0o755))
        check("a setting changed", "/etc/hello.conf", lambda root: write(root, "/etc/hello.conf", b"answer=no\n"))
        check("a file that the package names without its content", "/etc/ghost",
              lambda root: write(root, "/etc/ghost", b"something else"))
        check("a unit that no package has", "/usr/lib/systemd/system/evil.service",
              lambda root: write(root, "/usr/lib/systemd/system/evil.service", b"[Service]\n"))
        check("a program that became setuid", "rights", lambda root: os.chmod(root + "/usr/bin/hello", 0o4755))
        check("a program that all can write", "rights", lambda root: os.chmod(root + "/usr/bin/hello", 0o757))
        check("a generated file that became setuid", "rights", lambda root: os.chmod(root + "/usr/lib/cache", 0o4755))
        check("a link to nowhere", "link /usr/bin/hi", lambda root: relink(root, "/run/evil"))
        check("a setting for folders that writes a file", "/usr/lib/folders.conf",
              lambda root: write(root, "/usr/lib/folders.conf", b"f /etc/evil 0644 root root - evil\n"))
        check("a pipe", "neither", lambda root: os.mkfifo(root + "/etc/pipe"))
        check("a package signed by another key", "without Fedora's signature",
              lambda root: database(root, package(files, signer("other"))))
        check("a package without a signature", "without Fedora's signature",
              lambda root: database(root, package(files, lambda content: b"")))
        check("a package changed after its signature", "without Fedora's signature",
              lambda root: database(root, package(files, signer("good")).replace(b"1.fc45", b"2.fc45")))
        check("a command for the builds made from the image", "unknown configuration: OnBuild",
              config=configured({**command, "OnBuild": ["RUN evil"]}))
        check("the same, spelled otherwise", "unknown configuration: onbuild",
              config=configured({**command, "onbuild": ["RUN evil"]}))
        check("an environment", "unknown configuration: Env", config=configured({**command, "Env": ["PATH=/evil"]}))
        check("another command", "another command", config=configured({"Cmd": ["/evil"]}))
        check("a second configuration", "unknown configuration: Config",
              config=configured(command, Config={"OnBuild": ["RUN evil"]}))
        check("two configurations of the same name", "a name given twice",
              config='{"config": {"OnBuild": ["RUN evil"]}, ' + configured(command)[1:])
    return failed


if __name__ == "__main__":
    sys.exit(main())
