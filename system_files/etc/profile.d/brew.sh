# shellcheck shell=sh
# Replaces ublue-os/brew's brew.sh. Homebrew belongs to the first user
# (brew-setup.service gives /home/linuxbrew to UID 1000), and every account
# runs its programs, unless that user is a child (sterenn-parental-helper
# closes it to the others). brew is only set up when this user can run it: the
# login screen runs through a login shell, and would show "brew: Permission
# denied".
# System programs come first in PATH, so brew cannot replace them (dbus...).
if [ -z "${HOMEBREW_PREFIX:-}" ] && [ -x /home/linuxbrew/.linuxbrew/bin/brew ]; then
  case ":${PATH}:" in
    *:/home/linuxbrew/.linuxbrew/bin:*) ;;
    *)
      eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv 2>/dev/null | grep -Ev '\bPATH=')"
      HOMEBREW_PREFIX="${HOMEBREW_PREFIX:-/home/linuxbrew/.linuxbrew}"
      export PATH="${PATH}:${HOMEBREW_PREFIX}/bin:${HOMEBREW_PREFIX}/sbin"
      ;;
  esac
fi
