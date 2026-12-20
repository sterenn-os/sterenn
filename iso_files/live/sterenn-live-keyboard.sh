#!/usr/bin/bash
# Live session only: the installer's keyboard, as a kickstart line, from
# the layout chosen on the language screen (systemd-localed). The installer
# reads a live session's layout from GNOME's settings only, so the %pre of
# interactive-defaults.ks hands it over (configure_live_iso.sh). Prints
# nothing when localed has no layout.
set -uo pipefail

status="$(localectl status 2>/dev/null)" || exit 0
field() { sed -n "s/^ *$1: //p" <<<"${status}" | head -n 1; }
layouts="$(field 'X11 Layout')"
variants="$(field 'X11 Variant')"
keymap="$(field 'VC Keymap')"
[[ -n "${layouts}" && "${layouts}" != "n/a" ]] || exit 0

IFS=, read -ra layout_list <<<"${layouts}"
IFS=, read -ra variant_list <<<"${variants}"
xlayouts=""
for i in "${!layout_list[@]}"; do
    entry="${layout_list[$i]}"
    variant="${variant_list[$i]:-}"
    [[ -n "${variant}" ]] && entry="${entry} (${variant})"
    xlayouts="${xlayouts:+${xlayouts},}'${entry}'"
done
line="keyboard --xlayouts=${xlayouts}"
if [[ -n "${keymap}" && "${keymap}" != "n/a" ]]; then
    line="${line} --vckeymap=${keymap}"
fi
echo "${line}"
