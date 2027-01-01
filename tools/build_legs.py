"""Build the display legs: skin, the surface that fabric lies on, a distance field, and textures.

One adult leg from mid-thigh down; the game mirrors it for the other.
Usage: blender -b --addons bl_ext.user_default.mpfb --python-exit-code 1 -P tools/build_legs.py -- PACKS_DIR ASSETS_DIR surface|field|textures
PACKS_DIR holds the unpacked MakeHuman packs, see tools/setup_person.sh. tools/setup_legs.sh runs all three parts at once.
Coordinates in the files are metres: x to the side, y up from the sole, z forward. Numbers are little endian.
"""
import glob, os, sys, time
import bpy, bmesh
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from bl_ext.user_default.mpfb.services.humanservice import HumanService
from bl_ext.user_default.mpfb.services.targetservice import TargetService

PACKS, OUT, PART = sys.argv[sys.argv.index("--") + 1:]
began = time.time()
CUT = 0.60
# The part of the body's texture that holds this leg: low corner and size.
UV_LOW, UV_SIZE = np.array([0.192, -0.004]), np.array([0.450, 0.382])
ROWS, ANGLES = 512, 256
CELL, FAR = 0.004, 0.032


def done(what): print(f"{time.time() - began:5.1f} s  {what}", flush=True)


# ---------------------------------------------------------------- anatomy
# The base model is a smooth tube. Everything here is placed by hand on this one model, in metres.

# The middle of the leg by height.
HEIGHTS = np.array([0.02, 0.06, 0.10, 0.18, 0.26, 0.34, 0.42, 0.46, 0.50, 0.54, 0.58, 0.66])
MIDDLE = np.array([0.176, 0.175, 0.172, 0.170, 0.164, 0.157, 0.150, 0.140, 0.130, 0.122, 0.117, 0.108])
# Toes: middle at the base, middle at the tip (x, z), where the nail begins and ends, half its width.
TOES = np.array([
    (0.151, 0.150, 0.1495, 0.198, 0.1835, 0.1965, 0.0078), (0.163, 0.155, 0.168, 0.197, 0.1905, 0.1975, 0.0043),
    (0.176, 0.150, 0.182, 0.189, 0.1830, 0.1895, 0.0040), (0.190, 0.143, 0.196, 0.177, 0.1705, 0.1770, 0.0038), (0.202, 0.135, 0.2085, 0.161, 0.1545, 0.1605, 0.0034)])
VEINS = [  # Points on the skin, thickness, how clearly it shows.
    ([(0.150, 0.045, 0.125), (0.160, 0.052, 0.108), (0.172, 0.052, 0.105), (0.185, 0.045, 0.108), (0.196, 0.034, 0.105)], 0.0011, 1.0),
    ([(0.150, 0.045, 0.125), (0.146, 0.055, 0.095), (0.148, 0.075, 0.065), (0.146, 0.10, 0.040), (0.142, 0.16, 0.030), (0.130, 0.24, 0.030), (0.112, 0.33, 0.020), (0.104, 0.42, 0.010)], 0.0012, 0.8),
    ([(0.196, 0.034, 0.105), (0.200, 0.045, 0.070), (0.202, 0.060, 0.035)], 0.0010, 0.7),
    ([(0.164, 0.053, 0.107), (0.170, 0.036, 0.135), (0.171, 0.030, 0.150)], 0.0008, 0.8), ([(0.186, 0.045, 0.108), (0.186, 0.032, 0.132), (0.184, 0.028, 0.143)], 0.0008, 0.7),
    ([(0.160, 0.052, 0.108), (0.166, 0.068, 0.082), (0.158, 0.085, 0.062), (0.160, 0.12, 0.052)], 0.0009, 0.6),
    ([(0.160, 0.28, -0.035), (0.150, 0.36, -0.040), (0.147, 0.43, -0.030), (0.140, 0.49, -0.008), (0.120, 0.56, -0.005)], 0.0014, 0.55),
    ([(0.112, 0.33, 0.020), (0.125, 0.36, -0.020), (0.147, 0.42, -0.030)], 0.0010, 0.45),
]


def smoothstep(a, b, x): t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)


def bump(p, c, r): return np.exp(-0.5 * (((p - np.array(c, "f4")) / np.array(r, "f4")) ** 2).sum(-1))


def path_distance(p, points):
    """Distance to a line through these points, and how far along it, 0 to 1."""
    points = np.array(points, "f4"); far, share = np.full(p.shape[:-1], 9.0, "f4"), np.zeros(p.shape[:-1], "f4")
    for k in range(len(points) - 1):
        a, d = points[k], points[k + 1] - points[k]; t = np.clip(((p - a) @ d) / (d @ d), 0, 1); q = np.linalg.norm(p - a - t[..., None] * d, axis=-1)
        share = np.where(q < far, (k + t) / (len(points) - 1), share); far = np.minimum(q, far)
    return far, share


GRAINS = np.random.default_rng(11).standard_normal((32, 32, 32)).astype("f4")
def cloud(p, size, shift=0.0):
    """Smooth noise in space, so it has no seams."""
    q = p / size + 100 + shift; i = np.floor(q).astype(int); f = (q - i).astype("f4"); f = f * f * (3 - 2 * f); out = 0
    for k in range(8):
        d = np.array([k & 1, k >> 1 & 1, k >> 2]); w = np.where(d == 1, f, 1 - f).prod(-1); j = (i + d) % 32; out = out + w * GRAINS[j[..., 0], j[..., 1], j[..., 2]]
    return out


def shape(p, n):
    """Bones, muscles and tendons: how far the surface moves outward."""
    x, y, z = p[..., 0] - np.interp(p[..., 1], HEIGHTS, MIDDLE), p[..., 1], p[..., 2]
    front, back = smoothstep(0.1, 0.6, n[..., 2]), smoothstep(0.1, 0.6, -n[..., 2])
    at = lambda cx, cy, rx, ry: np.exp(-0.5 * (((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2))
    # The kneecap is a flat shield with a soft edge, hollow on both sides, held by a tendon that ends in a knob.
    shield = np.hypot(x / 0.0235, (y - 0.478 + 0.25 * np.abs(x)) / 0.027)
    h = front * (0.0030 * (1 - smoothstep(0.30, 1.45, shield))
        - 0.0022 * at(-0.036, 0.468, 0.011, 0.022) - 0.0020 * at(0.036, 0.468, 0.011, 0.022)
        - 0.0013 * at(-0.018, 0.440, 0.008, 0.011) - 0.0013 * at(0.018, 0.440, 0.008, 0.011)
        + 0.0016 * np.exp(-0.5 * (x / 0.007) ** 2) * smoothstep(0.41, 0.425, y) * (1 - smoothstep(0.445, 0.460, y))
        + 0.0026 * at(0.0, 0.414, 0.010, 0.010) - 0.0018 * at(0.0, 0.525, 0.022, 0.014)
        + 0.0045 * at(-0.030, 0.528, 0.016, 0.024) + 0.0030 * at(0.033, 0.552, 0.015, 0.032))
    # The edge of the shin, flat bone inside of it and muscle outside.
    shin = smoothstep(0.10, 0.17, y) * (1 - smoothstep(0.37, 0.41, y))
    h += front * shin * (0.0018 * np.exp(-0.5 * ((x + 0.006) / 0.0055) ** 2) - 0.0016 * np.exp(-0.5 * ((x + 0.022) / 0.009) ** 2)
        + 0.0022 * np.exp(-0.5 * ((x - 0.013) / 0.010) ** 2) * smoothstep(0.17, 0.30, y))
    # Two heads of the calf, the inner one longer, and the tendons behind the knee.
    h += back * (0.0040 * at(-0.021, 0.350, 0.014, 0.038) + 0.0032 * at(0.021, 0.362, 0.014, 0.034) - 0.0020 * np.exp(-0.5 * (x / 0.006) ** 2) * smoothstep(0.27, 0.32, y) * (1 - smoothstep(0.40, 0.44, y))
        - 0.0022 * at(-0.018, 0.272, 0.018, 0.014) - 0.0018 * at(0.018, 0.288, 0.018, 0.014)
        + (0.0034 * np.exp(-0.5 * ((x + 0.030) / 0.006) ** 2) + 0.0034 * np.exp(-0.5 * ((x - 0.032) / 0.006) ** 2) - 0.0036 * np.exp(-0.5 * (x / 0.016) ** 2)) * np.exp(-0.5 * ((y - 0.495) / 0.030) ** 2))
    # Ankle bones, the inner one higher and further forward, and hollows beside the heel tendon.
    h += 0.0052 * bump(p, (0.147, 0.086, 0.022), (0.012, 0.0105, 0.0095)) + 0.0058 * bump(p, (0.200, 0.072, 0.010), (0.012, 0.0115, 0.0085))
    h -= 0.0045 * (bump(p, (0.152, 0.088, -0.002), (0.012, 0.022, 0.0065)) + bump(p, (0.193, 0.085, -0.006), (0.012, 0.024, 0.0065)))
    h -= 0.0018 * bump(p, (0.203, 0.055, 0.020), (0.010, 0.007, 0.014)) + 0.0014 * bump(p, (0.146, 0.066, 0.026), (0.010, 0.006, 0.012))
    # Tendons fan out over the foot, with hollows between them.
    top = smoothstep(0.25, 0.7, n[..., 1]) * smoothstep(0.045, 0.075, z)
    q = p[..., [0, 2]]
    for k, t in enumerate(TOES):
        root = np.array([0.166 + 0.004 * k, 0.062]); knuckle = root + (t[:2] - root) * 0.93
        far, share = path_distance(q, [root, knuckle, t[:2] + (t[2:4] - t[:2]) * 0.35])
        clear = smoothstep(0.0, 0.25, share) * (1 - smoothstep(0.75, 1.0, share))
        h += top * clear * (0.0005 if k else 0.0009) * np.exp(-0.5 * (far / 0.0024) ** 2)
        h += top * 0.0011 * np.exp(-0.5 * (((q - t[:2] + (t[:2] - root) * 0.10) / 0.0055) ** 2).sum(-1))
        if k < 4:
            between = (t[:2] + TOES[k + 1, :2]) / 2
            far, share = path_distance(q, [root + 0.45 * (between - root), between - (between - root) * 0.10])
            h -= top * 0.0006 * np.exp(-0.5 * (far / 0.0042) ** 2) * np.sin(np.pi * np.clip(share, 0.02, 0.98))
        # The joint in the middle of each toe.
        joint = t[:2] + (t[2:4] - t[:2]) * (0.42 if k else 0.45)
        h += top * 0.0007 * np.exp(-0.5 * (((q - joint) / np.array([t[6], 0.0035])) ** 2).sum(-1))
    # Nothing alive is perfectly even.
    return h + 0.0005 * cloud(p, 0.045) + 0.00007 * cloud(p, 0.015, 7)


def veins(p):
    """How clearly a vein shows at each point."""
    bent = p + 0.0032 * np.stack([cloud(p, 0.017, k * 9.0) for k in range(3)], -1); out = np.zeros(p.shape[:-1], "f4")
    for points, thick, clear in VEINS:
        far, _ = path_distance(bent, points); out = np.maximum(out, clear * np.exp(-0.5 * (far / thick) ** 2))
    return out


def nails(p, n):
    """1 on a nail; then how far along it, and how far to its side, -1 to 1."""
    on, along, aside = (np.zeros(p.shape[:-1], "f4") for _ in range(3))
    for bx, bz, tx, tz, start, end, half in TOES:
        lean = (tx - bx) / (tz - bz); s = (p[..., 0] - tx - (p[..., 2] - tz) * lean) / half; t = (p[..., 2] - start) / (end - start)
        # Rounded at the root.
        edge = np.maximum(np.abs(s), 0) ** 3 + np.clip(0.45 - t, 0, 1) ** 3 * 7
        m = (1 - smoothstep(0.88, 1.06, edge)) * smoothstep(0.0, 0.25, n[..., 1]) * (p[..., 1] < 0.04)
        along, aside = np.where(m > on, t, along), np.where(m > on, s, aside); on = np.maximum(on, m)
    return on, along, aside


def tone(p, n):
    """Colour of the skin, as light comes back from it: a base, less what blood and pigment take."""
    x, y, z = p[..., 0] - np.interp(p[..., 1], HEIGHTS, MIDDLE), p[..., 1], p[..., 2]
    front, sole = smoothstep(0.0, 0.6, n[..., 2]), smoothstep(0.1, 0.7, -n[..., 1]) * (1 - smoothstep(0.012, 0.03, y))
    toe = smoothstep(0.150, 0.190, z + (p[..., 0] - 0.15) * 0.45)
    blood = 0.060 * cloud(p, 0.030) + 0.055 * cloud(p, 0.013, 3) + 0.035 * cloud(p, 0.006, 5)
    # A faint net, as on cool skin.
    blood += 0.070 * np.exp(-0.5 * (cloud(p, 0.011, 13) / 0.22) ** 2) * smoothstep(-0.3, 0.9, cloud(p, 0.05, 17))
    blood += 0.15 * front * np.exp(-0.5 * ((x / 0.026) ** 2 + ((y - 0.475) / 0.030) ** 2)) * (1 + 0.5 * cloud(p, 0.008, 21))
    blood += 0.16 * toe + 0.18 * sole + 0.14 * bump(p, (0.17, 0.02, -0.02), (0.04, 0.020, 0.020)) + 0.10 * (bump(p, (0.147, 0.086, 0.022), (0.012, 0.012, 0.012)) + bump(p, (0.200, 0.072, 0.010), (0.012, 0.012, 0.012)))
    pigment = 0.075 * cloud(p, 0.055, 23) + 0.025 * cloud(p, 0.016, 27) + 0.07 * front * np.exp(-0.5 * ((x / 0.028) ** 2 + ((y - 0.475) / 0.033) ** 2)) - 0.12 * sole
    for t in TOES:  # Darker over the joints of the toes.
        joint = t[:2] + (t[2:4] - t[:2]) * 0.43; pigment = pigment + 0.10 * smoothstep(0.3, 0.8, n[..., 1]) * np.exp(-0.5 * (((p[..., [0, 2]] - joint) / np.array([t[6], 0.004])) ** 2).sum(-1))
    color = np.array([0.510, 0.292, 0.200], "f4") * np.exp(-blood[..., None] * np.array([0.18, 1.0, 0.75], "f4") - pigment[..., None] * np.array([0.45, 0.85, 1.25], "f4"))
    # Veins lie deep: they take red light and leave blue and green.
    color = color * (1 - veins(p)[..., None] * np.array([0.24, 0.07, 0.02], "f4"))
    on, along, _ = nails(p, n)
    plate = np.array([0.57, 0.335, 0.265], "f4") * (1 + 0.16 * np.exp(-((along - 0.08) / 0.16) ** 2))[..., None]
    plate = plate + (np.array([0.66, 0.58, 0.48], "f4") - plate) * smoothstep(0.90, 0.97, along)[..., None]
    return color + (plate - color) * on[..., None]


def encode(c): c = np.clip(c, 0, 1); return np.where(c < 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-6) ** (1 / 2.4) - 0.055).astype("f4")


for o in list(bpy.data.objects): bpy.data.objects.remove(o)
macro = TargetService.get_default_macro_info_dict()
macro.update(gender=0.15, age=0.5, muscle=0.6, weight=0.45, height=0.55, proportions=0.8)
body = HumanService.create_human(macro_detail_dict=macro)
TargetService.bake_targets(body)
groups = {g.index: g.name for g in body.vertex_groups}
bm = bmesh.new(); bm.from_mesh(body.data); bm.verts.ensure_lookup_table()
drop = [v for v, d in zip(bm.verts, body.data.vertices)
        if v.co.z > CUT + 0.06 or v.co.x < 0 or abs(v.co.x) > 0.3 or not any(groups[g.group] == "body" and g.weight > 0.5 for g in d.groups)]
bmesh.ops.delete(bm, geom=drop, context="VERTS")
leg = bpy.data.meshes.new("leg"); bm.to_mesh(leg); bm.free()
ob = bpy.data.objects.new("leg", leg); bpy.context.collection.objects.link(ob); bpy.context.view_layer.objects.active = ob
m = ob.modifiers.new("Smooth", "SUBSURF"); m.levels = 3; m.uv_smooth = "PRESERVE_BOUNDARIES"
bpy.ops.object.modifier_apply(modifier=m.name)
raw_at = np.array([v.co for v in leg.vertices], "f4"); raw_n = np.array([v.normal for v in leg.vertices], "f4")
turned = lambda c: np.stack([c[:, 0], c[:, 2], -c[:, 1]], -1)
leg.vertices.foreach_set("co", (raw_at + raw_n * shape(turned(raw_at), turned(raw_n))[:, None]).astype("f4").ravel()); leg.update()
bm = bmesh.new(); bm.from_mesh(leg)
bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, CUT), plane_no=(0, 0, 1), clear_outer=True)
bmesh.ops.triangulate(bm, faces=bm.faces[:])
bm.to_mesh(leg)
skin_faces = len(leg.polygons)
rim = [e for e in bm.edges if e.is_boundary]
assert all(abs(v.co.z - CUT) < 1e-4 for e in rim for v in e.verts), "the leg has another opening"
closed = bmesh.ops.contextual_create(bm, geom=rim)["faces"]; bmesh.ops.triangulate(bm, faces=closed)
bm.verts.ensure_lookup_table()

point = lambda c: np.stack([c[..., 0], c[..., 2], -c[..., 1]], -1)
P = point(np.array([v.co for v in bm.verts]))
tris = np.array([[v.index for v in f.verts] for f in bm.faces])
# The lid must face up, or inside and outside change places near it.
for t in tris[skin_faces:]:
    if np.cross(P[t[1]] - P[t[0]], P[t[2]] - P[t[0]])[1] < 0: t[1], t[2] = t[2], t[1]
solid = BVHTree.FromPolygons([Vector(p) for p in P], tris.tolist())
P0 = point(np.array([v.co for v in leg.vertices])); N0 = point(np.array([v.normal for v in leg.vertices]))
F0 = np.array([p.vertices[:] for p in leg.polygons]); raw = leg.uv_layers[0].data
UV0 = np.array([[raw[l].uv[:] for l in p.loop_indices] for p in leg.polygons])
UV0 = (UV0 - UV_LOW) / UV_SIZE; UV0[..., 1] = 1 - UV0[..., 1]
assert UV0.min() >= 0 and UV0.max() <= 1, (UV0.min((0, 1)), UV0.max((0, 1)))
done(f"{skin_faces} triangles, box {P.min(0)} {P.max(0)}")


def smooth(a, sigma, axis=0, wrap=False):
    r = int(3 * sigma) + 1; k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma) ** 2); k /= k.sum()
    a = np.moveaxis(a, axis, 0); b = np.concatenate([a[-r:], a, a[:r]] if wrap else [np.repeat(a[:1], r, 0), a, np.repeat(a[-1:], r, 0)])
    return np.moveaxis(sum(w * b[i:len(b) - 2 * r + i] for i, w in enumerate(k)), 0, axis)


def photo():
    img = bpy.data.images.load(glob.glob(f"{PACKS}/system/skins/young_caucasian_female/*.png")[0]); w, h = img.size
    a = np.empty(w * h * 4, "f4"); img.pixels.foreach_get(a)
    return a.reshape(h, w, 4)[..., :3]


def field():
    side = Vector((0.1234, 0.0567, 1)).normalized()
    low = P.min(0) - FAR + CELL; size = np.ceil((P.max(0) + FAR - CELL - low) / CELL).astype(int) + 1
    out = np.empty(size[::-1], "f4")
    for k in range(size[2]):
        for j in range(size[1]):
            for i in range(size[0]):
                q = Vector(low + CELL * np.array([i, j, k])); hit = solid.find_nearest(q, FAR)
                if hit[0] is None: out[k, j, i] = np.nan; continue
                # Whether a point is inside: a ray from it leaves an odd number of times. Normals mislead at the rim.
                at, crossed = q, 0
                while (cross := solid.ray_cast(at, side))[0] is not None: at = cross[0] + side * 1e-6; crossed += 1
                out[k, j, i] = -hit[3] if crossed % 2 else hit[3]
    # Out of reach: inside the thick thigh, or outside.
    for k, j in np.ndindex(out.shape[:2]):
        row, last = out[k, j], FAR
        for i in range(len(row)):
            if np.isnan(row[i]): row[i] = np.copysign(FAR, last)
            last = row[i]
    assert max(np.abs(np.diff(out, axis=k)).max() for k in range(3)) < CELL * 1.7, "the field has holes"
    with open(f"{OUT}/objects/leg_field.bin", "wb") as f:
        f.write(np.array(size, "<u4").tobytes() + np.array([*low, CELL, FAR], "<f4").tobytes())
        f.write(np.round(np.clip(out / FAR, -1, 1) * 127).astype("i1").tobytes())
    done(f"field {size}, {(out < 0).mean():.0%} inside")


def surface():
    # Bare skin. Corners with the same point and texture place are shared.
    key = np.concatenate([F0.reshape(-1, 1), np.round(UV0.reshape(-1, 2) * 1e5).astype(int)], 1)
    _, first, index = np.unique(key, axis=0, return_index=True, return_inverse=True)
    v = F0.reshape(-1)[first]; normals = N0 / np.linalg.norm(N0, axis=1, keepdims=True)
    # At the cut the surface should not lean outward because half its neighbours are missing.
    data = np.concatenate([P0[v], normals[v], UV0.reshape(-1, 2)[first]], 1).astype("<f4")
    lid = P[tris[skin_faces:]].reshape(-1, 3).astype("<f4")
    with open(f"{OUT}/objects/leg_skin.bin", "wb") as f:
        f.write(np.array([len(data), index.size, len(lid)], "<u4").tobytes() + data.tobytes() + index.astype("<u4").tobytes() + lid.tobytes())
    done(f"skin {len(data)} points")

    # A path down the shin, around the ankle and along the foot. Slices across it fan out from a point before the ankle.
    turn_y, turn_z = 0.115, 0.086
    def middle(axis, at, others):
        near = P0[np.abs(P0[:, axis] - at) < 0.008]
        near = near[near[:, 1] < turn_y] if axis == 2 else near
        return [(near[:, k].min() + near[:, k].max()) / 2 for k in others]
    tip = P0[:, 2].max()
    ankle, foot = middle(1, turn_y, (0, 2)), middle(2, turn_z, (0, 1))
    r0, r1 = turn_z - ankle[1], turn_y - foot[1]
    path = []
    for y in np.linspace(CUT, turn_y, 400, endpoint=False):
        x, z = middle(1, y, (0, 2)); path.append((x, y, z, 0.0))
    for a in np.linspace(0, np.pi / 2, 160, endpoint=False):
        t = a / (np.pi / 2); r = r0 + (r1 - r0) * t
        path.append((ankle[0] + (foot[0] - ankle[0]) * t, turn_y - r * np.sin(a), turn_z - r * np.cos(a), a))
    for z in np.linspace(turn_z, tip + 0.0025, 160):
        x, y = middle(2, min(z, tip - 0.004), (0, 1)); path.append((x, y, z, np.pi / 2))
    path = np.array(path); path[:, :3] = smooth(path[:, :3], 6)
    # Rows evenly spaced along the path.
    far = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path[:, :3], axis=0), axis=1))])
    path = np.stack([np.interp(np.linspace(0, far[-1], ROWS), far, path[:, k]) for k in range(4)], 1)

    angle = np.arange(ANGLES) / ANGLES * 2 * np.pi
    reach = np.full((ROWS, ANGLES), np.nan)
    for j, (x, y, z, a) in enumerate(path):
        c = np.array([x, y, z]); front = np.array([0, np.sin(a), np.cos(a)])
        for i, s in enumerate(angle):
            d = np.array([np.sin(s), 0, 0]) + front * np.cos(s); start = 0.13
            if a > 0 and np.cos(s) > 0.05: start = min(start, np.hypot(y - turn_y, z - turn_z) / np.cos(s) if a < 1.57 else 0.10)
            hit = solid.ray_cast(Vector(c + d * start), Vector(-d), start)
            if hit[0] is None or hit[2] >= skin_faces: continue
            reach[j, i] = start - hit[3]
    print("missed", np.isnan(reach).mean())
    for j in range(ROWS):
        bad = np.isnan(reach[j])
        if bad.all(): reach[j] = reach[j - 1]; continue
        reach[j] = np.interp(angle, angle[~bad], reach[j][~bad], period=2 * np.pi)
    # Fabric spans hollows, such as those between the toes: take the convex outline of each slice.
    ring = np.stack([np.sin(angle), np.cos(angle)], 1); tight = np.empty_like(reach)
    for j in range(ROWS):
        pts = ring * reach[j][:, None]
        # Distance of the outline's tangent in every direction, then the nearest tangent along each ray.
        support = (ring @ pts.T).max(1); facing = ring @ ring.T
        tight[j] = np.where(facing > 0.02, support[None] / np.maximum(facing, 0.02), np.inf).min(1)
    # Toes are round and the drawn fabric is made of flat pieces: leave them room.
    wide = np.max([tight[np.clip(np.arange(ROWS) + k, 0, ROWS - 1)] for k in range(-5, 6)], 0) + 0.0006
    toes = np.clip((path[:, 2] - tip + 0.075) / 0.02, 0, 1)[:, None]; tight = tight + (np.maximum(wide, tight) - tight) * toes
    # Rounded lengthwise, but never inside the skin.
    soft = smooth(smooth(tight, 5), 1.5, 1, True)
    for _ in range(6): soft = smooth(np.maximum(soft, tight), 2)
    soft = np.maximum(soft, tight)
    # The tip closes over the longest toe.
    left = np.linspace(1, 0, ROWS) * far[-1]; soft *= np.sqrt(np.clip(1 - (1 - np.clip(left / 0.004, 0, 1)) ** 2, 0.0004, 1))[:, None]
    front = np.stack([np.zeros(ROWS), np.sin(path[:, 3]), np.cos(path[:, 3])], 1)
    at = path[:, None, :3] + soft[..., None] * (np.sin(angle)[None, :, None] * np.array([1, 0, 0]) + np.cos(angle)[None, :, None] * front[:, None])
    assert np.isfinite(at).all()
    # The colour of the skin by angle and length, for what shines through fabric.
    by_angle, by_row = np.roll(at, -1, 1) - np.roll(at, 1, 1), np.gradient(at, axis=0); out = np.cross(by_row, by_angle); out /= np.maximum(np.linalg.norm(out, axis=-1, keepdims=True), 1e-9)
    under = encode(tone(at, out))
    img = bpy.data.images.new("under", ANGLES, ROWS); img.colorspace_settings.name = "Non-Color"
    full = np.ones((ROWS, ANGLES, 4), "f4"); full[..., :3] = np.clip(under, 0, 1); img.pixels.foreach_set(full[::-1].ravel())
    img.filepath_raw = f"{OUT}/textures/leg_under.jpg"; img.file_format = "JPEG"; img.save(quality=95)
    with open(f"{OUT}/objects/leg_surface.bin", "wb") as f:
        f.write(np.array([ANGLES, ROWS], "<u4").tobytes() + at.astype("<f4").tobytes())
    done(f"surface {far[-1]:.3f} m long, hollows bridged up to {(tight - reach).max() * 1000:.0f} mm")


def laid_out(W, H):
    """Where each texel lies on the leg, and which way its skin faces. Also which texels are in use."""
    at, out = np.zeros((H, W, 3), "f4"), np.zeros((H, W, 3), "f4"); used = np.zeros((H, W), bool)
    q = UV0 * [W, H]; steps = np.clip(np.ceil(np.linalg.norm(q - np.roll(q, 1, 1), axis=2).max(1) * 1.7), 2, 60).astype(int)
    for m in np.unique(steps):
        c = np.array([(i, j) for i in range(m + 1) for j in range(m + 1 - i)], "f4") / m; k = np.concatenate([c, 1 - c.sum(1, keepdims=True)], 1); f = F0[steps == m]
        i = np.einsum("kc,tcd->tkd", k, q[steps == m]).astype(int).reshape(-1, 2).clip(0, [W - 1, H - 1]); cell = (i[:, 1], i[:, 0])
        at[cell] = np.einsum("kc,tcd->tkd", k, P0[f]).reshape(-1, 3); out[cell] = np.einsum("kc,tcd->tkd", k, N0[f]).reshape(-1, 3); used[cell] = True
    inside = used.copy()
    # Neighbours beyond the edge take the nearest value, or smaller versions of the picture would mix in nothing.
    for _ in range(24):
        for d, axis in ((1, 0), (-1, 0), (1, 1), (-1, 1)):
            new = np.roll(used, d, axis) & ~used; at[new] = np.roll(at, d, axis)[new]; out[new] = np.roll(out, d, axis)[new]; used |= new
    return at, out / np.maximum(np.linalg.norm(out, axis=-1, keepdims=True), 1e-6), used, inside


def fine(p, n):
    """Height of what is too small for the model, in metres."""
    x, y, z = p[..., 0] - np.interp(p[..., 1], HEIGHTS, MIDDLE), p[..., 1], p[..., 2]
    front, back = smoothstep(0.2, 0.7, n[..., 2]), smoothstep(0.2, 0.7, -n[..., 2]); wave = 0.0022 * cloud(p, 0.012, 31) + 0.0008 * cloud(p, 0.004, 33)
    # Loose skin wrinkles across the knee; it creases behind it, in front of the ankle and over the toes.
    folds = np.sin((y + wave * 1.6) * 2 * np.pi / 0.0052)
    h = 0.00011 * front * np.exp(-0.5 * ((x / 0.024) ** 2 + ((y - 0.490) / 0.022) ** 2)) * folds * (0.6 + 0.4 * cloud(p, 0.01, 35))
    crease = lambda v, width: -np.exp(-0.5 * (v / width) ** 2)
    h += 0.00016 * back * np.exp(-0.5 * (x / 0.030) ** 2) * (crease(y - 0.462 + wave - x * 0.10, 0.0009) + 0.7 * crease(y - 0.474 + wave + x * 0.08, 0.0008))
    h += 0.00012 * front * np.exp(-0.5 * (x / 0.018) ** 2) * (crease(y - 0.090 + wave, 0.0009) + 0.8 * crease(y - 0.0965 + wave, 0.0008))
    up = smoothstep(0.3, 0.8, n[..., 1])
    for t in TOES:
        lean = (t[2] - t[0]) / (t[3] - t[1]); joint = t[1] + (t[3] - t[1]) * 0.43; near = np.exp(-0.5 * ((p[..., 0] - t[0] - (z - t[1]) * lean) / t[6]) ** 2) * (y < 0.05)
        for k in (-1.3, 0, 1.2): h += 0.00013 * up * near * crease(z - joint - k * 0.0020 + wave * 0.35, 0.00065)
    h += 0.00030 * veins(p) * (1 - smoothstep(0.08, 0.14, y))
    on, along, aside = nails(p, n)
    # A nail is a smooth plate in a small groove.
    h = h * (1 - on) + on * 0.00025 - 0.00035 * np.exp(-((on - 0.35) / 0.25) ** 2) * (on > 0.02)
    return h, on


def tiled(size, count, rng):
    """Nearest and second nearest of scattered points, on a square that repeats. Distances in cells."""
    jit = rng.random((count, count, 2)).astype("f4"); yy, xx = (np.mgrid[0:size, 0:size].astype("f4") + 0.5) / size * count; ci, cj = yy.astype(int), xx.astype(int)
    near = np.full((size, size), 9.0, "f4"); second, key = near.copy(), np.zeros((size, size), int)
    for di in range(-1, 2):
        for dj in range(-1, 2):
            i, j = (ci + di) % count, (cj + dj) % count; d = np.hypot(yy - (ci + di + jit[i, j, 0]), xx - (cj + dj + jit[i, j, 1]))
            second = np.minimum(second, np.maximum(near, d)); key = np.where(d < near, i * count + j, key); near = np.minimum(near, d)
    return near, second, key


def save(name, a, quality=95):
    img = bpy.data.images.new(name, a.shape[1], a.shape[0]); img.colorspace_settings.name = "Non-Color"
    full = np.ones((*a.shape[:2], 4), "f4"); full[..., :3] = np.clip(a, 0, 1); img.pixels.foreach_set(full[::-1].ravel())
    img.filepath_raw = f"{OUT}/textures/leg_{name}.jpg"; img.file_format = "JPEG"; img.save(quality=quality)


def textures():
    W, H = 2048, 1664; rng = np.random.default_rng(5)
    p, n, used, inside = laid_out(W, H); done(f"laid out, {inside.mean():.0%} in use")
    color = np.zeros((H, W, 3), "f4"); height, nail = np.zeros((H, W), "f4"), np.zeros((H, W), "f4")
    # In strips, to keep memory low.
    for r in range(0, H, 208):
        s = slice(r, r + 208); m = used[s]; color[s][m] = tone(p[s][m], n[s][m]); h, on = fine(p[s][m], n[s][m]); height[s][m] = h; nail[s][m] = on
    done("painted")
    # Small, soft differences in brightness from a photo. It shows feet poorly, and its knees are far too red.
    a = photo(); h, w = a.shape[:2]
    x, y = (UV_LOW[0] + (np.arange(W) + 0.5) / W * UV_SIZE[0]) * w - 0.5, (UV_LOW[1] + (1 - (np.arange(H) + 0.5) / H) * UV_SIZE[1]) * h - 0.5
    grey = a.mean(-1); i, j = np.clip(np.floor(y).astype(int), 0, h - 2), np.clip(np.floor(x).astype(int), 0, w - 2); fy, fx = (y - i)[:, None], (x - j)[None]
    g = lambda di, dj: grey[np.ix_(i + di, j + dj)]
    grey = (g(0, 0) * (1 - fy) + g(1, 0) * fy) * (1 - fx) + (g(0, 1) * (1 - fy) + g(1, 1) * fy) * fx
    grey = np.where(inside, grey, grey[inside].mean()); wide = smooth(smooth(grey, 22), 22, 1)
    share = smoothstep(0.09, 0.15, p[..., 1]); color *= (1 + np.clip(grey / wide - 1, -0.05, 0.05) * share * 0.8)[..., None]
    # A few moles and many faint freckles.
    spots = rng.choice(np.flatnonzero((inside & (p[..., 1] > 0.05)).ravel()), 150); size = np.where(np.arange(150) < 9, rng.uniform(0.0007, 0.0013, 150), rng.uniform(0.0004, 0.0009, 150)); dark = np.where(np.arange(150) < 9, 0.75, rng.uniform(0.05, 0.16, 150))
    for k, r, d in zip(spots, size, dark):
        cy, cx = divmod(int(k), W); s = (slice(max(cy - 14, 0), cy + 15), slice(max(cx - 14, 0), cx + 15)); m = d * (1 - smoothstep(0.6, 1.3, np.linalg.norm(p[s] - p[cy, cx], axis=-1) / r))
        color[s] *= np.exp(-m[..., None] * np.array([0.7, 1.2, 1.6], "f4"))
    color[~used] = np.array([0.510, 0.292, 0.200])
    # Slopes in true proportion: heights and distances are both in metres.
    solid_part = inside & np.roll(inside, 1, 0) & np.roll(inside, -1, 0) & np.roll(inside, 1, 1) & np.roll(inside, -1, 1); slope = []
    for axis in (1, 0):
        step = np.linalg.norm(np.roll(p, -1, axis) - np.roll(p, 1, axis), axis=-1)
        slope.append(np.where(solid_part & (step > 1e-4) & (step < 0.004), (np.roll(height, -1, axis) - np.roll(height, 1, axis)) / np.maximum(step, 1e-4), 0).clip(-0.8, 0.8))
    normal = np.stack([-slope[0], slope[1], np.ones((H, W), "f4")], -1); normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    oily = np.zeros((H, W), "f4"); oily[used] = cloud(p[used], 0.020, 41) * 0.030 + cloud(p[used], 0.007, 43) * 0.025
    rough = np.clip(0.46 + oily, 0.36, 0.60); rough += (0.24 - rough) * nail
    save("diff", encode(color)); save("nor", normal * 0.5 + 0.5, 97); save("rough", np.repeat(rough[..., None], 3, 2)[::2, ::2])
    print("slopes", np.percentile(np.hypot(*slope)[inside], [50, 90, 99]).round(3)); done("skin")

    # What only shows up close: a square of 48 mm that repeats. Fine lines between cells of about half a millimetre and
    # one millimetre, and the mouths of hairs. Red and green are the slope, blue is how dark it is.
    S, across = 1024, 0.048
    height = np.zeros((S, S), "f4")
    for count, deep in ((48, 0.000020), (100, 0.000014)):
        near, second, _ = tiled(S, count, rng); height -= deep * np.exp(-((second - near) / 0.16) ** 2)
    near, _, key = tiled(S, 13, rng); mm = near / 13 * across * 1000; strong = rng.uniform(0.2, 1, 169).astype("f4")[key] * (rng.random(169) < 0.7)[key]
    height += strong * (0.000022 * np.exp(-(mm / 0.55) ** 2) - 0.000045 * np.exp(-(mm / 0.14) ** 2)); dark = 0.55 * strong * np.exp(-(mm / 0.20) ** 2) + 0.10 * strong * np.exp(-(mm / 0.6) ** 2)
    height = smooth(smooth(height, 0.8, 0, True), 0.8, 1, True); cell = across / S
    dx, dy = ((np.roll(height, -1, k) - np.roll(height, 1, k)) / (2 * cell) for k in (1, 0))
    print("fine slopes", np.percentile(np.hypot(dx, dy), [50, 90, 99]).round(3))
    save("pores", np.stack([0.5 - dx, 0.5 + dy, dark], -1), 97); done("pores")


{"field": field, "surface": surface, "textures": textures}[PART]()
