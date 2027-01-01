//! Fighting: blades, bows, guns and what they do to others. Whoever fights is a `Fighter`: the player, and every `Foe`.
//! Weapons are items, see `items`. A blow lands a moment after it begins, so that it can be seen, guarded and dodged.
use crate::{KitSystems, breaking::Breakable, effects::{self, Effect}, foe::{Foe, Noise}, input::Controls, items::{self, Bag, Book, Looks, Sort}, logic::Health, player::{Player, View}, timeline::Director, walker::{Gait, Steer, Walker}, wares::Ware};
use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, platform::collections::HashSet, prelude::*};
use serde::{Deserialize, Serialize};
use stillwood::{menu::Menu, prelude::*};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weapon {
    /// Throws or fires something instead of striking.
    pub shot: bool,
    pub harm: f32,
    /// Seconds from one attack to the next.
    pub every: f32,
    /// Seconds until a blow lands.
    pub delay: f32,
    /// How far a blow goes, in metres.
    pub reach: f32,
    /// How far to the side, in degrees, both sides together.
    pub angle: f32,
    /// Metres per second.
    pub push: f32,
    /// Goes on as long as the button is held.
    pub auto: bool,
    /// Of the shot, in metres per second.
    pub speed: f32,
    /// How much it falls: 1 is like a stone, 0 flies straight.
    pub drop: f32,
    /// Degrees.
    pub spread: f32,
    /// How many at once.
    pub pellets: u32,
    /// The item it uses up. Empty never runs out.
    pub ammo: String,
    /// Shots before it must be loaded again. 0 never.
    pub magazine: u32,
    pub reload: f32,
    /// Metres. More than 0 explodes.
    pub blast: f32,
    pub color: [f32; 3],
    pub sound: String,
    pub hit_sound: String,
    pub reload_sound: String,
    /// The animation of the figure that attacks, for models with clips.
    pub clip: String,
}
impl Default for Weapon {
    fn default() -> Self { Self { shot: false, harm: 20.0, every: 0.6, delay: 0.18, reach: 1.9, angle: 90.0, push: 3.0, auto: false, speed: 60.0, drop: 0.0, spread: 0.0, pellets: 1, ammo: String::new(), magazine: 0, reload: 1.5, blast: 0.0, color: [1.0, 0.8, 0.4], sound: String::new(), hit_sound: String::new(), reload_sound: String::new(), clip: String::new() } }
}
impl Weapon {
    pub fn sword() -> Self { Self::default() }
    pub fn dagger() -> Self { Self { harm: 13.0, every: 0.35, delay: 0.1, reach: 1.5, angle: 60.0, push: 1.5, ..default() } }
    pub fn axe() -> Self { Self { harm: 38.0, every: 1.05, delay: 0.36, reach: 1.9, angle: 100.0, push: 4.5, ..default() } }
    pub fn hammer() -> Self { Self { harm: 32.0, every: 1.15, delay: 0.42, reach: 1.9, angle: 110.0, push: 9.0, ..default() } }
    pub fn spear() -> Self { Self { harm: 18.0, every: 0.7, delay: 0.2, reach: 2.7, angle: 35.0, push: 3.5, ..default() } }
    pub fn bow() -> Self { Self { shot: true, harm: 34.0, every: 0.9, delay: 0.25, speed: 38.0, drop: 0.6, push: 3.0, ammo: "Arrows".into(), color: [0.5, 0.35, 0.2], ..default() } }
    pub fn staff() -> Self { Self { shot: true, harm: 26.0, every: 0.8, delay: 0.2, speed: 18.0, blast: 1.8, push: 4.0, color: [1.0, 0.45, 0.12], ..default() } }
    pub fn pistol() -> Self { Self { shot: true, harm: 18.0, every: 0.22, delay: 0.0, speed: 150.0, spread: 0.8, push: 1.5, ammo: "Bullets".into(), magazine: 7, reload: 1.2, ..default() } }
    pub fn rifle() -> Self { Self { shot: true, harm: 14.0, every: 0.1, delay: 0.0, speed: 200.0, spread: 1.4, push: 1.0, auto: true, ammo: "Bullets".into(), magazine: 30, reload: 2.0, ..default() } }
    pub fn shotgun() -> Self { Self { shot: true, harm: 9.0, every: 0.9, delay: 0.0, speed: 140.0, spread: 5.0, pellets: 8, push: 2.0, ammo: "Bullets".into(), magazine: 6, reload: 2.2, ..default() } }
    pub fn launcher() -> Self { Self { shot: true, harm: 90.0, every: 1.4, delay: 0.0, speed: 30.0, drop: 0.15, blast: 4.5, push: 9.0, ammo: "Rockets".into(), magazine: 1, reload: 1.8, ..default() } }
    pub fn fists() -> Self { Self { harm: 8.0, every: 0.8, delay: 0.25, reach: 1.5, angle: 70.0, push: 2.0, ..default() } }
    /// Harm each second, for choosing between them.
    pub fn power(&self) -> f32 { self.harm * self.pellets.max(1) as f32 / self.every.max(0.05) }
}

/// Someone who can attack. Set `attack` for one frame to begin; `aim` says where to.
#[derive(Component, Clone, Debug)]
pub struct Fighter {
    /// The item in the hand. Empty are bare hands, which the player does not use.
    pub weapon: String,
    pub attack: bool,
    /// Holds shield or weapon in front.
    pub guard: bool,
    pub aim: Vec3,
    /// Percent of each blow that is taken away.
    pub armor: f32,
    /// Percent that a shield takes from blows in front, while guarding.
    pub shield: f32,
    /// Seconds until the next attack can begin.
    pub next: f32,
    /// Seconds since the attack that is going on began, and whether it has landed.
    pub swing: Option<(f32, bool)>,
    /// Which one in a row. Every third is the strongest.
    pub blow: u32,
    pub rest: f32,
    /// Seconds until it is loaded.
    pub reloading: f32,
    pub loaded: u32,
    /// Seconds in which nothing hurts, while dodging.
    pub safe: f32,
    /// Seconds in which it cannot do anything.
    pub stun: f32,
    /// Seconds since the last shot, which makes the weapon kick.
    pub kick: f32,
    /// Its blows count so many times, and take so many times as long to land. Enemies are slower, so that they can be read.
    pub strength: f32,
    pub slow: f32,
    pub guarded: f32,
}
impl Default for Fighter { fn default() -> Self { Self { strength: 1.0, slow: 1.0, weapon: String::new(), attack: false, guard: false, aim: Vec3::Z, armor: 0.0, shield: 0.0, next: 0.0, swing: None, blow: 0, rest: 9.0, reloading: 0.0, loaded: 0, safe: 0.0, stun: 0.0, kick: 9.0, guarded: 9.0 } } }

/// Where a weapon is held by a model with bones. Without this a bone is looked for that is called like a right hand.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Grip { pub bone: String, /** Metres from the bone. */ pub at: Vec3, /** Degrees. */ pub turn: Vec3 }
/// Where the figure's hands are, once they are known. The second one holds the shield.
#[derive(Component, Clone, Copy, Debug)]
pub struct Hands(pub Entity, pub Option<Entity>);

/// Who hurt this one last. Foes answer to it.
#[derive(Component, Clone, Copy, Debug)]
pub struct Struck { pub by: Option<Entity>, pub ago: f32 }

/// The weapon someone fights with, as the book has it.
pub fn weapon(book: &Book, name: &str) -> Weapon { book.item(name).filter(|i| i.sort == Sort::Weapon).map_or_else(Weapon::fists, |i| i.weapon.clone()) }

impl Fighter {
    /// The weapon as this one uses it.
    pub fn with(&self, book: &Book) -> Weapon { let mut w = weapon(book, &self.weapon); w.harm *= self.strength; if !w.shot { w.delay *= self.slow; w.every *= 1.0 + (self.slow - 1.0) * 0.5; } w }
}

/// The object that is hurt when this body is hit: itself, or one it is a part of.
fn whole(world: &World, mut e: Entity) -> Entity {
    let start = e;
    loop { if world.get::<Health>(e).is_some() || world.get::<Breakable>(e).is_some() { return e; } match world.get::<ChildOf>(e) { Some(p) => e = p.parent(), None => return start } }
}

/// Take health away, less what guard and armour stop. Returns what was really taken.
pub fn hurt(world: &mut World, who: Entity, points: f32, push: Vec3, by: Option<Entity>, at: Vec3) -> f32 {
    if world.get_entity(who).is_err() || by.is_some_and(|b| b != who && crate::foe::friends(world, b, who)) { return 0.0; }
    let mut points = points;
    let mut push = push;
    let mut note = None;
    let facing = world.get::<Transform>(who).map(|t| t.rotation * Vec3::Z).unwrap_or(Vec3::Z);
    if let Some(mut f) = world.get_mut::<Fighter>(who) {
        if f.safe > 0.0 { return 0.0; }
        if f.guard && f.stun <= 0.0 && facing.dot(push.with_y(0.0).normalize_or_zero()) < -0.2 {
            // Guarding at the last moment takes everything, and throws the attacker off balance.
            let quick = f.guarded < 0.22;
            let shield = if quick { 100.0 } else { f.shield.max(35.0) };
            points *= 1.0 - (shield / 100.0).min(1.0);
            push *= 0.4;
            note = Some(if quick { "Parried" } else { "Guarded" });
        }
        points *= 1.0 - (f.armor / 100.0).clamp(0.0, 0.95);
        if note.is_none() && points >= 10.0 && f.stun <= 0.0 { f.stun = 0.25; }
    }
    if note == Some("Parried") && let Some(mut f) = by.and_then(|b| world.get_mut::<Fighter>(b)) { (f.stun, f.swing) = (1.1, None); }
    if let Some(mut g) = world.get_mut::<Gait>(who) { let up = if push.length() > 6.0 { 2.5 } else { 0.0 }; if up > 0.0 { g.push(push + Vec3::Y * up); } else { g.velocity += push; } }
    else if let Some(m) = world.get::<ComputedMass>(who).map(|m| m.inverse()) && let Some(mut v) = world.get_mut::<LinearVelocity>(who) { v.0 += push * (m * 25.0).min(1.0); }
    if let Some(mut h) = world.get_mut::<Health>(who) && h.points > 0.0 {
        if points > 0.0 { h.points -= points; }
        world.entity_mut(who).insert(Struck { by, ago: 0.0 });
        let player = world.get::<Player>(who).is_some();
        if player { world.resource_mut::<Director>().shake((points * 0.003).min(0.12), 0.2); world.resource_mut::<Pain>().0 = (points / 40.0).clamp(0.15, 0.7); }
        let text = note.map_or_else(|| format!("{}", points.round()), String::from);
        if note.is_some() || points >= 0.5 { world.spawn((Pop { at: at + Vec3::Y * 0.25, age: 0.0 }, Text(text), TextFont { font_size: FontSize::Px(if player { 18.0 } else { 22.0 }), ..default() }, TextColor(if player { Color::srgb(1.0, 0.35, 0.3) } else if note.is_some() { Color::srgb(0.7, 0.85, 1.0) } else { Color::WHITE }), TextShadow::default(), Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden, DespawnOnExit(Mode::Play))); }
    } else if points >= 5.0 && world.get::<Health>(who).is_none() && world.get::<Breakable>(who).is_some() { crate::breaking::smash(world, who, Some(at - push)); }
    points
}

/// The player: what the bag says is in the hand, and what the buttons ask for.
fn player_fights(
    mut commands: Commands, controls: Controls, bag: Res<Bag>, book: Res<Book>, query: SpatialQuery, cameras: Query<&Transform, (With<EngineCamera>, Without<Player>)>,
    mut players: Query<(Entity, &mut Player, &Transform, &Walker, &Gait, &Steer, Option<&mut Fighter>)>, foes: Query<(Entity, &GlobalTransform, &Walker, &Foe), Without<Player>>, time: Res<Time>, mut wait: Local<f32>,
) {
    let (Some((me, mut p, place, walker, gait, steer, fighter)), Ok(camera)) = (players.iter_mut().next(), cameras.single()) else { return };
    let Some(mut f) = fighter else { commands.entity(me).try_insert(Fighter::default()); return };
    if f.weapon != bag.weapon { let w = weapon(&book, &bag.weapon); (f.weapon, f.swing, f.reloading, f.next) = (bag.weapon.clone(), None, 0.0, 0.3); f.loaded = bag.loaded.get(&bag.weapon).copied().unwrap_or(w.magazine); }
    f.armor = book.item(&bag.armor).map_or(0.0, |i| i.guard);
    f.shield = book.item(&bag.shield).map_or(0.0, |i| i.guard);
    let w = weapon(&book, &f.weapon);
    let armed = !f.weapon.is_empty() && p.active && p.held.is_none();
    f.attack = armed && if w.auto { controls.pressed("attack") } else { controls.just_pressed("attack") };
    f.guard = p.active && controls.pressed("guard") && (f.shield > 0.0 || armed && !w.shot);
    p.near = armed && w.shot && controls.pressed("guard");
    if armed && w.magazine > 0 && controls.just_pressed("reload") && f.reloading <= 0.0 && f.loaded < w.magazine && (w.ammo.is_empty() || bag.count(&w.ammo) > 0) { f.reloading = w.reload.max(0.01); }
    *wait -= time.delta_secs();
    // Without anything to fight with or against, the button does nothing, as in games without fights.
    if controls.just_pressed("dodge") && p.active && *wait <= 0.0 && gait.grounded && (armed || !foes.is_empty()) {
        let way = if steer.direction.length() > 0.1 { steer.direction.normalize() } else { place.rotation * Vec3::NEG_Z };
        (f.safe, *wait) = (0.4, 0.8);
        let e = me;
        commands.queue(move |world: &mut World| if let Some(mut g) = world.get_mut::<Gait>(e) { g.push(way * 7.5 + Vec3::Y * 1.6); });
    }
    // Looking at one of them.
    let eye = place.translation + Vec3::Y * walker.height_now(gait) * 0.85;
    let middle = |t: &GlobalTransform, w: &Walker| t.translation() + Vec3::Y * w.height * 0.6;
    if controls.just_pressed("lock on") {
        p.lock = if p.lock.is_some() { None } else {
            foes.iter().filter(|f| !f.3.friend).filter_map(|(e, t, w, _)| { let way = middle(t, w) - camera.translation; let aim = way.normalize_or_zero().dot(*camera.forward()); (way.length() < 25.0 && aim > 0.6).then_some((e, aim - way.length() * 0.01)) }).max_by(|a, b| a.1.total_cmp(&b.1)).map(|f| f.0)
        };
    }
    let target = p.lock.and_then(|e| foes.get(e).ok()).map(|(_, t, w, _)| middle(t, w)).filter(|t| t.distance(eye) < 30.0);
    if target.is_none() { p.lock = None; }
    let ahead = *camera.forward();
    f.aim = match target {
        Some(t) => { let way = t - eye; p.turn_to(way, 1.0 - (-9.0 * time.delta_secs()).exp()); if w.shot { way + Vec3::Y * w.drop * 4.9 * (way.length() / w.speed.max(1.0)).powi(2) } else { way } }
        None if p.view == View::First => ahead,
        // Over the shoulder the shot must go to where the middle of the picture shows.
        None => { let me = SpatialQueryFilter::from_excluded_entities([me]); let far = query.cast_ray(camera.translation + ahead * p.back(), Dir3::new(ahead).unwrap_or(Dir3::Z), 100.0, true, &me).map_or(100.0, |h| h.distance); camera.translation + ahead * (p.back() + far) - eye }
    }.normalize_or(ahead);
}

/// Something on its way.
#[derive(Component)]
struct Shot { speed: Vec3, weapon: Weapon, by: Option<Entity>, age: f32 }

fn fight(world: &mut World, mut seed: Local<u32>) {
    let dt = world.resource::<Time>().delta_secs();
    if dt <= 0.0 { return; }
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Fighter>>().iter(world).collect();
    for me in all {
        let mut f = world.get::<Fighter>(me).unwrap().clone();
        let w = f.with(world.resource::<Book>());
        let player = world.get::<Player>(me).is_some();
        for t in [&mut f.next, &mut f.safe, &mut f.stun] { *t = (*t - dt).max(0.0); }
        f.rest += dt; f.kick += dt;
        f.guarded = if f.guard { f.guarded + dt } else { 0.0 };
        if f.reloading > 0.0 {
            f.reloading -= dt;
            if f.reloading <= 0.0 {
                f.reloading = 0.0;
                let want = w.magazine - f.loaded.min(w.magazine);
                let got = if player && !w.ammo.is_empty() { let n = want.min(items::have(world, &w.ammo)); items::take(world, &w.ammo, n); n } else { want };
                f.loaded += got;
                if player { let mut b = world.resource_mut::<Bag>(); let name = f.weapon.clone(); b.loaded.insert(name, f.loaded); }
            }
        }
        if f.attack && f.next <= 0.0 && f.stun <= 0.0 && f.reloading <= 0.0 {
            let short = player && w.shot && if w.magazine > 0 { f.loaded == 0 } else { !w.ammo.is_empty() && items::have(world, &w.ammo) == 0 };
            let empty = !player && w.shot && w.magazine > 0 && f.loaded == 0;
            if short || empty {
                if empty || w.magazine > 0 && (w.ammo.is_empty() || items::have(world, &w.ammo) > 0) { f.reloading = w.reload.max(0.01); let at = world.get::<Transform>(me).map(|t| t.translation); items::hear(world, &w.reload_sound, at); }
                else { crate::timeline::say(world, &format!("No {} left", w.ammo), 1.5); f.next = 0.4; }
            } else {
                f.blow = if f.rest < w.every + 0.45 { f.blow + 1 } else { 0 };
                (f.swing, f.next, f.rest) = (Some((0.0, false)), w.every, 0.0);
                if !w.clip.is_empty() { crate::states::act(world, me, &w.clip, false); }
                if !w.shot { let at = world.get::<Transform>(me).map(|t| t.translation); items::hear(world, &w.sound, at); }
            }
        }
        f.attack = false;
        let mut strike = false;
        if let Some((age, landed)) = &mut f.swing {
            *age += dt;
            if !*landed && f.stun > 0.0 && !player { *landed = true; } else if !*landed && *age >= w.delay { *landed = true; strike = true; }
            if *age > w.every.max(w.delay + 0.25) { f.swing = None; }
        }
        if strike && w.shot { f.kick = 0.0; if w.magazine > 0 { f.loaded = f.loaded.saturating_sub(1); } }
        let (aim, blow, loaded, name) = (f.aim.normalize_or(Vec3::Z), f.blow, f.loaded, f.weapon.clone());
        world.entity_mut(me).insert(f);
        if !strike { continue; }
        *seed = seed.wrapping_add(1);
        if w.shot {
            if player { if w.magazine > 0 { world.resource_mut::<Bag>().loaded.insert(name, loaded); } else if !w.ammo.is_empty() { items::take(world, &w.ammo, 1); } }
            shoot(world, me, &w, aim, *seed);
        } else { slash(world, me, &w, aim, blow); }
    }
    fly(world, dt);
}

fn eye(world: &World, e: Entity) -> Vec3 {
    let (at, tall) = (world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.translation), world.get::<Walker>(e).map_or(1.7, |w| world.get::<Gait>(e).map_or(w.height, |g| w.height_now(g))));
    at + Vec3::Y * tall * 0.85
}
fn cast(world: &mut World, from: Vec3, way: Vec3, far: f32, but: Vec<Entity>) -> Option<(Entity, f32, Vec3)> {
    let way = Dir3::new(way).ok()?;
    world.run_system_cached_with(|In((from, way, far, but)): In<(Vec3, Dir3, f32, Vec<Entity>)>, query: SpatialQuery| query.cast_ray(from, way, far, true, &SpatialQueryFilter::from_excluded_entities(but)).map(|h| (h.entity, h.distance, h.normal)), (from, way, far, but)).ok()?
}

fn slash(world: &mut World, me: Entity, w: &Weapon, aim: Vec3, blow: u32) {
    let from = eye(world, me) - Vec3::Y * 0.2;
    let near = world.run_system_cached_with(|In((at, r)): In<(Vec3, f32)>, query: SpatialQuery| query.shape_intersections(&Collider::sphere(r), at, Quat::IDENTITY, &default()), (from, w.reach + 0.3)).unwrap_or_default();
    let mut seen = HashSet::from([me]);
    let strong = if blow % 3 == 2 { 1.5 } else { 1.0 };
    let mut hit = false;
    for body in near {
        let e = whole(world, body);
        if !seen.insert(e) { continue; }
        let loose = world.get::<RigidBody>(e) == Some(&RigidBody::Dynamic);
        if world.get::<Health>(e).is_none() && world.get::<Breakable>(e).is_none() && !loose { continue; }
        let Some(place) = world.get::<GlobalTransform>(e).map(|t| t.translation()) else { continue };
        // People are struck in the middle, things wherever they are nearest.
        let to = if let Some(walker) = world.get::<Walker>(e) { let h = walker.height; place + Vec3::Y * (from.y - place.y).clamp(h * 0.2, h * 0.9) } else { place };
        let way = to - from;
        let flat = way.with_y(0.0).normalize_or(aim.with_y(0.0));
        let touching = way.with_y(0.0).length() < 0.5;
        if !touching && flat.angle_between(aim.with_y(0.0).normalize_or(aim)).to_degrees() > w.angle * 0.5 + 8.0 { continue; }
        // Nothing solid may be between.
        let point = match cast(world, from, way, way.length() + 0.1, vec![me]) { Some((b, far, _)) if whole(world, b) == e => { if far > w.reach { continue; } from + way.normalize_or_zero() * far } Some((_, far, _)) if far < way.length() - 0.5 => continue, _ => { if way.length() > w.reach + 0.4 { continue; } to } };
        let took = hurt(world, e, w.harm * strong, aim.with_y(0.0).normalize_or(aim) * w.push * strong, Some(me), point);
        if took > 0.0 || world.get::<Health>(e).is_none() { spark(world, point, w.color); hit = true; }
        items::hear(world, &w.hit_sound, Some(point));
    }
    if hit { world.write_message(Noise { at: from, loud: 12.0, by: Some(me) }); if world.get::<Player>(me).is_some() { world.resource_mut::<Director>().shake(0.02 * strong, 0.12); } }
}

/// The small flash where something hits.
fn spark(world: &mut World, at: Vec3, _: [f32; 3]) { effects::play(world, &Effect::hit(), Transform::from_translation(at), None); }

fn shoot(world: &mut World, me: Entity, w: &Weapon, aim: Vec3, seed: u32) {
    let from = eye(world, me);
    let turn = Transform::default().looking_to(aim, Vec3::Y);
    items::hear(world, &w.sound, Some(from));
    world.write_message(Noise { at: from, loud: if w.speed > 60.0 || w.blast > 2.0 { 40.0 } else { 10.0 }, by: Some(me) });
    let round = w.speed < 60.0;
    let (mesh, material) = world.resource_scope(|world, mut looks: Mut<Looks>| {
        let long = if w.blast > 0.0 { None } else if round { Some(Ware::Arrow) } else { None };
        let mesh = match long {
            Some(_) => { let mut b = crate::mesh::Builder::default(); let c = Color::srgb_from_array(w.color); crate::wares::ends(&mut b, &[Vec3::Z * 0.35, Vec3::NEG_Z * 0.3], &[0.008, 0.008], 6, c); crate::wares::ends(&mut b, &[Vec3::NEG_Z * 0.3, Vec3::NEG_Z * 0.38], &[0.02, 0.001], 6, Color::srgb(0.7, 0.72, 0.76)); b.boxed(Transform::from_xyz(0.0, 0.0, 0.3), Vec3::new(0.05, 0.003, 0.1), Color::WHITE); b.boxed(Transform::from_xyz(0.0, 0.0, 0.3), Vec3::new(0.003, 0.05, 0.1), Color::WHITE); b.mesh() }
            None if w.blast > 0.0 => Sphere::new((w.blast * 0.06).clamp(0.06, 0.2)).mesh().ico(3).unwrap(),
            None => Cuboid::new(0.015, 0.015, (w.speed * 0.012).clamp(0.3, 2.0)).into(),
        };
        let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let c = Color::srgb_from_array(w.color).to_linear();
        (mesh, if long.is_some() { items::paint(&mut looks, &mut materials) } else { materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c * 6.0, ..default() }) })
    });
    let velocity = world.get::<Gait>(me).map_or(Vec3::ZERO, |g| g.velocity) * 0.2;
    for i in 0..w.pellets.max(1) {
        let r = |k| crate::sheet::chance(seed, i, k);
        let (a, off) = (r(1) * std::f32::consts::TAU, r(2).sqrt() * w.spread.to_radians());
        let way = (aim + (turn.right() * a.cos() + turn.up() * a.sin()) * off.tan()).normalize_or(aim);
        // It is seen to come from the weapon at the side, and meets its own way soon.
        let shift = turn.right() * 0.12 - turn.up() * 0.12;
        let shot = world.spawn((Shot { speed: way * w.speed.max(1.0) + velocity, weapon: w.clone(), by: Some(me), age: 0.0 }, Transform::from_translation(from).looking_to(way, Vec3::Y), Visibility::Inherited, DespawnOnExit(Mode::Play), Name::new("Shot"))).id();
        let mut look = world.spawn((ChildOf(shot), Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::from_translation(turn.rotation.inverse() * shift + Vec3::NEG_Z * 0.5), Aside));
        if w.blast > 0.0 { look.insert(PointLight { color: Color::srgb_from_array(w.color), intensity: 60_000.0, range: 6.0, ..default() }); }
        look.insert(NotShadowCaster);
    }
    if !round { effects::play(world, &Effect { parts: vec![effects::Piece { after: 0.0, at: Vec3::ZERO, what: effects::Part::Flash { color: Color::srgb(1.0, 0.8, 0.5), lumens: 150_000.0, range: 8.0, seconds: 0.06 } }], ..default() }, Transform::from_translation(from + aim * 0.7), None); }
}
#[derive(Component)]
struct Aside;

fn fly(world: &mut World, dt: f32) {
    let shots: Vec<Entity> = world.query_filtered::<Entity, With<Shot>>().iter(world).collect();
    for e in shots {
        let (from, w, by, speed, age) = { let mut s = world.get_mut::<Shot>(e).unwrap(); s.speed.y -= 9.81 * s.weapon.drop * dt; s.age += dt; let s = world.get::<Shot>(e).unwrap(); (world.get::<Transform>(e).unwrap().translation, s.weapon.clone(), s.by, s.speed, s.age) };
        let step = speed * dt;
        let hit = cast(world, from, step, step.length(), by.into_iter().collect());
        let Some((body, far, normal)) = hit else {
            if age > 6.0 { world.despawn(e); continue; }
            let mut t = world.get_mut::<Transform>(e).unwrap();
            t.translation = from + step;
            if let Ok(d) = Dir3::new(speed) { t.look_to(d, Vec3::Y); }
            let looks: Vec<Entity> = world.get::<Children>(e).map(|c| c.iter().collect()).unwrap_or_default();
            for l in looks { if let Some(mut t) = world.get_mut::<Transform>(l) { let ease = (-dt * 12.0).exp(); t.translation.x *= ease; t.translation.y *= ease; } }
            continue;
        };
        let at = from + step.normalize_or_zero() * far;
        items::hear(world, &w.hit_sound, Some(at));
        if w.blast > 0.0 { world.despawn(e); blast(world, at + normal * 0.1, &w, by); continue; }
        let who = whole(world, body);
        hurt(world, who, w.harm, speed.normalize_or_zero() * w.push, by, at);
        spark(world, at, w.color);
        world.write_message(Noise { at, loud: 8.0, by });
        // Arrows stay in what does not move.
        if w.speed < 60.0 && world.get::<Health>(who).is_none() && world.get::<RigidBody>(body).is_none_or(|b| *b == RigidBody::Static) { world.entity_mut(e).remove::<Shot>().insert((Stuck(20.0), Transform::from_translation(at).looking_to(speed, Vec3::Y))); } else { world.despawn(e); }
    }
}
#[derive(Component)]
struct Stuck(f32);
fn fall_off(mut commands: Commands, mut all: Query<(Entity, &mut Stuck)>, time: Res<Time>) { for (e, mut s) in &mut all { s.0 -= time.delta_secs(); if s.0 < 0.0 { commands.entity(e).try_despawn(); } } }

fn blast(world: &mut World, at: Vec3, w: &Weapon, by: Option<Entity>) {
    let mut look = if w.blast >= 3.0 { Effect::explosion() } else { let mut e = Effect::hit(); e.parts.push(effects::Piece { after: 0.0, at: Vec3::ZERO, what: effects::Part::Ring { color: Color::srgb_from_array(w.color).with_alpha(0.7), size: w.blast * 2.0, seconds: 0.35, upright: false } }); e };
    look.parts.retain(|p| !matches!(p.what, effects::Part::Blast { .. }));
    effects::play(world, &look, Transform::from_translation(at), None);
    let near = world.run_system_cached_with(|In((at, r)): In<(Vec3, f32)>, query: SpatialQuery| query.shape_intersections(&Collider::sphere(r), at, Quat::IDENTITY, &default()), (at, w.blast)).unwrap_or_default();
    let mut seen = HashSet::<Entity>::default();
    for body in near {
        let e = whole(world, body);
        if !seen.insert(e) || world.get::<Health>(e).is_none() && world.get::<Breakable>(e).is_none() && world.get::<RigidBody>(e) != Some(&RigidBody::Dynamic) { continue; }
        let Some(place) = world.get::<GlobalTransform>(e).map(|t| t.translation()) else { continue };
        let to = place + Vec3::Y * world.get::<Walker>(e).map_or(0.0, |w| w.height * 0.5);
        let way = to - at;
        if cast(world, at, way, way.length(), vec![]).is_some_and(|(b, far, _)| whole(world, b) != e && far < way.length() - 0.4) { continue; }
        let share = 1.0 - (way.length() / w.blast).clamp(0.0, 1.0) * 0.6;
        // Whoever stands in their own fire is not spared, only half.
        let own = by == Some(e);
        hurt(world, e, w.harm * share * if own { 0.5 } else { 1.0 }, (way.normalize_or(Vec3::Y) + Vec3::Y * 0.3).normalize() * w.push * share, by, to);
    }
    world.write_message(Noise { at, loud: 45.0, by });
}

// ---------------------------------------------------------------- what is held

/// A weapon or shield that is shown, whose it is, and how.
#[derive(Component)]
struct Held { of: Entity, item: String, first: bool, left: bool }

fn find_hands(mut commands: Commands, all: Query<(Entity, Option<&Grip>), (With<Fighter>, Without<Hands>, Without<crate::doll::Doll>)>, children: Query<&Children>, names: Query<&Name>) {
    for (e, grip) in &all {
        let find = |right: bool| children.iter_descendants(e).find(|c| names.get(*c).is_ok_and(|n| {
            let l = n.to_lowercase();
            if right && let Some(g) = grip.filter(|g| !g.bone.is_empty()) { return n.as_str() == g.bone; }
            let side = if right { l.contains("right") || l.ends_with(".r") || l.ends_with("_r") || l.contains("_r_") || l.ends_with(" r") } else { l.contains("left") || l.ends_with(".l") || l.ends_with("_l") || l.contains("_l_") || l.ends_with(" l") };
            l.contains("hand") && side && !["thumb", "index", "middle", "ring", "pinky", "little", "finger"].iter().any(|f| l.contains(f))
        }));
        if let Some(r) = find(true) { commands.entity(e).try_insert(Hands(r, find(false))); }
    }
}

fn show_held(
    mut commands: Commands, book: Res<Book>, bag: Res<Bag>, fighters: Query<(Entity, &Fighter, Option<&Hands>, Option<&Player>, Option<&Foe>)>, held: Query<(Entity, &Held)>, cameras: Query<Entity, With<EngineCamera>>,
    (mut looks, mut meshes, mut materials): (ResMut<Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    let mut want: Vec<(Entity, String, bool, bool, Entity)> = Vec::new();
    for (e, f, hands, player, foe) in &fighters {
        let first = player.is_some_and(|p| p.view == View::First);
        let shield = if player.is_some() { bag.shield.clone() } else { foe.map_or(String::new(), |f| f.shield.clone()) };
        if first { let Some(c) = cameras.iter().next() else { continue }; if player.is_some_and(|p| p.active && p.held.is_none()) { want.push((e, f.weapon.clone(), true, false, c)); want.push((e, shield, true, true, c)); } }
        else if let Some(h) = hands { want.push((e, f.weapon.clone(), false, false, h.0)); if let Some(l) = h.1 { want.push((e, shield, false, true, l)); } }
    }
    want.retain(|w| book.item(&w.1).is_some());
    for (e, h) in &held {
        match want.iter().position(|w| w.0 == h.of && w.1 == h.item && w.2 == h.first && w.3 == h.left) { Some(i) if !book.is_changed() => { want.remove(i); } _ => commands.entity(e).try_despawn() }
    }
    for (of, item, first, left, on) in want {
        let Some(i) = book.item(&item) else { continue };
        let mut e = commands.spawn((Held { of, item, first, left }, ChildOf(on), Transform::default(), Visibility::Inherited));
        if i.model.is_empty() { e.insert((Mesh3d(items::shape(&mut looks, &mut meshes, i.shape, i.color)), MeshMaterial3d(items::paint(&mut looks, &mut materials)))); } else { e.insert((Placed { model: i.model.clone() }, Unsaved)); }
        if first { e.insert(NotShadowCaster); }
    }
}

/// How far a blow has got, as three steps: drawn back, struck, and back at rest. Each from 0 to 1.
pub(crate) fn stages(f: &Fighter, w: &Weapon) -> (f32, f32, f32) {
    let Some((age, _)) = f.swing else { return (0.0, 0.0, 1.0) };
    let smooth = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let (a, b) = (w.delay.max(0.06) * 0.6, w.delay.max(0.06) * 1.25);
    (smooth(age / a), smooth((age - a) / (b - a)), smooth((age - b) / (w.every - b).clamp(0.12, 0.5)))
}

fn pose_held(mut held: Query<(&Held, &ChildOf, &mut Transform)>, fighters: Query<(&Fighter, Option<&Gait>, Option<&Grip>)>, book: Res<Book>, scales: Query<&GlobalTransform>) {
    for (h, on, mut t) in &mut held {
        let Ok((f, gait, grip)) = fighters.get(h.of) else { continue };
        let Some(item) = book.item(&h.item) else { continue };
        let aims = item.shape.aims();
        if !h.first {
            // A hand that hangs down holds a blade ahead, and a shield to the outside.
            let turn = if h.left { Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) } else { Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) };
            let (at, extra) = grip.filter(|_| !h.left).map_or((Vec3::ZERO, Quat::IDENTITY), |g| { let r = g.turn * (std::f32::consts::PI / 180.0); (g.at, Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z)) });
            // Bones of some models are a hundred times as small as what is seen.
            let scale = scales.get(on.parent()).ok().map_or(1.0, |g| g.compute_transform().scale.x.abs().max(1e-4));
            t.set_if_neq(Transform { translation: at / scale, rotation: extra * turn, scale: Vec3::splat(1.0 / scale) });
            continue;
        }
        let bob = gait.map_or(Vec3::ZERO, |g| { let s = (g.velocity.with_y(0.0).length() / 4.0).min(1.0); let p = g.walked * 4.2; Vec3::new((p * 0.5).sin() * 0.012, p.sin().abs() * -0.014, 0.0) * s });
        let half = std::f32::consts::PI;
        if h.left {
            let up = if f.guard { 1.0 } else { 0.0 };
            t.set_if_neq(Transform::from_translation(Vec3::new(-0.34 + 0.14 * up, -0.42 + 0.2 * up, -0.62) + bob).with_rotation(Quat::from_rotation_y(half - 0.35 + 0.3 * up)));
            continue;
        }
        if aims {
            let kick = (-f.kick * 11.0).exp();
            let load = if f.reloading > 0.0 { 1.0 } else { 0.0 };
            t.set_if_neq(Transform::from_translation(Vec3::new(0.2, -0.2 - 0.12 * load, -0.42 + 0.07 * kick) + bob).with_rotation(Quat::from_rotation_x(0.12 * kick - 0.7 * load) * Quat::from_rotation_y(half)));
            continue;
        }
        let (back, cut, rest) = stages(f, &f.with(&book));
        let side = if f.blow % 2 == 0 { 1.0 } else { -1.0 };
        let quat = |x: f32, y: f32, z: f32| Quat::from_euler(EulerRot::YXZ, y, x, z);
        let (p0, r0) = if f.guard { (Vec3::new(0.1, -0.24, -0.5), quat(-0.15, 0.2, 0.9)) } else { (Vec3::new(0.3, -0.34, -0.56), quat(-0.45, 0.15, 0.12)) };
        let stab = matches!(item.shape, Ware::Spear) || item.weapon.angle < 45.0;
        let (p1, r1, p2, r2) = if stab { (Vec3::new(0.26, -0.24, -0.25), quat(-1.35, 0.0, 0.0), Vec3::new(0.12, -0.16, -1.0), quat(-1.5, 0.05, 0.0)) }
            else if f.blow % 3 == 2 { (Vec3::new(0.12, 0.05, -0.45), quat(0.5, 0.0, 0.0), Vec3::new(0.05, -0.4, -0.7), quat(-1.9, 0.0, 0.0)) }
            else { (Vec3::new(0.38 * side, -0.1, -0.48), quat(-0.3, -0.3 * side, -0.9 * side), Vec3::new(-0.34 * side, -0.32, -0.6), quat(-1.2, 0.9 * side, 1.3 * side)) };
        let (p, r) = (p0.lerp(p1, back).lerp(p2, cut).lerp(p0, if f.swing.is_some() { rest } else { 0.0 }), r0.slerp(r1, back).slerp(r2, cut).slerp(r0, if f.swing.is_some() { rest } else { 0.0 }));
        // The edge looks ahead.
        t.set_if_neq(Transform::from_translation(p + bob).with_rotation(r * Quat::from_rotation_y(half)));
    }
}

// ---------------------------------------------------------------- on the screen

/// How red the picture is just now.
#[derive(Resource, Default)]
pub struct Pain(pub f32);
#[derive(Component)]
struct Pop { at: Vec3, age: f32 }
#[derive(Component)]
enum Show { Cross, Lock, Ammo, Pain, /** The health of the player. */ Life, Bar(Entity) }

fn pops(mut commands: Commands, mut all: Query<(Entity, &mut Pop, &mut Node, &mut TextColor, &mut Visibility)>, cameras: Query<(&Camera, &GlobalTransform), With<EngineCamera>>, time: Res<Time>) {
    let Ok((camera, view)) = cameras.single() else { return };
    for (e, mut p, mut n, mut c, mut seen) in &mut all {
        p.age += time.delta_secs();
        if p.age > 0.9 { commands.entity(e).try_despawn(); continue; }
        let at = p.at + Vec3::Y * (1.0 - (1.0 - p.age / 0.9).powi(2)) * 0.6;
        match camera.world_to_viewport(view, at) { Ok(at) => { (n.left, n.top) = (px(at.x - 12.0), px(at.y - 14.0)); c.0.set_alpha(((0.9 - p.age) * 3.0).min(1.0)); seen.set_if_neq(Visibility::Inherited); } Err(_) => { seen.set_if_neq(Visibility::Hidden); } }
    }
}

fn hud(
    mut commands: Commands, mut all: Query<(Entity, &Show, &mut Node, &mut Visibility, Option<&mut Text>, Option<&mut BackgroundColor>, Option<&Children>)>, mut fills: Query<&mut Node, Without<Show>>, cameras: Query<(&Camera, &GlobalTransform), With<EngineCamera>>,
    players: Query<(&Player, &Fighter, &Health)>, hurt: Query<(Entity, &Health, &GlobalTransform, &Struck, Option<&Walker>, Option<&Foe>), Without<Player>>, (bag, book, mut pain, time): (Res<Bag>, Res<Book>, ResMut<Pain>, Res<Time>), (menu, screens): (Option<Res<Menu>>, Res<crate::screen::Screens>),
) {
    let (Ok((camera, view)), Some((p, f, life))) = (cameras.single(), players.iter().next()) else { return };
    pain.0 = (pain.0 - time.delta_secs() * 0.9).max(0.0);
    let shown = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    let middle = |e: Entity| hurt.get(e).ok();
    let w = weapon(&book, &f.weapon);
    let free = p.active && !menu.is_some_and(|m| m.open);
    if all.is_empty() {
        let at = |n: Node| Node { position_type: PositionType::Absolute, ..n };
        commands.spawn((Show::Cross, DespawnOnExit(Mode::Play), Visibility::Hidden, at(Node { left: percent(50), top: percent(50), width: px(5), height: px(5), margin: UiRect { left: px(-2.5), top: px(-2.5), ..default() }, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, ..default() }), BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)), BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.5))));
        commands.spawn((Show::Lock, DespawnOnExit(Mode::Play), Visibility::Hidden, at(Node { width: px(18), height: px(18), border: UiRect::all(px(2)), border_radius: BorderRadius::MAX, ..default() }), BorderColor::all(Color::srgb(1.0, 0.45, 0.3))));
        commands.spawn((Show::Ammo, DespawnOnExit(Mode::Play), Visibility::Hidden, at(Node { right: px(28), bottom: px(24), ..default() }), Text::default(), TextFont { font_size: FontSize::Px(26.0), ..default() }, TextShadow::default()));
        commands.spawn((Show::Pain, DespawnOnExit(Mode::Play), Visibility::Hidden, GlobalZIndex(-1), at(Node { left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() }), BackgroundColor(Color::srgba(0.7, 0.02, 0.0, 0.0))));
        commands.spawn((Show::Life, DespawnOnExit(Mode::Play), Visibility::Hidden, at(Node { left: px(28), bottom: px(26), width: px(220), height: px(14), padding: UiRect::all(px(2)), border_radius: BorderRadius::all(px(4)), ..default() }), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            children![(Node { width: percent(100), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::srgb(0.75, 0.16, 0.13)))]));
        return;
    }
    // A display made in the editor that shows the health takes its place.
    let own = screens.open.iter().any(|o| o.screen.all().iter().any(|(p, _)| p.value == "health" || p.text.contains("{health}")));
    let mut have = HashSet::<Entity>::default();
    for (e, show, mut n, mut seen, text, back, children) in &mut all {
        match show {
            Show::Cross => { seen.set_if_neq(shown(free && w.shot && !f.weapon.is_empty() && p.lock.is_none())); }
            Show::Lock => {
                let at = p.lock.and_then(|e| hurt.get(e).ok().map(|h| h.2.translation() + Vec3::Y * h.4.map_or(0.5, |w| w.height * 0.6)).or(p.lock_at)).and_then(|at| camera.world_to_viewport(view, at).ok());
                if let Some(at) = at { (n.left, n.top) = (px(at.x - 9.0), px(at.y - 9.0)); }
                seen.set_if_neq(shown(at.is_some()));
            }
            Show::Ammo => {
                let line = if w.ammo.is_empty() && w.magazine == 0 { String::new() } else if f.reloading > 0.0 { "Loading".into() } else if w.magazine == 0 { format!("{}", bag.count(&w.ammo)) } else if w.ammo.is_empty() { format!("{} / {}", f.loaded, w.magazine) } else { format!("{} / {}", f.loaded, bag.count(&w.ammo)) };
                seen.set_if_neq(shown(free && !f.weapon.is_empty() && !line.is_empty()));
                if let Some(mut t) = text && t.0 != line { t.0 = line; }
            }
            Show::Pain => { seen.set_if_neq(shown(pain.0 > 0.0)); if let Some(mut b) = back { b.0.set_alpha(pain.0 * 0.45); } }
            Show::Life => {
                seen.set_if_neq(shown(free && !own && !f.weapon.is_empty()));
                if let Some(c) = children && let Ok(mut fill) = fills.get_mut(c[0]) { let w = percent((life.points / life.most.max(1.0)).clamp(0.0, 1.0) * 100.0); if fill.width != w { fill.width = w; } }
            }
            Show::Bar(of) => {
                let Some((_, h, t, s, walker, foe)) = middle(*of).filter(|h| h.1.points > 0.0 && (h.3.ago < 5.0 || p.lock == Some(*of))) else { commands.entity(e).try_despawn(); continue };
                have.insert(*of);
                let _ = (s, foe);
                let at = t.translation() + Vec3::Y * (walker.map_or(1.0, |w| w.height) + 0.3);
                match camera.world_to_viewport(view, at) { Ok(at) if view.translation().distance(t.translation()) < 40.0 => { (n.left, n.top) = (px(at.x - 35.0), px(at.y - 4.0)); seen.set_if_neq(Visibility::Inherited); } _ => { seen.set_if_neq(Visibility::Hidden); } }
                if let Some(c) = children && let Ok(mut fill) = fills.get_mut(c[0]) { let w = percent((h.points / h.most.max(1.0)).clamp(0.0, 1.0) * 100.0); if fill.width != w { fill.width = w; } }
            }
        }
    }
    for (e, h, _, s, ..) in &hurt { if s.ago < 5.0 && h.points > 0.0 && !have.contains(&e) {
        commands.spawn((Show::Bar(e), DespawnOnExit(Mode::Play), Visibility::Hidden, Node { position_type: PositionType::Absolute, width: px(70), height: px(7), padding: UiRect::all(px(1)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)), children![(Node { height: percent(100), ..default() }, BackgroundColor(Color::srgb(0.85, 0.2, 0.15)))]));
    } }
}
fn age(mut all: Query<&mut Struck>, time: Res<Time>) { for mut s in &mut all { s.ago += time.delta_secs(); } }

fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Fighter>, With<Struck>)>>, held: Query<Entity, With<Held>>, mut pain: ResMut<Pain>) {
    for e in &all { commands.entity(e).try_remove::<(Fighter, Struck)>(); }
    for e in &held { commands.entity(e).try_despawn(); }
    pain.0 = 0.0;
}

pub(crate) struct CombatPlugin;
impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Grip>().init_resource::<Pain>()
            .add_systems(Update, (
                player_fights.in_set(KitSystems::Think).after(crate::player::steer),
                (age, find_hands, fight, show_held, pose_held).chain().after(crate::player::camera).before(KitSystems::React).run_if(in_state(Mode::Play)),
                (pops, hud, fall_off).in_set(KitSystems::React),
            ))
            .add_systems(OnExit(Mode::Play), reset);
    }
}
