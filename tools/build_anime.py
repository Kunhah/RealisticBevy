"""Build the hiker again as an anime character, for `--style anime`.

Body, clothes and skeleton come from the same MakeHuman assets as `build_person.py`. The head, hair and face are made
here: an anime face is a smooth, simple form with everything that matters drawn on it. The drawing holds four frames,
which the shader (`toon.wesl`) picks for blinking and glancing.

Usage: blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P tools/build_anime.py -- PACKS_DIR ASSETS_DIR
Writes ASSETS_DIR/objects/hiker_anime.glb and ASSETS_DIR/textures/anime_face.png. Vertex colours carry numbers: red = open
to the light, green = a tone of its own for each lock of hair, blue = width of the ink line.
"""
import glob, math, os, sys, time
import bpy, bmesh
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from bl_ext.user_default.mpfb.services.humanservice import HumanService
from bl_ext.user_default.mpfb.services.targetservice import TargetService

PACKS, OUT = (os.path.abspath(p) for p in sys.argv[sys.argv.index("--") + 1:][:2])
began = time.time()
rng = np.random.default_rng(5)
FPS, SECONDS = 30, 12


def done(what): print(f"{time.time() - began:5.1f} s  {what}", flush=True)


def ease(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------- body and clothes

for o in list(bpy.data.objects): bpy.data.objects.remove(o)
macro = TargetService.get_default_macro_info_dict()
macro.update(gender=0.52, age=0.5, muscle=0.42, weight=0.36, height=0.56, proportions=0.95)
macro["race"] = dict(caucasian=0.5, asian=0.5, african=0.0)
body = HumanService.create_human(macro_detail_dict=macro)
rig = HumanService.add_builtin_rig(body, "default_no_toes")


def wear(pattern):
    found = sorted(glob.glob(f"{PACKS}/system/{pattern}"))
    assert found, f"nothing matches {pattern}"
    return HumanService.add_mhclo_asset(found[0], body, asset_type="Clothes", subdiv_levels=0, material_type="GAMEENGINE")


clothes, boots = wear("clothes/male_casualsuit05/*.mhclo"), wear("clothes/shoes02/*.mhclo")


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


bones = rig.pose.bones
neck, skull = bones["neck01"].head.copy(), bones["head"].head.copy()
TargetService.bake_targets(body)
groups = {g.index: g.name for g in body.vertex_groups}
inside = [{groups[g.group] for g in v.groups if g.weight > 0.5} for v in body.data.vertices]
co = np.array([v.co for v in body.data.vertices]); real = np.array(["body" in i for i in inside])
face = real & (co[:, 2] > skull.z - 0.02) & (np.abs(co[:, 0]) < 0.02) & (co[:, 1] < skull.y - 0.05)
# The lowest point that sticks out in front of the neck is the chin.
CHIN = float(co[real & (np.abs(co[:, 0]) < 0.012) & (co[:, 1] < skull.y - 0.085) & (co[:, 2] > neck.z + 0.02)][:, 2].min()) - 0.006
AXIS = float(skull.y) - 0.012
print("neck", neck, "skull", skull, "chin", CHIN, "crown", co[real][:, 2].max())
strip(body, lambda i: not real[i] or any(n.startswith("Delete.") for n in inside[i]) or co[i, 2] > CHIN + 0.045 or (co[i, 2] > CHIN - 0.03 and co[i, 1] < AXIS - 0.045))
for m in [m for m in body.modifiers if m.type == "MASK"]: body.modifiers.remove(m)


def pieces_of(ob):
    """A number per vertex, the same for all that hang together."""
    me = ob.data; label = np.arange(len(me.vertices)); e = np.array([v for d in me.edges for v in d.vertices]).reshape(-1, 2)
    while True:
        low = np.minimum(label[e[:, 0]], label[e[:, 1]]); new = label.copy()
        np.minimum.at(new, e[:, 0], low); np.minimum.at(new, e[:, 1], low); new = new[new]
        if (new == label).all(): return label
        label = new


piece = pieces_of(clothes); where = np.array([v.co for v in clothes.data.vertices]); garment = np.empty(len(piece), object)
for k in np.unique(piece):
    c = where[piece == k]; low, high = c.min(0), c.max(0)
    garment[piece == k] = "jeans" if low[2] < 0.5 else "jacket" if high[0] > 0.4 or low[2] > 1.15 else "shirt"
GARMENTS = ("jacket", "shirt", "jeans")
assert set(garment) == set(GARMENTS), "the suit has changed"
for p in clothes.data.polygons: p.material_index = 0
clothes.data.materials.clear()
for n in GARMENTS: clothes.data.materials.append(bpy.data.materials.new(n))
for p in clothes.data.polygons: p.material_index = GARMENTS.index(garment[p.vertices[0]])
subdivide(body); subdivide(clothes)
done("body")

# ---------------------------------------------------------------- head

H = 0.230  # Chin to crown.
SHAPE = {  # By height above the chin: half width, front, back, where the section is widest. In metres.
    0.00: (0.007, 0.0830, -0.0640, 0.0740), 0.025: (0.0190, 0.0862, -0.0520, 0.0660), 0.06: (0.0290, 0.0868, -0.0360, 0.0560),
    0.12: (0.0450, 0.0862, -0.0080, 0.0400), 0.20: (0.0600, 0.0862, 0.0300, 0.0200), 0.28: (0.0695, 0.0872, 0.0600, 0.0060),
    0.36: (0.0742, 0.0868, 0.0780, 0.0), 0.44: (0.0752, 0.0852, 0.0880, 0.0), 0.52: (0.0765, 0.0876, 0.0945, -0.002),
    0.62: (0.0790, 0.0900, 0.0980, -0.004), 0.72: (0.0785, 0.0880, 0.0960, -0.004), 0.82: (0.0715, 0.0785, 0.0870, -0.004),
    0.90: (0.0575, 0.0610, 0.0700, -0.005), 0.96: (0.0375, 0.0385, 0.0470, -0.005), 1.00: (0.004, 0.0, 0.009, -0.005),
}
KEYS = np.array(list(SHAPE)); ROWS = np.array(list(SHAPE.values()))


def profile(t):
    """Smooth between the rows (monotone cubic would do; these are close enough for Catmull-Rom)."""
    i = int(np.clip(np.searchsorted(KEYS, t) - 1, 0, len(KEYS) - 2)); h = KEYS[i + 1] - KEYS[i]; f = (t - KEYS[i]) / h
    slope = lambda j: (ROWS[min(j + 1, len(KEYS) - 1)] - ROWS[max(j - 1, 0)]) / (KEYS[min(j + 1, len(KEYS) - 1)] - KEYS[max(j - 1, 0)])
    a, b, m, n = ROWS[i], ROWS[i + 1], slope(i) * h, slope(i + 1) * h
    if i == len(KEYS) - 2: return a + (b - a) * (1 - math.sqrt(max(0, 1 - f * f)))
    return (2 * f**3 - 3 * f**2 + 1) * a + (f**3 - 2 * f**2 + f) * m + (-2 * f**3 + 3 * f**2) * b + (f**3 - f**2) * n


RINGS, AROUND = 72, 96


def head_point(t, angle, nose=True):
    """Angle 0 is the front, positive toward the person's left (+X)."""
    w, front, behind, middle = profile(t); s, c = math.sin(angle), math.cos(angle)
    boxy = 0.90 if c > 0 else 1.0
    x = w * math.copysign(abs(s) ** boxy, s); reach = front - middle if c > 0 else behind + middle
    d = middle + reach * math.copysign(abs(c) ** boxy, c)
    if nose and c > 0:
        z = t * H - 0.0585; long = 0.0125 if z > 0 else 0.0042
        d += 0.0105 * math.exp(-(abs(x) / 0.0062) ** 1.7 - (z / long) ** 2)
        # A slight hollow for the eyes, a slight swell for the mouth.
        d -= 0.0022 * math.exp(-((abs(x) - 0.034) / 0.018) ** 2 - ((t - 0.44) / 0.07) ** 2)
        d += 0.0016 * math.exp(-(x / 0.014) ** 2 - ((t - 0.155) / 0.05) ** 2)
    return Vector((x, AXIS - d, CHIN + t * H))


SPAN = 0.26  # Metres covered by one frame of the drawing.


def new_mesh(name, verts, faces, normals, uvs):
    # Faces must look outward: the ink line is drawn on the inside of a larger copy.
    def outward(f):
        a, b, c = (verts[f[i]] for i in (0, 1, 2)); d = verts[f[-1]]
        return ((c - a).cross(d - b) if len(f) == 4 else (b - a).cross(c - a)).dot(sum((normals[i] for i in f), Vector())) >= 0
    faces = [f if outward(f) else tuple(reversed(f)) for f in faces]
    mesh = bpy.data.meshes.new(name); mesh.from_pydata(verts, [], faces); layer = mesh.uv_layers.new(name="UVMap").data
    for f in mesh.polygons:
        for l, i in zip(f.loop_indices, f.vertices): layer[l].uv = uvs[i]
    mesh.shade_smooth(); mesh.normals_split_custom_set_from_vertices([n.normalized() for n in normals])
    ob = bpy.data.objects.new(name, mesh); bpy.context.scene.collection.objects.link(ob); ob.parent = rig
    ob.vertex_groups.new(name="head").add(range(len(verts)), 1.0, "REPLACE"); ob.modifiers.new("Armature", "ARMATURE").object = rig
    return ob


def surface_normal(t, a, nose):
    e = 1e-3; t0, t1 = max(t - 0.012, 0), min(t + 0.012, 0.998)
    n = (head_point(t, a + e, nose) - head_point(t, a - e, nose)).cross(head_point(t1, a, nose) - head_point(t0, a, nose))
    return n.normalized() if n.length > 1e-12 else Vector((0, 0, 1 if t > 0.5 else -1))


verts, faces, normals, uvs = [], [], [], []
for r in range(RINGS + 1):
    t = r / RINGS
    for k in range(AROUND):
        a = math.tau * k / AROUND; a = a if a <= math.pi else a - math.tau
        p = head_point(t, a); verts.append(p)
        # Light falls on a simpler shape than the outline shows: no nose, softly rounded.
        round_ = Vector((p.x, (p.y - AXIS) * 0.9, (p.z - CHIN - 0.12) * 0.55)).normalized()
        normals.append(surface_normal(t, a, False) * 0.6 + round_ * 0.4)
        u = p.x if abs(a) < 1.45 else math.copysign(0.105, p.x if abs(p.x) > 1e-6 else 1)
        uvs.append((0.5 + u / SPAN, (p.z - CHIN + 0.011) / SPAN))
for r in range(RINGS):
    for k in range(AROUND):
        a, b = r * AROUND + k, r * AROUND + (k + 1) % AROUND; faces.append((a, b, b + AROUND, a + AROUND))
faces += [tuple(reversed(range(AROUND))), tuple(range(RINGS * AROUND, (RINGS + 1) * AROUND))]
skull_faces = len(faces)
for s in (-1, 1):  # Ears.
    base = len(verts); at = Vector((s * 0.0755, AXIS + 0.006, CHIN + 0.092)); tilt = Matrix.Rotation(-0.22, 3, "X") @ Matrix.Rotation(0.42 * s, 3, "Z")
    for i in range(9):
        for k in range(12):
            q, a = math.pi * i / 8, math.tau * k / 12
            o = Vector((math.sin(q) * math.cos(a), math.sin(q) * math.sin(a), math.cos(q)))
            wide = 0.72 + 0.28 * o.z  # Narrow at the lobe.
            verts.append(at + tilt @ Vector((o.x * 0.0065, o.y * 0.0165 * wide, o.z * 0.0275))); normals.append(tilt @ o); uvs.append((0.5 + 0.105 / SPAN, 0.5))
    for i in range(8):
        for k in range(12):
            a, b = base + i * 12 + k, base + i * 12 + (k + 1) % 12; faces.append((a, a + 12, b + 12, b))
head = new_mesh("face", verts, faces, normals, uvs)
head_tree = BVHTree.FromPolygons(verts, faces[:skull_faces])

# ---------------------------------------------------------------- hair

CENTRE = Vector((0, AXIS, CHIN + 0.142))
WHORL = Matrix.Rotation(-0.30, 3, "X")  # Hair grows from a point a little behind the crown.
hair_v, hair_f, hair_n, hair_uv, hair_tone = [], [], [], [], []


def on_head(polar, az):
    """Point on the head and the way out, by angles from the whorl. Azimuth 0 is the front."""
    d = WHORL @ Vector((math.sin(polar) * math.sin(az), -math.sin(polar) * math.cos(az), math.cos(polar)))
    hit = head_tree.ray_cast(CENTRE + d * 0.4, -d)[0]
    return hit, d


def lock(az, start, end, lift, width, thick, hang, flick=(0, 0, 0), swirl=0.0, drop=0.5, steps=12, sides=8):
    """A large, pointed lock: along the head from `start` to `end` degrees, then free for `hang` metres."""
    az, swirl = math.radians(az), math.radians(swirl); path, ups = [], []
    arc = 7 if hang > 0 else steps
    for s in range(arc + 1):
        f = s / arc; p, d = on_head(math.radians(start + (end - start) * f), az + swirl * f)
        path.append(p + d * (lift[0] + (lift[1] - lift[0]) * f + 0.006 * math.sin(math.pi * f))); ups.append(d)
    along = (path[-1] - path[-2]).normalized(); flick = Vector(flick)
    out = Vector((math.sin(az + swirl), -math.cos(az + swirl), 0))
    curl = out * flick.x + Vector((math.cos(az + swirl), math.sin(az + swirl), 0)) * flick.y + Vector((0, 0, flick.z))
    free = steps - arc
    for s in range(free):
        f = (s + 1) / free; along = (along + Vector((0, 0, -drop / free)) + curl * (1.6 * f / free)).normalized()
        path.append(path[-1] + along * hang / free); u = ups[-1]; ups.append((u - along * u.dot(along)).normalized())
    base, tone, n = len(hair_v), rng.uniform(), len(path)
    length = np.cumsum([0] + [(path[i + 1] - path[i]).length for i in range(n - 1)]); length = length / length[-1]
    for i, (p, u) in enumerate(zip(path, ups)):
        f = length[i]; way = (path[min(i + 1, n - 1)] - path[max(i - 1, 0)]).normalized()
        u = (u - way * u.dot(way)).normalized(); side = way.cross(u).normalized()
        fat = (0.42 + 0.58 * math.sin(math.pi * min(0.5, f * 1.1 + 0.05))) * (1 - max(0, (f - 0.38) / 0.62) ** 1.55) + 0.004
        for e in range(sides):
            a = math.tau * e / sides; c, s_ = math.cos(a), math.sin(a)
            # A ridge along the middle gives each lock one lit and one shaded side.
            height = math.copysign(abs(s_) ** 1.25, s_) * (1.0 if s_ > 0 else 0.35)
            hair_v.append(p + side * c * width * 0.5 * fat + u * height * thick * fat)
            shell = (p - CENTRE).normalized()
            hair_n.append((side * c * 0.75 + u * s_ * 0.8).normalized() * 0.55 + shell * 0.6); hair_uv.append((e / sides, float(f))); hair_tone.append((float(f), tone))
    for i in range(n - 1):
        for e in range(sides):
            a, b = base + i * sides + e, base + i * sides + (e + 1) % sides; hair_f.append((a, b, b + sides, a + sides))
    hair_f.append(tuple(reversed(range(base, base + sides))))


def about(x, share=0.12): return x * rng.uniform(1 - share, 1 + share)


# A cap close to the head, so that no skin shows between the locks.
def hairline(a):
    a = abs(a)
    return 0.80 - 0.16 * ease(0.55, 1.15, a) - 0.20 * ease(1.15, 1.45, a) - 0.24 * ease(1.75, 2.35, a)


for r in range(26):
    for k in range(64):
        a = math.tau * k / 64; a = a if a <= math.pi else a - math.tau
        t = float(hairline(a)) + (0.995 - float(hairline(a))) * r / 25; n = surface_normal(t, a, False)
        hair_v.append(head_point(t, a, False) + n * (0.002 + 0.007 * min(1, r / 5))); hair_n.append(n); hair_uv.append((0.5, 0.35)); hair_tone.append((0.3, 0.35))
for r in range(25):
    for k in range(64):
        a, b = r * 64 + k, r * 64 + (k + 1) % 64; hair_f.append((a, b, b + 64, a + 64))
hair_f.append(tuple(range(25 * 64, 26 * 64)))

# Nape and sides, close to the head.
for az in range(82, 280, 17): lock(az + rng.normal(0, 3), 30, about(108, 0.04), (0.006, 0.010), about(0.044), 0.012, about(0.040), (0.10, rng.normal(0, 0.3), 0), rng.normal(0, 6))
# The body of the hair, tousled: tips lift away from the head.
for az in range(64, 300, 21): lock(az + rng.normal(0, 4), 12, about(80, 0.07), (0.013, 0.021), about(0.054), 0.017, about(0.050, 0.2), (about(0.75, 0.5), rng.normal(0.15, 0.4), 0.15), rng.normal(5, 8), 0.45)
for az in range(20, 380, 33): lock(az + rng.normal(0, 5), 3, about(46, 0.1), (0.019, 0.029), about(0.056), 0.018, about(0.042, 0.2), (about(0.7, 0.4), rng.normal(0.2, 0.4), 0.30), rng.normal(8, 9), 0.35)
# In front of the ears.
for az, hang in ((66, 0.060), (80, 0.046), (-64, 0.064), (-79, 0.048)): lock(az, 14, 78, (0.013, 0.013), 0.031, 0.011, hang, (0.02, 0.10 * -np.sign(az), 0), 0, 1.3)
# The fringe: pointed, parted a little to one side, short enough to leave the eyes free.
for az, wide, hang, side in ((-52, 0.037, 0.050, -0.30), (-35, 0.040, 0.040, -0.28), (-18, 0.041, 0.041, -0.20), (-3, 0.033, 0.046, -0.06), (11, 0.040, 0.036, 0.26), (28, 0.043, 0.040, 0.30), (47, 0.038, 0.049, 0.28)):
    lock(az * 0.72, 8, 74, (0.017, 0.016), wide * 1.08, 0.012, hang * 1.40, (0.06, side, 0), az * 0.34, 1.0, steps=14)
for az, side in ((-27, -0.3), (20, 0.3)): lock(az * 0.72, 8, 70, (0.012, 0.010), 0.030, 0.008, 0.050, (0.0, side, 0), az * 0.3, 1.0)
hair = new_mesh("hair", hair_v, hair_f, hair_n, hair_uv)
done(f"hair: {len(hair_f)} faces")

# ---------------------------------------------------------------- the drawn face

SIZE, OVER = 1024, 2
SKIN = np.array([1.0, 0.878, 0.800], "f4"); LINE = np.array([0.245, 0.115, 0.095], "f4")
grid = (np.arange(SIZE * OVER) + 0.5) / (SIZE * OVER) * SPAN
WHOLE = np.meshgrid((grid - SPAN / 2).astype("f4"), (grid - 0.011).astype("f4"))  # Metres from the middle of the face, and above the chin.
PIXEL = SPAN / (SIZE * OVER)


def draw_face(lid, look=0.0):
    """`lid`: 1 open, 0 closed."""
    picture = np.broadcast_to(SKIN, WHOLE[0].shape + (3,)).copy(); img, X, Z = picture, *WHOLE
    def part(x0, x1, z0, z1):
        """Work on a small area only: most of the face is empty."""
        cut = (slice(*np.searchsorted(grid - 0.011, (z0, z1))), slice(*np.searchsorted(grid - SPAN / 2, (x0, x1))))
        return picture[cut], WHOLE[0][cut], WHOLE[1][cut]
    def ink(mask, colour, strength=1.0):
        img[:] = img + (np.asarray(colour, "f4") - img) * (np.clip(mask, 0, 1) * strength)[..., None]
    def below(edge): return np.clip(-edge / PIXEL + 0.5, 0, 1)
    def stroke(d, half): return below(np.abs(d) - half)
    def oval(cx, cz, rx, rz, x, z): return below((np.hypot((x - cx) / rx, (z - cz) / rz) - 1) * min(rx, rz))
    for s in (-1, 1):
        img, X, Z = part(*sorted((s * 0.002, s * 0.080)), 0.045, 0.150)
        # Outward from the middle of this eye.
        x = X * s - 0.0345; q = np.clip(x / 0.0185, -1.35, 1.35); a = np.abs(q); z = Z - 0.0895
        ink(np.exp(-((x - 0.005) / 0.014) ** 2 - ((z + 0.0245) / 0.0075) ** 2), (1.0, 0.60, 0.53), 0.42)
        arch = np.clip(1 - np.abs((q + 0.08) / 1.08) ** 2.5, 0, 1) ** 0.72
        top_open = 0.0168 * arch + 0.0012 * q - 0.0006; low = -0.0128 * np.clip(1 - np.abs(q - 0.05) ** 3.2, 0, 1) ** 0.8 + 0.0008 * q
        top = low + (top_open - low) * lid if lid > 0 else -0.0062 - 0.0036 * np.clip(1 - a**2, 0, 1) + 0.0012 * q
        across = below(a - 1.0)
        if lid > 0:
            opening = across * below(z - top) * below(low - z)
            ink(opening, (0.985, 0.975, 0.975)); ink(opening * below(top - 0.0050 - z), (0.74, 0.74, 0.86), 0.75)
            # Eyes look the same way, so the iris is placed in the picture, not outward.
            ix = X - s * 0.0345 - look + 0.0012 * s; iz = z - 0.0014; rx, rz = 0.0118, 0.0158
            r = np.hypot(ix / rx, iz / rz); iris = opening * below((r - 1) * rx); up = np.clip(iz / rz * 0.5 + 0.5, 0, 1)[..., None]
            deep, mid, light = (np.array(c, "f4") for c in ((0.035, 0.185, 0.165), (0.105, 0.470, 0.340), (0.580, 0.900, 0.520)))
            colour = np.where(up > 0.5, mid + (deep - mid) * np.clip((up - 0.5) * 2.6, 0, 1), light + (mid - light) * np.clip(up * 2.1, 0, 1))
            img[:] = img + (colour - img) * iris[..., None]
            ink(iris * below((0.84 - r) * rx), (0.030, 0.130, 0.125), 0.9)
            ink(opening * oval(0, 0.0008, 0.0046, 0.0066, ix, iz) * iris, (0.015, 0.085, 0.090))
            ink(iris * np.exp(-((ix) / 0.0062) ** 2 - ((iz + 0.0088) / 0.0030) ** 2), (0.83, 1.0, 0.66), 0.75)
            ink(iris * below(top - 0.0046 - z), (0.02, 0.075, 0.095), 0.62)
            ink(opening * oval(-0.0045, 0.0062, 0.0037, 0.0046, ix, iz), (1, 1, 1)); ink(opening * oval(0.0050, -0.0062, 0.0017, 0.0021, ix, iz), (1, 1, 1), 0.95)
        # Upper lashes: a bold line that swells outward and ends in a point.
        thick = 0.0015 + 0.0026 * ease(-1.0, 0.55, q) * (1 - ease(0.80, 1.22, q)); thick = thick * (1 if lid > 0.5 else 0.75)
        ends = below(-1.03 - q) * below(q - 1.22) * 1.0; rise = 0.0045 * np.clip(q - 0.92, 0, 1) ** 1.3
        ink(ends * below(z - top - rise - thick) * below(top + rise - 0.0005 - z), LINE * 0.72)
        for at, long in ((0.86, 0.0042), (0.62, 0.0030)):  # Two single lashes at the corner.
            along = (z - top - thick) / long; ink(below(np.abs(q - at - 0.20 * along) * 0.0185 - 0.0012 * np.clip(1 - along, 0, 1)) * (along > -0.6) * (along < 1), LINE * 0.72)
        if lid > 0:
            ink(stroke(z - low, 0.00042) * below(-0.05 - q) * below(q - 0.93), LINE, 0.80)
            ink(stroke(z - top_open * (0.55 + 0.45 * lid) - 0.0056 + 0.0010 * q, 0.00036) * ease(-0.62, -0.35, q) * (1 - ease(0.62, 0.85, q)), LINE, 0.62)
        # Brows: relaxed, the outer end thin.
        b = (x + 0.0165) / 0.0385; bow = 0.0282 + 0.0060 * np.sin(np.clip(b, 0, 1) * 2.35) - 0.0010 * b - 0.0016 * (1 - lid)
        half = 0.00155 * (1 - ease(0.45, 1.0, b)) + 0.00035
        ink(below(np.abs(z - bow) - half) * below(-b * 0.03) * below((b - 1) * 0.03), LINE * np.array([1.15, 1.15, 1.05]), 0.95)
    img, X, Z = part(-0.02, 0.02, 0.020, 0.075)
    # Nose: a dab of shade. Mouth: one line, a little stronger at the corners, and the hint of a lip.
    ink(oval(0.0022, 0.0545, 0.0030, 0.0014, X, Z), (0.905, 0.655, 0.575), 0.95)
    m = np.abs(X) / 0.0128; curve = 0.0335 + 0.0026 * m**2.2 - 0.0004 * np.cos(m * 6)
    ink(below(np.abs(Z - curve) - (0.00042 + 0.00028 * ease(0.65, 1.0, m))) * below((m - 1) * 0.0128), (0.52, 0.215, 0.195), 0.95)
    ink(oval(0, 0.0266, 0.0048, 0.00075, X, Z), (0.915, 0.665, 0.590), 0.8)
    return picture.reshape(SIZE, OVER, SIZE, OVER, 3).mean((1, 3))


# The fringe throws a drawn shadow. It moves with the head, not with the sun: that keeps the face readable.
hair_tree = BVHTree.FromPolygons(hair_v, hair_f); N = 320; shade = np.ones((N, N), "f4"); up = Vector((-0.16, -0.62, 0.77)).normalized()
for j in range(N):
    z = (j + 0.5) / N * SPAN - 0.011
    if not 0.0 < z < H * 0.95: continue
    for i in range(N):
        x = (i + 0.5) / N * SPAN - SPAN / 2; hit = head_tree.ray_cast(Vector((x, AXIS - 0.3, CHIN + z)), Vector((0, 1, 0)))
        if hit[0] is not None and hit[0].y < AXIS and hair_tree.ray_cast(hit[0] + hit[1] * 0.0008, up, 0.052)[0] is not None: shade[j, i] = 0.0
for _ in range(2):  # Round off the steps, then enlarge. The shader finds a crisp edge again.
    shade = (np.roll(shade, 1, 0) + 2 * shade + np.roll(shade, -1, 0)) / 4; shade = (np.roll(shade, 1, 1) + 2 * shade + np.roll(shade, -1, 1)) / 4
at = (np.arange(SIZE) + 0.5) / SIZE * N - 0.5; i0 = np.clip(np.floor(at).astype(int), 0, N - 2); f = np.clip(at - i0, 0, 1)
rows = shade[i0] * (1 - f)[:, None] + shade[i0 + 1] * f[:, None]; shade = rows[:, i0] * (1 - f) + rows[:, i0 + 1] * f
sheet = np.ones((SIZE * 2, SIZE * 2, 4), "f4")
for n, (lid, look) in enumerate(((1.0, 0.0), (0.45, 0.0), (0.0, 0.0), (1.0, 0.0034))):
    j, i = (n // 2) * SIZE, (n % 2) * SIZE; sheet[j:j + SIZE, i:i + SIZE, :3] = draw_face(lid, look)
    sheet[j:j + SIZE, i:i + SIZE, 3] = 0.25 + 0.75 * shade  # Never clear, or image programs throw the colour away.
img = bpy.data.images.new("face", SIZE * 2, SIZE * 2, alpha=True); img.colorspace_settings.name = "Non-Color"; img.alpha_mode = "CHANNEL_PACKED"
img.pixels.foreach_set(np.clip(sheet, 0, 1).astype("f4").ravel()); img.filepath_raw = f"{OUT}/textures/anime_face.png"; img.file_format = "PNG"; img.save()
done("face drawn")

# ---------------------------------------------------------------- pose and idle motion

followers = [m for o in rig.children for m in o.modifiers if m.type == "ARMATURE"]
for m in followers: m.show_viewport = False
update = bpy.context.view_layer.update
for b in bones: b.rotation_mode = "QUATERNION"


def turn(name, axis, degrees):
    """Rotate a bone around an axis of the world. The person looks along -Y, their left is +X."""
    b = bones[name]; at = Matrix.Translation(b.matrix.translation)
    b.matrix = at @ Matrix.Rotation(math.radians(degrees), 4, axis) @ at.inverted() @ b.matrix
    update()


for b in bones: b.matrix_basis = Matrix.Identity(4)
update()
for side, s in (("L", 1), ("R", -1)):
    turn(f"clavicle.{side}", "Y", 5 * s); turn(f"upperarm01.{side}", "Y", 35 * s); turn(f"upperarm01.{side}", "X", 8 if s > 0 else 12)
    turn(f"lowerarm01.{side}", "X", 14 if s > 0 else 7); turn(f"lowerarm01.{side}", "Y", 5 * s); turn(f"wrist.{side}", "Y", -4 * s)
    for finger in range(2, 6):
        for joint, bend in ((1, 13), (2, 20), (3, 13)):
            across = (bones[f"finger2-1.{side}"].head - bones[f"finger5-1.{side}"].head).normalized()
            turn(f"finger{finger}-{joint}.{side}", across, (bend + 2.5 * (finger - 2)) * -s)
    turn(f"upperleg01.{side}", "Y", 3.0 * s); turn(f"upperleg01.{side}", "Z", 6 * s); turn(f"foot.{side}", "Y", -3.0 * s)
turn("spine03", "Y", -1.5); turn("neck02", "Z", 6); turn("head", "Z", 6); turn("head", "Y", 4); turn("head", "X", -5)
bones["head"].scale = (1.13, 1.13, 1.13); update()  # As in a drawing: about seven heads tall.
rest = {b.name: b.matrix_basis.copy() for b in bones}
scene = bpy.context.scene; scene.render.fps = FPS; scene.frame_start, scene.frame_end = 0, FPS * SECONDS
MOVING = ("spine04", "spine03", "spine01", "clavicle.L", "clavicle.R", "upperarm01.L", "upperarm01.R", "neck01", "neck03", "head")
for frame in range(0, scene.frame_end + 1, 3):
    now = frame / FPS; whole = lambda n, p=0.0: math.sin(math.tau * n * now / SECONDS + p)  # Whole turns, so the loop has no seam.
    for name in MOVING: bones[name].matrix_basis = rest[name]
    update()
    breath = (0.5 - 0.5 * math.cos(math.tau * 3 * now / SECONDS)) ** 1.3
    turn("spine04", "Y", 0.4 * whole(1)); turn("spine03", "X", 0.5 * breath); turn("spine01", "X", -1.4 * breath)
    for side, s in (("L", 1), ("R", -1)):
        turn(f"clavicle.{side}", "Y", -1.4 * breath * s); turn(f"upperarm01.{side}", "Y", 1.2 * breath * s); turn(f"upperarm01.{side}", "X", 0.6 * whole(2, s))
    turn("neck01", "X", 0.9 * breath); turn("neck03", "Z", 2.4 * whole(1, 0.6)); turn("head", "X", 0.9 * whole(2, 1.0)); turn("head", "Z", 2.6 * whole(1, 0.3)); turn("head", "Y", 1.1 * whole(1, 2.0))
    for name in MOVING: bones[name].keyframe_insert("rotation_quaternion", frame=frame); bones[name].keyframe_insert("location", frame=frame)
for m in followers: m.show_viewport = True
scene.frame_set(0)
done("motion")

# ---------------------------------------------------------------- baked numbers and export

graph = bpy.context.evaluated_depsgraph_get()


def posed(o):
    me = o.evaluated_get(graph).to_mesh()
    return [o.matrix_world @ v.co for v in me.vertices], [tuple(p.vertices) for p in me.polygons], [(o.matrix_world.to_3x3() @ v.normal).normalized() for v in me.vertices]


all_v, all_f = [], []
for o in (body, clothes, boots, head, hair):
    v, f, _ = posed(o); base = len(all_v); all_v += v; all_f += [tuple(base + i for i in p) for p in f]
everything = BVHTree.FromPolygons(all_v, all_f)
RAYS = 32; golden = math.pi * (3 - math.sqrt(5))
ring = [Vector((math.sqrt((i + 0.5) / RAYS) * math.cos(i * golden), math.sqrt((i + 0.5) / RAYS) * math.sin(i * golden), math.sqrt(1 - (i + 0.5) / RAYS))) for i in range(RAYS)]
for ob, name in ((body, "skin"), (clothes, "cloth"), (boots, "boots"), (head, "face"), (hair, "hair")):
    v, _, n = posed(ob); out = np.ones((len(v), 4), "f4"); out[:, 1] = 0.5
    if name not in ("face",):
        for i, (p, d) in enumerate(zip(v, n)):
            q = d.to_track_quat("Z", "Y"); hits = [everything.ray_cast(p + d * 0.0015, q @ r, 0.16)[3] for r in ring]
            out[i, 0] = sum(1.0 if h is None else 0.6 * h / 0.16 for h in hits) / RAYS
    if name == "hair": tone = np.array(hair_tone); out[:, 1] = tone[:, 1]; out[:, 2] = 1.0 - 0.75 * tone[:, 0] ** 2
    colour = ob.data.color_attributes.new("Baked", "FLOAT_COLOR", "POINT"); colour.data.foreach_set("color", out.ravel())
    ob.data.color_attributes.active_color = colour; ob.data.color_attributes.render_color_index = 0
    ob.name = ob.data.name = name
    if name != "cloth": ob.data.materials.clear(); ob.data.materials.append(bpy.data.materials.new(name))
    ob.data.uv_layers[0].name = "UVMap"
    for m in [m for m in ob.modifiers if m.type != "ARMATURE"]: ob.modifiers.remove(m)
    print(f"  {name}: {sum(len(p.vertices) - 2 for p in ob.data.polygons)} tris, openness {out[:, 0].mean():.2f}")
rig.name = "hiker"
bpy.ops.object.select_all(action="DESELECT")
for o in (rig, *rig.children): o.select_set(True)
bpy.ops.export_scene.gltf(filepath=f"{OUT}/objects/hiker_anime.glb", export_format="GLB", use_selection=True, export_tangents=True, export_skins=True,
    export_animations=True, export_force_sampling=True, export_optimize_animation_size=True, export_vertex_color="ACTIVE", export_all_vertex_colors=False,
    export_active_vertex_color_when_no_material=True, export_apply=False, export_yup=True, export_morph=False, export_image_format="NONE")
done("exported")
