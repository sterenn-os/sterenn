#!/usr/bin/bash
# Trial: what titanoboa adds to the image before configure_live_iso.sh runs
# (its rootfs-include-polkit and rootfs-install-livesys-scripts recipes).
set -euxo pipefail

install -D -m 0644 -t /etc/polkit-1/rules.d /app/titanoboa/polkit-1/rules.d/*.rules
sed -i 's/^livesys_session=.*/livesys_session=cosmic/' /etc/sysconfig/livesys
systemctl enable livesys.service livesys-late.service
install -D -m 0644 /app/titanoboa/livesys-session-extra \
    /usr/share/factory/var/lib/livesys/livesys-session-extra
echo "C /var/lib/livesys/livesys-session-extra 0755 root root - /usr/share/factory/var/lib/livesys/livesys-session-extra" \
    > /usr/lib/tmpfiles.d/livesys-session-extra.conf
# bootc needs a /var/tmp that is not on the live session's overlay
rm -rf /var/tmp
ln -s ../tmp /var/tmp
