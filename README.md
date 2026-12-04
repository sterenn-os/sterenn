<p align="center"><img src="branding/logo/sterenn-readme-banner.svg" alt="Sterenn OS" width="720"></p>

Sterenn OS is an independent image with the
[COSMIC](https://system76.com/cosmic) desktop. It is built on Fedora Atomic
and the [Universal Blue](https://universal-blue.org/) base images, and
inspired by Bluefin, but it is not part of, affiliated with or endorsed by
Fedora, Universal Blue or Bluefin.

It is an atomic (bootc) system: updates are applied in the background, take
effect on the next reboot, and can be rolled back.

[![The Sterenn OS desktop with its welcome tour](https://sterenn-os.github.io/sterenn/img/screenshots/first-steps-1.webp?v=45.20261203.2)](https://sterenn-os.github.io/sterenn/screenshots/)

It comes with its own apps: a guided tour at first login, parental controls,
Sterenn OS Tools (system tools and extra software, without a terminal) and
Updates. See [why Sterenn OS](https://sterenn-os.github.io/sterenn/why/).

## Versions

<!-- versions:start (written by release-notes.yml on each stable release) -->
In the current `stable` image (Sterenn OS Polaris, F45.20261203.2):

![Fedora 45](https://img.shields.io/badge/Fedora-45-4f8dff)
![Kernel 7.3.6](https://img.shields.io/badge/Kernel-7.3.6-4f8dff)
![COSMIC 1.12.0](https://img.shields.io/badge/COSMIC-1.12.0-4f8dff)
![Mesa 26.2.8](https://img.shields.io/badge/Mesa-26.2.8-4f8dff)
![NVIDIA 620.73.04](https://img.shields.io/badge/NVIDIA-620.73.04-4f8dff)
<!-- versions:end -->

What changed in each `stable` version (packages, COSMIC, Sterenn OS):
[Releases](https://github.com/sterenn-os/sterenn/releases).

## Install

**New install:** download the live ISO from the
[website](https://sterenn-os.github.io/sterenn/), write it to a USB
stick with [Fedora Media Writer](https://fedoraproject.org/workstation/download),
boot it and start the installer from the desktop icon.

**From another bootc system** (Bluefin, Aurora, Bazzite, Fedora Atomic...):

```bash
sudo bootc switch ghcr.io/sterenn-os/sterenn:stable
sudo systemctl reboot
```

After the reboot, Sterenn OS turns on the signature check of its updates by
itself (`bootc switch --enforce-container-sigpolicy`).

`stable` moves once a week to a build that has spent a week on `testing`.
`testing` gets every daily build, and `dev` every merged change: switch with
`ujust switch-channel testing` (or `dev`) to get changes sooner.

**NVIDIA graphics cards** (GTX 16xx, RTX 20xx and newer): use the
`sterenn-nvidia` image, which ships NVIDIA's driver. For a new install,
choose NVIDIA on the website. From an installed system:

```bash
ujust enroll-secure-boot-key   # only if Secure Boot is on
sudo bootc switch ghcr.io/sterenn-os/sterenn-nvidia:stable
sudo systemctl reboot
```

Secure Boot: the standard image works with it as is (Fedora's signed kernel).
Only the NVIDIA image needs its driver's key enrolled once: on the first reboot,
a blue screen (MOK manager) shows up; choose *Enroll MOK*, then *Continue*, and
type the password `sterennos` (QWERTY keyboard layout).

## Updates and rollback

The **Updates** app shows the version you run and can go back to the previous
one. From a terminal:

```bash
ujust update          # update now instead of waiting for the automatic update
sudo bootc rollback   # go back to the previous version on next boot
```

## Developer tools

Pick them in Sterenn OS Tools, *Install apps*, or from a terminal:

```bash
ujust install-dev-tools   # Docker, VS Code, Podman Desktop and other developer tools
```

## Image signature

Images are signed with [cosign](https://github.com/sigstore/cosign) and
installed systems refuse unsigned updates. To check by hand with
[`cosign.pub`](cosign.pub):

```bash
cosign verify --key cosign.pub ghcr.io/sterenn-os/sterenn:stable
```

## Credits

Built on [Universal Blue](https://github.com/ublue-os),
[Bluefin](https://github.com/projectbluefin), [Fedora](https://fedoraproject.org/)
and [COSMIC](https://github.com/pop-os/cosmic-epoch), from the
[ublue-os/image-template](https://github.com/ublue-os/image-template) repository.

Sterenn OS is an independent project, not affiliated with any of the projects
above. Other names and logos, COSMIC (System76) and Fedora (Red Hat) among
them, are trademarks of their owners. The licences of what the image ships
are in `/usr/share/licenses`, ours and those of the crates in our programs in
`/usr/share/licenses/sterenn-os`.
