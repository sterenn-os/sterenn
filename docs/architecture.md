# How Sterenn OS is put together

A map of the repository for someone who opens it for the first time: what
is built, where each part lives and how the parts talk to each other. File
headers only say what their file is for. The overall picture is here, in
one place. For day-to-day operations see [maintaining.md](maintaining.md),
for changes and translations [CONTRIBUTING.md](../CONTRIBUTING.md).

## The image

Sterenn OS is a bootable container image: Fedora's own bootable image, the
COSMIC desktop from Fedora's packages, and what this repository adds. Two
images are built from the same tree, `sterenn` and `sterenn-nvidia`
(NVIDIA's own driver).

| Where | What |
| --- | --- |
| `Containerfile` | The image: runs `build_files/build.sh`, which runs the numbered scripts in order |
| `build_files/NN-*.sh` | One step each: files, COSMIC, the rebuilt programs, packages, services, checks (`99-tests.sh`) |
| `Containerfile.helpers` | The programs compiled for the image, one stage each, cached by their own inputs (`just helpers-keys`) and attested by `build-helpers.yml` |
| `system_files/` | Files copied into the image as they are: scripts, services, COSMIC defaults, polkit rules |
| `iso_files/` | What only the live ISO has: its language screen and session start, welcome launcher, installer settings, time zone from the network, and the dock's flatpaks the installer copies to the disk |
| `branding/` | Logo, wallpapers, fonts, the Firefox theme, and the scripts that draw them |
| `Justfile` | The same build on a developer's computer (`just build`), and the lint |

Some COSMIC programs are rebuilt from Fedora's own source package with a
small patch, so that they keep Fedora's version and build flags:

| Folder | Program | Why | Goes when |
| --- | --- | --- | --- |
| `build_files/greeter` | Login and lock screens, and their service | Our wallpaper, the row of accounts, "Switch user", the texts COSMIC lacks in Spanish and Italian, zbus 6.11.0 and 5.19.2 (RUSTSEC-2026-0740) | "Switch user": once COSMIC has its own. zbus: once Fedora's package has 6.10.0 and 5.19.2 or later. The build stops in the first case, and skips the patch in the second. The rest is Sterenn OS's own and stays |
| `build_files/compositor` | The compositor | A black screen until the wallpaper is drawn, instead of a gray flash. Without a graphics card (virtual machines without 3D), window captures and the workspaces overview no longer end the session | Color: once COSMIC's color before the wallpaper is black or follows the theme. Captures: once COSMIC's software renderer gets the shaders itself and the overview uses the separate software renderer (each change says so in `build.sh`) |
| `build_files/applets` | Panel applets | "Switch user" in the power menu | Once COSMIC has its own (the build stops then) |
| `build_files/osd` | The system's password dialog | It says why it asks for a password, and names its field, in the language of the session instead of English | Once COSMIC gives polkit the session's language |
| `build_files/filemanager` | COSMIC Files | The user folders (Documents, Music…) keep their icons under `/var/home`. The desktop icons no longer panic when the scale changes without a graphics card. .7z and .rar archives are extracted like zip ones (`sterenn-tools --extract`). The texts COSMIC lacks in Spanish, Italian and Dutch | Icons: once COSMIC Files finds the user folders by their real path (the Projects, Games and Family icons stay). Panic: once iced no longer panics there. Archives: once COSMIC Files extracts them itself, password included. Texts: once COSMIC has them |
| `build_files/store` | COSMIC Store | FlatPark listed as a source, off until the user adds it. COSMIC Store's untranslated texts translated. No system update offered while a version left with "Go back" is set aside | FlatPark stays while Sterenn OS offers it. Texts: once COSMIC Store translates them. The system update: once COSMIC Store knows the versions set aside |

Each patch is applied with no fuzz: when a new COSMIC no longer takes it,
the build fails and the update waits for the patch. Workarounds of other
programs say in their first comment when they can go.

Other folders of `build_files` that are not a step of their own:

| Folder | What |
| --- | --- |
| `cursor_theme` | The Bibata cursors recolored (`bibata.sh`, a stage of `Containerfile.helpers`), from the sources kept in `bibata/` |
| `image-diff` | What each image adds to its base (packages, units, setuid programs, polkit and D-Bus rules), one line each with its reason: `99-tests.sh` fails when the image differs (testing builds of `main` only warn and open an issue when package names alone differ) |
| `previous_defaults` | Former default settings that `sterenn-migrate-defaults` recognizes in an account, to bring it to the new default (its `README.md`) |

## Dependencies

How they are chosen:

- The image starts from Fedora's bootable image
  (`quay.io/fedora/fedora-bootc`), which `02-desktop-base.sh` turns from a
  server's base into a desktop computer's.
- Programs come from Fedora's packages when Fedora has them. The rest comes
  from negativo17 (video formats and the graphics drivers that decode them),
  Homebrew (`ghcr.io/ublue-os/brew`), uupd (Universal Blue's updater), built
  from its source, and Tailscale's repository. The NVIDIA image adds NVIDIA's
  driver from negativo17 and the kernel modules built and signed by Universal
  Blue (`35-nvidia.sh`). After the build, only the repositories of Fedora and of
  the codecs stay on (`90-cleanup.sh`).
- A program taken from its project's releases has a fixed version or commit.
  The build checks it against the project's checksum or signature when there
  is one.
- A Rust crate is added when the standard library and the crates already
  used are not enough. `core/`, `pam/` and `keys/` ("The apps", below) accept
  only the crates of their list. `deny.toml` sets the sources and licenses
  allowed for every crate, and refuses one with a known vulnerability.
- Some files of `system_files` were copied from other projects, most of them
  from Bluefin (`projectbluefin/common`): `ujust` and part of its commands, the
  hooks of the first start, the settings of the shells, the rules for
  controllers, keyboards and other devices. `build_files/copied-files.txt` names
  each one, with its origin and license.
- npm packages build the website's search, and check its pages, Renovate's
  configuration and the development container. None of them is in the image.
- The apps people install come from Flathub, and from Homebrew for
  command-line tools. They update separately from the image.

How they are obtained:

- Container images are pulled by tag for Fedora's, so that each build has
  their latest updates, and by digest for the others (`Containerfile`,
  `Containerfile.helpers`, `Justfile`).
- Fedora signs its packages, not its images. Before anything of the bootable
  image runs, `just verify-base` checks each file in it against the packages
  that Fedora's key signed, that none was taken away, and that its
  configuration holds nothing for a build to run. The files and links that no
  package has are in `build_files/verify-base/verify-base.txt`, with their
  content when they run or hold settings. `just build-helpers` does the same
  with the container image in which our programs are compiled
  (`verify-helpers.txt`).
- Crates follow each `Cargo.lock` (`--locked`), npm packages each
  `package-lock.json` (`npm ci`), and GitHub Actions are pinned by commit.
- dnf installs Fedora's packages during the build.

How they are tracked:

- Each image has a signed SBOM (SPDX) of all its packages, of the crates built
  into our programs and of what the build takes from GitHub. Each live ISO has
  one too, which adds what its live session has beside the image. The build
  compares what the image adds to its base with the lists in
  `build_files/image-diff/`.
- Renovate (`.github/renovate.json5`) opens pull requests for new image tags
  and digests, Actions, and versions written in the build scripts. Most small
  updates merge once every check passes. Major ones wait for a maintainer.
- `check-cosmic-version.yml` looks for new Fedora and COSMIC versions every
  day, and `fedora-fixes.yml` lists the security fixes missing from
  `stable` and `testing`, and what we build from that has stopped moving.
- cargo deny checks the crates, npm audit the npm packages and zizmor the
  actions, in every pull request that changes them and again every week
  (`lint.yml`, `check-app-sources.yml`).
- `check-app-sources.yml` also says each week which of the copied files their
  project has changed since.
- `docs/sterenn.openvex.json` tells scanners which known flaws of these
  components do not affect the images, and why, or what to do when one does
  (OpenVEX).

## The defaults

| What | Where | Notes |
| --- | --- | --- |
| COSMIC settings | `system_files/usr/share/cosmic/`, the theme computed by `build_files/theme` | `tests/check-cosmic-config.sh` holds the version of each program's settings. `sterenn-migrate-defaults` brings existing accounts to a new default |
| Firefox (Flatpak) | `system_files/usr/share/sterenn/firefox/policies/policies.json` | Enterprise policies. None is locked but the new tab's first shortcuts (none), which Firefox only reads locked: a person still adds their own. `sterenn-firefox.conf` (tmpfiles.d) copies them to `/var`, where the Flatpak reads them, at each boot |
| Apps installed at first boot | `system_files/usr/share/flatpak/preinstall.d/sterenn.preinstall` | Flatpaks from Flathub (`flatpak-preinstall.service`). What they reach beyond their own folders, and why: `tests/app-permissions.txt`. The same list is in `system-flatpaks.Brewfile` for `ujust reset-default-apps`. Those pinned to the dock come in the live ISO instead (`iso_files/configure_live_iso.sh`) |
| The cards offered the NVIDIA edition | `system_files/usr/share/sterenn/nvidia-oldest-card` | The oldest card (its PCI id) that NVIDIA's driver supports. The tour and Tools offer the edition from that card on (`edition.rs`). The build of the NVIDIA image compares it with the list that comes with the driver |

What the Firefox policies set: uBlock Origin, the Sterenn theme and the
Sterenn Download Manager extension installed once (`Extensions.Install`:
each can then be removed, and only a changed list installs them again), no
telemetry, studies, sponsored content or recommendations, Global
Privacy Control and HTTPS-Only mode on, no update checks (Flatpak updates
Firefox), no Terms of Use screen at the first start (the policy accepts
them, and data sharing stays off), the Home button after Reload, and extensions
starting their programs from the browser's own folder rather than through
a portal (the Downloads relay, below). Tracking
protection stays on "Standard", which already includes Total Cookie
Protection ("Strict" breaks some sites). DRM, Sync, history and cookies keep
Firefox's defaults. A child with a web filter gets more policies (Parental
controls, below).

## The apps

`build_files/first_steps` is one Cargo workspace for everything Sterenn OS
adds on screen. All sources are in `src/`. A lint keeps each file under
1,000 lines.

| Package | Builds | Role |
| --- | --- | --- |
| root (`sterenn-apps`) | `sterenn-apps` (`multicall.rs`) | The apps with a window, one program: they share most of their code (libcosmic, the look, the translations), which it carries once. Each app is a link to it in `/usr/libexec` (`sterenn-tour`, `sterenn-tools`, `sterenn-parental-controls`, `sterenn-sky`, `sterenn-capsule`, `sterenn-downloads`), and the name it is started under says which app runs. `sterenn-apps APP [OPTION...]` runs an app by its name |
| `apps/tour/`, `apps/tools/`, `apps/parental/`, `apps/sky/`, `apps/capsule/`, `apps/downloads/` | One library each: `sterenn_tour` (`main.rs`), `sterenn_tools` (`tools.rs`), `sterenn_parental_controls` (`parental.rs`), `sterenn_sky` (`sky.rs`), `sterenn_capsule` (`capsule.rs`), `sterenn_downloads` (`downloads.rs`) | Each app with a window, its modules and its unit tests. The program runs its `main` |
| `shared/` | library `sterenn_apps` (`lib.rs`) | What the apps share: the look (`style.rs`), the failure card (`failure.rs`), what is read from the system (`system.rs`) |
| `core/` | library `sterenn_core` (`core.rs`), `sterenn-parental-daemon`, `sterenn-family-folder`, `sterenn-backup`, `sterenn-boot-names`, `sterenn-torrent-gate` | What needs no window: translations (`i18n.rs`), the parental rules, the service that applies them, the Family folder, the family backup, the names in the boot menu, the torrents' root gate. Built without libcosmic, from serde_json alone (the lint refuses another crate) |
| `downloads/` | `sterenn-downloads-engine` | The downloads' engine: `sterenn_core` and libcurl, the system's (the `curl` crate without its own copy) |
| `relay/` | `sterenn-downloads-relay` | What a browser starts to reach the engine: the standard library alone, linked static |
| `pam/` | `pam_sterenn_parental.so` | The check of each login (login screen, text console, SSH), built with no crate at all (the lint refuses one) |
| `keys/` | `sterenn-family-keys` | The linked computers' keys, as root: linking with a code, signing and checking answers. `sterenn_core` and the curve25519, Ed25519 and SHA-2 crates alone (the lint refuses another) |
| `link/` | `sterenn-family-link` | The linked computers' link service, as an account of its own: Avahi over D-Bus (zbus), TLS 1.3 (rustls on AWS-LC) |

A process of an app keeps the app's name: its command line and process
name are the link's, and only its executable (`/proc/<pid>/exe`) is
`sterenn-apps`. The parental controls service recognizes a child's agent
by both (`parental_session.rs`).

The apps use libcosmic at the commit of COSMIC's own first-run assistant,
so they look like it. `check-cosmic-version.yml` moves that pin with each
COSMIC version. Their windows follow [interface.md](interface.md): the
sizes, the way back, the errors, the texts.

### The tours (`main.rs`, `tour_*.rs`)

| Command | Window |
| --- | --- |
| `sterenn-tour` | "First steps", opened once at a new account's first login. A child's account gets three pages of its own: its picture, its rules, its apps (`tour_child.rs`) |
| `sterenn-tour --live` | The live ISO's welcome: the language and the display, whether the computer is ready, things to try, the button that starts the installer (`tour_live.rs`) |
| `sterenn-tour --live-start` | The live ISO's language screen, the only window of a compositor of its own before the desktop starts: the language, the keyboard, accessibility (`live_start.rs`, `live_locale.rs`). With `--window`, the same in a window, from the welcome's Change |
| `sterenn-tour --open FILE` | What a downloaded `.exe`, `.msi`, `.deb` or `.rpm` opens: why it does not install, and a search in COSMIC Store |
| `sterenn-tour --shortcuts` | The "Keyboard shortcuts" app |
| `sterenn-tour --belongings` | "Bring your things" from the old computer |
| `sterenn-tour --check` | No window: every text of the tours is in their catalog (the image test) |
| `sterenn-tour --check-shortcuts FILE...` | No window: every shortcut of the sheet is one COSMIC has, in its defaults or the files given (the image test) |

### Control Center (`tools.rs`, Tools in the code)

Tools named after what people want to do, under a menu of a few themes
(`tool_list.rs`, `tools_menu.rs`). A theme's page has a row for each of its
tools, saying how things are, with the tool's own action on the row (Check
now, Set up, Clean up…). Install apps, Make it yours and Advanced are the
tool's page itself. The search is in the header bar
(`overview_search.rs`). The essentials, the page the window opens on, also
says what needs attention on the other pages (`overview_status.rs`,
`tools_status.rs`), as the menu has no badges. The header bar's switch puts
a page of large tiles in the menu's place (`tools_tiles.rs`), a choice each
account keeps as an empty file, `~/.config/sterenn-tools/tiles`. The tools are
drawn by `tools_view.rs`. Their code and state live in a few pages, and a tool may
show parts of several. In the live ISO's trial session (`rd.live.image` on
the kernel's command line, `live.rs`), the window opens on Install apps and
keeps only what works before installing: Install apps, Make it yours,
Devices and Your computer (`tools_account.rs`). An app installed there goes
into memory: it is refused when it would leave less than 1 GB free
(`flatpaks.rs`).

| Menu | Tools | Page |
| --- | --- | --- |
| The essentials | Update | `updates_page.rs`, `updates_status.rs`, `update_progress.rs` |
| | Protect your files (the family backup, Déjà Dup under Other backups) | `tools_backup.rs`, `tools_backup_form.rs` (the set-up and who is backed up), `tools_backup_restore.rs` (Get files back), `tools_backup_view.rs` |
| | Parental controls | Opens the Parental controls app |
| | Free up space | `maintenance.rs`, `housekeeping.rs` |
| Install apps | Install apps, with Web apps and Microsoft fonts one level down | `more.rs`, `apps.rs`, `devtools.rs`, `flatpaks.rs` (GeForce NOW from NVIDIA's repository), `webapps.rs`, `webapp_*.rs` |
| Make it yours | Make it yours (the page a child's window opens on), with Your picture one level down and the wallpaper in COSMIC Settings | `more.rs`, `display_size.rs`, `tools_picture.rs`, `tools_account.rs` (the header's account chip opens it) |
| Devices | Print and scan | `more.rs` |
| | Your phone: an Android phone linked with KDE Connect (its daemon on the session bus), an iPhone with LocalSend or a cable | `tools_phone.rs`, `phone_link.rs` |
| | Drawing tablet (only with a tablet plugged in, or OpenTabletDriver installed) | `more_devices.rs` |
| | In Settings: Displays, Sound, Bluetooth (with an adapter), Mouse and keyboard | Open COSMIC Settings' pages (`tools_menu.rs`) |
| Your computer | Its name, above the rows, and Rename… | `tools_menu.rs`, `more_name.rs` |
| | What's inside, ROG Control Center on a ROG or TUF laptop | `more.rs`, `hardware.rs`, `more_devices.rs` |
| | Spare the battery (only with a battery), NVIDIA driver (while the NVIDIA edition is offered, waits for the restart, or its driver waits to be allowed). The offer is also on the first page (`Summary::Offers`), until No thanks | `more.rs` |
| | Other disks (only with another disk) | `more_disks.rs`, `disks.rs` |
| | Change computers | `more_transfer.rs`, `transfer.rs` |
| When something is wrong | Go back, Repair | `updates_rollback.rs`, `more.rs` |
| | Get help, its AI assistant (technical details shown, not on a child's account, x86_64 with Homebrew) | `help.rs`, `ai.rs` |
| | Get help from someone close: RustDesk (Flathub, installed for everyone at its first use), started for the time of a call and stopped from the page. Its own window shows the ID and the one-time password (not on a child's account) | `tools_remote.rs` |
| | First steps again | Opens the first steps tour |
| Advanced (not on a child's account: neither in the menu nor in the search) | Technical details, update channel, an older version, firmware settings | `tools_details.rs`, `updates_page.rs`, `more.rs`, `tools_account.rs` |
| Settings | Opens COSMIC Settings (the page shown stays) | `tools_menu.rs` |

| Command | What it does |
| --- | --- |
| `sterenn-tools` | The window, on The essentials |
| `sterenn-tools --tool NAME` | The window, on one tool (`Tool::name`) |
| `sterenn-tools --updates` | The window, on Update (the Updates launcher) |
| `sterenn-tools --quick` | The quick menu (Super + Alt + Space, `quick.rs`) |
| `sterenn-tools --found apps:N` | The window, on what the quick menu found inside a page: a kind of apps, its list open (`--found name`: the computer's Rename dialog, `tools_start.rs`) |
| `sterenn-tools --restore` | Change computers, choosing a settings file to take back |
| `sterenn-tools --housekeeping` | No window: empties the old trash, warns when the disk is almost full (a user timer) and when the family backup's drive is full, almost full or its last copy old (an administrator's session). The new apps of the image join the person's own copy of the app list's folders (`webapp_folder.rs`) |
| `sterenn-tools --backup-ended` | No window: the family backup's warning, at once when a copy ends (a user path unit) |
| `sterenn-tools --board` | The family board's own window (`board.rs`, with its launcher) |
| `sterenn-tools --board-login` | At sign-in (autostart): the family board when notes wait |
| `sterenn-tools --session-watch` | No window: the session's watch (`session_watch.rs`, a user service). Which app the computer closed when it ran out of memory, with Open again (`watch_memory.rs`: a unit of the session's systemd whose result is `oom-kill`). USB sticks and memory cards written within seconds of a save, and a notification while Eject still writes, when one can be unplugged, when it is still in use, or when it was pulled out too early (`watch_usb.rs`, UDisks). The notes that arrive on the family board (`watch_board.rs`, below) |
| `sterenn-notify` (`notify.rs`, a link to `sterenn-tools`) | No window: shows a notification as `notify-send` does, with the same options (`--app-name` `--icon` `--urgency` `--expire-time` `--replace-id` `--action` `--print-id` `--wait`), its title and its body on the standard input (`notice.rs`). The parental controls and Downloads use it: a program's arguments, where `notify-send` takes them, can be read by every account, and those words hold a site refused, a child's request or a file's name. With `--after-close`, it takes the place of a window closed before something it started has ended (`after_close.rs`), waits for that end and tells it |
| `sterenn-tools --extract ARCHIVE FOLDER` | No window: extracts a .7z or .rar archive for Files (its patch, `build_files/filemanager/patch.py`) with the official 7-Zip (`/usr/libexec/sterenn-7zip/7zz`) in a sandbox that sees only the archive's folder, read only, and the new folder (`extract.rs`). The password comes on its input. It writes its progress, and why it failed in the session's language |
| `sterenn-tools --display large` | No window: Display "Large", or `normal` (`display_size.rs`, run by the boot test) |
| `sterenn-tools --status` | No window: what Update would show, as text (`updates_status.rs`, for the tests and the screenshots) |
| `sterenn-tools --older` | No window: the older stable versions Update would offer |
| `sterenn-tools --switch-user-failed` | No window: says in the session's language that the screen could not be locked (`sterenn-switch-user`) |
| `sterenn-tools --check` | No window: every text of Tools is in its catalog (the image test) |

Each button runs the same program as the matching `ujust` command, so the
terminal and the window do the same thing. A change that fails always shows
the same card, in a dialog over the window (`failure.rs`).

### Parental controls (`parental.rs`, `parental_*.rs`)

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-parental-controls` | The parent | The window: child accounts, their rules, their week |
| `sterenn-parental-controls --user NAME` | The parent | The window on a child's page (`--tab apps`, `internet` or `history`: on that tab), or its list of applications with the age each Flatpak declares (`--apps`, `parental_ages.rs`) |
| `sterenn-parental-controls --add` | The parent | The window adding a child |
| `sterenn-parental-controls --checkup` | The parent | The family check-up: what to check so that the rules hold (`parental_checkup.rs`) |
| `sterenn-parental-controls --family` | The parent | "Who uses this computer?": the adults and the children in one list, a button to add each (`parental_family.rs`) |
| `sterenn-parental-controls --panel` | Every session (COSMIC's panel) | The time left as a disc in a child's panel (`parental_panel.rs`). Nothing shows for an account without time rules |
| `sterenn-parental-controls --agent` | Every session (autostart) | In a child's: warns before the session closes, hides the applications not allowed from its launcher and its dock (`parental_dock.rs`), links Firefox to a child's rules (`parental_browsers.rs`), tells the service which app is in front, shows what the service refused with "Ask a parent" and the parent's answer. In a parent's: the children's requests waiting (`parental_agent_asks.rs`) |
| `sterenn-parental-controls --more-time` | The child, with a parent's password or the parental code | Gives more time there and then |
| `sterenn-parental-controls --ask site\|app\|time NAME` | The child, from the notification of what was refused, or from "More time" (`time`) | Sends the request to the parents, here and on the linked computers. A parent who is there can allow it until midnight with their password or the parental code (`parental_ask.rs`). `-` for the name: it is read on the standard input, as every account can see the arguments of a program |
| `sterenn-parental-controls --check` | The image test | No window: every text of the app is in its catalog |
| `sterenn-parental-daemon run` | root (`sterenn-parental-controls.service`) | Counts screen time, closes sessions, sets up each child's web filter, stops apps that are not allowed, closes Downloads' video tool to the children not allowed to save videos, stops the torrents of a child no longer allowed them, writes the browsers' rules of a child with a web filter (`parental_browser_rules.rs`), has the boot menu's entries locked while an account has rules (`parental_boot.rs`). It tells systemd at each turn that it runs (`parental_alive.rs`), and is started again after three minutes without a word. What it asks the system about the accounts is kept until `/etc/passwd` or `/etc/group` changes (`parental_who.rs`) |
| `sterenn-parental-daemon login-check` | root, from PAM | Refuses a login at bedtime or once the day's time is used, and a text console or SSH to a child who may use no terminal |
| `sterenn-parental-daemon refusal` | root, from PAM | The login screen's message, in the system's language, when `login-check` refuses without one |
| `sterenn-parental-daemon status` | root, the tests | What the rules allow each child now, as text |
| `sterenn-parental-daemon forget USER` | root, from `sterenn-parental-helper` | Erases an account's rules and what the service kept about it, when the account is deleted. The service does the same when it sees that an account was removed, or made again under the same name with a new home folder (not when both happen between two of its looks at the accounts), and erases what was still being written then |
| `sterenn-parental-daemon code-set`, `code-check` | root, from the helpers | Saves the parental code (its yescrypt hash, `code.hash`, root's alone) and checks a code typed. Wrong codes lead to a wait that grows (`parental_code.rs`) |
| `sterenn-parental-daemon ask USER site\|app\|time NAME` | root, from `sterenn-parental-ask` | Keeps a child's request, only for what the service refused it lately, ten at most, or for more time (one at a time, until midnight) (`parental_requests.rs`, `parental_asks.rs`) |
| `sterenn-parental-daemon answer USER site\|app\|time NAME today\|always\|no\|undo` | root, from the helpers | Keeps a parent's answer. What is allowed today is added to the child's rules until midnight, time is given at once. With `from LINK REQUEST BY`, from `sterenn-family-keys`: a linked computer's answer, for that request alone |
| `sterenn-parental-daemon boot-menu lock\|unlock` | root (`sterenn-boot-menu@.service`) | Writes the password that editing an entry of the boot menu asks for, or takes it away (`parental_boot.rs`) |
| `sterenn-parental-daemon password-check USER PARENT` | root, from `sterenn-parental-extend-code` | Whether the password on its standard input is that parent's (an administrator with a password), for more time on the child's screen. Noted with the codes, with tries and a wait of its own: wrong codes never keep a parent from typing their password (`parental_code_check.rs`) |
| `sterenn-parental-daemon code-waits` | root, from `sterenn-parental-extend-code --waits` | When a code, and a password, can be typed again after too many wrong ones, for the child's "More time" window to say so as it opens |

Rules are JSON files in `/var/lib/sterenn/parental-rules/<user>.json`, the
same whichever version of the system starts (older images kept them in
`/etc/sterenn/parental-controls/`, moved at boot by
`sterenn-parental-rules-move.service`). After "Go back", the older version
keeps the true-or-false rules it does not know (both `sterenn-parental-helper`
and `parental_rules.rs`).

Each version has its own `/etc`, so its own accounts: an account made since
the last update does not exist in the version before it.
`sterenn-family-folder sync` notes the accounts of the version that runs in
`/var/lib/sterenn/accounts.json` (`accounts_seen.rs`), which tells an
account removed from one that another version has, and since when each
account has its name. `accounts.json.bak` holds the same, read when the
first one is damaged. Both name accounts that are gone, so only
administrators read them. What `/var` holds for an account of another
version stays there until that version runs again, for half a year at most:
a child's rules and times in `/var/lib/sterenn/parental-aside/<user>/`
(`parental_aside.rs`), its box on the family board, its torrents, its
journal and the memory of its programs that crashed where they are. Once
the account is removed from the version that last had it, after that half
year, or when another account gets its user id, `sterenn-family-folder
sync` removes these four: the torrents, the journal and the crashes are
kept under a user id, and the next account made gets the same one. For the
same reason the home folder, which Settings leaves there, becomes root's
alone. It is given back when the account is there again, with the same user
id: in the version before, or made again. A child's account that got a new
name keeps its rules and times, however many times it changes: after 15 to
30 seconds, the service gives them to the account with the same user id and
the same home folder, even moved (`parental_who.rs`). `accounts.json` keeps
that folder's number and the account's former names. `usermod` moves the
folder after it has written the new name: an account noted without its
folder keeps under `awaited` the folder and the names of the account that
had its user id just before, the same one if that folder becomes its own.
The rules stay with the old name when another account gets it before the
service has moved them, and are set aside when the new name has a capital
letter or a dot, which the parental controls do not accept. After "Go
back", a version that still has the old name does not find the rules if the
home folder was moved.

What the service keeps (screen time,
more time, sites refused, a child's requests and the answers) is in
`/var/lib/sterenn/parental-controls/`. While the disk is too full for a new
file, the screen time is kept in an attribute of the file there
(`parental_usage::LATER`), so a restart does not start the count again, and
the family check-up says so (`/run/sterenn/parental-alive`). On btrfs, an
attribute still fits once an account's files leave no room for a new one.
On ext4, root has room of its own. A
child can read its own screen time, not another child's. A year of days is kept for the History tab, one
file a month in `<user>.history/`, which only the administrators read, as
the codes typed (`code-attempts`). Read rights are given (the `wheel` group,
an ACL for the child), never taken from the children's group: a process in a
container can leave its groups behind. A child's rules are for the parents
and that child alone: on any other account the parent's window opens locked,
and a parent's password unlocks it (`parental_access.rs`).
`sterenn-parental-helper read` then hands it the files, which it keeps in
memory (`parental_files.rs`) until it closes, or until it comes back in front
once polkit no longer remembers the password.

Homebrew belongs to the first account of the computer, and every account runs
its programs. When that account gets a child's rules,
`sterenn-parental-helper` closes Homebrew to the other accounts: the folder
around it is root's, and open to that child. `sudo` and root's shells leave it
out too. The helper opens Homebrew again when a parent says that the account
is no longer a child's.

A child with a web filter has browsers without a VPN, unless a parent
allowed them ("Block browser VPNs", `Rules::blocks_browser_vpns`). The
browsers' own policies do it (`parental_browsers.rs`): no built-in VPN, no
extension with the `proxy` permission, no proxy nor DNS server of the
browser's own, and no Tor windows in Brave. The other extensions stay allowed.
The same policies open no page of two hosts that "Only allowed sites" always
lets the sites load files from, and where anyone can put a page
(`parental_sites::LOADED_ONLY`), even when a parent allows one of them: the
children share these files. The other accounts have none of these policies.

| Browsers (Flatpaks) | Where the policies are | How only the child's browser reads them |
| --- | --- | --- |
| Firefox, Zen, Floorp | `/var/lib/sterenn/browser-rules/<browser>/`, the same for every child | Flatpak looks for the browser's `systemconfig` extension in the account's own folder first. The session's agent makes a link there |
| Brave, Chrome, Chromium | `zz-sterenn-child-<uid>.json` in the folder each reads its policies from | An ACL gives the file to that child alone. The browser leaves out a file it cannot read |

Both are root's. The applications check (`parental_watch.rs`) looks at each
of these browsers from inside its sandbox, and closes one that does not read
that very file: opened before the rules came, or without them. A parent sees
a warning next to the browsers with a VPN and no such policies (`without_rules`)
in the list of applications.

### Linked computers (`family_keys.rs`, `family_link.rs`)

A parent can answer the children's requests from another Sterenn OS
computer of the home, on the same network: the two computers are linked
once, with a 6-digit code shown on one and typed on the other. The rules
and every decision stay on the child's computer.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-family-keys link` | root, from `sterenn-parental-helper link` | Links two computers: the first one shows a code for 10 minutes, the second finds it on the network and the parent types the code, or shows one there instead. Both run CPace (`family_cpace.rs`) on that code, one try per code, and keep each other's keys (`family_pairing.rs`) |
| `sterenn-family-keys unlink ID` | root, from the helper | Forgets a linked computer at once, even if it is off, then has the link service tell it, so that it says so to its parents |
| `sterenn-family-keys answer LINK REQUEST USER KIND NAME ANSWER BY` | root, from `sterenn-parental-helper answer-remote` | Signs a parent's answer to a linked computer's request with this computer's answer key (Ed25519, root's alone), for the link service to deliver. A refusal waits for the window's Undo (`family_answers.rs`) |
| `sterenn-family-keys undo REQUEST` | root, from the helper | Takes back an answer not delivered yet |
| `sterenn-family-keys apply` | root (`sterenn-family-link-apply.service`) | Checks each answer that came: from a linked computer, signed with its key, for this computer, recent ("today": signed since midnight), for a request that still waits. Then gives it (`sterenn-parental-daemon answer ... from`, `sterenn-parental-helper allow` for "always") |
| `sterenn-family-link` | `sterenn-link` (`sterenn-family-link.service`) | Announces this computer on the network (Avahi), finds the linked ones, and carries the lists and the answers over TLS 1.3, each side's key checked against the one kept at linking (`family_link_tls.rs`). It holds no key that grants anything: it can delay or drop a message, not make one |

In the parent's window, a row under the parental code links a computer,
then opens "Linked computers" to unlink one (`parental_link.rs`). The
requests of the linked computers' children come on the same card as this
computer's, with the computer's name, and an answer goes through
`sterenn-parental-helper answer-remote` (`parental_answer.rs`,
`parental_linked.rs`). A link that no longer works (unlinked on the other
computer, or that computer has a newer version) is a point of the family
check-up, and no request is sent there. In a child's "More time" window,
"Ask" sends a request for time when no parent is there.

The link service writes in `inbox/`, `remote/` and `service/`: root opens
what it finds there with `read_shared` (`family_keys.rs`), which takes a
regular file of a limited size and follows no link. The words of each
message are read in one place (`family_messages.rs`).

Files, in `/var/lib/sterenn/family-link/` (`parental_links.rs`): `id`
(this computer's link id), `answer.key` (root's alone), `links/` (each
linked computer's keys, root's alone), `peers.json` (their names and link
keys), `outbox.json` (the children and their requests, written by the
parental service for the linked computers, `parental_outbox.rs`),
`remote/` (the lists the linked computers sent, readable by the
administrators), `send/` and `inbox/` (the answers on their way),
`answered.json` (the answers given here) and `service/` (the link
service's own key and what it saw of each computer, `status.json`, which
every account reads: a child's window says whether its request reached
the other computer). The
firewall's `sterenn-family-link` service (port 48621/TCP) is opened with
the first linked computer and closed with the last, as the link service
is turned on and off.

### The Family folder (`family_folder.rs`)

`/var/home/Family` is one folder that every account sees. The accounts of
the `sterenn-family` group add and change files there. A child whose parent
turned "Family folder" off in Parental controls is left out of the group
and can only open them.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-family-folder sync` | root (`sterenn-family-folder.service`) | Makes the folder and sets the group's members, makes the family board's boxes, notes the accounts there are (`accounts_seen.rs`), removes what is left of those that are gone (their torrents, journal and crashes, their name among those left out of the family backup) and closes their home folders, at startup and when an account or a child's rules change (`sterenn-family-folder.path`, `sterenn-family-folder-rules.path`) |
| `sterenn-family-folder session` | Each person (`sterenn-family-folder-session.service`, at login) | Adds the folder to the file manager's places once the computer has two accounts, and keeps the person's files there writable by the group |

A file moved into the folder keeps the rights it had, so each session gives
its own files the group and its rights as they arrive: nothing runs as root
on anyone's files. COSMIC Files shows the folder with its own icon and name
(`build_files/filemanager/patch.py`).

The path unit starts `sync` as soon as `useradd` closes `/etc/passwd`, before
the new account is in it, and does not watch while `sync` runs. So `sync`
reads the accounts under the lock the account tools hold until all their
files are written (`lckpwdf`), and looks again once the group is set.

Each watched path has its own unit. While a path does not exist, here the
rules folder before the first child, systemd watches its parent folder and
sets all the watches of the unit again at each file made there: with
`/etc/passwd` in the same unit, the files `useradd` makes in `/etc` would
hide its change to `/etc/passwd`.

### The family board (`family_board.rs`, `board.rs`)

Notes left between the accounts of the computer, for one person or the
whole family. Nothing leaves the computer: each account has a drop box, as
mail spools did, `/var/lib/sterenn/board/<user>/`, owned by that account,
mode 1733 (the others drop a file there and cannot list it).
`sterenn-family-folder sync` makes and removes the boxes, with the Family
folder. When a parent turns a child's "Family board" off (`Rules.board`),
the box stays with what it holds but becomes root's, so the child no longer
sees what is in it, and `/var/lib/sterenn/board-off/<user>.<uid>` keeps the
time. The others' boards leave no note there, and ignore what the
child drops from then on. Once the board is on again, the notes that waited
come back, and any note dropped by hand meanwhile, there or by the child,
is thrown away. The box of
an account that only another version of the system has is hidden
(`.<user>`) until that version starts.

A note is `<id>.note`, JSON with its text (140 characters, 4 lines),
whether it went to the whole family (one copy per box) and, for a reply,
the words of the note it answers. Its author is the file's owner, never a
field. The box's owner reads it with `O_NOFOLLOW` and deletes, without a
word, what is not a plain note of someone who has a box. A note waits
there until it is read, 10 of one author at most. One more for that person
is refused, and one more for the whole family takes the place of the
oldest one to everyone.

The author's board says where each copy stands:

| It says | When | How it knows |
| --- | --- | --- |
| Not received yet | The note is in the box | Nothing came back |
| Received | A notification or the window showed it, with the session on screen and not locked (`login_sessions.rs`) | The session's watch drops `<id>.seen` in the author's box |
| Read | Its reader pressed Mark as read, or replied | The window keeps the note among those read, drops `<id>.read` in the author's box, then takes the note out of its own |

The programs:

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-tools --board` | Each person | The window, only one per session: the notes received, new or read, and those sent, Write a note, Reply |
| `sterenn-tools --board-login` | Each person (`sterenn-sign-in-notices`) | At sign-in, when notes wait: the window. Not when the person turned "Open the board when I log in" off (`~/.config/sterenn/board-quiet`), nor while the first steps tour opens: the session's watch tells about the notes |
| `sterenn-tools --session-watch` (`watch_board.rs`) | Each person (`sterenn-session-watch.service`, user) | Follows the box: a notification for each new note, in place of the one before, whose button opens the window or brings it to the front. It waits for the session to come on screen, and shows none while the notes received are in view in the window, in front of the others |

The account keeps, in `~/.local/state/sterenn/` (`board_state.rs`), what it
sent, with when each copy was shown and read (`board-sent.json`), what it
read (`board-received.json`), each for 30 days once read, and the ids of
the notes already told (`board-announced`).

### Tonight's sky (`sky.rs`, `sky_*.rs`)

What can be seen this evening from the family's town, toward each point
of the compass and hour by hour, with three sights suggested, and a
notebook of what each person has seen. Everything is computed on the
computer: the Sun, the Moon and the planets (`sky_astro.rs`, from JPL's
approximate elements, within a tenth of a degree from 1800 to 2050), what
is in the evening sky and what to suggest (`sky_tonight.rs`: the evening
runs from civil dusk for four hours), the chart (`sky_chart.rs`), the 74
sights and their texts (`sky_sights.rs`).

Its data is built into the program (`sky/`, `sky_data.rs`): `stars.txt`,
the 1,606 stars down to magnitude 5, and `towns.txt`, about 2,900 towns
and the countries' names in the site's languages, both from Wikidata (CC0,
made by `make.py`), and `figures.txt`, the lines of 41 constellations, drawn
for Sterenn OS. No star catalog with a license of its own is used.

The town is the one chosen in Settings (`~/.config/sterenn/sky.json`, with
"Tell me on special evenings"), else the town nearest to the place of the
computer's time zone in tzdata's `zone.tab`. Nothing is sent. The notebook
is each person's (`~/.local/share/sterenn/sky/notebook.json`, a sight and
the day it was seen), and "I saw it" shows only on an evening when the
sight is in the sky.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-sky` | Each person | The window: the chart, To see tonight, the notebook, Settings |
| `sterenn-sky --show ID` | Each person, from the notification | The window with the chart turned to a sight (`geminids`, `saturn`) |
| `sterenn-sky --notice` | Each person (`sterenn-sign-in-notices`) | On a special evening, a shower at its best with its radiant up or the Moon next to a planet, one notification whose button opens the window. Once an evening (`~/.local/state/sterenn/sky-told`), not when the person turned it off, nor for a child whose parent did not allow the app |
| `sterenn-sky --check` | The image test | No window: every text of the app is in its catalog, every star of the figures is found |

### Explorer's missions (`missions.rs`, `missions_*.rs`)

Short missions that teach a child the real desktop, one constellation per
edition of Sterenn OS (the Little Bear for Polaris), each mission lighting
one of its stars. They are the first steps tour's program, with a window
of their own, and only a child sees them: the launcher
`io.github.sterenn_os.Missions` ships hidden (`NoDisplay`), and the sign-in
step writes a visible copy in a child's own applications folder (marked
`X-Sterenn-Missions=true`, removed if the account stops being a child's).

Each mission checks itself from the child's own files and settings
(`missions_checks.rs`): the picture of the account, COSMIC's wallpaper
settings, a new screenshot, a file renamed, moved into a folder or brought
back from the trash (the window puts the file in `Documents/Missions`), the
session locked (logind's `LockedHint`). What a check needs to remember and
the missions completed are the child's
(`~/.local/state/sterenn/missions.json`). The parental controls' service
copies what parents see of it, the missions completed and when, to
`/var/lib/sterenn/parental-controls/<user>.missions`
(`missions_progress.rs`), which the child's page reads.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-tour --missions` | A child | The window: the sky map, the missions, a mission's steps and its hint |
| `sterenn-tour --missions-login` | Each person (`sterenn-sign-in-notices`) | Writes or removes the visible launcher. Once per account, when a child never opened the missions and the tour does not open, one notification whose button opens them (`~/.local/state/sterenn/missions-told`) |

### Capsule of the day (`capsule.rs`, `capsule_*.rs`)

A picture of space for each day a person signs in, with a title and two
sentences written for children (a ten-year-old reads them alone, a younger
child with a parent), kept in an album that grows day after day
(`capsule_store.rs`: `~/.local/state/sterenn/capsule.json`, the day each
capsule arrived). Sixty capsules, in a fixed order. Once all are there,
nothing more arrives. Any of them can become the wallpaper (both themes,
`system::set_wallpaper`).

The pictures are in the image (`/usr/share/sterenn/capsule`, 1920 × 1080,
with small copies in `thumbs/`): nothing is ever fetched. 44 come from
NASA (used under its media usage guidelines) and 16 from ESA/Hubble and
ESA/Webb (CC BY 4.0: their credit, as their page gives it, shows under
each one, with the license).
`capsule/capsules.tsv` lists them with their source, credit and English
texts. `capsule/make.py` fetches the originals again and cuts the frames,
the small copies and `/usr/share/licenses/sterenn-capsule/CREDITS`, which
the lint compares with the list. The texts in the other languages are in
the catalog (`po/capsule`).

Tonight's sky and Capsule of the day are "Sterenn's own apps": an adult
can put either away in Control Center's Install apps (`more_own.rs`).
`own_apps.rs` keeps the choice (`~/.config/sterenn/own-apps.json`), hides
the launcher with one of the same id in the person's own applications
folder (marked `X-Sterenn-Away=true`), and both notices then say nothing.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-capsule` | Each person | The window: a capsule, the album, Settings |
| `sterenn-capsule --notice` | Each person (`sterenn-sign-in-notices`) | At sign-in, the day's capsule arrives. One notification whose button opens the window when "Tell me when a new capsule is there" is on (on by default for a child), not when the tour opens, the app is put away or a parent did not allow it |
| `sterenn-capsule --check` | The image build and test | No window: every text is in its catalog, each capsule's title and text within their length in every language |
| `sterenn-capsule --check-pictures` | The image test | Every picture and small copy is there, at its size |

### Downloads (`downloads.rs`, `downloads_*.rs`)

A download manager for each account, in front of the browser's own: a
download cut by the network waits for it and resumes where it stopped,
even the next day. A large file comes in parts at once. One list holds
every download, sorted by kind, by day, found by name or site.

Each account has its own engine (`downloads_engine.rs`), never a service
for the whole computer: it runs with the account's rights and through the
child's web filter, so it reaches nothing the browser does not. It only
speaks over a socket of the account's runtime folder
(`$XDG_RUNTIME_DIR/sterenn-downloads/app.sock`, 0600, and it checks the
peer's account), one JSON message a line. It fetches with the system's
libcurl, only http and https, never from https to http, only into the
Downloads folder or a folder the person chose in Settings or in Add links
(`downloads_files.rs`: names cleaned, never over a file, `name.part` while
it comes), and never runs or opens what it fetched. A chosen folder must
be one of the person's own, in their home folder (not a hidden one) or on
one of their disks, that they may write in (`downloads_place.rs`, checked
by the window and again by the engine). While it is missing, new files go
to the Downloads folder (`downloads_where.rs`).
Large files (100 MB and more) come in parts when the site proves the
file stays the same (a strong ETag or a date, `If-Range`): two connections
first, one more every few seconds while the speed rises by a tenth, fewer
when the site refuses one (its limit is kept until the engine stops), and
a connection done with its part takes half of the largest one left
(`downloads_worker.rs`). At most eight parts for a file, six downloads and
two large files at a time, twelve connections in all, one kept for a new
download (`downloads_state.rs`).
The list is `~/.local/state/sterenn-downloads/list.json` (0600), with
`unfinished` beside it while something is still to come. A parent who
limits a child's apps decides with the same list as for the others: the
engine starts nothing for a child who may not use it. The window
(`downloads.rs`, `downloads_view.rs`, `downloads_panels.rs`,
`downloads_dialogs.rs`) shows what the engine sends. The pictures of
videos and images come from the system's thumbnail cache, the window never
opens a downloaded file itself.

Browsers reach the engine through the Sterenn Download Manager extension
(`build_files/downloads_extension`, one for the browsers based on Firefox
and on Chrome): a failed download starts again by itself while the browser
can resume it. A large file goes to the engine as soon as the browser
knows its size and the engine checked that the site gives it the same file
in parts, then the browser drops its own copy (a file the engine already
has on its way goes on there, once). Every download of the browser shows
in the list (`downloads_browsers.rs`). The extension reaches no page and
sends no cookie. It speaks native messaging to `sterenn-downloads-relay`,
which Sterenn OS puts in the browser's own folder at login with its card,
for this extension only (`~/.var/app/<id>/data/sterenn-downloads/`,
`downloads_gate.rs`): the browser's Flatpak runs it inside its sandbox,
with no permission added. The relay passes the bytes to a socket in the
browser's runtime folder (`$XDG_RUNTIME_DIR/app/<id>/sterenn-downloads.sock`),
which only that sandbox and the account reach. systemd starts the gate
there for each connection, which names the browser from the socket's
place, never from what it says. A browser's request gets the same checks
as the window's. The window's lines of a browser's own downloads say so,
and only that browser pauses, resumes or stops them. A line the browser no
longer has goes when the window asks it something (extension 1.3). The
browser numbers its downloads from 1 again when it restarts: a number
belongs to the newest line that has it.

Ten Flatpak browsers are known (`downloads_browser_list.rs`, with their card
folders): Firefox, Zen, LibreWolf, Waterfox and Floorp take the extension
signed by Mozilla (unlisted, `sterenn-downloads.xpi`). Chrome, Brave,
Chromium, Edge and Vivaldi take it from the Chrome Web Store, and stay
hidden until the store's item id is set there. Zen and Floorp look for the
cards in `~/.mozilla`, as Firefox's code does, which their Flatpak does not
keep: an override of the account keeps it in their own folder
(`flatpak override --user --persist=.mozilla`, no other access). Firefox
installs it once from the image by policy, as uBlock and the theme
(`Extensions.Install`). The person may remove all three. The Browsers page shows each browser installed for
the account that a parent allows as a tile, connected or not (`downloads_connect.rs`):
connected once it said hello, until it runs 20 s without saying it, or its
connection drops without a goodbye (the extension removed or turned off)
and it still runs 10 s later. Running browsers come from Flatpak's instance
folders. A browser's tile asks the engine to put the relay in place and open
the extension's page in that browser (`flatpak run` through `systemd-run`):
the copy of the signed file for Firefox's family, the store page for
Chrome's. The person adds it there. Firefox's family then updates it from
the address its manifest names, `https://sterenn-os.org/extensions/`, where
the site publishes the image's signed file at each stable
(`website/extensions.py`).

Private windows stay out unless the person turns on **Private browsing
too** and allows the extension there in the browser. Both sides tell each
other (protocol 2, extension 1.2):

- The extension's first message says whether the browser allows it there.
- The engine's answer says whether the person wants these downloads.
- A settings message tells the extension when that choice changes.

The lines of these downloads are marked private: never saved in the list's
file, no notification, gone once done (`downloads_private.rs`). A file the
engine downloads for one has a hidden part file, deleted at the next start
if left.

The extension's button, pinned to the toolbar, counts the files downloading
now (the gate sends the count while the browser listens) and opens the
window: the gate starts it, and a window already open comes to the front
instead (one window per account, libcosmic's single instance over D-Bus).

The video of a web page comes through Add links too, never from a browser
(`downloads_video.rs`, `downloads_video_info.rs`), with yt-dlp, which the
image does not hold. The first time a person agrees to save videos, a
small system service fetches it (`downloads_tool.rs`: its own account,
`sterenn-video-tool`, and no other right): yt-dlp's nightly build, whose
list of files its project signs (checked with gpgv and the key in
`/usr/share/sterenn/video-tool/`), and Deno, checked against a hash, kept
in `/var/lib/sterenn-video-tool` for every account. It looks for a newer
yt-dlp at most once a day while videos are saved, and at once when a site
changed its pages. It never installs an older one. The engine asks it
through `/run/sterenn-video-tool.sock`, then runs the tool as the account,
in a sandbox (`downloads_sandbox.rs`: bubblewrap and a seccomp filter, the
network and the video's own folder in Downloads, nothing else of the
account), so the child's web filter holds for it as for the browser. The
tool reads the page's address on its standard input, as every account can
read a program's arguments, and the journal keeps a unit's.
Nothing protected (DRM), no signing in to a site, no cookie. The app names
no site. A child saves videos only once a parent turned on "Save videos
from web pages", and the parental service closes the tool's folder with an
ACL to the other children (`parental_video_tool.rs`).

Torrents come through Add links too: a magnet link, a .torrent's address
or a .torrent of this computer, which a click in Firefox (a policy) or in
Files hands to the window (`x-scheme-handler/magnet` and
`application/x-bittorrent` in `/etc/xdg/mimeapps.list`). Fedora's
transmission-daemon fetches them, never shown: no window, no launcher, no
name in the app. Each account has its own, `sterenn-torrent@<uid>.service`,
a system unit that runs as the account in walls of its own: no home folder,
one writable folder (`/var/lib/sterenn-torrent/<uid>`), the Internet only
(not this computer nor the home network), no port opened on the router,
its control socket in `/run/sterenn-torrent/<uid>` for that account alone.
An engine cannot start it itself: it asks a small root gate
(`/run/sterenn-torrent-gate.sock`, `downloads_torrent_gate.rs`), which
learns from the kernel who asks and checks the parental rule. The unit
checks the rule again before it starts, and it stops with the session.
The engine drives it (`downloads_torrent*.rs`): it looks at a torrent
first (its files, its size), adds only the files chosen, holds the
service's settings every few seconds, stops what it did not ask for, and
moves the checked files into Downloads. Nothing is sent to others by
default: the session's upload limit is zero, and a line that sends anyway
stops. "Also send torrent pieces" (Settings, never on a child's account)
sends at 100 kB/s (25 with “Don’t slow down the internet”) while a torrent downloads, never
after. A child downloads torrents only once a parent allowed them (the
Videos and torrents dialog of the Internet tab) and Downloads, never with
Only allowed sites (`Rules::torrents_allowed`). The parental service stops
a child's torrent service whenever it runs without that right
(`parental_torrents.rs`).

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-downloads` | Each person | The window: the list by kind, the search, a file's details, Add links, Browsers, Settings |
| `sterenn-downloads --check` | The image build and test | No window: every text is in its catalog |
| `sterenn-downloads-engine` | Each person (`sterenn-downloads.socket`, user) | Fetches the files, keeps the list, tells when a browser's file is taken, when they arrived or need the person (notifications, as the person chose), keeps the computer awake while it works. Ends once nothing is left and nobody watches |
| `sterenn-downloads-engine --browser` | Each person (`sterenn-downloads-browser@<browser>.socket`, user) | A browser's gate (above), one for each connection of its relay |
| `sterenn-downloads-engine --browsers` | Each person (`sterenn-downloads-browsers.service`, user) | Puts the relay and its card in each browser's folder, only when they changed |
| `sterenn-downloads-relay` | Inside the browser's sandbox | Passes native messaging's bytes to the browser's socket and back |
| `sterenn-downloads-engine --video-tool` | `sterenn-video-tool` (`sterenn-video-tool@.service`) | Fetches and updates the video tool (above), one request a connection |
| `sterenn-torrent-gate` | root (`sterenn-torrent-gate@.service`) | Starts or stops the asking account's torrent service (above), one request a connection. Built from `core/` alone |
| `sterenn-torrent-gate --allowed <uid>` | root (`sterenn-torrent@.service`, before it starts) | Says whether that account may download torrents: the parental rule |

### The family backup (`backup.rs`)

Protect your files, in Control Center, copies the files of every account
and the Family folder to a USB drive a parent chose, each time it is
plugged in and once a day while it stays, with or without a session open.
The copies are restic's, in a folder of their own on the drive (`Sterenn
backup`): what was on the drive stays. Each account and the Family folder
are a snapshot of their own, tagged with their name and made under this
computer's name (restic's host, fixed at set-up: its host name and the
start of its machine id), so that a copy is found by whose it is, then by
its date, and two computers can share a drive. Each computer's copies of
each person are kept one a day for a week, then one a week for a month and
one a month for a year. Caches, the trash, games and the tools that run
them, the AI assistant's models, containers, virtual machines' disks, and
disks' images and installers in Downloads are left out of a home
(`backup_copy.rs`). The games' saves are in the copy: Steam's, and
`drive_c/users` of each Wine prefix in the folders of games, where Heroic,
Lutris, umu and Bottles keep Windows' own folders. A game that writes its
saves beside its program is not covered, nor is what is on other disks,
with the saves of a Steam library there. The Family folder is copied whole.
When the drive has little room left (less than a tenth of the family's
files, never less than 5 GB), the copies too old go before the copy. Under
1 GB, no copy starts and the drive is said to be full. A copy only goes to
the drive that holds the copies made at set-up, known by their id
(restic's, kept in `repository`): a drive with the same filesystem id but
without them, or with other copies, gets none until a parent starts a new
backup on it (`renew`). Another drive chosen while a copy runs stops that
copy, once the new drive is ready. The drive is mounted without following
its links (`nosymfollow`), and the note next to the copies is never written
over what is there. Once a month, after a copy, a twelfth of the copies is
read again (`restic check --read-data-subset`): all of them in a year.
Damage found twice in a row is kept until a parent starts a new backup
(`renew`: a new folder made, then the old one set aside on the drive,
nothing deleted). A parent's session tells these, copies that fail with the
drive plugged in, and files that could not be read because of a failing
disk (`unread` in `state.json`, `housekeeping_backup.rs`). A note in the
site's languages sits next to the copies' folder, for whoever opens the
drive.

A copy that did not end is tried again by the timer a day after Stop or a
full drive, three hours after another failure, at its next look (every
hour) when the computer shut down or lost its power meanwhile. Plugging the
drive in and Back up now start one at once. `/run/sterenn-backup/copying`
is there while a copy runs: a copy cut short by a power cut is not shown as
under way after the restart.

| Piece | Runs as | Role |
| --- | --- | --- |
| `sterenn-backup run` | root (`sterenn-backup.service`) | One copy, the drive mounted in the service's own namespace. Started by the drive's udev rule (`90-sterenn-backup.rules`, which knows the drive by the file named after its filesystem id in `/var/lib/sterenn/backup/disks`), by `sterenn-backup.timer` every hour when the last copy is a day old and the next try came (`sterenn-backup due`), and by Back up now |
| `sterenn-backup` through `pkexec` | root | What Control Center asks: the accounts' sizes, the set-up, who is in the copy, the password, a copy now or stopped, a new backup when the copies are damaged, the dates of someone's copies, one opened in Files and closed |

`/var/lib/sterenn/backup/` holds what was chosen (`config.json`) and where
the copy stands (`state.json`), which everyone may read: the window, the
row of The essentials and the parental check-up show them
(`backup_status.rs`). The password, root's alone (`password`), is never
asked again on this computer: it opens the copies on another one. An
account that is removed is no longer among those left out
(`sterenn-family-folder sync`): a new one with its name is in the copy. The
service may only read the homes, mount the drive and write in its own
folders: no network, no new privileges (`sterenn-backup.service`).

A copy opened in Files is `restic mount`, as root, in a service of its own
(`sterenn-backup-open-<uid>.service`) bound to the person's session and to
the drive, in `/run/sterenn-backup/open/<uid>/`. That folder is root's,
with an ACL that lets that person in and nothing more: a person who could
write there could plant a link where root is about to mount. An administrator opens everyone's copies, another adult their
own and the Family folder's, a child none. An administrator also reaches
the drive's other copies (Others): another computer's, after a change of
computer, or of someone this one no longer backs up. Copies are found by
their tag, `account-<user>`, followed by `@` and the date the name was last
free when another account had it before (`backup_files.rs`): a new account
does not open the copies of a removed one, which are under Others.

### Licenses

The apps are under the Apache-2.0 license, like the rest of the repository.
`deny.toml` lists the licenses their dependencies may have, and the lint
checks it. One exception: the applet of a child's panel needs libcosmic's
applet support, which brings two crates of COSMIC's panel under the
GPL-3.0. The two licenses combine, in that direction: the apps' programs,
as built for the image, are conveyed under the GPL-3.0, and their source
stays under Apache-2.0.

### Every app's texts

Texts are written in English in the code, through `tr("…")`, and
translated from the PO files of `po/` (the tours), `po/tools/`,
`po/parental/`, `po/sky/`, `po/capsule/`, `po/downloads/` and `po/boot/`
(the names in the boot menu). Each module
lists its texts in a `TEXTS` constant. Every
app run with `--check` (in the image build) fails when one has no
translation, and `tests/check-translations.py` (in the lint) when one is
missing from a template. The names in the boot menu have no `--check`: their
unit tests do the same (`boot_names_tests.rs`).

## Changes that need root

An app never runs as root. It asks one of a few small scripts in
`system_files/usr/libexec/`, through `pkexec`, which asks for an
administrator's password. Each script accepts only the changes it lists
(`--help`), checks every argument again, and has its own polkit action in
`system_files/usr/share/polkit-1/actions/`.

| Helper | For | Changes |
| --- | --- | --- |
| `sterenn-updates-helper` | Update, the NVIDIA page of Tools and of the first steps, `sterenn-start-watch`, `ujust switch-channel` and `ujust toggle-updates` | Go back, the channel, an older version, the NVIDIA edition, automatic updates on or off |
| `sterenn-tools-helper` | Tools | Clean up, other disks, the computer's name, the driver key, OpenTabletDriver and the ASUS laptop tools for every account |
| `sterenn-parental-helper` | Parental controls | A child's rules, a new child account, no longer a child, the parental code, the answer to a child's request, linking or unlinking another computer and answering its requests, the files shown on an account that is not a parent's, a child's Homebrew closed to the other accounts |
| `sterenn-parental-extend` | "More time", "Ask a parent" | More time today, or what a child asked for until midnight, asked with a password every time |
| `sterenn-parental-extend-code` | "More time", "Ask a parent" | The same with the parental code: no password asked, the service checks the code. Also allows what a child asked for, until midnight. `--waits`: when a code, and a password, can be typed again |
| `sterenn-parental-ask` | "Ask a parent" | A child's request, without a password: the service only takes what it refused that child lately |
| `sterenn-backup` (in `/usr/libexec`, from `core/`) | Protect your files | The family backup's set-up and who is in it, its password, a copy now or stopped, a new backup (an administrator). Someone's copies, listed, opened and closed (each person their own) |

`tests/check-helpers.sh` runs them against stubs (`tests/helpers/`) and checks
that they refuse everything else.

What asks for no password, outside these helpers (`tests/system/rights.toml`
has the whole list, tried once a week):

- Anyone in the session on screen starts "Check now" and "Download"
  (`20-sterenn-update-check.rules`), and stops neither.
- Anyone in the session on screen asks for another account's login screen
  (`20-sterenn-switch-user.rules`), which asks for that account's password.
- An administrator (the `wheel` group) runs
  `sudo /usr/libexec/sterenn-bootc upgrade`, for `ujust update`
  (`/etc/sudoers.d/001-bootc`). It installs only what the daily update would.

Arduino, ESP32 and similar boards need neither a password nor the `dialout`
group: a udev rule (`70-sterenn-boards.rules`) gives the person at the
computer their serial port and, for the makers whose boards get programs
through USB itself (a bootloader, a debug probe), the USB device. It goes by
USB ids. Many boards carry a common USB to serial chip (CP210x, CH340,
FT232, PL2303), so the serial port of another device with one of these chips
opens to the apps too. Other serial devices stay closed.

The same goes for the direct way to a device (`hidraw`), which websites and
programs use to set up a keyboard or read a game controller: it opens to the
person at the computer for the devices that a rule names, and stays closed
for the others. `70-viia.rules` names the keyboards of Keychron and of the
Framework Laptop 16, and only the USB interface that sets them up.

## External interfaces

What a person, a program or another computer can use in a release, with the
section that describes it.

| Interface | What it takes and gives | Described in |
| --- | --- | --- |
| The images | `ghcr.io/sterenn-os/sterenn` and `ghcr.io/sterenn-os/sterenn-nvidia`, with the tags `stable`, `testing`, `dev` and `stable-YYYYMMDD`. The label `org.opencontainers.image.version` gives the version, `org.opencontainers.image.base.name` and `.base.digest` the image of Fedora's it is built from. Each image is signed with the key of `cosign.pub`, with its signed SBOM in the registry and its build provenance in GitHub's attestations. `bootc switch`, `bootc upgrade` and `bootc rollback` move a system between them | "Publishing", below, and the guide's [Check a download](https://sterenn-os.org/docs/privacy/#verify) |
| The live ISOs | `https://download.sterenn-os.org/`, each with its SHA-256 checksum and the checksum's signature. Their build provenance and signed SBOM are in GitHub's attestations and on the release | "Live ISOs" in [maintaining.md](maintaining.md) |
| `ujust` commands | The recipes of `system_files/usr/share/ublue-os/just/60-custom.just`. `ujust` lists them, and each `install-…` has its `remove-…` | The guide's [ujust commands](https://sterenn-os.org/docs/advanced/#ujust) |
| The apps | `sterenn-apps APP [OPTION...]` and its links in `/usr/libexec` | "The apps", above |
| Root helpers | The programs of "Changes that need root", through `pkexec`, each with its polkit action (`io.github.sterenn_os.*`). Each takes only the changes its `--help` lists | "Changes that need root", above |
| Linked computers | mDNS services `_sterenn-pair._tcp` (while a code is shown) and `_sterenn-link._tcp`, and TCP port 48621 (firewalld service `sterenn-family-link`), in TLS 1.3 with the keys kept at linking | "Linked computers", above |
| The browser extension | Native messaging between the Sterenn Download Manager extension and `sterenn-downloads-relay`, which the browser's Flatpak runs and which reaches the engine through `$XDG_RUNTIME_DIR/app/<id>/sterenn-downloads.sock` | "Downloads", above |
| Links and files | `magnet:` links and `.torrent` files open in Downloads (`x-scheme-handler/magnet`, `application/x-bittorrent`) | "Downloads", above |
| System sockets | `/run/sterenn-torrent-gate.sock` and `/run/sterenn-video-tool.sock`, for the downloads engine: the gate learns from the kernel who asks | "Downloads", above |

## What runs on its own

| Unit | When | What |
| --- | --- | --- |
| `uupd.timer` (Universal Blue) | Daily | Updates the system, Flatpaks and Homebrew. One change of version runs at a time (the lock `/run/sterenn-versions.lock`, which `bootc` run by hand does not take). "Go back" stops a daily update, or one started from Update, that still downloads. It waits, 4 minutes at most, for one that writes to the disk and for `ujust update`. `sterenn-bootc` keeps it from installing again a version left with "Go back" (`/var/lib/sterenn/update-hold`), or any version before the restart that goes back, refuses on `stable` and `testing` a development build or a version over 30 days older than the newest one that ran here (`/var/lib/sterenn/update-newest`), drops a version recalled while it waited for the restart, downloads nothing while a new version has not shown its login screen yet (the earlier one would leave the disk), finds again a new version that Go back dropped while it waited for the restart (`/var/lib/sterenn/update-dropped`), and notes in `/var/lib/sterenn/update-checked` when the system was last found up to date: Update and its row warn when updates stop going through or the timer is off (`updates_checked.rs`). Check now in Update runs only its check (`sterenn-update-check.service`, also `ujust check-update`), which notes the version found in `/run/sterenn/update-found.json`, or the last line of its error in `/run/sterenn/update-error` (a standard account cannot read the journal). Download then runs `uupd-manual.service` |
| `sterenn-migrate-defaults.service` | At boot | Brings accounts to the image's new defaults, never over a choice of the user |
| `sterenn-user-defaults.service` | At boot | Gives new accounts and the login screen the installer's keyboard and clock format, and the first steps tour to an account that comes from another system |
| `sterenn-parental-controls.service` | Always, once a child account exists, or when the boot menu has a password (`/boot/grub2/user.cfg`): the service unlocks the menu if it locked it, and leaves a password an administrator chose | The parental rules (above) |
| `sterenn-family-link.service` | Always, once a computer is linked, and while a code shows | The link between the linked computers (above) |
| `sterenn-family-link-apply.path`, `.service` | When a linked computer's answer arrives | Checks and gives it (`sterenn-family-keys apply`, above) |
| `sterenn-housekeeping.timer` (user) | A few times a day | Old trash, the disk-almost-full warning, the family backup's warning |
| `sterenn-downloads.socket`, `.service`, `sterenn-downloads-resume.service` (user) | When the window connects, and at login while a download is still to come | The downloads' engine (above) |
| `sterenn-downloads-browser@.socket`, `.service`, `sterenn-downloads-browsers.service` (user) | When a browser's relay connects, and at login | A browser's gate, and the relay in each browser's folder (above) |
| `sterenn-video-tool.socket`, `sterenn-video-tool@.service` | When an engine asks for the video tool | Fetches or updates the video tool of Downloads (above) |
| `sterenn-torrent-gate.socket`, `sterenn-torrent-gate@.service`, `sterenn-torrent@.service` | When an engine has a torrent to fetch, until its session ends or a minute with nothing to do | The gate and an account's torrents for Downloads (above) |
| `sterenn-backup-notice.path` (user) | When a copy of the family backup ends (`/var/lib/sterenn/backup/ended`) | The family backup's warning in an administrator's session: copies damaged, drive full or almost full, once a week while it stays so, or copies deleted from it |
| `sterenn-start-watch.service` | At every start, with a desktop | Notes in `/var/lib/sterenn/starts` that the login screen showed. After two starts in a row where a new version never showed it, goes back to the earlier one as "Go back" does, and restarts. Only to a version whose login screen showed on this computer. A start turned off in its first minute does not count, nor one where `bootc` does not say which version runs (asked six times, and the journal says so). One that stops before the disk is mounted is not seen: the boot menu is there for that. "Go back" does not offer the version left this way, the boot menu still has it. Also writes GRUB's flag of a good start, which keeps the menu hidden, in mounts of its own where `/boot` is writable |
| `sterenn-boot-names.service` | At every start, and at every stop once libostree has written an update to the disk | The versions' names in the boot menu, in the system's language: "current version" for the one that starts by itself, then "previous", "older" or "newer", with its day (`boot_names.rs`). Changes only the titles of `/boot/loader/entries`, on ext4 or btrfs, under libostree's lock, in mounts of its own where `/boot` and `/sysroot` are writable. On any failure the menu keeps the names libostree gave. The setup hooks run it too, with `--without <option>`, to take a kernel option away from the version that runs |
| `sterenn-signed-updates.timer` | After boot, then daily until done | Turns the signature check of updates on where it is missing: the image followed is downloaded again, checked, and takes the place of the earlier system at the next restart. After "Go back", it waits for the next version |
| `sterenn-boot-menu@.service` | Started by the parental service, `lock` with the first rules, `unlock` with the last | The boot menu's password. Installed systems mount `/boot` read-only: it becomes writable in the mounts of this unit only |
| `sterenn-family-dns@.service` | Started by the parental service, one per child with the web filter | The child's DNS filter (dnsmasq): CleanBrowsing's family filter and the sites a parent blocked or allowed |
| `sterenn-parental-rules-move.service` | At boot, while the old folder has rules | Moves the parental rules of older images from `/etc` to `/var/lib/sterenn` |
| `sterenn-family-folder.service`, `.path`, `-rules.path`, `sterenn-family-folder-session.service` (user) | At boot, when an account or a child's rules change, and at login | The Family folder and the family board's boxes (above) |
| `sterenn-backup.service`, `sterenn-backup-daily.service`, `sterenn-backup.timer` | When the family backup's drive is plugged in or the computer starts with it, and every hour, copying once a day | The family backup (above) |
| `sterenn-login-pictures.service`, `.path` | At boot, when an account's picture changes | Copies a picture chosen among the system's own where the login screen reads it |
| `sterenn-switch-user.service`, `sterenn-login-screen@.service` | "Switch user" | A login screen on another console, once the session is locked (`sterenn-switch-user`, `sterenn-login-screen`, `sterenn-other-login-screen`) |
| `sterenn-session-watch.service` (user) | At login | Says why an app closed, when a USB stick can be unplugged and that a note arrived on the family board (`sterenn-tools --session-watch`, above, run as `/usr/libexec/sterenn-session-watch`, a link, so that closing Control Center by name leaves it running). Started again after any end but a stop of the unit |
| `sterenn-keyring-import.service` (user) | At login, in an account with keyrings of oo7 (`~/.local/share/keyrings/v1`), as it comes from another system | Copies their passwords into gnome-keyring, the Secret Service here, before the apps that open by themselves (`sterenn-keyring-import`, "Saved passwords" below) |
| `sterenn-games-folder.service` (user) | At login | The Games folder, in the account's language. Heroic, Lutris and Bottles sent there when it is not `~/Games` |
| `sterenn-opentabletdriver.service` (user) | At login, once OpenTabletDriver is installed for everyone | OpenTabletDriver's daemon, for drawing tablets |
| `sterenn-llmman.service` (user) | At login, in an account that set up the AI assistant | llmman, serving the assistant's model on 127.0.0.1 only, without prompt history. Every account reaches that port, so it answers only who has the key of this login (`$XDG_RUNTIME_DIR/sterenn-ai/key`). It does not start, and the key changes, while another account's program listens there |
| `sterenn-appimage-update.timer` (user) | Daily | Updates the AppImages added with Gear Lever |
| `sterenn-flatpak-catalog.service` | At boot, until the catalog is there | Downloads Flathub's app catalog before the first-boot apps, so that COSMIC Store is ready at the first login |
| `sterenn-flatpark-off.service` | At boot, once | Turns off the FlatPark remote left by another image, or gives it the lowest priority when an app comes from it |
| `sterenn-nvidia-flatpak-gl.service` | At boot (NVIDIA image) | The Flatpak NVIDIA GL extensions matching the driver |
| `85-sterenn-nouveau.rules` (udev) | When the computer finds an NVIDIA card (NVIDIA image) | The open driver (nouveau) for a card that NVIDIA's own leaves without one: older than those it supports, or its key not allowed yet with Secure Boot on |
| `sterenn-crypto-policies.service` | At the first start after an update | Writes the cryptography policy an administrator chose again from the new system's |
| `sterenn-manual-index.service` | At boot | The index that searches the manual pages (`apropos`) |
| `sterenn-disk-room.service` | At boot, on a disk that takes TRIM | Gives back the room of files deleted just before the last stop, which btrfs would set aside for good: with nothing left for the names of new files, none fits on a disk with room, and updates fail |
| `sterenn-root-mount-options.service` | At boot | The btrfs options the installer wrote for `/` (compression) |
| `flatpak-nuke-fedora.service` (Universal Blue) | At boot | Takes Fedora's Flatpak remote away, so that apps come from Flathub |
| `sterenn-live-timezone.service` (live ISO only, `iso_files/live/`) | At boot of the live session, unless `inst.geoloc=0` | Sets the time zone from the network, so the installer offers the right one (`sterenn-live-timezone`) |

Scripts of `system_files/` that the tables above do not name:

| Script | Run by | What |
| --- | --- | --- |
| `sterenn-bootc` | uupd, `ujust update` and the scripts above, in place of bootc | bootc, but it installs neither a version left with "Go back" again nor one a channel cannot serve, and it copies the download's progress for Update |
| `sterenn-clean` | `ujust clean-system`, Tools' "Clean up" | Frees space nothing uses any more, nobody's files. It asks for the password first |
| `sterenn-dev-containers` | Install apps, the tour and `ujust install-dev-tools` after a code editor, and once in each account (user-setup hook `40-dev-containers.sh`) | VS Code and Antigravity open development containers with `podman` instead of `docker`, unless their settings already name a command: only then may the container write in the project's folder |
| `sterenn-dock-refresh` | The session | The right dock icon for an app installed after the session started |
| `sterenn-phone-daemon` | KDE Connect's autostart and D-Bus files | KDE Connect's daemon only for an account that linked a phone, or while Your phone looks for one. Never for a child whose parent turned linking a phone off |
| `sterenn-first-steps-autostart` | The session | Opens the first steps tour once, at the first login of a new account or of one that comes from another system (`sterenn-tour --first-login`, which removes `~/.config/sterenn/first-steps-pending` once it runs) |
| `sterenn-sign-in-notices` | The session (autostart `io.github.sterenn_os.SignInNotices.desktop`) | Once notifications show, starts the family board, the explorer's missions, tonight's sky and the capsule of the day, in this order, without waiting for one another |
| `sterenn-rescue-shell` | systemd, at each start (a generator, `/usr/lib/systemd/system-generators`) | In the rescue and emergency modes asked for in the boot menu, root's shell opens without a password, as root has none. Not when a start that fails ends there by itself |
| `sterenn-fix-aleph` | `bootloader-update.service` | Fills the empty values of `/sysroot/.bootc-aleph.json`, so that bootupctl can read it |
| `sterenn-report-bug`, `sterenn-system-info` | `ujust report-bug`, Tools' "Report a problem" | The system details for a bug report, without personal data |
| `sterenn-ai-assistant` | Tools' AI assistant (`setup` as the user unit `sterenn-ai-setup`) | Installs llmman, Goose and linux-mcp-server with Homebrew, downloads the chosen model by its digest (`ai.rs`), opens Goose in a profile of its own with only read-only tools, on this computer alone, removes what it installed. Before it uses the key, it looks at whose program listens on the port. `serve` runs llmman, for the unit. Every Monday `tests/check-ai-assistant.sh` sets it all up for real, as Homebrew moves these tools on its own |
| `sterenn-usb-cache` | Its udev rule (`60-sterenn-usb-cache.rules`), when a USB stick or a memory card appears | How much it may keep in memory before writing: a few seconds of its speed (16 MB, 64 MB for USB 3), so that a copy ends when the data is on it. Nothing for a disk already in use when it appears (the live ISO's stick). USB hard disks and SSDs keep the usual cache |
| `sterenn-vm-display` | The session and the login screen, in a virtual machine | The screen follows the size of the window |
| `sterenn-settings-daemon` | COSMIC's session, under the name `cosmic-settings-daemon` | COSMIC's settings service without SIGHUP, which makes it start again: systemd sends it with SIGTERM when the computer turns off, and the service could then hold the session for 45 seconds. Goes once the service ends when both come together |
| `sterenn-greeter-session` | The login screen's compositor (`cosmic-greeter-start`) | The login screen, with the SPICE agent and `sterenn-vm-display` in a virtual machine |
| `sterenn-docs` | The guide launcher, the "?" and the guide links of the apps | The page of the guide in the session's language: the website's, or the image's copy (`/usr/share/sterenn/guide`) when the website does not answer |
| `sterenn-welcome` | Each new terminal (`/etc/profile.d/sterenn-welcome.sh`, fish's `vendor_conf.d`) | The welcome message: where to find help, a tip, and an update that waits for a restart. `on`, `off` and `toggle` show or hide it for the account |
| `sterenn-command-not-found` | bash, zsh (`/etc/profile.d/sterenn-command-not-found.sh`) and fish (`vendor_functions.d`), for a missing command typed in a terminal | How to add it, when Homebrew or `ujust install-dev-tools` has it: the line to type, or for an account other than Homebrew's, which one can. Nothing otherwise, nor for a child whose applications are validated: the shell prints its usual message. The list of Homebrew's commands (`/usr/share/sterenn/homebrew-commands.txt`) is made by each image build (`build_files/homebrew_commands.py`), so nothing is asked of the network |
| `luks-tpm2-autounlock` | `ujust toggle-tpm2` | Checks before unlocking the disk with the TPM |
| `sterenn-reset-password` (`iso_files/welcome/`) | The live session | A new password for an account of the installed system |
| `sterenn-live-start` (`iso_files/live/`) | greetd's first session, in the live session | The language screen (`sterenn-tour --live-start`), then the desktop in the language chosen. The desktop in the system's language when the screen fails |
| `sterenn-live-restart` (`iso_files/live/`) | The language screen opened from the welcome, through pkexec | Ends the trial session and runs greetd's first session again, in the new language |
| `sterenn-live-keyboard` (`iso_files/live/`) | The `%pre` of the installer's `interactive-defaults.ks` | The keyboard chosen in the live session, as a kickstart line, for the installer |
| `50-sterenn-live.rules` (`iso_files/live/`, polkit) | The live session | The live user sets the language and keyboard, restarts the session and installs apps without a password prompt |

The lint (`tests/lint.sh`) fails when one of `system_files/`'s units or
scripts is in none of these tables.

Variables the programs read, for the tests and the screenshots:

| Variable | Read by | What |
| --- | --- | --- |
| `STERENN_TOOLS_PREVIEW` | Tools (`common.rs`) | A page shown as the screenshot test needs it: `failure`, `developer-tools`, `games`, `offline`, `backup`, `phone`, `rename` or `tiles` |
| `STERENN_PARENTAL_PREVIEW` | Parental controls, `--more-time` | The code (`code`) or the password (`password`) step at once |
| `STERENN_UPDATES_STATUS_JSON`, `STERENN_UPDATES_FOUND_JSON` | Tools (`updates_status.rs`) | Files read in place of `bootc status --json` and of the version the last check found |
| `STERENN_OS_RELEASE` | The apps (`edition.rs`) | A file read in place of `/usr/lib/os-release` |
| `STERENN_REPORT_ERROR` | `sterenn-report-bug` | The error a failure card adds to the bug report |
| `STERENN_DEFAULTS_DIR`, `STERENN_MANIFEST`, `STERENN_PREVIOUS` | `sterenn-migrate-defaults` | Its folders and lists, for its test (`build_files/migrate-defaults-test.sh`) |
| `STERENN_WELCOME_DIR`, `STERENN_STAGED` | `sterenn-welcome` | The folder of its texts, and the file that says that an update waits for a restart |
| `STERENN_BREW_PREFIX` | `sterenn-ai-assistant`, `sterenn-dev-containers`, `sterenn-command-not-found` | Homebrew's folder, in place of `/home/linuxbrew/.linuxbrew`, for their tests (`tests/check-scripts.sh`, `tests/check-ai-assistant.sh`, `tests/check-command-not-found.py`) |

The lint also fails when a command-line mode of the programs (an option
their parsers compare, a subcommand of the service or of the Family folder)
is in none of the tables above.

## The files it keeps

What the programs write to read it again later. `/var` and the home folders
are the same for every version of the system, so after "Go back" an older
program finds the files of a newer one. What nothing can make again is
written beside, then renamed: a power cut or a full disk leaves the file
before.

For the whole computer, written by root in `/var/lib/sterenn/`. "An older
version" is also what a change of format may count on.
[threat-model.md](threat-model.md) says who reads what is kept about a child.

| File | For | An older version | Damaged or missing |
| --- | --- | --- | --- |
| `parental-rules/<user>.json` | A child's rules | Keeps the true-or-false rules it does not know | The rules of a new child apply, the check-up says so, and the next save keeps the damaged file as `<user>.damaged`. Missing: no limits |
| `parental-rules/code.hash` | The parental code's hash, root's alone | Reads it whole | No code is right: a parent types their password or chooses a new code |
| `parental-controls/` | What the service keeps of each child, and the wrong codes typed (`code-attempts`) | Goes on writing them, without the keys it does not know. A key never changes its meaning, and a new one can be missing | Counts start again. A damaged month of the history stays as `<month>.json.unreadable` |
| `parental-aside/<user>/` | The two folders above, for an account that the running version does not have | The same | The name is enough to give the files back |
| `browser-rules/<browser>/`, and Chromium's files in `/var/lib/flatpak/extension/org.chromium.Chromium.Extension.sterenn/` | The policies of a child's Firefox, Zen, Floorp and Chromium | A child's browser keeps them, as the link and the files stay | The service writes them again |
| `accounts.json`, `accounts.json.bak` | The accounts of each version installed | Reads what it knows, and does not write over a newer `"v"` | The copy is read. Without it, the accounts are noted again |
| `board/<user>/`, `board-off/` | The family board's boxes, a file a note, and the boards that a parent turned off | Reads what it knows of a note, whatever its `"v"` | The note is erased |
| `family-link/` | The linked computers ("Linked computers", above) | As `parental-controls/`. A message of a newer version is refused, and the check-up asks for an update | That computer has to be linked again. With the signing key damaged (`answer.key`, kept as `answer.key.unreadable`), all of them |
| `backup/config.json` | The family backup's set-up | Keeps the keys it does not know when a parent changes the set-up | Protect your files and the check-up ask to set it up again. The copies stay on the drive |
| `backup/state.json`, `ended`, `pruned` | Where the copy stands | As `parental-controls/` | The next copy writes them |
| `backup/password`, `disks/` | The password of the copies, root's alone, and the drive's mark for udev | Reads them whole | No copy until the backup is set up again |
| `backup/repository` | The id of the copies, root's alone | Reads it whole | Missing: the next copy takes it again from the drive, once the password has opened the copies there. Damaged: the drive is said to hold other copies, until a parent starts a new backup |
| `update-hold`, `update-dropped`, `update-newest`, `starts/tried` | The versions of updates and starts, one line each | Reads the first words of the line, in the order they have today | As on a new computer |
| `starts/good` | The versions whose login screen showed | Reads a digest alone on each line | None is known: the computer does not go back by itself until one is noted |
| `starts/never-shown` | The versions left by themselves, still on the disk | Reads the first two words of each line. An older version does not know the file | "Go back" can offer such a version again |
| `update-checked`, `flatpark-off-done` | Marks: only their date or their presence counts | The same | The next check, or the next start, makes them again |

`/var/lib/sterenn-video-tool` and `/var/lib/sterenn-torrent` belong to the
services of Downloads. Outside `/var` and the home folders are
`/boot/grub2/user.cfg`, the boot menu's password,
`/etc/sudoers.d/sterenn-homebrew`, sudo's path without a child's Homebrew, and
what Tools adds to `/etc` when asked. Each version has its own `/etc`: after
"Go back", sudo's path is as it was then, until that child's rules are set
again. What is in `/run/sterenn` goes at each restart. A change of channel, of edition or to an
older version moves `update-hold` and `update-dropped` to `/run/sterenn/left`:
they come back when that is undone before the restart, by a change of channel
or by "Go back".

bootupd notes in `/boot/bootupd-state.json` which GRUB and shim are on the EFI
system partition. bootupd before 0.4 cannot read what 0.4 writes there: after
"Go back" to such a version, `bootloader-update.service` fails at each start.
The partition keeps the newer files, which start both versions.

The files of an account carry the version of their format. A program that
finds a newer one reads what it knows and does not write it again
(`state_files.rs`).

| File, in the home folder | For | Damaged |
| --- | --- | --- |
| `.local/state/sterenn-downloads/list.json` | The downloads' list | Kept beside, as `<name>.unreadable`, and a new one starts |
| `.local/state/sterenn/capsule.json`, `.config/sterenn/capsule.json` | The capsule's album, and its choices | Kept beside, as `<name>.unreadable`, and a new one starts |
| `.local/share/sterenn/sky/notebook.json`, `.config/sterenn/sky.json` | The sky's notebook, and its choices | Kept beside, as `<name>.unreadable`, and a new one starts |
| `.local/state/sterenn/missions.json` | The missions done | Kept beside, as `<name>.unreadable`, and a new one starts |
| `.local/state/sterenn/board-sent.json`, `board-received.json`, `board-announced` | The board's notes, on the account's side | Starts again |
| `.config/sterenn/own-apps.json` | The apps put away | No app is put away |

The other files there are marks: a warning already given, a tour not seen
yet.

The clock can be wrong when the computer starts, until network time sets it.
So nothing is erased for being dated after now, and what is kept for a time
(the finished downloads, the board's notes once read) goes only once the
clock is set (`parental_rules::clock_set`). The time a parent gives, what
they allow until midnight and a request for time count on their own day. A
warning put aside comes back after a week at most, and a copy dated after
now ages from the day it was first seen so (`backup_status.rs`).

Another image installed with `bootc switch` finds what this one wrote in
`/etc`, `/boot`, `/var` and the home folders. It has to work without our
programs: Firefox's policies and the firewall's services of LocalSend and of
the linked computers are copies (`tmpfiles.d`), a web app starts with
`flatpak run`, and a browser whose Downloads extension finds no engine
downloads by itself.
The boot menu's lock and the applications hidden from a child's launcher
stay, so a parent first removes the child's rules ("Remove the rules").

## Saved passwords

Apps save their passwords, or the key that protects them, through the
Secret Service. `gnome-keyring` provides it here, unlocked by the sign-in
password. An account that comes from an image where oo7 provides it, on a
computer switched to Sterenn OS, has its passwords in
`~/.local/share/keyrings/v1`, which `gnome-keyring` does not read.
`sterenn-keyring-import` copies them:

- It only runs in an account with such keyrings. No other account has any:
  nothing here writes them (`99-tests.sh` checks that oo7's daemon does not
  start by itself).
- oo7's own daemon reads them, on a private bus and from a copy in
  `XDG_RUNTIME_DIR` (memory). The files stay as they are, for a return to
  the other system.
- A password already in the session's keyring stays, unless oo7's is more
  recent. Two that only look alike are both kept.
- Once done, it runs again only if oo7's keyrings change: an account that
  goes back and forth between two systems.
- After a sign-in without a password (automatic login, fingerprint) oo7's
  keyrings stay locked, and the next sign-in tries again.
- `login.keyring.migrated` tells oo7 to leave our keyring alone. Without it,
  oo7 opens its own twice and refuses to save anything in the first session
  back on the other system.

`build_files/keyring-import-test.sh` tests each of these with both programs
in the image build. The boot test then checks one copy by the session's own
service, with SELinux and the unit's sandbox
(`tests/vm-saved-passwords-checks.sh`).

## Tests

| Where | When | What |
| --- | --- | --- |
| `tests/lint.sh` | Every pull request (`lint.yml`), `just lint` | shellcheck, rustfmt, the length of files and comments, translations, the rules of the apps' windows, the helpers and session scripts against stubs, the website's links, the workflows (actionlint, zizmor), the Rust dependencies (cargo deny). In `lint.yml` alone, the scores of OpenSSF Scorecard |
| `tests/check-release-steps.py` | Every pull request, `just lint` | The steps that only `main` runs (sign, move the channel tags, promote, recall, release files, README, failure issues), taken from the workflow files and run with stand-ins for the registry and GitHub. A called workflow gets each secret it uses. No input, variable or cached stage that the provenance does not tell. What a person types in the form of a workflow is checked before its use. The long tests that a draft leaves out run before its merge |
| `tests/check-personal-info.py` | Every pull request (`personal-info.yml`), `just lint` | No email address, home folder, phone number or picture metadata in the files or the pull request's text, no private link of an assistant in that text or in a commit's message, noreply addresses on the commits |
| `tests/check-pr-title.py` | Every pull request ("Pull request title", `pr-title.yml`), its examples in `just lint` | The title's form ("Area: Summary" in the imperative mood, at most 72 characters with " (#number)") and a plain description |
| `tests/check-sign-off.py` | Every pull request ("Sign-off", `sign-off.yml`), its examples in `just lint` | Each commit is signed off (`Signed-off-by:`, the Developer Certificate of Origin) by its author or by the pull request's author, and names the coding assistant when it comes from one of its branches (`Co-Authored-By`) |
| `.github/scripts/codeql-result.sh` | Every pull request but those of forks ("All checks") | CodeQL analyzed the commit and found no problem |
| `.github/scripts/all-checks.sh` | Every pull request ("All checks", `all-checks.yml`) | Waits for every other workflow run of the commit and passes only when they all passed, the lint among them: the one check the rule on `main` asks for. Fails with the first of them that fails |
| `.github/workflows/devcontainer.yml` | Pull requests that change the development container, and every week | `.devcontainer/` builds with Docker and with rootless Podman, and the apps' tests, `just lint`, the website's build, a fuzz target and the coverage measure run in it |
| `Containerfile.helpers` | Image build | The apps' unit tests, some of which use the windows as a person does and press each of their controls (`use_check.rs`, `press_check.rs`), clippy, `--check` |
| `tests/app-screens.py` | Every pull request that changes the apps ("Screens of our apps"), its examples in `just lint` | The screens the unit tests draw are those of `main`, to the pixel, but for the ones the description names ([maintaining.md](maintaining.md), The screens of our apps) |
| `build_files/99-tests.sh` | Image build | The finished image holds what it should |
| `tests/vm-boot-test.sh`, `vm-lib.sh` | Every image build | Installs the image in a virtual machine, boots it, drives the desktop and the apps, takes the screenshots the website shows. For `sterenn-nvidia`, for a draft and after a merge, it leaves out the desktop and the apps. `sterenn-nvidia` also starts on a graphics card that its driver does not take |
| `tests/check-fix-has-test.py` | Every pull request ("Pull request title", `pr-title.yml`), its examples in `just lint` | One whose Release note has a "Fix:" line changes a test too, or says why it cannot. With several, a line names the test of each |
| `tests/vm-update-test.sh`, `vm-family.sh` | After each `testing` build ("Test image updates", with an issue when it fails), before a stable promotion, and on every pull request that changes the image ("Update from stable", without what needs a signed image in the registry) | Updates from `stable` to the new image with the automatic update, reboots, opens the apps, and for `sterenn` rolls back. What a family set up and wrote must still be there (`tests/kept-files.py`), children's rules must still apply after each step, and the family's backup must open. The boot menu must name the versions rightly after each step. A version without a login screen must be left by itself |
| `tests/vm-journeys-test.sh`, `tests/journeys/` | Every pull request that changes the image, every Monday on the published `testing`, and before a stable promotion | A family's use of the computer in a virtual machine, in French on a pull request, in English too on the published images: the words read on the screen (tesseract), clicks and keys, each result checked on the system. A journey that fails is tried once more from a kept state of the machine |
| `tests/vm-iso-install-test.sh` | Before a stable promotion, live ISO build | Installs from the ISO with the installer |
| `tests/vm-system-test.sh`, `tests/system/` | Every Thursday on the published `testing` ("Test the whole system"), and on pull requests that change a part | One virtual machine for each part, `tests/system/<part>.sh`, with the lists it compares with beside it. Where it can, a part also makes a fault of the kind it looks for, and fails when it does not see it |
| `tests/check-spelling.py`, `tests/check-programs.py` | Every Friday ("Check the details"), the first on pull requests that change a text too | The words of the apps, the site and the guide against hunspell's dictionaries and `tests/spelling`, and the protections of the programs that the image adds |
| `tests/check-published-state.py`, `.github/scripts/check-stable.sh` | Every Wednesday ("Check the published site") | What others say of the project is not lower than `tests/published-state.json`, the domain is renewed, and `stable` is signed, attested and the same version everywhere |

## Publishing

`build.yml` publishes each merge to `dev` and each day's build to
`testing`, each image built, tested, signed and attested by
`build-image.yml`. `promote-stable.yml` moves `stable` once a week. The website
(`website/`), the live ISOs and the README screenshots all follow
`stable`. The schedule and what to do when a run fails are in
[maintaining.md](maintaining.md).

The website's sources hold no page per language: the build writes them
all, at the same addresses in every language (English at the root, the
others in their folder).

| Where | What |
| --- | --- |
| `website/templates/` | One page each, in English, the frame of every page (`layout.html`) and the page for an address that has none (`404.html`) |
| `website/i18n/` | One translation file per language: the texts of the templates and the words around the guide |
| `website/render.py` | Every page in every language, from the templates and the translations. `--check` (lint) wants every text translated |
| `website/guide/` | The guide: its pages' texts, one folder per language, `build.py`, which turns them into pages, `one_page.py`, which makes the image's copy of them (one file per language, without pictures, when the image is built), and the pictures the pages show (`images.txt`) |
| `website/build.sh` | The site: the pages, the screenshots cut for them in WebP and AVIF (`crop.sh`, `fetch-screenshots.sh`), the logo, the sitemap |
| `website/sitemap.py` | The sitemap: each page with the time its text last changed, compared with the site online |
| `website/` (the rest) | Files copied as they are: the style, the scripts, the font |
