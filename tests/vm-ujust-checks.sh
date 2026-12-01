#!/usr/bin/bash
# Sterenn OS's ujust recipes that change the user's COSMIC settings, run as
# the test user by tests/vm-boot-test.sh (after the desktop tour, so the
# account has a real COSMIC configuration). Prints one "FAIL <reason>" line
# per problem.
#
# On a copy of the account's settings (XDG_CONFIG_HOME, which the recipes
# read): they turn the light theme on and move the settings away, and the
# open session, whose screenshots come next (Switch user, Parental controls,
# shown on the website), would stay light until its next login.
# No -e: every check runs and prints its own FAIL line
set -uo pipefail
cd ~ || { echo "FAIL no home folder"; exit 0; }

copy="$(mktemp -d)" || { echo "FAIL no temporary folder"; exit 0; }
trap 'rm -rf "${copy}"' EXIT
cp -a "${XDG_CONFIG_HOME:-${HOME}/.config}/." "${copy}/" \
    || { echo "FAIL could not copy the settings to ${copy}"; exit 0; }
export XDG_CONFIG_HOME="${copy}"
config="${XDG_CONFIG_HOME}/cosmic"
mode="${config}/com.system76.CosmicTheme.Mode/v1/is_dark"
keyboard="${config}/com.system76.CosmicComp/v1/xkb_config"
# A setting of no COSMIC component, to see what each reset keeps
other="${config}/sterenn-ujust-test/v1/kept"

fail() { echo "FAIL $*"; }
setting() { cat "$1" 2>/dev/null || echo "(none)"; }
run() { # recipe and arguments
    local output
    output="$(ujust "$@" 2>&1)" || fail "ujust $* failed: ${output}"
    echo "ujust $*: ${output}"
}

# toggle-dark-mode: light, dark again, then a forced mode
run toggle-dark-mode
[[ "$(setting "${mode}")" == false ]] \
    || fail "ujust toggle-dark-mode did not turn the light theme on (is_dark: $(setting "${mode}"))"
run toggle-dark-mode
[[ "$(setting "${mode}")" == true ]] \
    || fail "a second ujust toggle-dark-mode did not turn the dark theme back on (is_dark: $(setting "${mode}"))"
run toggle-dark-mode light
[[ "$(setting "${mode}")" == false ]] \
    || fail "ujust toggle-dark-mode light did not turn the light theme on (is_dark: $(setting "${mode}"))"

# reset-cosmic-theme: the appearance goes back to the image defaults (dark),
# other settings stay
install -D -m 0644 /dev/null "${other}"
run reset-cosmic-theme yes
[[ "$(setting "${mode}")" != false ]] \
    || fail "ujust reset-cosmic-theme left the light theme on"
[[ -e "${other}" ]] || fail "ujust reset-cosmic-theme removed other settings"

# reset-cosmic-config: every setting moved to a backup, except the keyboard
# layout (and clock format) set from the installer
keyboard_before="$(setting "${keyboard}")"
run reset-cosmic-config yes
backup="$(compgen -G "${config}.backup-*" | tail -n 1)"
if [[ -z "${backup}" ]]; then
    fail "ujust reset-cosmic-config made no backup"
else
    [[ -e "${backup}/sterenn-ujust-test/v1/kept" ]] \
        || fail "ujust reset-cosmic-config backup ${backup} lacks the settings"
fi
[[ ! -e "${other}" ]] || fail "ujust reset-cosmic-config kept the other settings"
[[ "$(setting "${keyboard}")" == "${keyboard_before}" ]] \
    || fail "ujust reset-cosmic-config did not keep the keyboard layout"
rm -rf "${backup:-/nonexistent}"

# remove-* commands, with nothing installed: each runs, says so and exits
# cleanly without asking anything (no terminal here, so no password prompt
# either). The install-* commands download too much to run here.
for recipe in $(ujust --summary | tr ' ' '\n' | grep '^remove-'); do
    output="$(ujust "${recipe}" </dev/null 2>&1)" \
        || { fail "ujust ${recipe} failed with nothing installed: ${output}"; continue; }
    grep -qiE 'not installed|no .* (are|is) installed|nothing' <<<"${output}" \
        || fail "ujust ${recipe} did not say that nothing is installed: ${output}"
done

# toggle-battery-limit: the virtual machine has no battery, so it says so and
# changes nothing
output="$(ujust toggle-battery-limit status </dev/null 2>&1)" \
    || fail "ujust toggle-battery-limit status failed: ${output}"
grep -q 'No laptop battery found' <<<"${output}" \
    || fail "ujust toggle-battery-limit status did not report the missing battery: ${output}"
