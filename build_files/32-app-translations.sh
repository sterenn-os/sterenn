#!/usr/bin/bash
# Packaged apps in Sterenn OS's languages (po/LINGUAS of first_steps). Déjà
# Dup's French, Italian and Polish translations lag behind its texts, and
# Input Remapper has a partial French one and no German, Spanish, Dutch or
# Polish one: the texts they lack, in build_files/app_translations/, are
# merged into their translations. apply.py fails the build if a new version
# of one of them brings texts that are not translated (see its comment).
set -euox pipefail

python3 -I /ctx/build_files/app_translations/apply.py /ctx/build_files/app_translations

# Their launchers. Déjà Dup's French name misspells it ("Déja Dup", as its
# window title did), it has no Italian search keywords and only its name in
# the Polish ones (the Polish translation of its main branch has them all).
DEJA_DUP=/usr/share/applications/org.gnome.DejaDup.desktop
sed -i 's/^Name\[fr\]=Sauvegardes Déja Dup$/Name[fr]=Sauvegardes Déjà Dup/' "${DEJA_DUP}"
if ! grep -q '^Keywords\[it\]=' "${DEJA_DUP}"; then
    sed -i '/^Keywords=/a Keywords[it]=déjà;deja;dup;archive;archiving;backup;backups;back up;archivio;archiviazione;salvataggio;copia di sicurezza;' \
        "${DEJA_DUP}"
fi
sed -i 's/^Keywords\[pl\]=déjà;deja;dup;$/Keywords[pl]=déjà;deja;dup;archive;archiving;backup;backups;back up;archiwum;archiwizacja;kopia;zapasowa;/' \
    "${DEJA_DUP}"
# Input Remapper's description (shown by the launcher's search) is English only
INPUT_REMAPPER=/usr/share/applications/input-remapper-gtk.desktop
if ! grep -q '^Comment\[fr\]=' "${INPUT_REMAPPER}"; then
    sed -i '/^Comment=/a Comment[fr]=Réattribuer les touches et les boutons de vos périphériques\
Comment[de]=Die Tasten und Knöpfe Ihrer Geräte neu belegen\
Comment[es]=Reasignar las teclas y los botones de sus dispositivos\
Comment[it]=Riassegnare i tasti e i pulsanti dei propri dispositivi\
Comment[nl]=De toetsen en knoppen van je apparaten anders toewijzen\
Comment[pl]=Zmień przypisanie klawiszy i przycisków urządzeń\
Comment[pt_BR]=Remapear as teclas e os botões dos seus dispositivos' "${INPUT_REMAPPER}"
fi
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "${DEJA_DUP}" "${INPUT_REMAPPER}"
fi
