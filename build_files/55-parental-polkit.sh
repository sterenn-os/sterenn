#!/usr/bin/bash
# Parental controls: in a child's session, a parent's password is asked
# again for each change. polkit remembers an administrator's password for a
# few minutes for the actions whose default is auth_admin_keep (the Store,
# Tools, COSMIC Settings' Users, Disks...): a parent who typed theirs there
# would leave the child those minutes to install an app or change its rules.
# A polkit rule cannot read an action's defaults, so the list of those
# actions is taken here, from this image's polkit actions, once every
# package is installed (after 30-packages.sh and 35-nvidia.sh).
#
# Left out: org.freedesktop.systemd1.manage-units, which other rules let
# anyone use for one unit ("Switch user", "Check now" in Updates): a rule
# returning AUTH_ADMIN first would ask a child for a parent's password there.
set -euox pipefail

RULES=/usr/share/polkit-1/rules.d/11-sterenn-parental-ask-again.rules

ids="$(python3 -I - <<'EOF'
import glob
import json
import xml.etree.ElementTree as ET

LEFT_OUT = {"org.freedesktop.systemd1.manage-units"}
ids = set()
for path in sorted(glob.glob("/usr/share/polkit-1/actions/*.policy")):
    for action in ET.parse(path).getroot().iter("action"):
        defaults = action.find("defaults")
        if defaults is None:
            continue
        values = {(defaults.findtext(key) or "").strip()
                  for key in ("allow_any", "allow_inactive", "allow_active")}
        if "auth_admin_keep" in values and action.get("id") not in LEFT_OUT:
            ids.add(action.get("id"))
print(json.dumps(sorted(ids), indent=4))
EOF
)"

cat > "${RULES}" <<EOF
// Parental controls: in a child's session (group sterenn-children), a
// parent's password is asked again for each change, instead of being
// remembered for a few minutes (auth_admin_keep): the child cannot use those
// minutes to install another app or change its own rules. The actions are
// those whose default is auth_admin_keep in this image, listed when it was
// built (build_files/55-parental-polkit.sh). After 10-sterenn-parental.rules,
// before the rules that allow a child something.
polkit.addRule((function () {
    var remembered = ${ids};
    return function (action, subject) {
        if (subject.isInGroup("sterenn-children") && remembered.indexOf(action.id) >= 0) {
            return polkit.Result.AUTH_ADMIN;
        }
        return polkit.Result.NOT_HANDLED;
    };
})());
EOF
chmod 0644 "${RULES}"
cat "${RULES}"
