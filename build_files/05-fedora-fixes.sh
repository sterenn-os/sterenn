#!/usr/bin/bash
# Fedora's security fixes that the base image does not have yet: base-main
# takes Fedora's updates when it is rebuilt, which can be days later. Run
# first, so that the later steps put their files over the updated packages,
# as they would over a newer base-main. COSMIC is not installed yet
# (20-cosmic.sh installs the pinned version).
# Left as they are: the kernel, which has its own step (06-kernel.sh), and the
# packages that do not come from Fedora (base-main's multimedia codecs,
# Universal Blue's packages): no package changes vendor.
set -euox pipefail

# An update whose dependencies cannot be met that way is skipped
dnf5 -y upgrade --refresh --security --repo=fedora --repo=updates \
    --exclude='kernel*' --setopt=allow_vendor_change=False

# For the build log: the fixes still missing (the kernel's come next, and any
# skipped)
dnf5 -q advisory list --security --repo=fedora --repo=updates || true
