#!/usr/bin/bash
# Smaller updates (`just chunkah-rechunk`), once nothing else changes the
# image. Directories get the time 0: a package that adds a file under a
# shared directory (/usr/lib/.build-id) would otherwise change that
# directory's entry in most layers. Installed systems (ostree) give the
# directories of /usr that time too, and fontconfig keeps its caches for a
# directory at 0 (any other fixed time makes it write them again). The
# files every build writes again (its version, catalogs and caches made by
# the installs, the list of Homebrew's commands) form one component of their
# own, changed daily, so that a rebuild changes their small layer rather than
# the packages' layers they would share.
set -euox pipefail

python3 -I - <<'PY'
import os

paths = [
    "/usr/lib/os-release",
    "/usr/share/ublue-os/image-info.json",
    "/usr/lib/sysimage/libdnf5",
    "/usr/lib/bootupd/updates",
    "/usr/lib/fontconfig/cache",
    "/etc/sgml",
    "/usr/share/sterenn/homebrew-commands.txt",
]
for path in paths:
    if os.path.lexists(path):
        os.setxattr(path, "user.component", b"sterenn-rebuilt", follow_symlinks=False)
        os.setxattr(path, "user.update-interval", b"daily", follow_symlinks=False)
PY
find /usr /etc -xdev -type d -print0 | xargs -0 touch -h -c -d @0
