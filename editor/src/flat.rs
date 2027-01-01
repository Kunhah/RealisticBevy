//! Editing flat levels: looking around, moving and sizing things directly with the mouse, and painting tiles.
use crate::{Command, Editor, art, assets::Tab, blocks, camera, stage::Thing};
use bevy::{gizmos::transform_gizmo::TransformGizmoSettings, input::mouse::MouseWheel, platform::collections::HashMap, prelude::*, window::PrimaryWindow};
use bevy_egui::{EguiTextureHandle, EguiUserTextures, egui::{self, Color32, Sense, Stroke, StrokeKind, pos2, vec2}};
use stillwood::{Engine, level, prelude::*};
use stillwood_kit::{flat::{Eye, is_flat, ready, tiles::Grid}, prelude::*, screen::{self, Screen}};

/// What to begin a new level with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LevelKind {
    /// Land, sun and a player with eyes.
    #[default]
    Deep,
    /// A village, a wood and a ruin, with people, quests, enemies and treasure.
    Adventure,
    /// Run and jump.
    Side,
    /// Seen from above.
    Above,
    /// Nothing but a menu.
    Menu,
}
impl LevelKind {
    pub const ALL: [(Self, &str); 5] = [(Self::Deep, "3D"), (Self::Adventure, "3D, a small adventure"), (Self::Side, "2D, from the side"), (Self::Above, "2D, from above"), (Self::Menu, "Main menu")];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool { #[default] Paint, Erase, Box, Fill, Edges, Pick }

#[derive(Default)]
pub struct Desk {
    /// The level is flat.
    pub on: bool,
    pub tool: Option<Tool>,
    /// The chosen tiles of the sheet: column and row of the first, and how many.
    pub tiles: [u32; 4],
    /// For tiles that paint themselves, and what these last were.
    recipe: stillwood_kit::flat::make::Recipe,
    /// The generator paints only the chosen tile, without corners and edges.
    plain: bool,
    painted: Option<String>,
    grab: Option<Grab>,
    /// The cell where the brush was last.
    last: Option<Vec2>,
    /// The point of the level that the hand holds.
    hand: Option<Vec2>,
    level: Option<std::path::PathBuf>,
}

#[derive(Clone, Debug)]
enum Grab {
    Move { from: Vec2, starts: Vec<(Entity, Vec3)>, moved: bool, again: Option<Entity> },
    /// Which corner, and the object as it was.
    Size { e: Entity, corner: Vec2, place: Transform, half: Vec2, sizes: Sizes },
    Turn { e: Entity },
    Band { from: Vec2 },
    Brush { grid: Grid, start: IVec2 },
}
#[derive(Clone, Copy, Debug, Default)]
struct Sizes { picture: Option<Vec2>, block: Option<Vec3>, zone: Option<Vec3>, body: Option<Vec2> }

/// Flat things that cover a place, with their size.
fn size_of(world: &World, e: Entity) -> Option<Vec2> {
    let e = world.entity(e);
    e.get::<Picture>().map(|p| p.size).or(e.get::<Block>().map(|b| b.size.xy())).or(e.get::<Zone>().map(|z| z.size.xy())).or(e.get::<Walk2d>().map(|w| w.size))
}
/// Its middle in the level, half of its size, and how it is turned.
fn frame_of(world: &World, e: Entity) -> Option<(Vec2, Vec2, f32)> {
    let place = *world.get::<Transform>(e)?;
    if let Some(t) = world.get::<Tiles>(e) {
        let (low, high) = Grid::read(&t.cells).extent().unwrap_or((IVec2::ZERO, IVec2::ZERO));
        let (a, b) = (low.as_vec2() * t.size, (high + 1).as_vec2() * t.size);
        return Some((place.translation.xy() + (a + b) * 0.5, (b - a) * 0.5, 0.0));
    }
    let half = size_of(world, e).map_or(Vec2::splat(0.3), |s| s * 0.5 * place.scale.xy().abs());
    Some((place.translation.xy(), half, place.rotation.to_euler(EulerRot::XYZ).2))
}
fn within(world: &World, e: Entity, p: Vec2) -> bool {
    if let (Some(t), Some(place)) = (world.get::<Tiles>(e), world.get::<Transform>(e)) {
        let c = ((p - place.translation.xy()) / t.size.max(0.001)).floor().as_ivec2();
        return Grid::read(&t.cells).get(c.x, c.y).is_some();
    }
    frame_of(world, e).is_some_and(|(at, half, turn)| (Vec2::from_angle(-turn).rotate(p - at)).abs().cmple(half).all())
}

struct Look { cursor: Option<Vec2>, inside: bool, camera: Entity, unit: f32 }
/// Where the cursor is in the level, and how large a pixel is there.
fn look(world: &mut World) -> Option<Look> {
    let window = world.query_filtered::<&Window, With<PrimaryWindow>>().iter(world).next()?.clone();
    let (camera, eye, at) = world.query_filtered::<(Entity, &Camera, &GlobalTransform), With<EngineCamera>>().iter(world).next().map(|(e, c, t)| (e, c.clone(), *t))?;
    let flat = world.get::<Flat>(camera)?;
    let unit = flat.height / window.height().max(1.0);
    let cursor = window.cursor_position().and_then(|p| eye.viewport_to_world(&at, p).ok()).map(|r| r.origin.xy());
    Some(Look { cursor, inside: world.resource::<Editor>().in_view(&window), camera, unit })
}

fn placed(world: &mut World) -> Vec<Entity> { world.query_filtered::<Entity, (With<Placed>, Without<Unsaved>)>().iter(world).collect() }

/// Everything under the cursor, the most likely one first.
fn under(world: &mut World, p: Vec2, unit: f32) -> Vec<Entity> {
    let mut found: Vec<(i32, i32, f32, Entity)> = Vec::new();
    for e in placed(world) {
        let entity = world.entity(e);
        let Some(at) = entity.get::<Transform>().map(|t| t.translation.xy()) else { continue };
        let layer = entity.get::<Picture>().map(|p| p.layer).or(entity.get::<Tiles>().map(|t| t.layer));
        let solid = layer.is_some() || entity.contains::<Block>();
        if solid {
            if within(world, e, p) { let area = frame_of(world, e).map_or(0.0, |f| f.1.element_product()); found.push((1, -layer.unwrap_or(0), area, e)); }
        } else if at.distance(p) < 13.0 * unit { found.push((0, 0, 0.0, e)); }
        else if (entity.contains::<Zone>() || entity.contains::<Walk2d>()) && within(world, e, p) { let area = frame_of(world, e).map_or(0.0, |f| f.1.element_product()); found.push((2, 0, area, e)); }
    }
    found.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    found.into_iter().map(|f| f.3).collect()
}

fn step(world: &World) -> Option<f32> { world.resource::<TransformGizmoSettings>().snap_translate }
fn snapped(world: &World, p: Vec2) -> Vec2 { step(world).map_or(p, |s| (p / s).round() * s) }

/// Follow the level into and out of flatness, and move the view.
pub fn view(world: &mut World) {
    let flat = world.run_system_cached(is_flat).unwrap_or(false);
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let path = world.resource::<Level>().path.clone();
    let editor = world.resource::<Editor>();
    let (new, was) = (editor.flat.level != path, editor.flat.on);
    // The camera follows a frame later, and then begins in the middle of the level.
    let ready = !flat || camera(world).is_some_and(|c| world.get::<Flat>(c).is_some());
    if (was != flat || new) && ready {
        let desk = &mut world.resource_mut::<Editor>().flat;
        (desk.on, desk.level, desk.grab, desk.tool) = (flat, path, None, None);
        if flat {
            let start = world.query_filtered::<(&FlatView, &Transform), With<Placed>>().iter(world).next().map(|(v, t)| (v.height, t.translation.xy()));
            let hero = world.query_filtered::<&Transform, (With<Hero>, With<Placed>)>().iter(world).next().map(|t| t.translation.xy() + Vec2::new(height_of(&start) * 0.45, height_of(&start) * 0.2));
            if let Some((height, at)) = start.map(|(h, at)| (h, hero.unwrap_or(at))) {
                world.resource_mut::<Eye>().height = Some(height * 1.35);
                if edit && let Some(c) = camera(world) { world.get_mut::<Transform>(c).unwrap().translation = at.extend(stillwood_kit::flat::FAR_OFF); }
            }
        } else { world.resource_mut::<Eye>().height = None; }
        if flat != was { world.resource_mut::<Editor>().browser.tab = if flat { Tab::Flat } else { Tab::Objects }; let snap = &mut world.resource_mut::<TransformGizmoSettings>().snap_translate; *snap = flat.then_some(0.5); }
    }
    if !flat || !edit { return; }
    let wheel: f32 = world.resource_mut::<Messages<MouseWheel>>().iter_current_update_messages().map(|w| w.y.signum()).sum();
    let Some(l) = look(world) else { return };
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    let hand = buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle);
    let begin = buttons.just_pressed(MouseButton::Right) || buttons.just_pressed(MouseButton::Middle);
    let Some(p) = l.cursor else { return };
    if begin && l.inside { world.resource_mut::<Editor>().flat.hand = Some(p); }
    if hand && let Some(from) = world.resource::<Editor>().flat.hand { let mut t = world.get_mut::<Transform>(l.camera).unwrap(); t.translation += (from - p).extend(0.0); return; }
    if !hand { world.resource_mut::<Editor>().flat.hand = None; }
    if wheel != 0.0 && l.inside {
        let old = world.get::<Flat>(l.camera).map_or(12.0, |f| f.height);
        let new = (old * 1.18f32.powf(-wheel)).clamp(1.0, 1000.0);
        world.resource_mut::<Eye>().height = Some(new);
        // What the cursor points at stays below it.
        let mut t = world.get_mut::<Transform>(l.camera).unwrap();
        let move_by = (p - t.translation.xy()) * (1.0 - new / old);
        t.translation += move_by.extend(0.0);
    }
}

fn height_of(view: &Option<(f32, Vec2)>) -> f32 { view.map_or(12.0, |v| v.0) }

/// Corners of the frame around an object that sizes it.
const CORNERS: [Vec2; 8] = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0)];
/// From the upper edge to the knob that turns, in pixels.
const KNOB: f32 = 24.0;
fn can_size(world: &World, e: Entity) -> bool { let e = world.entity(e); !e.contains::<Tiles>() && (e.contains::<Picture>() || e.contains::<Block>() || e.contains::<Zone>()) }

/// Everything the left mouse button does in a flat level.
pub fn work(world: &mut World) {
    if *world.resource::<State<Mode>>().get() != Mode::Edit || !world.resource::<Editor>().flat.on || world.resource::<Editor>().screens.open.is_some() { return; }
    let Some(l) = look(world) else { return };
    let (down, held, up) = { let b = world.resource::<ButtonInput<MouseButton>>(); (b.just_pressed(MouseButton::Left), b.pressed(MouseButton::Left), b.just_released(MouseButton::Left)) };
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let (shift, control) = (keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]), keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]));
    let Some(p) = l.cursor else { if up { world.resource_mut::<Editor>().flat.grab = None; } return };

    // Something new.
    if let Some(thing) = world.resource::<Editor>().placing.clone() {
        let dragging = world.resource::<Editor>().dragging;
        let drop = dragging && up;
        if drop && !l.inside { let mut e = world.resource_mut::<Editor>(); (e.placing, e.dragging) = (None, false); return; }
        if !(drop || l.inside && !dragging && down) { return; }
        let on = if matches!(thing, Thing::Material(_)) { under(world, p, l.unit).first().copied() } else { None };
        let at = snapped(world, p).extend(0.0);
        let mut editor = world.resource_mut::<Editor>();
        editor.commands.push(Command::Put(thing, at, Quat::IDENTITY, on));
        if !shift || dragging { (editor.placing, editor.dragging) = (None, false); }
        return;
    }
    let chosen = world.resource::<Editor>().chosen.filter(|e| world.get_entity(*e).is_ok());
    if let Some(e) = chosen.filter(|e| world.get::<Tiles>(*e).is_some()) && let Some(tool) = world.resource::<Editor>().flat.tool {
        return paint(world, e, tool, p, (down && l.inside, held, up), control);
    }

    if down && world.resource::<Editor>().shape.busy() { return; }
    if down && l.inside {
        let found = under(world, p, l.unit);
        if world.resource::<Editor>().connecting {
            let mut editor = world.resource_mut::<Editor>();
            if let (Some(from), Some(to)) = (editor.chosen, found.iter().find(|e| Some(**e) != chosen)) { editor.commands.push(Command::Connect(from, *to)); }
            editor.connecting = shift;
            return;
        }
        // The handles of what is chosen come first.
        if let Some(e) = chosen.filter(|e| can_size(world, *e)) && let Some((at, half, turn)) = frame_of(world, e) {
            let spin = |v: Vec2| Vec2::from_angle(turn).rotate(v);
            if (at + spin(Vec2::Y * (half.y + KNOB * l.unit))).distance(p) < 8.0 * l.unit { world.resource_mut::<Editor>().flat.grab = Some(Grab::Turn { e }); return; }
            // Small things would have nothing but handles.
            let corners = if half.min_element() * 2.0 < 34.0 * l.unit { &CORNERS[..4] } else { &CORNERS[..] };
            if let Some(corner) = corners.iter().find(|c| (at + spin(**c * half)).distance(p) < 8.0 * l.unit) {
                let entity = world.entity(e);
                let sizes = Sizes { picture: entity.get::<Picture>().map(|p| p.size), block: entity.get::<Block>().map(|p| p.size), zone: entity.get::<Zone>().map(|p| p.size), body: entity.get::<Walk2d>().map(|p| p.size) };
                let grab = Grab::Size { e, corner: *corner, place: *entity.get::<Transform>().unwrap(), half, sizes };
                world.resource_mut::<Editor>().flat.grab = Some(grab);
                return;
            }
        }
        let all = world.resource::<Editor>().all();
        let Some(first) = found.iter().find(|e| all.contains(e)).or(found.first()).copied() else {
            let mut editor = world.resource_mut::<Editor>();
            if !shift { editor.choose(None); }
            editor.flat.grab = Some(Grab::Band { from: p });
            return;
        };
        // A second click on the same place goes on to what is below.
        let again = (all == [first] && !shift).then(|| found[(found.iter().position(|e| *e == first).unwrap() + 1) % found.len()]).filter(|n| *n != first);
        let mut editor = world.resource_mut::<Editor>();
        if shift { editor.choose_also(first); } else if !all.contains(&first) { editor.choose(Some(first)); }
        let all = editor.all();
        let starts = all.iter().filter_map(|e| Some((*e, world.get::<Transform>(*e)?.translation))).collect();
        world.resource_mut::<Editor>().flat.grab = Some(Grab::Move { from: p, starts, moved: false, again });
        return;
    }
    let Some(mut grab) = world.resource_mut::<Editor>().flat.grab.take() else { return };
    match &mut grab {
        Grab::Move { from, starts, moved, again } => {
            if !*moved && p.distance(*from) > 4.0 * l.unit { *moved = true; }
            if *moved {
                let by = p - *from;
                let mut first = None;
                for (e, start) in starts.iter() {
                    // All of them move by what brings the first one onto the grid.
                    let by = *first.get_or_insert_with(|| if control { by } else { snapped(world, start.xy() + by) - start.xy() });
                    let new = *start + by.extend(0.0);
                    if let Some(mut t) = world.get_mut::<Transform>(*e) && t.translation != new { t.translation = new; }
                }
            } else if up && let Some(e) = again { world.resource_mut::<Editor>().choose(Some(*e)); }
        }
        Grab::Size { e, corner, place, half, sizes } => {
            let turn = Vec2::from_angle(place.rotation.to_euler(EulerRot::XYZ).2);
            let fixed = place.translation.xy() - turn.rotate(*corner * *half);
            let hand = if control { p } else { snapped(world, p) };
            let mut new = Vec2::new(turn.x, -turn.y).rotate(hand - fixed) * *corner;
            for i in 0..2 { new[i] = if corner[i] == 0.0 { half[i] * 2.0 } else { new[i].max(0.05) }; }
            if shift && corner.x != 0.0 && corner.y != 0.0 { let r = (new / (*half * 2.0)).max_element(); new = *half * 2.0 * r; }
            let grow = new / (*half * 2.0).max(Vec2::splat(0.001));
            let mut entity = world.entity_mut(*e);
            if let (Some(s), Some(mut c)) = (sizes.picture, entity.get_mut::<Picture>()) { c.size = s * grow; }
            if let (Some(s), Some(mut c)) = (sizes.block, entity.get_mut::<Block>()) { c.size = s * grow.extend(1.0); }
            if let (Some(s), Some(mut c)) = (sizes.zone, entity.get_mut::<Zone>()) { c.size = s * grow.extend(1.0); }
            if let (Some(s), Some(mut c)) = (sizes.body, entity.get_mut::<Walk2d>()) { c.size = s * grow; }
            let middle = fixed + turn.rotate(*corner * new * 0.5);
            if let Some(mut t) = entity.get_mut::<Transform>() { t.translation = middle.extend(place.translation.z); }
        }
        Grab::Turn { e } => {
            let middle = world.get::<Transform>(*e).map_or(Vec2::ZERO, |t| t.translation.xy());
            let mut angle = (p - middle).to_angle() - std::f32::consts::FRAC_PI_2;
            if step(world).is_some() && !control { let s = 15f32.to_radians(); angle = (angle / s).round() * s; }
            if let Some(mut t) = world.get_mut::<Transform>(*e) { t.rotation = Quat::from_rotation_z(angle); }
        }
        Grab::Band { from } => if up && from.distance(p) > 4.0 * l.unit {
            let area = Rect::from_corners(*from, p);
            let all: Vec<Entity> = placed(world).into_iter().filter(|e| world.get::<Tiles>(*e).is_none() && world.get::<FlatView>(*e).is_none() && frame_of(world, *e).is_some_and(|(at, half, _)| area.contains(at) && half.max_element() < area.size().max_element())).collect();
            let mut editor = world.resource_mut::<Editor>();
            for e in all { if !editor.all().contains(&e) { editor.choose_also(e); } }
        },
        Grab::Brush { .. } => {}
    }
    if held && !up { world.resource_mut::<Editor>().flat.grab = Some(grab); }
}

fn paint(world: &mut World, e: Entity, tool: Tool, p: Vec2, (down, held, up): (bool, bool, bool), control: bool) {
    let (Some(t), Some(place)) = (world.get::<Tiles>(e).cloned(), world.get::<Transform>(e).copied()) else { return };
    let cell = ((p - place.translation.xy()) / t.size.max(0.001)).floor().as_ivec2();
    let [first_x, first_y, wide, high] = world.resource::<Editor>().flat.tiles.map(|v| v as i32);
    let (wide, high) = (wide.max(1), high.max(1));
    let columns = t.columns.max(1) as i32;
    if down {
        if tool == Tool::Pick {
            if let Some(tile) = Grid::read(&t.cells).get(cell.x, cell.y) { let mut editor = world.resource_mut::<Editor>(); editor.flat.tiles = [tile as u32 % columns as u32, tile as u32 / columns as u32, 1, 1]; editor.flat.tool = Some(Tool::Paint); }
            return;
        }
        let mut editor = world.resource_mut::<Editor>();
        editor.flat.last = Some(cell.as_vec2());
        editor.flat.grab = Some(Grab::Brush { grid: Grid::read(&t.cells), start: cell });
    }
    let Some(Grab::Brush { mut grid, start }) = world.resource_mut::<Editor>().flat.grab.take() else { return };
    // The chosen tiles repeat from where the stroke began, so that patterns fit together. Sheets count rows downwards.
    let stamp = |x: i32, y: i32| Some(((first_y + (start.y - y).rem_euclid(high)) * columns + first_x + (x - start.x).rem_euclid(wide)) as u16);
    let erase = tool == Tool::Erase || control;
    let mut shown = grid.clone();
    match tool {
        Tool::Box => {
            let (a, b) = (start.min(cell), start.max(cell));
            if (b - a).max_element() < 1000 { for y in a.y..=b.y { for x in a.x..=b.x { shown.set(x, y, if erase { None } else { stamp(x, y) }); } } }
            if up { grid = shown.clone(); }
        }
        Tool::Fill => if down { grid.fill(cell.x, cell.y, if erase { None } else { stamp(cell.x, cell.y) }, 60); shown = grid.clone(); },
        _ => {
            // Every cell between the last place and this one, as the mouse may be quick.
            let from = world.resource::<Editor>().flat.last.unwrap_or(cell.as_vec2()).as_ivec2();
            let steps = (cell - from).abs().max_element().clamp(1, 500);
            for i in 0..=steps {
                let c = (from.as_vec2() + (cell - from).as_vec2() * (i as f32 / steps as f32)).round().as_ivec2();
                match tool {
                    Tool::Edges => { if erase || grid.get(c.x, c.y).is_none_or(|_| i == 0 || c != from) { grid.edge(c.x, c.y, !erase, (first_y * columns + first_x) as u16, columns as u16); } }
                    _ if erase => for x in 0..wide { for y in 0..high { grid.set(c.x + x, c.y - y, None); } },
                    _ => for x in 0..wide { for y in 0..high { let (x, y) = (c.x + x, c.y - y); grid.set(x, y, stamp(x, y)); } },
                }
            }
            shown = grid.clone();
        }
    }
    let text = shown.write();
    if text != t.cells { world.get_mut::<Tiles>(e).unwrap().cells = text; }
    let mut editor = world.resource_mut::<Editor>();
    editor.flat.last = Some(cell.as_vec2());
    if held && !up { editor.flat.grab = Some(Grab::Brush { grid, start }); } else { editor.flat.last = None; }
}

// ---------------------------------------------------------------- drawing over the level

pub fn draw_over(world: &mut World, editor: &Editor, ui: &egui::Ui) {
    let Some((camera, eye)) = world.query_filtered::<(&Camera, &GlobalTransform), With<EngineCamera>>().iter(world).next().map(|(c, t)| (c.clone(), *t)) else { return };
    let area = ui.available_rect_before_wrap();
    let painter = ui.painter().with_clip_rect(area);
    let at = |p: Vec2| camera.world_to_viewport(&eye, p.extend(0.0)).ok().map(|p| pos2(p.x, p.y));
    let (Some(o), Some(x)) = (at(Vec2::ZERO), at(Vec2::X)) else { return };
    let unit = x.x - o.x;
    // The camera turns flat only after the first frame.
    if !(unit > 0.01) || !world.query_filtered::<(), (With<EngineCamera>, With<Flat>)>().iter(world).next().is_some() { return; }
    // Lines of the grid, as long as they are not too close: of the chosen tiles, or whole steps.
    let tiles = editor.chosen.and_then(|e| Some((world.get::<Tiles>(e)?.size, world.get::<Transform>(e)?.translation.xy())));
    let (mut size, from) = tiles.unwrap_or((1.0, Vec2::ZERO));
    while size * unit < 9.0 { size *= if tiles.is_some() { 2.0 } else { 5.0 }; }
    if let Some(start) = at(from) {
        let gap = size * unit;
        for vertical in [true, false] {
            let (low, high, zero) = if vertical { (area.min.x, area.max.x, start.x) } else { (area.min.y, area.max.y, start.y) };
            let first = ((low - zero) / gap).ceil() as i32;
            for k in 0..((high - low) / gap) as i32 + 1 {
                let v = zero + (first + k) as f32 * gap;
                let line = Stroke::new(1.0, Color32::from_white_alpha(if first + k == 0 { 70 } else { 14 }));
                if vertical { painter.vline(v, area.y_range(), line); } else { painter.hline(area.x_range(), v, line); }
            }
        }
    }
    // Zones and lone bodies can be seen only here.
    for e in placed(world) {
        let entity = world.entity(e);
        if entity.contains::<Picture>() || entity.contains::<Tiles>() || entity.contains::<Block>() { continue; }
        let Some(p) = entity.get::<Transform>().and_then(|t| at(t.translation.xy())) else { continue };
        let kinds = &world.resource::<level::GameComponents>().0;
        let sign = crate::assets::sign(|n| kinds.iter().any(|k| k.name == n && entity.contains_type_id(k.id)));
        painter.circle(p, 11.0, Color32::from_black_alpha(150), Stroke::new(1.0, if editor.chosen == Some(e) { Color32::from_rgb(255, 180, 70) } else { Color32::from_white_alpha(60) }));
        painter.text(p, egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(14.0), Color32::WHITE);
    }
    for (i, e) in editor.all().into_iter().enumerate() {
        if world.get_entity(e).is_err() || world.get::<FlatView>(e).is_some() { continue; }
        let Some((middle, half, turn)) = frame_of(world, e) else { continue };
        let spin = |v: Vec2| middle + Vec2::from_angle(turn).rotate(v);
        let color = if i == 0 { Color32::from_rgb(255, 160, 50) } else { Color32::from_rgb(90, 190, 255) };
        let corners: Vec<egui::Pos2> = CORNERS[..4].iter().filter_map(|c| at(spin(*c * half))).collect();
        if corners.len() != 4 { continue; }
        painter.add(egui::Shape::closed_line(corners, Stroke::new(1.5, color)));
        if i > 0 || !can_size(world, e) || editor.placing.is_some() { continue; }
        let shown = if half.min_element() * 2.0 * unit < 34.0 { &CORNERS[..4] } else { &CORNERS[..] };
        for c in shown { if let Some(p) = at(spin(*c * half)) { painter.rect(egui::Rect::from_center_size(p, vec2(8.0, 8.0)), 1.0, Color32::WHITE, Stroke::new(1.0, color), StrokeKind::Outside); } }
        if let (Some(a), Some(b)) = (at(spin(Vec2::Y * half.y)), at(spin(Vec2::Y * (half.y + KNOB / unit)))) { painter.line_segment([a, b], Stroke::new(1.5, color)); painter.circle(b, 5.0, Color32::WHITE, Stroke::new(1.0, color)); }
    }
    let cursor = ui.ctx().pointer_latest_pos().filter(|p| area.contains(*p));
    if let (Some(Grab::Band { from }), Some(p)) = (&editor.flat.grab, cursor) && let Some(a) = at(*from) { painter.rect(egui::Rect::from_two_pos(a, p), 0.0, Color32::from_rgba_unmultiplied(90, 190, 255, 24), Stroke::new(1.0, Color32::from_rgb(90, 190, 255)), StrokeKind::Inside); }
    // The tiles in the hand.
    if let (Some(tool), Some((size, from)), Some(p)) = (editor.flat.tool, tiles, cursor) && let Ok(ray) = camera.viewport_to_world(&eye, Vec2::new(p.x, p.y)) {
        let c = ((ray.origin.xy() - from) / size).floor();
        let [x, y, w, h] = editor.flat.tiles.map(|v| v.max(0) as f32);
        let (w, h) = if matches!(tool, Tool::Paint | Tool::Box | Tool::Erase) { (w.max(1.0), h.max(1.0)) } else { (1.0, 1.0) };
        if let (Some(a), Some(b)) = (at(from + Vec2::new(c.x, c.y + 1.0) * size), at(from + Vec2::new(c.x + w, c.y + 1.0 - h) * size)) {
            let r = egui::Rect::from_two_pos(a, b);
            if tool == Tool::Paint && let Some(t) = editor.chosen.and_then(|e| world.get::<Tiles>(e)).cloned() && let Some((id, _)) = sheet(world, &t.file) {
                let (cx, cy) = (t.columns.max(1) as f32, t.rows.max(1) as f32);
                painter.image(id, r, egui::Rect::from_min_max(pos2(x / cx, y / cy), pos2((x + w) / cx, (y + h) / cy)), Color32::from_white_alpha(170));
            }
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, if tool == Tool::Erase { Color32::from_rgb(255, 100, 90) } else { Color32::WHITE }), StrokeKind::Inside);
        }
    }
}

// ---------------------------------------------------------------- sheets in the panels

/// Whole pictures for the panels, as the game has loaded them.
#[derive(Resource, Default)]
pub struct Sheets(HashMap<String, (egui::TextureId, Handle<Image>)>);

/// A picture file and its size in pixels, once it is loaded.
pub fn sheet(world: &mut World, file: &str) -> Option<(egui::TextureId, Vec2)> {
    if file.is_empty() { return None; }
    if !world.resource::<Sheets>().0.contains_key(file) {
        let image: Handle<Image> = world.resource::<AssetServer>().load(file.to_string());
        // Pixels stay sharp in the panels as well.
        if let Some(mut shared) = world.get_resource_mut::<stillwood_kit::flat::Shared>() { shared.keep(&image, false); }
        let id = world.resource_mut::<EguiUserTextures>().add_image(EguiTextureHandle::Strong(image.clone()));
        world.resource_mut::<Sheets>().0.insert(file.into(), (id, image));
    }
    let (id, image) = &world.resource::<Sheets>().0[file];
    Some((*id, world.resource::<Assets<Image>>().get(image)?.size_f32()))
}

/// The sheet with its frames. Returns where was pressed and dragged to, as frames, and draws a line around `chosen`.
pub fn frames(world: &mut World, ui: &mut egui::Ui, file: &str, (columns, rows): (u32, u32), chosen: [u32; 4], most: f32) -> Option<[u32; 4]> {
    let (id, size) = sheet(world, file)?;
    let (columns, rows) = (columns.max(1), rows.max(1));
    let wide = ui.available_width().min(most);
    let scale = (wide / size.x).min(360.0 / size.y);
    // Whole multiples keep pixels even.
    let scale = if scale >= 1.0 { scale.floor() } else { scale };
    let (area, r) = ui.allocate_exact_size(vec2(size.x * scale, size.y * scale), Sense::click_and_drag());
    let paint = ui.painter_at(area.expand(1.0));
    paint.rect_filled(area, 0.0, Color32::from_gray(58));
    paint.image(id, area, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    let (w, h) = (area.width() / columns as f32, area.height() / rows as f32);
    if w > 5.0 && h > 5.0 {
        for i in 1..columns { paint.vline(area.min.x + i as f32 * w, area.y_range(), Stroke::new(1.0, Color32::from_black_alpha(60))); }
        for i in 1..rows { paint.hline(area.x_range(), area.min.y + i as f32 * h, Stroke::new(1.0, Color32::from_black_alpha(60))); }
    }
    let cell = |p: egui::Pos2| [(((p.x - area.min.x) / w) as u32).min(columns - 1), (((p.y - area.min.y) / h) as u32).min(rows - 1)];
    let frame = |[x, y, a, b]: [u32; 4]| egui::Rect::from_min_size(area.min + vec2(x as f32 * w, y as f32 * h), vec2(a.max(1) as f32 * w, b.max(1) as f32 * h));
    paint.rect_stroke(frame(chosen), 0.0, Stroke::new(2.0, Color32::from_rgb(255, 180, 70)), StrokeKind::Inside);
    if let Some(p) = r.hover_pos() { let c = cell(p); paint.rect_stroke(frame([c[0], c[1], 1, 1]), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside); }
    let r = if let Some(p) = r.hover_pos() { let c = cell(p); r.on_hover_text_at_pointer(format!("{}", c[1] * columns + c[0])) } else { r };
    let press = ui.ctx().input(|i| i.pointer.press_origin()).filter(|p| area.contains(*p))?;
    let now = r.interact_pointer_pos()?;
    let (a, b) = (cell(press), cell(now.clamp(area.min, area.max)));
    let low = [a[0].min(b[0]), a[1].min(b[1])];
    Some([low[0], low[1], a[0].abs_diff(b[0]) + 1, a[1].abs_diff(b[1]) + 1])
}

/// Files are cut into frames of this many pixels, or columns and rows are typed in.
pub fn cut(world: &mut World, ui: &mut egui::Ui, file: &str, columns: &mut u32, rows: &mut u32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.add(egui::DragValue::new(columns).range(1..=512).speed(0.05)).changed();
        ui.label("×");
        changed |= ui.add(egui::DragValue::new(rows).range(1..=512).speed(0.05)).changed();
        ui.label("frames");
        if let Some((_, size)) = sheet(world, file) {
            let now = size.x / *columns as f32;
            ui.menu_button(format!("{now:.0} px each"), |ui| for px in [8.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0] {
                if size.x % px == 0.0 && size.y % px == 0.0 && ui.button(format!("{px} px")).clicked() { (*columns, *rows, changed) = ((size.x / px) as u32, (size.y / px) as u32, true); ui.close(); }
            }).response.on_hover_text("Cut into squares of this size");
        }
    });
    changed
}

pub fn picture_panel(p: &mut Picture, world: &mut World, ui: &mut egui::Ui) -> bool {
    let files = crate::assets::pictures(world, ui);
    let mut changed = crate::widgets::file(ui, "Picture", "a plain shape", &mut p.file, &files);
    if p.file.is_empty() { changed |= ui.checkbox(&mut p.round, "Round").changed(); } else {
        changed |= cut(world, ui, &p.file.clone(), &mut p.columns, &mut p.rows);
        if p.columns * p.rows > 1 {
            let frame = p.frame % (p.columns * p.rows).max(1);
            if let Some([x, y, ..]) = frames(world, ui, &p.file, (p.columns, p.rows), [frame % p.columns, frame / p.columns, 1, 1], 280.0) { let new = y * p.columns + x; if new != p.frame { (p.frame, changed) = (new, true); } }
        }
    }
    ui.horizontal(|ui| {
        for v in [&mut p.size.x, &mut p.size.y] { changed |= ui.add(egui::DragValue::new(v).speed(0.02).range(0.01..=5000.0)).changed(); }
        ui.label("Size");
        if !p.file.is_empty() && ui.button("As the file").on_hover_text("With the pixels per step of the flat view").clicked() && let Some(s) = natural_size(world, &p.file, p.columns, p.rows) { (p.size, changed) = (s * p.repeat, true); }
    });
    changed |= crate::widgets::color(ui, "Colour", &mut p.color);
    changed |= ui.add(egui::Slider::new(&mut p.layer, -50..=50).text("Layer, higher is in front")).changed();
    ui.horizontal_wrapped(|ui| for (v, name, help) in [(&mut p.flip, "Mirrored", ""), (&mut p.smooth, "Smooth", "For drawings and photographs. Without it, pixels stay sharp"), (&mut p.standing, "Standing", "Seen from above: within a layer, whatever is lower is in front"), (&mut p.lit, "Lit by lamps", "Dark without lamps, or without light in the flat view")] {
        let r = ui.checkbox(v, name);
        changed |= r.changed();
        if !help.is_empty() { r.on_hover_text(help); }
    });
    changed |= ui.add(egui::Slider::new(&mut p.glow, 0.0..=10.0).text("Glow")).on_hover_text("Shines when the flat view has bloom").changed();
    if p.columns * p.rows <= 1 && !p.file.is_empty() {
        ui.horizontal(|ui| { for v in [&mut p.repeat.x, &mut p.repeat.y] { changed |= ui.add(egui::DragValue::new(v).speed(0.02).range(0.1..=1000.0)).changed(); } ui.label("Times repeated"); });
    }
    changed
}

/// How large a file is in the level.
pub fn natural_size(world: &mut World, file: &str, columns: u32, rows: u32) -> Option<Vec2> {
    let pixels = world.query::<&FlatView>().iter(world).next().map_or(16.0, |v| v.pixels).max(0.01);
    let (w, h) = image::image_dimensions(world.resource::<Engine>().assets.join(file)).ok()?;
    Some(Vec2::new(w as f32 / columns.max(1) as f32, h as f32 / rows.max(1) as f32) / pixels)
}

pub fn tiles_panel(t: &mut Tiles, world: &mut World, editor: &mut Editor, ui: &mut egui::Ui) -> bool {
    ui.horizontal_wrapped(|ui| for (tool, name, help) in [
        (Tool::Paint, "Paint", "Drag in the sheet below to paint with several tiles"), (Tool::Erase, "Erase", "Or hold Ctrl with any other tool"), (Tool::Box, "Rectangle", ""), (Tool::Fill, "Fill", "Everything of the same kind that hangs together"),
        (Tool::Edges, "Edges", "Choose the upper left tile of a block of 3 by 3 with corners, edges and a middle. The right one is taken by itself"), (Tool::Pick, "Pick", "Take a tile from the level"),
    ] {
        let on = editor.flat.tool == Some(tool);
        let r = ui.selectable_label(on, name);
        if r.clicked() { editor.flat.tool = (!on).then_some(tool); (editor.placing, editor.connecting) = (None, false); }
        if !help.is_empty() { r.on_hover_text(help); }
    });
    let files = crate::assets::pictures(world, ui);
    let mut changed = crate::widgets::file(ui, "Sheet", "none", &mut t.file, &files);
    changed |= cut(world, ui, &t.file.clone(), &mut t.columns, &mut t.rows);
    let mut chosen = editor.flat.tiles;
    if editor.flat.tool == Some(Tool::Edges) { (chosen[2], chosen[3]) = (3, 3); }
    if let Some(new) = frames(world, ui, &t.file, (t.columns, t.rows), chosen, 292.0) {
        editor.flat.tiles = new;
        if editor.flat.tool.is_none_or(|t| t == Tool::Erase || t == Tool::Pick) { editor.flat.tool = Some(Tool::Paint); editor.placing = None; }
    }
    egui::CollapsingHeader::new("Let it paint itself").show(ui, |ui| {
        use stillwood_kit::flat::make::{self, Kind};
        let r = &mut editor.flat.recipe;
        ui.horizontal_wrapped(|ui| for (k, name, help) in Kind::ALL { ui.selectable_value(&mut r.kind, k, name).on_hover_text(help); });
        let mut now = ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut r.seed).prefix("Seed "));
            let mut go = ui.button("Paint").on_hover_text("In place of all tiles of this object. Undo brings them back").clicked();
            if ui.button("Another").clicked() { r.seed = r.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % 100_000; go = true; }
            go
        }).inner;
        let before = *r;
        ui.add(egui::Slider::new(&mut r.size.x, 8..=200).text("Tiles across"));
        ui.add(egui::Slider::new(&mut r.size.y, 8..=200).text("Tiles down"));
        ui.add(egui::Slider::new(&mut r.solid, 0.0..=1.0).text("Much of it solid"));
        ui.add(egui::Slider::new(&mut r.grain, 2.0..=20.0).text("Coarse"));
        let room = editor.flat.tiles[0] + 3 <= t.columns && editor.flat.tiles[1] + 3 <= t.rows;
        let mut edged = !editor.flat.plain && room;
        if ui.add_enabled(room, egui::Checkbox::new(&mut edged, "With edges")).on_hover_text("The chosen tile is the upper left one of a block of 3 by 3 with corners, edges and a middle").changed() { editor.flat.plain = !edged; now |= editor.flat.painted.as_ref() == Some(&t.cells); }
        // Once it has painted, the sliders do so at once.
        now |= *r != before && editor.flat.painted.as_ref() == Some(&t.cells);
        if now {
            let first = (editor.flat.tiles[1] * t.columns + editor.flat.tiles[0]) as u16;
            t.cells = make::paint(r, first, edged, t.columns.max(1) as u16).write();
            editor.flat.painted = Some(t.cells.clone());
            changed = true;
        }
    });
    if t.file.is_empty() { ui.weak("Put a sheet of tiles in assets/textures and choose it here"); }
    ui.horizontal(|ui| { ui.label("Solid"); for (v, name) in [(Solidity::No, "No"), (Solidity::Walls, "Walls"), (Solidity::Ledges, "Ledges")] { changed |= ui.selectable_value(&mut t.solid, v, name).on_hover_text(match v { Solidity::No => "Only to look at", Solidity::Walls => "Nothing gets through", Solidity::Ledges => "One can jump up through them and stand on top" }).changed(); } });
    changed |= ui.add(egui::Slider::new(&mut t.layer, -50..=50).text("Layer, higher is in front")).changed();
    ui.horizontal(|ui| { changed |= ui.add(egui::DragValue::new(&mut t.size).speed(0.01).range(0.05..=100.0)).changed(); ui.label("Size of a tile"); });
    changed |= crate::widgets::color(ui, "Colour", &mut t.color);
    ui.horizontal(|ui| { changed |= ui.checkbox(&mut t.smooth, "Smooth").changed(); changed |= ui.checkbox(&mut t.lit, "Lit by lamps").changed(); });
    changed
}

/// What stands for a ready-made thing in the browser: a file, the part of it, and a colour.
#[derive(Resource)]
struct Icons(Vec<Option<(String, egui::Rect, Color)>>, usize);
pub fn icon(world: &mut World, index: usize) -> Option<(String, egui::Rect, Color)> {
    let list = world.resource::<Templates>().0.clone();
    // The starter pictures may have come since.
    let art = world.resource::<Engine>().assets.join(ready::FOLDER).join("tiles.png").exists() as usize;
    if world.get_resource::<Icons>().is_none_or(|i| i.0.len() != list.len() || i.1 != art) {
        let mut out = Vec::new();
        for (name, fill) in &list {
            if !is_ready(name) { out.push(None); continue; }
            let mut e = world.spawn_empty();
            fill(&mut e);
            out.push(e.get::<Picture>().map(|p| {
                // Turned around stands for a round one.
                if p.file.is_empty() && p.round { return (String::new(), egui::Rect::NOTHING, p.color); }
                let (c, r) = (p.columns.max(1) as f32, p.rows.max(1) as f32);
                (p.file.clone(), egui::Rect::from_min_size(pos2((p.frame % p.columns.max(1)) as f32 / c, (p.frame / p.columns.max(1)) as f32 / r), vec2(1.0 / c, 1.0 / r)), p.color)
            }).or(e.get::<Tiles>().filter(|t| !t.file.is_empty()).map(|t| (t.file.clone(), egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(3.0 / t.columns as f32, 3.0 / t.rows as f32)), Color::WHITE))));
            e.despawn();
        }
        world.insert_resource(Icons(out, art));
    }
    world.resource::<Icons>().0.get(index).cloned().flatten()
}
/// Whether a template is one for flat levels.
pub fn is_ready(name: &str) -> bool { ready::READY.iter().any(|r| r.0 == name) }

// ---------------------------------------------------------------- new levels

fn add(world: &mut World, name: &str, at: Vec2, fill: impl FnOnce(&mut EntityWorldMut)) -> Entity {
    let mut e = world.spawn((Placed::default(), Name::new(name.to_string()), Transform::from_translation(at.extend(0.0))));
    fill(&mut e);
    e.id()
}
fn made(name: &str) -> fn(&mut EntityWorldMut) { ready::READY.iter().find(|r| r.0 == name).expect("a ready thing").1 }

/// Write a screen unless there is one of this name.
fn screen_file(world: &World, name: &str, screen: Screen) -> Result<(), String> {
    let file = screen::file(world, name);
    if file.exists() { return Ok(()); }
    if let Some(folder) = file.parent() { std::fs::create_dir_all(folder).map_err(|e| e.to_string())?; }
    std::fs::write(&file, screen.write()).map_err(|e| format!("could not write {}: {e}", file.display()))
}

/// Fill an empty level. Pictures, letters and screens that it needs are written into the asset folder.
pub fn begin(world: &mut World, kind: LevelKind) -> Result<(), String> {
    if kind == LevelKind::Deep { crate::begin_level(world); return Ok(()); }
    if kind == LevelKind::Adventure { return crate::tale::begin(world); }
    let assets = world.resource::<Engine>().assets.clone();
    art::write(&assets)?;
    art::write_font(&assets)?;
    let (display, pause) = (blocks::starter("Display"), blocks::starter("Pause menu"));
    if kind != LevelKind::Menu { screen_file(world, "display", display)?; screen_file(world, "pause", pause)?; }
    let screens = |world: &mut World, at: Vec2| {
        add(world, "Display", at, |e| { e.insert(ShowScreen { screen: "display".into(), ..default() }); });
        add(world, "Pause menu", at + Vec2::X * 1.2, |e| { e.insert(ShowScreen { screen: "pause".into(), at_start: false, key: "Escape".into(), ..default() }); });
        add(world, "Coins", at + Vec2::X * 2.4, |e| { e.insert(Count { send: "all coins".into(), goal: 10.0, ..default() }); });
    };
    match kind {
        LevelKind::Side => {
            add(world, "Flat view", Vec2::new(17.0, 5.0), |e| { e.insert(FlatView { limits: Vec2::new(60.0, 18.0), ..default() }); });
            add(world, "Hills", Vec2::new(17.0, 3.0), |e| { made("Backdrop")(e); if let Some(mut p) = e.get_mut::<Picture>() { p.size = Vec2::new(60.0, 12.0); } });
            let mut g = Grid::default();
            // Land with two gaps, and a step up.
            for x in (-13..12).chain(15..28).chain(31..47) { let top = if (20..28).contains(&x) { 3 } else { 1 }; for y in -4..top { g.edge(x, y, true, 0, 8); } }
            for x in -13..-11 { for y in 1..14 { g.edge(x, y, true, 0, 8); } }
            for x in 45..47 { for y in 1..14 { g.edge(x, y, true, 0, 8); } }
            add(world, "Ground", Vec2::ZERO, |e| { made("Tiles")(e); e.get_mut::<Tiles>().unwrap().cells = g.write(); });
            let mut ledges = Grid::default();
            for (x, y, w) in [(3, 3, 4), (8, 6, 3), (33, 4, 3), (38, 6, 4)] { for i in 0..w { ledges.set(x + i, y, Some(6)); } }
            add(world, "Ledges", Vec2::ZERO, |e| { made("Tiles")(e); let mut t = e.get_mut::<Tiles>().unwrap(); (t.cells, t.solid, t.layer) = (ledges.write(), Solidity::Ledges, 1); });
            let mut plants = Grid::default();
            for (x, y, t) in [(-9, 1, 57), (-5, 1, 51), (-4, 1, 50), (6, 1, 51), (10, 1, 59), (17, 1, 51), (24, 3, 50), (25, 3, 51), (33, 1, 58), (36, 1, 57), (41, 1, 51)] { plants.set(x, y, Some(t)); }
            add(world, "Plants", Vec2::ZERO, |e| { made("Tiles")(e); let mut t = e.get_mut::<Tiles>().unwrap(); (t.cells, t.solid, t.layer) = (plants.write(), Solidity::No, -1); });
            add(world, "Hero", Vec2::new(-7.0, 1.6), made("Hero"));
            for (i, at) in [(4.0, 4.5), (5.0, 4.5), (6.0, 4.5), (9.5, 7.5), (13.5, 5.0), (22.0, 4.5), (34.5, 5.5), (39.0, 7.5), (40.0, 7.5), (41.0, 7.5)].into_iter().enumerate() { add(world, &format!("Coin {}", i + 1), Vec2::from(at), made("Coin")); }
            for (i, at) in [(9.0, 1.5), (23.5, 3.5), (37.0, 1.5)].into_iter().enumerate() { add(world, &format!("Critter {}", i + 1), Vec2::from(at), made("Critter")); }
            add(world, "Lift", Vec2::new(29.5, 1.0), |e| { made("Moving platform")(e); e.get_mut::<Picture>().unwrap().size.x = 2.0; if let Some(mut m) = e.get_mut::<Mover>() { (m.offset, m.seconds) = (Vec3::Y * 3.5, 2.5); } });
            for x in [18.5, 19.5] { add(world, "Spikes", Vec2::new(x, 1.5), made("Spikes")); }
            add(world, "Checkpoint", Vec2::new(21.5, 3.5), made("Checkpoint"));
            add(world, "Heart", Vec2::new(26.5, 4.0), made("Heart"));
            add(world, "All coins found", Vec2::new(-7.0, 13.0), |e| { e.insert(Say { on: "all coins".into(), text: "You found all the coins!".into(), ..default() }); });
            add(world, "Welcome", Vec2::new(-5.8, 13.0), |e| { e.insert((Zone { size: Vec3::new(6.0, 6.0, 1.0), enter: "welcome".into(), once: true, ..default() }, Say { on: "welcome".into(), text: "A and D to run, Space to jump. Land on critters to squash them.".into(), seconds: 6.0 })); });
            // Around the hero's start, though its sign is out of the way.
            if let Some(e) = placed(world).into_iter().find(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == "Welcome")) { world.get_mut::<Transform>(e).unwrap().translation = Vec3::new(-7.0, 3.5, 0.0); }
            screens(world, Vec2::new(-10.0, 13.0));
        }
        LevelKind::Above => {
            add(world, "Flat view", Vec2::ZERO, |e| { e.insert(FlatView { limits: Vec2::new(40.0, 28.0), gravity: 0.0, background: Color::srgb(0.2, 0.42, 0.26), ..default() }); });
            let mut grass = Grid::default();
            for y in -14..14 { for x in -20..20 { grass.set(x, y, Some(if (x * 7 + y * 13).rem_euclid(17) == 0 { 31 } else { 30 })); } }
            for (from, to, first) in [((-15, -2), (14, 0), 24), ((-3, -9), (-1, 8), 24)] { for y in from.1..=to.1 { for x in from.0..=to.0 { grass.edge(x, y, true, first, 8); } } }
            add(world, "Meadow", Vec2::ZERO, |e| { made("Tiles")(e); let mut t = e.get_mut::<Tiles>().unwrap(); (t.cells, t.solid, t.layer) = (grass.write(), Solidity::No, -10); });
            let mut walls = Grid::default();
            for x in -20..20 { for y in [-14, 13] { walls.set(x, y, Some(46)); } }
            for y in -14..14 { for x in [-20, 19] { walls.set(x, y, Some(46)); } }
            for (x, y) in [(4, 4), (5, 4), (6, 4), (7, 4), (8, 4), (4, 9), (5, 9), (6, 9), (7, 9), (8, 9), (4, 5), (4, 7), (4, 8), (8, 5), (8, 6), (8, 7), (8, 8)] { walls.set(x, y, Some(47)); }
            for (x, y) in [(-8, 5), (-12, 8), (-6, -7), (12, -8)] { walls.set(x, y, Some(58)); }
            for x in 5..11 { for y in -10..-5 { walls.edge(x, y, true, 27, 8); } }
            add(world, "Walls and water", Vec2::ZERO, |e| { made("Tiles")(e); e.get_mut::<Tiles>().unwrap().cells = walls.write(); });
            add(world, "Hero", Vec2::new(-2.0, -1.0), made("Hero from above"));
            add(world, "Gate", Vec2::new(4.5, 6.5), |e| { made("Gate")(e); e.get_mut::<Picture>().unwrap().size = Vec2::ONE; if let Some(mut m) = e.get_mut::<Mover>() { m.offset = Vec3::Y * 1.0; } });
            add(world, "Lever", Vec2::new(-9.5, -4.5), made("Lever"));
            for (i, at) in [(6.0, 6.0), (7.0, 6.0), (6.0, 7.0), (7.0, 7.0), (-13.5, 0.5), (12.5, -0.5), (-1.5, 7.5), (-1.5, -8.0), (14.5, 9.5), (-14.5, -10.5)].into_iter().enumerate() { add(world, &format!("Coin {}", i + 1), Vec2::from(at), made("Coin")); }
            for (i, at) in [(11.0, 7.0), (-12.0, 4.0), (0.0, -11.0)].into_iter().enumerate() { add(world, &format!("Critter {}", i + 1), Vec2::from(at), made("Critter from above")); }
            add(world, "Crate", Vec2::new(1.5, 2.5), made("Crate"));
            add(world, "All coins found", Vec2::new(-16.0, 11.0), |e| { e.insert(Say { on: "all coins".into(), text: "You found all the coins!".into(), ..default() }); });
            screens(world, Vec2::new(-14.0, 11.0));
        }
        LevelKind::Menu => {
            // The first level that is not this one is where the game begins.
            let own = world.resource::<Level>().path.as_ref().and_then(|p| p.file_stem()?.to_str().map(String::from)).unwrap_or_default();
            let mut levels = crate::assets::levels(world);
            levels.retain(|l| *l != own);
            let first = if levels.iter().any(|l| l == "start") { "start".into() } else { levels.first().cloned().unwrap_or_default() };
            let mut menu = blocks::starter("Main menu");
            for id in menu.all().iter().map(|p| p.0.id).collect::<Vec<_>>() { for a in &mut menu.part_mut(id).unwrap().acts { if let screen::Act::NewGame(l) = a { *l = first.clone(); } } }
            screen_file(world, "menu", menu)?;
            add(world, "Flat view", Vec2::ZERO, |e| { e.insert(FlatView { follow: false, ..default() }); });
            add(world, "Hills", Vec2::new(0.0, -2.0), |e| { made("Backdrop")(e); if let Some(mut p) = e.get_mut::<Picture>() { p.size = Vec2::new(50.0, 10.0); } });
            add(world, "Menu", Vec2::new(-4.0, 4.0), |e| { e.insert(ShowScreen { screen: "menu".into(), ..default() }); });
        }
        LevelKind::Deep | LevelKind::Adventure => unreachable!(),
    }
    Ok(())
}
