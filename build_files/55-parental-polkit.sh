#!/usr/bin/bash
# Parental controls: in a child's session, a parent's password is asked
# again for each change, where polkit remembers it for a few minutes
# (auth_admin_keep). A rule cannot read an action's defaults, so the list of
# those actions is taken here, from this image's polkit actions, once every
# package is installed (after 30-packages.sh and 35-nvidia.sh).
#
# systemd-logind's (power off, restart, suspend...) ask only someone who is
# not at the computer. Not the ones that prepare a start in the firmware
# settings or in the boot menu, where the rules do not apply yet.
#
# Left out: org.freedesktop.systemd1.manage-units, which other rules let
# anyone use for one unit ("Switch user", "Check now" in Updates).
set -euox pipefail

RULES=/usr/share/polkit-1/rules.d/11-sterenn-parental-ask-again.rules

lists="$(python3 -I - <<'EOF'
import glob
import json
import xml.etree.ElementTree as ET

LEFT_OUT = {"org.freedesktop.systemd1.manage-units"}
LOGIND = "org.freedesktop.login1."
OTHER_START = "org.freedesktop.login1.set-reboot-"
remembered, elsewhere = set(), set()
for path in sorted(glob.glob("/usr/share/polkit-1/actions/*.policy")):
    for action in ET.parse(path).getroot().iter("action"):
        defaults = action.find("defaults")
        if defaults is None:
            continue
        values = {key: (defaults.findtext(key) or "").strip()
                  for key in ("allow_any", "allow_inactive", "allow_active")}
        name = action.get("id")
        if "auth_admin_keep" not in values.values() or name in LEFT_OUT:
            continue
        if (values["allow_active"] == "yes" and name.startswith(LOGIND)
                and not name.startswith(OTHER_START)):
            elsewhere.add(name)
        else:
            remembered.add(name)
for name, ids in (("remembered", remembered), ("elsewhere", elsewhere)):
    print(f"    var {name} = {json.dumps(sorted(ids), indent=4)};")
EOF
)"

cat > "${RULES}" <<EOF
// Parental controls: in a child's session (group sterenn-children), a
// parent's password is asked again for each change, instead of being
// remembered for a few minutes (auth_admin_keep): the child cannot use those
// minutes to install another app or change its own rules. The actions are
// those whose default is auth_admin_keep in this image, listed when it was
// built (build_files/55-parental-polkit.sh). Those in "elsewhere" (power
// off, restart...) ask nothing of the person at the computer. After
// 10-sterenn-parental.rules, before the rules that allow a child something.
polkit.addRule((function () {
${lists}
    return function (action, subject) {
        if (!subject.isInGroup("sterenn-children")) {
            return polkit.Result.NOT_HANDLED;
        }
        if (remembered.indexOf(action.id) >= 0
                || (elsewhere.indexOf(action.id) >= 0 && !(subject.local && subject.active))) {
            return polkit.Result.AUTH_ADMIN;
        }
        return polkit.Result.NOT_HANDLED;
    };
})());
EOF
chmod 0644 "${RULES}"
cat "${RULES}"
