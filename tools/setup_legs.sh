#!/usr/bin/env bash
# Rebuild the display legs (assets/objects/leg_*.bin, assets/textures/leg_*). Run tools/setup_person.sh once before, for its downloads.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
raw="${RAW_DIR:-$root/target/raw_assets}/person"
[ -d "$raw/packs/system" ] || { echo "Run tools/setup_person.sh first."; exit 1; }
export BLENDER_USER_RESOURCES="$raw/blender"
pids=()
for part in surface field textures; do
    blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P "$root/tools/build_legs.py" -- "$raw/packs" "$root/assets" "$part" & pids+=($!)
done
for pid in "${pids[@]}"; do wait "$pid"; done
echo "Legs ready."
