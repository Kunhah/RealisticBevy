//! The forest: terrain, and where every plant and rock stands. Only content; the drawing is done by the engine.
use crate::Stage;
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    gltf::{GltfLoaderSettings, GltfMesh},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::{f32::consts::TAU, sync::Arc};
use stillwood::{material::{card, leaves, solid}, prelude::*};
use stillwood_kit::{avian3d::prelude::Collider, prelude::Solids};

type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundExtension>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundExtension {
    #[texture(100)]
    #[sampler(101)]
    a_diff: Handle<Image>,
    #[texture(102)]
    a_nor: Handle<Image>,
    #[texture(103)]
    a_arm: Handle<Image>,
    #[texture(104)]
    b_diff: Handle<Image>,
    #[texture(105)]
    b_nor: Handle<Image>,
    #[texture(106)]
    b_arm: Handle<Image>,
}
impl MaterialExtension for GroundExtension {
    fn fragment_shader() -> ShaderRef { "shaders/ground.wesl".into() }
}

const PACKS: &[&str] = &[
    "fir_sapling_medium", "fern_02", "grass_medium_01", "grass_medium_02", "celandine_01", "rock_moss_set_01",
    "rock_moss_set_02", "boulder_01", "dead_tree_trunk", "dead_tree_trunk_02", "tree_stump_01",
    "dry_branches_medium_01", "bark_debris_01",
];

#[derive(Resource, Default)]
struct Packs(Vec<Handle<Gltf>>);

/// Texture sets as (file stem, has leaf cutout, third map suffix).
const SETS: &[(&str, bool, &str)] = &[
    ("fir_sapling_medium_branches", false, "arm"), ("fir_sapling_medium_twigs", true, "arm"),
    ("fir_impostor_a", true, ""), ("fir_impostor_b", true, ""), ("fir_impostor_c", true, ""),
    ("fern_02", true, "arm"), ("grass_medium_01", true, "arm"), ("grass_medium_02", true, "arm"),
    ("celandine_01", true, "arm"), ("rock_moss_set_01", false, "rough"), ("rock_moss_set_02", false, "rough"),
    ("boulder_01", false, "arm"), ("dead_tree_trunk", false, "arm"), ("dead_tree_trunk_02", false, "arm"),
    ("tree_stump_01", false, "arm"), ("dry_branches_medium_01", false, "arm"), ("bark_debris_01", false, "arm"),
    ("forest_leaves_02", false, "arm"), ("forrest_ground_01", false, "arm"),
];

#[derive(Resource, Default)]
struct Sets(HashMap<&'static str, Maps>);

pub struct ForestPlugin;
impl Plugin for ForestPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default())
            .init_resource::<Packs>()
            .init_resource::<Sets>()
            .add_systems(Startup, (load, load_textures, load_hiker.run_if(|s: Res<Style>| *s == Style::Photo), draw_hiker.run_if(|s: Res<Style>| *s == Style::Anime)))
            .add_systems(Update, (build.run_if(in_state(Stage::Loading)), (grow, dress).chain().run_if(in_state(Stage::Running)), reload))
            .add_systems(PostUpdate, stillwood::textures::touch::<GroundMaterial>);
    }
}

/// Hot reload: a changed model file means building the library again.
fn reload(mut changed: MessageReader<AssetEvent<Gltf>>, stage: Res<State<Stage>>, mut next: ResMut<NextState<Stage>>, mut refresh: MessageWriter<LevelRefresh>, packs: Res<Packs>) {
    if *stage.get() == Stage::Running && changed.read().any(|e| matches!(e, AssetEvent::Modified { id } if packs.0.iter().any(|p| p.id() == *id))) {
        info!("a model file changed");
        next.set(Stage::Loading);
        refresh.write_default();
    }
}

fn load_textures(mut sets: ResMut<Sets>, mut textures: Textures) {
    for &(stem, cutout, third) in SETS {
        let picture = stem.contains("impostor");
        let mut open = |suffix: &str, png: bool, kind| textures.load(format!("textures/{stem}_{suffix}.{}", if png { "png" } else { "jpg" }), kind);
        // Pictures of whole trees would swell into blobs if they kept their area, so only leaves do.
        let color = open("diff", cutout, if cutout && !picture { Kind::Leaves } else { Kind::Color });
        let normal = Some(open("nor_gl", picture, Kind::Data));
        let rough = (!picture).then(|| open(third, false, Kind::Data));
        sets.0.insert(stem, Maps { color, normal, rough, occlusion: third == "arm" });
    }
}

pub const HIKER: &str = "objects/hiker.glb";

/// The person on the trail, made by `tools/build_person.py`.
fn load_hiker(mut characters: ResMut<Characters>, mut materials: ResMut<Assets<BodyMaterial>>, mut textures: Textures) {
    let mut material = |name: &str, tissue: Tissue, tint: u32, texture: &str, maps: &[&str]| {
        let mut open = |map: &str, end: &str, kind| textures.load(format!("textures/hiker_{texture}_{map}.{end}"), kind);
        let color = open("diff", if let Tissue::Hair | Tissue::FineHair = tissue { "png" } else { "jpg" }, Kind::Color);
        let mut open = |map: &str| maps.contains(&map).then(|| open(map, "jpg", Kind::Data));
        let (normal, arm) = (open("nor"), open("arm"));
        let maps = Maps { color, normal, occlusion: arm.is_some(), rough: arm.or_else(|| open("rough")) };
        let [_, r, g, b] = tint.to_be_bytes();
        (name.to_string(), materials.add(body(tissue, &maps, Color::srgb_u8(r, g, b))))
    };
    // Warm colours, to stand out from all the green.
    let materials = [
        material("skin", Tissue::Skin, 0xfff1e2, "skin", &["rough"]),
        material("eye", Tissue::Eye, 0xffffff, "eye", &[]),
        material("hair", Tissue::Hair, 0x8a5a3c, "hair", &[]),
        material("brow", Tissue::Hair, 0x7d5236, "hair", &[]),
        material("lash", Tissue::FineHair, 0x5a4034, "lash", &[]),
        material("jacket", Tissue::Cloth, 0xd9743a, "cloth", &["nor", "arm"]),
        material("shirt", Tissue::Cloth, 0xfff0cf, "cloth", &["nor", "arm"]),
        material("jeans", Tissue::Cloth, 0x4d6e8c, "cloth", &["nor", "arm"]),
        material("boots", Tissue::Cloth, 0x8f5c3a, "boots", &[]),
    ].into_iter().collect();
    characters.0.insert(HIKER.into(), Character { materials, shadowless: vec!["brow".into(), "lash".into()], ..default() });
}

fn hex(c: u32) -> Color {
    let [_, r, g, b] = c.to_be_bytes();
    Color::srgb_u8(r, g, b)
}

/// The same person as an anime character, made by `tools/build_anime.py`.
fn draw_hiker(mut characters: ResMut<Characters>, mut materials: ResMut<Assets<ToonMaterial>>, mut textures: Textures) {
    let face = textures.load("textures/anime_face.png".to_string(), Kind::Color);
    // The second colour multiplies the first where light does not reach.
    let mut add = |name: &str, ink: Ink, color: u32, shade: u32| {
        let m = ToonMaterial::new(ink, hex(color), hex(shade));
        (name.to_string(), materials.add(if ink == Ink::Face { m.picture(face.clone()) } else { m }))
    };
    let toon = [
        add("face", Ink::Face, 0xffffff, 0xf0b4aa), add("skin", Ink::Skin, 0xffe0cc, 0xf0b4aa), add("hair", Ink::Hair, 0x9a5a38, 0xa06a78),
        add("jacket", Ink::Cloth, 0xf58a3c, 0xc87884), add("shirt", Ink::Cloth, 0xfff8ea, 0xb8bcdc), add("jeans", Ink::Cloth, 0x4a78b0, 0x9a92c0),
        add("boots", Ink::Cloth, 0x9a6240, 0xa88090),
    ].into_iter().collect();
    let line = Some(materials.add(ToonMaterial::line(hex(0x3a1c1c), 0.0026)));
    characters.0.insert(HIKER.into(), Character { toon, line, file: Some("objects/hiker_anime.glb".into()), ..default() });
}

/// Tones for each set of textures.
fn paint(set: &str) -> Paint {
    let tones = |light, mid, shade| Paint::new(hex(light), hex(mid), hex(shade));
    match set {
        "fir_sapling_medium_twigs" | "fir_impostor" => tones(0x9ccb4e, 0x3f8f4a, 0x1d5250).glow(0.5),
        "fern_02" => tones(0xb4dc50, 0x55a63e, 0x21685a).glow(0.5),
        "grass_medium_01" | "grass_medium_02" => tones(0xb8dc58, 0x74b440, 0x2c7a58).flat(0.75).glow(0.35),
        "celandine_01" => tones(0xc8e060, 0x62b048, 0x2a7458).texture(0.45).flat(0.6),
        "fir_sapling_medium_branches" => tones(0xb88a62, 0x7a5648, 0x46384c),
        s if s.starts_with("dead_tree") || s.starts_with("tree_stump") => tones(0xd0a878, 0x94694e, 0x4c4058).texture(0.12),
        s if s.starts_with("dry_") || s.starts_with("bark_") => tones(0xb88e64, 0x80604c, 0x4c4258),
        _ => tones(0xd8d4bc, 0x9a9c94, 0x56648a).texture(0.10),
    }
}

/// Sun shafts for drawn colours, which have no exposure to bring them into range.
pub fn anime_air() -> Air { Air { density: 0.0016, color: Vec3::new(1.0, 0.93, 0.74) * 0.24, sky: Vec3::new(1700.0, 2900.0, 3500.0), ..default() } }

fn load(mut packs: ResMut<Packs>, server: Res<AssetServer>) {
    packs.0 = PACKS.iter().map(|p| {
        server.load_builder()
            .with_settings(|s: &mut GltfLoaderSettings| s.load_meshes = RenderAssetUsages::MAIN_WORLD)
            .load(format!("models/{p}.glb"))
    }).collect();
}

// ---------------------------------------------------------------- noise and terrain

struct Rng(u64);
impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.unit() }
    fn pick(&mut self, n: usize) -> usize { ((self.unit() * n as f32) as usize).min(n - 1) }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

fn noise(p: Vec2) -> f32 {
    let (i, f) = (p.floor(), p - p.floor());
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (x, y) = (i.x as i32, i.y as i32);
    let row = |y| hash(x, y) + (hash(x + 1, y) - hash(x, y)) * u.x;
    row(y) + (row(y + 1) - row(y)) * u.y
}

fn fbm(p: Vec2) -> f32 {
    (noise(p) + 0.5 * noise(p * 2.03 + 17.0) + 0.25 * noise(p * 4.1 + 43.0)) / 1.75
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn path_x(z: f32) -> f32 {
    2.2 * (z * 0.11).sin() + 0.8 * (z * 0.23 + 1.0).sin()
}

/// 1 on the trail, 0 away from it, with a ragged edge.
fn trail(p: Vec2) -> f32 {
    let edge = 0.65 + 0.5 * noise(p * 0.9);
    1.0 - smoothstep(edge * 0.5, edge * 1.5, (p.x - path_x(p.y)).abs())
}

pub fn height(x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let off_trail = 1.0 - trail(p);
    let hills = (fbm(p * 0.035 + 5.0) - 0.5) * 5.0 * smoothstep(1.0, 16.0, (x - path_x(z)).abs());
    let bumps = (fbm(p * 0.45) - 0.5) * 0.42 * (0.25 + 0.75 * off_trail) + (noise(p * 2.7) - 0.5) * 0.06;
    // A rim hides the edge of the world behind trees.
    hills + bumps + off_trail * 0.10 + 7.0 * smoothstep(40.0, 72.0, p.length())
}

fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.12;
    Vec3::new(height(x - e, z) - height(x + e, z), 2.0 * e, height(x, z - e) - height(x, z + e)).normalize()
}

/// `contacts` lists position, radius and strength of the shade around objects.
fn terrain(contacts: &[(Vec2, f32, f32)]) -> Mesh {
    const N: usize = 380;
    // Vertices crowd toward the middle, where the camera walks.
    let axis: Vec<f32> = (0..=N).map(|i| {
        let s = i as f32 / N as f32 * 2.0 - 1.0;
        s.signum() * (0.22 * s.abs() + 0.78 * s.abs().powf(2.6)) * 95.0
    }).collect();
    let (mut pos, mut nor, mut uv, mut cover, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for &z in &axis {
        for &x in &axis {
            let p = Vec2::new(x, z);
            pos.push([x, height(x, z), z]);
            nor.push(normal(x, z).to_array());
            uv.push([x, z]);
            let moss = smoothstep(0.24, 0.52, fbm(p * 0.16 + 9.0)) * (1.0 - trail(p));
            let hollow = smoothstep(-0.12, 0.1, (fbm(p * 0.45) - 0.5) * 0.42);
            cover.push([moss, (0.7 + 0.3 * hollow) * (1.0 - 0.25 * trail(p))]);
        }
    }
    let mut open = vec![1.0f32; pos.len()];
    for &(c, r, strength) in contacts {
        let span = |c: f32| axis.partition_point(|a| *a < c - r)..axis.partition_point(|a| *a <= c + r);
        for z in span(c.y) {
            for x in span(c.x) {
                let d = Vec2::new(axis[x], axis[z]).distance(c) / r;
                open[z * (N + 1) + x] *= 1.0 - strength * (1.0 - smoothstep(0.2, 1.0, d));
            }
        }
    }
    // Green: the trail, for the drawn ground. The photographed one only reads red.
    let color: Vec<[f32; 4]> = open.iter().zip(&pos).map(|(o, p)| [*o, trail(Vec2::new(p[0], p[2])), *o, 1.0]).collect();
    let row = (N + 1) as u32;
    for z in 0..N as u32 {
        for x in 0..N as u32 {
            let a = z * row + x;
            idx.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, cover)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
        .with_inserted_indices(Indices::U32(idx))
}

// ---------------------------------------------------------------- props

/// Rest an object on the ground, partly following the slope.
fn settle(p: Vec2, yaw: f32, scale: f32, sink: f32, follow: f32) -> Transform {
    let up = Vec3::Y.lerp(normal(p.x, p.y), follow).normalize();
    Transform::from_xyz(p.x, height(p.x, p.y) - sink * scale, p.y)
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw))
        .with_scale(Vec3::splat(scale))
}

fn bounds(mesh: &Mesh) -> Aabb {
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("mesh has no positions") };
    let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), &p| (l.min(p.into()), h.max(p.into())));
    Aabb::from_min_max(lo, hi)
}

/// Turn the loaded files into the models of the library. Runs again when a model file changes.
fn build(
    mut commands: Commands,
    (sets, packs, server, loading): (Res<Sets>, Res<Packs>, Res<AssetServer>, Res<Loading>),
    (gltfs, gltf_meshes): (Res<Assets<Gltf>>, Res<Assets<GltfMesh>>),
    mut meshes: ResMut<Assets<Mesh>>,
    (mut plant_materials, mut cards): (ResMut<Assets<PlantMaterial>>, ResMut<Assets<CardMaterial>>),
    (mut library, mut solids, mut next, style): (ResMut<Library>, ResMut<Solids>, ResMut<NextState<Stage>>, Res<Style>),
) {
    let anime = *style == Style::Anime;
    if let Some(file) = loading.failed.first() { panic!("could not load {file}, did you run tools/setup_assets.sh?"); }
    for p in &packs.0 {
        if let Some(bevy::asset::LoadState::Failed(e)) = server.get_load_state(p) {
            panic!("could not load a model, did you run tools/setup_assets.sh? {e}");
        }
    }
    if !loading.is_done() || !packs.0.iter().all(|p| server.is_loaded_with_dependencies(p)) {
        return;
    }

    let mut by_name: HashMap<String, (Handle<Mesh>, Aabb)> = default();
    for pack in &packs.0 {
        for (name, handle) in &gltfs.get(pack).unwrap().named_meshes {
            let handle = gltf_meshes.get(handle).unwrap().primitives[0].mesh.clone();
            let mut mesh = meshes.get_mut(&handle).unwrap();
            if mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none() { mesh.generate_tangents().unwrap_or_else(|e| panic!("tangents for {name}: {e}")); }
            let mut aabb = bounds(&mesh);
            // Impostor quads turn, so their bounds must hold them at any angle.
            if name.ends_with("impostor") { aabb.half_extents.z = aabb.half_extents.x; }
            // The editor needs them for clicking on things, and to build the patches again.
            mesh.asset_usage = if cfg!(feature = "editor") { RenderAssetUsages::default() } else { RenderAssetUsages::RENDER_WORLD };
            by_name.insert(name.to_string(), (handle, aabb));
        }
    }

    // Grass and flowers are drawn as small patches of several plants: one object to manage instead of many.
    let mut patch_rng = Rng(0x9A7C_4E5D);
    let mut make_patches = |kind: &str, plants: &[&str], variants: usize, count: usize, radius: f32| -> Vec<String> {
        (0..variants).map(|v| {
            let places: Vec<(usize, Transform)> = (0..count).map(|_| {
                let (a, d) = (patch_rng.unit() * TAU, patch_rng.unit().sqrt() * radius);
                (patch_rng.pick(plants.len()), Transform::from_xyz(a.cos() * d, 0.0, a.sin() * d)
                    .with_rotation(Quat::from_rotation_y(patch_rng.unit() * TAU)).with_scale(Vec3::splat(patch_rng.range(0.7, 1.3))))
            }).collect();
            for lod in 0..2 {
                let mut all: Option<Mesh> = None;
                for (plant, place) in &places {
                    let mesh = meshes.get(&by_name[&format!("{}_lod{lod}", plants[*plant])].0).unwrap().clone().transformed_by(*place);
                    match &mut all {
                        Some(all) => all.merge(&mesh).unwrap_or_else(|e| panic!("merging {kind}: {e}")),
                        None => all = Some(mesh),
                    }
                }
                let all = all.unwrap();
                let aabb = bounds(&all);
                by_name.insert(format!("{kind}_{v}_lod{lod}"), (meshes.add(all), aabb));
            }
            format!("{kind}_{v}")
        }).collect()
    };
    let grass_patches = make_patches("grass", &[
        "grass_medium_01_small_a", "grass_medium_01_small_b", "grass_medium_01_mid_a", "grass_medium_01_mid_b",
        "grass_medium_01_mid_c", "grass_medium_01_tall_a", "grass_medium_01_tall_b", "grass_medium_01_tall_c",
    ], 12, 7, 0.38);
    let tuft_patches = make_patches("tufts", &["grass_medium_02_a", "grass_medium_02_b", "grass_medium_02_c", "grass_medium_02_e"], 8, 4, 0.35);
    let flower_patches = make_patches("flowers", &["celandine_01_a", "celandine_01_b", "celandine_01_e"], 6, 6, 0.32);

    // What blocks the way: a trunk for trees, and rocks and logs wrapped tightly.
    let pillar = |radius: f32, height: f32| Collider::compound(vec![(Vec3::Y * height * 0.5, Quat::IDENTITY, Collider::cylinder(radius, height))]);
    for fir in ["fir_a", "fir_b", "fir_c"] { solids.0.insert(fir.into(), pillar(0.11, 7.0)); }
    solids.0.insert(HIKER.into(), pillar(0.28, 1.75));
    let rocks = (1..=6).map(|i| format!("rock_moss_set_01_rock{i:02}")).chain([8, 9, 10, 12].map(|i| format!("rock_moss_set_02_rock{i:02}")));
    let logs = [("boulder", "boulder_01"), ("log_long", "dead_tree_trunk_02"), ("log_short", "dead_tree_trunk"), ("stump", "tree_stump_01")];
    for (model, mesh) in ROCKS.into_iter().zip(rocks).chain(logs.map(|(m, n)| (m, n.to_string()))) {
        let hull = Collider::convex_hull_from_mesh(meshes.get(&by_name[&format!("{mesh}_lod1")].0).unwrap());
        solids.0.insert(model.into(), hull.unwrap_or_else(|| panic!("no shape for {mesh}")));
    }

    let materials = std::cell::RefCell::new(&mut *plant_materials);
    // One material for close by and one for far away.
    let leaf = |set: &str, tint: Color, through: f32, (sway, flutter, height, speed): (f32, f32, f32, f32)| [true, false].map(|close| {
        let m = leaves(&sets.0[set], tint, through, Wind { sway, flutter, height, speed }, close);
        materials.borrow_mut().add(if anime { paint(set).plant(m) } else { m })
    });
    let solid = |set: &str, tint: Color| {
        let m = solid(&sets.0[set], tint);
        materials.borrow_mut().add(if anime { paint(set).plant(m) } else { m })
    };
    let part = |name: String, surface: Surface, near: f32, far: f32, shadow: Shadow| {
        let (mesh, bounds) = by_name.get(&name).unwrap_or_else(|| panic!("missing mesh {name}")).clone();
        Part::new(mesh, surface, near, far).shadow(shadow).bounds(bounds)
    };
    // Detailed models leave their shadow to a simpler version of themselves.
    use Shadow::{None as NoShadow, Only as ShadowOnly};
    const IMPOSTOR_DISTANCE: f32 = 36.0;

    let bark = solid("fir_sapling_medium_branches", Color::srgb(0.95, 0.9, 0.85));
    let [twigs, far_twigs] = leaf("fir_sapling_medium_twigs", Color::WHITE, 0.24, (0.10, 0.012, 8.0, 3.2));
    let firs = ["a", "b", "c"].map(|v| {
        let n = |s: &str| format!("fir_sapling_medium_{v}_{s}");
        let picture = &sets.0[&*format!("fir_impostor_{v}")];
        // The tint matches the deeper shade of the solid trees.
        let card = card(picture.color.clone(), picture.normal.clone().unwrap(), Color::linear_rgb(0.74, 0.76, 0.74), 0.24);
        let card = cards.add(if anime { paint("fir_impostor").card(card) } else { card });
        let (bark, twigs, far_twigs) = (|| Surface::from(bark.clone()), || Surface::from(twigs.clone()), || Surface::from(far_twigs.clone()));
        Model(vec![
            part(n("bark_lod0"), bark(), 0.0, 26.0, NoShadow), part(n("bark_lod1"), bark(), 26.0, IMPOSTOR_DISTANCE, NoShadow),
            part(n("dead_lod0"), bark(), 0.0, 22.0, NoShadow),
            part(n("stems_lod0"), twigs(), 0.0, 9.0, NoShadow),
            part(n("twigs_lod0"), twigs(), 0.0, 11.0, NoShadow), part(n("twigs_lod1"), far_twigs(), 11.0, 26.0, NoShadow),
            part(n("twigs_lod2"), far_twigs(), 26.0, IMPOSTOR_DISTANCE, NoShadow),
            part(n("impostor"), card.clone().into(), IMPOSTOR_DISTANCE, FAR, NoShadow),
            // The sun stands still, so every tree casts one unchanging shadow however near the camera is.
            part(n("impostor"), card.into(), 0.0, FAR, ShadowOnly),
        ])
    });
    let names = |list: &[String]| -> Vec<&'static str> { list.iter().map(|s| &*s.clone().leak()).collect() };
    let plants = |names: &[&str], [near_s, far_s]: &[Handle<PlantMaterial>; 2], near: f32, far: f32, shadow: bool| -> Vec<Model> {
        names.iter().map(|n| {
            let mut parts = vec![
                part(format!("{n}_lod0"), near_s.clone().into(), 0.0, near, NoShadow), part(format!("{n}_lod1"), far_s.clone().into(), near, far, NoShadow),
            ];
            if shadow { parts.push(part(format!("{n}_lod1"), far_s.clone().into(), 0.0, 25.0, ShadowOnly)); }
            Model(parts)
        }).collect()
    };
    let fern = leaf("fern_02", Color::srgb(0.92, 0.95, 0.85), 0.35, (0.02, 0.006, 0.4, 4.0));
    let ferns = plants(&["fern_02_a", "fern_02_b", "fern_02_c", "fern_02_d"], &fern, 9.0, 40.0, true);
    let blades = leaf("grass_medium_01", Color::srgb(0.95, 0.95, 0.82), 0.35, (0.025, 0.004, 0.25, 4.5));
    let grass = plants(&names(&grass_patches), &blades, 5.0, 28.0, false);
    let reeds = leaf("grass_medium_02", Color::srgb(0.85, 0.88, 0.72), 0.35, (0.035, 0.004, 0.3, 4.0));
    let tufts = plants(&names(&tuft_patches), &reeds, 6.0, 30.0, false);
    let flower = leaf("celandine_01", Color::WHITE, 0.3, (0.012, 0.003, 0.15, 5.0));
    let flowers = plants(&names(&flower_patches), &flower, 5.0, 20.0, false);

    let hard = |names: &[&str], s: &Handle<PlantMaterial>, near: f32, far: f32| -> Vec<Model> {
        names.iter().map(|n| Model(vec![
            part(format!("{n}_lod0"), s.clone().into(), 0.0, near, NoShadow), part(format!("{n}_lod1"), s.clone().into(), near, far, NoShadow),
            part(format!("{n}_lod1"), s.clone().into(), 0.0, far.min(60.0), ShadowOnly),
        ])).collect()
    };
    let (r1, r2) = (solid("rock_moss_set_01", Color::WHITE), solid("rock_moss_set_02", Color::srgb(0.85, 0.87, 0.8)));
    let mut rocks = hard(&["01", "02", "03", "04", "05", "06"].map(|i| format!("rock_moss_set_01_rock{i}")).each_ref().map(|s| s.as_str()), &r1, 18.0, FAR);
    rocks.extend(hard(&["08", "09", "10", "12"].map(|i| format!("rock_moss_set_02_rock{i}")).each_ref().map(|s| s.as_str()), &r2, 18.0, FAR));
    let mut add = |name: &str, model: Model| { library.0.insert(name.into(), model); };
    for (v, model) in ["fir_a", "fir_b", "fir_c"].into_iter().zip(firs) { add(v, model); }
    for (i, model) in rocks.into_iter().enumerate() { add(ROCKS[i], model); }
    for (name, set, tint, near) in [
        ("boulder", "boulder_01", Color::srgb(0.7, 0.7, 0.66), 14.0), ("log_long", "dead_tree_trunk_02", Color::srgb(0.9, 0.88, 0.85), 16.0),
        ("log_short", "dead_tree_trunk", Color::WHITE, 14.0), ("stump", "tree_stump_01", Color::WHITE, 14.0),
    ] { add(name, hard(&[set], &solid(set, tint), near, FAR).remove(0)); }
    for (i, model) in ferns.iter().enumerate() { add(&format!("fern_{}", i + 1), model.clone()); }
    let sticks = hard(&["dry_branches_medium_01_a", "dry_branches_medium_01_b", "dry_branches_medium_01_c"],
        &solid("dry_branches_medium_01", Color::WHITE), 7.0, 26.0);
    let chips = hard(&["bark_debris_01_a", "bark_debris_01_b", "bark_debris_01_c", "bark_debris_01_d"],
        &solid("bark_debris_01", Color::srgb(0.8, 0.75, 0.7)), 5.0, 15.0);
    commands.insert_resource(Undergrowth { ferns, grass, tufts, flowers, sticks, chips });
    next.set(Stage::Running);
}

/// Small plants and litter. They are scattered by rule instead of being placed one by one.
#[derive(Resource)]
struct Undergrowth {
    ferns: Vec<Model>,
    grass: Vec<Model>,
    tufts: Vec<Model>,
    flowers: Vec<Model>,
    sticks: Vec<Model>,
    chips: Vec<Model>,
}

const ROCKS: [&str; 10] = ["rock_01", "rock_02", "rock_03", "rock_04", "rock_05", "rock_06", "rock_07", "rock_08", "rock_09", "rock_10"];

/// Radius of the ground a model takes up at scale 1. None for models that stand in nobody's way.
pub fn footprint(model: &str) -> Option<f32> {
    match model {
        "log_long" => Some(1.83),
        "log_short" => Some(1.23),
        "stump" => Some(1.05),
        "boulder" => Some(1.12),
        HIKER => Some(0.4),
        m if m.starts_with("rock_") => Some(1.0),
        _ => None,
    }
}

fn disk(rng: &mut Rng, r: f32) -> Vec2 {
    let (a, d) = (rng.unit() * TAU, rng.unit().sqrt() * r);
    Vec2::new(a.cos() * d, a.sin() * d)
}
fn from_trail(p: Vec2) -> f32 { (p.x - path_x(p.y)).abs() }

pub fn hiker_spot() -> Vec2 { Vec2::new(path_x(5.0) + 1.15, 5.0) }

/// The forest to start from while there is no level file.
fn grow(mut commands: Commands, level: Res<Level>, objects: Query<(), With<Placed>>, mut refresh: MessageWriter<LevelRefresh>, mut done: Local<bool>) {
    if std::mem::replace(&mut *done, true) { return; }
    refresh.write_default();
    if level.saved.is_some() || !objects.is_empty() { return; }
    let mut count = HashMap::<String, u32>::default();
    let mut put = |model: &str, t: Transform| {
        let n = count.entry(model.into()).or_default();
        *n += 1;
        commands.spawn((Placed { model: model.into() }, t, Name::new(format!("{model} {n}"))));
    };
    // Subjects around the clearing.
    put("log_long", settle(Vec2::new(-2.9, 1.2), 0.5, 1.15, 0.22, 0.6));
    put("log_short", settle(Vec2::new(4.6, -3.4), 2.2, 1.3, 0.02, 0.9));
    put("stump", settle(Vec2::new(3.9, 2.6), 0.8, 0.95, 0.04, 0.7));
    put("boulder", settle(Vec2::new(-3.6, -4.2), 1.1, 1.25, 0.12, 0.4));
    // Someone out for a walk, looking into the light.
    put(HIKER, settle(hiker_spot(), -0.45, 1.0, 0.02, 0.0));
    let mut solid_spots = vec![(Vec2::new(-2.9, 1.2), 2.1), (Vec2::new(4.6, -3.4), 1.6), (Vec2::new(3.9, 2.6), 1.0), (Vec2::new(-3.6, -4.2), 1.4)];

    let mut rng = Rng(0x5EED_CAFE_F00D);
    // Trees: rejection sampled so trunks keep their distance.
    let mut trees: Vec<(Vec2, f32)> = Vec::new();
    for _ in 0..16000 {
        let p = disk(&mut rng, 72.0);
        let scale = if rng.unit() < 0.22 { rng.range(0.22, 0.6) } else { rng.range(1.1, 2.1) };
        let clear = if scale < 0.7 { 1.8 } else { 3.2 };
        if from_trail(p) < clear || p.length() < 6.5 + 2.0 * noise(p) || trees.len() >= 700 {
            continue;
        }
        if trees.iter().any(|(q, s)| q.distance(p) < 1.15 * (s + scale)) || solid_spots.iter().any(|(q, r)| q.distance(p) < r + 0.6) {
            continue;
        }
        trees.push((p, scale));
        put(["fir_a", "fir_b", "fir_c"][rng.pick(3)], settle(p, rng.unit() * TAU, scale, 0.05, 0.1));
    }
    for _ in 0..110 {
        let p = disk(&mut rng, 45.0);
        let scale = rng.range(0.35, 1.25);
        if from_trail(p) < 1.0 + scale * 1.2 || trees.iter().any(|(q, _)| q.distance(p) < 0.8) || solid_spots.iter().any(|(q, r)| q.distance(p) < r + scale) {
            continue;
        }
        solid_spots.push((p, scale));
        put(ROCKS[rng.pick(ROCKS.len())], settle(p, rng.unit() * TAU, scale, 0.12, 0.5));
    }
    for _ in 0..16 {
        let p = disk(&mut rng, 42.0);
        if from_trail(p) < 2.6 || p.length() < 8.0 { continue; }
        let (prop, scale) = if rng.unit() < 0.5 { ("log_short", rng.range(1.0, 1.8)) } else { ("stump", rng.range(0.7, 1.1)) };
        put(prop, settle(p, rng.unit() * TAU, scale, 0.03, 0.85));
    }
    commands.spawn((Name::new("Sun"), Placed::default(), Sun::default()));
}

/// Something `dress` made. It is replaced as a whole.
#[derive(Component, Clone)]
struct Dressing;

/// Everything that follows from where trees and rocks stand: undergrowth, shade on the ground, and the baked light.
fn dress(
    mut commands: Commands,
    mut refresh: MessageReader<LevelRefresh>,
    objects: Query<(&Placed, &Transform)>,
    old: Query<Entity, With<Dressing>>,
    (plants, sets): (Res<Undergrowth>, Res<Sets>),
    (mut meshes, mut grounds, mut toons, style): (ResMut<Assets<Mesh>>, ResMut<Assets<GroundMaterial>>, ResMut<Assets<ToonMaterial>>, Res<Style>),
) {
    let anime = *style == Style::Anime;
    if refresh.read().count() == 0 { return; }
    old.iter().for_each(|e| commands.entity(e).despawn());
    let mut trees: Vec<(Vec3, f32)> = objects.iter().filter(|(p, _)| p.model.starts_with("fir_")).map(|(_, t)| (t.translation, t.scale.x)).collect();
    // In a fixed order, so that the same forest finds its stored light again.
    trees.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.z.total_cmp(&b.0.z)));
    let solid_spots: Vec<(Vec2, f32)> = objects.iter().filter_map(|(p, t)| Some((t.translation.xz(), footprint(&p.model)? * t.scale.x))).collect();
    let blocked = |p: Vec2| solid_spots.iter().any(|(q, r)| q.distance(p) < r * 0.75);

    let mut scatter = |models: &[Model], count: f32, radius: f32, scale: (f32, f32), gap: f32, follow: f32, sink: f32, density: &dyn Fn(Vec2) -> f32| {
        for i in 0..(count * 1.4) as usize {
            // A sequence for each plant, so that moving a rock leaves all the others where they are.
            let mut rng = Rng((i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (count.to_bits() as u64) << 20);
            for _ in 0..4 { rng.unit(); }
            let p = disk(&mut rng, radius);
            if from_trail(p) < gap || rng.unit() > density(p) || blocked(p) { continue; }
            let t = settle(p, rng.unit() * TAU, rng.range(scale.0, scale.1), sink, follow);
            models[rng.pick(models.len())].spawn_with(&mut commands, t, (Density(i as f32 / count), Dressing));
        }
    };
    let patch = |f: f32, o: f32, a: f32, b: f32| move |p: Vec2| smoothstep(a, b, fbm(p * f + o));
    scatter(&plants.ferns, 4200.0, 42.0, (0.9, 1.9), 0.9, 0.7, 0.01, &patch(0.22, 31.0, 0.46, 0.68));
    // The drawn forest is a lusher one.
    let (more, wide) = if anime { (1.8, 0.16) } else { (1.0, 0.0) };
    scatter(&plants.grass, 34000.0 / 7.0 * more, 30.0, (1.4, 1.9), 0.75, 0.9, 0.012, &patch(0.16, 9.0, 0.26 - wide, 0.54 - wide));
    scatter(&plants.tufts, 7000.0 / 4.0 * more, 32.0, (1.0, 1.4), 0.85, 0.8, 0.01, &patch(0.3, 77.0, 0.42 - wide, 0.68 - wide));
    scatter(&plants.flowers, 3500.0 / 6.0 * more, 22.0, (0.9, 1.2), 0.8, 0.9, 0.005, &patch(0.35, 53.0, 0.56 - wide, 0.72 - wide));
    scatter(&plants.sticks, 1500.0, 26.0, (0.4, 1.2), 0.0, 1.0, 0.03, &|p| 0.35 + 0.65 * noise(p * 0.5));
    scatter(&plants.chips, 2200.0, 15.0, (0.25, 0.8), 0.0, 1.0, 0.01, &|p| noise(p * 0.7 + 3.0));

    // Objects darken the ground around their base. Baked, so it is free and perfectly stable.
    let mut contacts: Vec<(Vec2, f32, f32)> = trees.iter().map(|(p, s)| (p.xz(), 0.75 * s, 0.6)).collect();
    contacts.extend(solid_spots.iter().map(|(p, r)| (*p, r * 1.25, 0.6)));
    let mut ground = commands.spawn((Dressing, Mesh3d(meshes.add(terrain(&contacts))), NotShadowCaster));
    if anime {
        ground.insert(MeshMaterial3d(toons.add(ToonMaterial::new(Ink::Ground, hex(0x84bc46), hex(0x4f9646)))));
    } else {
        let map = |m: &Option<Handle<Image>>| m.clone().unwrap();
        let (g, l) = (&sets.0["forest_leaves_02"], &sets.0["forrest_ground_01"]);
        ground.insert(MeshMaterial3d(grounds.add(ExtendedMaterial {
            base: StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.35, ..default() },
            extension: GroundExtension {
                a_diff: g.color.clone(), a_nor: map(&g.normal), a_arm: map(&g.rough),
                b_diff: l.color.clone(), b_nor: map(&l.normal), b_arm: map(&l.rough),
            },
        })));
    }

    commands.insert_resource(BakeScene {
        corner: Vec3::new(-96.0, -7.0, -96.0),
        size: Vec3::new(192.0, 36.0, 192.0),
        ground: Arc::new(height),
        crowns: trees.iter().map(|(p, s)| Crown { base: *p + Vec3::Y * 0.05 * s, height: 7.8 * s, radius: 2.1 * s }).collect(),
        ..default()
    });
    info!("scene ready: {} trees", trees.len());
}
