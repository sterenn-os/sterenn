<p align="center"><img src="branding/logo/sterenn-readme-banner.svg" alt="Sterenn OS" width="720"></p>

Simple, safe Linux for the whole family, with parental controls built in. A
guided tour at first login, safe updates and system tools that need no
terminal, on the [COSMIC](https://system76.com/cosmic) desktop.

[![The Sterenn OS desktop with its welcome tour](https://sterenn-os.org/img/screenshots/first-steps-1.webp?v=45.20261227.2)](https://sterenn-os.org/screenshots/)

**[Download](https://sterenn-os.org/#download)** ·
[Guide](https://sterenn-os.org/docs/) ·
[Why Sterenn OS](https://sterenn-os.org/why/)

[![Build](https://img.shields.io/github/actions/workflow/status/sterenn-os/sterenn/build.yml?branch=main&label=Build)](https://github.com/sterenn-os/sterenn/actions/workflows/build.yml?query=branch%3Amain)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-4f8dff)](LICENSE)
[![OpenSSF Best Practices](https://img.shields.io/cii/level/18523?label=OpenSSF%20Best%20Practices)](https://www.bestpractices.dev/projects/18523)
[![OpenSSF Scorecard](https://img.shields.io/ossf-scorecard/github.com/sterenn-os/sterenn?label=OpenSSF%20Scorecard)](https://scorecard.dev/viewer/?uri=github.com/sterenn-os/sterenn)
[![SLSA Build Level 3](https://img.shields.io/badge/SLSA-Build%20Level%203-4f8dff)](https://sterenn-os.org/docs/privacy/#verify)

## Versions

<!-- versions:start (written by release-notes.yml on each stable release) -->
In the current `stable` image (Sterenn OS Polaris, F45.20261227.2):

![Fedora 45](https://img.shields.io/badge/Fedora-45-4f8dff)
![Kernel 7.3.8](https://img.shields.io/badge/Kernel-7.3.8-4f8dff)
![COSMIC 1.12.0](https://img.shields.io/badge/COSMIC-1.12.0-4f8dff)
![Mesa 26.2.8](https://img.shields.io/badge/Mesa-26.2.8-4f8dff)
![NVIDIA 620.85.02](https://img.shields.io/badge/NVIDIA-620.85.02-4f8dff)
<!-- versions:end -->

What changed in each `stable` version (packages, COSMIC, Sterenn OS):
[Releases](https://github.com/sterenn-os/sterenn/releases).

## Install

**New install:** download the live ISO from the
[website](https://sterenn-os.org/#download), write it to a USB
stick with [Fedora Media Writer](https://fedoraproject.org/workstation/download),
boot it and start the installer from the desktop icon.

**From another bootc system** (Bluefin, Aurora, Bazzite, Fedora Atomic...):

```bash
sudo bootc switch ghcr.io/sterenn-os/sterenn:stable
sudo systemctl reboot
```

After the reboot, Sterenn OS turns on the signature check of its updates by
itself (`bootc switch --enforce-container-sigpolicy`).

The first update, soon after the reboot, takes the place of the system you
came from at the next restart. To keep that system in the boot menu, run
`sudo ostree admin pin booted` before you switch.

`stable` moves every Tuesday to a `testing` build at least 3 days old, once it
has passed its tests in virtual machines: the update from the current `stable`,
the installation from the live ISO and a family's everyday use. The maintainer
can promote a newer build sooner, after the same tests.
`testing` gets every daily build, and `dev` every merged change: switch with
`ujust switch-channel testing` (or `dev`) to get changes sooner.

**NVIDIA graphics cards** (GTX 16xx, RTX 20xx and newer): use the
`sterenn-nvidia` image, which ships NVIDIA's driver. After the
installation, First steps and Control Center offer it, or in a terminal:

```bash
ujust enroll-secure-boot-key   # only if Secure Boot is on
sudo bootc switch ghcr.io/sterenn-os/sterenn-nvidia:stable
sudo systemctl reboot
```

Secure Boot: the standard image works with it as is (Fedora's signed kernel).
Only the NVIDIA image needs its driver's key enrolled once: on the first reboot,
a blue screen (MOK manager) shows up. Choose *Enroll MOK*, then *Continue*, and
type the password `sterennos` (QWERTY keyboard layout).

Updates and going back, developer tools and the image signature are in the
guide: [Updates](https://sterenn-os.org/docs/updates/),
[For experienced users](https://sterenn-os.org/docs/advanced/) and
[Check a download](https://sterenn-os.org/docs/privacy/#verify).

## Credits

Sterenn OS is an independent image, built from the
[bootable image](https://quay.io/repository/fedora/fedora-bootc) and the
packages of [Fedora](https://fedoraproject.org/). Some of its files were
copied from [Bluefin](https://github.com/projectbluefin/common)
([the list](build_files/copied-files.txt)), and the updater, the NVIDIA modules
and the [image template](https://github.com/ublue-os/image-template) come from
[Universal Blue](https://github.com/ublue-os). It is not part of, affiliated
with or endorsed by the Fedora Project, Universal Blue, Bluefin or
[COSMIC™](https://github.com/pop-os/cosmic-epoch). Other names and logos,
COSMIC (System76) and Fedora (Red Hat) among them, are trademarks of their
owners. The licenses of what the image ships are in `/usr/share/licenses`,
ours, those of the crates in our programs and the list of COSMIC programs
the image rebuilds with changes in `/usr/share/licenses/sterenn-os`.

The license of our code ([Apache 2.0](LICENSE)) does not cover the name
"Sterenn OS" and its logo:
[Use of the name and logo](https://sterenn-os.org/legal/#name).
