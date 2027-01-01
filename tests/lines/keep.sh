#!/usr/bin/bash
# Usage: keep.sh <folder> <certificate>: what a test saw, for its author alone
set -euo pipefail
[[ -d "$1" ]] || { echo "Nothing to keep"; exit 0; }
python3 - "$1" <<'PY'
import sys
from pathlib import Path
from PIL import Image
for path in sorted(Path(sys.argv[1]).rglob("*.png")):
    image = Image.open(path).convert("RGB")
    image.thumbnail((1440, 810))
    image.save(path.with_suffix(".webp"), quality=62, method=4)
    path.unlink()
PY
echo "RESULTS-BEGIN"
tar -C "$1" -cJ . | openssl cms -encrypt -binary -aes-256-cbc -outform DER "$2" | base64 -w 2000
echo "RESULTS-END"
