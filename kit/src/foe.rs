//! Enemies, and friends who fight along. They walk their patrol, hear and see, search where they last saw someone, call
//! each other, strike, guard, keep their distance with a bow, and run away when it goes badly.
use crate::{KitSystems, combat::{Fighter, Struck, weapon}, items::{Book, Carries, spill}, logic::{Died, Health}, npc::{Npc, Route}, player::Player, save::Vars, sheet::chance, walker::{Gait, Walker}};
use avian3d::prelude::*;
use bevy::prelude::*;
use stillwood::prelude::*;

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Walker, Npc, Health)]
pub struct Foe {
    /// Fights for the player.
    pub friend: bool,
    /// The item it fights with. Empty are bare hands.
    pub weapon: String,
    pub shield: String,
    /// Its blows count so many times.
    pub strength: f32,
    /// Percent of each blow that it does not feel.
    pub armor: f32,
    /// Metres, and degrees from side to side.
    pub sight: f32,
    pub angle: f32,
    /// How well it hears: 1 is usual, 0 is deaf.
    pub hearing: f32,
    /// Seconds between its attacks, about.
    pub pause: f32,
    /// How often it holds its guard up in time, in percent.
    pub guard: f32,
    /// Runs away below this share of its health, in percent.
    pub flee: f32,
    /// Others within so many metres come along.
    pub call: f32,
    /// Seconds it looks around before it gives up.
    pub search: f32,
    /// Never leaves its place by more than so many metres. 0 follows anywhere.
    pub leash: f32,
    /// The clip a model plays when it falls. Figures and ragdolls fall by themselves.
    pub fall: String,
    /// Sent when it notices someone.
    pub alarm: String,
}
impl Default for Foe {
    fn default() -> Self { Self { friend: false, weapon: String::new(), shield: String::new(), strength: 1.0, armor: 0.0, sight: 16.0, angle: 120.0, hearing: 1.0, pause: 1.2, guard: 20.0, flee: 0.0, call: 12.0, search: 8.0, leash: 0.0, fall: String::new(), alarm: String::new() } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood { /** On patrol, or standing about. */ #[default] Calm, /** Heard something and goes to look. */ Wary, Fights, /** Lost sight of someone. */ Searches, Flees, Returns }

/// What a foe is about just now.
#[derive(Component, Clone, Debug, Default)]
pub struct Mind {
    pub mood: Mood,
    pub target: Option<Entity>,
    /// How sure it is that someone is there, from 0 to 1.
    pub sure: f32,
    /// Where it last saw or heard someone.
    pub place: Vec3,
    pub home: Vec3,
    /// Seconds in this mood, and since it last saw its target.
    pub since: f32,
    pub unseen: f32,
    wait: f32,
    side: f32,
    turns: u32,
    /// Seconds until it strikes or fires again.
    fire: f32,
}

/// Something that can be heard.
#[derive(Message, Clone, Debug)]
pub struct Noise { pub at: Vec3, /** Metres it carries. */ pub loud: f32, pub by: Option<Entity> }

/// Whether two are on the same side. Those who are neither foe nor player belong to nobody.
pub fn friends(world: &World, a: Entity, b: Entity) -> bool {
    let side = |e: Entity| if world.get::<Player>(e).is_some() { Some(true) } else { world.get::<Foe>(e).map(|f| f.friend) };
    a == b || side(a).is_some() && side(a) == side(b)
}

/// Let someone know where this one is, or forget everyone.
pub fn alert(world: &mut World, e: Entity, target: Option<Entity>) {
    let place = target.and_then(|t| world.get::<Transform>(t)).map(|t| t.translation);
    let Some(mut m) = world.get_mut::<Mind>(e) else { return };
    match place { Some(p) => { (m.target, m.place, m.sure, m.unseen) = (target, p, 1.0, 0.0); set(&mut m, Mood::Fights); } None => { (m.target, m.sure) = (None, 0.0); set(&mut m, Mood::Returns); } }
}

fn begin(mut commands: Commands, book: Res<Book>, new: Query<(Entity, &Foe, &Transform), Without<Mind>>) {
    for (e, f, t) in &new {
        let shield = book.item(&f.shield).map_or(0.0, |i| i.guard);
        commands.entity(e).try_insert((Mind { home: t.translation, side: if e.index_u32() % 2 == 0 { 1.0 } else { -1.0 }, wait: chance(e.index_u32(), 1, 1), ..default() }, Fighter { weapon: f.weapon.clone(), armor: f.armor, shield, loaded: weapon(&book, &f.weapon).magazine, strength: f.strength, slow: 2.0, ..default() }));
    }
}

/// Steps can be heard as well.
fn steps(players: Query<(Entity, &Transform, &Gait), With<Player>>, mut noise: MessageWriter<Noise>, mut far: Local<f32>) {
    for (e, t, g) in &players {
        if let Some(hard) = g.landed && hard > 4.0 { noise.write(Noise { at: t.translation, loud: hard * 1.5, by: Some(e) }); }
        if (g.walked - *far).abs() < 1.2 { continue; }
        *far = g.walked;
        let loud = if g.crouched { 0.0 } else { g.velocity.with_y(0.0).length() * 2.0 };
        if loud > 0.5 { noise.write(Noise { at: t.translation, loud, by: Some(e) }); }
    }
}

struct Seen { e: Entity, friend: bool, at: Vec3, tall: f32 }

fn think(
    mut foes: Query<(Entity, &Foe, &Npc, &mut Mind, &mut Fighter, &mut Route, &mut Transform, &Walker, &Health, Option<&Struck>, &Gait), Without<Player>>,
    players: Query<(Entity, &Transform, &Walker, &Health, &Gait), With<Player>>, query: SpatialQuery, time: Res<Time>, book: Res<Book>, mut noises: MessageReader<Noise>, mut signals: MessageWriter<crate::logic::Signal>,
) {
    let dt = time.delta_secs();
    let mut all: Vec<Seen> = players.iter().filter(|p| p.3.points > 0.0).map(|(e, t, w, _, g)| Seen { e, friend: true, at: t.translation, tall: w.height_now(g) }).collect();
    all.extend(foes.iter().filter(|f| f.8.points > 0.0).map(|(e, f, _, _, _, _, t, w, ..)| Seen { e, friend: f.friend, at: t.translation, tall: w.height }));
    let heard: Vec<Noise> = noises.read().cloned().collect();
    // Only two at a time strike the same one; the others wait around.
    let mut near: Vec<(Entity, Entity, f32)> = foes.iter().filter(|f| f.3.mood == Mood::Fights).filter_map(|(e, _, _, m, _, _, t, ..)| { let to = m.target?; Some((e, to, all.iter().find(|s| s.e == to)?.at.distance(t.translation))) }).collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut calls: Vec<(Vec3, f32, bool, Entity, Vec3)> = Vec::new();
    for (me, foe, npc, mut m, mut f, mut route, mut place, walker, health, struck, gait) in &mut foes {
        if health.points <= 0.0 { continue; }
        let here = place.translation;
        let eye = here + Vec3::Y * walker.height_now(gait) * 0.9;
        let ahead = place.rotation * Vec3::Z;
        m.since += dt;
        m.wait -= dt;
        m.fire -= dt;
        f.attack = false;
        let w = f.with(&book);
        let sees = |s: &Seen| {
            let to = s.at + Vec3::Y * s.tall * 0.8 - eye;
            let far = to.length();
            let angle = ahead.with_y(0.0).angle_between(to.with_y(0.0)).to_degrees();
            // Whoever crouches is seen later, and who comes up close from any side.
            let sight = foe.sight * if s.tall < 1.3 { 0.6 } else { 1.0 };
            if far > sight || angle > foe.angle * 0.5 && far > 1.6 { return None; }
            let way = Dir3::new(to).ok()?;
            let hidden = query.cast_ray(eye, way, far, true, &SpatialQueryFilter::from_excluded_entities([me])).is_some_and(|h| h.entity != s.e && h.distance < far - 0.5 && !all.iter().any(|o| o.e == h.entity));
            (!hidden).then_some(far)
        };
        // Who is there.
        let mut found: Option<(&Seen, f32)> = None;
        for s in all.iter().filter(|s| s.e != me && s.friend != foe.friend) {
            let Some(far) = sees(s) else { continue };
            // It does not change its mind for a little.
            let worth = far - if m.target == Some(s.e) { 3.0 } else { 0.0 };
            if found.is_none_or(|f| worth < f.1) { found = Some((s, worth)); }
        }
        let fighting = matches!(m.mood, Mood::Fights | Mood::Flees);
        if let Some((s, far)) = found {
            m.place = s.at;
            m.unseen = 0.0;
            m.sure = if fighting || m.mood == Mood::Searches { 1.0 } else { (m.sure + dt * (0.8 + 3.5 * (1.0 - far / foe.sight).max(0.0))).min(1.0) };
            if m.sure >= 1.0 { m.target = Some(s.e); if !fighting { alarm(&mut m, foe, me, here, s, &mut calls, &mut signals); } }
        } else { m.unseen += dt; if m.mood == Mood::Calm { m.sure = (m.sure - dt * 0.3).max(0.0); } }
        if let Some(s) = struck.filter(|s| s.ago <= dt * 1.5) && let Some(by) = s.by.and_then(|b| all.iter().find(|a| a.e == b && a.friend != foe.friend)) {
            (m.place, m.unseen) = (by.at, 0.0);
            if !fighting { m.target = Some(by.e); m.sure = 1.0; alarm(&mut m, foe, me, here, by, &mut calls, &mut signals); }
        }
        for n in heard.iter().filter(|n| !fighting && n.at.distance(here) < n.loud * foe.hearing) {
            if n.by == Some(me) || n.by.and_then(|b| all.iter().find(|a| a.e == b)).is_some_and(|a| a.friend == foe.friend) { continue; }
            m.place = n.at;
            if m.mood != Mood::Searches { set(&mut m, Mood::Wary); } else { m.since = 0.0; }
        }
        if fighting && m.target.is_none_or(|t| !all.iter().any(|a| a.e == t)) { m.target = None; set(&mut m, if npc.patrol.is_empty() { Mood::Returns } else { Mood::Calm }); }
        if m.mood == Mood::Fights && m.unseen > 2.5 { set(&mut m, Mood::Searches); }
        if m.mood == Mood::Fights && foe.flee > 0.0 && health.points < health.most * foe.flee / 100.0 { set(&mut m, Mood::Flees); }
        if foe.leash > 0.0 && m.home.distance(here) > foe.leash && m.mood != Mood::Calm { m.sure = 0.0; set(&mut m, Mood::Returns); }

        f.guard = false;
        let mut face = None;
        if f.stun > 0.0 { route.goal = None; continue; }
        match m.mood {
            // The patrol of the `Npc` goes on.
            Mood::Calm => {}
            Mood::Wary => {
                // First a look, then a walk.
                if m.since < 0.8 { route.goal = None; face = Some(m.place); } else { (route.goal, route.run) = (Some(m.place), false); }
                if m.since > 0.8 && m.place.with_y(0.0).distance(here.with_y(0.0)) < 1.2 || m.since > 14.0 { set(&mut m, Mood::Searches); }
            }
            Mood::Searches => {
                if m.wait <= 0.0 {
                    m.turns += 1;
                    m.wait = 1.6 + chance(me.index_u32(), m.turns, 4) * 1.4;
                    let a = chance(me.index_u32(), m.turns, 5) * std::f32::consts::TAU;
                    let look = m.place + Vec3::new(a.cos(), 0.0, a.sin()) * if m.turns % 2 == 0 { 0.5 } else { 3.5 };
                    (route.goal, route.run) = (Some(look), m.since < 3.0);
                }
                if m.since > foe.search { m.sure = 0.0; set(&mut m, if npc.patrol.is_empty() { Mood::Returns } else { Mood::Calm }); }
            }
            Mood::Returns => {
                (route.goal, route.run) = (Some(m.home), false);
                if m.home.with_y(0.0).distance(here.with_y(0.0)) < 1.0 || m.since > 40.0 { route.goal = None; set(&mut m, Mood::Calm); }
            }
            Mood::Flees => {
                let away = (here - m.place).with_y(0.0).normalize_or(-ahead);
                if m.wait <= 0.0 { m.wait = 0.7; m.turns += 1; let bend = (chance(me.index_u32(), m.turns, 6) - 0.5) * 1.6; (route.goal, route.run) = (Some(here + Quat::from_rotation_y(bend) * away * 7.0), true); }
                if m.unseen > 7.0 { m.sure = 0.0; set(&mut m, Mood::Returns); }
            }
            Mood::Fights => {
                let Some(t) = all.iter().find(|a| Some(a.e) == m.target) else { continue };
                let to = t.at - here;
                let far = to.with_y(0.0).length();
                let seen = m.unseen < 0.3;
                let rank = near.iter().filter(|n| n.1 == t.e).position(|n| n.0 == me).unwrap_or(9);
                f.aim = (t.at + Vec3::Y * t.tall * 0.62 - (here + Vec3::Y * walker.height * 0.85)).normalize_or(ahead);
                route.run = true;
                if w.shot {
                    let (close, wide) = (4.5, (foe.sight * 0.65).clamp(6.0, 22.0));
                    f.aim = (f.aim + Vec3::Y * w.drop * 4.9 * far / w.speed.max(1.0).powi(2)).normalize_or(ahead);
                    if !seen || far > wide { route.goal = Some(m.place); } else if far < close { route.goal = Some(here - to.with_y(0.0).normalize_or(ahead) * 4.0); } else {
                        // A step aside now and then makes it harder to hit.
                        if m.wait <= 0.0 { m.wait = 1.4 + chance(me.index_u32(), m.turns, 8) * 1.6; m.turns += 1; if chance(me.index_u32(), m.turns, 9) < 0.5 { m.side = -m.side; } route.goal = Some(here + to.with_y(0.0).normalize_or(ahead).cross(Vec3::Y) * m.side * 2.0); route.run = false; }
                    }
                    if seen { face = Some(t.at); }
                    // A burst, and then a while of nothing.
                    let burst = !w.auto || (m.since * 0.8 / foe.pause.max(0.3)).fract() < 0.45;
                    if seen && f.next <= 0.0 && burst && m.fire <= 0.0 && far < foe.sight && aims_at(ahead, to) { f.attack = true; if !w.auto { m.fire = foe.pause * (0.7 + 0.6 * chance(me.index_u32(), m.turns, 12)); } }
                } else {
                    let reach = (w.reach * 0.75).max(walker.radius + 0.6);
                    let turn = rank < 2;
                    if !seen { route.goal = Some(m.place); } else if !turn && far < w.reach + 2.2 {
                        face = Some(t.at);
                        route.run = false;
                        if m.wait <= 0.0 { m.wait = 1.0 + chance(me.index_u32(), m.turns, 8); m.turns += 1; let out = -to.with_y(0.0).normalize_or(ahead); route.goal = Some(t.at + Quat::from_rotation_y(0.7 * m.side) * out * (w.reach + 1.8)); }
                    } else if far > reach { route.goal = Some(t.at); } else { route.goal = None; face = Some(t.at); }
                    if seen && turn && far < w.reach * 0.95 && f.swing.is_none() && m.fire <= 0.0 && aims_at(ahead, to) { f.attack = true; m.turns += 1; m.fire = foe.pause * (0.6 + 0.8 * chance(me.index_u32(), m.turns, 11)); }
                    // Up with the guard while it waits, if it is one of those who do.
                    else if far < w.reach + 1.0 && f.swing.is_none() && chance(me.index_u32(), (m.since * 0.9) as u32, 13) * 100.0 < foe.guard { f.guard = true; }
                }
            }
        }
        if let Some(at) = face && let Some(way) = Dir3::new((at - here).with_y(0.0)).ok() {
            let turn = Quat::from_rotation_y(way.x.atan2(way.z));
            place.rotation = place.rotation.slerp(turn, 1.0 - (-9.0 * dt).exp());
        }
    }
    // Those who were called know where, and come.
    for (from, far, friend, target, at) in calls {
        for (_, foe, _, mut m, _, _, t, _, h, ..) in &mut foes {
            if foe.friend != friend || h.points <= 0.0 || matches!(m.mood, Mood::Fights | Mood::Flees) || t.translation.distance(from) > far { continue; }
            (m.target, m.place, m.sure, m.unseen) = (Some(target), at, 1.0, 0.0);
            set(&mut m, Mood::Fights);
        }
    }
}
fn aims_at(ahead: Vec3, to: Vec3) -> bool { ahead.with_y(0.0).angle_between(to.with_y(0.0)) < 0.3 }
fn set(m: &mut Mind, mood: Mood) { if m.mood != mood { (m.mood, m.since, m.wait) = (mood, 0.0, 0.0); } }
fn alarm(m: &mut Mind, foe: &Foe, me: Entity, here: Vec3, s: &Seen, calls: &mut Vec<(Vec3, f32, bool, Entity, Vec3)>, signals: &mut MessageWriter<crate::logic::Signal>) {
    set(m, Mood::Fights);
    // A moment to take it in.
    m.fire = 0.5;
    if foe.call > 0.0 { calls.push((here, foe.call, foe.friend, s.e, s.at)); }
    if !foe.alarm.is_empty() { signals.write(crate::logic::Signal { name: foe.alarm.clone(), from: Some(me), by: Some(s.e) }); }
}

/// "Wolf 3" is a wolf.
pub fn kind(name: &str) -> &str { name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end() }

fn fall(world: &mut World, mut died: Local<bevy::ecs::message::MessageCursor<Died>>) {
    let died: Vec<Entity> = died.read(world.resource::<Messages<Died>>()).map(|d| d.who).collect();
    for e in died {
        if world.get_entity(e).is_err() || world.get::<Player>(e).is_some() { continue; }
        let foe = world.get::<Foe>(e).cloned();
        let by = world.get::<Struck>(e).and_then(|s| s.by);
        let at = world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.translation);
        if let Some(foe) = &foe && !foe.friend && by.is_none_or(|b| world.get::<Player>(b).is_some() || world.get::<Foe>(b).is_some_and(|f| f.friend)) {
            let name = world.get::<Name>(e).map(|n| kind(n).to_string()).unwrap_or_default();
            let mut v = world.resource_mut::<Vars>();
            for n in ["killed".to_string(), format!("killed:{name}")] { let c = v.number(&n) + 1.0; v.set(&n, c); }
        }
        if let Some(c) = world.get::<Carries>(e).cloned() { spill(world, &c.items, at, e.index_u32() ^ (at.x * 100.0) as u32); }
        let clip = foe.map(|f| f.fall).unwrap_or_default();
        if world.get::<crate::doll::Doll>(e).is_none() && clip.is_empty() { if world.get::<crate::limbs::Ragdoll>(e).is_none() { world.despawn(e); } else { world.entity_mut(e).remove::<(Foe, Npc, Mind, Route, Fighter, crate::logic::Usable)>(); } continue; }
        if !clip.is_empty() { crate::states::act(world, e, &clip, false); }
        let away = by.and_then(|b| world.get::<Transform>(b)).map_or(Vec3::Z, |t| (at - t.translation).with_y(0.0).normalize_or(Vec3::Z));
        crate::physics::strip(&mut world.commands(), e);
        world.flush();
        // It no longer belongs to the level, which has to be as before when the game stops.
        world.entity_mut(e).remove::<(Foe, Npc, Mind, Route, Walker, Gait, crate::walker::Steer, Health, Fighter, Struck, crate::logic::Usable, crate::talk::Talk)>().insert((Fallen { age: 0.0, away }, Unsaved, DespawnOnExit(Mode::Play)));
    }
}
/// Lies there for a while, then sinks into the ground.
#[derive(Component)]
pub struct Fallen { pub age: f32, pub away: Vec3 }
fn rot(mut commands: Commands, mut all: Query<(Entity, &mut Fallen, &mut Transform)>, time: Res<Time>) {
    for (e, mut f, mut t) in &mut all {
        f.age += time.delta_secs();
        if f.age > 8.0 { t.translation.y -= time.delta_secs() * 0.25; }
        if f.age > 10.0 { commands.entity(e).try_despawn(); }
    }
}
fn strength(mut all: Query<(&Foe, &mut Fighter), Changed<Foe>>) { for (foe, mut f) in &mut all { (f.armor, f.weapon, f.strength) = (foe.armor, foe.weapon.clone(), foe.strength); } }

fn reset(mut commands: Commands, all: Query<Entity, With<Mind>>) { for e in &all { commands.entity(e).try_remove::<Mind>(); } }

pub(crate) struct FoePlugin;
impl Plugin for FoePlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Foe>().add_message::<Noise>()
            .add_systems(Update, ((begin, strength).in_set(KitSystems::Prepare), (steps, think).chain().in_set(KitSystems::Think).after(crate::npc::think).before(crate::npc::go), (fall.after(crate::logic::die), rot).in_set(KitSystems::React)))
            .add_systems(OnExit(Mode::Play), reset);
    }
}
