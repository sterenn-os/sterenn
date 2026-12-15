# Contributing to Sterenn OS

Thanks for helping. Sterenn OS is a small independent project: the image is
built, tested and published by CI from this repository.

## Reporting

- Bugs: run `ujust report-bug` on the affected computer, it opens a filled-in
  issue. Bugs that also happen with COSMIC on other systems belong to
  [COSMIC](https://github.com/pop-os/cosmic-epoch/issues).
- Questions and ideas: [Discussions](https://github.com/sterenn-os/sterenn/discussions).
- Security problems: privately, see [SECURITY.md](SECURITY.md).

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md); how
decisions are made is in [GOVERNANCE.md](GOVERNANCE.md).

## Changes

1. Open a pull request against `main`. Everything in the repository is in
   English: code, comments, docs and commit messages.
2. CI builds the image, installs it in a virtual machine, boots it and checks
   the desktop (screenshots in the run summary); shell scripts, Python
   scripts and workflows are linted. A pull request is merged once this is green.
3. Pull requests are squash-merged.

No personal information goes in the repository, which is public: commit
with your GitHub noreply address (<https://github.com/settings/emails>),
and give tests and examples invented names. A check of every pull request
refuses email addresses, home folders, phone numbers and picture metadata
(`tests/check-personal-info.py`).

Where things are:

- `Containerfile`, `build_files/`: the image build, one numbered script per
  step; `build_files/99-tests.sh` checks the result.
- `system_files/`: files copied as they are into the image.
- `tests/`: the virtual machine tests run by CI.
- `website/`: the website. Each page is a template in English
  (`website/templates/`, the frame of every page in `layout.html`), and
  each language has one translation file (`website/i18n/<language>.po`,
  each msgid the English text); `website/render.py` writes every page in
  every language, at the same addresses. After changing a text of a
  template, run `python3 website/render.py --update`: it adds the new text
  to every `.po` and drops the old one. Translate it there; when the
  English changed only a little, the former translation is already there,
  marked `#, fuzzy`: check it, then remove that line. The lint fails until
  every text has its translation. The website follows `stable`: a change
  goes online with the next `stable` that contains it (see
  [docs/maintaining.md](docs/maintaining.md)). The guide's pages (`docs/`)
  come from their texts in `website/guide/<language>/`. A word in bold
  there is a label the apps show, or is listed in
  `tests/guide-labels-elsewhere.txt` (another program's, or a heading).
  To look at the whole site, `bash website/build.sh /tmp/site` (needs
  ImageMagick and avifenc, from `libavif-tools`) and
  `python3 -m http.server -d /tmp/site`. The screenshots are stable's:
  `website/fetch-screenshots.sh DIR` (needs `gh`), then build with
  `SCREENSHOTS_DIR=DIR`; a build without them leaves their places out.
- `branding/`: the logo, wallpapers and icons, and how to regenerate them.

[docs/architecture.md](docs/architecture.md) is the full map: the apps, the
helpers that run as root, what runs on its own and the tests. A new app,
page or dialog follows [docs/interface.md](docs/interface.md), the rules
every window of Sterenn OS shares, from its mockup on.

Comments are written for the next person who reads the file. A header says
in a few lines what the file is for; a comment says why the code is the way
it is, not what it does, and describes it as it is now (history is in git).
A script's options go in its `--help`, the overall picture in
`docs/architecture.md`. The lint refuses a comment of more than 12 lines,
and one whose words tell history (`tests/check-comments.py`).

## Build and test locally

The apps (the tours, Control Center with Updates, Parental controls and
its service) are one Rust workspace in `build_files/first_steps`. On Fedora,
or in a Fedora toolbox on Sterenn OS:

```bash
sudo dnf install cargo rust clippy rustfmt gcc pkgconf-pkg-config libxkbcommon-devel wayland-devel libxcrypt-devel libcurl-devel python3
cd build_files/first_steps
cargo test --locked                                  # the unit tests
cargo clippy --locked --all-targets -- -D warnings   # a warning fails the image build
cargo run --locked --bin sterenn-tools               # or sterenn-tour, sterenn-parental-controls
cargo run --locked --bin sterenn-tools -- --check    # every text has its translations
```

From the root of the repository:

```bash
sudo dnf install just ShellCheck
just lint    # the static checks of pull requests
just build   # the whole image, with podman
```

The image build runs the same tests, clippy and `--check`, and CI then
boots the image in a virtual machine: what the apps change on the system
(through their helpers in `system_files/usr/libexec/`) is tested there.

## Translations

The texts Sterenn OS adds to the system are in English, French, German,
Spanish, Italian and Brazilian Portuguese. Any change to one of them goes in
every language. To add a language:

- Apps (`build_files/first_steps`), one template per program: copy it to
  `<language>.po` in the same folder (for example `nl.po`, or `pt_BR.po` for
  a regional variant), translate every `msgstr`, and add the file to the
  program's catalog in `src/i18n.rs`:
  - tours, first steps and live ISO welcome: `po/sterenn-tour.pot`, catalog
    `TOUR`;
  - Control Center (with Updates): `po/tools/sterenn-tools.pot`, catalog
    `TOOLS`;
  - Parental controls (the app and the login screen's message):
    `po/parental/sterenn-parental-controls.pot`, catalog `PARENTAL`.
- Password prompts of the apps: add a `<description xml:lang="…">` and a
  `<message xml:lang="…">` to each action of
  `system_files/usr/share/polkit-1/actions/io.github.sterenn_os.*.policy`.
- Terminal tips: copy `system_files/usr/share/sterenn/tips/en.txt` to
  `<language>.txt`, one tip per line, in the same order.
- Launchers: add `Name[<language>]` and `Comment[<language>]` (and
  `Keywords[<language>]`) to the `.desktop` files of `system_files/` and
  `iso_files/welcome/`.
- COSMIC Store texts: add an `append()` for the language in
  `build_files/store/patch.py`.
- Packaged apps whose own translation lags behind (Déjà Dup, Input
  Remapper): add the language to `LANGUAGES` in
  `build_files/app_translations/apply.py`; the image build then lists the
  texts to translate in `build_files/app_translations/<app>/<language>.po`.
- Website: copy `website/i18n/fr.po` to `website/i18n/<language>.po`, set
  its header (`Language`, the language's own name in `X-Language-Name`, its
  `X-Locale` for link previews) and translate each msgstr: the language
  menu, the `hreflang` links and the sitemap follow. For the guide,
  translate `website/guide/en/` into `website/guide/<language>/`, and add
  the language to `LANGS` in `tests/check-guide-labels.py`.
- The documentation in the session language: add the language's website
  folder to `site_folder_of` in `build_files/first_steps/src/i18n.rs` (the
  apps' "?" buttons) and to the `case` of `system_files/usr/bin/sterenn-docs`
  (the Documentation launcher and the tips), and a line for it in the
  `docs` checks of `tests/check-scripts.sh`.

A new text in an app goes through `tr("…")` and into its program's
template and every `.po` file. The pull request lint fails if a `tr("…")`
text is missing from its template (`tests/check-translations.py`), and the
image build fails if an app text or a tip is missing in a language, and
if a new version of Déjà Dup or Input Remapper brings texts that their
translation and `build_files/app_translations` leave in English. The
website build fails if a translated page lacks a section, a command, a
screenshot or a language link of the English one.

Proposing new COSMIC defaults: see [docs/cosmic-defaults.md](docs/cosmic-defaults.md).
Running the project (stable promotions, COSMIC and Fedora updates, CI
failures): see [docs/maintaining.md](docs/maintaining.md).
