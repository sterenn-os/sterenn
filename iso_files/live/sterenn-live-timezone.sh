#!/usr/bin/bash
# Live session only: sets the clock's time zone from the network, with the
# Fedora GeoIP service the installer asks too. The installer then starts on
# the live session's time zone (configure_live_iso.sh). Its own lookup runs
# once at startup and waits 5 seconds: without an answer by then it offers
# America/New_York.
set -euo pipefail

readonly url="https://geoip.fedoraproject.org/city"
readonly tries=120 delay=15

# The network can come late (Wi-Fi chosen in the live session): keep trying
# for half an hour
zone=""
for (( try = 1; try <= tries; try++ )); do
    if reply="$(curl --fail --silent --show-error --max-time 10 "${url}")" \
        && jq -e 'type == "object"' >/dev/null 2>&1 <<<"${reply}"; then
        zone="$(jq -r '.time_zone // empty' <<<"${reply}")"
        break
    fi
    if (( try == 1 )); then
        echo "No answer from ${url} yet: trying again every ${delay} seconds"
    fi
    sleep "${delay}"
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
