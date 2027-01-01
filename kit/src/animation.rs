//! Plays the animations of a glTF model by their names, blending from one to the next.
use crate::{KitSystems, logic::Signal, walker::{Gait, Walker}};
use bevy::{animation::RepeatAnimation, platform::collections::HashMap, prelude::*, world_serialization::WorldAssetRoot};
use std::time::Duration;
use stillwood::prelude::*;

/// Which animation the object's model plays. Change `clip` to blend to another.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Animate {
    /// Its name in the file, or its number. Empty is the first one.
    pub clip: String,
    pub speed: f32,
    /// Seconds to blend from the clip before.
    pub blend: f32,
    pub looped: bool,
    /// Begins from the start at this signal, and waits until then.
    pub on: String,
}
impl Default for Animate { fn default() -> Self { Self { clip: String::new(), speed: 1.0, blend: 0.25, looped: true, on: String::new() } } }

/// Chooses the clip of a `Walker` by what it does. Leave empty what the model does not have.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Animate)]
pub struct WalkClips {
    pub idle: String,
    pub walk: String,
    pub run: String,
    pub air: String,
    pub crouch: String,
    /// Speeds the clips were made for, in metres per second, so that the feet do not slide.
    pub walk_speed: f32,
    pub run_speed: f32,
}
impl Default for WalkClips {
    fn default() -> Self { Self { idle: "Idle".into(), walk: "Walk".into(), run: "Run".into(), air: String::new(), crouch: String::new(), walk_speed: 1.5, run_speed: 4.5 } }
}

/// The clips found in the model.
#[derive(Component)]
struct Clips { file: Handle<Gltf>, player: Entity, nodes: HashMap<String, AnimationNodeIndex>, playing: Option<(String, bool)> }

fn find(
    mut commands: Commands, objects: Query<(Entity, Option<&Clips>), With<Animate>>, children: Query<&Children>, roots: Query<&WorldAssetRoot>,
    (players, server, files, mut graphs): (Query<(), With<AnimationPlayer>>, Res<AssetServer>, Res<Assets<Gltf>>, ResMut<Assets<AnimationGraph>>),
    mut names: Local<HashMap<Entity, Handle<Gltf>>>,
) {
    names.retain(|e, _| objects.contains(*e));
    for (e, clips) in &objects {
        // The model may have been exchanged.
        if clips.is_some_and(|c| players.contains(c.player)) { continue; }
        let Some(player) = children.iter_descendants(e).find(|c| players.contains(*c)) else { continue };
        let Some(path) = children.iter_descendants(e).find_map(|c| roots.get(c).ok()?.0.path().map(|p| p.without_label().to_owned())) else { continue };
        let file = names.entry(e).or_insert_with(|| server.load(path)).clone();
        let Some(gltf) = files.get(&file) else { continue };
        let mut graph = AnimationGraph::new();
        let root = graph.root;
        let mut nodes = HashMap::default();
        for (i, clip) in gltf.animations.iter().enumerate() {
            let node = graph.add_clip(clip.clone(), 1.0, root);
            nodes.insert(i.to_string(), node);
            for (name, _) in gltf.named_animations.iter().filter(|(_, h)| *h == clip) { nodes.insert(name.to_string(), node); }
        }
        names.remove(&e);
        commands.entity(player).insert((AnimationPlayer::default(), AnimationTransitions::new(), AnimationGraphHandle(graphs.add(graph))));
        commands.entity(e).insert(Clips { file, player, nodes, playing: None });
    }
}

fn choose(mut walkers: Query<(&WalkClips, &Walker, &Gait, &mut Animate)>) {
    for (w, walker, gait, mut a) in &mut walkers {
        let speed = gait.velocity.with_y(0.0).length();
        let has = |c: &String| !c.is_empty();
        let (clip, rate) = if !gait.grounded && has(&w.air) { (&w.air, 1.0) }
            else if gait.crouched && has(&w.crouch) { (&w.crouch, if speed > 0.2 { 1.0 } else { 0.0 }) }
            else if speed < 0.2 { (&w.idle, 1.0) }
            else if has(&w.run) && speed > (walker.speed + walker.run) * 0.5 { (&w.run, speed / w.run_speed.max(0.1)) }
            else { (&w.walk, speed / w.walk_speed.max(0.1)) };
        let rate = (rate * 20.0).round() / 20.0;
        if a.clip != *clip || a.speed != rate { (a.clip, a.speed) = (clip.clone(), rate); }
    }
}

fn play(mut objects: Query<(Ref<Animate>, &mut Clips)>, mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>, mut signals: MessageReader<Signal>) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).collect();
    for (a, mut clips) in &mut objects {
        let start = !a.on.is_empty() && heard.contains(&a.on);
        if clips.playing.is_some() && !a.is_changed() && !start { continue; }
        let Ok((mut player, mut blend)) = players.get_mut(clips.player) else { continue };
        let wanted = if a.clip.is_empty() { "0" } else { &a.clip };
        let Some(node) = clips.nodes.get(wanted).copied() else {
            if clips.playing.as_ref().is_none_or(|p| p.0 != a.clip) {
                let mut known: Vec<_> = clips.nodes.keys().filter(|k| k.parse::<usize>().is_err()).map(|k| k.as_str()).collect();
                known.sort();
                warn!("the model has no animation '{wanted}'; it has: {}", known.join(", "));
                clips.playing = Some((a.clip.clone(), false));
            }
            continue;
        };
        let waiting = !a.on.is_empty() && !start && !clips.playing.as_ref().is_some_and(|p| p.1);
        if start || clips.playing.as_ref().is_none_or(|p| p.0 != a.clip) {
            // Zero would divide by zero in Bevy's blending.
            blend.play(&mut player, node, Duration::from_secs_f32(a.blend.max(0.001)));
            clips.playing = Some((a.clip.clone(), start));
        }
        if let Some(active) = player.animation_mut(node) {
            active.set_repeat(if a.looped { RepeatAnimation::Forever } else { RepeatAnimation::Never }).set_speed(a.speed);
            if waiting { active.pause(); } else { active.resume(); }
        }
    }
}

/// A changed file has other clips.
fn reload(mut commands: Commands, mut changed: MessageReader<AssetEvent<Gltf>>, clips: Query<(Entity, &Clips)>) {
    for event in changed.read() { if let AssetEvent::Modified { id } = event { for (e, c) in &clips { if c.file.id() == *id { commands.entity(e).remove::<Clips>(); } } } }
}

pub(crate) struct AnimatePlugin;
impl Plugin for AnimatePlugin {
    fn build(&self, app: &mut App) {
        // Also while editing, to see what was chosen.
        app.game_component::<Animate>().game_component::<WalkClips>().add_systems(Update, (reload, find, choose, play).chain().after(KitSystems::React));
    }
}
