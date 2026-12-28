# vim: set ft=make :
# From projectbluefin/common, changed (build_files/copied-files.txt)

# Turn on or off disk unlocking with the TPM2 chip (no password)
[group('System')]
toggle-tpm2:
    @/usr/bin/luks-tpm2-autounlock
