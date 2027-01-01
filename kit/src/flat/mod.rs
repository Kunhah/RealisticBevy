//! 2D levels: pictures, tiles and a camera that looks straight at them. They stand in the same world as everything else,
//! in the plane of X and Y, so signals, zones, movers, sounds, particles, lamps and bodies work here as they do in 3D.
//! A level is flat as soon as an object in it has a `FlatView`.
pub mod make;
pub mod play;
pub mod ready;
pub mod tiles;
pub mod walk;

use crate::{KitSystems, timeline::Tint};
use bevy::{
    asset::RenderAssetUsages, camera::visibility::RenderLayers, image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{NotShadowCaster, NotShadowReceiver}, mesh::{Indices, PrimitiveTopology}, platform::collections::HashMap, prelude::*,
};
use stillwood::{prelude::*, textures::{Kind, with_mips}};

/// Makes the level flat, and says how it is seen. Its place is what the camera shows where there is no `Hero` to follow.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct FlatView {
    /// How much is seen from top to bottom. A tile is usually 1 high.
    pub height: f32,
    pub background: Color,
    /// The camera goes along with the `Hero`.
    pub follow: bool,
    /// How quickly it catches up. 0 is at once.
    pub ease: f32,
    /// The camera never shows anything outside of an area of this size around the object. 0 has no limits.
    pub limits: Vec2,
    /// Pull downwards. 0 for a game seen from above.
    pub gravity: f32,
    /// Light on pictures that are `lit`. White shows them as they were drawn.
    pub light: Color,
    /// Bright things shine beyond their edges.
    pub bloom: f32,
    /// How many pixels of a picture are 1 wide, for pictures put into the level.
    pub pixels: f32,
}
impl Default for FlatView {
    fn default() -> Self { Self { height: 12.0, background: Color::srgb(0.36, 0.62, 0.86), follow: true, ease: 8.0, limits: Vec2::ZERO, gravity: 32.0, light: Color::WHITE, bloom: 0.0, pixels: 16.0 } }
}

/// A picture, or a coloured shape without a file. Its middle is the object's place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Picture {
    /// A file in the asset folder, such as `textures/hero.png`.
    pub file: String,
    pub size: Vec2,
    /// The pictures of a sheet, side by side and below each other.
    pub columns: u32,
    pub rows: u32,
    /// Which one of them, from the top left.
    pub frame: u32,
    pub color: Color,
    /// Those with a higher number are in front.
    pub layer: i32,
    pub flip: bool,
    /// A disc instead of a rectangle, for shapes without a file.
    pub round: bool,
    /// Soft when enlarged, for drawings and photographs. Without it, pixels stay sharp.
    pub smooth: bool,
    /// Lamps and the light of the `FlatView` fall on it.
    pub lit: bool,
    /// Brighter than white, for `FlatView::bloom`.
    pub glow: f32,
    /// Within a layer, whatever is lower is in front. For things that stand, in a game seen from above.
    pub standing: bool,
    /// How often it is repeated across and down. Not for sheets.
    pub repeat: Vec2,
}
impl Default for Picture {
    fn default() -> Self {
        Self { file: String::new(), size: Vec2::ONE, columns: 1, rows: 1, frame: 0, color: Color::WHITE, layer: 0, flip: false, round: false, smooth: false, lit: false, glow: 0.0, standing: false, repeat: Vec2::ONE }
    }
}

/// Plays pictures of a sheet one after another, over and over: water, flames, coins.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Picture)]
pub struct Flipbook {
    pub first: u32,
    pub count: u32,
    /// Pictures per second.
    pub speed: f32,
    /// Stays at the last one instead.
    pub once: bool,
}
impl Default for Flipbook { fn default() -> Self { Self { first: 0, count: 4, speed: 8.0, once: false } } }

/// Moves along with the camera and so seems far away: 0 is part of the level, 1 stays where it is on the screen.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Parallax { pub follow: Vec2 }
impl Default for Parallax { fn default() -> Self { Self { follow: Vec2::splat(0.5) } } }

/// Which frame a picture shows now, when something else than its own `frame` says so.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose { pub frame: Option<u32>, pub flip: bool, /** Squashed or stretched. */ pub scale: Vec2, /** Blinks after being hurt. */ pub hidden: bool }

/// The editor looks around by itself while the game does not run.
#[derive(Resource, Default)]
pub struct Eye { pub height: Option<f32> }

/// How far in front of the plane the camera is. Layers have room below it.
pub const FAR_OFF: f32 = 200.0;
/// Between two layers.
pub const LAYER: f32 = 0.5;

/// Whether the level is flat.
pub fn is_flat(views: Query<(), With<FlatView>>) -> bool { !views.is_empty() }

// ---------------------------------------------------------------- drawing

/// Pictures and tiles that look the same share a material, and frames of equal shape a mesh.
#[derive(Resource, Default)]
pub struct Shared {
    materials: HashMap<String, Handle<StandardMaterial>>,
    quads: HashMap<[u32; 6], Handle<Mesh>>,
    disc: Option<Handle<Mesh>>,
    /// How each file should be read by the graphics card: smooth or not.
    images: HashMap<AssetId<Image>, (Handle<Image>, bool)>,
}
pub struct Paint<'a> { pub file: &'a str, pub color: Color, pub smooth: bool, pub lit: bool, pub glow: f32, pub sheet: bool }

impl Shared {
    pub fn material(&mut self, paint: Paint, server: &AssetServer, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        if self.materials.len() > 500 { self.materials.clear(); }
        let c = paint.color.to_linear();
        let key = format!("{}|{:?}|{}|{}|{}", paint.file, c, paint.smooth, paint.lit, paint.glow);
        let images = &mut self.images;
        self.materials.entry(key).or_insert_with(|| {
            let image = (!paint.file.is_empty()).then(|| server.load::<Image>(paint.file.to_string()));
            // Smaller copies of a sheet would mix its pictures.
            if let Some(i) = &image { images.insert(i.id(), (i.clone(), paint.smooth && !paint.sheet)); }
            let bright = 1.0 + paint.glow.max(0.0);
            materials.add(StandardMaterial {
                base_color: LinearRgba { red: c.red * bright, green: c.green * bright, blue: c.blue * bright, alpha: c.alpha }.into(), base_color_texture: image,
                unlit: !paint.lit, alpha_mode: AlphaMode::Blend, cull_mode: None, perceptual_roughness: 1.0, reflectance: 0.0, fog_enabled: false, ..default()
            })
        }).clone()
    }
    /// How a file is read by the graphics card, for one that is not drawn here.
    pub fn keep(&mut self, image: &Handle<Image>, smooth: bool) { self.images.entry(image.id()).or_insert_with(|| (image.clone(), smooth)); }
    fn quad(&mut self, uv: Rect, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        if self.quads.len() > 1000 { self.quads.clear(); }
        let key = [uv.min.x, uv.min.y, uv.max.x, uv.max.y, 0.0, 0.0].map(f32::to_bits);
        self.quads.entry(key).or_insert_with(|| { let mut b = Quads::default(); b.add(Rect::from_center_size(Vec2::ZERO, Vec2::ONE), uv); meshes.add(b.mesh()) }).clone()
    }
}

/// Many rectangles in one mesh.
#[derive(Default)]
pub(crate) struct Quads { pos: Vec<[f32; 3]>, uv: Vec<[f32; 2]> }
impl Quads {
    /// `uv` counts from the top left of the picture.
    pub fn add(&mut self, at: Rect, uv: Rect) {
        self.pos.extend([[at.min.x, at.min.y, 0.0], [at.max.x, at.min.y, 0.0], [at.max.x, at.max.y, 0.0], [at.min.x, at.max.y, 0.0]]);
        self.uv.extend([[uv.min.x, uv.max.y], [uv.max.x, uv.max.y], [uv.max.x, uv.min.y], [uv.min.x, uv.min.y]]);
    }
    pub fn mesh(self) -> Mesh {
        let n = self.pos.len() as u32;
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n as usize])
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_indices(Indices::U32((0..n / 4).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i * 4 + k)).collect()))
    }
}

/// The part of a sheet that holds this frame. A hair smaller, so that its neighbours do not show at the edges.
pub(crate) fn frame_uv(columns: u32, rows: u32, frame: u32) -> Rect {
    let (columns, rows) = (columns.max(1), rows.max(1));
    if columns * rows == 1 { return Rect::new(0.0, 0.0, 1.0, 1.0); }
    let frame = frame % (columns * rows);
    let (size, at) = (Vec2::new(1.0 / columns as f32, 1.0 / rows as f32), Vec2::new((frame % columns) as f32, (frame / columns) as f32));
    Rect::from_corners((at + 0.004) * size, (at + 0.996) * size)
}

fn sampler(smooth: bool) -> ImageSampler {
    let filter = if smooth { ImageFilterMode::Linear } else { ImageFilterMode::Nearest };
    ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, mag_filter: filter, min_filter: filter, mipmap_filter: filter, ..default() })
}
/// Files know nothing of this, and may be loaded again at any time.
fn sharpen(shared: Res<Shared>, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (id, (_, smooth)) in &shared.images {
        let Some(old) = images.get(*id) else { continue };
        let want = sampler(*smooth);
        let small = *smooth && old.data.is_some() && old.texture_descriptor.mip_level_count == 1 && old.texture_descriptor.format == bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb && old.size().max_element() > 1;
        if !small && (old.sampler == want || *smooth && old.texture_descriptor.mip_level_count > 1) { continue; }
        // The new sampler only counts together with the picture.
        let mut new = old.clone();
        if small { new = with_mips(new, Kind::Color); } else { new.sampler = want; }
        if let Some(mut i) = images.get_mut(*id) { *i = new; }
        // Materials keep the picture they were made with until they change themselves.
        for m in shared.materials.values() { if materials.get(m).is_some_and(|m| m.base_color_texture.as_ref().is_some_and(|t| t.id() == *id)) && let Some(mut m) = materials.get_mut(m) { let _ = &mut *m; } }
    }
}

/// What draws a picture, below its object.
#[derive(Component)]
pub struct DrawnBy(pub Entity);
#[derive(Component)]
pub(crate) struct Drawing;

fn draw(
    mut commands: Commands, changed: Query<Entity, (With<Picture>, Or<(Changed<Picture>, Changed<Pose>, Changed<Tint>)>)>, all: Query<(Entity, &Picture, Option<&Pose>, Option<&DrawnBy>, Option<&RenderLayers>, Option<&Tint>)>, mut plain: RemovedComponents<Tint>,
    mut parts: Query<(&mut Transform, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<Drawing>>, mut removed: RemovedComponents<Picture>, old: Query<&DrawnBy, Without<Picture>>,
    (mut shared, server, mut meshes, mut materials): (ResMut<Shared>, Res<AssetServer>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for e in removed.read() { if let Ok(d) = old.get(e) { commands.entity(d.0).try_despawn(); commands.entity(e).try_remove::<DrawnBy>(); } }
    for (e, p, pose, drawn, layers, tint) in changed.iter().chain(plain.read()).filter_map(|e| all.get(e).ok()) {
        let pose = pose.copied().unwrap_or(Pose { scale: Vec2::ONE, ..default() });
        let scale = if pose.scale == Vec2::ZERO { Vec2::ONE } else { pose.scale };
        let mesh = if p.round && p.file.is_empty() { shared.disc.get_or_insert_with(|| meshes.add(Circle::new(0.5).mesh().resolution(64).build())).clone() } else {
            let mut uv = frame_uv(p.columns, p.rows, pose.frame.unwrap_or(p.frame));
            if p.columns * p.rows <= 1 { uv.max *= p.repeat.max(Vec2::splat(0.01)); }
            shared.quad(uv, &mut meshes)
        };
        let material = shared.material(Paint { file: &p.file, color: tint.map_or(p.color, |t| t.0), smooth: p.smooth, lit: p.lit, glow: p.glow, sheet: p.columns * p.rows > 1 }, &server, &mut materials);
        let flip = if p.flip != pose.flip { -1.0 } else { 1.0 };
        let place = Transform::from_xyz(0.0, (scale.y - 1.0) * 0.5 * p.size.y, p.layer as f32 * LAYER).with_scale((p.size * scale * Vec2::new(flip, 1.0)).extend(1.0));
        let seen = if pose.hidden { Visibility::Hidden } else { Visibility::Inherited };
        if let Some((mut t, mut m, mut s, mut v)) = drawn.and_then(|d| parts.get_mut(d.0).ok()) {
            let z = if p.standing { t.translation.z } else { place.translation.z };
            t.set_if_neq(Transform { translation: place.translation.with_z(z), ..place });
            if m.0 != mesh { m.0 = mesh; }
            if s.0 != material { s.0 = material; }
            v.set_if_neq(seen);
            continue;
        }
        let part = commands.spawn((Drawing, Unsaved, ChildOf(e), place, seen, Mesh3d(mesh), MeshMaterial3d(material), NotShadowCaster, NotShadowReceiver, layers.cloned().unwrap_or_default())).id();
        commands.entity(e).try_insert(DrawnBy(part));
    }
}

/// Within its layer, whatever has its feet lower is in front.
fn stand(pictures: Query<(&Picture, &DrawnBy, &Transform), Or<(Changed<Transform>, Changed<Picture>, Added<DrawnBy>)>>, mut parts: Query<&mut Transform, (With<Drawing>, Without<Picture>)>) {
    for (p, drawn, place) in &pictures {
        if !p.standing { continue; }
        let feet = place.translation.y - p.size.y * 0.5 * place.scale.y.abs();
        let z = p.layer as f32 * LAYER + (-feet * 0.0005).clamp(-0.24, 0.24);
        if let Ok(mut t) = parts.get_mut(drawn.0) && t.translation.z != z { t.translation.z = z; }
    }
}

fn flip_pages(mut books: Query<(Entity, &Flipbook, Option<&mut Pose>, Has<walk::Moves>)>, mut commands: Commands, (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>), mut ages: Local<HashMap<Entity, f32>>) {
    // Also seen while editing, when the game's clock may stand.
    let edit = *mode.get() == Mode::Edit;
    let dt = if edit { real.delta_secs() } else { time.delta_secs() };
    if ages.len() > books.iter().len() + 100 { ages.retain(|e, _| books.contains(*e)); }
    for (e, b, pose, moves) in &mut books {
        if moves { continue; }
        let age = ages.entry(e).or_insert(0.0);
        *age += dt;
        let step = (*age * b.speed.max(0.0)) as u32;
        let frame = Some(b.first + if b.once && !edit { step.min(b.count.max(1) - 1) } else { step % b.count.max(1) });
        match pose { Some(mut p) => if p.frame != frame { p.frame = frame; }, None => { commands.entity(e).try_insert(Pose { frame, scale: Vec2::ONE, ..default() }); } }
    }
}

// ---------------------------------------------------------------- the camera

type Views<'w, 's> = Query<'w, 's, (&'static FlatView, &'static GlobalTransform), (With<Placed>, Without<Unsaved>, Without<crate::particles::SeenBy>)>;

/// The engine's camera becomes flat with the level, and is itself again without it.
fn follow_view(
    mut commands: Commands, views: Views, eye: Res<Eye>, mode: Res<State<Mode>>,
    mut cameras: Query<(Entity, &mut Transform, Option<&mut Flat>), With<EngineCamera>>, mut before: Local<Option<Transform>>,
) {
    let view = views.iter().next();
    for (e, mut place, flat) in &mut cameras {
        let Some((v, home)) = view else {
            if flat.is_some() { commands.entity(e).remove::<(Flat, AmbientLight)>(); if let Some(old) = before.take() { *place = old; } }
            continue;
        };
        let height = eye.height.filter(|_| *mode.get() == Mode::Edit).unwrap_or(v.height).clamp(0.1, 5000.0);
        let want = Flat { height, background: v.background, bloom: v.bloom };
        match flat {
            Some(mut f) => { f.set_if_neq(want); }
            None => {
                *before = Some(*place);
                *place = Transform::from_translation(home.translation().xy().extend(FAR_OFF));
                commands.entity(e).insert(want);
            }
        }
        commands.entity(e).insert(AmbientLight { color: v.light, brightness: 1000.0, ..default() });
        if place.rotation != Quat::IDENTITY || place.translation.z != FAR_OFF { place.rotation = Quat::IDENTITY; place.translation.z = FAR_OFF; }
    }
}

fn look(
    views: Views, heroes: Query<&Transform, (With<walk::Hero>, Without<EngineCamera>)>, time: Res<Time>, mut fresh: Local<bool>, entered: Res<State<Mode>>,
    mut cameras: Query<(&mut Transform, &Camera, &Flat), With<EngineCamera>>,
) {
    let (Some((v, home)), Ok((mut place, camera, flat))) = (views.iter().next(), cameras.single_mut()) else { *fresh = true; return };
    if entered.is_changed() { *fresh = true; }
    let home = home.translation().xy();
    let mut want = heroes.iter().next().filter(|_| v.follow).map_or(home, |h| h.translation.xy());
    if v.limits != Vec2::ZERO && let Some(size) = camera.logical_viewport_size() {
        let half = Vec2::new(flat.height * size.x / size.y.max(1.0), flat.height) * 0.5;
        // Where the area is smaller than the view, its middle is shown.
        let room = (v.limits * 0.5 - half).max(Vec2::ZERO);
        for i in 0..2 { if v.limits[i] > 0.0 { want[i] = want[i].clamp(home[i] - room[i], home[i] + room[i]); } }
    }
    let far = want.distance(place.translation.xy());
    // Far away is another place, not a movement.
    let part = if v.ease <= 0.0 || std::mem::take(&mut *fresh) || far > flat.height * 2.0 { 1.0 } else { 1.0 - (-v.ease * time.delta_secs()).exp() };
    let new = place.translation.xy().lerp(want, part);
    if new != place.translation.xy() { place.translation = new.extend(place.translation.z); }
}

/// Where a picture in the distance belongs, and where the camera was then.
#[derive(Component)]
struct Distant(Vec2);

fn parallax(mut commands: Commands, views: Views, cameras: Query<&Transform, With<EngineCamera>>, mut all: Query<(Entity, &Parallax, &mut Transform, Option<&Distant>), Without<EngineCamera>>) {
    let (Some((_, home)), Ok(camera)) = (views.iter().next(), cameras.single()) else { return };
    let moved = camera.translation.xy() - home.translation().xy();
    for (e, p, mut place, distant) in &mut all {
        let start = distant.map_or(place.translation.xy(), |d| d.0);
        if distant.is_none() { commands.entity(e).try_insert(Distant(start)); }
        let want = (start + moved * p.follow).extend(place.translation.z);
        if place.translation != want { place.translation = want; }
    }
}

/// Things in a flat level fall as it says.
fn pull(views: Views, gravity: Option<ResMut<avian3d::prelude::Gravity>>, mut before: Local<Option<Vec3>>) {
    let Some(mut g) = gravity else { return };
    match (views.iter().next(), *before) {
        (Some((v, _)), old) => { let want = Vec3::NEG_Y * v.gravity; if old.is_none() { *before = Some(g.0); } if g.0 != want { g.0 = want; } }
        (None, Some(old)) => { g.0 = old; *before = None; }
        _ => {}
    }
}

fn rest(mut commands: Commands, all: Query<(Entity, Option<&Distant>, Option<&Pose>), Or<(With<Distant>, With<Pose>)>>, mut places: Query<&mut Transform>) {
    for (e, d, _) in &all {
        if let (Some(d), Ok(mut t)) = (d, places.get_mut(e)) { t.translation = d.0.extend(t.translation.z); }
        commands.entity(e).try_remove::<(Distant, Pose)>();
    }
}

/// Pictures alone, for games that have a world of their own.
pub(crate) struct PicturePlugin;
impl Plugin for PicturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shared>().game_component::<Picture>().game_component::<Flipbook>()
            .add_systems(Update, (flip_pages, draw, stand).chain().after(KitSystems::React))
            .add_systems(PreUpdate, sharpen.run_if(resource_exists::<Messages<AssetEvent<Image>>>))
            .add_plugins(tiles::TilesPlugin);
    }
}

pub(crate) struct FlatPlugin;
impl Plugin for FlatPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PicturePlugin).init_resource::<Eye>().game_component::<FlatView>().game_component::<Parallax>()
            .add_systems(Update, (follow_view.before(KitSystems::Prepare), pull.before(KitSystems::Prepare), (look, parallax).chain().after(KitSystems::Move).before(KitSystems::React).run_if(in_state(Mode::Play))))
            .add_systems(OnExit(Mode::Play), rest)
            .add_plugins((walk::WalkPlugin, play::PlayPlugin));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_are_counted_from_the_top_left() {
        let r = frame_uv(4, 2, 5);
        assert!(r.min.x > 0.25 && r.max.x < 0.5 && r.min.y > 0.5 && r.max.y < 1.0);
        assert_eq!(frame_uv(4, 2, 5), frame_uv(4, 2, 13), "past the end it begins again");
        assert_eq!(frame_uv(1, 1, 7), Rect::new(0.0, 0.0, 1.0, 1.0));
    }
}
