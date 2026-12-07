# ujust recipes that projectbluefin/common removed on 2026-12-06 (#1753),
# when Bluefin moved them to its ChairLift app (GNOME only), and on
# 2026-12-05 (#1797, install-system-flatpaks). Copied as they were at
# projectbluefin/common b7df009: its apps.just, then setup-lima (system.just),
# powerwash (shared.just), toggle-updates (update.just), device-info
# (default.just), and install-system-flatpaks (system.just at 17d6005). build_files/10-system-files.sh renames them like
# the rest of Bluefin's recipes; Sterenn OS's install-* commands in
# 60-custom.just and the Tools app run them. Not copied: install-asus and
# install-opentabletdriver, which 60-custom.just replaces (for every account).

# vim: set ft=make :

# alias for install-jetbrains-toolbox
[group('Apps')]
jetbrains-toolbox:
    @ujust install-jetbrains-toolbox

# Install JetBrains Toolbox | https://www.jetbrains.com/toolbox-app/
[group('Apps')]
install-jetbrains-toolbox:
    #!/usr/bin/env bash
    brew tap ublue-os/tap 2>/dev/null || true
    brew trust ublue-os/tap 2>/dev/null || true
    brew install --cask ublue-os/tap/jetbrains-toolbox-linux

# Install CNCF tools from curated Brewfile
[group('Apps')]
cncf:
    #!/usr/bin/env bash
    brew bundle --file=/usr/share/ublue-os/homebrew/cncf.Brewfile
    [[ -t 0 ]] && ujust --choose || true

# Install Goose and configure the read-only Linux diagnostics MCP server.
[group('Apps')]
install-ai-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    brew bundle --file=/usr/share/ublue-os/homebrew/ai-tools.Brewfile

    CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/goose"
    CONFIG_FILE="${CONFIG_DIR}/config.yaml"
    TEMPLATE="${GOOSE_TEMPLATE:-/usr/share/ublue-os/goose/config.yaml}"
    mkdir -p "${CONFIG_DIR}"

    if [[ -e "${CONFIG_FILE}" ]]; then
        echo "Goose config already exists: ${CONFIG_FILE}"
        echo "Review ${TEMPLATE} and merge its linux-mcp-server extension if needed."
        exit 0
    fi

    install -m0644 "${TEMPLATE}" "${CONFIG_FILE}"
    echo "Goose configured with read-only Linux diagnostics."

# Set up Lima Ubuntu VM (WSL/container machine equivalent)
[group('System')]
setup-lima:
    #!/usr/bin/env bash
    set -euo pipefail

    # 1. KVM preflight — check /dev/kvm access, add user to kvm group if needed, prompt reboot if group was just added
    KVM_PATH="${KVM_PATH:-/dev/kvm}"
    if [ ! -e "${KVM_PATH}" ]; then
        echo "Error: ${KVM_PATH} not found. Enable hardware virtualization in your BIOS/UEFI settings." >&2
        exit 1
    fi

    if [ ! -r "${KVM_PATH}" ] || [ ! -w "${KVM_PATH}" ]; then
        CURRENT_USER="$(id -un)"
        if ! id -nG "${CURRENT_USER}" 2>/dev/null | grep -qw kvm; then
            echo "Adding ${CURRENT_USER} to the kvm group..."
            pkexec bash -c "
                if ! grep -q '^kvm:' /etc/group 2>/dev/null; then
                    grep '^kvm:' /usr/lib/group 2>/dev/null | tee -a /etc/group > /dev/null || true
                fi
                usermod -aG kvm ${CURRENT_USER} 2>/dev/null || true
            "
            if gum confirm "Added to kvm group. A reboot is required for group changes to take effect. Reboot now?"; then
                systemctl reboot
            else
                echo "Please reboot your system and re-run 'ujust setup-lima'."
            fi
            exit 0
        else
            echo "Error: Cannot access ${KVM_PATH} despite membership in the kvm group. Check ${KVM_PATH} permissions." >&2
            exit 1
        fi
    fi

    # 2. brew install lima (pulls qemu automatically as a dependency)
    brew install lima

    # 3. Wire ~/.ssh/config — prepend "Include ~/.lima/*/ssh.config" before any Host or Match blocks; chmod 700 ~/.ssh, chmod 600 ~/.ssh/config
    mkdir -p "${HOME}/.ssh"
    chmod 700 "${HOME}/.ssh"
    SSH_CONFIG="${HOME}/.ssh/config"
    touch "${SSH_CONFIG}"
    chmod 600 "${SSH_CONFIG}"

    if ! grep -qF "Include ~/.lima/*/ssh.config" "${SSH_CONFIG}"; then
        FIRST_MATCH_LINE="$(grep -nE '^[[:space:]]*(Host|Match)[[:space:]]+' "${SSH_CONFIG}" 2>/dev/null | head -n1 | cut -d: -f1 || true)"
        if [ -n "${FIRST_MATCH_LINE}" ]; then
            sed -i "${FIRST_MATCH_LINE}i Include ~/.lima/*/ssh.config\n" "${SSH_CONFIG}"
        else
            TMP_SSH="$(mktemp)"
            printf 'Include ~/.lima/*/ssh.config\n\n' > "${TMP_SSH}"
            cat "${SSH_CONFIG}" >> "${TMP_SSH}"
            cat "${TMP_SSH}" > "${SSH_CONFIG}"
            rm -f "${TMP_SSH}"
        fi
    fi

    # 4. limactl start --name ubuntu --mount-writable --tty=false template:ubuntu-lts
    # Warn user about ~600MB first-run download before starting
    if ! limactl ls -q 2>/dev/null | grep -qx "ubuntu"; then
        echo "Notice: Downloading Ubuntu LTS cloud image (~600MB) for first-run setup..."
        limactl start --name ubuntu --mount-writable --tty=false template:ubuntu-lts
    else
        if ! limactl ls 2>/dev/null | grep -E '^ubuntu[[:space:]]+Running' >/dev/null; then
            limactl start ubuntu
        fi
    fi

    # 5. limactl autostart enable ubuntu (persistent across reboots)
    limactl autostart enable ubuntu

    # 6. Verify SSH is working: limactl shell ubuntu true
    limactl shell ubuntu true

    # 7. Print VSCode connection instructions
    echo ""
    gum style \
        --foreground 2 --border-foreground 2 --border rounded \
        --align center --width 65 --padding "1 2" \
        "Lima Ubuntu environment is ready!"
    echo ""
    echo "To connect from VS Code:"
    echo "  1. Ensure the 'Remote - SSH' extension is installed in VS Code."
    echo "  2. Press Ctrl+Shift+P -> 'Remote-SSH: Connect to Host...' -> 'lima-ubuntu'"
    echo "  3. Open your project folder (\$HOME is mounted writable inside the VM)."
    echo "  4. In projects with devcontainers, VS Code will offer 'Reopen in Container'."

# Factory reset this device (experimental)
[group('System')]
powerwash:
    #!/usr/bin/bash
    FIRST_CONFIRMATION=$(gum choose --header='Warning: This is an experimental feature that will reset this device to its factory state.' "No" "Yes - wipe this machine")
    if [[ "$FIRST_CONFIRMATION" != "Yes - wipe this machine" ]]; then
        echo "Powerwash cancelled."
        exit 0
    fi
    SECOND_CONFIRMATION=$(gum choose --header='Are you sure?' "No" "Yes - wipe this machine")
    if [[ "$SECOND_CONFIRMATION" != "Yes - wipe this machine" ]]; then
        echo "Powerwash cancelled."
        exit 0
    fi
    sudo bootc install reset --experimental

alias auto-update := toggle-updates
# ACTION="prompt" keeps the interactive prompt.
toggle-updates ACTION="prompt":
    #!/usr/bin/bash
    ACTION_VALUE="{{ ACTION }}"
    case "${ACTION_VALUE,,}" in
        enable)
            SELECTED_OPTION="Enable"
            ;;
        disable)
            SELECTED_OPTION="Disable"
            ;;
        cancel)
            exit 0
            ;;
        *)
            CURRENT_STATE="disabled"
            if systemctl is-enabled -q rpm-ostreed-automatic.timer; then
                CURRENT_STATE="enabled"
            elif systemctl is-enabled -q uupd.timer; then
                CURRENT_STATE="enabled"
            fi

            echo "Automatic updates are currently ${CURRENT_STATE}"
            SELECTED_OPTION="$(gum choose --header="Toggle automatic updates?" "Enable" "Disable" "Cancel")"
            [[ "${SELECTED_OPTION}" == "Cancel" || "${SELECTED_OPTION}" == "" ]] && exit 0
            ;;
    esac

    # uupd has a second trigger, uupd-resume.timer, that must follow the main
    # timer. The AC-connect trigger (uupd-on-ac.service) checks uupd.timer itself.
    # Only the main timer is started on enable: uupd-resume.timer is a
    # post-suspend one-shot (OnActiveSec=20min) and must only arm on resume.
    if systemctl cat -- uupd.timer &> /dev/null; then
        TIMERS=(uupd.timer uupd-resume.timer)
    else
        TIMERS=(rpm-ostreed-automatic.timer)
    fi
    if [ "${SELECTED_OPTION}" == "Enable" ] ; then
        sudo systemctl enable "${TIMERS[@]}"
        sudo systemctl start "${TIMERS[0]}"
        echo "Updates have been enabled"
    elif [ "${SELECTED_OPTION}" == "Disable" ] ; then
        sudo systemctl disable --now "${TIMERS[@]}"
        echo "Updates have been disabled"
    fi

# Gather device info to a pastebin
device-info:
    #!/usr/bin/bash
    if ! gum confirm "Submit information to the CentOS pastebin?" ; then
        exit 0
    fi

    cat &> /tmp/deviceinfo-out <<EOF
    --#--# bootc status --verbose:
    $(bootc status --verbose)
    --#--# fpaste --sysinfo --printonly:
    $(fpaste --sysinfo --printonly)
    --#--# flatpak list --columns=application,version,options:
    $(flatpak list --columns=application,version,options)
    EOF

    cat /tmp/deviceinfo-out | fpaste

# Install system flatpaks
[group('System')]
install-system-flatpaks $confirm="1":
    #!/usr/bin/env bash
    if [ "$confirm" != 0 ] ; then
        gum confirm "Install system flatpaks?" || exit 0
    fi
    brew bundle --file="${TARGET_FLATPAK_FILE:-/usr/share/ublue-os/homebrew/system-flatpaks.Brewfile}"
