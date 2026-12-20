#!/usr/bin/bash
# Live session only: sets the clock's time zone from the network, with the
# Fedora GeoIP service the installer asks too. The installer then starts on
# the live session's time zone (configure_live_iso.sh). Its own lookup runs
# once at startup and waits 5 seconds: without an answer by then it offers
# America/New_York. The country goes to /run/sterenn/live-country, for the
# language screen's first guess.
set -euo pipefail

readonly url="https://geoip.fedoraproject.org/city"
readonly tries=120 delay=15
# Every 2 seconds at first, while the language screen waits for the country
readonly quick_tries=10 quick_delay=2
readonly country_file=/run/sterenn/live-country

# The network can come late (Wi-Fi chosen in the live session): keep trying
# for about half an hour
zone=""
for (( try = 1; try <= tries; try++ )); do
    if reply="$(curl --fail --silent --show-error --max-time 10 "${url}")" \
        && jq -e 'type == "object"' >/dev/null 2>&1 <<<"${reply}"; then
        zone="$(jq -r '.time_zone // empty' <<<"${reply}")"
        country="$(jq -r '.country_code // empty' <<<"${reply}")"
        if [[ "${country}" =~ ^[A-Z]{2}$ ]]; then
            install -d -m 0755 "${country_file%/*}"
            printf '%s\n' "${country}" > "${country_file}.new"
            mv "${country_file}.new" "${country_file}"
            echo "Country: ${country}"
        fi
        break
    fi
    if (( try == quick_tries )); then
        echo "No answer from ${url} yet: trying again every ${delay} seconds"
    fi
    if (( try < quick_tries )); then
        sleep "${quick_delay}"
    else
        sleep "${delay}"
    fi
done

if [[ -z "${zone}" ]]; then
    echo "No time zone found: the clock stays on UTC, the installer looks it up itself"
    exit 0
fi
if ! timedatectl list-timezones | grep -qxF -- "${zone}"; then
    echo "Unknown time zone '${zone}': nothing changed"
    exit 0
fi
# Chosen in the meantime in COSMIC Settings: kept
current="$(timedatectl show --property=Timezone --value)"
case "${current}" in
    "" | UTC | Etc/UTC) ;;
    *)
        echo "Time zone already set to ${current}: kept"
        exit 0
        ;;
esac
timedatectl set-timezone "${zone}"
echo "Time zone set to ${zone}"
