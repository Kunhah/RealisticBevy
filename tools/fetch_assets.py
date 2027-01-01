#!/usr/bin/env python3
"""Download the CC0 Poly Haven assets used by the scene: fetch_assets.py OUTPUT_DIR"""
import hashlib, json, os, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor

OUT = os.path.abspath(sys.argv[1])
MODELS = {
    "fir_sapling_medium": "2k", "fern_02": "2k",
    "grass_medium_01": "1k", "grass_medium_02": "1k", 
    "rock_moss_set_01": "2k", "rock_moss_set_02": "2k", "boulder_01": "2k",
    "dead_tree_trunk": "2k", "dead_tree_trunk_02": "2k", "tree_stump_01": "2k",
    "dry_branches_medium_01": "1k", "bark_debris_01": "1k", 
    "celandine_01": "1k",
}
TEXTURES = {"forrest_ground_01": "2k", "forest_leaves_02": "2k"}
MAPS = {"Diffuse": "diff", "nor_gl": "nor_gl", "arm": "arm"}


def get(url, tries=4):
    for n in range(tries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "asset-fetch/1.0"})
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except Exception:
            if n == tries - 1:
                raise


def save(job):
    entry, path = job
    path = os.path.abspath(path)
    if not path.startswith(OUT + os.sep):
        raise ValueError(f"unsafe path {path}")
    if os.path.exists(path) and os.path.getsize(path) == entry["size"]:
        return 0
    data = get(entry["url"])
    if hashlib.md5(data).hexdigest() != entry["md5"]:
        raise ValueError(f"checksum mismatch {path}")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)
    return len(data)


def plan(item):
    kind, name, res = item
    files = json.loads(get("https://api.polyhaven.com/files/" + name))
    if kind == "model":
        g = files["gltf"][res]["gltf"]
        d = os.path.join(OUT, name)
        jobs = [(g, f"{d}/{name}.gltf")] + [(v, f"{d}/{k}") for k, v in g["include"].items()]
        # The glTF exports ship JPG diffuse maps, so leaf cutouts come as a separate alpha map.
        for key, stem in (("Alpha", name), ("twigs_alpha", f"{name}_twigs")):
            if key in files:
                jobs.append((files[key][res]["png"], f"{d}/textures/{stem}_alpha_{res}.png"))
        return jobs
    return [(files[m][res]["jpg"], f"{OUT}/{name}/{s}.jpg") for m, s in MAPS.items()]


items = [("model", k, v) for k, v in MODELS.items()] + [("tex", k, v) for k, v in TEXTURES.items()]
with ThreadPoolExecutor(6) as ex:
    jobs = [j for js in ex.map(plan, items) for j in js]
    print(f"{len(jobs)} files, {sum(ex.map(save, jobs)) / 1e6:.0f} MB downloaded")
