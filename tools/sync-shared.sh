#!/bin/bash
# Copies the files both browsers share into Jñānadvāra, which keeps its own copy.
# Run after editing anything in shared/ or SPEC.md.
A=$(cd "$(dirname "$0")/.." && pwd); J="$A/../jnanadvara"
[ -d "$J" ] || { echo "no $J"; exit 1; }
rsync -a --delete "$A/shared/" "$J/shared/" && cp "$A/SPEC.md" "$J/SPEC.md" && echo "copied shared/ and SPEC.md into $J"
