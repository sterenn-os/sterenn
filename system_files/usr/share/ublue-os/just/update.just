# vim: set ft=make :
# From projectbluefin/common, changed (build_files/copied-files.txt)

alias upgrade := update

# Update the system, apps and Homebrew packages now
[group('System')]
update:
    #!/usr/bin/bash
    for service in uupd.service uupd-manual.service; do
        # (a service that ends by itself is "activating" while it works)
        if [[ "$(systemctl is-active "${service}")" == activ* ]]; then
            echo "An update is already under way: \`journalctl -fexu ${service}\` shows it."
            exit 1
        fi
    done
    # One part that fails does not keep the others from their updates
    status=0
    if rpm-ostree status --booted 2>/dev/null | grep -q "Layered packages:"; then
        echo "Packages were added to the system image, which is not updated then."
        echo "Remove them with \`rpm-ostree reset\` and try again."
        status=1
    else
        echo "Starting OS image update (this may take a while as layers download)..."
        sudo /usr/libexec/sterenn-bootc upgrade || status=$?
    fi
    # Updates system Flatpaks
    if flatpak remotes | grep -q system; then
        flatpak update -y || status=$?
    fi
    # Update user Flatpaks
    if flatpak remotes | grep -q user; then
        flatpak update --user -y || status=$?
    fi
    # Guard Brew if the user does not own brew/doesn't exist
    if [[ -O /home/linuxbrew/.linuxbrew/bin/brew ]]; then
        # Upgrade will run brew update if needed
        /home/linuxbrew/.linuxbrew/bin/brew upgrade || status=$?
    fi
    exit "${status}"
