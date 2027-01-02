# Decisions

What the project chose, and why, where the code does not say it. A pull
request that changes one of these says so. A new decision gets its line
here, in the pull request that applies it.

## What the project is for

A desktop for a family's computer. Someone who knows nothing of computers can
install it and use it, it keeps itself up to date, and parents set the rules
of their children. What Sterenn OS adds serves this. The rest is the work of
Fedora, of COSMIC and of the apps' authors, and stays theirs.

A change that makes the system harder for a family needs a strong reason
([GOVERNANCE.md](../GOVERNANCE.md)). Something useful to a few people is
better as an app they install, or as a page of the guide.

## The system

| Decision | Why |
| --- | --- |
| Two images, `sterenn` and `sterenn-nvidia`, built from one tree and promoted together | Every edition is one more to test. NVIDIA's driver is the only part that some computers need and others cannot have |
| The kernel is Fedora's newest, whatever the base image brings. On `sterenn-nvidia`, the newest one that Universal Blue has built NVIDIA's modules for | Secure Boot works with nothing to do on the standard image, and a fix of the kernel does not wait for the base image |
| `stable` moves once a week, to a `testing` build at least 3 days old that passed the tests of a promotion | The tests look for faults, not the wait. It only leaves time for a fault of Fedora or COSMIC to be reported. An urgent fix can be promoted sooner ([maintaining.md](maintaining.md#the-weekly-stable-promotion)) |
| Computers with an AMD or Intel processor (x86_64) only | NVIDIA's modules, the live ISO and the tests are for them alone |
| No image and no mode apart for developers. Their tools are in a list, installed one by one | They need nothing changed in the system, and families do not see them |
| Our tour opens at the first login of an account, in place of COSMIC's first setup | One welcome, which knows a child from an adult and shows what Sterenn OS adds |
| Updates install by themselves, with no notification | Keeping the computer up to date is not a task for a family |
| Apps are Flatpaks from Flathub. A package only when the app cannot do its work from a Flatpak | They update without the image, and stay apart from the system |
| Tailscale comes with the image, and its service runs from the first start. It joins no network until someone signs in | Reaching a computer of the family from outside then takes one sign-in, and nothing to install. The guide says how to sign in, and how to turn the service off |
| The programs of the AI assistant come from Homebrew, at the versions of the day | They are for whoever asks for them, outside the image. Homebrew keeps no older version to stay at. The models are checked by their digest |
| COSMIC Store's home, the names in COSMIC's own menus, the weather on Firefox's new tab, the English page of the first Firefox window of an account and the base's `ujust` commands stay as their authors make them | A change of ours there would have to be made again at each of their versions |
| A missing COSMIC feature is added with a small patch, and goes once COSMIC has its own | People keep COSMIC as its authors make it ([architecture.md](architecture.md#the-image)) |
| The code is under Apache-2.0 | Anyone can use, change and share it. A file taken from another project keeps its own license |

## How it is built

| Decision | Why |
| --- | --- |
| The image starts from Fedora's bootable image, made for servers, and `02-desktop-base.sh` adds what a desktop computer needs | Fedora makes it every day, and nothing stands between its packages and ours. What we take from others is then a list in this repository |
| NVIDIA's modules are the ones Universal Blue builds and signs | Building them here means a Secure Boot key of our own to protect, and one more key to enroll on each computer |
| Fedora's images are followed by tag, every other image by digest | Each daily build has their latest fixes. Its provenance and its signed list of packages say what it took |
| An image is not the same bit for bit when it is built again | It takes the packages of the day. Its signature, its list of packages and its provenance are what can be checked. Our own programs do come out the same |
| Rust is Fedora's: for the image, for the development container, and for the coverage its floors are compared with | One compiler to follow. Only the theme tool, which leaves theme files and no program in the image, builds with the Rust project's own image |
| One live ISO, of the standard edition | One download for everybody, with nothing to choose. NVIDIA's driver is a click away once the system is installed, and only those who take it with Secure Boot on have a key to allow |
| The website is on GitHub Pages | A workflow of this repository publishes it, with no other account and no other secret |
| One key signs the images and the ISO's checksum. Only the jobs that publish from `main` can use it | Installed systems know one key. Changing it takes several steps ([maintaining.md](maintaining.md#change-the-signing-key)) |

## For the people who use it

| Decision | Why |
| --- | --- |
| Everything comes in the eight languages of `build_files/first_steps/po/LINGUAS`, in the same change | No language is a second one |
| No app is ticked beforehand in a list to choose from. The ones we recommend have a star | The choice belongs to the person |
| Backups go to another drive or a cloud account. No snapshots of the disk | A snapshot is lost with its disk, and deleted files go on filling it |
| No account, no server and no statistics of ours | What a family does on its computer stays there |
| Accounts are avatars and first names, and an administrator is not marked on the login screen | A child sees people, not rights |
| The texts of the space capsules are written for a child of ten, or for a parent to read aloud | The rest of what a child sees is simpler. Here, shorter sentences would leave out what makes the picture worth a look |

## Parental controls

| Decision | Why |
| --- | --- |
| Rules apply to standard accounts, never to an administrator | An administrator can change the rules |
| Each rule is set on its own. No profile by age | Two children of the same age do not have the same rules |
| The age of an app is the one its store gives, not rounded to a rating | It is what the parent sees on the app's page |
| When the check of a login fails by itself, the login goes on | A fault of ours must not lock a family out. The service closes the session if the rules say so |
| The parental code gives time and answers a request, nothing else | It is typed in front of the child. The rules need a parent's password |
| Which sites are for adults is CleanBrowsing's work, not a list of ours | A list made by hand is out of date the day it is written. Parents add their exceptions |
| The parental controls are not a separate program for other systems | They rely on the login screen, the desktop and the web filter of this one, tested together |

## Left out on purpose

Looked at, and not planned: an account for guests, Android apps, the
mirroring of a phone's screen, computers with an ARM processor, a launcher
that restarts in Windows, and wallpapers that change with the hour or the
season.

Waited for from COSMIC, and not made here meanwhile: night light, live
captions, fingerprint reading in the settings, the permissions of apps, and
apps that open again after a restart.
