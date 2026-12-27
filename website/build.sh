#!/usr/bin/env bash
# Assemble the website into the given directory (default: _site).
# The logo and the wallpaper come from the repository, so the site always
# shows the current branding. Needs ImageMagick and avifenc (libavif).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:-${root}/_site}"

rm -rf "${out}"
mkdir -p "${out}/img"

# Every page in every language, from the templates and the translations
# (website/render.py), before the checks and the changes below
src="$(mktemp -d)"
trap 'rm -rf "${src}"' EXIT
python3 -I "${root}/website/render.py" "${src}"
mapfile -t all_pages < <(cd "${src}" && find . -name index.html -printf '%P\n' | sort)

# Live ISO download: ISO_BASE_URL is the public URL of the R2 bucket. Until
# it is set, link to the live ISO workflow runs (needs a GitHub login).
# One ISO per image: sterenn, and sterenn-nvidia for NVIDIA cards.
iso_name="sterenn-live-amd64.iso"
iso_nvidia_name="sterenn-nvidia-live-amd64.iso"
runs="https://github.com/sterenn-os/sterenn/actions/workflows/build-live-iso.yml?query=branch%3Amain+is%3Asuccess"

# Size of each ISO online (Content-Length), shown next to the download button
declare -A iso_sizes=()
if [[ -n "${ISO_BASE_URL:-}" ]]; then
  for kind in main nvidia; do
    name="${iso_name}"
    [[ "${kind}" == nvidia ]] && name="${iso_nvidia_name}"
    bytes="$(curl -fsSIL --retry 2 --max-time 20 "${ISO_BASE_URL%/}/${name}" 2>/dev/null \
      | tr -d '\r' | awk 'tolower($1) == "content-length:" { n = $2 } END { print n }' || true)"
    if [[ "${bytes}" =~ ^[0-9]+$ ]] && (( bytes > 100000000 )); then
      iso_sizes[${kind}]="$(awk -v b="${bytes}" 'BEGIN { printf "%.1f", b / 1e9 }')"
      echo "${name}: ${iso_sizes[${kind}]} GB"
    fi
  done
fi

# Desktop screenshots for the screenshots page and the home page preview,
# from SCREENSHOTS_DIR (filled by website/fetch-screenshots.sh in CI). Files
# are named like 03-desktop.png. The pages show a screenshot only if it is
# there (blocks between <!-- shot:NAME --> and <!-- /shot -->).
shots_dir="${SCREENSHOTS_DIR:-}"
shots=""
# The home page shows these app windows alone, at their real size, cut out
# along their border (window_box)
win_shots="first-steps-1 updates parental-controls-child parental-more-time tools-overview"
# ... and the child's time left, open from the panel: its popup alone
pop_shots="parental-time-left"
# shellcheck source=website/crop.sh
source "${root}/website/crop.sh"
if [[ -n "${shots_dir}" && -f "${shots_dir}/info.env" ]]; then
  mkdir -p "${out}/img/screenshots" "${out}/img/guide"
  cuts=()
  for file in "${shots_dir}"/*.png "${shots_dir}"/*.ppm; do
    [[ -e "${file}" ]] || continue
    name="$(basename "${file%.*}")"
    name="${name#[0-9][0-9]-}"
    [[ " ${shots} " == *" ${name} "* ]] && continue
    kind=whole
    [[ " ${win_shots} " == *" ${name} "* ]] && kind=window
    [[ " ${pop_shots} " == *" ${name} "* ]] && kind=popup
    cuts+=("${kind} ${file}")
    shots+=" ${name}"
  done
  printf '%s\0' "${cuts[@]}" | each_picture cut_shot "${out}/img/screenshots"
  # The pictures of the guide and of the other pages
  # (website/guide/images.txt), cut from them
  guide_images="$(grep -vE '^(#|$)' "${root}/website/guide/images.txt" | tr '\n' '\0' \
    | each_picture cut_guide_image "${shots_dir}" "${out}/img/guide" | tr '\n' ' ')"
  # shellcheck source=/dev/null
  source "${shots_dir}/info.env"
elif [[ -n "${shots_dir}" ]]; then
  # CI always passes the screenshots of the latest image
  echo "::error file=website/build.sh::SCREENSHOTS_DIR=${shots_dir} has no screenshots (see website/fetch-screenshots.sh)"
  exit 1
fi
# The home page needs its screenshots: fail when the boot test no longer
# takes one (renamed or removed) rather than drop it silently
for name in ${win_shots} ${pop_shots}; do
  if ! grep -qE "[0-9]{2}-${name%-[0-9]}" "${root}/tests/vm-lib.sh"; then
    echo "::error file=website/build.sh::screenshot ${name} (win_shots or pop_shots) is not taken by tests/vm-lib.sh"
    exit 1
  fi
  if [[ -n "${shots}" && " ${shots} " != *" ${name} "* ]]; then
    echo "::error file=website/build.sh::screenshot ${name} (win_shots or pop_shots) is missing from the latest boot test"
    exit 1
  fi
done
# The pictures cut for the pages (the guide, Why, Screenshots, the home
# page): each one a page shows is listed in images.txt and cut from a
# screenshot that the boot test takes. One whose screenshot is new (taken by
# this revision's boot test, not yet by the stable image's) shows from the
# next stable on.
guide_list="${root}/website/guide/images.txt"
guide_names=" $(awk '!/^#/ && NF { printf "%s ", $1 }' "${guide_list}")"
# The windows among them: cut along their round corners, styled as such
guide_windows="$(awk '!/^#/ && NF && $3 == "window" { printf "%s ", $1 }' "${guide_list}")"
guide_errors=0
while read -r image shot cut; do
  [[ -z "${image}" || "${image}" == \#* ]] && continue
  if ! grep -qE "[0-9]{2}-(${shot}\b|${shot%-[0-9]}-\\$)" "${root}/tests/vm-lib.sh"; then
    echo "::error file=website/guide/images.txt::${image}: screenshot ${shot} is not taken by tests/vm-lib.sh"
    guide_errors=1
  elif [[ -n "${shots}" && " ${guide_images:-} " != *" ${image} "* ]]; then
    echo "::notice file=website/guide/images.txt::${image}: screenshot ${shot} is new, the pages show it from the next stable image"
  fi
done < "${guide_list}"
for name in $(find "${src}" -name '*.html' -exec grep -ohE 'img/guide/[a-z0-9-]+\.webp' {} + \
    | sed -E 's#img/guide/(.*)\.webp#\1#' | sort -u); do
  if [[ "${guide_names}" != *" ${name} "* ]]; then
    echo "::error file=website/guide/images.txt::image ${name} is shown on a page but not listed here"
    guide_errors=1
  fi
done
# One name, one picture: a second line of the same name would overwrite the
# first one's cut
for name in $(awk '!/^#/ && NF { print $1 }' "${guide_list}" | sort | uniq -d); do
  echo "::error file=website/guide/images.txt::${name} is listed twice: give the second one its own name"
  guide_errors=1
done
# The Web apps without their sites' logos are for the screenshot comparison
# only (tools-web-apps): the pages show them with their logos
if grep -qE '^[a-z0-9-]+ +tools-web-apps( |$)' "${guide_list}" \
    || grep -rqF --include='*.html' '<!-- shot:tools-web-apps -->' "${src}"; then
  echo "::error file=website/guide/images.txt::tools-web-apps has no logos: show tools-web-apps-logos"
  guide_errors=1
fi
(( guide_errors == 0 )) || exit 1
[[ -n "${guide_images:-}" ]] && shots+=" ${guide_images}"

# With screenshots (CI), every screenshot a page shows must be in the latest
# boot test: a page never keeps an old one, nor silently drops one
if [[ -n "${shots}" ]]; then
  missing=0
  for name in $(find "${src}" -name '*.html' -exec grep -ohE '<!-- shot:[a-z0-9-]+ -->' {} + \
      | sed -E 's/<!-- shot:([a-z0-9-]+) -->/\1/' | sort -u); do
    [[ "${guide_names}" == *" ${name} "* ]] && continue
    if [[ " ${shots} " != *" ${name} "* ]]; then
      echo "::error file=website/build.sh::screenshot ${name} is shown on the website but missing from the latest boot test"
      missing=1
    fi
  done
  (( missing == 0 )) || exit 1
fi
[[ -n "${shots}" ]] && shots+=" shots-info" || shots="no-shots"

# A command in a code block starts at the left edge: indenting the HTML
# inside <pre> shows as spaces before the command (only the continuation of
# a line ending in a backslash may be indented)
indent_errors=0
for page in "${all_pages[@]}"; do
  if ! perl -0ne '
      my $bad = 0;
      while (/<pre[^>]*>(.*?)<\/pre>/gs) {
        my @lines = split /\n/, $1, -1;
        for my $i (1 .. $#lines) {
          next unless $lines[$i] =~ /^[ \t]/;
          next if $lines[$i - 1] =~ /\\\s*$/;
          print STDERR "  $lines[$i]\n";
          $bad = 1;
        }
      }
      exit $bad;' "${src}/${page}"; then
    echo "::error::${page}: a line of a code block starts with spaces (HTML indentation inside <pre>)"
    indent_errors=1
  fi
done
(( indent_errors == 0 )) || exit 1

# English, French, Italian and Dutch text uses the typographic apostrophe
# (l’écran), like the apps (tests/check-translations.py). Commands keep the
# straight one
apostrophe_errors=0
for page in "${all_pages[@]}"; do
  [[ "${page}" =~ ^(de|es|pl|pt-br)/ ]] && continue
  if ! perl -CSD -0ne '
      s/<(pre|code|script)\b.*?<\/\1>//gs;
      my $bad = 0;
      while (/(.{0,30}\p{L}\x27(?:<[^>]*>)*[\p{L}\d].{0,30})/g) { print STDERR "  $1\n"; $bad = 1 }
      exit $bad;' "${src}/${page}"; then
    echo "::error::${page}: straight apostrophe in the text (use ’ in website/i18n/ or website/guide/)"
    apostrophe_errors=1
  fi
done
(( apostrophe_errors == 0 )) || exit 1

for page in "${all_pages[@]}"; do
  mkdir -p "$(dirname "${out}/${page}")"
  if [[ -n "${ISO_BASE_URL:-}" ]]; then
    sed -e "s|@ISO_NVIDIA_URL@|${ISO_BASE_URL%/}/${iso_nvidia_name}|g" \
        -e "s|@ISO_URL@|${ISO_BASE_URL%/}/${iso_name}|g" \
      "${src}/${page}" > "${out}/${page}"
    # The size of the ISOs online, in GB with one decimal (a decimal comma
    # in every language but English). The size written in the page stays if
    # it cannot be read
    for kind in main nvidia; do
      size="${iso_sizes[${kind}]:-}"
      [[ -n "${size}" ]] || continue
      [[ -f "${root}/website/i18n/${page%%/*}.po" ]] && size="${size/./,}"
      sed -i "s|<span data-iso-size=\"${kind}\">[^<]*</span>|<span data-iso-size=\"${kind}\">${size}</span>|" "${out}/${page}"
    done
  else
    sed -e 's|<!-- checksum -->.*<!-- /checksum -->||' \
        -e "s|@ISO_NVIDIA_URL@|${runs}|g" -e "s|@ISO_URL@|${runs}|g" \
      "${src}/${page}" > "${out}/${page}"
  fi
  # The version in the home pages' structured data (render.py): the stable
  # image's, as people see it, or none without the screenshots
  if [[ -n "${SHOTS_VERSION:-}" ]]; then
    sed -i "s|\"@VERSION@\"|\"F${SHOTS_VERSION}\"|" "${out}/${page}"
  else
    sed -i 's|"softwareVersion":"@VERSION@",||' "${out}/${page}"
  fi
  # ... and its picture, which only comes with the screenshots
  if [[ "${shots}" == no-shots ]]; then
    sed -i -E 's|"screenshot":"[^"]*",||' "${out}/${page}"
  fi
  SHOTS="${shots}" perl -0pi -e '
    my %have = map { $_ => 1 } split " ", $ENV{SHOTS};
    s{^[ \t]*<!-- (?:shot:([\w-]+)|(shots-info|no-shots)) -->.*?<!-- /(?:shot|shots-info|no-shots) -->\n}
     {$have{$1 // $2} ? $& : ""}gmse;
    s{<!-- /?(shot(:[\w-]+)?|shots-info|no-shots) -->}{}g;' "${out}/${page}"
  sed -i -e "s|@SHOTS_DATE@|${SHOTS_DATE:-}|g" -e "s|@SHOTS_COMMIT@|${SHOTS_COMMIT:-}|g" \
    -e "s|@SHOTS_RUN@|${SHOTS_RUN:-}|g" "${out}/${page}"
  # The screenshots keep their names from one build to the next: the version
  # in their address makes browsers and link previews load the new ones
  shots_v="${SHOTS_VERSION:-${SHOTS_COMMIT:-}}"
  if [[ -n "${shots_v}" ]]; then
    sed -i -E "s#(img/(screenshots|guide)/[a-z0-9-]+\.webp)#\1?v=${shots_v}#g" "${out}/${page}"
  fi
  # The guide's images get their size, so the text does not move as they load
  # (other attributes may come before src: the home's main picture)
  for image in ${guide_images:-}; do
    grep -q "img/guide/${image}\.webp" "${out}/${page}" || continue
    size="$(identify -format 'width="%w" height="%h"' "${out}/img/guide/${image}.webp")"
    sed -i -E "s#(<img( [a-z-]+=\"[^\"]*\")* src=\"[./]*img/guide/${image}\.webp[^\"]*\")#\1 ${size}#g" "${out}/${page}"
  done
  # The home page's windows have a size that changes with the apps
  while read -r window; do
    file="${out}/img/screenshots/${window}.webp"
    [[ -f "${file}" ]] || continue
    size="$(identify -format 'width="%w" height="%h"' "${file}")"
    sed -i -E "s#(src=\"[./]*img/screenshots/${window}\.webp[^\"]*\") width=\"[0-9]+\" height=\"[0-9]+\"#\1 ${size}#g" "${out}/${page}"
  done < <(grep -oE 'src="[./]*img/screenshots/[a-z0-9-]+-(win|pop)\.webp' "${out}/${page}" | sed -E 's#.*/|\.webp##g')
  # Each of these pictures comes in AVIF too (crop.sh): offered first, the
  # browsers that read it take it, the others the WebP. A window gets the
  # class win (style.css)
  WINDOWS="${guide_windows}" perl -0pi -e '
    my %window = map { $_ => 1 } split " ", $ENV{WINDOWS};
    s{<img\b[^>]*>}{
      my $img = $&;
      if ($img =~ m{\ssrc="[^"]*img/guide/([a-z0-9-]+)\.webp} && $window{$1}) {
        $img =~ s{\sclass="}{ class="win } or $img =~ s{^<img}{<img class="win"};
      }
      if ($img =~ m{\ssrc="([^"]*img/(?:guide|screenshots)/[a-z0-9-]+\.webp[^"]*)"}) {
        my $src = $1;
        my $set = $img =~ m{\ssrcset="([^"]*)"} ? $1 : $src;
        (my $avif = $set) =~ s{\.webp\b}{.avif}g;
        my $sizes = $img =~ m{(\ssizes="[^"]*")} ? $1 : "";
        qq{<picture><source type="image/avif" srcset="$avif"$sizes>$img</picture>};
      } else { $img }
    }ge;' "${out}/${page}"
done
# The structured data of the home pages, once filled in: valid JSON, with
# nothing left to fill
python3 -I -c '
import json, re, sys
for path in sys.argv[1:]:
    with open(path, encoding="utf-8") as page:
        blocks = re.findall(r"<script type=\"application/ld\+json\">(.*?)</script>", page.read(), re.S)
    for block in blocks:
        try:
            json.loads(block)
        except ValueError as error:
            sys.exit(f"::error file=website/render.py::{path}: structured data is not valid JSON: {error}")
        if re.search(r"@[A-Z_]+@", block):
            sys.exit(f"::error file=website/build.sh::{path}: structured data with a value left to fill in")
' "${all_pages[@]/#/${out}/}"
cp "${root}/website/style.css" "${root}/website/site.js" "${root}/website/sw.js" "${out}/"
# A page never shows with the style or the script of the build before, which
# browsers keep for ten minutes: their address changes with them
for file in style.css site.js; do
  sum="$(sha256sum "${out}/${file}" | cut -c 1-8)"
  sed -i -E "s#((href|src)=\"[./]*${file//./\\.})\"#\1?v=${sum}\"#" "${all_pages[@]/#/${out}/}" "${src}/404.html"
done
# The page for an address that has none: one for the whole site, kept out of
# the sitemap
cp "${src}/404.html" "${out}/404.html"
cp "${root}/branding/logo/sterenn-logo.svg" "${out}/img/sterenn-logo.svg"
cp "${root}/branding/logo/sterenn-favicon.svg" "${out}/img/sterenn-favicon.svg"
cp "${root}/branding/logo/sterenn-os-name-dark.svg" "${out}/img/sterenn-os-name.svg"
# The Apps page shows each app with its own icon, as in the list of apps
mkdir -p "${out}/img/apps"
for icon in sterenn-welcome sterenn-parental-controls sterenn-tools sterenn-update sterenn-downloads; do
  cp "${root}/system_files/usr/share/icons/hicolor/scalable/apps/${icon}.svg" "${out}/img/apps/"
done

# The home page's tiles show the wallpapers that come with the system, at
# the widths style.css asks for
mkdir -p "${out}/img/wallpapers"
while read -r name width; do
  wallpaper_file="${root}/system_files/usr/share/backgrounds/sterenn/sterenn-${name}.jpg"
  if [[ ! -f "${wallpaper_file}" ]]; then
    echo "::error file=website/style.css::wallpaper ${name} is not in system_files/usr/share/backgrounds/sterenn"
    exit 1
  fi
  WEBP_QUALITY=82 webp "${wallpaper_file}" -resize "${width}x" "${out}/img/wallpapers/${name}-${width}.webp"
done < <(grep -oE 'img/wallpapers/[a-z0-9-]+-[0-9]+\.webp' "${root}/website/style.css" \
  | sed -E 's#img/wallpapers/(.*)-([0-9]+)\.webp#\1 \2#' | sort -u)

# The tab icon in PNG, for what reads no SVG (Google Search among them)
convert "${root}/branding/logo/sterenn-logo.png" -resize 192x192 -strip "${out}/img/sterenn-favicon.png"

# The site's icon on a phone's home screen: the logo on the top bar's blue
convert "${root}/branding/logo/sterenn-logo.png" -resize 124x124 -background '#0d1733' \
  -gravity center -extent 180x180 -alpha remove -alpha off -strip "${out}/img/apple-touch-icon.png"

# The site's own font (Inter, SIL Open Font License)
cp -r "${root}/website/fonts" "${out}/"

# Link preview image (og:image): the logo on the night sky of the logo's
# scene (its left part, without the disc) and, when the screenshots are
# there, the Parental controls window alone beside it, readable in a preview
wallpaper="${root}/branding/wallpaper/sterenn-logo-scene.jpg"
og_logo=( -gravity center -geometry +0+0 )
og_shot=()
if [[ -f "${out}/img/screenshots/parental-controls-child-win.webp" ]]; then
  og_logo=( -gravity west -geometry +64+0 )
  og_shot=( '(' "${out}/img/screenshots/parental-controls-child-win.webp" -resize x520 ')'
            -gravity east -geometry +56+0 -composite )
fi
convert "${wallpaper}" -crop 2200x1155+0+900 +repage -resize 1200x630^ -gravity center -extent 1200x630 \
  -fill '#050a1a' -colorize 35% \
  '(' "${root}/website/og-logo.png" -resize 440x ')' "${og_logo[@]}" -composite \
  "${og_shot[@]}" -strip -quality 85 "${out}/img/og.jpg"

# Every image a page links to must be in the site: screenshots, logo,
# wallpaper (src, srcset, href and og:image addresses)
broken=0
for page in "${all_pages[@]}"; do
  dir="$(dirname "${out}/${page}")"
  while read -r ref; do
    ref="${ref%%\?*}"
    if [[ ! -f "${dir}/${ref}" ]]; then
      echo "::error::${page}: image ${ref} is not in the site"
      broken=1
    fi
  done < <(grep -oE '(src|srcset|href|content)="[^"]+"' "${out}/${page}" \
    | sed -E 's/^[a-z]+="//; s/"$//' | tr ',' '\n' | awk '{ print $1 }' \
    | grep -E '\.(webp|png|jpe?g|svg|gif)(\?|$)' | grep -vE '^(https?:)?//' || true)
  # Absolute addresses of this site (og:image) are checked too
  while read -r ref; do
    ref="${ref%%\?*}"
    [[ -f "${out}/${ref#https://sterenn-os.org/}" ]] && continue
    echo "::error::${page}: image ${ref} is not in the site"
    broken=1
  done < <(grep -oE 'https://sterenn-os\.org/[^" ]+\.(webp|png|jpe?g|svg|gif)' "${out}/${page}" || true)
done
(( broken == 0 )) || exit 1

# sitemap.xml: every page at its canonical address and the time it last
# changed (website/sitemap.py), named in robots.txt
python3 -I "${root}/website/sitemap.py" "${out}" "${all_pages[@]}"
site="$(grep -m 1 -oE '<link rel="canonical" href="[^"]+"' "${out}/index.html" | cut -d '"' -f 4)"
printf 'User-agent: *\nAllow: /\n\nSitemap: %ssitemap.xml\n' "${site}" > "${out}/robots.txt"

# security.txt (RFC 9116): where to report a vulnerability, as SECURITY.md
# says. It expires. Each stable promotion deploys a new one.
mkdir -p "${out}/.well-known"
cat > "${out}/.well-known/security.txt" <<EOF
Contact: https://github.com/sterenn-os/sterenn/security/advisories/new
Expires: $(date -u -d '+180 days' +%Y-%m-%dT00:00:00Z)
Preferred-Languages: en, fr
Canonical: ${site}.well-known/security.txt
Policy: https://github.com/sterenn-os/sterenn/blob/main/SECURITY.md
EOF

# Newer versions of the Downloads extension and the theme for Firefox and
# the browsers based on it, which ask this site once a day
# (website/extensions.py)
python3 -I "${root}/website/extensions.py" \
  "${root}/system_files/usr/share/sterenn/firefox/sterenn-downloads.xpi" \
  "${root}/system_files/usr/share/sterenn/firefox/sterenn-theme.xpi" "${out}/extensions" "${site}"

# Stop GitHub Pages from running Jekyll on the files
touch "${out}/.nojekyll"
