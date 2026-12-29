#!/usr/bin/env bash
# From projectbluefin/common, changed (build_files/copied-files.txt)
#
# Which version of each setup hook ran already, for a hook to run once:
#   version-script-check tailscale user 1 || exit 0
#   ... its work ...
#   version-script-commit tailscale user 1
# A hook that fails never gets to the last line, and is tried again the next
# time. After its name: `user`, `privileged` or `system`, then its version.

SETUP_CHECKER_FILE="${SETUP_CHECKER_FILE:-$HOME/.local/share/ublue/setup_versioning.json}"

# version-script-check <name> <type> <version>
# Returns 1 if the hook already ran at this version, and records nothing.
function version-script-check() {
  TARGET_VERSIONING_NAME=$1
  TYPE_OF_SERVICE=$2
  VERSION=$3

  # (not while another one writes the file)
  local lock_file="${SETUP_CHECKER_FILE}.lock"
  mkdir -p "$(dirname "${lock_file}")"
  (
    flock -x 200
    _ensure_versioning_file
    if [ "$(jq -r -c ".version.${TYPE_OF_SERVICE}.\"${TARGET_VERSIONING_NAME}\"" "${SETUP_CHECKER_FILE}")" == "${VERSION}" ]; then
      echo "Exiting as current version (${VERSION}) for ${TYPE_OF_SERVICE}-${TARGET_VERSIONING_NAME} is the same as latest version recorded on ${SETUP_CHECKER_FILE}"
      exit 1
    fi
    exit 0
  ) 200>"${lock_file}"
}

# version-script-commit <name> <type> <version>
# Records that the hook ran, once its work is done.
function version-script-commit() {
  TARGET_VERSIONING_NAME=$1
  TYPE_OF_SERVICE=$2
  VERSION=$3

  # (from its reading to its writing: two hooks at once would lose the record
  # of one)
  local lock_file="${SETUP_CHECKER_FILE}.lock"
  mkdir -p "$(dirname "${lock_file}")"
  (
    flock -x 200

    _ensure_versioning_file
    _write_version
  ) 200>"${lock_file}" || return 1
}

# Records ${VERSION}, for a caller that holds the lock. Returns 1 if it could
# not.
function _write_version() {
  local tmp
  # Beside the file: mv then replaces it in one step
  tmp=$(mktemp "${SETUP_CHECKER_FILE}.XXXXXX")
  if jq ".version.${TYPE_OF_SERVICE}.\"${TARGET_VERSIONING_NAME}\" = \"${VERSION}\"" "${SETUP_CHECKER_FILE}" > "${tmp}"; then
    mv "${tmp}" "${SETUP_CHECKER_FILE}" || {
      rm -f "${tmp}"
      echo "Error: failed to install version update for ${TYPE_OF_SERVICE}-${TARGET_VERSIONING_NAME}"
      return 1
    }
  else
    rm -f "${tmp}"
    echo "Error: failed to write version update for ${TYPE_OF_SERVICE}-${TARGET_VERSIONING_NAME}"
    return 1
  fi
}

# Starts the file over when it is missing or damaged, for a caller that holds
# the lock: hooks that run again are better than hooks that never run.
function _ensure_versioning_file() {
  if [ ! -e "${SETUP_CHECKER_FILE}" ]; then
    echo "{}" > "${SETUP_CHECKER_FILE}"
  fi

  # (-e: an empty file is damaged too)
  if ! jq -e '.' "${SETUP_CHECKER_FILE}" >/dev/null 2>&1; then
    echo "Warning: ${SETUP_CHECKER_FILE} is malformed; resetting."
    echo "{}" > "${SETUP_CHECKER_FILE}"
  fi
}
