"""Build the hiker: body, clothes, hair, pose, idle motion and textures.

The look is an illustrated one on purpose: smooth painted surfaces, large eyes, hair in sculpted locks, plain warm
colours. A face that tries to pass for a photo and falls just short is unpleasant to look at.

Usage: blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P tools/build_person.py -- PACKS_DIR ASSETS_DIR [textures|model]
PACKS_DIR holds the unpacked MakeHuman asset packs, see tools/setup_person.sh. Writes ASSETS_DIR/objects/hiker.glb and
ASSETS_DIR/textures/hiker_*. The two halves do not need each other. Vertex colours carry baked numbers instead of colours:
red = open to the light, green = thin enough for light to shine through, blue = dirt from the ground, or on skin the hair above it.
"""
import glob, math, os, sys, time
import bpy, bmesh
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from bl_ext.user_default.mpfb.services.humanservice import HumanService
from bl_ext.user_default.mpfb.services.targetservice import TargetService
from bl_ext.user_default.mpfb.services.locationservice import LocationService

PACKS, OUT, *ONLY = sys.argv[sys.argv.index("--") + 1:]
PACKS, OUT = os.path.abspath(PACKS), os.path.abspath(OUT)
TEXTURES, MODEL = "model" not in ONLY, "textures" not in ONLY
began = time.time()
rng = np.random.default_rng(11)
FPS, SECONDS = 30, 14
ATLAS = 2048


def one(pattern):
    found = sorted(glob.glob(f"{PACKS}/{pattern}"))
    assert found, f"nothing matches {pattern}"
    return found[0]


def done(what): print(f"{time.time() - began:5.1f} s  {what}", flush=True)


# ---------------------------------------------------------------- body and clothes

for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
macro = TargetService.get_default_macro_info_dict()
macro.update(gender=0.9, age=0.5, muscle=0.55, weight=0.5, height=0.52, proportions=0.7)
macro["race"] = dict(caucasian=1.0, asian=0.0, african=0.0)
body = HumanService.create_human(macro_detail_dict=macro)
FACE = {
    "eyes/l-eye-scale-incr": 1.6, "eyes/r-eye-scale-incr": 1.6, "eyes/l-eye-height2-incr": 0.45, "eyes/r-eye-height2-incr": 0.45,
    "eyes/l-eye-bag-decr": 0.6, "eyes/r-eye-bag-decr": 0.6, "head/head-oval": 0.5, "head/head-age-decr": 0.5,
    "nose/nose-hump-decr": 0.5, "nose/nose-scale-vert-decr": 0.4, "nose/nose-scale-horiz-decr": 0.35, "nose/nose-point-up": 0.45,
    "nose/nose-scale-depth-decr": 0.25, "mouth/mouth-angles-up": 0.9, "mouth/mouth-scale-horiz-incr": 0.35, "mouth/mouth-lowerlip-volume-incr": 0.35,
    "mouth/mouth-upperlip-volume-incr": 0.3, "cheek/l-cheek-volume-incr": 0.45, "cheek/r-cheek-volume-incr": 0.45, "chin/chin-width-decr": 0.15,
}
for name, weight in FACE.items():
    TargetService.load_target(body, os.path.join(LocationService.get_mpfb_data("targets"), name + ".target.gz"), weight=weight)
rig = HumanService.add_builtin_rig(body, "default_no_toes")


def wear(pattern, kind):
    return HumanService.add_mhclo_asset(one(pattern), body, asset_type=kind, subdiv_levels=0, material_type="GAMEENGINE")


eyes = wear("system/eyes/high-poly/*.mhclo", "Eyes")
brows = wear("system/eyebrows/eyebrow001/*.mhclo", "Eyebrows")
lashes = wear("system/eyelashes/eyelashes02/*.mhclo", "Eyelashes")
clothes = wear("system/clothes/male_casualsuit05/*.mhclo", "Clothes")
boots = wear("system/clothes/shoes02/*.mhclo", "Clothes")


cap = wear("system/hair/short02/*.mhclo", "Hair")  # Only tells where hair grows.


def strip(ob, drop):
    bm = bmesh.new(); bm.from_mesh(ob.data); bm.verts.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if drop(v.index)], context="VERTS")
    bm.to_mesh(ob.data); bm.free()


def subdivide(ob):
    bpy.context.view_layer.objects.active = ob
    m = ob.modifiers.new("Smooth", "SUBSURF"); m.levels = 1
    # Before the armature, so that weights are interpolated too.
    bpy.ops.object.modifier_move_to_index(modifier=m.name, index=0)
    bpy.ops.object.modifier_apply(modifier=m.name)


TargetService.bake_targets(body)
groups = {g.index: g.name for g in body.vertex_groups}
inside = [{groups[g.group] for g in v.groups if g.weight > 0.5} for v in body.data.vertices]
strip(body, lambda i: "body" not in inside[i] or any(n.startswith("Delete.") for n in inside[i]))
for m in [m for m in body.modifiers if m.type == "MASK"]:
    body.modifiers.remove(m)


def islands(ob):
    """Faces grouped by their piece of the texture: [(low, high, faces)], largest first."""
    me = ob.data; uv = me.uv_layers[0].data; up = {}
    def root(a):
        while up.setdefault(a, a) != a:
            up[a] = up[up[a]]; a = up[a]
        return a
    key = lambda l: (me.loops[l].vertex_index, round(uv[l].uv[0], 5), round(uv[l].uv[1], 5))
    for p in me.polygons:
        first = root(key(p.loop_start))
        for l in p.loop_indices: up[root(key(l))] = first
    out = {}
    for p in me.polygons: out.setdefault(root(key(p.loop_start)), []).append(p.index)
    def box(faces):
        c = np.array([uv[l].uv[:] for f in faces for l in me.polygons[f].loop_indices])
        return c.min(0), c.max(0), faces
    return sorted((box(f) for f in out.values()), key=lambda i: -len(i[2]))


# The clear outer shell of the eyes is left to the shader. Its texture is a small flat corner.
shell = {v for low, high, faces in islands(eyes) if (high - low).max() < 0.2 for f in faces for v in eyes.data.polygons[f].vertices}
assert 0 < len(shell) < len(eyes.data.vertices), "the eye model has changed"
strip(eyes, lambda i: i in shell)

def pieces_of(ob):
    """A number per vertex, the same for all that hang together."""
    me = ob.data; label = np.arange(len(me.vertices)); e = np.array([v for d in me.edges for v in d.vertices]).reshape(-1, 2)
    while True:
        low = np.minimum(label[e[:, 0]], label[e[:, 1]]); new = label.copy()
        np.minimum.at(new, e[:, 0], low); np.minimum.at(new, e[:, 1], low); new = new[new]
        if (new == label).all(): return label
        label = new


# The suit is one mesh. Tell its garments apart by where they are.
piece = pieces_of(clothes); where = np.array([v.co for v in clothes.data.vertices]); garment = np.empty(len(piece), object)
for k in np.unique(piece):
    c = where[piece == k]; low, high = c.min(0), c.max(0)
    garment[piece == k] = "jeans" if low[2] < 0.5 else "jacket" if high[0] > 0.4 or low[2] > 1.15 else "shirt"
assert set(garment) == {"jeans", "jacket", "shirt"}, "the suit has changed"
GARMENTS = ("jacket", "shirt", "jeans")
for p in clothes.data.polygons: p.material_index = 0
clothes.data.materials.clear()
for n in GARMENTS: clothes.data.materials.append(bpy.data.materials.new(n))
for p in clothes.data.polygons: p.material_index = GARMENTS.index(garment[p.vertices[0]])

# ---------------------------------------------------------------- textures

def load(path, srgb):
    img = bpy.data.images.load(path); w, h = img.size
    if w > 2048: img.scale(2048, 2048); w, h = 2048, 2048  # Before reading it: memory is the bottleneck here.
    a = np.empty(w * h * 4, "f4"); img.pixels.foreach_get(a); bpy.data.images.remove(img)
    return a.reshape(h, w, 4)[..., :4 if srgb else 3].astype("f4")  # Rows run upward, as texture coordinates do.


def save(name, a, quality=93):
    h, w = a.shape[:2]; png = a.shape[2] == 4
    img = bpy.data.images.new(name, w, h, alpha=png); img.colorspace_settings.name = "Non-Color"
    full = np.ones((h, w, 4), "f4"); full[..., :a.shape[2]] = np.clip(a, 0, 1)
    img.pixels.foreach_set(full.ravel())
    img.filepath_raw = f"{OUT}/textures/hiker_{name}.{'png' if png else 'jpg'}"
    img.file_format = "PNG" if png else "JPEG"; img.save(quality=quality)


def sample(img, u, v):
    """Catmull-Rom, since the maps are enlarged."""
    h, w = img.shape[:2]; x, y = u * w - 0.5, v * h - 0.5
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int); fx, fy = (x - x0)[..., None], (y - y0)[..., None]
    def weights(t): return [((-0.5 * t + 1) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + 0.5) * t, (0.5 * t - 0.5) * t * t]
    out = 0
    for j, wy in enumerate(weights(fy)):
        row = 0
        for i, wx in enumerate(weights(fx)):
            row = row + wx * img[np.clip(y0 + j - 1, 0, h - 1), np.clip(x0 + i - 1, 0, w - 1)]
        out = out + wy * row
    return out


def blur(a, r):
    """Three box blurs, close to a Gaussian."""
    k = 2 * r + 1; pad = ((0, 0), (r + 1, r)) + ((0, 0),) * (a.ndim - 2)
    for _ in range(2):
        # Along the rows, which lie together in memory; then turned, for the columns.
        for _ in range(3):
            c = np.cumsum(np.pad(a, pad, "edge"), 1, dtype="f8")
            a = ((c[:, k:] - c[:, :-k]) / k).astype("f4")
        a = np.ascontiguousarray(a.swapaxes(0, 1))
    return a


# Only head, hands and neck show. They move to an atlas of their own, which leaves them four times the pixels.
if TEXTURES: skin = load(one("system/skins/young_caucasian_male/*.png"), True)[..., :3]
MARGIN = 10
if TEXTURES:
    # Rosy cheeks and nose.
    row, col = np.mgrid[0:2048, 0:2048].astype("f4")
    for x, y, size, strength in ((1826, 1118, 62, 0.5), (1826, 858, 62, 0.5), (1800, 988, 34, 0.35)):
        spot = strength * np.exp(-((col - x) ** 2 + (row - y) ** 2) / (2 * size * size))[..., None]
        skin = skin * (1 - spot + spot * np.array([1.0, 0.76, 0.72], "f4"))
atlas = np.empty((ATLAS, ATLAS, 3), "f4")
if TEXTURES: atlas[:] = skin[100:140, 1500:1540].mean((0, 1))
pieces = islands(body); uv = body.data.uv_layers[0].data
x, y, shelf = 0, 0, 0
for n, (low, high, faces) in enumerate(pieces):
    scale = 2840 if n == 0 else 2560
    w, h = (np.ceil((high - low) * scale) + 2 * MARGIN).astype(int)
    if n == 0: at = (0, 0); x0 = x = w
    else:
        if x + w > ATLAS: x, y, shelf = x0, y + shelf, 0
        at = (x, y); x += w; shelf = max(shelf, h)
    assert at[0] + w <= ATLAS and at[1] + h <= ATLAS, f"piece {n} does not fit: {at} {w} {h}"
    px, py = np.meshgrid(np.arange(w), np.arange(h))
    if TEXTURES: atlas[at[1]:at[1] + h, at[0]:at[0] + w] = sample(skin, low[0] + (px + 0.5 - MARGIN) / scale, low[1] + (py + 0.5 - MARGIN) / scale)
    for f in faces:
        for l in body.data.polygons[f].loop_indices:
            uv[l].uv = [(uv[l].uv[k] - low[k]) * scale / ATLAS + (at[k] + MARGIN) / ATLAS for k in (0, 1)]


def make_textures():
    global atlas
    atlas = np.clip(atlas, 0, 1)
    # Painted, not photographed: only the large shapes stay.
    fine, atlas = blur(atlas, 2), blur(atlas, 7)
    lips = np.clip((fine[..., :1] - fine[..., 1:2] * 1.42) * 6, 0, 1); atlas = atlas + (fine - atlas) * lips
    save("skin_diff", np.clip(atlas * np.array([1.03, 0.99, 0.97], "f4"), 0, 1), 95)
    save("skin_rough", np.repeat(0.50 - 0.16 * blur(lips, 3), 3, 2)[::4, ::4])

    # A larger, brighter iris.
    eye = load(one("system/eyes/materials/green_eye.png"), True)[..., :3]; size = eye.shape[0]
    y, x = (np.mgrid[0:size, 0:size].astype("f4") + 0.5) / size; u, v = x.copy(), y.copy(); inner = np.zeros_like(x)
    for cx, cy in ((0.705, 0.7025), (0.2925, 0.2975)):
        d = np.hypot(x - cx, y - cy); near = d < 0.22; k = 0.70 + 0.30 * (d / 0.22) ** 2
        u[near], v[near] = (cx + (x - cx) * k)[near], (cy + (y - cy) * k)[near]
        inner = np.maximum(inner, np.clip((0.150 - d) / 0.012, 0, 1))
        inner[near] *= 1 - 0.25 * np.clip((y[near] - cy) / 0.15, -1, 1)  # Lighter below, as if light fell in from above.
    eye = sample(eye, u, v); white = 0.45 * eye + 0.55 * np.array([0.93, 0.92, 0.90], "f4")
    save("eye_diff", np.clip(white + (eye * 1.45 - white) * np.clip(inner, 0, 1)[..., None], 0, 1), 95)

    # Clothes get their colour in the game. Here: seams and folds, in grey.
    suit = one("system/clothes/male_casualsuit05/*_diffuse.png"); photo = load(suit, True)[..., :3]; solid = photo.max(-1) > 0.09
    g = photo.mean(-1); ground = blur(np.where(solid, g, 0), 14) / np.maximum(blur(solid.astype("f4"), 14), 1e-3)
    folds = np.where(solid, np.clip(0.88 + 1.5 * (blur(g, 1) - ground), 0.5, 1.0), 0.88)
    for low, high, faces in islands(clothes):
        if garment[clothes.data.polygons[faces[0]].vertices[0]] == "shirt":  # Without its stripes.
            a, b = (low * 2048).astype(int) - 4, (high * 2048).astype(int) + 4; folds[max(a[1], 0):b[1], max(a[0], 0):b[0]] = 0.96
    save("cloth_diff", np.repeat(folds[..., None], 3, 2)); save("cloth_nor", load(suit.replace("diffuse", "normal"), False)[..., :3])
    occlusion = load(suit.replace("diffuse", "ao"), False)[..., :1]
    save("cloth_arm", np.concatenate([occlusion, np.full_like(occlusion, 0.9), occlusion * 0], -1))
    g = load(one("system/clothes/shoes02/*_diffuse.png"), True)[..., :3].mean(-1)
    save("boots_diff", np.repeat(np.clip(0.78 + 0.9 * (g - blur(g, 10)), 0.35, 1)[..., None], 3, 2))

    # Soft streaks along the locks of hair.
    streak = rng.random((1, 256)).astype("f4").repeat(256, 0); streak = blur(np.tile(streak, (1, 3)), 3)[:, 256:512]
    streak = np.clip(0.80 + 0.7 * (streak - streak.mean()), 0.45, 1); save("hair_diff", np.stack([streak] * 3 + [np.ones_like(streak)], -1))
    done("textures")


if TEXTURES: make_textures()
if not MODEL: sys.exit(0)

# ---------------------------------------------------------------- hair

def tree(obs, evaluated=False):
    verts, faces = [], []
    graph = bpy.context.evaluated_depsgraph_get()
    for o in obs:
        me = o.evaluated_get(graph).to_mesh() if evaluated else o.data
        base = len(verts); verts += [o.matrix_world @ v.co for v in me.vertices]
        faces += [[base + i for i in p.vertices] for p in me.polygons]
    return BVHTree.FromPolygons(verts, faces)


subdivide(body); subdivide(clothes)
scalp = tree([body]); me = body.data
eye_height = np.mean([v.co.z for v in eyes.data.vertices]); eye_front = min(v.co.y for v in eyes.data.vertices)
cover = tree([cap])


def hairline(p):
    """1 where hair grows, 0 on the bare face, for points under the cap. High and a little receding at the temples."""
    edge = eye_height + 0.058 + 0.16 * abs(p.x) + 0.004 * math.sin(p.x * 190)
    behind = min(max((p.y - eye_front - 0.052) / 0.016, 0), 1)
    return min(max((p.z - edge * (1 - behind) - (eye_height - 0.03) * behind) / 0.010, 0), 1)


def on_ear(c, n): return scalp.ray_cast(c - n * 0.001, -n, 0.016)[0] is not None  # Ears are thin.


def covered(c, n):
    if on_ear(c, n): return False
    hit = cover.ray_cast(c - n * 0.004, n, 0.07)
    return hit[0] is not None and hit[1].dot(n) > 0


hairy = [p.index for p in me.polygons if p.center.z > eye_height - 0.09 and hairline(p.center) > 0 and covered(p.center, p.normal)]
roots = np.zeros(len(me.vertices), "f4")
for i in hairy:
    for v in me.polygons[i].vertices: roots[v] = hairline(me.vertices[v].co)
top_z = max(me.polygons[i].center.z for i in hairy)
centres = np.array([me.polygons[i].center for i in hairy]); back = centres[:, 1].max(); front = centres[:, 1].min()
whorl = Vector((0.012, front + (back - front) * 0.72, top_z)); area = np.array([me.polygons[i].area for i in hairy])
top_share = np.clip((centres[:, 2] - (eye_height + 0.035)) / (top_z - eye_height - 0.035), 0, 1)
verts, faces, uvs, normals, ends = [], [], [], [], []


def lock(root, up, along, length, width, thick, gap, bend, steps=6, sides=6, avoid_ears=False):
    """One sculpted lock: a flat, pointed tube that leaves the head and settles back on it."""
    base, tone, pos, start = len(verts), rng.uniform(0.0, 1.0), root - up * 0.004, along
    for s in range(steps + 1):
        f = s / steps; near = scalp.find_nearest(pos); n = near[1]
        height = gap * math.sin(math.pi * min(1.0, 0.15 + 0.80 * f)) + thick * 0.3
        if s and avoid_ears and on_ear(near[0], n):
            # Too long: take it back and try a shorter one, or none.
            for grown in (verts, uvs, normals, ends): del grown[base:]
            if length > 0.014: lock(root, up, start, length * 0.7, width * 0.85, thick, gap, bend, steps, sides, True)
            return
        if s: pos = near[0] + n * height
        along = (along - n * along.dot(n)).normalized(); side = along.cross(n).normalized()
        fat = (0.55 + 0.45 * math.sin(math.pi * min(1, f * 1.6 + 0.1))) * (1 - f ** 2.6) + 0.02
        for e in range(sides):
            a = math.tau * e / sides; o = side * math.cos(a) * width * 0.5 * fat + n * math.sin(a) * thick * 0.5 * fat
            verts.append(pos + o); uvs.append((e / sides, f)); ends.append((f, tone))
            normals.append((o.normalized() * 0.55 + n * 0.75).normalized())
        along = Matrix.Rotation(bend / steps, 3, n) @ along; pos = pos + along * length / steps
    for s in range(steps):
        for e in range(sides):
            a, b = base + s * sides + e, base + s * sides + (e + 1) % sides
            faces.append((a, b, b + sides, a + sides))


def spread(candidates, gap):
    """Points at least `gap` apart, so that locks cover the head evenly."""
    kept = []
    for c in candidates:
        if all((c[0] - k[0]).length_squared > gap(c) ** 2 for k in kept): kept.append(c)
    return kept


candidates = []
for k in rng.choice(len(hairy), 6000, p=area / area.sum()):
    p = me.polygons[hairy[k]]; corners = [me.vertices[i].co for i in p.vertices]; w = rng.dirichlet(np.ones(len(corners)))
    root = sum((c * float(x) for c, x in zip(corners, w)), Vector())
    if hairline(root) > 0.35: candidates.append((root, p.normal.copy(), float(top_share[k])))
for root, up, high in spread(candidates, lambda c: 0.0095 + 0.0025 * c[2]):
    near_front = max(0.0, 1 - (root.y - front) / 0.055) * high
    # Hair runs away from the whorl, down the sides, and in front sweeps over to one side.
    away = (root - whorl).normalized(); away.z -= 0.15 + 0.45 * (1 - high)
    away.x += 0.25 * high + 1.5 * near_front; away.y += 0.55 * near_front + 0.35 * (1 - high); away.z += 0.5 * near_front
    # Sideburns are combed straight down, which leaves a clean edge towards the face.
    edge = min(max(1.6 - (root.y - eye_front - 0.052) / 0.020, 0), 1) * (1 - high) ** 2
    away = away.lerp(Vector((0, 0.12, -1)), edge); calm = 1 - 0.8 * edge
    along = away - up * away.dot(up); along = Matrix.Rotation(rng.normal(0, 0.16) * calm, 3, up) @ along.normalized()
    lock(root, up, along, (0.026 + 0.052 * high) * rng.uniform(0.85, 1.2), (0.021 + 0.016 * high) * rng.uniform(0.85, 1.2), 0.008 + 0.007 * high,
         0.003 + 0.012 * high + 0.010 * near_front, rng.normal(0.15 * high, 0.35) * calm, avoid_ears=True)
on_head = len(verts)
# Eyebrows: one relaxed arch each, higher than the strips that come with the body, which frown.
strip = np.array([v.co for v in brows.data.vertices]); inner, outer = np.abs(strip[:, 0]).min(), np.abs(strip[:, 0]).max()
for s in (-1, 1):
    mine = strip[strip[:, 0] * s > 0]; start = mine[np.abs(mine[:, 0]) < inner + 0.006].mean(0); span = (outer - inner) * 1.10
    for rise, width in ((0.0052, 0.0078), (0.0066, 0.0060)):
        root, up, _, _ = scalp.find_nearest(Vector((s * (inner + 0.002), start[1], start[2] + rise)))
        lock(root, up, Vector((s, 0.2, 0.30)), span, width, 0.0034, 0.0006, -0.75 * s, steps=9)


def cards(name, first, last):
    """A mesh of the grown vertices between two numbers."""
    mesh = bpy.data.meshes.new(name); mesh.from_pydata(verts[first:last], [], [[i - first for i in f] for f in faces if first <= f[0] < last])
    layer = mesh.uv_layers.new(name="UVMap").data
    for f in mesh.polygons:
        across = [uvs[first + i][0] for i in f.vertices]
        for l, i, u in zip(f.loop_indices, f.vertices, across): layer[l].uv = (u + (max(across) - u > 0.5), uvs[first + i][1])  # Closes the ring.
    mesh.shade_smooth(); mesh.normals_split_custom_set_from_vertices(normals[first:last])
    ob = bpy.data.objects.new(name, mesh); bpy.context.scene.collection.objects.link(ob); ob.parent = rig
    ob.vertex_groups.new(name="head").add(range(last - first), 1.0, "REPLACE"); ob.modifiers.new("Armature", "ARMATURE").object = rig
    return ob


hair_ob, brow_ob = cards("hair", 0, on_head), cards("brow", on_head, len(verts))
bpy.data.objects.remove(brows); bpy.data.objects.remove(cap)

done("hair")
# ---------------------------------------------------------------- pose and idle motion

bones = rig.pose.bones
# Posing is slow while every mesh follows along.
followers = [m for o in rig.children for m in o.modifiers if m.type == "ARMATURE"]
for m in followers: m.show_viewport = False
update = bpy.context.view_layer.update
for b in bones: b.rotation_mode = "QUATERNION"


def turn(name, axis, degrees):
    """Rotate a bone around an axis of the world. The person looks along -Y, their left is +X."""
    b = bones[name]; at = Matrix.Translation(b.matrix.translation)
    b.matrix = at @ Matrix.Rotation(math.radians(degrees), 4, axis) @ at.inverted() @ b.matrix
    update()


def pose():
    for b in bones: b.matrix_basis = Matrix.Identity(4)
    update()
    for side, s in (("L", 1), ("R", -1)):
        turn(f"clavicle.{side}", "Y", 4 * s)
        turn(f"upperarm01.{side}", "Y", 33 * s)
        turn(f"upperarm01.{side}", "X", 9 if s > 0 else 13)
        turn(f"lowerarm01.{side}", "X", 14 if s > 0 else 6)
        turn(f"lowerarm01.{side}", "Y", 5 * s)
        turn(f"wrist.{side}", "Y", -4 * s)
        for finger in range(2, 6):
            for joint, bend in ((1, 13), (2, 20), (3, 13)):
                b = bones[f"finger{finger}-{joint}.{side}"]
                # Fingers close around the line across the palm.
                across = (bones[f"finger2-1.{side}"].head - bones[f"finger5-1.{side}"].head).normalized()
                turn(b.name, across, (bend + 2.5 * (finger - 2)) * -s)
        turn(f"upperleg01.{side}", "Y", 3.5 * s)
        turn(f"upperleg01.{side}", "Z", 6 * s)
        turn(f"foot.{side}", "Y", -3.5 * s)  # Soles stay flat.
    turn("spine03", "Y", -1.5); turn("neck01", "X", 3); turn("neck02", "Z", 7); turn("head", "Z", 6); turn("head", "Y", 3.5)
    # Slightly larger, as in a drawing.
    bones["head"].scale = (1.10, 1.10, 1.10); update()


pose()
rest = {b.name: b.matrix_basis.copy() for b in bones}
scene = bpy.context.scene; scene.render.fps = FPS; scene.frame_start, scene.frame_end = 0, FPS * SECONDS
BLINKS = (1.6, 5.2, 5.6, 9.7, 12.6)
GLANCES = ((0.0, 0, 0), (3.0, 7, 1), (5.1, -5, 0), (8.2, -12, 2), (9.6, 2, -1), (12.5, 0, 0))
MOVING = ("spine04", "spine03", "spine01", "clavicle.L", "clavicle.R", "upperarm01.L", "upperarm01.R", "neck01", "neck03", "head", "eye.L", "eye.R", "orbicularis03.L", "orbicularis03.R")
for frame in range(0, scene.frame_end + 1):
    now = frame / FPS; whole = lambda n, p=0.0: math.sin(math.tau * n * now / SECONDS + p)  # Whole turns, so the loop has no seam.
    for name in MOVING: bones[name].matrix_basis = rest[name]
    update()
    breath = 0.5 - 0.5 * math.cos(math.tau * 4 * now / SECONDS); breath **= 1.3
    blink = max((max(0.0, 1 - abs(now - b) / (0.07 if now < b else 0.13)) for b in BLINKS))
    look = [0.0, 0.0]
    for (start, h, v), last in zip(GLANCES[1:], GLANCES): 
        f = min(max((now - start) / 0.06, 0), 1); look = [h * f + last[1] * (1 - f), v * f + last[2] * (1 - f)] if now >= start else look
    turn("spine04", "Y", 0.35 * whole(1)); turn("spine03", "X", 0.5 * breath); turn("spine01", "X", -1.3 * breath)
    for side, s in (("L", 1), ("R", -1)):
        turn(f"clavicle.{side}", "Y", -1.3 * breath * s)
        turn(f"upperarm01.{side}", "Y", 1.1 * breath * s); turn(f"upperarm01.{side}", "X", 0.6 * whole(2, s))
    turn("neck01", "X", 0.9 * breath); turn("neck03", "Z", 2.0 * whole(1, 0.6) + 0.8 * whole(3))
    turn("head", "X", 0.8 * whole(2, 1.0)); turn("head", "Z", 2.2 * whole(1, 0.3)); turn("head", "Y", 0.8 * whole(1, 2.0))
    for side in "LR":
        turn(f"eye.{side}", "Z", look[0] - 4); turn(f"eye.{side}", "X", look[1])
        turn(f"orbicularis03.{side}", "X", 26 * blink - 0.4 * look[1])
    for name in MOVING: bones[name].keyframe_insert("rotation_quaternion", frame=frame); bones[name].keyframe_insert("location", frame=frame)
for m in followers: m.show_viewport = True
scene.frame_set(0)
done("motion")

# ---------------------------------------------------------------- baked numbers

def numbers(ob, thin=False, rays=48, reach=0.22):
    graph = bpy.context.evaluated_depsgraph_get(); me = ob.evaluated_get(graph).to_mesh()
    pts = [(ob.matrix_world @ v.co, (ob.matrix_world.to_3x3() @ v.normal).normalized()) for v in me.vertices]
    out = np.ones((len(pts), 4), "f4")
    golden = math.pi * (3 - math.sqrt(5)); ring = [(math.sqrt((i + 0.5) / rays), i * golden) for i in range(rays)]
    around = [Vector((r * math.cos(a), r * math.sin(a), math.sqrt(1 - r * r))) for r, a in ring]
    for i, (p, n) in enumerate(pts):
        q = n.to_track_quat("Z", "Y"); open_, start = 0.0, p + n * 0.0015
        for d in around:
            hit = everything.ray_cast(start, q @ d, reach)[3]
            open_ += 1.0 if hit is None else 0.75 * hit / reach
        out[i, 0] = open_ / rays
        out[i, 1] = 0.0
        if thin:
            through = flesh.ray_cast(p - n * 0.0008, -n, 0.05)[3]
            out[i, 1] = math.exp(-(0.05 if through is None else through) / 0.006) * (1.0 if p.z > 1.3 else 0.35)
            # Lids and lips lie in front of hollows, which is not the same as being thin.
            if p.y < ear_line and min((p - c).length for c in eye_centres) < 0.034 or abs(p.x) < 0.045 and p.z < eye_height - 0.05: out[i, 1] = 0.0
        out[i, 2] = max(0.0, 1 - p.z / 0.36) ** 2.5
    colour = ob.data.color_attributes.new("Baked", "FLOAT_COLOR", "POINT"); colour.data.foreach_set("color", out.ravel())
    ob.data.color_attributes.active_color = colour; ob.data.color_attributes.render_color_index = 0
    print(f"  {ob.name}: {sum(len(p.vertices) - 2 for p in ob.data.polygons)} tris, openness {out[:, 0].mean():.2f}")


eye_centres = [bones[f"eye.{side}"].head.copy() for side in "LR"]; ear_line = eye_centres[0].y + 0.04
everything, flesh = tree([body, clothes, boots, hair_ob], True), tree([body], True)
numbers(body, thin=True)
# The skin has no dirt; there, blue tells how much hair covers it.
c = np.empty(len(roots) * 4, "f4"); me.color_attributes["Baked"].data.foreach_get("color", c); c[2::4] = roots; me.color_attributes["Baked"].data.foreach_set("color", c)
numbers(clothes); numbers(boots); numbers(eyes, reach=0.03); numbers(lashes, rays=12)
numbers(hair_ob, rays=12, reach=0.05)
numbers(brow_ob, rays=12, reach=0.02)
for ob, part in ((hair_ob, ends[:on_head]), (brow_ob, ends[on_head:])):
    # On hair, green is a tone of its own for every lock. Tips are lighter than roots.
    baked = ob.data.color_attributes["Baked"].data; c = np.empty(len(part) * 4, "f4"); baked.foreach_get("color", c); c = c.reshape(-1, 4)
    part = np.array(part); c[:, 0] = (0.62 + 0.38 * part[:, 0]) * (0.55 + 0.45 * c[:, 0]); c[:, 1] = part[:, 1]; baked.foreach_set("color", c.ravel())
done("baked numbers")
# ---------------------------------------------------------------- export

for ob, name in ((body, "skin"), (eyes, "eye"), (hair_ob, "hair"), (brow_ob, "brow"), (lashes, "lash"), (clothes, "cloth"), (boots, "boots")):
    ob.name = ob.data.name = name; 
    if name != "cloth": ob.data.materials.clear(); ob.data.materials.append(bpy.data.materials.new(name))
    ob.data.uv_layers[0].name = "UVMap"
    for m in [m for m in ob.modifiers if m.type != "ARMATURE"]: ob.modifiers.remove(m)
rig.name = "hiker"
os.makedirs(f"{OUT}/objects", exist_ok=True)
bpy.ops.object.select_all(action="DESELECT")
for o in (rig, *rig.children): o.select_set(True)
bpy.ops.export_scene.gltf(filepath=f"{OUT}/objects/hiker.glb", export_format="GLB", use_selection=True, export_tangents=True, export_skins=True,
    export_animations=True, export_force_sampling=True, export_optimize_animation_size=True, export_vertex_color="ACTIVE", export_all_vertex_colors=False,
    export_active_vertex_color_when_no_material=True, export_apply=False, export_yup=True, export_morph=False, export_image_format="NONE")
if keep := os.environ.get("PERSON_BLEND"): bpy.ops.wm.save_as_mainfile(filepath=keep)
done("exported")
