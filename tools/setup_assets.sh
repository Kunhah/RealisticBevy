#!/usr/bin/env bash
# Rebuild assets/ from the original CC0 scans. Needs python3 and Blender (tested with 5.3).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
raw="${RAW_DIR:-$root/target/raw_assets}"
mkdir -p "$raw" "$root/assets/textures"
python3 "$root/tools/fetch_assets.py" "$raw"

build() {
    blender -b --factory-startup --python-exit-code 1 -P "$root/tools/build_models.py" -- "$raw" "$root/assets" "$@"
}
pids=()
build fir_sapling_medium & pids+=($!)
build fern_02 grass_medium_01 grass_medium_02 celandine_01 & pids+=($!)
build rock_moss_set_01 rock_moss_set_02 boulder_01 dry_branches_medium_01 bark_debris_01 & pids+=($!)
build dead_tree_trunk dead_tree_trunk_02 tree_stump_01 & pids+=($!)
for pid in "${pids[@]}"; do wait "$pid"; done

for t in forrest_ground_01 forest_leaves_02; do
    for m in diff nor_gl arm; do cp "$raw/$t/$m.jpg" "$root/assets/textures/${t}_$m.jpg"; done
done
echo "Assets ready."
