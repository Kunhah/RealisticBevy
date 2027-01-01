//! Faces: feelings, blinking, and lips that move with the words. Built figures (`Doll`) have one by themselves. For models
//! that can move their faces (glTF files with morph targets, named as phones and VRM name them), add a `Face`.
use crate::{combat::Fighter, doll::{Kind, Speaking, Visage}, foe::{Fallen, Mind, Mood}, items::{Looks, paint}, mesh::Builder};
use bevy::{app::AnimationSystems, mesh::morph::MorphWeights, prelude::*};
use std::f32::consts::PI;
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum Feeling { #[default] Calm, Happy, Sad, Angry, Afraid, Surprised, Hurt, Asleep }
/// As they are called in talks and scripts, in the same order.
pub const FEELINGS: [&str; 8] = ["calm", "happy", "sad", "angry", "afraid", "surprised", "hurt", "asleep"];
impl Feeling {
    pub const ALL: [Self; 8] = [Self::Calm, Self::Happy, Self::Sad, Self::Angry, Self::Afraid, Self::Surprised, Self::Hurt, Self::Asleep];
    pub fn named(name: &str) -> Option<Self> { FEELINGS.iter().position(|f| *f == name).map(|i| Self::ALL[i]) }
    fn features(self) -> Features {
        let f = |smile, brow, tilt, eyes, jaw, wide| Features { smile, brow, tilt, eyes, jaw, wide };
        match self {
            Self::Calm => f(0.0, 0.0, 0.0, 1.0, 0.0, 1.0), Self::Happy => f(1.0, 0.35, 0.0, 0.8, 0.12, 1.25), Self::Sad => f(-0.8, 0.2, -1.0, 0.75, 0.0, 0.85),
            Self::Angry => f(-0.6, -0.8, 1.0, 0.8, 0.0, 1.0), Self::Afraid => f(-0.5, 0.9, -0.7, 1.35, 0.3, 1.1), Self::Surprised => f(0.1, 1.0, 0.0, 1.4, 0.65, 0.65),
            Self::Hurt => f(-0.7, -0.4, -0.5, 0.25, 0.35, 1.2), Self::Asleep => f(0.0, 0.0, 0.0, 0.0, 0.05, 0.9),
        }
    }
}

/// How someone feels, for all to see.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Face {
    pub feeling: Feeling,
    /// From 0 to 1.
    pub strength: f32,
    pub blinks: bool,
}
impl Default for Face { fn default() -> Self { Self { feeling: Feeling::Calm, strength: 1.0, blinks: true } } }

/// A feeling for so many seconds, over the one of the `Face`. Talks and scripts give it.
#[derive(Component, Clone, Copy, Debug)]
pub struct Shows { pub feeling: Feeling, pub left: f32 }

/// Where everything in a face is. `smile` is below 0 with the corners down, `tilt` above 0 for angry brows, `eyes` and
/// `wide` are 1 at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Features { smile: f32, brow: f32, tilt: f32, eyes: f32, jaw: f32, wide: f32 }
impl Features {
    fn mix(self, to: Self, by: f32) -> Self { let m = |a: f32, b: f32| a + (b - a) * by; Self { smile: m(self.smile, to.smile), brow: m(self.brow, to.brow), tilt: m(self.tilt, to.tilt), eyes: m(self.eyes, to.eyes), jaw: m(self.jaw, to.jaw), wide: m(self.wide, to.wide) } }
}
/// What a face does just now.
#[derive(Component)]
struct Live { now: Features, feeling: Feeling, strength: f32, blink: f32, next: f32, clock: f32 }

/// How open the mouth is while someone speaks: syllables, not all alike.
fn syllable(t: f32) -> f32 { (((t * 17.0).sin() * 0.5 + 0.5) * (0.55 + 0.45 * (t * 5.3).sin()) * if (t * 2.1).sin() > -0.85 { 1.0 } else { 0.0 }).clamp(0.0, 1.0) }

type Someone<'a> = (Entity, Option<&'a Face>, Option<&'a mut Live>, Has<Speaking>, Option<&'a mut Shows>, Option<&'a Fighter>, Option<&'a Mind>, Has<Fallen>, &'a GlobalTransform);
fn live(mut commands: Commands, mut all: Query<Someone, Or<(With<Face>, With<Visage>)>>, cameras: Query<&GlobalTransform, With<EngineCamera>>, time: Res<Time>) {
    let dt = time.delta_secs();
    let eye = cameras.iter().next().map(|c| c.translation());
    for (e, face, live, speaks, shows, fighter, mind, fallen, at) in &mut all {
        let plain = Face::default();
        let face = face.unwrap_or(&plain);
        let (mut feeling, mut strength) = (face.feeling, face.strength.clamp(0.0, 1.0));
        if mind.is_some_and(|m| !matches!(m.mood, Mood::Calm | Mood::Returns)) { (feeling, strength) = (if mind.is_some_and(|m| matches!(m.mood, Mood::Flees)) { Feeling::Afraid } else { Feeling::Angry }, 0.9); }
        if let Some(mut s) = shows { (feeling, strength) = (s.feeling, 1.0); s.left -= dt; if s.left <= 0.0 { commands.entity(e).try_remove::<Shows>(); } }
        if fighter.is_some_and(|f| f.stun > 0.0) { (feeling, strength) = (Feeling::Hurt, 1.0); }
        if fallen { (feeling, strength) = (Feeling::Asleep, 1.0); }
        let goal = Feeling::Calm.features().mix(feeling.features(), strength);
        let Some(mut l) = live else { commands.entity(e).try_insert(Live { now: goal, feeling, strength, blink: 0.0, next: 1.0 + (e.index_u32() % 7) as f32 * 0.6, clock: e.index_u32() as f32 * 1.7 }); continue };
        // Nobody sees it from far away.
        if eye.is_some_and(|p| p.distance(at.translation()) > 30.0) && l.feeling == feeling { continue; }
        l.clock += dt;
        let mut goal = goal;
        if speaks { let o = syllable(l.clock); goal.jaw = goal.jaw * 0.4 + o * 0.75; goal.wide *= 1.0 - 0.3 * (l.clock * 4.1).sin().max(0.0) * o; }
        let by = 1.0 - (-dt * if speaks { 26.0 } else { 9.0 }).exp();
        l.now = l.now.mix(goal, by);
        (l.feeling, l.strength) = (feeling, strength);
        l.next -= dt;
        if l.next <= 0.0 { l.blink = 1.0; let c = (l.clock * 12.9898).sin() * 43758.547; l.next = 1.6 + (c - c.floor()) * 4.0; }
        l.blink = (l.blink - dt * 6.5).max(0.0);
        if !face.blinks { l.blink = 0.0; }
    }
}
impl Live {
    /// Closed and open again in one blink.
    fn eyes(&self) -> f32 { self.now.eyes * (1.0 - (self.blink * PI).sin().max(0.0)) }
}

// ---------------------------------------------------------------- built figures

/// Where the face of a figure is on its head.
pub(crate) const EYES: Vec3 = Vec3::new(0.036, 0.115, 0.093);
const BROWS: Vec3 = Vec3::new(0.036, 0.14, 0.096);
const STEPS: f32 = 4.0;
/// Corners up or down by `curve` steps, open by `open` steps.
fn mouth(curve: i32, open: i32, skin: Color) -> Builder {
    let mut b = Builder::default();
    let (curve, open) = (curve as f32 / STEPS, open as f32 / STEPS);
    let lips = skin.mix(&Color::srgb(0.4, 0.1, 0.1), 0.6);
    const N: usize = 9;
    // On the round front of the head.
    let on = |x: f32, y: f32, out: f32| { let r = 1.0 - (x / 0.088).powi(2) - ((y - 0.12) / 0.115).powi(2); Vec3::new(x, y, 0.1 * r.max(0.0).sqrt() + out) };
    let line = |side: f32, out: f32| -> Vec<Vec3> { (0..N).map(|i| { let u = i as f32 / (N - 1) as f32 * 2.0 - 1.0; let x = u * 0.021; on(x, 0.056 + curve * 0.011 * (u * u - 0.45) + side * open * 0.0125 * (1.0 - u * u).sqrt() - open * 0.004, out) }).collect() };
    if open > 0.0 {
        let (up, low) = (line(1.0, 0.0025), line(-1.0, 0.0025));
        b.sheet(&[low.clone(), up.clone()], |r, c| Vec2::new(c as f32, r as f32), |_, _| Color::srgb(0.13, 0.03, 0.03), false);
        // Seen from the front, whichever way the sheet was laid.
        if b.nor.iter().map(|n| n[2]).sum::<f32>() < 0.0 { for n in &mut b.nor { for v in n { *v = -*v; } } for t in b.index.chunks_exact_mut(3) { t.swap(1, 2); } }
        b.tube(&up, |_| 0.0024, 6, false, lips);
        b.tube(&low, |_| 0.0028, 6, false, lips);
    } else { b.tube(&line(0.0, 0.002), |_| 0.0028, 6, false, lips); }
    b
}
/// The movable parts of a face, for `doll::build`.
pub(crate) fn parts(commands: &mut Commands, head: Entity, kind: Kind, skin: Color, hair: Color, (looks, meshes, materials): (&mut Looks, &mut Assets<Mesh>, &mut Assets<StandardMaterial>)) -> Visage {
    let material = paint(looks, materials);
    let mut eyes = Builder::default();
    for s in [-1.0, 1.0] { crate::wares::ball(&mut eyes, Vec3::new(EYES.x * s, 0.0, 0.0), 0.0125, Color::srgb(0.06, 0.05, 0.05)); }
    let mut brow = Builder::default();
    brow.boxed(Transform::default(), Vec3::new(0.032, 0.006, 0.008), hair);
    let brow = meshes.add(brow.mesh());
    let mut put = |mesh: Handle<Mesh>, at: Vec3| commands.spawn((ChildOf(head), Mesh3d(mesh), MeshMaterial3d(material.clone()), Transform::from_translation(at), bevy::light::NotShadowCaster)).id();
    Visage { eyes: put(meshes.add(eyes.mesh()), EYES.with_x(0.0)), brows: [-1.0, 1.0].map(|s| put(brow.clone(), Vec3::new(BROWS.x * s, BROWS.y, BROWS.z))), mouth: put(meshes.add(mouth(0, 0, skin).mesh()), Vec3::ZERO), shown: (0, 0), skin, heavy: kind == Kind::Brute }
}

fn show(mut all: Query<(&Live, &mut Visage)>, mut parts: Query<&mut Transform>, mut drawn: Query<&mut Mesh3d>, mut meshes: ResMut<Assets<Mesh>>, mut made: Local<Vec<((i32, i32), [u8; 4], Handle<Mesh>)>>) {
    for (l, mut v) in &mut all {
        let n = l.now;
        if let Ok(mut t) = parts.get_mut(v.eyes) { let s = Vec3::new(1.0, l.eyes().clamp(0.08, 1.6), 1.0); if t.scale.distance(s) > 0.004 { t.scale = s; } }
        for (e, s) in v.brows.into_iter().zip([-1.0, 1.0]) {
            let Ok(mut t) = parts.get_mut(e) else { continue };
            let new = Transform::from_xyz(BROWS.x * s, BROWS.y + n.brow * 0.011, BROWS.z).with_rotation(Quat::from_rotation_z((n.tilt * 0.42 - 0.05 + if v.heavy { 0.4 } else { 0.0 }) * s));
            if t.translation.distance(new.translation) > 0.0003 || t.rotation.angle_between(new.rotation) > 0.01 { *t = new; }
        }
        if let Ok(mut t) = parts.get_mut(v.mouth) { let s = Vec3::new(n.wide.clamp(0.4, 1.5), 1.0, 1.0); if t.scale.distance(s) > 0.01 { t.scale = s; } }
        let want = ((n.smile * STEPS).round() as i32, (n.jaw * STEPS).round() as i32);
        if v.shown != want && let Ok(mut m) = drawn.get_mut(v.mouth) {
            v.shown = want;
            let skin = v.skin.to_srgba().to_u8_array();
            if made.len() > 800 { made.clear(); }
            m.0 = match made.iter().find(|m| m.0 == want && m.1 == skin) { Some(m) => m.2.clone(), None => { let h = meshes.add(mouth(want.0, want.1, v.skin).mesh()); made.push((want, skin, h.clone())); h } };
        }
    }
}

// ---------------------------------------------------------------- models

#[derive(Clone, Copy, Debug, PartialEq)]
enum Channel { Feels(Feeling), Smile, Frown, BrowDown, BrowUp, BrowSad, Wide, Squint, Blink, Open, Round, Stretch }
/// What a morph target does, by its name. Phones (ARKit), VRM and most avatars name them alike.
fn channel(name: &str) -> Option<Channel> {
    // Avatars put the part of the face before it: Fcl_MTH_A, M_F00_Joy.
    let name = name.rsplit(['.', '/', ':']).next().unwrap_or(name);
    let name = if name.starts_with("Fcl_MTH_") { name.trim_start_matches("Fcl_") } else if name.contains("F00_") || name.starts_with("Fcl_") { name.rsplit('_').next().unwrap_or(name) } else { name };
    let n: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let is = |list: &[&str]| list.iter().any(|l| n == *l || n.strip_suffix("left").or(n.strip_suffix("right")).or(n.strip_suffix("l")).or(n.strip_suffix("r")) == Some(l));
    use Channel::*;
    Some(match () {
        _ if is(&["happy", "joy", "fun"]) => Feels(Feeling::Happy), _ if is(&["sad", "sorrow"]) => Feels(Feeling::Sad), _ if is(&["angry", "anger"]) => Feels(Feeling::Angry),
        _ if is(&["surprised", "surprise"]) => Feels(Feeling::Surprised), _ if is(&["fear", "afraid", "scared"]) => Feels(Feeling::Afraid), _ if is(&["pain", "hurt"]) => Feels(Feeling::Hurt),
        _ if is(&["mouthsmile", "smile"]) => Smile, _ if is(&["mouthfrown", "frown"]) => Frown, _ if is(&["browdown", "browlowerer"]) => BrowDown, _ if is(&["browouterup", "browup", "browsup"]) => BrowUp, _ if is(&["browinnerup"]) => BrowSad,
        _ if is(&["eyewide", "eyeswide"]) => Wide, _ if is(&["eyesquint", "eyecheeksquint"]) => Squint, _ if is(&["eyeblink", "blink", "eyesclosed", "eyeclosed", "eyesblink"]) => Blink,
        _ if is(&["jawopen", "mouthopen", "aa", "a", "vrcvaa", "vaa", "visemeaa", "mtha"]) => Open, _ if is(&["mouthfunnel", "oh", "o", "vrcvoh", "voh", "visemeo", "mtho"]) => Round, _ if is(&["mouthstretch"]) => Stretch,
        _ => return None,
    })
}
impl Live {
    fn weight(&self, c: Channel) -> f32 {
        let n = self.now;
        match c {
            Channel::Feels(f) => if f == self.feeling { self.strength } else { 0.0 },
            Channel::Smile => n.smile.max(0.0), Channel::Frown => (-n.smile).max(0.0), Channel::BrowDown => (-n.brow).max(0.0).max(n.tilt * 0.8), Channel::BrowUp => n.brow.max(0.0), Channel::BrowSad => (-n.tilt).max(0.0).max(n.brow * 0.6),
            Channel::Wide => ((n.eyes - 1.0) * 2.5).max(0.0), Channel::Squint => ((1.0 - n.eyes) * 1.2).clamp(0.0, 0.6), Channel::Blink => 1.0 - self.eyes().min(1.0) * 1.3,
            Channel::Open => n.jaw * 0.8, Channel::Round => ((1.0 - n.wide) * 1.6).max(0.0) * n.jaw, Channel::Stretch => ((n.wide - 1.0) * 1.5).max(0.0),
        }.clamp(0.0, 1.0)
    }
}
/// The meshes below this model that can move, and which of their targets do what.
#[derive(Component, Clone, Default)]
struct Morphs { list: Vec<(Entity, Vec<(usize, Channel)>)>, next: f32 }
fn morph(mut commands: Commands, mut all: Query<(Entity, &Live, Option<&mut Morphs>), With<Face>>, children: Query<&Children>, mut weights: Query<&mut MorphWeights>, meshes: Res<Assets<Mesh>>, time: Res<Time<bevy::time::Real>>) {
    for (e, l, morphs) in &mut all {
        let Some(mut m) = morphs else { commands.entity(e).try_insert(Morphs::default()); continue };
        if m.list.is_empty() || m.list.iter().any(|p| !weights.contains(p.0)) {
            // Models take a while to come, and may be changed.
            m.next -= time.delta_secs();
            if m.next > 0.0 { continue; }
            m.next = 0.5;
            m.list = children.iter_descendants(e).filter_map(|c| {
                let names = meshes.get(weights.get(c).ok()?.first_mesh()?)?.morph_target_names()?;
                let list: Vec<_> = names.iter().enumerate().filter_map(|(i, n)| Some((i, channel(n)?))).collect();
                (!list.is_empty()).then_some((c, list))
            }).collect();
        }
        for (part, list) in &m.list {
            let Ok(mut w) = weights.get_mut(*part) else { continue };
            // With a target for a whole feeling, the single muscles are left alone, or it would show twice.
            let whole = list.iter().any(|c| c.1 == Channel::Feels(l.feeling));
            for (i, c) in list {
                let v = if whole && matches!(c, Channel::Smile | Channel::Frown | Channel::BrowDown | Channel::BrowUp | Channel::BrowSad | Channel::Wide | Channel::Stretch) { 0.0 } else { l.weight(*c) };
                if w.weights().get(*i).is_some_and(|old| (old - v).abs() > 0.002) { w.weights_mut()[*i] = v; }
            }
        }
    }
}
/// What a model can do with its face, for the editor.
pub fn abilities(world: &World, e: Entity) -> usize { world.get::<Morphs>(e).map_or(0, |m| m.list.iter().map(|l| l.1.len()).sum()) }

pub(crate) struct FacePlugin;
impl Plugin for FacePlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Face>().add_systems(PostUpdate, (live, show, morph).chain().after(AnimationSystems).before(TransformSystems::Propagate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_faces_are_known() {
        for (name, c) in [("mouthSmileLeft", Channel::Smile), ("mouthSmile_R", Channel::Smile), ("Face.M_F00_Joy", Channel::Feels(Feeling::Happy)), ("eyeBlinkRight", Channel::Blink), ("jawOpen", Channel::Open), ("browInnerUp", Channel::BrowSad), ("Fcl_MTH_A", Channel::Open), ("vrc.v_aa", Channel::Open), ("Angry", Channel::Feels(Feeling::Angry))] { assert_eq!(channel(name), Some(c), "{name}"); }
        for name in ["noseSneerLeft", "tongueOut", "Basis", "tail"] { assert_eq!(channel(name), None, "{name}"); }
        for (f, n) in Feeling::ALL.into_iter().zip(FEELINGS) { assert_eq!(Feeling::named(n), Some(f)); }
        // Lips open and close many times in a second or two.
        let open: Vec<bool> = (0..120).map(|i| syllable(i as f32 / 60.0) > 0.3).collect();
        assert!(open.windows(2).filter(|w| w[0] != w[1]).count() > 6);
        for c in -4..=4 { for o in 0..=4 { assert!(!mouth(c, o, Color::WHITE).is_empty()); } }
    }
}
