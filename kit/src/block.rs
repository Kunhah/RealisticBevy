//! Simple shapes for building a level before there are models, and for everything that is simply a box.
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}, platform::collections::HashMap, prelude::*};
use crate::timeline::Tint;
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum Shape {
    #[default]
    Box,
    Ball,
    Cylinder,
    /// Rises toward its back, -Z.
    Ramp,
    /// Its tip is up.
    Cone,
}

/// A coloured shape. Its middle is the object's place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Block {
    pub shape: Shape,
    /// Metres. Keep the object's scale at 1 and change this instead.
    pub size: Vec3,
    pub color: Color,
    pub roughness: f32,
    pub metal: f32,
    /// Shines by itself, in units of the picture's white. It lights nothing around it; add a `Lamp` for that.
    pub glow: f32,
}
impl Default for Block {
    fn default() -> Self { Self { shape: Shape::Box, size: Vec3::ONE, color: Color::srgb(0.62, 0.6, 0.56), roughness: 0.85, metal: 0.0, glow: 0.0 } }
}
impl Block {
    pub fn mesh(&self) -> Mesh {
        let s = self.size.max(Vec3::splat(0.001));
        match self.shape {
            Shape::Box => Cuboid::from_size(s).into(),
            Shape::Ball => Sphere::new(0.5).mesh().ico(5).unwrap().scaled_by(s),
            Shape::Cylinder => Cylinder::new(0.5, 1.0).mesh().resolution(40).build().scaled_by(s),
            Shape::Cone => Cone::new(0.5, 1.0).mesh().resolution(40).build().scaled_by(s),
            Shape::Ramp => ramp(s),
        }
    }
}

fn ramp(size: Vec3) -> Mesh {
    let h = size * 0.5;
    let p = |x: f32, y: f32, z: f32| Vec3::new(x * h.x, y * h.y, z * h.z);
    let (a, b, c, d) = (p(-1., -1., 1.), p(1., -1., 1.), p(1., -1., -1.), p(-1., -1., -1.));
    let (e, f) = (p(1., 1., -1.), p(-1., 1., -1.));
    let faces: [&[Vec3]; 5] = [&[a, b, e, f], &[c, d, f, e], &[d, c, b, a], &[b, c, e], &[d, a, f]];
    let (mut pos, mut nor, mut uv, mut idx) = (vec![], vec![], vec![], vec![]);
    for face in faces {
        let n = (face[1] - face[0]).cross(face[2] - face[0]).normalize_or(Vec3::Y);
        let first = pos.len() as u32;
        for (i, v) in face.iter().enumerate() {
            pos.push(v.to_array());
            nor.push(n.to_array());
            uv.push([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]][i]);
        }
        for i in 1..face.len() as u32 - 1 { idx.extend([first, first + i, first + i + 1]); }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv).with_inserted_indices(Indices::U32(idx))
}

/// Blocks that look the same share mesh and material, so they are drawn together.
#[derive(Resource, Default)]
pub(crate) struct Shared {
    meshes: HashMap<(Shape, [u32; 3]), Handle<Mesh>>,
    materials: HashMap<[u32; 7], Handle<StandardMaterial>>,
}

pub(crate) fn show(
    mut commands: Commands, (blocks, all): (Query<Entity, (With<Block>, Or<(Changed<Block>, Changed<Tint>)>)>, Query<(&Block, Option<&Tint>)>), (mut removed, mut plain): (RemovedComponents<Block>, RemovedComponents<Tint>),
    (mut shared, mut meshes, mut materials): (ResMut<Shared>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for e in removed.read() { if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>(); } }
    for e in blocks.iter().chain(plain.read()) {
        let Ok((b, tint)) = all.get(e) else { continue };
        let color = tint.map_or(b.color, |t| t.0);
        // Dragging a value in the editor makes many that are never seen again.
        if shared.meshes.len() > 500 { shared.meshes.clear(); }
        if shared.materials.len() > 500 { shared.materials.clear(); }
        let mesh = shared.meshes.entry((b.shape, b.size.to_array().map(f32::to_bits))).or_insert_with(|| meshes.add(b.mesh())).clone();
        let c = color.to_linear();
        let key = [c.red, c.green, c.blue, c.alpha, b.roughness, b.metal, b.glow].map(f32::to_bits);
        let material = shared.materials.entry(key).or_insert_with(|| materials.add(StandardMaterial {
            base_color: color, perceptual_roughness: b.roughness.clamp(0.05, 1.0), metallic: b.metal.clamp(0.0, 1.0),
            // Not affected by the camera's exposure, so 1 is white in every light.
            emissive: c * b.glow,
            alpha_mode: if c.alpha < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque }, ..default()
        })).clone();
        commands.entity(e).try_insert((Mesh3d(mesh), MeshMaterial3d(material)));
    }
}

pub(crate) struct BlockPlugin;
impl Plugin for BlockPlugin {
    fn build(&self, app: &mut App) { app.game_component::<Block>().init_resource::<Shared>().add_systems(Update, show.before(crate::KitSystems::Prepare)); }
}
