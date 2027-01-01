#!/usr/bin/env bash
# Rebuild the hiker (assets/objects/hiker.glb, assets/textures/hiker_*) and its anime version. Needs curl, unzip and Blender (tested with 5.3).
# Downloads about 330 MB: MPFB, the MakeHuman add-on, and MakeHuman's CC0 system assets. The add-on goes into a Blender
# profile of its own below target/, so your own Blender setup stays as it is.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
raw="${RAW_DIR:-$root/target/raw_assets}/person"
mkdir -p "$raw/packs" "$raw/blender" "$root/assets/objects" "$root/assets/textures"

get() { # FILE SHA256 URL
    if ! echo "$2  $raw/$1" | sha256sum --check --status 2>/dev/null; then
        curl --fail --location --retry 3 --output "$raw/$1" "$3"
        echo "$2  $raw/$1" | sha256sum --check
    fi
}
mpfb=c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad
get mpfb.zip "$mpfb" "https://extensions.blender.org/download/sha256:$mpfb/add-on-mpfb-v2.0.18.zip"
get system.zip b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107 \
    https://files.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip
[ -d "$raw/packs/system" ] || { unzip -q "$raw/system.zip" -d "$raw/packs/system.part"; mv "$raw/packs/system.part" "$raw/packs/system"; }

export BLENDER_USER_RESOURCES="$raw/blender"
[ -d "$raw/blender/extensions/user_default/mpfb" ] || blender -b --command extension install-file -r user_default --enable "$raw/mpfb.zip"
# One after the other: each half needs a few GB of memory.
for half in model textures; do
    blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P "$root/tools/build_person.py" -- "$raw/packs" "$root/assets" "$half"
done
blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P "$root/tools/build_anime.py" -- "$raw/packs" "$root/assets"
echo "Hiker ready."
