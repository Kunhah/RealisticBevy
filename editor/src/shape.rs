//! White dots on the chosen object, to be pulled with the mouse: the points of a path, the sides of a house, block or zone,
//! doors and windows in a wall, and the line of a hinge.
use crate::{Editor, viewport::{self, Pointer}};
use bevy::{gizmos::transform_gizmo::{TransformGizmoSettings, TransformGizmoState}, prelude::*};
use bevy_egui::egui::{self, Color32, Stroke, pos2};
use stillwood::{guest::Frame, prelude::*};
use stillwood_kit::{paths::Line, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dot { Point(usize), /** A new point after this one. */ Between(usize), /** Axis and direction. */ Side(usize, f32), Hole(usize), /** Its upper right corner. */ HoleSize(usize), Hinge }
#[derive(Default)]
pub struct Shape {
    /// The point of the path that Del removes.
    pub point: Option<usize>,
    pub hover: Option<Dot>,
    grab: Option<Grab>,
}
#[derive(Clone, Debug)]
struct Grab { e: Entity, dot: Dot, /** Where the dot was. */ at: Vec3, place: Transform, size: Vec3 }
impl Shape { pub fn busy(&self) -> bool { self.grab.is_some() || self.hover.is_some() } }

/// What has sides to pull at, with its size and whether its place is on the floor.
fn size(world: &World, e: Entity) -> Option<(Vec3, bool)> {
    let e = world.entity(e);
    if let Some(h) = e.get::<House>() { return Some((Vec3::new(h.size.x, h.height * h.floors.max(1) as f32, h.size.y), true)); }
    if let Some(l) = e.get::<Lake>() { return Some((Vec3::new(l.size.x, 0.4, l.size.y), false)); }
    if let Some(l) = e.get::<Ladder>() { return Some((Vec3::new(l.width, l.height, 0.1), true)); }
    if let Some(u) = e.get::<Updraft>() { return Some((u.size, true)); }
    e.get::<Zone>().map(|z| z.size).or(e.get::<Mood>().filter(|m| !m.everywhere).map(|m| m.size)).or(e.get::<Room>().map(|r| r.size)).or(e.get::<Block>().map(|b| b.size)).map(|s| (s, false))
}
fn set_size(world: &mut World, e: Entity, new: Vec3) {
    let mut e = world.entity_mut(e);
    if let Some(mut h) = e.get_mut::<House>() { h.size = new.xz(); h.floors = (new.y / h.height.max(0.5)).round().clamp(1.0, 30.0) as u32; }
    else if let Some(mut l) = e.get_mut::<Lake>() { l.size = new.xz(); } else if let Some(mut l) = e.get_mut::<Ladder>() { (l.width, l.height) = (new.x, new.y); } else if let Some(mut u) = e.get_mut::<Updraft>() { u.size = new; }
    else if let Some(mut z) = e.get_mut::<Zone>() { z.size = new; } else if let Some(mut m) = e.get_mut::<Mood>() { m.size = new; } else if let Some(mut r) = e.get_mut::<Room>() { r.size = new; } else if let Some(mut b) = e.get_mut::<Block>() { b.size = new; }
}
/// The wall seen from its broad side, as `Openings` sees it.
fn broad(size: Vec3) -> (Vec2, f32, Quat) { if size.x >= size.z { (size.xy(), size.z, Quat::IDENTITY) } else { (Vec2::new(size.z, size.y), size.x, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)) } }

/// All dots of an object, and where they are in the level.
pub fn dots(world: &World, e: Entity, flat: bool) -> Vec<(Dot, Vec3)> {
    let Some(place) = world.get::<Transform>(e).copied() else { return vec![] };
    let mut out = Vec::new();
    if let Some(p) = world.get::<Path>(e) {
        let n = p.points.len();
        let line = world.get::<Line>(e).filter(|l| l.knots.len() >= n && l.points.len() == l.far.len());
        let at = |i: usize| line.and_then(|l| l.points.get(l.knots[i]).copied()).unwrap_or(place.transform_point(p.points[i]));
        for i in 0..if p.closed { n } else { n.saturating_sub(1) } {
            let next = (i + 1) % n;
            let middle = line.map(|l| { let (a, b) = (l.far[l.knots[i]], if next == 0 { l.length() } else { l.far[l.knots[next]] }); l.at((a + b) * 0.5).0 }).unwrap_or((at(i) + at(next)) * 0.5);
            out.push((Dot::Between(i), middle));
        }
        for i in 0..n { out.push((Dot::Point(i), at(i))); }
    }
    if flat { return out; }
    if let (Some(o), Some(b)) = (world.get::<Openings>(e), world.get::<Block>(e)) {
        let (_, thick, turn) = broad(b.size);
        for (i, h) in o.list.iter().enumerate() {
            let at = |p: Vec2| place.transform_point(turn * p.extend(thick * 0.5));
            out.push((Dot::Hole(i), at(h.at)));
            out.push((Dot::HoleSize(i), at(h.at + h.size * 0.5)));
        }
    }
    if let Some((s, floor)) = size(world, e) {
        for axis in 0..3 { for way in [1.0, -1.0] {
            if floor && axis == 1 && way < 0.0 { continue; }
            let mut p = Vec3::ZERO;
            p[axis] = s[axis] * 0.5 * way;
            if floor { p.y = if axis == 1 { s.y } else { (s.y * 0.5).min(1.2) }; }
            out.push((Dot::Side(axis, way), place.transform_point(p)));
        } }
    }
    if let Some(h) = world.get::<Hinge>(e) { out.push((Dot::Hinge, place.transform_point(h.point))); }
    out
}

/// How far along a line the nearest place to a ray is.
fn along(ray: Ray3d, p: Vec3, a: Vec3) -> f32 {
    let (w, b) = (ray.origin - p, ray.direction.dot(a));
    let den = 1.0 - b * b;
    if den < 1e-4 { 0.0 } else { (w.dot(a) - b * w.dot(*ray.direction)) / den }
}
fn plane(ray: Ray3d, p: Vec3, n: Vec3) -> Option<Vec3> {
    let d = ray.direction.dot(n);
    let t = (p - ray.origin).dot(n) / d;
    (d.abs() > 1e-4 && t > 0.0).then(|| ray.get_point(t))
}

pub fn work(world: &mut World) {
    let editor = world.resource::<Editor>();
    let flat = editor.flat.on;
    let chosen = editor.chosen.filter(|e| world.get_entity(*e).is_ok() && editor.screens.open.is_none() && editor.placing.is_none() && editor.brush.is_none() && editor.flat.tool.is_none() && !editor.connecting);
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let (Some(e), true) = (chosen, edit) else { if editor.shape.busy() || editor.shape.point.is_some() { world.resource_mut::<Editor>().shape = default(); } return };
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    let (down, held) = (buttons.just_pressed(MouseButton::Left), buttons.pressed(MouseButton::Left));
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let (alt, control) = (keys.pressed(KeyCode::AltLeft), keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]));
    let grab = world.resource::<Editor>().shape.grab.clone().filter(|g| g.e == e);
    if grab.is_none() {
        let list = dots(world, e, flat);
        if list.is_empty() { let s = &mut world.resource_mut::<Editor>().shape; if s.busy() || s.point.is_some() { *s = default(); } return; }
        let near = world.run_system_cached_with(|In(list): In<Vec<(Dot, Vec3)>>, p: Pointer, editor: Res<Editor>, gizmo: Res<TransformGizmoState>| {
            let cursor = p.window.cursor_position().filter(|_| editor.in_view(&p.window) && !gizmo.active)?;
            list.into_iter().filter_map(|(d, at)| Some((d, at, p.pixel(at)?.distance(cursor)))).filter(|d| d.2 < 10.0).min_by(|a, b| a.2.total_cmp(&b.2)).zip(p.ray())
        }, list).ok().flatten();
        let place = *world.get::<Transform>(e).unwrap();
        let size = size(world, e).map_or(Vec3::ONE, |s| s.0);
        let s = &mut world.resource_mut::<Editor>().shape;
        s.hover = near.map(|n| n.0.0);
        if !down { return; }
        let Some(((mut dot, at, _), _)) = near else { s.point = None; return };
        s.point = if let Dot::Point(i) = dot { Some(i) } else { None };
        if let Dot::Between(i) = dot {
            s.point = Some(i + 1);
            dot = Dot::Point(i + 1);
            let local = place.to_matrix().inverse().transform_point3(at);
            world.get_mut::<Path>(e).unwrap().points.insert(i + 1, local);
        }
        world.resource_mut::<Editor>().shape.grab = Some(Grab { e, dot, at, place, size });
        return;
    }
    let Some(g) = grab else { return };
    if !held { world.resource_mut::<Editor>().shape.grab = None; return; }
    let follows = matches!(g.dot, Dot::Point(_)) && !flat && !alt && world.get::<Path>(e).is_some_and(|p| p.ground);
    let Ok(Some((ray, hit))) = world.run_system_cached_with(|In(surface): In<bool>, mut p: Pointer, frame: Res<Frame>| { let ray = p.ray()?; let hit = if surface { p.surface(ray).map(|h| h.1).or_else(|| viewport::ground(ray, &frame)) } else { None }; Some((ray, hit)) }, follows) else { return };
    let (frame, step) = (*world.resource::<Frame>(), world.resource::<TransformGizmoSettings>().snap_translate.filter(|_| !control));
    let snap = |v: f32| step.map_or(v, |s| (v / s).round() * s);
    let back = g.place.to_matrix().inverse();
    match g.dot {
        Dot::Point(i) => {
            let up = *frame.up();
            let new = if flat { plane(ray, Vec3::ZERO, Vec3::Z).map(|p| Vec3::new(snap(p.x), snap(p.y), g.at.z)) }
                else if alt { Some(g.at + up * snap(along(ray, g.at, up))) }
                else if follows { hit.map(|p| if step.is_some() { viewport::snapped(p, world.resource::<TransformGizmoSettings>(), &frame) } else { p }) }
                else { plane(ray, g.at, up).map(|p| if step.is_some() { viewport::snapped(p, world.resource::<TransformGizmoSettings>(), &frame) } else { p }) };
            if let Some(new) = new && new.distance(g.at) < 500.0 * frame.unit() && let Some(mut p) = world.get_mut::<Path>(e) && i < p.points.len() {
                let local = back.transform_point3(new);
                if p.points[i] != local { p.points[i] = local; }
            }
        }
        Dot::Side(axis, way) => {
            let mut a = Vec3::ZERO;
            a[axis] = way;
            let a = (g.place.rotation * a).normalize();
            let scale = g.place.scale[axis].abs().max(1e-4);
            let mut new = g.size;
            new[axis] = snap(g.size[axis] + along(ray, g.at, a) / scale).max(if step.is_some() { step.unwrap() } else { 0.05 });
            let house = world.get::<House>(e).map(|h| h.height);
            if house.is_some() { new = new.max(Vec3::new(2.0, 1.0, 2.0)); }
            // The other side stays, except of a house that grows upwards.
            let moved = if house.is_some() && axis == 1 { Vec3::ZERO } else { a * (new[axis] - g.size[axis]) * scale * 0.5 };
            set_size(world, e, new);
            world.get_mut::<Transform>(e).unwrap().translation = g.place.translation + moved;
        }
        Dot::Hole(i) | Dot::HoleSize(i) => {
            let Some(b) = world.get::<Block>(e).cloned() else { return };
            let (wall, thick, turn) = broad(b.size);
            let normal = g.place.rotation * turn * Vec3::Z;
            let Some(p) = plane(ray, g.at, normal) else { return };
            let p = (turn.inverse() * back.transform_point3(p) - Vec3::Z * thick * 0.5).xy();
            let Some(mut o) = world.get_mut::<Openings>(e) else { return };
            let Some(h) = o.list.get_mut(i) else { return };
            let half = wall * 0.5;
            if matches!(g.dot, Dot::Hole(_)) {
                let room = (half - h.size * 0.5).max(Vec2::ZERO);
                h.at = Vec2::new(snap(p.x), snap(p.y)).clamp(-room, room);
                // Doors reach down to the floor when they are near it.
                if step.is_none() && (h.at.y + room.y).abs() < 0.12 { h.at.y = -room.y; }
            } else {
                // The lower left corner stays.
                let low = h.at - h.size * 0.5;
                let new = (Vec2::new(snap(p.x), snap(p.y)).min(half) - low).max(Vec2::splat(0.1));
                (h.size, h.at) = (new, low + new * 0.5);
            }
        }
        Dot::Hinge => if let Some(p) = plane(ray, g.at, *ray.direction) && let Some(mut h) = world.get_mut::<Hinge>(e) { h.point = back.transform_point3(p); },
        Dot::Between(_) => {}
    }
}

/// Take the chosen point out of its path. False if there is none.
pub fn remove(world: &mut World) -> bool {
    let editor = world.resource::<Editor>();
    let (Some(i), Some(e)) = (editor.shape.point, editor.chosen) else { return false };
    world.resource_mut::<Editor>().shape = default();
    let Some(mut p) = world.get_mut::<Path>(e).filter(|p| p.points.len() > 2 && i < p.points.len()) else { return false };
    p.points.remove(i);
    true
}

pub fn draw(world: &mut World, editor: &Editor, ui: &egui::Ui) {
    let Some(e) = editor.chosen.filter(|e| world.get_entity(*e).is_ok() && editor.placing.is_none() && editor.brush.is_none() && editor.flat.tool.is_none() && !editor.connecting) else { return };
    let list = dots(world, e, editor.flat.on);
    if list.is_empty() { return; }
    let Some((camera, eye)) = world.query_filtered::<(&Camera, &GlobalTransform), With<EngineCamera>>().iter(world).next().map(|(c, t)| (c.clone(), *t)) else { return };
    let paint = ui.painter().with_clip_rect(ui.available_rect_before_wrap());
    let hot = editor.shape.grab.as_ref().map(|g| g.dot).or(editor.shape.hover);
    for (dot, at) in list {
        let Ok(p) = camera.world_to_viewport(&eye, at) else { continue };
        let (p, on) = (pos2(p.x, p.y), hot == Some(dot));
        let edge = Stroke::new(1.5, Color32::from_rgb(255, 160, 50));
        match dot {
            Dot::Point(i) => { paint.circle(p, if on { 7.0 } else { 5.5 }, if editor.shape.point == Some(i) { Color32::from_rgb(255, 190, 90) } else { Color32::WHITE }, edge); }
            Dot::Between(_) => { paint.circle(p, if on { 6.0 } else { 4.0 }, Color32::from_black_alpha(140), Stroke::new(1.0, Color32::from_white_alpha(if on { 255 } else { 130 }))); if on { paint.text(p, egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(13.0), Color32::WHITE); } }
            _ => { let r = if on { 5.5 } else { 4.0 }; paint.rect(egui::Rect::from_center_size(p, egui::vec2(r, r) * 2.0), 1.5, if matches!(dot, Dot::Hole(_) | Dot::Hinge) { Color32::from_rgb(150, 215, 255) } else { Color32::WHITE }, edge, egui::StrokeKind::Outside); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rays_find_the_way_along_a_line() {
        let ray = Ray3d::new(Vec3::new(3.0, 5.0, 0.0), Dir3::NEG_Y);
        assert!((along(ray, Vec3::ZERO, Vec3::X) - 3.0).abs() < 1e-5);
        assert_eq!(plane(ray, Vec3::ZERO, Vec3::Y), Some(Vec3::new(3.0, 0.0, 0.0)));
        assert_eq!(plane(ray, Vec3::Y * 9.0, Vec3::Y), None, "that is behind");
    }
    #[test]
    fn every_dot_is_on_its_object() {
        let mut world = World::new();
        let path = world.spawn((Path::default(), Transform::from_xyz(10.0, 0.0, 0.0))).id();
        let list = dots(&world, path, false);
        assert_eq!(list.len(), 5, "three points and two places between them");
        assert!(list.contains(&(Dot::Point(0), Vec3::new(6.0, 0.0, 0.0))));
        let house = world.spawn((House::default(), Transform::default())).id();
        assert_eq!(dots(&world, house, false).len(), 5, "four walls and the top");
        let wall = world.spawn((Block { size: Vec3::new(0.2, 3.0, 5.0), ..default() }, Openings::default(), Transform::default())).id();
        assert!(dots(&world, wall, false).iter().any(|d| d.0 == Dot::Hole(0) && (d.1 - Vec3::X * 0.1).length() < 1e-4), "on the outside of the wall");
    }
}
