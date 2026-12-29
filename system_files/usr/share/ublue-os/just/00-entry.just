# From projectbluefin/common, changed (build_files/copied-files.txt)
set allow-duplicate-recipes
set ignore-comments

[default]
_default:
    #!/usr/bin/bash
    echo "https://sterenn-os.org/docs/"
    ujust --list --list-heading $'Available commands:\n' --list-prefix $' - '

import "/usr/share/ublue-os/just/00-common.just"
