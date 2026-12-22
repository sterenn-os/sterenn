#!/usr/bin/bash
# Writes one helper stage's output (DIR/STAGE) to standard output as a tar
# file that depends only on its paths, contents, links and modes: the same
# bytes before it is saved to the Actions cache and after it is restored, so
# that its digest can be attested and checked (.github/actions/helper-stage).
# Times and owners are left out, and group and other write bits, which the
# restore's umask clears.
#
# Usage: stage-tar.sh DIR STAGE
set -euo pipefail
[[ $# == 2 && -d "$1/$2" ]] || { echo "Usage: stage-tar.sh DIR STAGE (DIR/STAGE must exist)" >&2; exit 2; }
exec tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=go-w \
    --hard-dereference --format=gnu -C "$1" -cf - "$2"
