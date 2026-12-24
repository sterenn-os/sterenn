#!/usr/bin/bash
# Point the docker CLI (from `ujust install-dev-tools` or Homebrew) at the user's rootless
# Podman socket, through a "podman" docker context, so that docker and docker
# compose work without a Docker daemon, and tell it where Homebrew puts its
# plugins (docker compose). An existing docker configuration keeps its context
# and its other settings. `docker context use default` switches back to a real
# Docker daemon.

source /usr/lib/ublue/setup-services/libsetup.sh

set -euxo pipefail

DOCKER_DIR="${HOME}/.docker"
CONFIG="${DOCKER_DIR}/config.json"

# Usage: edit_config <jq arguments>
#   Changes docker's settings. The file keeps its mode, as it may hold the
#   passwords of registries.
edit_config() {
    local file
    if [[ ! -e "${CONFIG}" ]]; then
        mkdir -p "${DOCKER_DIR}"
        echo '{}' > "${CONFIG}"
        chmod 600 "${CONFIG}"
    fi
    file="$(realpath "${CONFIG}")"
    cp --preserve=mode "${file}" "${file}.new"
    jq "$@" "${file}" > "${file}.new"
    mv "${file}.new" "${file}"
}

if version-script-check docker-podman user 1; then
    CONTEXT="podman"
    META_DIR="${DOCKER_DIR}/contexts/meta/$(printf '%s' "${CONTEXT}" | sha256sum | cut -d' ' -f1)"
    SOCKET="unix:///run/user/$(id -u)/podman/podman.sock"
    if [[ ! -e "${CONFIG}" ]] || ! jq -e '.currentContext' "${CONFIG}" >/dev/null; then
        mkdir -p "${META_DIR}"
        jq -n --arg name "${CONTEXT}" --arg host "${SOCKET}" '{
            Name: $name,
            Metadata: {Description: "Rootless Podman (Sterenn OS)"},
            Endpoints: {docker: {Host: $host, SkipTLSVerify: false}}
        }' > "${META_DIR}/meta.json"
        edit_config --arg name "${CONTEXT}" '.currentContext = $name'
    fi
    version-script-commit docker-podman user 1
fi

if version-script-check docker-plugins user 1; then
    edit_config --arg folder /home/linuxbrew/.linuxbrew/lib/docker/cli-plugins \
        '.cliPluginsExtraDirs |= ((. // []) | if index($folder) then . else . + [$folder] end)'
    version-script-commit docker-plugins user 1
fi
