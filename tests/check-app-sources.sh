#!/usr/bin/bash
# Checks that the apps and tools the image installs on request still exist
# on Flathub and Homebrew: the install-* ujust recipes download too much to
# run in the boot test, so an app gone would only show when a person runs one.
#
# Reads the image's files, not this checkout's (most install recipes and
# Brewfiles come from projectbluefin/common and ublue-os/brew): the
# first-boot apps, the Brewfiles, and the app ids, formulas and casks of the
# ujust recipes. A Flatpak or its runtime at its end of life only warns.
#
# Usage: tests/check-app-sources.sh <folder with the image's /usr/share>
# Needs: flatpak with the flathub remote (--user), brew.
# No -e: every source is checked, the missing ones are counted
set -uo pipefail

share="$1/usr/share"
just_dir="${share}/ublue-os/just"
brewfiles=("${share}"/ublue-os/homebrew/*.Brewfile "${share}"/ublue-os/homebrew/*/*.Brewfile)
problems=0
problem() { echo "::error::$*"; problems=$((problems + 1)); }

# Flatpak ids look like org.example.App (3 parts or more). COSMIC's own
# config ids (com.system76.Cosmic*) are settings, not apps.
flatpak_ids() {
    grep -ohE '\b[a-z][a-z0-9_-]*\.[A-Za-z0-9_-]+\.[A-Za-z0-9_.-]*[A-Za-z0-9]\b' \
        | grep -vE '^com\.system76\.Cosmic|\.(desktop|service|json|sh|conf|list|toml|flatpakrepo|filter)$' || true
}
{
    awk '/^\[Flatpak Preinstall / { app = substr($3, 1, length($3) - 1) }
        /^IsRuntime=false/ { print app }' "${share}"/flatpak/preinstall.d/*.preinstall
    sed -n 's/^flatpak "\([^"]*\)".*/\1/p' "${brewfiles[@]}" 2>/dev/null
    grep -hE 'flatpak +(install|info|run|uninstall)|apps=\(|\|flatpak\|' "${just_dir}"/*.just | flatpak_ids
} | sort -u > flatpaks.txt
echo "Flatpak refs to check: $(wc -l < flatpaks.txt)"

flatpak remote-ls --user --all --columns=application flathub | sort -u > flathub.txt
[[ -s flathub.txt ]] || { echo "::error::Could not list Flathub"; exit 1; }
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
    info="$(flatpak remote-info --user flathub "app/${ref}/x86_64/stable" 2>/dev/null)" || continue
    ended="$(end_of_life "${info}")"
    # Still installs (with a notice): a warning, the app should be replaced
    [[ -z "${ended}" ]] || echo "::warning::${ref} is end-of-life on Flathub: ${ended}"
    sed -n "s|^ *Runtime: *\\([^ ]*\\).*|\\1 ${ref}|p" <<<"${info}" >> runtimes.txt
done < flatpaks.txt
echo "Runtimes of these apps: $(cut -d ' ' -f 1 runtimes.txt | sort -u | wc -l)"
while IFS= read -r runtime; do
    info="$(flatpak remote-info --user flathub "runtime/${runtime}" 2>/dev/null)" || continue
    ended="$(end_of_life "${info}")"
    [[ -z "${ended}" ]] || echo "::warning::The runtime ${runtime} of $(sed -n "s|^${runtime} ||p" runtimes.txt | xargs) is end-of-life on Flathub: ${ended}"
done < <(cut -d ' ' -f 1 runtimes.txt | sort -u)

# Homebrew: taps first, so their formulas and casks are known
{ echo ublue-os/tap; sed -n 's/^tap "\([^"]*\)".*/\1/p' "${brewfiles[@]}" 2>/dev/null; } | sort -u > taps.txt
{
    sed -n 's/^brew "\([^"]*\)".*/formula \1/p' "${brewfiles[@]}" 2>/dev/null
    sed -n 's/^cask "\([^"]*\)".*/cask \1/p' "${brewfiles[@]}" 2>/dev/null
    # install-dev-tools list: "Label|formula|names" and "Label|cask|names"
    grep -hoE '"[^"|]*\|(formula|cask)\|[^"]*"' "${just_dir}/60-custom.just" | tr -d '"' \
        | awk -F'|' '{ n = split($3, names, " "); for (i = 1; i <= n; i++) print $2, names[i] }'
} | sort -u > brew.txt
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
    echo "::error::${problems} app or tool sources are gone: update the recipes or lists that name them"
    exit 1
fi
echo "All $(wc -l < flatpaks.txt) Flatpak refs and $(wc -l < brew.txt) Homebrew formulas and casks exist"
