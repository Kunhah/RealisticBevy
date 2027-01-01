"""Turn raw Poly Haven packs into game-ready meshes, LODs and textures.

Usage: blender -b --factory-startup --python-exit-code 1 -P tools/build_models.py -- RAW_DIR ASSETS_DIR PACK...
Writes ASSETS_DIR/models/PACK.glb (meshes named VARIANT_lodN) and ASSETS_DIR/textures/*.
"""
import json, os, shutil, sys
import bpy
import numpy as np

RAW, OUT, *PACKS = sys.argv[sys.argv.index("--") + 1:]
rng = np.random.default_rng(7)

# (cards for an 8.7 m tree, card length in m, folded along the midrib)
FIR_LODS = [(6500, 0.36, True), (3000, 0.50, False), (1000, 0.85, False), (320, 1.5, False)]
# Approximate boxes (u0, v0, u1, v1) of the branch sprites in the fir texture; tightened at build time.
FIR_SPRITES = [(0.19, 0.02, 0.43, 0.33), (0.645, 0.02, 0.95, 0.39), (0.30, 0.385, 0.65, 0.79), (0.632, 0.44, 0.97, 0.84)]
# (fraction of leaves kept, leaf scale)
PLANT_LODS = [(1.0, 1.0), (0.3, 1.35)]
PLANTS = {"fern_02", "grass_medium_01", "grass_medium_02", "celandine_01"}
SOLIDS = {  # triangle ratio per LOD
    "rock_moss_set_01": (1.0, 0.12), "rock_moss_set_02": (1.0, 0.12), "boulder_01": (0.4, 0.05),
    "dead_tree_trunk": (0.3, 0.04), "dead_tree_trunk_02": (0.4, 0.05), "tree_stump_01": (0.5, 0.06),
    "dry_branches_medium_01": (0.3, 0.06), "bark_debris_01": (0.03, 0.006),
}


def read_gltf(pack):
    d = json.load(open(f"{RAW}/{pack}/{pack}.gltf"))
    buf = np.fromfile(f"{RAW}/{pack}/{d['buffers'][0]['uri']}", np.uint8)

    def acc(i):
        a = d["accessors"][i]; v = d["bufferViews"][a["bufferView"]]
        t = np.dtype({5126: "<f4", 5125: "<u4", 5123: "<u2"}[a["componentType"]])
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        o = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return buf[o:o + a["count"] * n * t.itemsize].view(t).reshape(-1, n)

    for node in d["nodes"]:
        if "mesh" in node:
            prims = {}
            for p in d["meshes"][node["mesh"]]["primitives"]:
                at = p["attributes"]
                mat = d["materials"][p["material"]]; uv = acc(at["TEXCOORD_0"]).astype(np.float64)
                # Bake texture transforms in, since the materials are rebuilt inside the app.
                tf = mat["pbrMetallicRoughness"]["baseColorTexture"].get("extensions", {}).get("KHR_texture_transform", {})
                assert not tf.get("rotation"), "rotated texture transforms are not handled"
                uv = uv * tf.get("scale", [1, 1]) + tf.get("offset", [0, 0])
                prims[mat["name"]] = (
                    acc(at["POSITION"]).astype(np.float64), acc(at["NORMAL"]).astype(np.float64),
                    uv, acc(p["indices"]).reshape(-1, 3).astype(np.int64))
            yield node["name"].replace("_LOD0", ""), prims


def write_glb(path, meshes):
    """meshes: {name: (pos, nrm, uv, ao, tris)}"""
    j = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": []}], "nodes": [], "meshes": [],
         "accessors": [], "bufferViews": [], "buffers": []}
    blob = bytearray()

    def put(arr, kind, ctype, target):
        arr = np.ascontiguousarray(arr)
        j["bufferViews"].append({"buffer": 0, "byteOffset": len(blob), "byteLength": arr.nbytes, "target": target})
        a = {"bufferView": len(j["bufferViews"]) - 1, "componentType": ctype, "count": len(arr), "type": kind}
        if kind == "VEC3":
            a["min"], a["max"] = arr.min(0).tolist(), arr.max(0).tolist()
        j["accessors"].append(a); blob.extend(arr.tobytes())
        return len(j["accessors"]) - 1

    for name, (p, n, uv, ao, t) in meshes.items():
        col = np.ones((len(p), 4), "<f4"); col[:, :3] = ao[:, None]
        attrs = {"POSITION": put(p.astype("<f4"), "VEC3", 5126, 34962),
                 "NORMAL": put(n.astype("<f4"), "VEC3", 5126, 34962),
                 "TEXCOORD_0": put(uv.astype("<f4"), "VEC2", 5126, 34962),
                 "COLOR_0": put(col, "VEC4", 5126, 34962)}
        idx = put(t.astype("<u4").reshape(-1, 1), "SCALAR", 5125, 34963)
        j["meshes"].append({"name": name, "primitives": [{"attributes": attrs, "indices": idx}]})
        j["nodes"].append({"name": name, "mesh": len(j["meshes"]) - 1})
        j["scenes"][0]["nodes"].append(len(j["nodes"]) - 1)
        print(f"  {name}: {len(t)} tris")
    j["buffers"].append({"byteLength": len(blob)})
    js = json.dumps(j, separators=(",", ":")).encode(); js += b" " * (-len(js) % 4)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(b"glTF" + np.array([2, 28 + len(js) + len(blob), len(js)], "<u4").tobytes() + b"JSON" + js)
        f.write(np.array([len(blob)], "<u4").tobytes() + b"BIN\0" + blob)


def normalize(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def components(pos, tris):
    """Connected component id per triangle, welding vertices by position."""
    _, inv = np.unique(np.round(pos * 1e5).astype(np.int64), axis=0, return_inverse=True)
    t = inv.ravel()[tris]
    label = np.arange(t.max() + 1)
    e = np.concatenate([t[:, :2], t[:, 1:]])
    while True:
        m = np.minimum(label[e[:, 0]], label[e[:, 1]]); new = label.copy()
        np.minimum.at(new, e[:, 0], m); np.minimum.at(new, e[:, 1], m); new = new[new]
        if (new == label).all():
            return np.unique(label[t[:, 0]], return_inverse=True)[1].ravel()
        label = new


def thin(pos, nrm, uv, tris, comp, keep, scale):
    """Keep a random share of the leaves, enlarged about their centre so coverage stays similar."""
    n = comp.max() + 1
    ok = np.zeros(n, bool); ok[rng.permutation(n)[:max(3, int(round(n * keep)))]] = True
    sel = ok[comp]; t, c = tris[sel], comp[sel]
    # Private vertices per component, so scaling one leaf never drags another.
    key = np.unique(np.stack([np.repeat(c, 3), t.ravel()], 1), axis=0, return_inverse=True)
    vc, vi, t = key[0][:, 0], key[0][:, 1], key[1].reshape(-1, 3)
    p, nn, u = pos[vi], nrm[vi], uv[vi]
    cnt = np.maximum(np.bincount(vc, minlength=n), 1)
    ctr = np.stack([np.bincount(vc, p[:, k], n) / cnt for k in range(3)], 1)[vc]
    p = ctr + (p - ctr) * scale
    return p, nn, u, t


def outline(mask, corners=8):
    """Convex polygon with few corners around a mask, as (column, row) in pixels, counter-clockwise in x/y."""
    rows, cols = np.nonzero(mask)
    pts = np.unique(np.concatenate([np.stack([cols + dx, rows + dy], 1) for dx in (0, 1) for dy in (0, 1)]), axis=0).astype(float)
    cross = lambda o, a, b: (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    def chain(points):
        h = []
        for q in points:
            while len(h) > 1 and cross(h[-2], h[-1], q) <= 0:
                h.pop()
            h.append(q)
        return h[:-1]
    hull = chain(list(pts)) + chain(list(pts[::-1]))
    size = np.array(mask.shape[::-1], float)
    # Drop the edge whose removal adds the least area, until few enough corners remain.
    while len(hull) > corners:
        best = None
        for i in range(len(hull)):
            p, a, b, q = (hull[(i + k) % len(hull)] for k in (-1, 0, 1, 2))
            r, s = a - p, b - q; det = r[0] * s[1] - r[1] * s[0]
            if abs(det) < 1e-9:
                continue
            w = q - p; t = (w[0] * s[1] - w[1] * s[0]) / det; x = p + r * t
            # The new corner must lie beyond both edges and inside the sprite's own box.
            if t < 1 or (x - b) @ (b - q) < 0 or (x < -0.5).any() or (x > size + 0.5).any():
                continue
            area = abs(cross(a, x, b)) / 2
            if best is None or area < best[0]:
                best = (area, i, x)
        if best is None:
            break
        _, i, x = best; j = (i + 1) % len(hull); hull[i] = x; del hull[j]
    return np.array(hull)


def split(poly, at):
    """Cut a convex polygon at a vertical line. Returns the left and right parts."""
    parts = ([], [])
    for a, b in zip(poly, np.roll(poly, -1, 0)):
        for side, keep in ((0, a[0] <= at), (1, a[0] >= at)):
            if keep:
                parts[side].append(a)
        if (a[0] - at) * (b[0] - at) < 0:
            x = a + (b - a) * (at - a[0]) / (b[0] - a[0]); parts[0].append(x); parts[1].append(x)
    return [np.array(p) for p in parts]


def sprites(pack):
    """Outline of each branch sprite in uv, plus the uv where the stem enters at the bottom and the sprite's height."""
    a = pixels(f"{RAW}/{pack}/textures/{pack}_twigs_alpha_2k.png")[::-1, :, 0] > 0.25
    size = a.shape[0]; out = []
    for box in FIR_SPRITES:
        u0, v0, u1, v1 = (int(c * size) for c in box); sub = a[v0:v1, u0:u1]
        cols, rows = np.flatnonzero(sub.sum(0) > 2), np.flatnonzero(sub.sum(1) > 2)
        sub = sub[rows[0]:rows[-1] + 1, cols[0]:cols[-1] + 1]
        stem = np.flatnonzero(sub[-size // 100:].any(0)).mean()
        poly = outline(sub, 7); x, y = poly.T
        area = abs((x * np.roll(y, -1) - np.roll(x, -1) * y).sum()) / 2
        print(f"  sprite outline: {len(poly)} corners, {area / sub.size:.0%} of its box, leaf fill {sub.sum() / area:.0%}")
        corner = np.array([u0 + cols[0], v0 + rows[0]])
        out.append(((poly + corner) / size, (stem + corner[0]) / size, (v0 + rows[-1] + 1) / size, sub.shape[0] / size))
    return out


def branch_cards(anchor, axis, count, length, folded, shapes):
    """Textured branch sprites grown along the scanned sprigs, cut to the outline of the leaves."""
    pick = rng.choice(len(anchor), min(count, len(anchor)), replace=False)
    c, d = anchor[pick], axis[pick]; n = len(c)
    kind = rng.integers(0, len(shapes), n)
    size = length * rng.uniform(0.75, 1.25, n)[:, None]
    side = normalize(np.cross(d, [0, 1.0, 0]) + 1e-4); up = np.cross(side, d)
    roll = rng.normal(0, 0.55, n)[:, None]
    side, up = side * np.cos(roll) + up * np.sin(roll), up * np.cos(roll) - side * np.sin(roll)
    base = c - d * size * 0.55; along = d * size - np.array([0, 0.10, 0]) * size
    P, N, UV, T, first = [], [], [], [], 0
    for s, (poly, stem, bottom, tall) in enumerate(shapes):
        sel = np.flatnonzero(kind == s)
        pieces = [q for q in split(poly, stem) if len(q) > 2] if folded else [poly]
        for q in pieces:
            across = (q[:, 0] - stem) / tall; up_by = (bottom - q[:, 1]) / tall; m = len(q)
            p = base[sel, None] + along[sel, None] * up_by[None, :, None] + (side * size)[sel, None] * across[None, :, None]
            if folded:  # wings droop a little, so the card never disappears edge-on
                p = p - (up * size)[sel, None] * 0.35 * np.abs(across)[None, :, None]
            fan = np.array([[0, i, i + 1] for i in range(1, m - 1)])
            T.append((fan[None] + np.arange(len(sel))[:, None, None] * m).reshape(-1, 3) + first); first += m * len(sel)
            P.append(p.reshape(-1, 3)); N.append(np.repeat(up[sel], m, 0)); UV.append(np.tile(q, (len(sel), 1)))
    return tuple(np.concatenate(x) for x in (P, N, UV, T))


def build_fir(pack):
    meshes = {}; boxes = sprites(pack)
    for name, prims in read_gltf(pack):
        for mat, (p, n, uv, t) in prims.items():
            part = "twigs" if mat.endswith("twigs") else "dead" if mat.endswith("dead") else "bark"
            if part != "twigs":
                meshes[f"{name}_{part}_lod0"] = (p, n, uv, np.full(len(p), 0.8), t)
                continue
            # The scan models each sprig as its own strip: green ones sit right of u = 0.14, stems left of it.
            comp = components(p, t); m = comp.max() + 1; tri_c = p[t].mean(1); cnt = np.bincount(comp, minlength=m)
            ctr = np.stack([np.bincount(comp, tri_c[:, k], m) / cnt for k in range(3)], 1)
            green = np.bincount(comp, uv[t].mean(1)[:, 0], m) / cnt > 0.14
            # Main axis of each strip from its farthest triangle, pointed away from the trunk.
            off = tri_c - ctr[comp]; far = np.lexsort((np.linalg.norm(off, axis=1), comp))
            last = far[np.r_[np.flatnonzero(np.diff(comp[far])), len(far) - 1]]
            axis = normalize(off[last]); out = normalize(ctr * [1, 0, 1])
            axis = np.where((axis * out).sum(1, keepdims=True) < 0, -axis, axis)
            axis = normalize(axis + 0.35 * out)
            top = p[:, 1].max()
            # Crown radius by height, used to darken foliage near the trunk.
            band = np.clip((p[:, 1] / top * 24).astype(int), 0, 23); r = np.hypot(p[:, 0], p[:, 2])
            radius = np.array([np.percentile(r[band == b], 95) if (band == b).any() else 0.1 for b in range(24)])
            # The longest woody stems stay as geometry up close.
            wood = np.flatnonzero(~green); reach = np.zeros(m); np.maximum.at(reach, comp, np.linalg.norm(off, axis=1))
            keep = np.zeros(m, bool); longest = wood[np.argsort(-reach[wood])]
            keep[longest[np.cumsum(cnt[longest]) < 16000]] = True
            used, inv = np.unique(t[keep[comp]], return_inverse=True)
            meshes[f"{name}_stems_lod0"] = (p[used], n[used], uv[used], np.full(len(used), 0.6), inv.reshape(-1, 3))
            for i, (count, length, folded) in enumerate(FIR_LODS):
                count = int(count * (green.sum() / 57000) ** 0.6)
                q, qn, qu, qt = branch_cards(ctr[green], axis[green], count, length, folded, boxes)
                b = np.clip(q[:, 1] / top * 24 - 0.5, 0, 23)
                rr = np.interp(b, np.arange(24), radius)
                f = np.clip(np.hypot(q[:, 0], q[:, 2]) / np.maximum(rr, 0.05), 0, 1)
                ao = 0.30 + 0.70 * f ** 1.4
                outward = normalize(np.stack([q[:, 0], 0.35 * rr + 0.05, q[:, 2]], 1))
                qn = np.where((qn * outward).sum(1, keepdims=True) < 0, -qn, qn)
                meshes[f"{name}_twigs_lod{i}"] = (q, normalize(0.45 * qn + 0.55 * outward), qu, ao, qt)
    # Bark needs its own cheaper LOD for the distance.
    for name in [m for m in meshes if m.endswith("_bark_lod0")]:
        p, n, uv, ao, t = meshes[name]
        comp = components(p, t); size = np.bincount(comp)
        big = np.argsort(-size)[:max(1, len(size) // 6)]; sel = np.isin(comp, big)
        used, inv = np.unique(t[sel], return_inverse=True)
        meshes[name[:-1] + "1"] = (p[used], n[used], uv[used], ao[used], inv.reshape(-1, 3))
    for v in ("a", "b", "c"):
        meshes[f"{pack}_{v}_impostor"] = impostor(pack, v, meshes)
    write_glb(f"{OUT}/models/{pack}.glb", meshes)


VIEWS, COLS, TILE = 16, 8, (512, 1024)


def emitter(name, image, from_attribute):
    """Material showing raw texture colour times baked occlusion, or the stored normal, cut out by alpha."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; nt.nodes.clear(); link = nt.links.new
    tex = nt.nodes.new("ShaderNodeTexImage"); tex.image = image
    attr = nt.nodes.new("ShaderNodeAttribute"); attr.attribute_name = "nrm" if from_attribute else "ao"
    emit, clear = nt.nodes.new("ShaderNodeEmission"), nt.nodes.new("ShaderNodeBsdfTransparent")
    mix, out = nt.nodes.new("ShaderNodeMixShader"), nt.nodes.new("ShaderNodeOutputMaterial")
    if from_attribute:
        link(attr.outputs["Color"], emit.inputs["Color"])
    else:
        mul = nt.nodes.new("ShaderNodeVectorMath"); mul.operation = "MULTIPLY"
        link(tex.outputs["Color"], mul.inputs[0]); link(attr.outputs["Color"], mul.inputs[1])
        link(mul.outputs[0], emit.inputs["Color"])
    cut = nt.nodes.new("ShaderNodeMath"); cut.operation = "GREATER_THAN"; cut.inputs[1].default_value = 0.4
    link(tex.outputs["Alpha"], cut.inputs[0]); link(cut.outputs[0], mix.inputs[0])
    link(clear.outputs[0], mix.inputs[1]); link(emit.outputs[0], mix.inputs[2]); link(mix.outputs[0], out.inputs[0])
    return m


def impostor(pack, v, meshes):
    """Photograph one fir from VIEWS directions into a colour atlas and a normal atlas."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    parts = [("bark", "branches"), ("dead", "branches"), ("stems", "twigs"), ("twigs", "twigs")]
    every = np.concatenate([meshes[f"{pack}_{v}_{p}_lod0"][0] for p, _ in parts])
    # Low branches droop below the trunk base; without room for them they spill into the next tile.
    low = every[:, 1].min() - 0.15
    tall, wide = (every[:, 1].max() - low) * 1.02, 2.04 * np.hypot(every[:, 0], every[:, 2]).max()
    tall = max(tall, wide * TILE[1] / TILE[0]); wide = tall * TILE[0] / TILE[1]
    scene = bpy.context.scene; objects = []
    for part, tex in parts:
        p, n, uv, ao, t = meshes[f"{pack}_{v}_{part}_lod0"]
        me = bpy.data.meshes.new(part)
        # glTF is Y-up; stand the tree up along Blender's Z.
        me.from_pydata(np.stack([p[:, 0], -p[:, 2], p[:, 1]], 1).tolist(), [], t.tolist())
        flat = t.ravel(); st = uv[flat] * [1, -1] + [0, 1]
        me.uv_layers.new(name="uv").data.foreach_set("uv", st.astype(np.float32).ravel())
        for key, rgb in (("nrm", n * 0.5 + 0.5), ("ao", np.repeat(ao[:, None] ** (1 / 2.2), 3, 1))):
            col = np.ones((len(p), 4), np.float32); col[:, :3] = rgb
            me.attributes.new(key, "FLOAT_COLOR", "POINT").data.foreach_set("color", col.ravel())
        path = f"{OUT}/textures/{pack}_{tex}_diff.{'png' if tex == 'twigs' else 'jpg'}"
        img = bpy.data.images.load(path, check_existing=True)
        img.colorspace_settings.name = "Non-Color"; img.alpha_mode = "CHANNEL_PACKED"
        objects.append((me, emitter(part + "c", img, False), emitter(part + "n", img, True)))
    for me, color, _ in objects:
        me.materials.append(color)
        for k in range(VIEWS):
            ob = bpy.data.objects.new("o", me); scene.collection.objects.link(ob)
            # Turn the side seen from angle k toward the camera, which looks along +Y (glTF -Z).
            ob.rotation_euler = (0, 0, -2 * np.pi * k / VIEWS)
            ob.location = ((k % COLS + 0.5) * wide, 0, -(k // COLS + 1) * tall - low)
    rows = VIEWS // COLS
    cam = bpy.data.cameras.new("c"); cam.type = "ORTHO"; cam.ortho_scale = max(COLS * wide, rows * tall); cam.clip_end = 200
    co = bpy.data.objects.new("c", cam); scene.collection.objects.link(co); scene.camera = co
    co.location = (COLS * wide / 2, -60, -rows * tall / 2); co.rotation_euler = (np.pi / 2, 0, 0)
    r = scene.render; r.engine = "CYCLES"; r.film_transparent = True
    r.resolution_x, r.resolution_y, r.resolution_percentage = COLS * TILE[0], rows * TILE[1], 100
    scene.cycles.device = "CPU"; scene.cycles.samples = 3; scene.cycles.use_denoising = False
    scene.cycles.transparent_max_bounces = 64
    r.image_settings.file_format = "OPEN_EXR"; r.image_settings.color_depth = "32"
    shots = []
    for which in (1, 2):
        for entry in objects:
            entry[0].materials[0] = entry[which]
        r.filepath = os.path.join(bpy.app.tempdir, f"{v}{which}.exr"); bpy.ops.render.render(write_still=True)
        px = pixels(r.filepath); a = px[..., 3]
        shots.append(px[..., :3] / np.maximum(a, 1e-4)[..., None])
    bleed(shots[0], a, f"{OUT}/textures/fir_impostor_{v}_diff.png")
    n = shots[1] * 2 - 1; view = np.empty_like(n); h, w = a.shape
    for k in range(VIEWS):
        # Object-space normal to picture space: x right, y up, z toward the camera.
        s = (slice(h - (k // COLS + 1) * TILE[1], h - (k // COLS) * TILE[1]), slice(k % COLS * TILE[0], (k % COLS + 1) * TILE[0]))
        ang = 2 * np.pi * k / VIEWS; x, y, z = np.moveaxis(n[s], -1, 0)
        view[s] = np.stack([x * np.cos(ang) - z * np.sin(ang), y, x * np.sin(ang) + z * np.cos(ang)], -1)
    # Cutout handling belongs to the colour map alone, so the normal map is saved opaque after bleeding.
    bleed(normalize(view) * 0.5 + 0.5, a, f"{OUT}/textures/fir_impostor_{v}_nor_gl.png")
    # One outline that holds the tree in every view, instead of a mostly empty rectangle.
    top_down = a[::-1] > 0.05
    seen = np.any([top_down[(k // COLS) * TILE[1]:(k // COLS + 1) * TILE[1], (k % COLS) * TILE[0]:(k % COLS + 1) * TILE[0]] for k in range(VIEWS)], 0)
    uv = outline(seen, 8) / TILE; m = len(uv)
    p = np.stack([(uv[:, 0] - 0.5) * wide, low + (1 - uv[:, 1]) * tall, np.zeros(m)], 1)
    return p, np.tile([0, 0, 1.0], (m, 1)), uv, np.ones(m), np.array([[0, i + 1, i] for i in range(1, m - 1)])


def build_plant(pack):
    meshes = {}
    for name, prims in read_gltf(pack):
        p, n, uv, t = next(iter(prims.values()))
        comp = components(p, t); h = max(p[:, 1].max(), 0.01)
        for i, (keep, scale) in enumerate(PLANT_LODS):
            q, qn, qu, qt = thin(p, n, uv, t, comp, keep, scale)
            qn = np.where(qn[:, 1:2] < 0, -qn, qn)
            ao = 0.35 + 0.65 * np.clip(q[:, 1] / h, 0, 1) ** 0.7
            meshes[f"{name}_lod{i}"] = (q, normalize(0.5 * qn + 0.5 * np.array([0, 1.0, 0])), qu, ao, qt)
    write_glb(f"{OUT}/models/{pack}.glb", meshes)


def build_solid(pack):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    meshes = {}
    for name, prims in read_gltf(pack):
        p, n, uv, t = next(iter(prims.values()))
        # Weld across UV seams so decimation cannot open cracks.
        _, first, inv = np.unique(np.round(p * 1e5).astype(np.int64), axis=0, return_index=True, return_inverse=True)
        w = inv.ravel()[t]; good = (w[:, 0] != w[:, 1]) & (w[:, 1] != w[:, 2]) & (w[:, 0] != w[:, 2])
        for i, ratio in enumerate(SOLIDS[pack]):
            me = bpy.data.meshes.new(name); me.from_pydata(p[first].tolist(), [], w[good].tolist())
            layer = me.uv_layers.new(name="uv")
            loops = np.empty(len(me.loops), np.int32); me.loops.foreach_get("vertex_index", loops)
            corner = t[good].ravel()
            assert (inv.ravel()[corner] == loops).all()
            layer.data.foreach_set("uv", uv[corner].astype(np.float32).ravel())
            ob = bpy.data.objects.new(name, me); bpy.context.collection.objects.link(ob)
            if ratio < 1:
                mod = ob.modifiers.new("d", "DECIMATE"); mod.ratio = ratio; mod.use_collapse_triangulate = True
            ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()); m = ev.to_mesh(); m.calc_loop_triangles()
            co = np.empty(len(m.vertices) * 3); m.vertices.foreach_get("co", co); co = co.reshape(-1, 3)
            vn = np.empty(len(m.vertices) * 3); m.vertices.foreach_get("normal", vn); vn = vn.reshape(-1, 3)
            tl = np.empty(len(m.loop_triangles) * 3, np.int32); m.loop_triangles.foreach_get("loops", tl)
            tv = np.empty(len(m.loop_triangles) * 3, np.int32); m.loop_triangles.foreach_get("vertices", tv)
            lu = np.empty(len(m.loops) * 2, np.float32); m.uv_layers[0].data.foreach_get("uv", lu)
            lu = lu.reshape(-1, 2)[tl]
            k, idx = np.unique(np.c_[tv, np.round(lu * 65536)].astype(np.int64), axis=0, return_inverse=True)
            meshes[f"{name}_lod{i}"] = (co[k[:, 0]], vn[k[:, 0]], k[:, 1:] / 65536, np.ones(len(k)), idx.reshape(-1, 3))
            ev.to_mesh_clear(); bpy.data.objects.remove(ob)
    write_glb(f"{OUT}/models/{pack}.glb", meshes)


def pixels(path):
    im = bpy.data.images.load(path); im.colorspace_settings.name = "Non-Color"
    a = np.empty(len(im.pixels), np.float32); im.pixels.foreach_get(a)
    return a.reshape(im.size[1], im.size[0], -1)


def bleed(rgb, a, out):
    """Save an RGBA cutout, spreading leaf colour into the empty area to avoid dark mip fringes."""
    levels = [(rgb * (a > 0.5)[..., None], (a > 0.5).astype(np.float32))]
    while all(s > 1 and s % 2 == 0 for s in levels[-1][1].shape):
        c, w = levels[-1]; h, k = c.shape[0] // 2, c.shape[1] // 2
        levels.append((c.reshape(h, 2, k, 2, 3).mean((1, 3)), w.reshape(h, 2, k, 2).mean((1, 3))))
    fill = np.broadcast_to(levels[-1][0].sum((0, 1)) / max(levels[-1][1].sum(), 1e-6), levels[-1][0].shape)
    for c, w in reversed(levels[:-1]):
        fill = fill.repeat(2, 0).repeat(2, 1); m = np.clip(w * 4, 0, 1)[..., None]
        fill = np.where(m > 0, c / np.maximum(w, 1e-6)[..., None] * m + fill * (1 - m), fill)
    rgba = np.dstack([np.clip(fill, 0, 1), a]).astype(np.float32)
    im = bpy.data.images.new("o", rgba.shape[1], rgba.shape[0], alpha=True)
    im.alpha_mode = "CHANNEL_PACKED"; im.colorspace_settings.name = "Non-Color"
    im.pixels.foreach_set(rgba.ravel()); im.filepath_raw = out; im.file_format = "PNG"; im.save()


def build_textures(pack):
    src, dst = f"{RAW}/{pack}/textures", f"{OUT}/textures"; os.makedirs(dst, exist_ok=True)
    for f in sorted(os.listdir(src)):
        stem, ext = os.path.splitext(f); stem = stem.rsplit("_", 1)[0]
        if stem.endswith("_alpha"):
            continue
        alpha = f"{src}/{f.replace('_diff_', '_alpha_').rsplit('.', 1)[0]}.png"
        if "_diff_" in f and os.path.exists(alpha):
            bleed(pixels(f"{src}/{f}")[..., :3], pixels(alpha)[..., 0], f"{dst}/{stem}.png")
        else:
            shutil.copyfile(f"{src}/{f}", f"{dst}/{stem}{ext}")


for pack in PACKS:
    print("==", pack)
    build_textures(pack)
    if pack.startswith("fir_"):
        build_fir(pack)
    elif pack in PLANTS:
        build_plant(pack)
    else:
        build_solid(pack)
