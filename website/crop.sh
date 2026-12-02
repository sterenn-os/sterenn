# shellcheck shell=bash
# Finds and cuts the parts of a boot test screenshot (1920 x 1080, the
# panel at the top, the dock at the bottom) that the website shows. Sourced
# by website/build.sh. Needs ImageMagick.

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

# Usage: webp <convert arguments...> <out.webp>
webp() { convert "${@:1:$#-1}" -strip -quality 88 -define webp:method=6 "${@: -1}"; }

# Usage: cut_window <screenshot> <out.webp>
#   The app window along its border. Its empty bottom is left out: the
#   window ends 40 px below the last line of text, and its own bottom edge
#   (border and round corners) is blended in there.
cut_window() {
  local box w h x y
  box="$(window_box "$1")"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x="${BASH_REMATCH[3]}" y=$(( BASH_REMATCH[4] + 40 ))
  (( w >= 300 && h >= 200 )) || return 1
  local window="${TMPDIR:-/tmp}/cut-window-$$.png" last keep edge=24
  convert "$1" -crop "${w}x${h}+${x}+${y}" +repage "${window}"
  # The last row with text: bright pixels, away from the side borders
  last="$(convert "${window}" -crop "$(( w - 16 ))x$(( h - 8 ))+8+0" +repage -colorspace Gray \
    -threshold 72% -scale "1x$(( h - 8 ))!" -depth 16 txt:- \
    | awk -F'[,:() ]+' 'NR > 1 && $4 + 0 > 260 { last = $2 } END { print last + 0 }')"
  keep=$(( last + 40 ))
  local status=0
  if (( keep + edge >= h )); then
    webp "${window}" "$2" || status=1
  else
    webp "${window}" -crop "${w}x${keep}+0+0" +repage \
      \( "${window}" -crop "${w}x${edge}+0+$(( h - edge ))" +repage \
         \( -size "${w}x${edge}" gradient:black-white \) -alpha off -compose CopyOpacity -composite \) \
      -gravity south -compose over -composite "$2" || status=1
  fi
  rm -f "${window}"
  return "${status}"
}

# Usage: cut_page <screenshot> <out.webp>
#   A page of an app such as Sterenn OS Tools: what it shows, from its title
#   to its last row, without the title bar, the buttons at the bottom of the
#   window (Toolbox) and the empty sides. Smaller than the whole window, it
#   stays readable on the page.
cut_page() {
  local box w h x y text tw th tx ty m=32
  box="$(window_box "$1")"
  [[ "${box}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  w="${BASH_REMATCH[1]}" h="${BASH_REMATCH[2]}" x=$(( BASH_REMATCH[3] + 8 )) y=$(( BASH_REMATCH[4] + 40 + 44 ))
  w=$(( w - 16 )) h=$(( h - 44 - 80 ))
  (( w >= 300 && h >= 200 )) || return 1
  # The box of its text
  text="$(convert "$1" -crop "${w}x${h}+${x}+${y}" +repage -colorspace Gray -threshold 72% -format '%@' info:)"
  [[ "${text}" =~ ^([0-9]+)x([0-9]+)\+([0-9]+)\+([0-9]+)$ ]] || return 1
  tw="${BASH_REMATCH[1]}" th="${BASH_REMATCH[2]}" tx="${BASH_REMATCH[3]}" ty="${BASH_REMATCH[4]}"
  (( tw >= 200 && th >= 60 )) || return 1
  local x0=$(( tx - m )) y0=$(( ty - m )) x1=$(( tx + tw + m )) y1=$(( ty + th + m ))
  (( x0 < 0 )) && x0=0
  (( y0 < 0 )) && y0=0
  (( x1 > w )) && x1="${w}"
  (( y1 > h )) && y1="${h}"
  webp "$1" -crop "$(( x1 - x0 ))x$(( y1 - y0 ))+$(( x + x0 ))+$(( y + y0 ))" +repage "$2"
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

# The first of the given files that exists (an unmatched glob stays as is)
first_file() {
  local file
  for file in "$@"; do
    [[ -e "${file}" ]] && { echo "${file}"; return 0; }
  done
  return 0
}

# Usage: cut_guide_images <screenshots dir> <out dir>
#   The guide's images (website/guide/images.txt), as <out dir>/<image>.webp.
#   Prints the name of each one; a screenshot that is missing is skipped.
cut_guide_images() {
  local dir="$1" out="$2" image shot cut file
  mkdir -p "${out}"
  while read -r image shot cut; do
    [[ -z "${image}" || "${image}" == \#* ]] && continue
    file="$(first_file "${dir}"/[0-9][0-9]-"${shot}".{png,ppm})"
    [[ -n "${file}" ]] || continue
    case "${cut}" in
      window) cut_window "${file}" "${out}/${image}.webp" ;;
      page) cut_page "${file}" "${out}/${image}.webp" ;;
      part) cut_part "${file}" "$(first_file "${dir}"/[0-9][0-9]-desktop.{png,ppm})" "${out}/${image}.webp" ;;
      [0-9]*x[0-9]*+[0-9]*+[0-9]*) webp "${file}" -crop "${cut}" +repage "${out}/${image}.webp" ;;
      *) echo "::error file=website/guide/images.txt::${image}: unknown cut ${cut}" >&2; return 1 ;;
    esac || { echo "::error file=website/guide/images.txt::${image}: nothing to cut in ${shot} (${cut})" >&2; return 1; }
    echo "${image}"
  done < "${GUIDE_IMAGES:-$(dirname "${BASH_SOURCE[0]}")/guide/images.txt}"
}
