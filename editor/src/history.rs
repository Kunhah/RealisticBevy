//! Undo and redo. Every step is the text of the whole level, so any change can be undone, whatever made it.
use crate::Editor;
use bevy::prelude::*;
use stillwood::{level::{self, Level}, prelude::*};

const STEPS: usize = 100;

#[derive(Resource, Default)]
pub struct History {
    pub past: Vec<String>,
    pub future: Vec<String>,
    /// The level after the last step.
    pub now: Option<String>,
}
impl History {
    pub fn unsaved(&self, level: &Level) -> bool { self.now.is_some() && self.now != level.saved }
}

/// Begin anew with another level.
pub fn restart(world: &mut World) {
    let now = level::to_text(world);
    *world.resource_mut::<History>() = History { now: Some(now), ..default() };
    world.resource_mut::<Editor>().stale = false;
}

/// Take a step if something changed.
pub fn commit(world: &mut World) {
    let text = level::to_text(world);
    let mut h = world.resource_mut::<History>();
    if h.now.as_ref() == Some(&text) { return; }
    let first = h.now.is_none();
    if let Some(old) = h.now.replace(text) { h.past.push(old); }
    if h.past.len() > STEPS { h.past.remove(0); }
    h.future.clear();
    // Not there while a window of the editor takes the step itself.
    if !first && let Some(mut editor) = world.get_resource_mut::<Editor>() { editor.stale = true; }
}

pub fn step(world: &mut World, back: bool) {
    commit(world);
    let mut h = world.resource_mut::<History>();
    let Some(text) = (if back { h.past.pop() } else { h.future.pop() }) else { return };
    let old = h.now.replace(text.clone()).unwrap_or_default();
    if back { h.future.push(old) } else { h.past.push(old) }
    if let Err(e) = level::apply_text(world, &text) { error!("undo failed: {e}"); }
    world.resource_mut::<Editor>().stale = true;
}

/// An edit is complete when the mouse button or a key is let go. Comparing the whole level is too slow for every frame.
pub fn watch(world: &mut World, (mut objects, mut seen, mut settle, mut wait): (Local<usize>, Local<Option<String>>, Local<f32>, Local<u8>)) {
    if *world.resource::<State<Mode>>().get() != Mode::Edit { return; }
    let count = world.query_filtered::<(), (With<Placed>, Without<Unsaved>)>().iter(world).count();
    // The first step, which nothing can undo, is the level once it is complete.
    if world.resource::<History>().now.is_none() {
        *settle += if count > 0 { world.resource::<Time<bevy::time::Real>>().delta_secs() } else { 0.0 };
        if *settle < 1.0 { return; }
        *objects = count;
        return commit(world);
    }
    let saved = &world.resource::<Level>().saved;
    // The file was loaded again, which also refreshed plants and light.
    let loaded = *seen != *saved;
    if loaded { *seen = saved.clone(); }
    let released = world.resource::<ButtonInput<MouseButton>>().just_released(MouseButton::Left)
        || world.resource::<ButtonInput<KeyCode>>().get_just_released().next().is_some();
    // What a button does comes after the release, later in the same frame.
    if released { *wait = 2; } else if *wait > 0 { *wait -= 1; }
    if *wait == 1 || loaded || std::mem::replace(&mut *objects, count) != count {
        let stale = world.resource::<Editor>().stale;
        commit(world);
        if loaded { world.resource_mut::<Editor>().stale = stale; }
    }
}
