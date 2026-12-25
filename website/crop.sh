# shellcheck shell=bash
# Finds and cuts the parts of a boot test screenshot (1920 x 1080, the
# panel at the top, the dock at the bottom) that the website shows. Sourced
# by website/build.sh. Needs ImageMagick and avifenc (libavif).

# Prints the window's box (WxH+X+Y) in the screenshot: the pixels of either
# border color (light blue when the window is active, light gray when it is
# not: a window the boot test opens is not always the active one), kept only
# where they form lines at least 200 px long. The top bar, 40 px, is left
# out: add 40 to Y.
window_box() {
  convert "$1" -crop 1920x960+0+40 +repage \
    \( -clone 0 \
      \( -clone 0 -channel B -separate +channel -threshold 88% \) \
      \( -clone 0 -channel R -separate +channel -threshold 27% \) \
      \( -clone 0 -channel R -separate +channel -negate -threshold 33% \) \
      \( -clone 0 -channel G -separate +channel -threshold 47% \) \
      -delete 0 -evaluate-sequence min \) \
    \( -clone 0 \
      \( -clone 0 -channel R -separate +channel -threshold 60% \) \
      \( -clone 0 -channel R -separate +channel -negate -threshold 28% \) \
      \( -clone 0 -channel G -separate +channel -threshold 62% \) \
      \( -clone 0 -channel G -separate +channel -negate -threshold 27% \) \
      \( -clone 0 -channel B -separate +channel -threshold 64% \) \
      \( -clone 0 -channel B -separate +channel -negate -threshold 25% \) \
      -delete 0 -evaluate-sequence min \) \
    -delete 0 -evaluate-sequence max \
    \( -clone 0 -morphology Open rectangle:1x200 \) \
    \( -clone 0 -morphology Open rectangle:200x1 \) \
    -delete 0 -evaluate-sequence max -format '%@' info:
}

# Prints the box of what a menu, a notification or a dialog adds to the
# desktop: what differs from the desktop screenshot, in pieces of at least
# 1500 px. The clock in the panel, the top rows (where a stale line of the
# dock may show) and the dock are left out, as is the pointer (too small).
part_box() {
  convert "$1" "$2" -compose difference -composite -colorspace Gray -threshold 3% \
    -fill black -draw 'rectangle 0,0 1919,12' -draw 'rectangle 640,0 1280,46' \
    -draw 'rectangle 0,990 1919,1079' -morphology Close square:6 \
    -define connected-components:verbose=true -connected-components 8 null: 2>/dev/null \
    | awk '$NF ~ /graya?\(255/ && $4 + 0 >= 1500 {
        split($2, g, /[x+]/); x0 = g[3]; y0 = g[4]; x1 = x0 + g[1]; y1 = y0 + g[2]
        if (!n++ || x0 < X0) X0 = x0
        if (n == 1 || y0 < Y0) Y0 = y0
        if (x1 > X1) X1 = x1
        if (y1 > Y1) Y1 = y1
      }
      END { if (n) printf "%dx%d+%d+%d\n", X1 - X0, Y1 - Y0, X0, Y0 }'
}

# Box (WxH+X+Y) of the time left popup, which opens centered under the panel's
# only red spot: its 1 px border included
time_left_box() {
  local applet x left box
  applet="$(convert "$1" -crop 960x26+480+12 +repage \
    -fx 'r > 0.66 && g > 0.35 && b < r - 0.35 ? 1 : 0' -format '%@' info: 2>/dev/null)"
  [[ "${applet}" =~ ^([0-9]+)x[0-9]+\+([0-9]+)\+[0-9]+$ ]] || return 1
  (( BASH_REMATCH[1] >= 10 && BASH_REMATCH[1] < 200 )) || return 1
  x=$(( 480 + BASH_REMATCH[2] + BASH_REMATCH[1] / 2 ))
  left=$(( x - 300 ))
  (( left < 0 )) && left=0
  box="$(convert "$1" -crop "600x760+${left}+46" +repage -channel B -separate +channel -negate \
    -threshold 55% -morphology Open rectangle:5x5 -format '%@' info: 2>/dev/null)"
  # (a window further down is not the popup)
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  (( BASH_REMATCH[1] >= 200 && BASH_REMATCH[2] >= 120 && BASH_REMATCH[4] <= 16 )) || return 1
  # That is its inside, give or take a pixel or two: its border is lighter
  # (red channel) than the desktop and than the inside, in long lines
  local m=4 bx by bw bh
  bx=$(( left + BASH_REMATCH[3] - m )) by=$(( 46 + BASH_REMATCH[4] - m ))
  bw=$(( BASH_REMATCH[1] + 2 * m )) bh=$(( BASH_REMATCH[2] + 2 * m ))
  (( by < 46 )) && by=46
  box="$(convert "$1" -crop "${bw}x${bh}+${bx}+${by}" +repage -channel R -separate +channel -threshold 14% \
    \( -clone 0 -morphology Open rectangle:1x100 \) \( -clone 0 -morphology Open rectangle:100x1 \) \
    -delete 0 -evaluate-sequence max -format '%@' info: 2>/dev/null)"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  (( BASH_REMATCH[1] >= bw - 2 * m && BASH_REMATCH[2] >= bh - 2 * m )) || return 1
  echo "${BASH_REMATCH[1]}x${BASH_REMATCH[2]}+$(( bx + BASH_REMATCH[3] ))+$(( by + BASH_REMATCH[4] ))"
}

# Usage: webp <convert arguments...> <out.webp>
#   The picture in WebP and, beside it, in AVIF (out.avif): smaller, and
#   sharper on colored text. The pages offer both, the browser takes the
#   AVIF when it reads it. WEBP_QUALITY: the WebP's.
webp() {
  local out="${*: -1}" png status=0
  png="$(mktemp --suffix=.png)"
  # (the PNG in between only has to be quick to write)
  convert "${@:1:$#-1}" -strip -define png:compression-level=1 "${png}" \
    && convert "${png}" -quality "${WEBP_QUALITY:-88}" -define webp:method=6 "${out}" \
    && avifenc --jobs 1 --speed 7 -q 60 "${png}" "${out%.webp}.avif" > /dev/null \
    || status=1
  rm -f "${png}"
  return "${status}"
}

# Usage: webp_window <convert arguments...> <out.webp>
#   A window cut along its border (window_box), as webp() writes it, with
#   the desktop outside its round corners made transparent: the page shows
#   there, and the border stays whole at any size. The 3 px light blue
#   outline of the active window rounds its corners 15 px out. Another
#   window's own border, 12 px. CORNER_RADIUS: another radius (a popup's).
#   The pixels on the curve take the border's color: the desktop blended
#   into them would darken it.
webp_window() {
  local out="${*: -1}" png mask w h border active status=0
  png="$(mktemp --suffix=.png)"
  mask="$(mktemp --suffix=.png)"
  if convert "${@:1:$#-1}" -define png:compression-level=1 "${png}" \
      && read -r w h border active < <(convert "${png}" \
        -format '%w %h %[pixel:p{w/2,0}] %[fx:p{w/2,0}.b > 0.88]\n' info:); then
    local r=12
    (( active )) && r=15
    r="${CORNER_RADIUS:-${r}}"
    # Drawn four times larger, then scaled down: a smooth curve
    convert -size "$(( 4 * w ))x$(( 4 * h ))" xc:black -fill white \
      -draw "roundrectangle -0.5,-0.5 $(( 4 * w - 1 )).5,$(( 4 * h - 1 )).5 $(( 4 * r )),$(( 4 * r ))" \
      -scale "${w}x${h}!" "${mask}" \
      && webp \( -size "${w}x${h}" "xc:${border}" \) "${png}" \( "${mask}" -threshold 99% \) -composite \
        "${mask}" -alpha off -compose CopyOpacity -composite "${out}" \
      || status=1
  else
    status=1
  fi
  rm -f "${png}" "${mask}"
  return "${status}"
}

# Usage: cut_window <screenshot> <out.webp>
#   The app window along its border, round corners included (webp_window).
#   Its empty bottom is left out: the window ends 40 px below the last line
#   of text, and its own bottom edge (border and round corners) is blended
#   in there. Whole when less than 100 px would go: a row of buttons, dark
#   on blue, can be there.
cut_window() {
  local box w h x y
  box="$(window_box "$1")"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x="${BASH_REMATCH[3]}" y=$(( BASH_REMATCH[4] + 40 ))
  (( w >= 300 && h >= 200 )) || return 1
  local window="${TMPDIR:-/tmp}/cut-window-$$.png" last keep edge=24
  convert "$1" -crop "${w}x${h}+${x}+${y}" +repage "${window}"
  # The last row with text: bright pixels, away from the side borders. A
  # row's value is the first in its brackets (ImageMagick 7 writes one for a
  # gray image, ImageMagick 6 three)
  last="$(convert "${window}" -crop "$(( w - 16 ))x$(( h - 8 ))+8+0" +repage -colorspace Gray \
    -threshold 72% -scale "1x$(( h - 8 ))!" -depth 16 txt:- \
    | awk -F'[,:() ]+' 'NR > 1 && $3 + 0 > 260 { last = $2 } END { print last + 0 }')"
  # No text under the title bar: the window would be cut to a strip
  (( last >= 80 )) || { rm -f "${window}"; return 1; }
  keep=$(( last + 40 ))
  local status=0
  if (( h - keep < 100 )); then
    webp_window "${window}" "$2" || status=1
  else
    webp_window "${window}" -crop "${w}x${keep}+0+0" +repage \
      \( "${window}" -crop "${w}x${edge}+0+$(( h - edge ))" +repage \
         \( -size "${w}x${edge}" gradient:black-white \) -alpha off -compose CopyOpacity -composite \) \
      -gravity south -compose over -composite "$2" || status=1
  fi
  rm -f "${window}"
  return "${status}"
}

# Usage: cut_page <screenshot> <out.webp>
#   A page of an app such as Control Center: what it shows, from its title
#   to its last row, without the title bar, the buttons at the bottom of the
#   window, the menu at its side and the empty sides. Smaller than the whole
#   window, it stays readable on the page.
cut_page() {
  local box w h x y text tw th tx ty m=32 menu
  box="$(window_box "$1")"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x=$(( BASH_REMATCH[3] + 8 )) y=$(( BASH_REMATCH[4] + 40 + 44 ))
  w=$(( w - 16 )) h=$(( h - 44 - 80 ))
  (( w >= 300 && h >= 200 )) || return 1
  menu="$(menu_width "$1" "${w}x${h}+${x}+${y}")"
  x=$(( x + menu )) w=$(( w - menu ))
  # The box of its text
  text="$(convert "$1" -crop "${w}x${h}+${x}+${y}" +repage -colorspace Gray -threshold 72% -format '%@' info:)"
  [[ "${text}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  tw="${BASH_REMATCH[1]}" th="${BASH_REMATCH[2]}" tx="${BASH_REMATCH[3]}" ty="${BASH_REMATCH[4]}"
  (( tw >= 200 && th >= 60 )) || return 1
  # Text against the left side: the menu was not found where it ends
  if (( tx < m )); then
    echo "::error file=website/crop.sh::${1##*/}: the page's text starts at its left side (${tx} px)" >&2
    return 1
  fi
  local x0=$(( tx - m )) y0=$(( ty - m )) x1=$(( tx + tw + m )) y1=$(( ty + th + m ))
  (( x0 < 0 )) && x0=0
  (( y0 < 0 )) && y0=0
  (( x1 > w )) && x1="${w}"
  (( y1 > h )) && y1="${h}"
  # A page is about 700 px wide: less is a cut inside it
  if (( x1 - x0 < 600 )); then
    echo "::error file=website/crop.sh::${1##*/}: the page comes out $(( x1 - x0 )) px wide" >&2
    return 1
  fi
  webp "$1" -crop "$(( x1 - x0 ))x$(( y1 - y0 ))+$(( x + x0 ))+$(( y + y0 ))" +repage "$2"
}

# Usage: menu_width <screenshot> <WxH+X+Y>
#   How wide the menu at the left of a page is (Control Center), 0
#   without one: where its edge is, a column at least 150 px from the left
#   and before the middle of the page where the brightness steps on most of
#   the rows read (the middle half). The menu and the page differ by only a
#   few levels of gray, but the step is at the same place on every row. The
#   edges of text and icons never line up from top to bottom.
menu_width() {
  [[ "$2" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || { echo 0; return; }
  local w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x="${BASH_REMATCH[3]}" y="${BASH_REMATCH[4]}"
  convert "$1" -crop "${w}x$(( h / 2 ))+${x}+$(( y + h / 4 ))" +repage -colorspace Gray \
    \( +clone -roll +1+0 \) -compose Difference -composite -threshold 1% \
    -scale "${w}x1!" -depth 16 txt:- \
    | awk -F'[,:() ]+' -v half=$(( w / 2 )) '
        NR > 1 && $1 >= 150 && $1 < half && $3 + 0 > best { best = $3 + 0; at = $1 }
        END { print (best >= 0.6 * 65535) ? at : 0 }'
}
# Usage: cut_part <screenshot> <desktop screenshot> <out.webp>
#   What the screenshot adds to the desktop, with a margin of wallpaper. A
#   menu that opens from the panel keeps the panel above it.
cut_part() {
  local box w h x y m=32
  box="$(part_box "$1" "$2")"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x="${BASH_REMATCH[3]}" y="${BASH_REMATCH[4]}"
  local x0=$(( x - m )) y0=$(( y - m )) x1=$(( x + w + m )) y1=$(( y + h + m ))
  (( y0 < 70 )) && y0=0
  (( x0 < 0 )) && x0=0
  (( x1 > 1920 )) && x1=1920
  (( y1 > 1080 )) && y1=1080
  webp "$1" -crop "$(( x1 - x0 ))x$(( y1 - y0 ))+${x0}+${y0}" +repage "$3"
}

# Usage: cut_bar <screenshot> <panel|dock> <count> <out.webp>
#   The panel or the dock with a numbered circle by each of its parts (under
#   the panel, over the dock), for the list that names them on the page.
#   Fails when it finds another number of parts: the list would not match.
cut_bar() {
  local rows level box w h x y m=6 centers
  # The bar is darker than the wallpaper around it (blue channel): the top
  # of the wallpaper is lighter than its bottom
  if [[ "$2" == panel ]]; then rows="1920x60+0+0" level=47%; else rows="1920x120+0+960" level=58%; fi
  box="$(convert "$1" -crop "${rows}" +repage -channel B -separate +channel -negate -threshold "${level}" \
    -morphology Close rectangle:60x1 -morphology Open rectangle:200x20 -format '%@' info:)"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x="${BASH_REMATCH[3]}" y=$(( BASH_REMATCH[4] + ${rows##*+} ))
  (( w >= 300 && h >= 30 )) || return 1
  # Its parts: the light columns of its middle rows, more than 14 px apart
  # (the words of the clock make one part)
  mapfile -t centers < <(convert "$1" -crop "$(( w - 2 * m ))x$(( h / 2 ))+$(( x + m ))+$(( y + h / 4 ))" +repage \
      -colorspace Gray -threshold 30% -scale "$(( w - 2 * m ))x1!" -threshold 0 -depth 8 txt:- \
    | awk -F'[,:() ]+' -v x0=$(( x + m )) 'NR > 1 && $3 + 0 > 0 {
        if (n && $1 - last > 14) { print x0 + int((start + last) / 2); n = 0 }
        if (!n++) start = $1
        last = $1 }
      END { if (n) print x0 + int((start + last) / 2) }')
  if (( ${#centers[@]} != $3 )); then
    # A pull request's Website check uses stable's screenshots, which do not
    # show the pull request's own change to the dock yet (tests/lint.sh
    # checks the guide against the dock itself). The deployed site is
    # stable's commit with stable's screenshots: they must match.
    if [[ "${GITHUB_EVENT_NAME:-}" == pull_request ]]; then
      echo "::warning file=website/guide/images.txt::stable's $2 has ${#centers[@]} parts, the guide names $3" >&2
    else
      echo "::error file=website/guide/images.txt::the $2 has ${#centers[@]} parts, the guide names $3" >&2
      return 1
    fi
  fi
  # The bar with wallpaper around it, and room for the circles
  local top bottom cy c n=0 circles=()
  if [[ "$2" == panel ]]; then top=0 bottom=$(( y + h + 40 )) cy=$(( y + h + 20 ))
  else top=$(( y - 40 )) bottom=1080 cy=20; fi
  for c in "${centers[@]}"; do
    n=$(( n + 1 )) c=$(( c - x + 16 ))
    # Each number centered on its own ink (trim), not on its line of text
    circles+=('(' -size 29x29 xc:none -fill '#13306f' -stroke '#8db4ff' -strokewidth 1.5 -draw 'circle 14,14 27,14'
      '(' -background none -stroke none -fill '#dce7ff' -font DejaVu-Sans-Bold -pointsize 13 "label:${n}" -trim +repage ')'
      -gravity center -composite ')' -gravity northwest -geometry "+$(( c - 14 ))+$(( cy - 14 ))" -composite)
  done
  webp "$1" -crop "$(( w + 32 ))x$(( bottom - top ))+$(( x - 16 ))+${top}" +repage "${circles[@]}" "$4"
}

# The first of the given files that exists (an unmatched glob stays as is)
first_file() {
  local file
  for file in "$@"; do
    [[ -e "${file}" ]] && { echo "${file}"; return 0; }
  done
  return 0
}

# Usage: cut_guide_image <screenshots dir> <out dir> "<image> <screenshot> <cut>"
#   One image of the guide (a line of website/guide/images.txt), as
#   <out dir>/<image>.webp (and .avif). Prints its name. Nothing when its
#   screenshot is missing.
cut_guide_image() {
  local dir="$1" out="$2" image shot cut file
  read -r image shot cut <<< "$3"
  file="$(first_file "${dir}"/[0-9][0-9]-"${shot}".{png,ppm})"
  [[ -n "${file}" ]] || return 0
  case "${cut}" in
    window) cut_window "${file}" "${out}/${image}.webp" ;;
    page) cut_page "${file}" "${out}/${image}.webp" ;;
    part) cut_part "${file}" "$(first_file "${dir}"/[0-9][0-9]-desktop.{png,ppm})" "${out}/${image}.webp" ;;
    panel:[0-9]* | dock:[0-9]*) cut_bar "${file}" "${cut%%:*}" "${cut#*:}" "${out}/${image}.webp" ;;
    [0-9]*x[0-9]*+[0-9]*+[0-9]*@[0-9]*) webp "${file}" -crop "${cut%@*}" +repage -resize "${cut#*@}x" "${out}/${image}.webp" ;;
    [0-9]*x[0-9]*+[0-9]*+[0-9]*) webp "${file}" -crop "${cut}" +repage "${out}/${image}.webp" ;;
    *) echo "::error file=website/guide/images.txt::${image}: unknown cut ${cut}" >&2; return 1 ;;
  esac || { echo "::error file=website/guide/images.txt::${image}: nothing to cut in ${shot} (${cut})" >&2; return 1; }
  echo "${image}"
}

# Usage: cut_shot <out dir> "<window|popup|whole> <screenshot>"
#   A screenshot whole, as <out dir>/<name>.webp (and .avif), and its app
#   window or the time left popup alone, as <name>-win.webp or <name>-pop.webp
cut_shot() {
  local out="$1" kind="${2%% *}" file="${2#* }" name box
  name="$(basename "${file%.*}")"
  name="${name#[0-9][0-9]-}"
  WEBP_QUALITY=90 webp "${file}" "${out}/${name}.webp" || return 1
  case "${kind}" in
    window)
      box="$(window_box "${file}")"
      if [[ ! "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] \
          || (( BASH_REMATCH[1] < 300 || BASH_REMATCH[2] < 300 )); then
        echo "::error file=website/build.sh::no app window found in screenshot ${name} (box: ${box})" >&2
        return 1
      fi
      webp_window "${file}" -crop "${BASH_REMATCH[1]}x${BASH_REMATCH[2]}+${BASH_REMATCH[3]}+$(( BASH_REMATCH[4] + 40 ))" \
        +repage "${out}/${name}-win.webp"
      ;;
    popup)
      if ! box="$(time_left_box "${file}")"; then
        echo "::error file=website/build.sh::no time left popup found in screenshot ${name}" >&2
        return 1
      fi
      CORNER_RADIUS=16 webp_window "${file}" -crop "${box}" +repage "${out}/${name}-pop.webp"
      ;;
  esac
}

# Usage: <NUL separated last arguments> | each_picture <function> <arguments...>
#   Calls one of the functions above for each picture, one per processor at
#   a time. Fails when one of them did.
each_picture() {
  # shellcheck disable=SC2016 # the inner bash expands them
  xargs -0 -r -n 1 -P "$(nproc)" bash -uo pipefail -c 'source "$1"; shift; "$@"' _ "${BASH_SOURCE[0]}" "$@"
}
