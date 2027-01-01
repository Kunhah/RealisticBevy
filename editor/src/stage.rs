//! Pictures of things that are not in the level: small ones for the browser, and a live one for the node editor. Both
//! are taken by cameras of their own, below the world and on render layers that the game does not see.
use crate::viewport;
use bevy::{
    camera::{Exposure, RenderTarget, visibility::RenderLayers}, core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping}, light::EnvironmentMapLight,
    platform::collections::HashMap, prelude::*, render::render_resource::TextureFormat,
};
use bevy_egui::{EguiTextureHandle, EguiUserTextures, egui};
use std::collections::VecDeque;
use stillwood::{capture::Compiling, graph, guest::Frame, level, model::SHADOW_LAYER, prelude::*};
use stillwood_kit::{particles::SeenBy, prelude::*};

/// Something the browser offers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Thing {
    Model(String),
    /// One of the `Templates`.
    Template(usize),
    Prefab(String),
    Material(String),
    Sound(String),
    Picture(String),
    Screen(String),
    /// To lie in the level and be taken.
    Item(String),
}

/// What a material is shown on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sample { #[default] Ball, Box, Sheet }

const SMALL: u32 = 128;
const LARGE: u32 = 384;
const LAYERS: [usize; 2] = [5, 6];
const PLACES: [Vec3; 2] = [Vec3::new(0.0, -300.0, 0.0), Vec3::new(120.0, -300.0, 0.0)];

/// The first of what is only shown, with everything else below it.
#[derive(Component)]
pub struct Subject;

struct Job { thing: Thing, root: Entity, camera: Entity, image: Handle<Image>, frames: u32, steady: u32, seconds: f32 }
struct Live { name: String, sample: Sample, root: Entity, camera: Entity }

#[derive(Resource, Default)]
pub struct Stage {
    /// None for things that cannot be seen.
    pub pictures: HashMap<Thing, Option<(egui::TextureId, Handle<Image>)>>,
    /// What is in sight and has no picture yet, from the last frame.
    queue: VecDeque<Thing>,
    job: Option<Job>,
    live: Option<Live>,
    /// The material to show large.
    pub want: Option<(String, Sample)>,
    pub large: Option<(egui::TextureId, Handle<Image>)>,
    /// From where, in radians.
    pub turn: Vec2,
    lights: Option<EnvironmentMapLight>,
}
impl Stage {
    pub fn ask(&mut self, thing: &Thing) {
        if !self.pictures.contains_key(thing) && !self.queue.contains(thing) && self.job.as_ref().is_none_or(|j| j.thing != *thing) { self.queue.push_back(thing.clone()); }
    }
    /// It has changed, so take another picture when it is next shown.
    pub fn forget(&mut self, thing: &Thing) { self.pictures.remove(thing); }
}

/// Make a thing below one new entity. It is never saved.
pub fn show(world: &mut World, thing: &Thing, place: Transform, sample: Sample) -> Option<Entity> {
    let root = world.spawn((Subject, place, Visibility::default())).id();
    let frame = world.resource::<Frame>().0;
    match thing {
        Thing::Model(model) => { world.spawn((Placed { model: model.clone() }, frame, Unsaved, ChildOf(root))); }
        Thing::Template(i) => {
            let fill = world.resource::<Templates>().0.get(*i)?.1;
            let mut e = world.spawn((Transform::default(), Visibility::default(), Unsaved, ChildOf(root)));
            fill(&mut e);
            let up = rest(&e);
            e.insert(frame * Transform::from_translation(up));
        }
        Thing::Prefab(name) => {
            let text = std::fs::read_to_string(prefab_file(world, name)).ok()?;
            for e in level::add_text(world, &text, Vec3::ZERO, Quat::IDENTITY).ok()? { world.entity_mut(e).insert((Unsaved, ChildOf(root))); }
        }
        Thing::Material(name) => {
            let (shape, size) = match sample { Sample::Ball => (Shape::Ball, Vec3::ONE), Sample::Box => (Shape::Box, Vec3::splat(0.8)), Sample::Sheet => (Shape::Box, Vec3::new(1.6, 0.05, 1.6)) };
            world.spawn((Block { shape, size, ..default() }, Look { material: name.clone() }, frame, Unsaved, ChildOf(root)));
        }
        Thing::Item(item) => { world.spawn((Placed::default(), Loot { item: item.clone(), ..default() }, frame * Transform::from_xyz(0.0, 0.1, 0.0), Unsaved, ChildOf(root))); }
        Thing::Sound(_) | Thing::Picture(_) | Thing::Screen(_) => { world.despawn(root); return None; }
    }
    Some(root)
}

/// How far to lift something new so that it stands on the ground.
pub fn rest(e: &EntityWorldMut) -> Vec3 {
    Vec3::Y * if let Some(b) = e.get::<Block>() { b.size.y * 0.5 } else if let Some(z) = e.get::<Zone>() { z.size.y * 0.5 } else if let Some(m) = e.get::<Mood>() { m.size.y * 0.5 } else if let Some(r) = e.get::<Room>() { r.size.y * 0.5 - 0.05 } else if e.contains::<Weather>() || e.contains::<Music>() { 2.0 } else if e.contains::<Lake>() { 0.06 } else if e.contains::<Viewpoint>() || e.contains::<Bolt>() { 1.6 } else if e.contains::<Rope>() { 2.5 } else if e.contains::<Lamp>() && !e.contains::<Emitter>() { 2.0 }
        else if let Some(m) = e.get::<Emitter>() { if m.speed < 0.0 { 7.0 } else if m.spread > 90.0 { 1.0 } else { 0.0 } } else { 0.0 }
}

pub fn prefab_file(world: &World, name: &str) -> std::path::PathBuf { world.resource::<stillwood::Engine>().assets.join("prefabs").join(format!("{name}.ron")) }

fn below(world: &World, root: Entity) -> Vec<Entity> {
    let (mut out, mut i) = (vec![root], 0);
    while i < out.len() { if let Some(c) = world.get::<Children>(out[i]) { out.extend(c.iter()); } i += 1; }
    out
}

/// Only the camera of the stage sees it. New parts appear while a model loads.
fn hide_from_game(world: &mut World, root: Entity, camera: Entity, layer: usize) {
    for e in below(world, root) {
        let layers = world.get::<RenderLayers>(e);
        if layers.is_some_and(|l| *l == RenderLayers::layer(layer) || *l == RenderLayers::layer(SHADOW_LAYER)) { continue; }
        world.entity_mut(e).insert((RenderLayers::layer(layer), SeenBy(camera)));
    }
}

/// Its middle and size, once there is something to see.
fn extent(world: &World, root: Entity) -> Option<(Vec3, Vec3)> {
    let all = below(world, root);
    if all.iter().any(|e| world.get::<Mesh3d>(*e).is_some()) {
        return all.iter().any(|e| world.get::<bevy::camera::primitives::Aabb>(*e).is_some()).then(|| viewport::bounds(world, root)).flatten();
    }
    let (e, m) = all.iter().find_map(|e| Some((*e, world.get::<Emitter>(*e)?)))?;
    // Showers are wide; a part of them shows enough.
    let far = (m.speed.abs() * m.life.min(1.0) * 0.8).max(m.size.max_element()).max(m.area.y);
    let up = if m.spread > 90.0 { 0.0 } else { far * 0.5 * m.speed.signum() };
    let frame = world.resource::<Frame>();
    Some((world.get::<GlobalTransform>(e)?.translation() + frame.place(Vec3::Y * up), Vec3::splat((far * 0.7).clamp(0.25, 2.0) * frame.unit())))
}

fn look(world: &mut World, camera: Entity, (middle, size): (Vec3, Vec3), turn: Vec2) {
    let frame = *world.resource::<Frame>();
    let from = frame.0.rotation * Quat::from_euler(EulerRot::YXZ, turn.x, -turn.y, 0.0) * Vec3::Z;
    // A field of view of 30 degrees.
    let far = (size.length() * 0.5).max(0.05 * frame.unit()) / 15f32.to_radians().sin() * 0.95;
    if let Some(mut t) = world.get_mut::<Transform>(camera) { *t = Transform::from_translation(middle + from * far).looking_at(middle, frame.up()); }
}

const VIEW: Vec2 = Vec2::new(0.6, 0.38);

fn camera(world: &mut World, pixels: u32, which: usize) -> (Entity, Handle<Image>) {
    let frame = *world.resource::<Frame>();
    if world.resource::<Stage>().lights.is_none() {
        let light = EnvironmentMapLight { intensity: 2600.0, ..EnvironmentMapLight::hemispherical_gradient(&mut world.resource_mut::<Assets<Image>>(), Color::srgb(0.75, 0.85, 1.0), Color::srgb(0.75, 0.74, 0.72), Color::srgb(0.22, 0.2, 0.18)) };
        world.resource_mut::<Stage>().lights = Some(light);
        world.spawn((DirectionalLight { illuminance: 11_000.0, ..default() }, Transform::default().looking_to(frame.place(Vec3::new(-0.55, -0.75, -0.6)), frame.up()), RenderLayers::from_layers(&LAYERS)));
    }
    let light = world.resource::<Stage>().lights.clone().unwrap();
    let image = world.resource_mut::<Assets<Image>>().add(Image::new_target_texture(pixels, pixels, TextureFormat::Rgba8UnormSrgb, None));
    let e = world.spawn((
        Camera3d::default(), Camera { order: -10 - which as isize, clear_color: ClearColorConfig::Custom(Color::srgb(0.13, 0.135, 0.145)), ..default() }, RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 30f32.to_radians(), near: 0.02, ..default() }), RenderLayers::layer(LAYERS[which]),
        Msaa::Sample4, DepthPrepass, Tonemapping::AgX, Exposure { ev100: 12.0 }, light, Transform::default(),
    )).id();
    (e, image)
}

fn picture(world: &mut World, image: &Handle<Image>) -> (egui::TextureId, Handle<Image>) {
    (world.resource_mut::<EguiUserTextures>().add_image(EguiTextureHandle::Strong(image.clone())), image.clone())
}

pub fn run(world: &mut World) {
    if !world.contains_resource::<EguiUserTextures>() { return; }
    world.resource_scope(|world, mut stage: Mut<Stage>| {
        // The camera needs the resource only for its light, which it makes once.
        let lights = stage.lights.clone();
        world.insert_resource(Stage { lights, ..default() });
        let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
        small(world, &mut stage, edit);
        large(world, &mut stage, edit);
        stage.queue.clear();
        stage.lights = world.remove_resource::<Stage>().unwrap().lights;
    });
}

/// Sparse effects such as fireflies fill a whole room. In a small picture they are drawn together and made larger.
fn closer(world: &mut World, root: Entity) {
    for e in below(world, root) {
        let Some(mut m) = world.get_mut::<Emitter>(e) else { continue };
        if m.area.max_element() < 2.0 { continue; }
        let least = if m.stretch > 0.0 { 0.03 } else { 0.07 };
        (m.area, m.rate, m.size) = (m.area.min(Vec3::new(1.6, 1.0, 1.6)), m.rate.clamp(30.0, 120.0), m.size.max(Vec2::splat(least)));
    }
}

fn small(world: &mut World, stage: &mut Stage, edit: bool) {
    let Some(mut job) = stage.job.take() else {
        if !edit { return; }
        let Some(thing) = stage.queue.pop_front() else { return };
        match show(world, &thing, Transform::from_translation(PLACES[0]), Sample::Ball) {
            Some(root) => {
                closer(world, root);
                let (camera, image) = camera(world, SMALL, 0);
                hide_from_game(world, root, camera, LAYERS[0]);
                stage.job = Some(Job { thing, root, camera, image, frames: 0, steady: 0, seconds: 0.0 });
            }
            None => { stage.pictures.insert(thing, None); }
        }
        return;
    };
    hide_from_game(world, job.root, job.camera, LAYERS[0]);
    job.frames += 1;
    job.seconds += world.resource::<Time<bevy::time::Real>>().delta_secs();
    let all = below(world, job.root);
    let server = world.resource::<AssetServer>();
    let files = all.iter().filter_map(|e| world.get::<WorldAssetRoot>(*e)).all(|r| server.is_loaded_with_dependencies(&r.0));
    let ready = files && world.resource::<Loading>().is_done() && world.resource::<Compiling>().is_done();
    let place = extent(world, job.root);
    if let Some(place) = place { look(world, job.camera, place, VIEW); if ready { job.steady += 1; } }
    let moving = all.iter().any(|e| world.get::<Emitter>(*e).is_some());
    let done = if moving { job.steady > 20 && job.seconds > 1.1 } else { job.steady > 12 };
    let empty = place.is_none() && files && job.frames > 60;
    if edit && !done && !empty && job.seconds < 20.0 { stage.job = Some(job); return; }
    world.despawn(job.root);
    world.despawn(job.camera);
    // Interrupted by Play: again later.
    if !edit && !done { return; }
    let picture = place.map(|_| picture(world, &job.image));
    stage.pictures.insert(job.thing, picture);
}

fn large(world: &mut World, stage: &mut Stage, edit: bool) {
    let want = stage.want.clone().filter(|_| edit);
    if stage.live.as_ref().map(|l| (&l.name, l.sample)) != want.as_ref().map(|w| (&w.0, w.1)) {
        if let Some(l) = stage.live.take() { world.despawn(l.root); world.despawn(l.camera); }
        if let Some((name, sample)) = want && let Some(root) = show(world, &Thing::Material(name.clone()), Transform::from_translation(PLACES[1]), sample) {
            let (camera, image) = camera(world, LARGE, 1);
            if let Some((_, old)) = stage.large.replace(picture(world, &image)) { world.resource_mut::<EguiUserTextures>().remove_image(&old); }
            if stage.turn == Vec2::ZERO { stage.turn = VIEW; }
            stage.live = Some(Live { name, sample, root, camera });
        }
    }
    let Some(l) = &stage.live else { return };
    let (root, camera) = (l.root, l.camera);
    hide_from_game(world, root, camera, LAYERS[1]);
    if let Some(place) = extent(world, root) { look(world, camera, place, stage.turn); }
}

/// Materials are photographed again once they have been saved.
pub fn watch_materials(looks: Res<graph::Looks>, mut stage: ResMut<Stage>, mut seen: Local<HashMap<String, Option<String>>>) {
    for (name, entry) in &looks.0 {
        if seen.get(name) == Some(&entry.saved) { continue; }
        seen.insert(name.clone(), entry.saved.clone());
        stage.forget(&Thing::Material(name.clone()));
    }
}
