# Security policy

## Supported versions

Only the current images get security fixes: `ghcr.io/sterenn-os/sterenn`
and `sterenn-nvidia`, the same one with NVIDIA's driver, tags `stable`, `testing` (also
`latest`) and `dev`. `ujust update` (or the automatic updates) moves an
installed system to the current image of its tag. Dated tags are not updated:
`ujust switch-channel stable` leaves one.

Each `stable` version is supported, for bugs and security, until the next
one takes its place, usually a week later. It gets no fix after that day: the
update is the fix, and there is no long-term version. A new Fedora release
comes as an update too, before the end of the one it follows. Help is free
and given in [Discussions](https://github.com/sterenn-os/sterenn/discussions)
and [issues](https://github.com/sterenn-os/sterenn/issues), with no promised
delay.

How fast fixes arrive: `testing` is rebuilt every day with Fedora's updates,
security fixes and new kernels included, even those that Fedora's own image
does not have yet (`sterenn-nvidia` waits for the modules of NVIDIA's
driver to be built for a new kernel), and `stable` moves every
Tuesday to a `testing` build at least 3 days old that passed its tests, so a
Fedora fix usually reaches `stable` 4 to 11 days after Fedora ships it. The
maintainer can also promote a newer build sooner, once it passed its tests. A
failed build or promotion makes it later: a weekly check opens an issue when `stable` is more
than 15 days old. A daily check lists the security fixes of Fedora and of the
crates in our programs that `stable` and `testing` lack, for both images (the
crates that COSMIC takes from git are not looked up). It opens an issue when
`stable` has lacked one of Fedora's for 12 days, when an important
one is already in `testing`, which can then be promoted to `stable` sooner,
and from the first day `testing` lacks a crate's. Another issue opens when
the base image is no longer rebuilt, or when the kernel stays behind Fedora's.
Flatpak apps (Firefox, Thunderbird...) update every day from Flathub, whatever
the channel.

## Verifying what you install

Images are signed with [cosign.pub](cosign.pub), and installed systems refuse
an update without that signature. The checksum of each live ISO is signed
with the same key. GitHub also keeps the build provenance of each image and
ISO: the workflow, commit and run that built it. The commands that check them
are in the website's guide, "Privacy and security", "Check a download":
[sterenn-os.org/docs/privacy/#verify](https://sterenn-os.org/docs/privacy/#verify).
The way images and ISOs are built meets
[SLSA Build Level 3](https://slsa.dev/spec/v1.2/build-track-basics):
[docs/maintaining.md](docs/maintaining.md#signing-and-secrets) says how.

Each image and each live ISO also has a signed list of its components (an SPDX
SBOM): the image's is beside it in the registry, the ISO's on the
[release](https://github.com/sterenn-os/sterenn/releases) of its version.

## Reporting a vulnerability

Please do not open a public issue. Report it privately with GitHub's
[private vulnerability reporting](https://github.com/sterenn-os/sterenn/security/advisories/new)
(Security tab, "Report a vulnerability"). Say what is affected, how to
reproduce it and the image version (`sudo bootc status`). Without a GitHub
account, write to [contact@sterenn-os.org](mailto:contact@sterenn-os.org): first
say only that you found a problem, as mail is not encrypted from end to end.

You should get an answer within a week. Fixed images are built and signed by
CI, and the advisory is published once installed systems can update.

## Flaws found by tools

Tools look for known flaws in what Sterenn OS takes from others, and for
mistakes in its own code. A pull request cannot be merged while one of them
fails:

| What | Tool | What stops a pull request |
| --- | --- | --- |
| Rust crates | `cargo deny` ([deny.toml](deny.toml)) | Any known vulnerability, a memory error that a program could run into ("unsound"), a crate made to do harm, a source or a license that is not on the list |
| npm packages, none of which is in the image | `npm audit` ([tests/check-npm-audit.py](tests/check-npm-audit.py)) | Any known vulnerability, a package made to do harm |
| GitHub Actions | zizmor | An action with a known vulnerability, or not pinned to a commit of its own, and any finding of medium severity or more in our workflows |
| Our own code | CodeQL | An error, or a security finding of high severity or more. GitHub does not run it on the pull requests of forks: theirs are analyzed on `main` |
| Our own code | Clippy (the programs of the image), ShellCheck, Ruff | Any warning |

The first three run when a pull request changes what they read, and again
every Monday for what was published since, the day before the weekly `stable`.
The daily check above counts the days for Fedora's packages and our crates.

What is found later opens an issue, or an alert in the Security tab when CodeQL
finds it, and is settled in one of two ways:

- **Fixed**: when our programs or the image can be reached by it, `stable`
  has the fix at most 15 days after the flaw is public and a fixed version is
  out, sooner when it is of high severity.
- **Accepted by name**: when it cannot be reached, or has no fix yet. It is
  listed with its reason in the file above, and looked at again with each
  COSMIC update. Another flaw of the same package still fails.
  [docs/sterenn.openvex.json](docs/sterenn.openvex.json) says the same in the
  OpenVEX format, for scanners: the flaws of our components that do not
  affect the images, and why, and those that wait for a fix.

It is settled before the next `stable`, unless waiting would hold back more
fixes than it brings. A lower finding of CodeQL is fixed, or dismissed with
its reason, at the latest in the next full review of the repository
([docs/maintaining.md](docs/maintaining.md#the-regular-full-review)).

## Scope

What Sterenn OS defends against, from whom, and what it does not:
[docs/threat-model.md](docs/threat-model.md).

In scope: what this repository adds to the image (the Containerfile, build
scripts, services and configuration under `system_files/`), its apps and
their services (`build_files/first_steps`: Control Center, Parental controls
and its login module, Downloads, the family backup…), the Sterenn Download
Manager browser extension, the CI that builds, signs and publishes the
images and live ISO, and the website.

Problems in the software Sterenn OS ships unchanged (Fedora's packages,
COSMIC, the updater uupd, Flatpak apps) belong to those projects: please report
them upstream. If you are not sure, report here and we will forward it.
