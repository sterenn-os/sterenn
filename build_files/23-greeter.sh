#!/usr/bin/bash
# Replaces Fedora's cosmic-greeter (login and lock screens) and its service
# with the ones rebuilt from the same source package, with Sterenn OS's changes
# (see build_files/greeter/build.sh).
set -euox pipefail

installed="$(rpm -q --qf '%{VERSION}-%{RELEASE}\n' cosmic-greeter)"
built="$(cat /ctx/greeter/version)"
if [ "${installed}" != "${built}" ]; then
    echo "cosmic-greeter ${installed} installed, but ${built} was rebuilt" >&2
    exit 1
fi

for program in cosmic-greeter cosmic-greeter-daemon; do
    test -x "/usr/bin/${program}"
    install -m 0755 "/ctx/greeter/${program}" "/usr/bin/${program}"
done

# "Switch user" (/usr/libexec/sterenn-switch-user): the login screens of the
# other consoles (sterenn-login-screen@.service) run greetd with the boot
# console's configuration, so with the same login checks (PAM service,
# parental controls included) and the same user, except that:
# - greetd does not switch to the console by itself (sterenn-login-screen
#   shows it), so that a session ending in the background (a child's, at
#   bedtime) does not take the screen.
# - the login screen only starts while its console is on screen
#   (sterenn-other-login-screen), and otherwise ends that greetd.
# The polkit rules (20-sterenn-switch-user.rules) name the login screen's user.
fedora=/etc/greetd/cosmic-greeter.toml
grep -qx 'command = "cosmic-greeter-start"' "${fedora}"
grep -qx 'user = "cosmic-greeter"' "${fedora}"
if grep -q '^switch' "${fedora}"; then
    echo "${fedora} now sets switch: check the Switch user login screens" >&2
    exit 1
fi
test -x /usr/bin/greetd
install -d /usr/share/sterenn/greetd
sed -e 's|^command = "cosmic-greeter-start"$|command = "/usr/libexec/sterenn-other-login-screen"|' \
    -e '/^\[terminal\]$/a switch = false' \
    "${fedora}" > /usr/share/sterenn/greetd/switch-user.toml
cat /usr/share/sterenn/greetd/switch-user.toml
grep -qx 'switch = false' /usr/share/sterenn/greetd/switch-user.toml
grep -qx 'command = "/usr/libexec/sterenn-other-login-screen"' /usr/share/sterenn/greetd/switch-user.toml

# The login screen's compositor runs /usr/libexec/sterenn-greeter-session in
# place of cosmic-greeter: the login screen, plus in a virtual machine what
# makes its screen follow the window. Both greetd configurations above go
# through this script.
start="$(command -v cosmic-greeter-start)"
cat "${start}"
if [ "$(grep -cE 'cosmic-comp cosmic-greeter([[:space:]]|$)' "${start}")" != 1 ]; then
    echo "${start} no longer starts cosmic-comp with cosmic-greeter on one line: adapt sterenn-greeter-session" >&2
    exit 1
fi
sed -i -E 's#cosmic-comp cosmic-greeter([[:space:]]|$)#cosmic-comp /usr/libexec/sterenn-greeter-session\1#' "${start}"
grep -q 'cosmic-comp /usr/libexec/sterenn-greeter-session' "${start}"
