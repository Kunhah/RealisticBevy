//! Work is kept by itself: what is not saved yet survives a crash, and every version that was saved can be had back.
//! All of it is in the data folder of the person who edits, not in the project.
use crate::{Editor, history::{self, History}, screens};
use bevy::{app::AppExit, prelude::*};
use std::{fs, path::{Path, PathBuf}, time::{Duration, SystemTime, UNIX_EPOCH}};
use stillwood::{graph::{self, GraphMaterial, Looks}, level::{self, Level}, prelude::*};
use stillwood_kit::screen::Screen;

/// Seconds between copies while something changes.
const EVERY: f32 = 20.0;
const VERSIONS: usize = 30;

#[derive(Resource)]
pub struct Kept {
    /// None keeps nothing.
    folder: Option<PathBuf>,
    wait: f32,
    /// The copy that is on the disk.
    written: Work,
    /// The level that was looked at for lost work.
    asked: Option<PathBuf>,
}
/// Everything that is not saved.
#[derive(Clone, Default, PartialEq)]
struct Work { level: Option<String>, materials: Vec<(String, String)>, screens: Vec<(String, String)> }
impl Work { fn is_empty(&self) -> bool { *self == Self::default() } }

/// Work that was found again, and how old it is.
pub struct Found { copy: Work, pub ago: Duration }
impl Found {
    pub fn what(&self) -> String {
        let mut all = Vec::new();
        if self.copy.level.is_some() { all.push("the level".to_string()); }
        for (list, one, many) in [(&self.copy.materials, "material", "materials"), (&self.copy.screens, "screen", "screens")] { if !list.is_empty() { all.push(format!("{} {}", list.len(), if list.len() == 1 { one } else { many })); } }
        all.join(", ")
    }
}

fn base() -> Option<PathBuf> {
    if let Some(f) = std::env::var_os("STILLWOOD_KEPT") { return Some(f.into()); }
    std::env::var_os("XDG_DATA_HOME").or_else(|| std::env::var_os("LOCALAPPDATA")).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))).map(|f| f.join("stillwood-studio/kept"))
}
impl Default for Kept { fn default() -> Self { Self { folder: base(), wait: 0.0, written: default(), asked: None } } }
/// Scripts for tests leave nothing behind and are asked nothing.
fn on(world: &World) -> bool { world.resource::<Kept>().folder.is_some() && (!world.contains_resource::<stillwood::capture::Capture>() || std::env::var_os("STILLWOOD_KEPT").is_some()) }

/// The place for one level: readable, and different for each project.
fn place(base: &Path, level: &Path) -> PathBuf {
    let level = level.canonicalize().unwrap_or_else(|_| level.into());
    let number = level.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    base.join(format!("{}-{number:016x}", level.file_stem().map_or("level".into(), |n| n.to_string_lossy())))
}
fn read_all(folder: &Path) -> Vec<(String, String)> {
    let mut all: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| Some((f.path().file_stem()?.to_str()?.to_string(), fs::read_to_string(f.path()).ok()?))).collect();
    all.sort();
    all
}
fn write(at: &Path, copy: &Work) -> std::io::Result<()> {
    // First beside it: a crash while writing must not cost the older copy.
    let (new, now) = (at.join("new"), at.join("now"));
    let _ = fs::remove_dir_all(&new);
    for (sub, list) in [("materials", &copy.materials), ("screens", &copy.screens)] { fs::create_dir_all(new.join(sub))?; for (name, text) in list { fs::write(new.join(sub).join(format!("{name}.ron")), text)?; } }
    if let Some(l) = &copy.level { fs::write(new.join("level.ron"), l)?; }
    let _ = fs::remove_dir_all(&now);
    fs::rename(new, now)
}
fn read(at: &Path) -> Option<(Work, SystemTime)> {
    let now = [at.join("now"), at.join("new")].into_iter().find(|f| f.exists())?;
    Some((Work { level: fs::read_to_string(now.join("level.ron")).ok(), materials: read_all(&now.join("materials")), screens: read_all(&now.join("screens")) }, fs::metadata(&now).ok()?.modified().ok()?))
}
fn drop_copy(at: &Path) { for f in ["now", "new"] { let _ = fs::remove_dir_all(at.join(f)); } }

/// The versions of a level that were saved, the last one first.
fn versions(at: &Path) -> Vec<(PathBuf, Duration)> {
    let mut all: Vec<(u128, PathBuf)> = fs::read_dir(at.join("versions")).into_iter().flatten().flatten().filter_map(|f| Some((f.path().file_stem()?.to_str()?.parse().ok()?, f.path()))).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    all.into_iter().map(|(t, p)| (p, Duration::from_millis(now.saturating_sub(t) as u64))).collect()
}
fn add_version(at: &Path, text: &str) -> std::io::Result<()> {
    if versions(at).first().is_some_and(|v| fs::read_to_string(&v.0).is_ok_and(|t| t == text)) { return Ok(()); }
    fs::create_dir_all(at.join("versions"))?;
    fs::write(at.join("versions").join(format!("{}.ron", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis())), text)?;
    // The newest ones, and of the older ones those of different days.
    let mut days = Vec::new();
    for (file, ago) in versions(at).into_iter().skip(VERSIONS) { let day = ago.as_secs() / 86400; if days.contains(&day) || days.len() > 60 { fs::remove_file(file)?; } else { days.push(day); } }
    Ok(())
}
pub fn ago(d: Duration) -> String {
    let s = d.as_secs();
    let (n, what) = match s { 0..60 => return "less than a minute ago".into(), 60..3600 => (s / 60, "minute"), 3600..86400 => (s / 3600, "hour"), _ => (s / 86400, "day") };
    format!("{n} {what}{} ago", if n == 1 { "" } else { "s" })
}

fn here(world: &World) -> Option<PathBuf> { if !on(world) { return None; } Some(place(world.resource::<Kept>().folder.as_ref()?, world.resource::<Level>().path.as_ref()?)) }

fn unsaved(world: &mut World) -> Work {
    let h = world.resource::<History>();
    let level = h.unsaved(world.resource::<Level>()).then(|| h.now.clone()).flatten();
    let materials = world.resource::<Looks>().0.iter().filter(|e| e.1.unsaved()).map(|(n, e)| (n.clone(), graph::to_text(&e.graph))).collect();
    let mut screens: Vec<(String, String)> = world.resource_mut::<Editor>().screens.drafts().0.into_iter().map(|(n, s)| (n, s.write())).collect();
    screens.sort();
    Work { level, materials, screens }
}

/// Write a copy now, if anything changed since the last one.
pub fn now(world: &mut World) {
    let Some(at) = here(world) else { return };
    // An answer is still open: what was found must not be lost to what is there now.
    if world.resource::<Editor>().found.is_some() || world.resource::<History>().now.is_none() { return; }
    let copy = unsaved(world);
    let mut kept = world.resource_mut::<Kept>();
    kept.wait = 0.0;
    if kept.written == copy { return; }
    if copy.is_empty() { drop_copy(&at); } else if let Err(e) = write(&at, &copy) { warn!("could not keep a copy in {}: {e}", at.display()); return; }
    world.resource_mut::<Kept>().written = copy;
}
/// What is not saved is not wanted.
pub fn drop_now(world: &mut World) {
    if let Some(at) = here(world) { drop_copy(&at); }
    world.resource_mut::<Kept>().written = default();
}
/// The level was saved: that is a version to come back to.
pub fn saved(world: &mut World) {
    let (Some(at), Some(text)) = (here(world), world.resource::<Level>().saved.clone()) else { return };
    if let Err(e) = add_version(&at, &text) { warn!("could not keep this version in {}: {e}", at.display()); }
    drop_now(world);
}

pub fn list(world: &World) -> Vec<(PathBuf, Duration)> { here(world).map(|at| versions(&at)).unwrap_or_default() }

/// Put a saved version in the place of the level. Undo brings the other one back, and nothing is written before the next save.
pub fn go_back(world: &mut World, file: &Path) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|e| format!("could not read {}: {e}", file.display()))?;
    history::commit(world);
    world.resource_mut::<Editor>().choose(None);
    level::apply_text(world, &text)?;
    history::commit(world);
    world.resource_mut::<Editor>().stale = true;
    Ok(())
}
pub fn restore(world: &mut World, found: Found) -> Result<(), String> {
    for (name, text) in found.copy.materials {
        let g = graph::from_text(&text)?;
        world.resource_scope(|world, mut looks: Mut<Looks>| match looks.0.get_mut(&name) { Some(e) => e.graph = g, None => looks.insert(&name, g, &mut world.resource_mut::<Assets<GraphMaterial>>()) });
    }
    for (name, text) in found.copy.screens { let s = Screen::read(&text)?; world.resource_scope(|world, mut editor: Mut<Editor>| screens::take(world, &mut editor, &name, s)); }
    if let Some(text) = found.copy.level {
        level::apply_text(world, &text)?;
        history::commit(world);
        world.resource_mut::<Editor>().stale = true;
    }
    Ok(())
}

pub fn watch(world: &mut World, mut exits: Local<bevy::ecs::message::MessageCursor<AppExit>>) {
    // Play took a copy when it began.
    if !on(world) || world.resource::<History>().now.is_none() || *world.resource::<State<Mode>>().get() != Mode::Edit { return; }
    let leaving = exits.read(world.resource::<Messages<AppExit>>()).count() > 0;
    let path = world.resource::<Level>().path.clone();
    if world.resource::<Kept>().asked != path {
        world.resource_mut::<Kept>().asked = path.clone();
        world.resource_mut::<Kept>().written = default();
        let (Some(at), Some(path)) = (here(world), path) else { return };
        if let Some((copy, when)) = read(&at) {
            // The file was changed after it by someone else, or it says the same.
            let newer = fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|m| m > when);
            let same = copy.materials.is_empty() && copy.screens.is_empty() && copy.level == world.resource::<Level>().saved;
            if newer || same || copy.is_empty() { drop_copy(&at); } else { world.resource_mut::<Editor>().found = Some(Found { copy, ago: when.elapsed().unwrap_or_default() }); }
        }
        // The first version is how the level was before anything was done to it.
        if let Some(text) = world.resource::<Level>().saved.clone() { let _ = add_version(&at, &text); }
        return;
    }
    let delta = world.resource::<Time<bevy::time::Real>>().delta_secs();
    let mut kept = world.resource_mut::<Kept>();
    kept.wait += delta;
    if kept.wait > EVERY || leaving { now(world); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_and_versions_come_back() {
        let base = std::env::temp_dir().join(format!("stillwood_kept_{}", std::process::id()));
        let at = place(&base, Path::new("/games/one/levels/start.ron"));
        assert_ne!(at, place(&base, Path::new("/games/two/levels/start.ron")), "projects do not share");
        let copy = Work { level: Some("new".into()), materials: vec![("Moss".into(), "graph".into())], screens: vec![] };
        write(&at, &Work { level: Some("old".into()), ..default() }).unwrap();
        write(&at, &copy).unwrap();
        assert!(read(&at).unwrap().0 == copy);
        drop_copy(&at);
        assert!(read(&at).is_none());
        for i in 0..VERSIONS + 8 { add_version(&at, &format!("version {i}")).unwrap(); std::thread::sleep(Duration::from_millis(2)); }
        add_version(&at, &format!("version {}", VERSIONS + 7)).unwrap();
        let all = versions(&at);
        assert_eq!(all.len(), VERSIONS + 1, "the newest, and one of each day before");
        assert_eq!(fs::read_to_string(&all[0].0).unwrap(), format!("version {}", VERSIONS + 7));
        assert_eq!((ago(Duration::from_secs(61)).as_str(), ago(Duration::from_secs(7300)).as_str()), ("1 minute ago", "2 hours ago"));
        fs::remove_dir_all(&base).unwrap();
    }
}
