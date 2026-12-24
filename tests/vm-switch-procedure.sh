#!/usr/bin/bash
# Follows the written procedure of the switch on the system of
# vm-switch-install.sh, step by step and with its own commands, typed in the
# account's terminal: before, switch, first sign-in, both ways back, the first
# system's own update, and the end of the trial.
# Usage: tests/vm-switch-procedure.sh <stay|back> <disk dir> <image> <next image> <output dir>
#   FIXED=<file>: vm-switch-image.sh makes that image meanwhile, and the file
#     when it is ready. back switches to it, stay updates to it at the end,
#     or switches to it too with FIXED_FIRST=yes.
#   stay: the developer tools, restarts, the start menu, the end of the trial
#   back: back for good, the first system's own update, and switched again
#   next image: installed as the next update, or the same one for no update
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR
PART="$1"
DISK="$(realpath "$2")"
IMAGE="$3"
NEXT_IMAGE="$4"
# shellcheck disable=SC2034 # read by vm-lib.sh
OUT="$(realpath -m "$5")"
TESTS_DIR="$(cd "$(dirname "$0")" && pwd)"
for lib in vm-lib vm-switch-lib vm-keyring-lib; do
    # shellcheck source=/dev/null
    source "${TESTS_DIR}/${lib}.sh"
done
trap 'results_in_log; cleanup' EXIT

# The job's log can only be read at its end: each step also goes to a commit
# status, as "<steps done>, <problems>: <last step>"
STEPS=0
log() {
    echo "::notice::$*"
    STEPS=$((STEPS + 1))
    [[ -n "${GH_TOKEN:-}" ]] || return 0
    curl -fsS -m 20 -o /dev/null -X POST -H "Authorization: Bearer ${GH_TOKEN}" \
        "https://api.github.com/repos/${GITHUB_REPOSITORY}/statuses/${GITHUB_SHA}" \
        -d "$(jq -n --arg part "procedure-${PART}" --arg what "${STEPS}, ${PROBLEMS} problem(s): $*" \
            '{state: "pending", context: $part, description: $what[0:139]}')" || true
}
# Commands typed in a new terminal of the account, with its output
typed() {
    as_user "${DEMO_USER}" "SUDO_PASSWORD=${DEMO_PASSWORD} python3 -I /var/tmp/vm-terminal.py $(printf '%q ' "$@")" | tee "${WORK}/typed.txt" || true
    ! grep -qE '^NO (END|ANSWER)' "${WORK}/typed.txt" || { log "STUCK: $*"; echo "::error::The terminal got stuck: $*"; exit 1; }
}
# The restart of the procedure, asked by the account
user_reboot() { # label
    local old
    old="$(vm cat /proc/sys/kernel/random/boot_id)"
    log "Restart, asked by the account: $1"
    : > "${OUT}/serial.log"
    as_user "${DEMO_USER}" 'systemctl reboot' || true
    local i
    for i in $(seq 18); do
        sleep 5
        vm true 2>/dev/null || break
        (( i < 18 )) || { check "$1: systemctl reboot, by the account" refused accepted; vm 'systemctl reboot' || true; sleep 15; }
    done
    boot_wait "$1"
    check "$1: restarted" "$([[ "$(vm cat /proc/sys/kernel/random/boot_id)" != "${old}" ]] && echo yes || echo no)" yes
    systems "$1"
}
# The systems as `rpm-ostree status` lists them, one per line from 0
status_list() { as_user "${DEMO_USER}" 'rpm-ostree status' | grep -E '^(●| ) (ostree|ghcr|docker)' ; }
number_of() { status_list | grep -nF "$1" | head -n 1 | cut -d: -f1 | awk '{print $1 - 1}'; }
pinned() { as_user "${DEMO_USER}" 'rpm-ostree status' | awk -v name="$1" '/^(●| ) (ostree|ghcr|docker)/ {on = index($0, name) > 0} on && /Pinned: yes/ {print "yes"; exit}'; }

# Firefox opens, keeps its profile, and gets a screenshot
firefox() { # value label
    as_user "${DEMO_USER}" "python3 -I /var/tmp/vm-web-cookie.py $1 flatpak run org.mozilla.firefox; tail -n 5 /tmp/browser.log" > "${WORK}/firefox.txt" &
    local job=$!
    sleep 45
    screenshot "${SHOTS}/$2-firefox"
    wait "${job}" || true
    as_user "${DEMO_USER}" 'pkill -TERM -f /app/lib/firefox/; sleep 6; flatpak kill org.mozilla.firefox 2>/dev/null; rm -f /tmp/browser.log; true' || true
    sed 's/^/firefox: /' "${WORK}/firefox.txt" >&2
    sed -n 's/^browser sent //p' "${WORK}/firefox.txt"
}
# VS Code's window, on a folder, then with the same folder in its container
# (as "Reopen in Container" does)
vscode() { # project label
    local job where said
    as_user "${DEMO_USER}" 'code --install-extension ms-vscode-remote.remote-containers 2>&1 | tail -n 1
        timeout 60 code --wait --disable-workspace-trust ~/Projects/'"$1"' 2>&1 | tail -n 5' > "${WORK}/code.txt" &
    job=$!
    sleep 50
    screenshot "${SHOTS}/$2"
    said="$(vm "pgrep -u ${DEMO_USER} -c -f 'type=renderer.*(vscode|Code)'" || true)"
    check "4: VS Code's window, $1" "$([[ "${said:-0}" -gt 0 ]] && echo open)" open
    wait "${job}" || true
    as_user "${DEMO_USER}" 'pkill -f visual-studio-code; sleep 3; true' || true
    sed 's/^/code: /' "${WORK}/code.txt"
    where="vscode-remote://dev-container+$(printf '/home/%s/Projects/%s' "${DEMO_USER}" "$1" | od -An -tx1 | tr -d ' \n')/workspaces/$1"
    as_user "${DEMO_USER}" "timeout 150 code --wait --disable-workspace-trust --folder-uri '${where}' 2>&1 | tail -n 5" > "${WORK}/code.txt" &
    job=$!
    sleep 130
    screenshot "${SHOTS}/$2-container"
    check "4: VS Code runs in the container, $1" "$(vm "pgrep -u ${DEMO_USER} -c -f '/home/vscode/.vscode-server'" | sed 's/^[1-9][0-9]*$/yes/' || true)" yes
    wait "${job}" || true
    as_user "${DEMO_USER}" 'pkill -f visual-studio-code; sleep 3; tail -n 30 "$(find ~/.config/Code/logs -name "remoteContainers-*.log" | sort | tail -n 1)" | cut -c1-300' || true
    sed 's/^/code: /' "${WORK}/code.txt"
}
# A development container: says how it went, and its number
devcontainer() { # tool project
    local said
    said="$(as_user "${DEMO_USER}" "devcontainer up --docker-path $1 --workspace-folder ~/Projects/$2 2>/tmp/devcontainer.log | tail -n 1; tail -n 12 /tmp/devcontainer.log >&2" || true)"
    sed 's/^/devcontainer: /' <<<"${said}" | cut -c1-600 >&2
    grep -o '"outcome":"[a-z]*","containerId":"[0-9a-f]*"' <<<"${said}" | tail -n 1 | sed -E 's/.*"outcome":"([a-z]*)","containerId":"([0-9a-f]{12}).*/\1 \2/'
}
# (the container stops with the service that as_user makes)
FIXED_IMAGE=10.0.2.2:5000/sterenn:fixed
fixed_ready() {
    [[ -n "${FIXED:-}" ]] || return 1
    log "Waiting for the image with this branch's changes"
    until [[ -s "${FIXED}" ]]; do sleep 5; done
    [[ "$(cat "${FIXED}")" == made ]] || { echo "::error::The image was not made"; exit 1; }
}
# Firefox's settings from Sterenn OS: what the folder is, and what it reads
settings() {
    vm "cd /var/lib/flatpak/extension/org.mozilla.firefox.systemconfig/x86_64 && if [[ -L stable ]]; then echo link; elif diff -rq stable /usr/share/sterenn/firefox; then echo copy; else echo other; fi"
    as_user "${DEMO_USER}" 'flatpak run --command=cat org.mozilla.firefox /app/etc/firefox/policies/policies.json' | jq -r '"home button \(.policies.ShowHomeButton)"'
}
CHILD_RULES='{"limit":{"enabled":true,"weekdays":120,"weekend":120},"bedtime":{"enabled":false,"start":1230,"end":420},"web_filter":true}'
menu_locked() { vm "grep -q '^GRUB2_PASSWORD=' /boot/grub2/user.cfg 2>/dev/null && echo yes || echo no"; }
made_there() { as_user "${DEMO_USER}" "podman start $1 >/dev/null; podman exec $1 cat /home/vscode/made" | tr -d '\n'; }
terminal() { # label
    echo "::group::Terminal: $1"
    typed 'type brew starship eza zoxide atuin | cat' 'hello' 'echo "$REHEARSAL"' 'distrobox enter Fedora -- cat /etc/fedora-release' 'cat ~/Documents/kept.txt' || true
    echo "::endgroup::"
}

cp "${DISK}"/{vars.fd,id_ed25519,id_ed25519.pub} "${WORK}/"
chmod 600 "${WORK}/id_ed25519"
qemu-img convert -O raw -W -m 8 "${DISK}/disk.qcow2" "${WORK}/disk.raw"
rm -f "${DISK}/disk.qcow2"
export VM_MEMORY=8192 VM_CPUS=4
ssh_credential
vm_start
boot_wait first
tools_in_vm
for tool in vm-terminal.py vm-web-cookie.py; do vm "cat > /var/tmp/${tool}; chmod 644 /var/tmp/${tool}" < "${TESTS_DIR}/${tool}"; done
FIRST="$(booted_image)"
FIRST_NAME="${FIRST##*/}"

log "A computer in use"
gnome_login 10-first || true
apps_in demo
vm 'flatpak info --system org.mozilla.firefox >/dev/null 2>&1 || flatpak install --system -y --noninteractive flathub org.mozilla.firefox 2>&1 | tail -n 2'
save demo one demo-1
as_user demo 'python3 -I /var/tmp/vm-chrome-cookie.py set first-cookie' || check 'Chrome keeps a cookie' no yes
check "first: Firefox, never opened here" "$(firefox first-visit 11-first)" nothing
check "first: Firefox, opened again" "$(firefox first-visit 12-first)" first-visit
as_user demo 'brew install devcontainer starship eza zoxide atuin bash-preexec 2>&1 | tail -n 2
    printf "%s\n" "### bling.sh source start" "test -f /usr/share/ublue-os/bling/bling.sh && source /usr/share/ublue-os/bling/bling.sh" "### bling.sh source end" >> ~/.bashrc
    distrobox create -Y -i quay.io/fedora/fedora:43 -n Fedora | tail -n 2; timeout 800 distrobox enter Fedora -- true 2>&1 | tail -n 1
    mkdir -p ~/Projects/site/.devcontainer
    printf "FROM mcr.microsoft.com/devcontainers/base:alpine\nRUN echo built > /built\n" > ~/Projects/site/.devcontainer/Dockerfile
    echo "{\"name\": \"Site\", \"build\": {\"dockerfile\": \"Dockerfile\"}, \"runArgs\": [\"--userns=keep-id\", \"--security-opt=label=disable\"], \"remoteUser\": \"vscode\", \"postCreateCommand\": \"echo kept > /home/vscode/made\"}" > ~/Projects/site/.devcontainer/devcontainer.json' || true
SITE="$(devcontainer podman site)"
check "first: a development container" "${SITE% *}" success
SITE="${SITE#* }"
check "first: what it made" "$(made_there "${SITE}")" kept
as_user demo 'podman images; podman ps -a' || true
terminal first
[[ "${PART}" == stay ]] || snapshot_state before

if [[ "${PART}" == back || -n "${FIXED_FIRST:-}" ]] && fixed_ready; then
    IMAGE="${FIXED_IMAGE}"
else
    # The image may still be in its own checks
    log "Waiting for ${IMAGE}"
    for _ in $(seq 140); do skopeo inspect --raw "docker://${IMAGE}" >/dev/null 2>&1 && break; sleep 60; done
    skopeo inspect "docker://${IMAGE}" | jq -r '"\(.Digest) \(.Labels["org.opencontainers.image.version"])"'
fi

log "3. The switch"
typed 'rpm-ostree status'
check "3: the running system is the first of the list" "$(status_list | head -n 1 | grep -c '^●')" 1
typed 'sudo ostree admin pin booted' 'rpm-ostree status'
check "3: pinned" "$(pinned "${FIRST_NAME}")" yes
typed "sudo bootc switch ${IMAGE}" | tail -n 15
systems switched
user_reboot sterenn
check "3: the system" "$(booted_image)" "${IMAGE}"
[[ "$(booted_image)" == "${IMAGE}" ]] || exit 1

log "4. The first sign-in"
cosmic_login demo "${DEMO_PASSWORD}" 20 60
check "4: the tour" "$(first_window demo)" "/usr/libexec/sterenn-tour --first-login|"
echo "The copy said: $(import_said demo) ($(import_time demo))"
check "4: the passwords" "$(saved demo one) $(as_user demo 'secret-tool lookup rehearsal secret')" "demo-1 hidden"
check "4: Chrome's cookie" "$(cookie demo)" "['first-cookie']"
as_user demo 'pkill -f sterenn-tour; true' || true
check "4: Firefox's profile" "$(firefox on-sterenn 21-sterenn)" first-visit
SETTINGS="$(settings | tr '\n' '|')" || true
check "4: Firefox's settings" "${SETTINGS}" "copy|home button true|"
check "4: a document" "$(as_user demo 'cat ~/Documents/kept.txt')" kept
terminal sterenn
check "4: Fedora's container" "$(as_user demo 'timeout 300 distrobox enter Fedora -- cat /etc/fedora-release 2>/dev/null' | tail -n 1)" "Fedora release 43 (Forty Three)"
typed 'rpm-ostree status'
check "4: the first system is still pinned" "$(pinned "${FIRST_NAME}")" yes
check "4: the first system's container opens" "$(devcontainer podman site)" "success ${SITE}"
check "4: with what it had" "$(made_there "${SITE}")" kept
log "The developer tools, as Control Center installs them"
as_user demo 'export HOMEBREW_NO_ENV_HINTS=1
    brew install devcontainer docker docker-compose lazydocker dive 2>&1 | tail -n 3
    brew tap ublue-os/tap >/dev/null 2>&1; brew install --cask visual-studio-code-linux 2>&1 | tail -n 3
    if [[ -x /usr/libexec/sterenn-dev-containers ]]; then /usr/libexec/sterenn-dev-containers; fi
    echo "docker settings:"; ls -lZ ~/.docker/config.json; cat ~/.docker/config.json
    echo "VS Code settings:"; ls -lZ ~/.config/Code/User/settings.json; cat ~/.config/Code/User/settings.json' || true
typed 'docker context ls' 'docker ps -a' 'code --version'
check "4: the same container, through docker" "$(devcontainer docker site)" "success ${SITE}"
if [[ "${PART}" == stay ]]; then
    # A project as most are written, without Podman's own options: it opens,
    # and its user can write in the project's folder
    typed 'docker compose version' 'docker buildx version'
    check "4: docker compose" "$(as_user demo 'docker compose version' | grep -c '^Docker Compose version')" 1
    check "4: VS Code's setting" "$(as_user demo 'cat ~/.config/Code/User/settings.json' | jq -r '."dev.containers.dockerPath"')" podman
    # (in a terminal, `devcontainer up` needs --docker-path podman)
    for tool in podman code; do
        as_user demo "mkdir -p ~/Projects/plain-${tool}/.devcontainer; cp ~/Projects/site/.devcontainer/Dockerfile ~/Projects/plain-${tool}/.devcontainer/
            echo '{\"name\": \"Plain\", \"build\": {\"dockerfile\": \"Dockerfile\"}, \"remoteUser\": \"vscode\", \"postCreateCommand\": \"id; ls -lnZ . ; touch written\"}' > ~/Projects/plain-${tool}/.devcontainer/devcontainer.json"
        [[ "${tool}" != code ]] || break
        OTHER="$(devcontainer "${tool}" "plain-${tool}" || true)"
        check "4: a new container, through ${tool}" "${OTHER% *}" success
        check "4: it writes in the project, through ${tool}" "$(as_user demo "find ~/Projects/plain-${tool} -name written | wc -l" || true)" 1
    done
    vscode site 22-sterenn-code
    vscode plain-code 23-sterenn-code-new
    check "4: VS Code's new container writes in the project" "$(as_user demo 'find ~/Projects/plain-code -name written | wc -l' || true)" 1
    if [[ -n "${ONLY_TOOLS:-}" ]]; then finish; exit; fi
fi
save demo two sterenn-2
as_user demo 'python3 -I /var/tmp/vm-chrome-cookie.py set sterenn-cookie' || check 'Chrome keeps a cookie' no yes
as_user demo 'echo made in Sterenn > ~/Documents/sterenn.txt'
log "A child's account with rules, which lock the changes of the start menu"
vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${CHILD_RULES}' | /usr/libexec/sterenn-parental-helper add-child lea Lea" || true
wait_for 60 "grep -q '^GRUB2_PASSWORD=' /boot/grub2/user.cfg" || true
check "4: the start menu's changes ask for a password" "$(menu_locked)" yes
vm_check_crashes sterenn || PROBLEMS=$((PROBLEMS + 1))

if [[ "${PART}" == stay ]]; then
    log "The signature check, and two restarts"
    vm 'systemctl start sterenn-signed-updates.service; journalctl -b -u sterenn-signed-updates.service --no-pager -o cat | tail -n 5'
    vm_reboot signed
    systems signed
    if [[ "${NEXT_IMAGE}" != "${IMAGE}" ]]; then
        vm "unshare --mount sh -c 'mount -o remount,rw /sysroot && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${NEXT_IMAGE}'"
        vm "mkdir -p /run/systemd/system/uupd.service.d && printf '[Service]\nEnvironment=UUPD_CPU_MAX_LOAD_PERCENT=100 UUPD_MEMORY_MAX_PERCENT=100 UUPD_NETWORK_MAX_BYTES=1000000000000\n' > /run/systemd/system/uupd.service.d/50-test.conf && systemctl daemon-reload"
        vm 'timeout 1800 systemctl start uupd.service' || { vm 'journalctl -b -u uupd.service --no-pager -o cat | tail -n 40' || true; }
        vm_reboot updated
        systems updated
    fi
    cosmic_login demo "${DEMO_PASSWORD}" 30 60
    check "again: no window" "$(first_window demo)" none
    check "again: the passwords" "$(saved demo one) $(saved demo two)" "demo-1 sterenn-2"
    check "again: the first system is still pinned" "$(pinned "${FIRST_NAME}")" yes
    sleep 70

    log "5. Back once, from the start menu"
    entries="$(vm 'ls /boot/loader/entries/*.conf | wc -l')"
    vm 'grep -H "^title" /boot/loader/entries/*.conf' || true
    : > "${OUT}/serial.log"
    vm 'systemctl reboot' || true
    sleep 4
    # (a session may take 45 s to stop, and F8 changes nothing in the menu)
    for _ in $(seq 240); do monitor "sendkey f8"; sleep 0.4; done
    screenshot "${SHOTS}/40-start-menu"
    for (( i = 1; i < entries; i++ )); do monitor "sendkey down"; sleep 0.5; done
    screenshot "${SHOTS}/41-start-menu-first"
    monitor "sendkey ret"
    boot_wait back-once
    check "5: the start menu" "$(booted_image)" "${FIRST}"
    vm_reboot no-choice
    check "5: the next start" "$(booted_image)" "${NEXT_IMAGE}"
    cosmic_login demo "${DEMO_PASSWORD}" 42 40

    log "7. The end of the trial"
    typed 'rpm-ostree status'
    number="$(number_of "${FIRST_NAME}")"
    typed "sudo ostree admin pin --unpin ${number}" 'rpm-ostree status'
    check "7: nothing is pinned any more" "$(as_user demo 'rpm-ostree status' | grep -c 'Pinned: yes' || true)" 0
    check "7: the running system" "$(booted_image)" "${NEXT_IMAGE}"
    vm_check_crashes stay || PROBLEMS=$((PROBLEMS + 1))
    finish
    exit
fi

if [[ "${PART}" == later ]]; then
    log "7. The first system again, much later: none is left on the disk"
    # As after a few updates of Sterenn OS: only the versions of Sterenn OS stay
    number="$(number_of "${FIRST_NAME}")"
    typed "sudo ostree admin pin --unpin ${number}" "sudo ostree admin undeploy ${number}" 'rpm-ostree status'
    vm_reboot forgotten
    cosmic_login demo "${DEMO_PASSWORD}" 44 40
    check "7: only Sterenn OS on the disk" "$(status_list | grep -vc sterenn || true) $(status_list | grep -c '^●')" "0 1"
    # The same name as on the PC: the version for developers
    LATER="${LATER_IMAGE:-ghcr.io/ublue-os/bluefin-dx:stable}"
    typed "sudo bootc switch --enforce-container-sigpolicy ${LATER}" | tail -n 25
    systems later
    user_reboot later
    check "7: the system" "$(booted_image)" "${LATER}"
    vm 'grep -E "^(NAME|VERSION|PRETTY)" /etc/os-release; bootc status | head -n 20; systemctl --failed --no-legend --plain; systemctl is-active gdm cosmic-greeter; systemctl is-enabled gdm cosmic-greeter greetd; readlink /etc/systemd/system/display-manager.service; ls /etc/greetd /etc/gdm; id lea' || true
    gnome_login 80-later || true
    check "7: a GNOME session" "$(vm "pgrep -u ${DEMO_USER} -x gnome-shell >/dev/null && echo yes || echo no")" yes
    check "7: the passwords" "$(saved demo one)" demo-1
    echo "Passwords kept on Sterenn OS: $(saved demo two), in $(store_owner demo)"
    check "7: Chrome's cookie" "$(cookie demo)" "['sterenn-cookie']"
    check "7: Firefox's profile" "$(firefox later-visit 81-later)" first-visit
    check "7: both documents" "$(as_user demo 'cat ~/Documents/kept.txt ~/Documents/sterenn.txt' | tr '\n' '|')" "kept|made in Sterenn|"
    typed 'docker context use default' 'docker ps -a' 'command -v docker code devcontainer' 'rpm-ostree status'
    check "7: the development container" "$(devcontainer podman site)" "success ${SITE}"
    check "7: the virtual machine" "$(vm 'virsh -c qemu:///system list --all --name' | grep -c system-vm || true)" 1
    snapshot_state later
    # What stays of Sterenn OS in the system's settings
    vm 'ostree admin config-diff | grep -vE "ssh/ssh_host|machine-id" | sort | head -n 150' || true
    vm 'journalctl -b -p err --no-pager -o short-monotonic | cut -c1-200 | tail -n 40' || true
    typed 'sudo bootc upgrade' | tail -n 5
    finish
    exit
fi

log "5. Back for good"
typed 'rpm-ostree status'
number="$(number_of "${FIRST_NAME}")"
echo "Number read in the list: ${number}"
typed "sudo ostree admin set-default ${number}"
user_reboot back
check "5: the system" "$(booted_image)" "${FIRST}"
echo "The start menu's changes ask for a password on the first system: $(menu_locked)"
vm 'ls -lZ /boot/grub2; findmnt -no OPTIONS /boot; id lea; ls -ln /var/home' || true
gnome_login 50-back || true
check "5: the store" "$(store_owner demo)" oo7-daemon
check "5: the password from before" "$(saved demo one)" demo-1
check "5: Chrome's cookie, set on Sterenn OS" "$(cookie demo)" "['sterenn-cookie']"
vm 'ls -la /var/lib/flatpak/overrides /var/lib/flatpak/extension; flatpak override --show org.mozilla.firefox' || true
check "5: Firefox's profile" "$(firefox back-visit 51-back)" first-visit
check "5: both documents" "$(as_user demo 'cat ~/Documents/kept.txt ~/Documents/sterenn.txt' | tr '\n' '|')" "kept|made in Sterenn|"
terminal back
typed 'docker context use default' 'docker ps -a' 'docker run --rm docker.io/library/alpine:latest echo docker works' 'command -v docker code devcontainer'
check "5: the development container" "$(devcontainer podman site)" "success ${SITE}"
check "5: the virtual machine" "$(vm 'virsh -c qemu:///system list --all --name' | grep -c system-vm || true)" 1
snapshot_state back
for f in accounts.txt etc.txt settings.txt flatpak.txt failed.txt brew.txt containers.txt vms.txt keyring.txt dconf.txt var.txt orphans.txt labels.txt services.txt; do
    state_diff before back "${f}" 80
done

log "5. The first system's own update"
typed 'sudo bootc upgrade' | tail -n 15
systems upgrade
user_reboot upgraded
check "5: still the first system" "$(booted_image)" "${FIRST}"
gnome_login 60-upgraded || true
check "5: updated: the passwords" "$(saved demo one)" demo-1
typed 'rpm-ostree status'

log "Switched again"
number="$(number_of "${IMAGE##*/}")"
echo "Sterenn OS in the list: ${number:-not there any more}"
if [[ -n "${number}" ]]; then
    typed "sudo ostree admin set-default ${number}"
else
    typed "sudo bootc switch ${IMAGE}" | tail -n 5
fi
user_reboot again
check "again: the system" "$(booted_image)" "${IMAGE}"
cosmic_login demo "${DEMO_PASSWORD}" 70 45
check "again: the child's account" "$(vm 'id -un lea')" lea
check "again: every password" "$(saved demo one) $(saved demo two)" "demo-1 sterenn-2"
typed 'rpm-ostree status'
finish
