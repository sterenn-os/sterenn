#!/usr/bin/env python3
"""Writes the SBOM (SPDX) of the live ISO: the signed SBOMs of the images it
can install, what they share listed once, and what the finished ISO holds
beside them:

- the RPM packages of its live session that the images lack, or have in
  another version.
- its Flatpak apps and their runtimes.
- its boot loader, as its own files name it (their SBAT section).

Usage: iso-sbom.py <file.iso> <output.spdx.json> <image>@<digest>...
       iso-sbom.py --self-test
Needs sudo, to mount the ISO read-only, and cosign. IMAGE_BUILDER
names the tool that built the ISO (<image>:<version>@<digest>).
"""
import base64
import gzip
import hashlib
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import quote, unquote

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("sbom_additions", Path(__file__).with_name("sbom-additions.py"))
sbom_additions = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(sbom_additions)

FLATHUB = "https://dl.flathub.org/repo/"
RPM_FIELDS = ("NAME", "EPOCH", "VERSION", "RELEASE", "ARCH", "SOURCERPM", "LICENSE")
RPM_PURL = re.compile(r"pkg:rpm/[^/]+/([^@]+)@([^?]+)\?(.*)")
# The lines of a boot loader's SBAT section, up to its padding
SBAT = re.compile(rb"sbat,\d+,SBAT Version,[ -~]*\n((?:[ -~]+\n)+)")
RELEASE = re.compile(r'<release\b[^>]*?\bversion="([^"]+)"')
# The installer: a list without it is not that of a live session
INSTALLER = "anaconda-live"
# What GitHub accepts to attest
MAX_BYTES = 16_000_000


def purls(package):
    return [ref["referenceLocator"] for ref in package.get("externalRefs", []) if ref["referenceType"] == "purl"]


def rpms_of(sbom):
    """The RPM packages of an SBOM (name, version-release, architecture) and
    the distribution their addresses name"""
    found, distro = set(), ""
    for package in sbom["packages"]:
        for purl in purls(package):
            if named := RPM_PURL.fullmatch(purl):
                qualifiers = dict(each.split("=", 1) for each in named[3].split("&"))
                found.add((unquote(named[1]), unquote(named[2]), qualifiers.get("arch", "")))
                distro = qualifiers.get("distro", distro)
    return found, distro


def installed(listed):
    """The packages of `rpm -qa` with RPM_FIELDS, without the keys that rpm
    lists among them"""
    rows = (dict(zip(RPM_FIELDS, line.split("\t"), strict=True)) for line in listed.splitlines())
    return [row for row in rows if row["NAME"] != "gpg-pubkey"]


def rpm(number, row, distro):
    release = f"{row['VERSION']}-{row['RELEASE']}"
    epoch = "" if row["EPOCH"] == "(none)" else row["EPOCH"]
    named = {"arch": row["ARCH"], "distro": distro, "epoch": epoch, "upstream": row["SOURCERPM"]}
    qualifiers = "&".join(f"{key}={quote(value)}" for key, value in named.items() if value)
    package = sbom_additions.package(
        number, row["NAME"], f"{epoch}:{release}" if epoch else release, "NOASSERTION",
        f"pkg:rpm/fedora/{quote(row['NAME'])}@{quote(release)}?{qualifiers}")
    return package | {"licenseComments": f"The package says: {row['LICENSE']}"}


def flatpaks(system):
    """The apps and runtimes installed there: kind, id, branch, version (the
    branch for those that give none) and commit"""
    for kind in ("app", "runtime"):
        for active in sorted((system / "var/lib/flatpak" / kind).glob("*/*/*/active")):
            name, arch, branch = active.parts[-4:-1]
            texts = [file.read_text(encoding="utf-8") for file in sorted(active.glob("files/share/metainfo/*.xml"))]
            texts += [gzip.decompress(file.read_bytes()).decode()
                      for file in sorted(active.glob(f"files/share/app-info/xmls/{name}.xml.gz"))]
            versions = [found[1] for text in texts if name in text and (found := RELEASE.search(text))]
            # The commit's name goes on, for a runtime with some of its languages
            yield f"{kind}/{name}/{arch}/{branch}", name, (versions or [branch])[0], active.readlink().name[:64]


def flatpak(number, ref, name, version, commit):
    package = sbom_additions.package(number, name, version, FLATHUB,
                                     f"pkg:generic/{name}@{quote(version)}?download_url={quote(FLATHUB, safe='')}")
    return package | {"comment": f"Flatpak {ref}, commit {commit}"}


def boot_loader(programs):
    """The programs of EFI files, as the distribution that built them names
    them: name and version, in the last line that has a distribution"""
    named = set()
    for program in programs:
        for section in SBAT.findall(program):
            lines = [line.split(",") for line in section.decode().splitlines()]
            named |= {(line[3], line[4]) for line in [line for line in lines if "." in line[0]][-1:]}
    return sorted(named)


def boot_program(number, name, version):
    rpm_built = re.search(r"-[^-]+\.fc\d+$", version)
    return sbom_additions.package(number, name, version, "NOASSERTION",
                                  f"pkg:{'rpm/fedora' if rpm_built else 'generic'}/{name}@{quote(version)}")


def tool(number):
    name, version, digest = re.fullmatch(r"([^:@]+):([^@]+)@(sha256:[0-9a-f]+)", os.environ["IMAGE_BUILDER"]).groups()
    short = name.rsplit("/", 1)[1]
    return sbom_additions.package(number, short, version, f"docker://{name}@{digest}", image_address(name, digest))


def image_address(name, digest):
    return f"pkg:oci/{name.rsplit('/', 1)[1]}@{quote(digest)}?repository_url={quote(name)}"


def relation(one, kind, other):
    return {"spdxElementId": one, "relationshipType": kind, "relatedSpdxElement": other}


def described(sbom, image):
    """The id of the image that its SBOM describes, which gets its address"""
    [root] = [each["relatedSpdxElement"] for each in sbom["relationships"] if each["relationshipType"] == "DESCRIBES"]
    [package] = [each for each in sbom["packages"] if each["SPDXID"] == root]
    package["externalRefs"] = [{"referenceCategory": "PACKAGE-MANAGER", "referenceType": "purl",
                                "referenceLocator": image_address(*image.split("@"))}]
    return root


def together(sboms):
    """The SBOMs of several images as one: a package that two of them hold is
    listed once, and each image keeps its relations to it"""
    whole, known, used = sboms[0], {}, set()
    packages, relations, licenses = [], {}, {}
    for sbom in sboms:
        ids = {"SPDXRef-DOCUMENT": "SPDXRef-DOCUMENT"}
        for package in sbom["packages"]:
            same = json.dumps({key: value for key, value in package.items() if key != "SPDXID"}, sort_keys=True)
            if same not in known:
                name, number = package["SPDXID"], 2
                while name in used:
                    name, number = f"{package['SPDXID']}-{number}", number + 1
                used.add(name)
                known[same] = name
                packages.append(package | {"SPDXID": name})
            ids[package["SPDXID"]] = known[same]
        for each in sbom["relationships"]:
            # (those to a file that the SBOM does not list go: sbom_additions.valid)
            if {each["spdxElementId"], each["relatedSpdxElement"]} <= ids.keys():
                moved = each | {"spdxElementId": ids[each["spdxElementId"]], "relatedSpdxElement": ids[each["relatedSpdxElement"]]}
                relations[json.dumps(moved, sort_keys=True)] = moved
        for each in sbom.get("hasExtractedLicensingInfos", []):
            licenses.setdefault(each["licenseId"], each)
    return whole | {"packages": packages, "relationships": list(relations.values()),
                    "hasExtractedLicensingInfos": list(licenses.values())}


def document(sboms, iso, checksum, images, rows, apps, loaders):
    """The SBOM of the ISO, from those of its images, and the names of what
    it adds"""
    for sbom, image in zip(sboms, images, strict=True):
        described(sbom, image)
    sbom = together(sboms)
    roots = [each["relatedSpdxElement"] for each in sbom["relationships"] if each["relationshipType"] == "DESCRIBES"]
    versions = {each["versionInfo"] for each in sbom["packages"] if each["SPDXID"] in roots}
    if len(roots) != len(images) or len(versions) != 1:
        sys.exit(f"Not one version of {len(images)} images: {roots}, {versions}")
    known, distro = rpms_of(sbom)
    ours = [row for row in rows if (row["NAME"], f"{row['VERSION']}-{row['RELEASE']}", row["ARCH"]) not in known]
    if INSTALLER not in {row["NAME"] for row in ours}:
        sys.exit(f"{INSTALLER} is not among the packages that the live session adds")
    # Far too many: the two lists do not write the same package the same way
    if len(ours) > len(rows) / 2:
        sys.exit(f"{len(ours)} of the live session's {len(rows)} packages are not in the images' SBOMs")
    if not apps or not loaders:
        sys.exit(f"No {'boot loader' if apps else 'Flatpak app'} found in {iso}")

    added = [rpm(number, row, distro) for number, row in enumerate(ours)]
    added += [flatpak(number, *app) for number, app in enumerate(apps, len(added))]
    added += [boot_program(number, *loader) for number, loader in enumerate(loaders, len(added))]
    added.append(tool(len(added)))
    for package in added:
        package["SPDXID"] = package["SPDXID"].replace("Sterenn", "Live")

    whole = {
        "SPDXID": "SPDXRef-ISO",
        "name": iso,
        "versionInfo": versions.pop(),
        "supplier": "Organization: Sterenn OS",
        "downloadLocation": f"https://download.sterenn-os.org/{iso}",
        "checksums": [{"algorithm": "SHA256", "checksumValue": checksum}],
        "filesAnalyzed": False,
        "primaryPackagePurpose": "INSTALL",
        "licenseConcluded": "NOASSERTION",
        "licenseDeclared": "NOASSERTION",
        "copyrightText": "NOASSERTION",
    }
    relations = [relation("SPDXRef-DOCUMENT", "DESCRIBES", "SPDXRef-ISO")]
    relations += [relation("SPDXRef-ISO", "CONTAINS", root) for root in roots]
    relations += [relation("SPDXRef-ISO", "CONTAINS", package["SPDXID"]) for package in added[:-1]]
    relations.append(relation(added[-1]["SPDXID"], "BUILD_TOOL_OF", "SPDXRef-ISO"))
    creation = sbom["creationInfo"]
    return sbom_additions.valid(sbom | {
        "name": iso,
        "documentNamespace": f"https://sterenn-os.org/spdx/{iso}-{checksum}",
        "creationInfo": creation | {
            "created": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "creators": [*creation["creators"], f"Tool: {Path(__file__).name}"],
        },
        "packages": [whole, *sbom["packages"], *added],
        "relationships": relations + [each for each in sbom["relationships"] if each["relationshipType"] != "DESCRIBES"],
    }), added


@contextmanager
def mounted(iso):
    """The ISO's files and its live system. rpm writes beside its database
    as it reads it: an overlay takes that, the ISO stays as it is."""
    folder = Path(tempfile.mkdtemp())
    disc, packed, upper, work, live = places = [folder / name for name in ("disc", "packed", "upper", "work", "live")]
    for place in places:
        place.mkdir()
    done = []
    try:
        for place, options in (
                (disc, ["-o", "loop,ro", iso]),
                (packed, ["-o", "loop,ro", disc / "LiveOS/squashfs.img"]),
                (live, ["-t", "overlay", "-o", f"lowerdir={packed},upperdir={upper},workdir={work}", "overlay"])):
            subprocess.run(["sudo", "mount", *options, place], check=True)
            done.append(place)
        yield disc, live
    finally:
        for place in reversed(done):
            subprocess.run(["sudo", "umount", place], check=False)
        # The overlay's own files belong to root
        subprocess.run(["sudo", "rm", "-rf", "--one-file-system", folder], check=False)


def image_sbom(image):
    """The image's SBOM, once its signature is checked (cosign.pub)"""
    out = subprocess.run(
        [ROOT / ".github/scripts/retry.sh", "cosign", "verify-attestation", "--key", ROOT / "cosign.pub",
         "--type", "spdxjson", "--insecure-ignore-tlog=true", image],
        stdout=subprocess.PIPE, text=True, check=True).stdout
    return json.loads(base64.b64decode(json.loads(out.splitlines()[0])["payload"]))["predicate"]


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    iso, output, images = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:]
    sboms = [image_sbom(image) for image in images]
    with iso.open("rb") as file:
        checksum = hashlib.file_digest(file, "sha256").hexdigest()
    with mounted(iso) as (disc, live):
        fields = "\\t".join(f"%{{{field}}}" for field in RPM_FIELDS)
        listed = subprocess.run(
            ["sudo", "env", "-i", "PATH=/usr/bin:/usr/sbin", "chroot", live, "rpm", "-qa", "--queryformat", f"{fields}\\n"],
            stdout=subprocess.PIPE, text=True, check=True).stdout
        apps = list(flatpaks(live))
        # Only root can read these files
        loaders = boot_loader(subprocess.run(["sudo", "cat", file], stdout=subprocess.PIPE, check=True).stdout
                              for file in (disc / "EFI/BOOT").iterdir() if file.suffix.lower() == ".efi")
    whole, added = document(sboms, iso.name, checksum, images, installed(listed), apps, loaders)
    output.write_text(json.dumps(whole, separators=(",", ":")), encoding="utf-8")
    size = output.stat().st_size
    print(f"{output.name}: {len(whole['packages'])} packages, {size / 1e6:.1f} MB. Beside {' and '.join(images)}:")
    print("\n".join(f"  {package['name']} {package['versionInfo']}" for package in added))
    if size > MAX_BYTES:
        sys.exit(f"{output.name} is over the {MAX_BYTES / 1e6:.0f} MB that GitHub attests")
    return None


def self_test():
    os.environ["IMAGE_BUILDER"] = "ghcr.io/osbuild/image-builder-cli:v93.0.0@sha256:ab"

    def row(name, version, release, epoch="(none)"):
        return dict(zip(RPM_FIELDS, (name, epoch, version, release, "x86_64", f"{name}-{version}-{release}.src.rpm", "MIT"),
                        strict=True))

    # As Syft writes it
    def address(name, release, source):
        return f"pkg:rpm/fedora/{name}@{release}?arch=x86_64&distro=fedora-45&{source}.src.rpm"

    def listed(number, purl):
        return sbom_additions.package(number, "a", "1", "NOASSERTION", purl)
    base = {
        "spdxVersion": "SPDX-2.3", "SPDXID": "SPDXRef-DOCUMENT", "name": "image",
        "creationInfo": {"created": "2026-12-25T00:00:00Z", "creators": ["Tool: syft-1.57.2"]},
        "hasExtractedLicensingInfos": [{"licenseId": "LicenseRef-a"}],
        "packages": [
            listed(0, address("libstdc%2B%2B", "16.2.1-3.fc45", "upstream=gcc-16.2.1-3.fc45")),
            listed(1, address("openssl-libs", "4.0.3-1.fc45", "epoch=1&upstream=openssl-4.0.3-1.fc45")),
            listed(2, "pkg:cargo/serde@1.0.230"),
            {"SPDXID": "SPDXRef-Root", "name": "ghcr.io/sterenn-os/sterenn", "versionInfo": "45.20261225.2"}],
        # An image built before its SBOM left out the relations to its files
        "relationships": [relation("SPDXRef-DOCUMENT", "DESCRIBES", "SPDXRef-Root"),
                          relation("SPDXRef-Root", "OTHER", "SPDXRef-File-usr-bin-a")]}
    same = [row("libstdc++", "16.2.1", "3.fc45"), row("openssl-libs", "4.0.3", "1.fc45", "1")]
    new = [row(INSTALLER, "45.23", "1.fc45"), row("tigervnc", "1.15", "2.fc45", "2")]

    with tempfile.TemporaryDirectory() as folder:
        system = Path(folder)
        for ref, name, news in (("app/org.mozilla.firefox/x86_64/stable", "org.mozilla.firefox",
                                 '<id>org.mozilla.firefox</id><release date="2026-12-16" version="146.0.1"/><release version="146.0"/>'),
                                ("runtime/org.freedesktop.Platform/x86_64/25.08", "org.freedesktop.Platform", "")):
            deployed = system / "var/lib/flatpak" / ref / f"{'0a' * 32}-de-en"
            (deployed / "files/share/metainfo").mkdir(parents=True)
            (deployed / f"files/share/metainfo/{name}.metainfo.xml").write_text(news)
            (deployed.parent / "active").symlink_to(deployed.name)
        (system / "var/lib/flatpak/app/org.mozilla.firefox/current").symlink_to("x86_64/stable")
        apps = list(flatpaks(system))
    shim = (b"MZ\0sbat,1,SBAT Version,sbat,1,https://a\nshim,4,UEFI shim,shim,1,https://b\n"
            b"shim.redhat,3,Red Hat,shim,15.8,https://c\nshim.fedora,3,Fedora,shim,15.8-3,https://d\n\0\0")
    grub = (b"MZ\0sbat,1,SBAT Version,sbat,1,https://a\ngrub,5,FSF,grub,2.12,https://b\n"
            b"grub.rh,2,Red Hat,grub2,2.12-40.fc45,https://c\n\0\0")
    loaders = boot_loader([shim, grub, shim])
    assert [app[2:] for app in apps] == [("146.0.1", "0a" * 32), ("25.08", "0a" * 32)], apps
    assert loaders == [("grub2", "2.12-40.fc45"), ("shim", "15.8-3")], loaders

    # The other edition: a package more, one under an id that the first image
    # gives to something else, the rest the same
    other = json.loads(json.dumps(base))
    other["packages"][2] = listed(2, "pkg:cargo/zbus@5.1.0")
    other["packages"][3]["name"] = "ghcr.io/sterenn-os/sterenn-nvidia"
    other["packages"].append(listed(3, address("nvidia-driver", "620.85-1.fc45", "upstream=nvidia-driver-620.85-1.fc45")))
    for sbom in (base, other):
        sbom["relationships"] += [relation("SPDXRef-Root", "CONTAINS", each["SPDXID"]) for each in sbom["packages"]
                                  if each["SPDXID"] != "SPDXRef-Root"]

    def made(rows, some_apps=apps, some_loaders=loaders):
        return document(json.loads(json.dumps([base, other])), "a.iso", "ab" * 32,
                        ["ghcr.io/sterenn-os/sterenn@sha256:cd", "ghcr.io/sterenn-os/sterenn-nvidia@sha256:ef"],
                        rows, some_apps, some_loaders)
    whole, added = made(same + new)
    names = [package["name"] for package in added]
    assert names == [INSTALLER, "tigervnc", "org.mozilla.firefox", "org.freedesktop.Platform", "grub2", "shim", "image-builder-cli"], names
    assert [purls(package)[0] for package in added[1:3]] == [
        address("tigervnc", "1.15-2.fc45", "epoch=2&upstream=tigervnc-1.15-2.fc45"),
        "pkg:generic/org.mozilla.firefox@146.0.1?download_url=https%3A%2F%2Fdl.flathub.org%2Frepo%2F"], added[1:3]
    assert added[1]["versionInfo"] == "2:1.15-2.fc45", added[1]
    # What it adds is written as the image's packages are
    assert {(INSTALLER, "45.23-1.fc45", "x86_64")} < rpms_of(whole)[0], rpms_of(whole)
    assert len({package["SPDXID"] for package in whole["packages"]}) == len(whole["packages"]) == 15
    # Each edition with its own packages, and those of both
    by_id = {package["SPDXID"]: package for package in whole["packages"]}
    held = {by_id[root]["name"].rsplit("/", 1)[1]: {
        purls(by_id[each["relatedSpdxElement"]])[0].split("?")[0] for each in whole["relationships"]
        if each["relationshipType"] == "CONTAINS" and each["spdxElementId"] == root}
        for root in by_id if by_id[root]["name"].startswith("ghcr.io/")}
    shared = {"pkg:rpm/fedora/libstdc%2B%2B@16.2.1-3.fc45", "pkg:rpm/fedora/openssl-libs@4.0.3-1.fc45"}
    assert held == {"sterenn": shared | {"pkg:cargo/serde@1.0.230"}, "sterenn-nvidia": shared | {
        "pkg:cargo/zbus@5.1.0", "pkg:rpm/fedora/nvidia-driver@620.85-1.fc45"}}, held
    assert [each["relatedSpdxElement"] for each in whole["relationships"] if each["relationshipType"] == "DESCRIBES"] == ["SPDXRef-ISO"]
    assert "SPDXRef-File-usr-bin-a" not in json.dumps(whole["relationships"])
    assert whole["packages"][0]["checksums"][0]["checksumValue"] == "ab" * 32 and whole["hasExtractedLicensingInfos"]
    keys = "\t".join(["gpg-pubkey", "(none)", "4f50", "6888", "(none)", "(none)", "pubkey"])
    assert installed("\t".join(new[0].values()) + "\n" + keys + "\n") == new[:1]
    for what, *found in (("no installer", same + new[1:]), ("another way to write a package", new), ("no app", same + new, []),
                         ("no boot loader", same + new, apps, [])):
        try:
            made(*found)
        except SystemExit:
            continue
        raise AssertionError(f"accepted: {what}")
    print(f"iso-sbom: {len(names)} pieces beside the images")


if __name__ == "__main__":
    sys.exit(main())
