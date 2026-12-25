# Security policy

## Supported versions

Only the current images get security fixes: `ghcr.io/sterenn-os/sterenn`
and `ghcr.io/sterenn-os/sterenn-nvidia`, tags `stable`, `testing` (also
`latest`) and `dev`. Older tags are not updated: `sudo bootc upgrade` (or the
automatic updates) moves an installed system to the current image.

How fast fixes arrive: `testing` is rebuilt every day with Fedora's updates,
security fixes included, even those the Universal Blue base image does not
have yet (except the kernel's, which come with it), and `stable` moves every
Tuesday to a build that has spent a week on `testing`, so a Fedora fix
usually reaches `stable` 8 to 15 days after Fedora ships it. The maintainer
can also promote a newer build sooner, once it passed its tests. A failed
build or promotion makes it later: a weekly check opens an issue when `stable`
is more than 15 days old. A daily check lists the Fedora security fixes that
`stable` and `testing` lack, in both editions, and opens an issue when
`stable` has lacked one for more than 15 days or when an important one is
already in `testing`, which can then be promoted to `stable` sooner. Flatpak
apps (Firefox, Thunderbird...) update every day from Flathub, whatever the
channel.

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

## Reporting a vulnerability

Please do not open a public issue. Report it privately with GitHub's
[private vulnerability reporting](https://github.com/sterenn-os/sterenn/security/advisories/new)
(Security tab, "Report a vulnerability"). Say what is affected, how to
reproduce it and the image version (`sudo bootc status`). Without a GitHub
account, write to [contact@sterenn-os.org](mailto:contact@sterenn-os.org): first
say only that you found a problem, as mail is not encrypted from end to end.

You should get an answer within a week. Fixed images are built and signed by
CI, and the advisory is published once installed systems can update.

## Scope

What Sterenn OS defends against, from whom, and what it does not:
[docs/threat-model.md](docs/threat-model.md).

In scope: what this repository adds to the image (the Containerfile, build
scripts, services and configuration under `system_files/`), its apps and
their services (`build_files/first_steps`: Control Center, Parental controls
and its login module, Downloads, the family backup…), the Sterenn Download
Manager browser extension, the CI that builds, signs and publishes the
images and live ISOs, and the website.

Problems in the software Sterenn OS ships unchanged (Fedora packages, COSMIC,
the Universal Blue base, Flatpak apps) belong to those projects: please report
them upstream. If you are not sure, report here and we will forward it.
