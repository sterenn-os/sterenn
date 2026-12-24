#!/usr/bin/bash
# A published image plus this branch's changes to system_files, in a registry
# of the runner that its virtual machine can reach (10.0.2.2:5000).
# Usage: tests/vm-switch-image.sh <base image> <file made at the end>
set -euxo pipefail
cd "$(dirname "$0")/.."
BASE="$1"
DONE="$2"
LOCAL=localhost:5000/sterenn
trap 'echo failed > "${DONE}"' ERR
sudo podman run -d --name registry -p 127.0.0.1:5000:5000 docker.io/library/registry:3
for _ in $(seq 30); do curl -fs http://localhost:5000/v2/ && break; sleep 1; done
sudo skopeo copy -q --retry-times 3 --dest-tls-verify=false "docker://${BASE}" "docker://${LOCAL}:base"
sudo podman pull -q --tls-verify=false "${LOCAL}:base"
{
    echo "FROM ${LOCAL}:base"
    git diff --name-only --diff-filter=AM origin/main...HEAD -- system_files \
        | while read -r file; do echo "COPY ${file} /${file#system_files/}"; done
    # The same two commands as the build
    echo "RUN set -ex; $(grep -E '^(mv|ln) .*cosmic-settings-daemon' build_files/20-cosmic.sh | paste -sd';')"
} | tee "${RUNNER_TEMP:-/tmp}/Containerfile"
sudo podman build --pull=never -t "${LOCAL}:fixed" -f "${RUNNER_TEMP:-/tmp}/Containerfile" .
sudo podman push -q --tls-verify=false "${LOCAL}:fixed"
sudo podman rmi -f "${LOCAL}:base" "${LOCAL}:fixed" >/dev/null || true
echo made > "${DONE}"
