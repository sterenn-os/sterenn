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
import re
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile

FOLDER = os.path.join(os.path.dirname(os.path.realpath(__file__)), "../build_files/verify-base")
SCRIPT = FOLDER + "/verify-base.py"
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
    """A package with these files."""
    folders = sorted({os.path.dirname(path) + "/" for path, *_ in files})
    return header(sign, [
        (1000, 8, ["hello"]), (1001, 8, ["1"]), (1002, 8, ["1.fc45"]),
        (1030, 3, [mode for _, mode, *_ in files]),
        (1035, 8, [hashlib.sha256(content).hexdigest() if content is not None else "" for *_, content, _ in files]),
        (1036, 8, [link for *_, link in files]),
        (1037, 4, [64 if path.startswith("/etc/ghost") else 0 for path, *_ in files]),
        (1039, 8, ["root"] * len(files)), (1040, 8, ["root"] * len(files)),
        (1116, 4, [folders.index(os.path.dirname(path) + "/") for path, *_ in files]),
        (1117, 8, [os.path.basename(path) for path, *_ in files]), (1118, 8, folders),
        (5011, 4, [8])])


def header(sign, tags):
    """A package's header in the database: its signed region, then rpm's own."""
    index, data = store(tags)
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


def database(root, *headers):
    path = root + "/usr/lib/sysimage/rpm/rpmdb.sqlite"
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if os.path.exists(path):
        os.remove(path)
    with sqlite3.connect(path) as connection:
        connection.execute("CREATE TABLE Packages (hnum INTEGER PRIMARY KEY, blob BLOB)")
        connection.executemany("INSERT INTO Packages (blob) VALUES (?)", [(one,) for one in headers])
    connection.close()


def link(root, path, target):
    if os.path.lexists(root + path):
        os.remove(root + path)
    os.makedirs(os.path.dirname(root + path), exist_ok=True)
    os.symlink(target, root + path)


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

        def key(*names):
            """A key that dnf accepts, as rpm keeps it."""
            return header(lambda content: b"", [
                (266, 8, [base64.b64encode(run(*keys[name], "--export")).decode() for name in names]),
                (1000, 8, ["gpg-pubkey"])])

        files = [("/usr/bin/hello", 0o100755, PROGRAM, ""), ("/usr/bin/hi", 0o120777, None, "hello"),
                 ("/etc/hello.conf", 0o100644, SETTINGS, ""), ("/etc/ghost", 0o100644, None, ""),
                 ("/etc/ghosts/link", 0o120777, None, "../ghost"),
                 ("/usr/lib/systemd/system/hello.service", 0o100644, SETTINGS, ""), ("/run/hello", 0o40755, None, "")]
        good = f"{work}/image"
        write(good, "/usr/bin/hello", PROGRAM, 0o755)
        link(good, "/usr/bin/hi", "hello")
        link(good, "/usr/bin/pick", "/etc/alternatives/pick")
        link(good, "/bin", "usr/bin")
        write(good, "/etc/hello.conf", SETTINGS)
        write(good, "/usr/lib/systemd/system/hello.service", SETTINGS)
        write(good, "/usr/lib/modules/7/modules.dep", b"made by the build")
        write(good, "/usr/share/index/a/b/index", b"made by the build")
        link(good, "/usr/share/index/current", "a/b/index")
        write(good, "/etc/ghost", b"made by the build")
        link(good, "/etc/ghosts/link", "../ghost")
        write(good, "/usr/lib/cache", b"made by the build")
        write(good, "/usr/lib/folders.conf", b"# Folders\nd /var/lib/hello 0755 root root - -\n")
        link(good, "/etc/started", "../run/hello")
        for table in ("passwd", "group"):
            write(good, f"/etc/{table}", b"root:x:0:0::/:\n")
            write(good, f"/usr/lib/{table}", b"")
        database(good, package(files, signer("good")))
        lines = f"""
config Cmd ["/sbin/init"]
written /etc/passwd # the accounts
written /etc/group
written /usr/lib/passwd
written /usr/lib/group
# Of the image
written /usr/lib/ca*
written /usr/lib/sysimage/**
written /usr/lib/modules/*/modules.*
written /usr/share/index/**
folders /usr/lib/folders.conf
file {hashlib.sha256(b"made by the build").hexdigest()} /etc/ghost # read
link /etc/started ../run/hello
link /bin usr/bin
links /usr/bin/([^/]+) /etc/alternatives/\\1
missing /run/**
"""

        command = {"Cmd": ["/sbin/init"], "Labels": {"ostree.bootable": "true"}}

        def configured(config, **more):
            return json.dumps({"architecture": "amd64", "os": "linux", "config": config, **more})

        def check(name, expected, change=None, config=configured(command), listed=lines):
            nonlocal failed
            root = f"{work}/changed"
            shutil.copytree(good, root, symlinks=True)
            if change:
                change(root)
            write(work, "/config", config.encode())
            write(work, "/list", listed.encode())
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
        check("a link that leads elsewhere", "link /usr/bin/hi", lambda root: link(root, "/usr/bin/hi", "/run/evil"))
        check("the same, to a file of the image", "link /usr/bin/hi",
              lambda root: link(root, "/usr/bin/hi", "../../etc/hello.conf"))
        check("a link of the list for a package's file", "link /usr/bin/hello",
              lambda root: link(root, "/usr/bin/hello", "/etc/alternatives/hello"))
        check("a link of the list with another name", "link /usr/bin/pick",
              lambda root: link(root, "/usr/bin/pick", "/etc/alternatives/other"))
        check("the same, whose name only starts alike", "link /usr/bin/pick",
              lambda root: link(root, "/usr/bin/pick", "/etc/alternatives/pick.evil"))
        check("the same, in another folder", "link /opt/usr/bin/pick",
              lambda root: link(root, "/opt/usr/bin/pick", "/etc/alternatives/pick"))
        check("a link that the package names without giving it", "link /etc/ghosts/link",
              lambda root: link(root, "/etc/ghosts/link", "/run/evil"))
        check("a generated link to nowhere", "link /usr/share/index/current",
              lambda root: link(root, "/usr/share/index/current", "/run/evil"))

        def folder(root):
            os.remove(root + "/etc/hello.conf")
            os.mkdir(root + "/etc/hello.conf")

        check("a folder in place of a file", "a folder in place", folder)
        check("the key of Fedora's packages", None,
              lambda root: database(root, package(files, signer("good")), key("good")))
        check("the key of other packages", "another package key",
              lambda root: database(root, package(files, signer("good")), key("other")))
        check("the same, beside Fedora's", "another package key",
              lambda root: database(root, package(files, signer("good")), key("good", "other")))
        check("a setting for folders that writes a file", "/usr/lib/folders.conf",
              lambda root: write(root, "/usr/lib/folders.conf", b"f /etc/evil 0644 root root - evil\n"))
        check("a pipe", "neither", lambda root: os.mkfifo(root + "/etc/pipe"))
        check("a package signed by another key", "without Fedora's signature",
              lambda root: database(root, package(files, signer("other"))))
        check("a package without a signature", "without Fedora's signature",
              lambda root: database(root, package(files, lambda content: b"")))
        check("a package changed after its signature", "without Fedora's signature",
              lambda root: database(root, package(files, signer("good")).replace(b"1.fc45", b"2.fc45")))
        check("a command for the builds made from the image", "config OnBuild",
              config=configured({**command, "OnBuild": ["RUN evil"]}))
        check("the same, spelled otherwise", "config onbuild",
              config=configured({**command, "onbuild": ["RUN evil"]}))
        check("an environment", "config Env", config=configured({**command, "Env": ["PATH=/evil"]}))
        check("another command", "config Cmd", config=configured({"Cmd": ["/evil"]}))
        check("a second configuration", "unknown configuration: Config",
              config=configured(command, Config={"OnBuild": ["RUN evil"]}))
        check("two configurations of the same name", "a name given twice",
              config='{"config": {"OnBuild": ["RUN evil"]}, ' + configured(command)[1:])

        # The lists of Fedora's two images, next to the one of the small image
        def pem(*names):
            return b"".join(b"# %b\n-----BEGIN CERTIFICATE-----\n%b\n-----END CERTIFICATE-----\n" % (name, name) for name in names)

        authorities, bundle = "/usr/share/pki/ca-trust-source/ca-bundle.trust.p11-kit", "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem"
        write(good, authorities, pem(b"AAAA", b"BBBB"))
        write(good, bundle, pem(b"BBBB"))
        lines += f"file {hashlib.sha256(pem(b'AAAA', b'BBBB')).hexdigest()} {authorities}\n"
        for name in ("base", "helpers"):
            with open(f"{FOLDER}/verify-{name}.txt", encoding="utf-8") as file:
                listed = file.read()
            command = {option: json.loads(value) for option, value in re.findall(r"^config (\S+) (.+)$", listed, re.M)}
            listed += "\n".join(line for line in lines.splitlines() if not line.startswith("config "))
            real = {"config": configured(command), "listed": listed}
            check(f"{name}: the image as it was made", None, **real)
            check(f"{name}: a kernel module that no package has", "/usr/lib/modules/7/updates/modules.ko",
                  lambda root: write(root, "/usr/lib/modules/7/updates/modules.ko", b"evil"), **real)
            check(f"{name}: a link in place of a setting", "link /etc/hello.conf",
                  lambda root: link(root, "/etc/hello.conf", "passwd"), **real)
            check(f"{name}: a unit turned on by a link", "link /usr/lib/systemd/system/multi-user.target.wants/hello.service",
                  lambda root: link(root, "/usr/lib/systemd/system/multi-user.target.wants/hello.service",
                                    "../hello.service"), **real)
            check(f"{name}: a setting taken away", "missing /etc/hello.conf",
                  lambda root: os.remove(root + "/etc/hello.conf"), **real)
            check(f"{name}: a certificate to trust", "/etc/pki/tls/certs/0a1b2c3d.0",
                  lambda root: write(root, "/etc/pki/tls/certs/0a1b2c3d.0", pem(b"EVIL")), **real)
            for what, content in (("a certificate more", pem(b"BBBB", b"EVIL")),
                                  ("another kind of certificate", pem(b"BBBB").replace(b"CERTIFICATE", b"TRUSTED CERTIFICATE"))):
                check(f"{name}: {what}", "a certificate that no package has",
                      lambda root, content=content: write(root, bundle, content), **real)
            check(f"{name}: a link in place of the certificates", f"link {bundle}",
                  lambda root: (write(root, "/etc/pki/ca-trust/extracted/openssl/ca-bundle.trust.crt", pem(b"EVIL")),
                                link(root, bundle, "../openssl/ca-bundle.trust.crt")), **real)
            check(f"{name}: a service that is not a link", "/etc/systemd/system/multi-user.target.wants/evil.service",
                  lambda root: write(root, "/etc/systemd/system/multi-user.target.wants/evil.service", b"[Service]\n"), **real)
            check(f"{name}: a kind of file added", "/usr/share/mime/packages/evil.xml",
                  lambda root: write(root, "/usr/share/mime/packages/evil.xml", b"<mime-info/>"), **real)
            check(f"{name}: an environment", "config Env",
                  config=configured({**command, "Env": ["PATH=/evil"]}), listed=listed)
    return failed


if __name__ == "__main__":
    sys.exit(main())
