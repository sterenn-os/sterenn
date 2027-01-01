# shellcheck shell=bash
# As cuts-backup.sh, on a drive in NTFS. For tests/vm-system-test.sh.

DRIVE_FORMAT=ntfs
# shellcheck source=tests/system/cuts-backup.sh
source "${TESTS_DIR}/system/cuts-backup.sh"
