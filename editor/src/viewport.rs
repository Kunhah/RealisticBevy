//! Clicking and drawing in the 3D view.
use crate::{Command, Editor, stage::{self, Sample, Subject, Thing}};
use bevy::{
    camera::primitives::Aabb,
    ecs::system::SystemParam,
    gizmos::transform_gizmo::{TransformGizmoFocus, TransformGizmoSettings, TransformGizmoState},
    input::mouse::MouseWheel,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility},
    prelude::*,
    window::PrimaryWindow,
};
use stillwood::{guest::Frame, prelude::*};
use stillwood_kit::terrain::{Brush, Field, Terrain};

/// What the cursor points at.
#[derive(SystemParam)]
pub struct Pointer<'w, 's> {
    pub window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<EngineCamera>>,
    objects: Query<'w, 's, (), (With<Placed>, Without<Unsaved>)>,
    parents: Query<'w, 's, &'static ChildOf>,
    pieces: Query<'w, 's, &'static Piece>,
    shown: Query<'w, 's, (), With<Subject>>,
    boxes: Query<'w, 's, (Entity, &'static Aabb, &'static GlobalTransform, &'static ViewVisibility)>,
    points: Query<'w, 's, (Entity, &'static GlobalTransform), (With<Placed>, Without<Unsaved>, Without<Aabb>, Without<Children>)>,
    cast: MeshRayCast<'w, 's>,
    frame: Res<'w, Frame>,
}
impl Pointer<'_, '_> {
    pub fn pixel(&self, at: Vec3) -> Option<Vec2> { self.camera.0.world_to_viewport(self.camera.1, at).ok() }
    pub fn ray(&self) -> Option<Ray3d> { self.camera.0.viewport_to_world(self.camera.1, self.window.cursor_position()?).ok() }
    fn object(&self, mut e: Entity) -> Option<Entity> {
        loop {
            if self.objects.contains(e) { return Some(e); }
            // Things of another level belong to what brought them.
            if let Ok(p) = self.pieces.get(e) { return Some(p.of); }
            e = self.parents.get(e).ok()?.parent();
        }
    }
    /// The nearest surface along a ray, leaving out previews.
    pub fn surface(&mut self, ray: Ray3d) -> Option<(Entity, Vec3, f32)> {
        let (parents, shown) = (&self.parents, &self.shown);
        let real = |e: Entity| !shown.contains(e) && !parents.iter_ancestors(e).any(|p| shown.contains(p));
        let settings = MeshRayCastSettings::default().with_visibility(RayCastVisibility::VisibleInView).with_filter(&real);
        self.cast.cast_ray(ray, &settings).first().map(|(e, h)| (*e, h.point, h.distance))
    }
    /// The object under the cursor.
    fn pick(&mut self) -> Option<Entity> {
        let ray = self.ray()?;
        let hit = self.surface(ray);
        // Things without a shape, such as lamps and zones, are chosen by their sign. They can be behind something.
        let cursor = self.window.cursor_position()?;
        let sign = self.points.iter().filter_map(|(e, t)| Some((e, self.camera.0.world_to_viewport(self.camera.1, t.translation()).ok()?.distance(cursor), t.translation().distance(ray.origin))))
            .filter(|p| p.1 < 13.0 && p.2 < SIGNS * self.frame.unit()).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, ..)) = sign { return Some(e); }
        // Far away, trees are flat pictures turned by the graphics card, which a ray cannot hit. Their boxes stand in.
        let far = self.boxes.iter().filter(|b| b.3.get()).filter_map(|(e, b, t, _)| {
            let place = t.affine().inverse();
            let (from, dir) = (place.transform_point3(ray.origin), place.transform_vector3(*ray.direction));
            // The middle of the box only: the corners of a tree's box are air.
            let half = Vec3::from(b.half_extents) * Vec3::new(0.5, 1.0, 0.5);
            let (a, z) = ((Vec3::from(b.center) - half - from) / dir, (Vec3::from(b.center) + half - from) / dir);
            let (near, end) = (a.min(z).max_element(), a.max(z).min_element());
            (near > 30.0 * self.frame.unit() && near < end).then_some((self.object(e)?, near))
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        let near = hit.and_then(|(e, _, d)| Some((self.object(e)?, d)));
        match (near, far, hit) {
            (Some(n), Some(f), _) => Some(if n.1 <= f.1 { n.0 } else { f.0 }),
            (Some(n), None, _) => Some(n.0),
            // Something else, such as the ground, may be in front.
            (None, Some(f), h) if h.is_none_or(|h| h.2 > f.1) => Some(f.0),
            _ => None,
        }
    }
}

/// Signs are shown up to this many metres away.
pub const SIGNS: f32 = 60.0;

pub fn snapped(p: Vec3, gizmo: &TransformGizmoSettings, frame: &Frame) -> Vec3 {
    let Some(s) = gizmo.snap_translate else { return p };
    let (s, m) = (s / frame.unit(), frame.metres(p));
    frame.place(Vec3::new((m.x / s).round() * s, m.y, (m.z / s).round() * s))
}

/// Turned around the way up.
pub fn turned(frame: &Frame, angle: f32) -> Quat { Quat::from_axis_angle(*frame.up(), angle) }

pub fn click(
    (buttons, keys, mode, time): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>, Res<State<Mode>>, Res<Time<bevy::time::Real>>),
    (gizmo, settings, focused): (Res<TransformGizmoState>, Res<TransformGizmoSettings>, Query<(), With<TransformGizmoFocus>>),
    mut pointer: Pointer, mut editor: ResMut<Editor>, (mut wait, mut seed): (Local<f32>, Local<u32>),
) {
    if *mode.get() != Mode::Edit { return; }
    let inside = editor.in_view(&pointer.window);
    if let Some(thing) = editor.placing.clone() {
        let drop = editor.dragging && buttons.just_released(MouseButton::Left);
        if drop && !inside { (editor.placing, editor.dragging) = (None, false); return; }
        *wait -= time.delta_secs();
        let spray = editor.spray && !editor.dragging && matches!(thing, Thing::Model(_) | Thing::Prefab(_) | Thing::Template(_));
        if spray && inside && buttons.pressed(MouseButton::Left) && *wait <= 0.0 {
            *wait = 0.07;
            let mut r = || { *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (*seed >> 8) as f32 / (1 << 24) as f32 };
            let Some((_, middle, _)) = pointer.ray().and_then(|ray| pointer.surface(ray)) else { return };
            let (far, around, turn) = (r().sqrt() * editor.brush_size, r() * std::f32::consts::TAU, r() * std::f32::consts::TAU);
            let above = middle + pointer.frame.place(Vec3::new(around.cos() * far, 60.0, around.sin() * far));
            // Not on top of each other.
            if let Some((e, at, _)) = pointer.surface(Ray3d::new(above, -pointer.frame.up())) && pointer.object(e).is_none_or(|o| Some(o) == pointer.ray().and_then(|r| pointer.surface(r)).and_then(|h| pointer.object(h.0))) {
                editor.commands.push(Command::Put(thing, at, turned(&pointer.frame, turn), None));
            }
            return;
        }
        if spray || !(drop || (inside && !editor.dragging && buttons.just_pressed(MouseButton::Left))) { return; }
        let on = matches!(thing, Thing::Material(_) | Thing::Picture(_));
        let (object, hit) = (if on { pointer.pick() } else { None }, pointer.ray().and_then(|ray| pointer.surface(ray).map(|h| h.1).or_else(|| ground(ray, &pointer.frame))));
        let Some(at) = hit else { return };
        let (at, turn) = (snapped(at, &settings, &pointer.frame), turned(&pointer.frame, editor.turn));
        editor.commands.push(Command::Put(thing, at, turn, object));
        // Shift keeps going.
        if !keys.pressed(KeyCode::ShiftLeft) || editor.dragging { (editor.placing, editor.dragging) = (None, false); }
        return;
    }
    if !buttons.just_pressed(MouseButton::Left) || !inside || editor.brush.is_some() || editor.shape.busy() { return; }
    if !focused.is_empty() && (gizmo.active || gizmo.hovered_axis.is_some()) { return; }
    let found = pointer.pick();
    if editor.connecting {
        if let (Some(from), Some(to)) = (editor.chosen, found) && from != to { editor.commands.push(Command::Connect(from, to)); }
        editor.connecting = keys.pressed(KeyCode::ShiftLeft);
        return;
    }
    if keys.pressed(KeyCode::ShiftLeft) { if let Some(e) = found { editor.choose_also(e); } } else { editor.choose(found); }
}

/// Where there is nothing yet, things are put at height 0.
pub fn ground(ray: Ray3d, frame: &Frame) -> Option<Vec3> {
    let up = *frame.up();
    let far = -ray.origin.dot(up) / ray.direction.dot(up);
    (far > 0.0 && far < 200.0 * frame.unit()).then(|| ray.get_point(far))
}

/// Shows what is about to be placed.
pub fn ghost(world: &mut World) {
    let wheel: f32 = world.resource_mut::<Messages<MouseWheel>>().iter_current_update_messages().map(|w| w.y.signum()).sum();
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let inside = world.query_filtered::<&Window, With<PrimaryWindow>>().single(world).is_ok_and(|w| world.resource::<Editor>().in_view(w));
    let flat = world.resource::<Editor>().flat.on;
    let want = world.resource::<Editor>().placing.clone().filter(|t| edit && inside && !flat && !matches!(t, Thing::Material(_) | Thing::Picture(_) | Thing::Sound(_) | Thing::Screen(_)));
    if want.is_some() && wheel != 0.0 { world.resource_mut::<Editor>().turn += wheel * 15f32.to_radians(); }
    let old = world.resource_mut::<Editor>().ghost.take();
    let keep = old.filter(|(t, e)| { let same = want.as_ref() == Some(t); if !same && world.get_entity(*e).is_ok() { world.despawn(*e); } same && world.get_entity(*e).is_ok() });
    let Some(thing) = want else { return };
    let Ok(Some(at)) = world.run_system_cached(|mut p: Pointer| p.ray().and_then(|r| p.surface(r).map(|h| h.1).or_else(|| ground(r, &p.frame)))) else { return };
    let e = match keep { Some((_, e)) => Some(e), None => stage::show(world, &thing, Transform::default(), Sample::Ball) };
    let Some(e) = e else { return };
    let frame = *world.resource::<Frame>();
    let (at, turn) = (snapped(at, world.resource::<TransformGizmoSettings>(), &frame), world.resource::<Editor>().turn);
    if let Some(mut t) = world.get_mut::<Transform>(e) { *t = Transform::from_translation(at).with_rotation(turned(&frame, turn)); }
    world.resource_mut::<Editor>().ghost = Some((thing, e));
}

/// Brushes for the ground.
pub fn sculpt(
    (buttons, time, mode): (Res<ButtonInput<MouseButton>>, Res<Time<bevy::time::Real>>, Res<State<Mode>>), pointer: Pointer, mut editor: ResMut<Editor>,
    mut grounds: Query<(Entity, &mut Terrain, &mut Field, &Transform)>, mut gizmos: Gizmos, mut busy: Local<bool>,
) {
    let Some(brush) = editor.brush.filter(|_| *mode.get() == Mode::Edit) else { *busy = false; return };
    let Some((_, mut terrain, mut field, place)) = grounds.iter_mut().find(|g| Some(g.0) == editor.chosen) else { editor.brush = None; return };
    if *busy && !buttons.pressed(MouseButton::Left) {
        *busy = false;
        field.bypass_change_detection().write(&mut terrain);
    }
    if !editor.in_view(&pointer.window) && !*busy { return; }
    let Some(hit) = pointer.ray().and_then(|r| field.hit(r.origin - place.translation, *r.direction)) else { return };
    let size = editor.brush_size;
    let ring = |r: f32| (0..=48).map(move |i| i as f32 / 48.0 * std::f32::consts::TAU).map(move |a| hit + Vec3::new(a.cos(), 0.0, a.sin()) * r);
    for (r, c) in [(size, Color::srgb(1.0, 0.8, 0.3)), (size * 0.5, Color::srgba(1.0, 0.8, 0.3, 0.4))] { gizmos.linestrip(ring(r).map(|p| place.translation + p.with_y(field.height(p.x, p.z) + 0.06)), c); }
    if buttons.just_pressed(MouseButton::Left) { *busy = true; }
    if !*busy { return; }
    // Metres, or shares, per second.
    let speed = match brush { Brush::Raise | Brush::Lower => 6.0, _ => 10.0 };
    field.stroke(brush, hit.xz(), size, editor.brush_power * speed * time.delta_secs().min(0.05));
}

/// Middle and size of an object with everything below it.
pub fn bounds(world: &World, e: Entity) -> Option<(Vec3, Vec3)> {
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    let mut list = vec![e];
    while let Some(e) = list.pop() {
        if let Some(children) = world.get::<Children>(e) { list.extend(children.iter()); }
        let (Some(b), Some(t)) = (world.get::<Aabb>(e), world.get::<GlobalTransform>(e)) else { continue };
        for i in 0..8 {
            let corner = Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) * 2.0 - 1.0;
            let p = t.transform_point(Vec3::from(b.center) + Vec3::from(b.half_extents) * corner);
            (low, high) = (low.min(p), high.max(p));
        }
    }
    if low.x > high.x { let p = world.get::<GlobalTransform>(e)?.translation(); return Some((p, Vec3::splat(0.5))); }
    Some(((low + high) * 0.5, high - low))
}

/// Boxes around the chosen objects.
pub fn outline(world: &mut World) {
    if *world.resource::<State<Mode>>().get() != Mode::Edit { return; }
    let editor = world.resource::<Editor>();
    // The ground has an edge of its own.
    if editor.brush.is_some() { return; }
    let boxes: Vec<(Vec3, Vec3, bool)> = editor.all().into_iter().enumerate().filter_map(|(i, e)| bounds(world, e).map(|(m, s)| (m, s, i == 0))).collect();
    let _ = world.run_system_cached_with(|In(boxes): In<Vec<(Vec3, Vec3, bool)>>, mut gizmos: Gizmos| for (middle, size, first) in boxes {
        gizmos.cube(Transform::from_translation(middle).with_scale(size), if first { Color::srgb(1.0, 0.62, 0.2) } else { Color::srgb(0.35, 0.75, 1.0) });
    }, boxes);
}
