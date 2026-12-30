# Contributing to Sterenn OS

Thanks for helping. Sterenn OS is a small independent project: the image is
built, tested and published by CI from this repository.

## Reporting

- Bugs: run `ujust report-bug` on the affected computer, it opens a filled-in
  issue. Bugs that also happen with COSMIC on other systems belong to
  [COSMIC](https://github.com/pop-os/cosmic-epoch/issues).
- Questions and ideas: [Discussions](https://github.com/sterenn-os/sterenn/discussions).
- Security problems: privately, see [SECURITY.md](SECURITY.md).

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md). How
decisions are made is in [GOVERNANCE.md](GOVERNANCE.md).

## Changes

1. Open a pull request against `main`. Everything in the repository is in
   English: code, comments, docs and commit messages.
2. A new feature or a bug fix comes with its tests: unit tests for its code,
   and a check in the virtual machine tests (`tests/vm-*.sh`) for what shows
   on screen or needs the whole system. The test of a fix fails without it.
   When no test can see the defect, a line of the description's Tests section
   says why ("No test: ..."). With several fixes, that section has a line for
   each (``Test: `function` ``). Code that reads what another person or
   computer wrote also gets a fuzz target (`tests/fuzz`).
3. CI builds the image, installs it in a virtual machine, boots it and checks
   the desktop (screenshots in the run summary). It uses that image as a
   family does, installs it as an update of the stable version, and compares
   each screen of our apps with those of `main`
   ([docs/maintaining.md](docs/maintaining.md#what-a-pull-request-must-not-break)). Shell scripts, Python
   scripts and workflows are linted. A pull request is merged once this is green.
   On a draft, the longest of these tests wait until it is ready for review.
4. Pull requests are squash-merged: the title becomes the commit's subject
   on `main`, and that of one that changes the image a line of the release
   notes, which people who use Sterenn OS read. Write it as
   "Area: Summary", the summary in the imperative mood and saying what
   changes for them (for example "Files: Extract .7z and .rar archives"),
   at most 72 characters once GitHub adds " (#number)", with no full stop.
   Say what the change does, plainly, in the title and in the description,
   without comparing Sterenn OS with other systems. Short sentences read
   better than semicolons. A check of every pull request holds both texts to
   this (`tests/check-pr-title.py`). When the title cannot say what changes for
   people, a "Release note" section in the description does. For a change
   to the look alone, it says `none`
   ([docs/maintaining.md](docs/maintaining.md#release-notes)).

No personal information goes in the repository, which is public: commit
with your GitHub noreply address (<https://github.com/settings/emails>),
and give tests and examples invented names. A check of every pull request
refuses email addresses, home folders, phone numbers and picture metadata
(`tests/check-personal-info.py`).

Where things are:

- `Containerfile`, `build_files/`: the image build, one numbered script per
  step. `build_files/99-tests.sh` checks the result.
- `system_files/`: files copied as they are into the image.
- `tests/`: the virtual machine tests run by CI, and the fuzz targets
  (`tests/fuzz`).
- `website/`: the website. Each page is a template in English
  (`website/templates/`, the frame of every page in `layout.html`), and
  each language has one translation file (`website/i18n/<language>.po`,
  each msgid the English text). `website/render.py` writes every page in
  every language, at the same addresses. After changing a text of a
  template, run `python3 website/render.py --update`: it adds the new text
  to every `.po` and drops the old one. Translate it there. When the
  English changed only a little, the former translation is already there,
  marked `#, fuzzy`: check it, then remove that line. The lint fails until
  every text has its translation. The website follows `stable`: a change
  goes online with the next `stable` that contains it, or sooner through a
  website-only deploy (see [docs/maintaining.md](docs/maintaining.md)). The guide's pages (`docs/`)
  come from their texts in `website/guide/<language>/`. A word in bold
  there is a label the apps show, or is listed in
  `tests/guide-labels-elsewhere.txt` (another program's, or a heading).
  To look at the whole site, `bash website/build.sh /tmp/site` (needs
  ImageMagick and avifenc, from `libavif-tools`) and
  `python3 -m http.server -d /tmp/site`. The screenshots are stable's:
  `website/fetch-screenshots.sh DIR` (needs `skopeo`, and `gh` signed in),
  then build with `SCREENSHOTS_DIR=DIR`. A build without them leaves their
  places out.
- `branding/`: the logo, wallpapers and icons, and how to regenerate them.

[docs/architecture.md](docs/architecture.md) is the full map: the apps, the
helpers that run as root, what runs on its own and the tests. A new app,
page or dialog follows [docs/interface.md](docs/interface.md), the rules
every window of Sterenn OS shares, from its mockup on. What was already
decided, and why, is in [docs/decisions.md](docs/decisions.md). What comes
next is in [docs/roadmap.md](docs/roadmap.md).

Comments are written for the next person who reads the file. A header says
in a few lines what the file is for. A comment says why the code is the way
it is, not what it does, and describes it as it is now (history is in git).
A script's options go in its `--help`, the overall picture in
`docs/architecture.md`. The lint refuses a comment of more than 12 lines,
one whose words tell history, and one that names a program's file or a
`function()` that is nowhere (`tests/check-comments.py`).

## Code style

- Rust, the language of the apps and their services: the
  [Rust Style Guide](https://doc.rust-lang.org/style-guide/), as `cargo fmt`
  writes it, with no warning from Clippy. An `unsafe` block says why it is
  sound. An app or a service does not stop on a value that is not there:
  `unwrap`, `expect` and `panic!` are for the tests.
- Bash: no warning from [ShellCheck](https://www.shellcheck.net/).
- Python: [PEP 8](https://peps.python.org/pep-0008/), as far as
  [Ruff](https://docs.astral.sh/ruff/) checks it (`ruff.toml`), and the
  standard library when it is enough.

The lint and the image build check this. An exception is written where it
applies, or in the tool's file, with its reason.

Code that two places need is written once, where both can reach it. Look for
it before you write it: `kernel.rs`, `accounts.rs`, `state_files.rs` and
`i18n.rs` hold what comes up most. The lint refuses eight lines in a row that
are elsewhere too, and what a shared function already does
(`tests/check-shared-code.py`, which names the function to use). The copies
left are counted in `tests/shared-code.toml`. These numbers only go down: a
change to one of these copies makes it use the shared function.

What runs all day does as little as it can when nothing happens. Unit tests
count the programs that the parental controls start at each turn, and compare
the measure of a home folder with a plain walk through it. A new loop of that
kind gets such a test: a count, which is the same on every machine, or else a
ratio with a wide limit.

A review also looks for what no tool sees:

- The change works as the code around it does, with the same names, errors and
  wording.
- It cannot be simpler, and leaves nothing behind that is no longer used.
- Its cost is known with ten accounts, thousands of files or a slow disk.
- What another person, account or computer wrote is checked before it is used,
  and a program that runs as root follows no symbolic link of theirs.
- The comments and the documents around it are still true.

## Sign your work

Every commit needs a `Signed-off-by:` line, which `git commit -s` adds. With
it you certify the [Developer Certificate of Origin](DCO): you wrote the
change, or have the right to submit it under the project's license
(Apache-2.0). Use your GitHub noreply address. If you send commits written by
a coding assistant or by someone else, review them and sign them off
yourself.

The "Sign-off" check of the pull request accepts the line of the commit's
author or of the person who opened the pull request. To sign commits you
already made, run `git rebase --signoff origin/main`, then push with
`--force-with-lease`.

## Build and test locally

The quickest start is the development container (`.devcontainer/`). It has
the tools this page names, for the apps, the lint and the website, and those
of the other checks of pull requests: `cargo deny`, `cargo fuzz`
(`tests/fuzz`), `just coverage`, `just mutants` and `just shell-mutants`,
Node.js for the website's search and the page checks, `uv` for the scripts of
`branding/`. It needs Docker or Podman, an editor that opens development
containers, 8 GB of memory and 32 GB of disk. In VS Code, install the
[Dev Containers](https://marketplace.visualstudio.com/items?itemName=ms-vscode-remote.remote-containers)
extension, open the repository and choose "Reopen in Container". With
Podman, first set `dev.containers.dockerPath` to `podman` in VS Code's
settings. From a terminal, with the
[Dev Container CLI](https://github.com/devcontainers/cli):

```bash
devcontainer up --workspace-folder .                 # with Podman, add --docker-path podman
devcontainer exec --workspace-folder . just lint     # here too
```

What the container builds and downloads stays in a volume when the container
is built again. Its debug builds keep line numbers only, to take less disk.
For a debugger, run `sudo dnf install lldb` there and set
`CARGO_PROFILE_DEV_DEBUG` to `full`.

On a Linux desktop, VS Code shares the screen with the container, so the
apps open their windows as usual. They show what the container has, not your
computer, in COSMIC's default colors and without the icons that the image
build makes: what needs the system is tested by CI. `just build` is for the
computer itself, not the container.

Without the container, install the tools yourself.

The apps (the tours, Control Center with Updates, Parental controls,
Tonight's sky, Capsule of the day, Downloads) and their services are one
Rust workspace in `build_files/first_steps`. On Fedora,
or in a Fedora toolbox on Sterenn OS:

```bash
sudo dnf install cargo rust clippy rustfmt gcc pkgconf-pkg-config libxkbcommon-devel wayland-devel libxcrypt-devel libcurl-devel pam-devel glibc-static python3
cd build_files/first_steps
cargo test --locked                                              # the unit tests
cargo clippy --locked --all-targets -- -D warnings               # a warning fails the image build
cargo run --locked --bin sterenn-apps -- sterenn-tools           # or sterenn-tour, sterenn-sky…
cargo run --locked --bin sterenn-apps -- sterenn-tools --check   # every text has its translations
```

From the root of the repository:

```bash
sudo dnf install just ShellCheck jq python3-pyyaml gnupg2 gnupg2-verify
just lint    # the static checks of pull requests
```

The lint leaves out the linters it does not find: actionlint, zizmor, ruff and
cargo-deny. The packages of the image's Fedora release are recent enough. If
you take the tools from elsewhere, use the versions of CI: `just` in
`.github/actions/install-just/action.yml`, the linters in
`.github/workflows/lint.yml` (for cargo-deny, the one in the notes of its
action's release). An older `just` or `cargo-deny` stops at a setting it does
not know.

### Build and start the image

The image build runs the same tests, clippy and `--check`, and CI then
boots the image in a virtual machine: what the apps change on the system
(through their helpers in `system_files/usr/libexec/`) is tested there. To do
the same on your computer, with Fedora:

```bash
sudo dnf install podman qemu-system-x86 qemu-img edk2-ovmf socat openssh-clients \
    python3-pillow tesseract jq skopeo gnupg2-verify just
sudo just build sterenn testing
BOOT_TEST=short tests/vm-boot-test.sh localhost/sterenn:testing output/boot-test
```

- As root, because the test installs the image from root's podman storage.
- The first build takes two to three hours on four cores, as it compiles the
  programs of `Containerfile.helpers`. Podman keeps each one until what it is
  made from changes: the next build takes about ten minutes, twenty more after
  a change in our apps, and as long as the first one when Fedora has renewed
  the image they are compiled on, every few days.
- The short test takes about 15 minutes, the whole one (without
  `BOOT_TEST=short`) about 45. `output/boot-test` then holds the logs and the
  screenshots.
- It takes a processor with virtualization turned on, 8 GB of memory and
  about 100 GB of free disk space: the image and the virtual machine's disk
  take 10 GB each, and the compiled programs most of the rest.
- "The image changes its base or Homebrew's files otherwise than…" at the end
  of the build, with only package names listed, comes from Fedora, which moved
  a package: `sudo PACKAGE_DRIFT=warn just build sterenn testing` goes on.

## Translations

The texts Sterenn OS adds to the system are in English and in each language
of `build_files/first_steps/po/LINGUAS`: French, German, Spanish, Italian,
Dutch, Polish and Brazilian Portuguese. Any change to one of them goes in
every language. To add a language, add its code to `po/LINGUAS`, then run
`python3 tests/check-languages.py`: it lists every place the language is
still missing.

- Apps (`build_files/first_steps`), one template per program: copy it to
  `<language>.po` in the same folder (for example `nl.po`, or `pt_BR.po` for
  a regional variant), with the language's `Plural-Forms` header, translate
  every `msgstr` (a counted text has one `msgstr[n]` per plural form), and
  add the language to `LANGUAGES` (its plural rule, its website folder,
  its typography) and to the `catalog!` macro in `src/i18n.rs`:
  - Tours, first steps and live ISO welcome: `po/sterenn-tour.pot`.
  - Control Center (with Updates): `po/tools/sterenn-tools.pot`.
  - Parental controls (the app and the login screen's message):
    `po/parental/sterenn-parental-controls.pot`.
  - Tonight's sky: `po/sky/sterenn-sky.pot`, and the towns' names in
    `sky/towns.txt` (`sky/make.py`).
  - Capsule of the day: `po/capsule/sterenn-capsule.pot`.
  - Downloads: `po/downloads/sterenn-downloads.pot`.
  - The versions' names in the boot menu: `po/boot/sterenn-boot-names.pot`.
    GRUB shows 74 characters of them, and `boot_names.rs` writes the letters
    it cannot draw without their accent.
- The Downloads browser extension: copy
  `build_files/downloads_extension/_locales/en/messages.json` to
  `_locales/<code>/` and translate each `message`. Its store listing is in
  `build_files/downloads_chrome/listing.json`. Raise the
  `version` of its `manifest.json` with every change. The lint stays red on
  this point until a maintainer has had Mozilla sign it (`sign-addon.yml`)
  and has committed the signed file.
- Folder names: the Family folder (`src/family_folder.rs` and
  `build_files/filemanager/patch.py`) and the games folder
  (`system_files/usr/libexec/sterenn-games-folder`).
- Password prompts of the apps: add a `<description xml:lang="…">` and a
  `<message xml:lang="…">` to each action of
  `system_files/usr/share/polkit-1/actions/io.github.sterenn_os.*.policy`.
- The terminal's messages, the welcome and the one of a missing command: copy
  `en.txt` of `system_files/usr/share/sterenn/welcome` and of
  `system_files/usr/share/sterenn/command-not-found` to `<language>.txt`, the
  same lines in the same order.
- Launchers: add `Name[<language>]` and `Comment[<language>]` (and
  `Keywords[<language>]`) to the `.desktop` files of `system_files/` and
  `iso_files/welcome/`.
- COSMIC texts: an `append()` for the language in
  `build_files/store/patch.py`, and its lines in the two Switch user patches
  (`build_files/greeter/`, `build_files/applets/`). Name COSMIC's own
  buttons and pages as COSMIC's translation does.
- Packaged apps whose own translation lags behind (Déjà Dup, Input
  Remapper): add the language to `LANGUAGES` in
  `build_files/app_translations/apply.py`. The image build then lists the
  texts to translate in `build_files/app_translations/<app>/<language>.po`.
- The note on a backup drive: a part for the language in
  `src/backup_read_me.txt`.
- Website: copy `website/i18n/fr.po` to `website/i18n/<language>.po`, set
  its header (`Language`, the language's own name in `X-Language-Name`, its
  `X-Locale` for link previews) and translate each msgstr: the language
  menu, the `hreflang` links and the sitemap follow. For the guide,
  translate `website/guide/en/` into `website/guide/<language>/`.
- The documentation in the session language: the apps' "?" buttons follow
  `LANGUAGES`. Add the language's website folder to the `case` of
  `system_files/usr/bin/sterenn-docs` (the Documentation launcher), and a
  line for it in the `docs` checks of `tests/check-scripts.sh`.
- The live ISO: the language's keyboards and countries
  (`build_files/first_steps/src/live_locale.rs`), its Flatpak languages in
  `iso_files/configure_live_iso.sh`, and
  the image tests' locale loops in `build_files/99-tests.sh`.

A translation that is too long for its place is shortened, the layout
stays. The apps' tests measure the tightest places (tabs, chips, captions)
in every language.

A new text in an app goes in four places: `tr("…")` where it shows, the
`TEXTS` list of its module (`parental_texts.rs` for the parental controls),
its program's template and every `.po` file. The pull request lint fails if a
`tr("…")` text is missing from its template (`tests/check-translations.py`).
The image build fails if a text of a template is in no `TEXTS` list, if an app
text or a tip is missing in a language, and if a new version of Déjà Dup or
Input Remapper brings texts that their translation and
`build_files/app_translations` leave in English. The lint fails if a translated
page of the website lacks a section, a paragraph, a list item, a link or a
picture of the English one, or gives another command.

Proposing new COSMIC defaults: see [docs/cosmic-defaults.md](docs/cosmic-defaults.md).
Running the project (stable promotions, COSMIC and Fedora updates, CI
failures): see [docs/maintaining.md](docs/maintaining.md).
