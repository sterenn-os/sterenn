# Sterenn OS branding

The Python scripts name the libraries they need in their header (PEP 723),
at the versions that drew the pictures of the repository: `uv run SCRIPT`
installs exactly those. Renovate does not update them: move them to newer
versions when the pictures are drawn again.

## Logo

"Sky layers": a disc cut into three bands by two curved gaps, like the
layers of the sky seen from space, tilted a little, from the palest blue at
the top to the deepest at the bottom. `logo/mark.py` draws it with exact arcs
(no masks), for the SVGs, the prompt font and the icons that carry it. Marks
in one color have wider gaps. The wordmark "sterenn" is Manrope SemiBold,
stored as outlines in `logo/glyphs.json` (written by `logo/glyphs.py`) so the
SVGs need no font. The same file holds the full name "Sterenn OS", which the
default wallpaper and the boot screen show.

- `logo/sterenn-logo.svg`: the mark (installed as the `sterenn-logo` icon)
- `logo/sterenn-logo-symbolic.svg`: the mark in one color (installed as
  `sterenn-logo-symbolic`, the icon of the Sterenn OS group in the App
  Library)
- `logo/sterenn-readme-banner.svg`: the README header, the logo and the
  name in white on the night sky of the tour (`tour/build.py`)
- `logo/sterenn-logo.png`: the mark, 512 px (Artifact Hub)
- `logo/sterenn-logo-horizontal-dark.svg` / `-light.svg`: mark + wordmark,
  for dark and light backgrounds
- `logo/sterenn-os-logo-horizontal-dark.svg`: mark + "Sterenn OS", for dark
  backgrounds. Its text alone is the name on the boot screen and in the
  release wallpapers' corner
- `logo/sterenn-os-name-dark.svg`: "Sterenn OS" alone, its box fitted to the
  letters, beside the mark in the website's header and footer
- `logo/sterenn-favicon.svg`: the website's tab icon, the mark in its colors
  for light backgrounds when the browser is light
- `system_files/usr/share/pixmaps/fedora*.png`, `system-logo-white.png`: the
  mark or the logo under the names of Fedora's logo files, which programs
  such as the installer ask for
- `build_files/downloads_extension/icons/`: the mark as the icon of the
  Sterenn Download Manager extension, 48, 96 and 128 px, and its toolbar
  button, 16 and 32 px

## Boot screen

The `Sterenn OS` Plymouth theme, in
`system_files/usr/share/plymouth/themes/sterenn/`. It is Fedora's BGRT
theme (the PC maker's logo from the firmware, for a flicker-free boot) with
our images:

- `bgrt-fallback.png`: the mark at 192x192, shown in the middle when the
  firmware has no logo (virtual machines, some PCs)
- `watermark.png`: "Sterenn OS" alone, 70 px high, at the bottom (the
  middle of the screen already shows the mark when the PC has no logo)

Regenerate both with `node plymouth/render.js` (Playwright).
- the spinner: Fedora's frames tinted with the logo blues at build time
  (`build_files/plymouth/tint.py`)

The theme file itself is generated from Fedora's `bgrt.plymouth` during the
build (`build_files/20-cosmic.sh`), so it follows Fedora's settings.

Regenerate the SVGs with `uv run logo/build.py`.

## Wallpaper

All 5120x2880, in `system_files/usr/share/backgrounds/sterenn/`:

- `sterenn-45-polaris.jpg`, and one per later release
  (`sterenn-<Fedora release>-<name>.jpg`): the release's wallpaper, the
  default COSMIC wallpaper and the greeter background of its release (see
  below)
- `sterenn-aurora.jpg`: the northern lights, three curtains of light
  folding across a teal night, offered in Settings
- `sterenn-comet.jpg`: a comet high on the right, its dust tail as wide
  veils of light fanning out toward the lower left, each with one sharp lit
  edge, beside a straight and bluer gas tail, in a royal-blue night,
  offered in Settings
- `sterenn-crescent.jpg`: a crescent and the wide rings behind it, cut out
  of indigo paper, each layer casting a soft shadow, offered in Settings
- `sterenn-ringed-planet.jpg`: a matte steel-blue planet toward the lower
  right, lit from the upper left, its rings sweeping across the frame and
  casting their shadow on its cloud bands, offered in Settings
- `sterenn-shooting-stars.jpg`: a meteor shower in fine lines, every trail
  from the same point of the sky, in a night blue, deep overhead and lighter
  low down, whose fine small stars fade toward the horizon, offered in
  Settings
- `sterenn-solar-eclipse.jpg`: a total eclipse, the night disc of the Moon
  in the soft corona of the Sun, the last bead of sunlight on its edge, in
  an ink-blue sky, offered in Settings
- `sterenn-star-trails.jpg`: a long exposure in fine lines, the stars
  turning around the pole, set at the place of the release wallpapers' star
  (the Little Bear's stars draw their true arcs, Polaris the small one by
  the pole), in a slate-gray night, offered in Settings
- `sterenn-supernova.jpg`: a star bursting left of center, wave fronts of
  light spreading out around it and thin spikes of light, in slate blue,
  offered in Settings

COSMIC Settings lists the wallpapers in the order of the folders on disk
(alphabetical in the deployed image), so the file names put the release
wallpapers first (a digit sorts before a letter), oldest first, then the
others in alphabetical order. Settings offers no other wallpapers but those
of COSMIC's constellations (its theme bundles, in Settings > Appearance),
which the build keeps in `/usr/share/backgrounds/system76` so that they
come after ours. Fedora's wallpapers and COSMIC's others are left out
(`build_files/20-cosmic.sh`).

### Release wallpapers

Each release is named after a star (`build_files/release-names`) and has its
own wallpaper, drawn by `wallpaper/release.py` with the same rules so that
they make a series:

- the release's star sits left of center, the only star with four thin
  rays
- its constellation is drawn from its stars' real positions, magnitudes and
  colors (`wallpaper/stars.py`, J2000), as on a sky chart: hair-thin lines
  that stop short of the stars, each star sized by its magnitude with a faint
  glow of its own color, turned so that the figure unfolds from the star
  toward the lower right, the same size on every release, clear of the
  panel, the dock and the name, and whole on 4:3 screens
- circles around the star, as far apart on every release, as orbits, over
  a night-blue field and in the logo's blues
  (`wallpaper/shaders/release.frag`). The small stars behind are as many as
  the real sky has around that constellation (below)
- "Sterenn OS" and the release's name, in Manrope Regular and pale blue
  (`wallpaper/release-glyphs.json`, written by `wallpaper/release_glyphs.py`),
  sit in the bottom right corner, with no stars next to them. Once COSMIC
  crops the wallpaper to fill, they are whole on 16:9 and 16:10 screens,
  whole but against the edge on 3:2 ones. 4:3, 5:4 and 21:9 screens cut
  part of them

The names follow the sky of each release's season: after Polaris, an April
release (even Fedora number) takes a star of the spring and summer sky, an
October one a star of the autumn and winter sky, the best known names first. A
constellation comes back no sooner than 3 years later, with another of its
stars in the middle, so that the wallpapers keep changing. A new release name
needs its constellation in `wallpaper/stars.py` (lint checks it). The first
steps tour draws the same figures (`tour_opening.rs`), from
`build_files/first_steps/res/release-figures.json`, which
`uv run wallpaper/release.py --figures` prints: write it again after any change
to `wallpaper/stars.py` or to the way a figure lies. A new Fedora
release in the Containerfile needs its wallpaper rendered and set as the
default (`wallpaper/build.sh`, then the three `com.system76.CosmicBackground*`
defaults, `Containerfile.helpers` and the `Justfile`, which lint checks too).
The previous releases' wallpapers stay in the image for the accounts that
picked them.

Keep the main elements inside the center so they survive cropping to 16:10,
4:3 and 21:9. `wallpaper/build.sh` renders them all, and the output is
deterministic (fixed seeds). Keep the file names: accounts that picked a
wallpaper in Settings point to its path, and cosmic-bg shows no wallpaper at
all when that file is gone. To take a wallpaper out, add it with the one
that replaces it to `REPLACED_WALLPAPERS` in
`system_files/usr/libexec/sterenn-migrate-defaults`, which moves those
accounts to the replacement at boot. An icon theme taken out goes to
`REPLACED_ICON_THEMES` in the same way.

The first steps tour shows the wallpapers as small thumbnails (224x126 JPEGs
in `system_files/usr/share/sterenn/wallpapers/`, same file names, 448x252 for
the release wallpapers, as the tour shows the release's own larger, in the
place of four, and leaves the earlier releases' to COSMIC Settings): run
`uv run branding/tour/thumbnails.py` from the repository root after adding, removing or changing a wallpaper
(the image build checks that each wallpaper has its thumbnail).

There are no light versions: the same wallpaper serves both themes. Later
COSMIC releases read a wallpaper per theme (`com.system76.CosmicBackground.Dark`
/ `.Light`). Both point to the default.

The sky of the release wallpapers is a GLSL fragment shader,
`wallpaper/shaders/release.frag` (`common.glsl` holds its palette, its
night-blue field `nightField` and the film-like finish), rendered tile by
tile with WebGL 2 in Playwright's headless Chromium by
`wallpaper/shaders/render.js NAME OUT.png [WIDTH HEIGHT]`.

Every wallpaper keeps the top panel and the dock readable: no black edges,
nothing dazzling behind them. Nothing bright sits in the middle either: the
windows' frosted glass lets it through, behind their text.

Each wallpaper is its own kind of picture, on a background of its own in a
single hue close to the theme's blues, so that no two look alike: only the
release wallpapers share theirs, as a series. Stars only where the subject
is a sky: none on the supernova.

The painted wallpapers (aurora, comet, crescent, ringed planet, solar
eclipse, supernova) are drawn with numpy by `wallpaper/painted.py`, with the
tools of `wallpaper/paint.py`: big simple shapes modeled by light, light
added as a screen, shadows of a deep blue, never gray. Each is drawn in the
brand's blues. Most are then turned to their own hue in OKLCH (`one_hue`).

The line wallpapers (shooting stars, star trails) are drawn as SVG by
`wallpaper/concept.py`, rendered by `wallpaper/render.js` and laid over their
own field (`wallpaper/field.py`: a few colors mixed in OKLab, with a soft
light) by `wallpaper/compose.py lines`, with a fine grain against banding.

The small stars of the release, painted and shooting-stars wallpapers come
from `wallpaper/night_sky.py`: a sky scattered with a fixed seed as the real
one is, few bright stars and many faint ones, more of them toward the Milky
Way, drawn as flat dots sized by magnitude (finer on the shooting stars, and
thinning out toward their horizon). Each wallpaper shows the part of that
sky its chart names (the release wallpapers, the part around their
constellation), so no two have the same stars. It uses no star catalog:
only the constellations of `wallpaper/stars.py` are real.

`wallpaper/sterenn-logo-scene.jpg`, the logo as a scene, is the website's
header image, and is not one of the image's wallpapers. It is built from two
layers:

- `wallpaper/sky.py`: sky gradient, procedural Milky Way and stars (numpy)
- `wallpaper/foreground.py`: the logo mark as a planet, its three bands
  lit from the top left, in a blue halo (SVG, rendered by
  `wallpaper/render.js` with Playwright's Chromium)

`wallpaper/compose.py dark` dims the
sky, adds a blue glow behind the planet and a fine grain against banding, and
writes the JPEG.

## fastfetch

`fastfetch` (an alias of `ublue-fastfetch`) shows the mark as terminal art
next to the system information:

- `system_files/usr/share/ublue-os/fastfetch/sterenn-dark.txt` /
  `-light.txt`: the mark as text, 20 rows by 47 columns. Each cell holding
  part of the mark is a glyph of the Sterenn Prompt font (`prompt-font/`)
  that draws the mark's exact shape inside that cell, in that cell's color,
  laid out for COSMIC Terminal's cells (8.4 by 20 pixels at its default
  size). So the disc is as round and smooth as text. Cells have no
  background color: the terminal is translucent, and opaque backgrounds
  would show as dark squares. The light version uses the mark's colors for
  light backgrounds. Regenerate them with `uv run fastfetch/build.py`
  after any change to the font's logo cells.
- `system_files/usr/share/ublue-os/fastfetch.jsonc`: the modules (image, OS,
  COSMIC version, hardware...), with Nerd Font icons
- `system_files/usr/bin/ublue-fastfetch`: picks the logo for the COSMIC
  dark/light mode. `ublue-bling-fastfetch` gives the keys the COSMIC accent
  color. A user's own `~/.config/fastfetch/config.jsonc` is used instead
  when it exists.

## Shell prompt font

`system_files/usr/share/fonts/sterenn/sterenn-prompt.ttf`, generated
by `uv run prompt-font/build.py <output>` (fontTools): the arrows, the logo
mark and the icons of the Starship prompt
(`system_files/usr/share/sterenn/starship.toml`), and the cells of the
fastfetch logo, in plane 16 private use code points. The arrows span COSMIC Terminal's whole line (1.4 times the font
size, with its default font Noto Sans Mono). Nerd Font arrows only reach the
font's own height there. Rebuild the font after any change to the script:
the image copies the committed font, and the Lint workflow fails when it is
not the one the script builds (`uv run prompt-font/build.py --check <font>`).

## Icons

The `Sterenn OS` icon theme is Tela circle, recolored with the accent
(`build_files/icon_theme/`), with a few icons of our own in front of it.
`icons/build.py` draws them as SVG:

- folders, home, desktop, network and trash (`build_files/icon_theme/layer/places/`):
  a whole folder in the logo blues (back panel with its tab, a sheet of paper,
  a lighter front panel) with a white symbol. The Projects folder (code, `</>`)
  and the Games folder (a gamepad) have one too: COSMIC Files finds them in
  user-dirs.dirs (`build_files/filemanager/patch.py`)
- common file types (`build_files/icon_theme/layer/mimetypes/`): a light page
  whose symbol and folded corner take the color of the type (documents blue,
  spreadsheets green, archives amber...). Language-specific icons (Python,
  Rust...) stay Tela's.
- our launchers' icons (`system_files/usr/share/icons/hicolor/scalable/apps/sterenn-*.svg`)
  and those of the live ISO's welcome tour and installer
  (`iso_files/welcome/*.svg`), drawn in `icons/launchers.py`: an object in
  relief that fills an accent disk. White where the light falls (from the top
  left), the blues of the logo for the rest, one deep part and a touch of the
  logo's cyan. A shadow is made of translucent layers, never of an SVG blur.
  So that none looks emptier or fuller than the others, the object covers 25
  to 70% of the disk and its longer side spans 75 to 95% of it.
  `python3 branding/icons/build.py --check` measures each icon and refuses
  one outside the rule (the lint runs it when the icons change). Control
  Center's is the logo mark itself, which fills its disk.
- the few symbols the icon themes lack (`sterenn-*-symbolic.svg` next to
  them, and Tonight's sky's own in `build_files/first_steps/sky/`), drawn
  like Tela's: lines 2 px wide on a 16 px grid
- Firefox and Thunderbird (`build_files/icon_theme/layer/apps/`): their
  official logos (`icons/mozilla/`, Mozilla's files unchanged), only scaled
  so that their round body is as wide as the other icons' disks. Mozilla's
  trademark rules forbid redrawing them, changing their colors or setting
  them on a disk.

The files are named like Tela's, and the theme also takes every name that
Tela links to them (`build_files/icon_theme/compose.py`). Regenerate them with
`uv run icons/build.py` after a change.

## Avatars

The profile pictures offered in COSMIC Settings, 512x512 PNGs in
`system_files/usr/share/pixmaps/faces/`: 22 subjects from space in a
semi-realistic style (worlds, spacecraft, an astronaut, a visitor), each a
small scene on a disc, in the place where the subject really is: the black of
space for the worlds and what flies around them, a clear night or the last of
the day seen from the ground, the dome of an observatory open on the night,
Mars at the end of the day, the Moon under the Earth, lit as in a film. No sky
takes a color that nature would not give it, but for the visitor's: he is at
home, under the amber sky of his own world. A thin light edge sets the disc
off from a wallpaper of the same color. The Moon, the Earth, the Sun, Mars,
the two giant planets and the galaxy are the real ones, from NASA's pictures
and maps. Outside the disc the picture is transparent. `pop-robot.png`, the
picture COSMIC Settings gives accounts without one, is a link to `planet.png`.

Each picture is a GLSL fragment shader, rendered like the shader wallpapers:

- `avatars/shaders/NAME.frag`: one picture. The worlds are spheres under one
  sun, the objects are scenes of simple shapes, ray marched (`march.glsl`),
  the rover, the lander, the radio dish and the telescope on a ground of their
  own, each with its own light. `lib.glsl` holds the noise, the shapes, the
  skies (the black of space, a night seen from the ground, the nebula behind
  the Earth), what lies far away (hills, peaks, firs, the Milky Way, a world
  or a sea of clouds below) and the finish
- `avatars/avatars.json`: for each picture, the two colors of its sky (which
  also light the subject), the seed of its stars, its textures, the color of
  the ground below it and the axes along which its subject is centered
- `avatars/render.js NAME OUT.png [SIZE]`: renders one shader with WebGL 2
  in Playwright's headless Chromium
- `avatars/build.py`: renders each picture at four times its size, lets its
  brightest parts glow as in a camera, scales it down, cuts the disc and
  draws its edge
- `avatars/*.jpg`: the textures, from NASA (see Licenses), saved without
  their metadata. `earth.jpg`, `mars.jpg`, `giant.jpg` (Neptune) and
  `ringed.jpg` (Saturn) are maps as published, `galaxy.jpg` is the picture scaled to
  2048 px wide
- `avatars/disc.py moon|sun SOURCE.jpg OUT.jpg`: cuts `moon.jpg` and
  `sun.jpg`, the disc alone, out of NASA's picture

`build.py` also checks that each subject listed as centered sits in the
middle of its picture, to half a pixel (`--check` runs the check alone).

Regenerate them from `branding/` (every picture, or only those named). The
output is deterministic:

```sh
uv run avatars/build.py
```

then compress them losslessly with
`oxipng -o 4 --strip safe ../system_files/usr/share/pixmaps/faces/*.png`.

Keep the file names: an account's settings name the path of its picture, and
`sterenn-login-pictures` gives the login screen the picture found there.

## Pictures of the apps

- Capsule of the day: 60 pictures of NASA and ESA and their thumbnails,
  cut to the shape of a screen by `build_files/first_steps/capsule/make.py`
  from `capsules.tsv`, which also writes their credits
  (`/usr/share/licenses/sterenn-capsule/CREDITS`, also shown under each
  picture).
- The explorer's missions: the ringed planet and the comet
  (`build_files/first_steps/res/missions/`), drawn by `missions/build.py`
  on the night of the release wallpapers.
- Tonight's sky: its symbols (`build_files/first_steps/sky/*.svg`), 16 px
  like Tela's, written by `icons/build.py`. Its stars and towns come from
  Wikidata (CC0) through `build_files/first_steps/sky/make.py`.
- The layout cards of Control Center (`build_files/first_steps/res/layout-*.svg`,
  dark and light): a desktop in miniature, with a panel and a dock or with
  one bar at the bottom, drawn by hand.

## Firefox theme

`firefox-theme/build.py` writes the static theme Firefox wears: one theme
for both looks, in the colors of the frosted windows, with a fox's head
drawn as a silver wireframe, lit by the four-ray star of the release
wallpapers that it looks up at from a deep sky, so that a new wallpaper
needs no new version. Firefox installs only add-ons signed by Mozilla:
`sign-addon.yml` has it signed into
`system_files/usr/share/sterenn/firefox/sterenn-theme.xpi`, and each change
needs a new `VERSION`. Firefox installs that file once (policy). Later
versions reach it from the site (`website/extensions.py`).

## Licenses

The project's own artwork (logo, wallpapers, icons drawn by
`icons/build.py`, the avatars, the prompt font, the Plymouth images, the
Firefox theme, the tours' pictures, the live session's icons, the website's
social pictures) is under the repository's Apache-2.0 license, except the
shader helpers below. `assets.txt` says whose each picture, font and data
file of the repository is, and the lint refuses one that is not in it
(`tests/check-assets.py`). Third-party parts shipped in the image or used to
draw its pictures:

| Part | Source | License |
|------|--------|---------|
| Wordmark letters (outlines in `logo/glyphs.json`) | [Manrope](https://github.com/google/fonts/tree/main/ofl/manrope) SemiBold | SIL Open Font License 1.1 |
| Release names on the release wallpapers (outlines in `wallpaper/release-glyphs.json`) | [Manrope](https://github.com/google/fonts/tree/main/ofl/manrope) Regular | SIL Open Font License 1.1 |
| The Moon in the avatars (`avatars/moon.jpg`) | ["Waning Gibbous"](https://images.nasa.gov/details/GSFC_20171208_Archive_e001860), NASA's Scientific Visualization Studio, from Lunar Reconnaissance Orbiter data | Public domain |
| Sun avatar (`avatars/sun.jpg`) | ["SDO:AIA Full-Disk View of Launching Filament"](https://images.nasa.gov/details/GSFC_20171208_Archive_e002069), NASA/GSFC/SVS/SDO | Public domain |
| Galaxy avatar (`avatars/galaxy.jpg`) | ["Barred Spiral Galaxy NGC 1300"](https://images.nasa.gov/details/GSFC_20171208_Archive_e002154), NASA, ESA and The Hubble Heritage Team (STScI/AURA) | Public domain |
| The Earth in the avatars (`avatars/earth.jpg`) | Blue Marble: Next Generation (May 2004, with topography and bathymetry), NASA Earth Observatory: `images/BMNG_world.topo.bathy.200405.3.2048x1024.jpg` of [NASA WorldWind](https://github.com/NASAWorldWind/WebWorldWind) (commit `5ffe2df`) | Public domain |
| Mars and the giant planets in the avatars (`avatars/mars.jpg`, `avatars/giant.jpg`, `avatars/ringed.jpg`) | `Images and Textures/Mars/Mars.jpg`, `Neptune/Neptune.jpg` and `Saturn/Saturn.jpg` of [NASA 3D Resources](https://github.com/nasa/NASA-3D-Resources) (commit `11ebb4e`). Credits on NASA's pages for [Mars](https://science.nasa.gov/3d-resources/mars/), [Neptune](https://science.nasa.gov/3d-resources/neptune/) and [Saturn](https://science.nasa.gov/3d-resources/saturn/) (the last two are painted maps) | Public domain |
| Firefox and Thunderbird icons (`icons/mozilla/firefox.svg`, `icons/mozilla/thunderbird.svg`) | `browser/branding/official/content/about-logo.svg` of [Firefox](https://github.com/mozilla-firefox/firefox) and `mail/branding/thunderbird/content/about-logo.svg` of [Thunderbird](https://github.com/thunderbird/thunderbird-desktop), unchanged | MPL-2.0. Firefox and Thunderbird are trademarks of the Mozilla Foundation, used under its [trademark guidelines](https://www.mozilla.org/foundation/trademarks/) to show the real apps |
| Icon theme base | [Tela circle](https://github.com/vinceliuice/Tela-circle-icon-theme), recolored | No license file in the upstream repository (the author's other themes are GPL-3.0) |
| Cursor theme | [Bibata](https://github.com/ful1e5/Bibata_Cursor), recolored | GPL-3.0 (its LICENSE ships with the theme) |
| Boot spinner frames | Fedora's Plymouth spinner theme, tinted | GPL-2.0-or-later |
| Symbols font (icons of fastfetch and the prompt) | [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) "Symbols Only" release (`build_files/30-packages.sh`) | As its LICENSE, installed in `/usr/share/licenses/nerd-fonts-symbols` |
| Shell prompt | [Starship](https://github.com/starship/starship) release binary (`build_files/30-packages.sh`) | ISC (its LICENSE installed in `/usr/share/licenses/starship`) |
| Update tool | [uupd](https://github.com/ublue-os/uupd), built from source (`build_files/uupd/build.sh`) | Apache-2.0 (its license and its Go modules' installed in `/usr/share/licenses/uupd`) |
| COSMIC theme bundles: wallpapers, Universe icons, settings | [cosmic-theme-bundles](https://github.com/pop-os/cosmic-theme-bundles) at a pinned commit (`build_files/20-cosmic.sh`) | GPL-3.0 for the code and settings (its `LICENSE.md`), CC BY-SA 4.0 for the wallpapers and icons (its `COPYING`). Both installed in `/usr/share/licenses/cosmic-theme-bundles` |
| Capsule of the day pictures (`/usr/share/sterenn/capsule`) | 44 from NASA, 16 from ESA/Hubble and ESA/Webb, listed in `build_files/first_steps/capsule/capsules.tsv` | NASA's media usage guidelines, CC BY 4.0 for ESA's. Each picture's credit is in `/usr/share/licenses/sterenn-capsule/CREDITS` |
| Stars and towns of Tonight's sky (`build_files/first_steps/sky/stars.txt`, `towns.txt`) | [Wikidata](https://www.wikidata.org), through `sky/make.py` | CC0 |
| 7-Zip (`/usr/libexec/sterenn-7zip/7zz`) | The official release binary (`build_files/30-packages.sh`) | GNU LGPL 2.1 or later, with the unRAR restriction (its `License.txt` and the LGPL text, installed in `/usr/share/licenses/sterenn-7zip`) |
| yt-dlp's signing key (`system_files/usr/share/sterenn/video-tool/yt-dlp.asc`) | The public key of [yt-dlp](https://github.com/yt-dlp/yt-dlp)'s releases | A public key, to check its signatures |
| Fedora's signing keys (`build_files/verify-base/fedora-*.asc`) | The public keys of [Fedora](https://fedoraproject.org/security/)'s releases | Public keys, to check the packages of its image |
| The key of the NVIDIA modules (`system_files/etc/pki/akmods/certs/akmods-ublue.der`) | [Universal Blue](https://github.com/ublue-os/main)'s public certificate | A public certificate, for Secure Boot |
| Shader helpers of the avatars and wallpapers: `hash12`, `hash13`, `hash33`, the distance functions and `smin` (`avatars/shaders/lib.glsl`, `wallpaper/shaders/common.glsl`) | "Hash without Sine" and the distance functions published on Shadertoy | MIT (notices in `shader-notices.txt`). Only the rendered pictures ship |

The crates built into Sterenn OS's programs are listed with their license
texts in `/usr/share/licenses/sterenn-os/THIRD-PARTY.txt`, written at build
(`build_files/first_steps/licenses.py`).

The LocalSend QR code of the tour (`system_files/usr/share/sterenn/localsend-qr.svg`)
points to `https://localsend.org/download`, and the KDE Connect one of
Control Center's phone page (`kdeconnect-qr.svg`) to
`https://play.google.com/store/apps/details?id=org.kde.kdeconnect_tp`: made with
[python-qrcode](https://github.com/lincolnloop/python-qrcode), error
correction M, a border of 2 modules, SVG path output.

The website uses the [Inter](https://rsms.me/inter/) font for its text and
[Manrope](https://github.com/google/fonts/tree/main/ofl/manrope) SemiBold for its titles
(`website/fonts/`, not in the image), both under the SIL Open Font License
1.1, whose texts `OFL.txt` (Inter) and `OFL-Manrope.txt` are published with
them.
