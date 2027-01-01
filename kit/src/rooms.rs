//! Light indoors. Walls keep the light of the sky out, windows and doors let it in, and lamps are thrown back by what
//! they shine on. Houses and covered dungeons know their rooms by themselves; for walls that were built from blocks or
//! models, put a `Room` inside.
use crate::{animation::Animate, block::{Block, Shape}, breaking::Hinge, build::{Dungeon, House, Openings}, items::Loot, lamp::{Lamp, LampKind}, logic::Mover, mesh::Builder, npc::Npc, physics::{Body, Motion}, player::PlayerStart, terrain::Field, timeline::Timeline, walker::Walker};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use std::sync::Arc;
use stillwood::{bake::{Bulb, Room as Space}, guest::Frame, prelude::*, walls::Tri};

/// A room inside of walls. Make it as large as the room, and a little into its walls.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Room {
    pub size: Vec3,
    /// Light that is there without a lamp or a window, so that nobody stands in the dark. In lux: 100 is a dim corridor.
    pub fill: f32,
    pub fill_color: Color,
}
impl Default for Room { fn default() -> Self { Self { size: Vec3::new(6.0, 3.0, 6.0), fill: 0.0, fill_color: Color::srgb(1.0, 0.92, 0.82) } } }

/// Present while `BakeScene` follows the level, and is not made by the game.
#[derive(Resource)]
pub struct Described;

/// Models with more corners than this are left out: a statue throws hardly any light back, and would take long.
const LARGEST: usize = 60_000;
/// Half the thickness of a wall and a little less, so that its inner side is in the room and its outer side is not.
const INTO: f32 = 0.08;

fn white(c: Color) -> Vec3 { c.to_linear().to_vec3().clamp(Vec3::splat(0.01), Vec3::splat(0.92)) }
fn add_built(out: &mut Vec<Tri>, b: &Builder, place: &GlobalTransform) {
    out.extend(b.index.chunks_exact(3).map(|i| { let v = |k: usize| place.transform_point(b.pos[i[k] as usize].into()); let c = b.color[i[0] as usize]; Tri { at: [v(0), v(1), v(2)], color: Vec3::new(c[0], c[1], c[2]).clamp(Vec3::splat(0.01), Vec3::splat(0.92)) } }));
}
fn add_mesh(out: &mut Vec<Tri>, mesh: &Mesh, place: &GlobalTransform, color: Vec3) {
    let (Some(VertexAttributeValues::Float32x3(pos)), Some(index)) = (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.indices()) else { return };
    let index: Vec<usize> = index.iter().collect();
    // A mirrored object turns its corners the other way.
    let (b, c) = if place.affine().matrix3.determinant() < 0.0 { (2, 1) } else { (1, 2) };
    out.extend(index.chunks_exact(3).map(|i| { let v = |k: usize| place.transform_point(pos[i[k]].into()); Tri { at: [v(0), v(b), v(c)], color } }));
}
fn add_block(out: &mut Vec<Tri>, b: &Block, holes: Option<&Openings>, place: &GlobalTransform) {
    let s = b.size.max(Vec3::splat(0.001));
    // Round things are coarser here than on the screen.
    let mesh = match (b.shape, holes) {
        (Shape::Box, Some(h)) => h.mesh(s),
        (Shape::Ball, _) => Sphere::new(0.5).mesh().ico(1).unwrap().scaled_by(s),
        (Shape::Cylinder, _) => Cylinder::new(0.5, 1.0).mesh().resolution(10).build().scaled_by(s),
        (Shape::Cone, _) => Cone::new(0.5, 1.0).mesh().resolution(10).build().scaled_by(s),
        _ => b.mesh(),
    };
    add_mesh(out, &mesh, place, white(b.color));
}
impl House {
    /// The inside of each floor, as middle and size.
    pub fn spaces(&self) -> Vec<(Vec3, Vec3)> {
        let (size, high) = (self.size.max(Vec2::splat(1.5)), self.height.max(1.8));
        let wide = size - 2.0 * (crate::build::THICK - INTO);
        (0..self.floors.clamp(1, 30)).filter(|k| *k + 1 < self.floors || self.covered()).map(|k| {
            // They meet in the middle of the floor between them, which is seen where the stairs go up.
            let (low, top) = (k as f32 * high - if k > 0 { 0.09 } else { INTO }, (k + 1) as f32 * high - if k + 1 < self.floors { 0.09 } else { 0.18 - INTO });
            (Vec3::Y * (low + top) * 0.5, Vec3::new(wide.x, top - low, wide.y))
        }).collect()
    }
}

/// What stands still, throws light back and stops it.
type Still = (Without<Mover>, Without<Walker>, Without<Npc>, Without<Loot>, Without<Hinge>, Without<Timeline>, Without<PlayerStart>, Without<Animate>, Without<Unsaved>);
type Things<'w, 's> = (
    Query<'w, 's, (Entity, Option<&'static Block>, Option<&'static Openings>, Option<&'static House>, Option<&'static Dungeon>, Option<&'static Placed>, Option<&'static Body>), (Or<(With<Block>, With<House>, With<Dungeon>, With<Placed>)>, Still)>,
    Query<'w, 's, (Entity, &'static Lamp)>, Query<'w, 's, (Entity, &'static Room), Without<Unsaved>>,
    Query<'w, 's, (&'static Field, &'static Transform), Without<Unsaved>>, Query<'w, 's, (), With<Sun>>,
);
type Shapes<'w, 's> = (Query<'w, 's, (Option<&'static Mesh3d>, Option<&'static MeshMaterial3d<StandardMaterial>>)>, Query<'w, 's, &'static Children>, Res<'w, Assets<Mesh>>, Res<'w, Assets<StandardMaterial>>);

/// Light is baked for the level whenever it is loaded or its light is asked for, unless the game describes its scene itself.
fn describe(
    mut commands: Commands, bare: Res<Bare>, new: Query<(), (Added<Field>, Without<Unsaved>)>, mut refresh: MessageReader<LevelRefresh>, scene: Option<Res<BakeScene>>, own: Option<Res<Described>>, frame: Option<Res<Frame>>,
    (things, lamps, rooms, fields, suns): Things, (drawn, children, meshes, paints): Shapes, (places, above, moving): (TransformHelper, Query<&ChildOf>, Query<(), Or<(With<Walker>, With<Loot>, With<Mover>, With<Timeline>, With<PlayerStart>)>>),
    time: Res<Time<Real>>, mut wait: Local<Option<(f32, f32)>>,
) {
    if refresh.read().count() > 0 || !new.is_empty() { *wait = Some((0.0, 0.0)); }
    let Some((next, waited)) = *wait else { return };
    if scene.is_some() && own.is_none() { *wait = None; return; }
    *wait = Some((next - time.delta_secs(), waited + time.delta_secs()));
    // One picture later houses and dungeons have made their parts.
    if waited == 0.0 || next > 0.0 { if waited == 0.0 { *wait = Some((0.0, 1e-4)); } return; }
    let ground = fields.iter().next();
    if ground.is_none() && (!bare.0 || suns.is_empty()) { *wait = None; return; }

    let place = |e: Entity| places.compute_global_transform(e).unwrap_or_default();
    let mut spaces: Vec<Space> = Vec::new();
    let mut add = |t: &GlobalTransform, middle: Vec3, size: Vec3, fill: Vec3| { let (scale, turn, _) = t.to_scale_rotation_translation(); spaces.push(Space { at: t.transform_point(middle), turn, size: (size * scale.abs()).max(Vec3::splat(0.5)), fill }); };
    // Rooms that were set by hand come first: where two overlap, the first one counts.
    for (e, r) in &rooms { add(&place(e), Vec3::ZERO, r.size, white(r.fill_color) * r.fill.max(0.0)); }
    for (e, _, _, house, dungeon, ..) in &things {
        if let Some(h) = house { let t = place(e); for (m, s) in h.spaces() { add(&t, m, s, Vec3::ZERO); } }
        if let Some(d) = dungeon.filter(|d| d.ceiling) && let Some((m, s)) = d.space() { add(&place(e), m, s, Vec3::ZERO); }
    }

    let (mut walls, mut missing) = (Vec::new(), false);
    for (e, block, holes, house, dungeon, placed, body) in &things {
        if body.is_some_and(|b| b.motion != Motion::Fixed) || above.iter_ancestors(e).any(|a| moving.contains(a)) { continue; }
        let t = place(e);
        if let Some(b) = block.filter(|b| b.color.alpha() > 0.95) { add_block(&mut walls, b, holes, &t); }
        if let Some(h) = house { add_built(&mut walls, &h.build().0, &t); }
        if let Some(d) = dungeon { add_built(&mut walls, &d.build(&d.plan()), &t); }
        // Models only count around rooms.
        if spaces.is_empty() || placed.is_none_or(|p| p.model.is_empty()) { continue; }
        let mut any = false;
        for part in children.iter_descendants(e) {
            let Ok((Some(mesh), Some(paint))) = drawn.get(part) else { continue };
            any = true;
            let (Some(mesh), Some(paint)) = (meshes.get(&mesh.0), paints.get(&paint.0)) else { missing = true; continue };
            if !matches!(paint.alpha_mode, AlphaMode::Opaque) || mesh.count_vertices() > LARGEST { continue; }
            let mut tris = Vec::new();
            // A picture on it is not looked at; most of them are darker than white.
            add_mesh(&mut tris, mesh, &place(part), white(paint.base_color) * if paint.base_color_texture.is_some() { 0.45 } else { 1.0 });
            if tris.iter().any(|t: &Tri| spaces.iter().any(|s| t.at.iter().any(|p| s.holds(*p, 1.0)) || s.holds((t.at[0] + t.at[1] + t.at[2]) / 3.0, 1.0))) { walls.extend(tris); }
        }
        missing |= !any;
    }
    // Models are still being read. Not for ever: one may be missing.
    if missing && waited < 8.0 { *wait = Some((0.3, waited)); return; }
    *wait = None;

    let unit = frame.map_or(1.0, |f| f.unit());
    let mut bulbs: Vec<Bulb> = lamps.iter().filter(|(e, l)| l.lit && l.lumens > 0.0 && !moving.contains(*e) && !above.iter_ancestors(*e).any(|a| moving.contains(a))).map(|(e, l)| {
        let t = place(e);
        Bulb { at: t.translation(), power: l.color.to_linear().to_vec3() * l.lumens * unit * unit * (1.0 - l.flicker.clamp(0.0, 1.0) * 0.5) / (4.0 * std::f32::consts::PI), range: l.range * unit,
            spot: match l.kind { LampKind::Point => None, LampKind::Spot { angle } => Some((*t.forward(), (angle.clamp(1.0, 85.0).to_radians() * 0.9).cos())) } }
    }).collect();
    // The order in which things were made must not matter for what is kept on disk.
    let order = |a: Vec3, b: Vec3| a.to_array().into_iter().zip(b.to_array()).map(|(a, b)| a.total_cmp(&b)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal);
    bulbs.sort_by(|a, b| order(a.at, b.at));
    walls.sort_by(|a: &Tri, b: &Tri| order(a.at[0], b.at[0]).then(order(a.at[1], b.at[1])).then(order(a.at[2], b.at[2])));
    let new = BakeScene { walls: Arc::new(walls), rooms: spaces, lamps: bulbs, ..default() };
    commands.insert_resource(Described);
    commands.insert_resource(match ground {
        None => new,
        Some((field, t)) => {
            let (field, at) = (Arc::new(field.clone()), t.translation);
            let (low, high) = field.heights.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            BakeScene { corner: at + Vec3::new(-field.size * 0.5, low - 4.0, -field.size * 0.5), size: Vec3::new(field.size, (high - low + 32.0).min(96.0), field.size), ground: Arc::new(move |x, z| at.y + field.height(x - at.x, z - at.z)), ..new }
        }
    });
}

fn marks(mut gizmos: Gizmos, all: Query<(&Room, &GlobalTransform)>) { for (r, t) in &all { gizmos.cube(t.mul_transform(Transform::from_scale(r.size)), Color::srgb(1.0, 0.85, 0.35)); } }

/// Whether levels without any ground get light as well.
#[derive(Resource)]
struct Bare(bool);
pub(crate) struct RoomPlugin { pub scene: bool, pub bare: bool }
impl Plugin for RoomPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Room>();
        if self.scene { app.insert_resource(Bare(self.bare)).init_resource::<Assets<Mesh>>().init_resource::<Assets<StandardMaterial>>().add_systems(PostUpdate, describe.after(TransformSystems::Propagate)); }
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}
