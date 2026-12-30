#!/usr/bin/bash
# Checks that the apps and tools the image installs on request still exist
# on Flathub and Homebrew: the install-* ujust recipes download too much to
# run in the boot test, so an app gone would only show when a person runs one.
#
# Reads the image's files: the first-boot apps, the Brewfiles, and the app
# ids, formulas and casks of the ujust recipes. Then the apps that our programs
# offer. A Flatpak or its runtime at its end of life only warns. What the
# first-boot apps reach must be what tests/app-permissions.txt says.
#
# Usage: tests/check-app-sources.sh <folder with the image's /usr/share>
# Needs: flatpak with the flathub remote (--user), brew.
# No -e: every source is checked, the missing ones are counted
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
share="$1/usr/share"
just_dir="${share}/ublue-os/just"
brewfiles=("${share}"/ublue-os/homebrew/*.Brewfile "${share}"/ublue-os/oem/*/packages.Brewfile)
problems=0
problem() { echo "::error::$*"; problems=$((problems + 1)); }

# Flatpak ids look like org.example.App (3 parts or more). COSMIC's own
# config ids (com.system76.Cosmic*) are settings, not apps.
flatpak_ids() {
    grep -ohE '\b[a-z][a-z0-9_-]*\.[A-Za-z0-9_-]+\.[A-Za-z0-9_.-]*[A-Za-z0-9]\b' \
        | grep -vE '^com\.system76\.Cosmic|\.(desktop|service|json|sh|conf|list|toml|flatpakrepo|filter)$' || true
}
# The apps of the first boot
first_boot() {
    awk '/^\[Flatpak Preinstall / { app = substr($3, 1, length($3) - 1) }
        /^IsRuntime=false/ { print app }' "$1"/usr/share/flatpak/preinstall.d/*.preinstall
}
offered="$(python3 -I "${here}/system/apps_offered.py" --flathub)" \
    || problem "The apps that our programs offer could not be read"
first_boot "$1" > first-boot.txt
grep -hE 'flatpak +(install|info|run|uninstall)|apps=\(|\|flatpak\|' "${just_dir}"/*.just | flatpak_ids > recipes.txt
sed -nE -e 's/^brew "([^"]*)".*/formula \1/p' -e 's/^cask "([^"]*)".*/cask \1/p' \
    "${brewfiles[@]}" 2>/dev/null > brewfiles.txt
# install-dev-tools list: "Label|formula|names" and "Label|cask|names"
grep -hoE '"[^"|]*\|(formula|cask)\|[^"]*"' "${just_dir}/60-custom.just" | tr -d '"' \
    | awk -F'|' '{ n = split($3, names, " "); for (i = 1; i <= n; i++) print $2, names[i] }' > dev-tools.txt
# (a file that has moved, or changed its form, would leave nothing to check)
for list in first-boot:"first boot's list" recipes:"ujust recipes" brewfiles:Brewfiles dev-tools:"development tools"; do
    [[ -s "${list%%:*}.txt" ]] || problem "Nothing is read from the ${list#*:} any more"
done
{
    cat first-boot.txt recipes.txt
    sed -n 's/^flatpak "\([^"]*\)".*/\1/p' "${brewfiles[@]}" 2>/dev/null
    printf '%s\n' "${offered}"
} | sort -u > flatpaks.txt
echo "Flatpak refs to check: $(wc -l < flatpaks.txt)"

flatpak remote-ls --user --all --columns=application flathub | sort -u > flathub.txt
flatpak remote-ls --user --all --app --columns=application flathub | sort -u > apps.txt
[[ -s flathub.txt && -s apps.txt ]] || { echo "::error::Could not list Flathub"; exit 1; }
# What Flathub says of an app or a runtime. Not read is a problem: its end of
# life, or a new right, would go unseen.
record() {
    flatpak remote-info --user flathub "$@" 2>/dev/null \
        || { sleep 10; flatpak remote-info --user flathub "$@"; }
}
# What Flathub says of the end of life of an app or a runtime
end_of_life() {
    grep -iE '^ *end-of-life' <<<"$1" | head -n 2 | xargs
}
: > runtimes.txt
while IFS= read -r ref; do
    if ! grep -qxF "${ref}" flathub.txt; then
        problem "Flathub has no ${ref}"
        continue
    fi
    # Apps only (extensions and runtimes have several branches)
    grep -qxF "${ref}" apps.txt || continue
    info="$(record "app/${ref}/x86_64/stable")" || { problem "Flathub does not describe ${ref}"; continue; }
    ended="$(end_of_life "${info}")"
    # Still installs (with a notice): a warning, the app should be replaced
    [[ -z "${ended}" ]] || echo "::warning::${ref} is end-of-life on Flathub: ${ended}"
    sed -n "s|^ *Runtime: *\\([^ ]*\\).*|\\1 ${ref}|p" <<<"${info}" >> runtimes.txt
done < flatpaks.txt
echo "Runtimes of these apps: $(cut -d ' ' -f 1 runtimes.txt | sort -u | wc -l)"
while IFS= read -r runtime; do
    info="$(record "runtime/${runtime}")" || { problem "Flathub does not describe the runtime ${runtime}"; continue; }
    ended="$(end_of_life "${info}")"
    [[ -z "${ended}" ]] || echo "::warning::The runtime ${runtime} of $(sed -n "s|^${runtime} ||p" runtimes.txt | xargs) is end-of-life on Flathub: ${ended}"
done < <(cut -d ' ' -f 1 runtimes.txt | sort -u)

# What the first-boot apps of this repository reach, from their metadata
: > reached.new
places='(host|host-[a-z]+|home|xdg-config|xdg-data|xdg-data/flatpak(/.*)?)(:[a-z]+)?|[~/].*'
while IFS= read -r app; do
    metadata="$(record --show-metadata "app/${app}/x86_64/stable")" \
        || { problem "Flathub does not say what ${app} reaches"; continue; }
    awk -F= -v app="${app}" '/^\[/ { context = ($0 == "[Context]") }
        context && $1 ~ /^(devices|filesystems|sockets)$/ {
            n = split($2, kinds, ";")
            for (i = 1; i <= n; i++) print app, $1 "=" kinds[i]
        }
        /^org\.freedesktop\.(Flatpak|systemd1)=/ { print app, $0 }' <<<"${metadata}" \
        | grep -E " (devices=all|sockets=(session|system)-bus|filesystems=(${places})|org\..*)$" >> reached.new
done < <(first_boot "${here}/../system_files")
LC_ALL=C sort reached.new > reached.txt
sed -n 's/^\([^#].*\) # .*/\1/p' "${here}/app-permissions.txt" | LC_ALL=C sort > known.txt
echo "What the first-boot apps reach: $(wc -l < reached.txt) lines"
while IFS= read -r line; do
    problem "tests/app-permissions.txt lacks: ${line}"
done < <(LC_ALL=C comm -23 reached.txt known.txt)
while IFS= read -r line; do
    problem "tests/app-permissions.txt has, and Flathub no longer: ${line}"
done < <(LC_ALL=C comm -13 reached.txt known.txt)

# Homebrew: taps first, so their formulas and casks are known
{ echo ublue-os/tap; sed -n 's/^tap "\([^"]*\)".*/\1/p' "${brewfiles[@]}" 2>/dev/null; } | sort -u > taps.txt
sort -u brewfiles.txt dev-tools.txt > brew.txt
echo "Homebrew taps: $(xargs < taps.txt)"
echo "Homebrew formulas and casks to check: $(wc -l < brew.txt)"
while IFS= read -r tap; do
    brew tap "${tap}" 2>&1 | tail -n 3 || problem "Homebrew tap ${tap} could not be added"
done < taps.txt
# A tap's formula or cask is looked up as a file of its git clone: loading
# it would run the tap's code, which Homebrew refuses for untrusted taps
taps_dir="$(brew --repository)/Library/Taps"
in_tap() { # kind owner/tap/name
    local owner="${2%%/*}" rest="${2#*/}"
    local dir="${taps_dir}/${owner}/homebrew-${rest%%/*}" file="${rest#*/}.rb"
    if [[ "$1" == cask ]]; then
        find "${dir}" -path '*/Casks/*' -name "${file}" -print -quit 2>/dev/null | grep -q .
    else
        find "${dir}" -name "${file}" -not -path '*/Casks/*' -print -quit 2>/dev/null | grep -q .
    fi
}
error=""
while read -r kind name; do
    if [[ "${name}" == */*/* ]]; then
        in_tap "${kind}" "${name}" && continue
    else
        # Homebrew's own formulas and casks, else the ublue-os tap (the dev
        # tools list names its casks without the tap)
        error="$(brew info "--${kind}" "${name}" 2>&1 >/dev/null)" && continue
        in_tap "${kind}" "ublue-os/tap/${name}" && continue
    fi
    problem "Homebrew has no ${kind} ${name}${error:+: $(tail -n 1 <<<"${error}")}"
    error=""
done < brew.txt

if (( problems > 0 )); then
    echo "::error::${problems} app or tool sources are gone or changed: update the recipes or lists that name them"
    exit 1
fi
echo "All $(wc -l < flatpaks.txt) Flatpak refs and $(wc -l < brew.txt) Homebrew formulas and casks exist"
