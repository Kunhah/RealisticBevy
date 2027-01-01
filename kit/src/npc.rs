//! People and animals that find their way: they walk from place to place, notice the player and follow. Paths are
//! searched over the solid world as it is at that moment, so nothing has to be prepared, and a closed door is an obstacle.
use crate::{KitSystems, player::Player, walker::{Gait, Steer, Walker}};
use avian3d::prelude::*;
use bevy::{platform::collections::{HashMap, HashSet}, prelude::*};
use std::{cmp::Reverse, collections::BinaryHeap};
use stillwood::prelude::*;

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Walker)]
pub struct Npc {
    /// Names of the objects to walk to, in turn.
    pub patrol: Vec<String>,
    /// Seconds to stay at each.
    pub wait: f32,
    /// Follows the player once seen.
    pub follow: bool,
    /// Metres.
    pub sight: f32,
    /// Stops this far from the player.
    pub near: f32,
    pub hurry: bool,
}
impl Default for Npc { fn default() -> Self { Self { patrol: Vec::new(), wait: 2.0, follow: false, sight: 15.0, near: 1.5, hurry: false } } }

/// Where someone is going. Set `goal` from your own code to send anyone with a `Walker` somewhere.
#[derive(Component, Clone, Debug, Default)]
pub struct Route {
    pub goal: Option<Vec3>,
    pub run: bool,
    /// The way still ahead.
    pub path: Vec<Vec3>,
    /// The goal cannot be reached; the path leads as close as possible.
    pub partial: bool,
    planned: Option<Vec3>,
    again: f32,
    /// Seconds without getting closer.
    stuck: f32,
    closest: f32,
    /// Which place of the patrol, and how long already there.
    stop: usize,
    waited: f32,
    seen: f32,
}

const CELL: f32 = 0.4;
/// Cells looked at per search. Enough for some 30 m around obstacles.
const SEARCH: usize = 2500;

/// The way over solid ground for someone of this size. None when the start is not on the ground. The flag tells
/// whether the goal is reached, or the path only gets closer.
pub fn find_path(query: &SpatialQuery, walker: &Walker, from: Vec3, to: Vec3, ignore: &SpatialQueryFilter) -> Option<(Vec<Vec3>, bool)> {
    let steep = walker.slope.to_radians().cos();
    // A little narrower than the body, which slides along corners by itself.
    let clear = Collider::capsule(walker.radius * 0.9, (walker.height - walker.step - walker.radius * 1.8).max(0.05));
    let middle = walker.step + (walker.height - walker.step) * 0.5 + 0.02;
    let stand = |x: f32, y: f32, z: f32| {
        let hit = query.cast_ray(Vec3::new(x, y + walker.step + 0.1, z), Dir3::NEG_Y, walker.step * 2.0 + 0.2, true, ignore)?;
        let floor = y + walker.step + 0.1 - hit.distance;
        let place = Vec3::new(x, floor, z);
        (hit.normal.y >= steep && query.shape_intersections(&clear, place + Vec3::Y * middle, Quat::IDENTITY, ignore).is_empty()).then_some(place)
    };
    let cell = |p: Vec3| ((p.x / CELL).round() as i32, (p.z / CELL).round() as i32, (p.y / 1.2).round() as i32);
    let guess = |p: Vec3| p.xz().distance(to.xz()) + (p.y - to.y).abs() * 0.5;

    struct Node { place: Vec3, cost: f32, from: Option<usize> }
    let mut nodes = vec![Node { place: from, cost: 0.0, from: None }];
    let mut known = HashMap::from([(cell(from), 0usize)]);
    let mut done = HashSet::<usize>::default();
    let key = |v: f32| Reverse((v * 1000.0) as u64);
    let mut open = BinaryHeap::from([(key(guess(from)), 0usize)]);
    let (mut best, mut reached) = (0usize, false);
    while let Some((_, i)) = open.pop() {
        if !done.insert(i) { continue; }
        let (place, cost) = (nodes[i].place, nodes[i].cost);
        if guess(place) < guess(nodes[best].place) { best = i; }
        if place.xz().distance(to.xz()) < CELL && (place.y - to.y).abs() < 1.2 { (best, reached) = (i, true); break; }
        if done.len() > SEARCH { break; }
        let (cx, cz) = ((place.x / CELL).round(), (place.z / CELL).round());
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (x, z) = ((cx + dx as f32) * CELL, (cz + dz as f32) * CELL);
            // Seen before at about this height, and no better from here.
            let price = cost + Vec2::new(dx as f32, dz as f32).length() * CELL;
            let old = known.get(&cell(Vec3::new(x, place.y, z))).copied();
            if old.is_some_and(|o| done.contains(&o) || nodes[o].cost <= price) { continue; }
            let Some(there) = stand(x, place.y, z) else { continue };
            let price = price + (there.y - place.y).abs();
            let slot = known.get(&cell(there)).copied();
            let slot = match slot {
                Some(s) if done.contains(&s) || nodes[s].cost <= price => continue,
                Some(s) => { nodes[s] = Node { place: there, cost: price, from: Some(i) }; s }
                None => { nodes.push(Node { place: there, cost: price, from: Some(i) }); known.insert(cell(there), nodes.len() - 1); nodes.len() - 1 }
            };
            open.push((key(price + guess(there)), slot));
        }
    }
    if best == 0 && !reached { return None; }
    let mut path = Vec::new();
    let mut at = Some(best);
    while let Some(i) = at { path.push(nodes[i].place); at = nodes[i].from; }
    path.reverse();
    if reached { path.push(to); }
    // Cut corners wherever the straight way is free as well.
    let straight = |a: Vec3, b: Vec3| {
        let steps = (a.xz().distance(b.xz()) / (CELL * 0.75)).ceil().max(1.0) as usize;
        let mut y = a.y;
        (1..=steps).all(|s| { let p = a.lerp(b, s as f32 / steps as f32); stand(p.x, y, p.z).map(|there| y = there.y).is_some() }) && (y - b.y).abs() < walker.step + 0.1
    };
    let (mut short, mut i) = (Vec::new(), 0);
    while i + 1 < path.len() {
        // Far ends first, but not every one: each test costs as much as its length.
        let mut far = (path.len() - 1).min(i + 24);
        while far > i + 1 && !straight(path[i], path[far]) { far = i + (far - i) / 2; }
        short.push(path[far]);
        i = far;
    }
    Some((short, reached))
}

pub(crate) fn think(
    mut people: Query<(&Npc, &Walker, &Transform, &mut Route, Option<&crate::foe::Mind>, Has<crate::talk::Engaged>)>, players: Query<(Entity, &Transform, &Walker), With<Player>>,
    names: Query<(&Name, &GlobalTransform), Without<Walker>>, query: SpatialQuery, time: Res<Time>,
) {
    let player = players.iter().next();
    for (npc, walker, place, mut route, mind, busy) in &mut people {
        // Someone who fights or talks does not go on with the usual things.
        if busy { route.goal = None; continue; }
        if mind.is_some_and(|m| m.mood != crate::foe::Mood::Calm) { continue; }
        let here = place.translation;
        let mut chasing = false;
        if npc.follow && let Some((e, at, body)) = player {
            let (eyes, head) = (here + Vec3::Y * walker.height * 0.9, at.translation + Vec3::Y * body.height * 0.9);
            let sees = Dir3::new_and_length(head - eyes).is_ok_and(|(way, far)| far < npc.sight && {
                // Start outside the own body.
                query.cast_ray(eyes + *way * (walker.radius + 0.05), way, far, true, &SpatialQueryFilter::DEFAULT).is_none_or(|h| h.entity == e || h.distance > far - 0.4)
            });
            // Keeps going for a while after losing sight.
            route.seen = if sees { 4.0 } else { route.seen - time.delta_secs() };
            if route.seen > 0.0 {
                chasing = true;
                route.run = npc.hurry;
                let far = at.translation.distance(here);
                route.goal = (far > npc.near).then_some(at.translation);
            }
        }
        if chasing { continue; }
        route.run = npc.hurry && npc.follow && route.run && !npc.patrol.is_empty();
        if npc.patrol.is_empty() { if npc.follow { route.goal = None; } continue; }
        let stop = route.stop % npc.patrol.len();
        let Some((_, there)) = names.iter().find(|(n, _)| n.as_str() == npc.patrol[stop]) else { route.stop += 1; continue };
        let there = there.translation();
        let arrived = here.xz().distance(there.xz()) < 0.6 || (route.partial && route.path.is_empty() && route.planned.is_some());
        if !arrived { route.goal = Some(there); continue; }
        route.goal = None;
        route.waited += time.delta_secs();
        if route.waited >= npc.wait { (route.waited, route.partial, route.planned) = (0.0, false, None); route.stop += 1; }
    }
}

pub(crate) fn go(mut people: Query<(Entity, &Walker, &mut Route, &mut Steer, &Gait, &mut Transform), Without<Player>>, query: SpatialQuery, time: Res<Time>) {
    let dt = time.delta_secs();
    // Searching takes time, so at most one path per frame.
    let mut searched = false;
    for (e, walker, mut route, mut steer, gait, mut place) in &mut people {
        let Some(goal) = route.goal else {
            if !route.path.is_empty() { route.path.clear(); }
            if steer.direction != Vec3::ZERO { steer.direction = Vec3::ZERO; }
            route.planned = None;
            continue;
        };
        let here = place.translation;
        route.again -= dt;
        let moved = route.planned.is_none_or(|p| p.distance(goal) > 0.8);
        if (moved || route.stuck > 1.0) && route.again <= 0.0 && gait.grounded && !searched {
            searched = true;
            // People step aside, so they are no obstacle.
            let (path, whole) = find_path(&query, walker, here, goal, &SpatialQueryFilter::from_excluded_entities([e])).unwrap_or_default();
            (route.path, route.partial, route.planned, route.stuck, route.closest) = (path, !whole, Some(goal), 0.0, f32::MAX);
            route.again = 0.6;
        }
        while route.path.first().is_some_and(|p| p.xz().distance(here.xz()) < if route.path.len() > 1 { 0.3 } else { 0.15 }) { route.path.remove(0); route.closest = f32::MAX; route.stuck = 0.0; }
        let Some(next) = route.path.first().copied() else { steer.direction = Vec3::ZERO; continue };
        let left = next.xz().distance(here.xz());
        if left < route.closest - 0.02 { (route.closest, route.stuck) = (left, 0.0); } else { route.stuck += dt; }
        steer.direction = (next - here).with_y(0.0).normalize_or_zero();
        steer.run = route.run;
        if steer.direction != Vec3::ZERO {
            let turn = Quat::from_rotation_y(steer.direction.x.atan2(steer.direction.z));
            place.rotation = place.rotation.slerp(turn, 1.0 - (-8.0 * dt).exp());
        }
    }
}

fn begin(mut commands: Commands, new: Query<Entity, (With<Npc>, Without<Route>)>) { for e in &new { commands.entity(e).try_insert(Route::default()); } }
fn reset(mut commands: Commands, all: Query<Entity, With<Route>>) { for e in &all { commands.entity(e).try_remove::<Route>(); } }

pub(crate) struct NpcPlugin;
impl Plugin for NpcPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Npc>().add_systems(Update, (begin.in_set(KitSystems::Prepare), (think, go).chain().in_set(KitSystems::Think))).add_systems(OnExit(Mode::Play), reset);
    }
}
