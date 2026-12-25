# Decisions

What the project chose, and why, where the code does not say it. A pull
request that changes one of these says so. A new decision gets its line
here, in the pull request that applies it.

## The system

| Decision | Why |
| --- | --- |
| Two images, `sterenn` and `sterenn-nvidia`, built from one tree and promoted together | Every edition is one more to test. NVIDIA's driver is the only part that some computers need and others cannot have |
| The kernel stays Fedora's | Secure Boot works with nothing to do on the standard image |
| `stable` moves once a week, to a build that spent a week on `testing` | A fault is found on `testing` first. An urgent fix can be promoted sooner ([maintaining.md](maintaining.md#the-weekly-stable-promotion)) |
| Updates install by themselves, with no notification | Keeping the computer up to date is not a task for a family |
| Apps are Flatpaks from Flathub. A package only when the app cannot do its work from a Flatpak | They update without the image, and stay apart from the system |
| Tailscale comes with the image, and its service runs from the first start. It joins no network until someone signs in | Reaching a computer of the family from outside then takes one sign-in, and nothing to install. The guide says how to sign in, and how to turn the service off |
| The programs of the AI assistant come from Homebrew, at the versions of the day | They are for whoever asks for them, outside the image. Homebrew keeps no older version to stay at. The models are checked by their digest |
| COSMIC Store's home, the names in COSMIC's own menus, the weather on Firefox's new tab and the base's `ujust` commands stay as their authors make them | A change of ours there would have to be made again at each of their versions |
| A missing COSMIC feature is added with a small patch, and goes once COSMIC has its own | People keep COSMIC as its authors make it ([architecture.md](architecture.md#the-image)) |
| The code is under Apache-2.0 | Anyone can use, change and share it. A file taken from another project keeps its own license |

## How it is built

| Decision | Why |
| --- | --- |
| Universal Blue's and Fedora's images are followed by tag, every other image by digest | Each daily build has their latest fixes. Its provenance and its signed list of packages say what it took |
| An image is not the same bit for bit when it is built again | It takes the packages of the day. Its signature, its list of packages and its provenance are what can be checked. Our own programs do come out the same |
| Rust is Fedora's: for the image, for the development container, and for the coverage its floors are compared with | One compiler to follow. Only the theme tool, which leaves theme files and no program in the image, builds with the Rust project's own image |
| The live ISO's tool stays at an older commit | Its newer versions build an ISO in another way. Moving means testing both editions' installs again |
| One key signs the images and the ISOs' checksums. Only the jobs that publish from `main` can use it | Installed systems know one key. Changing it takes several steps ([maintaining.md](maintaining.md#change-the-signing-key)) |

## For the people who use it

| Decision | Why |
| --- | --- |
| Everything comes in the eight languages of `build_files/first_steps/po/LINGUAS`, in the same change | No language is a second one |
| No app is ticked beforehand in a list to choose from. The ones we recommend have a star | The choice belongs to the person |
| No account, no server and no statistics of ours | What a family does on its computer stays there |
| Accounts are avatars and first names, and an administrator is not marked on the login screen | A child sees people, not rights |

## Parental controls

| Decision | Why |
| --- | --- |
| Rules apply to standard accounts, never to an administrator | An administrator can change the rules |
| Each rule is set on its own. No profile by age | Two children of the same age do not have the same rules |
| The age of an app is the one its store gives, not rounded to a rating | It is what the parent sees on the app's page |

## Left out on purpose

Looked at, and not planned: Android apps, the mirroring of a phone's screen,
and wallpapers that change with the hour or the season.
