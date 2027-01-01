//! The folder of a game.
use bevy::prelude::*;
use std::{fs, io, path::{Path, PathBuf}, sync::{Mutex, mpsc::{Receiver, TryRecvError, channel}}, time::Instant};
use stillwood::prelude::*;

pub const FILE: &str = "game.txt";

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    pub title: String,
    /// The level the game begins with.
    pub start: String,
}

fn failed(what: &str, path: &Path) -> impl Fn(io::Error) -> String { let path = path.display().to_string(); let what = what.to_string(); move |e| format!("could not {what} {path}: {e}") }

impl Project {
    pub fn open(root: &Path) -> Result<Self, String> {
        // Absolute, as assets are looked up from elsewhere.
        let root = root.canonicalize().map_err(failed("open", root))?;
        // Windows puts a sign before such paths that not everything understands.
        let root = root.to_str().and_then(|r| r.strip_prefix(r"\\?\")).map_or(root.clone(), PathBuf::from);
        let file = root.join(FILE);
        let text = fs::read_to_string(&file).map_err(|_| format!("{} is not a project: it has no {FILE}", root.display()))?;
        let mut p = Self { title: root.file_name().map_or("Game".into(), |n| n.to_string_lossy().into()), start: "start".into(), root };
        for (name, value) in text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')) {
            match name.trim() { "title" => p.title = value.trim().into(), "start" => p.start = value.trim().into(), other => eprintln!("{}: '{other}' is unknown", file.display()) }
        }
        Ok(p)
    }
    pub fn save(&self) -> Result<(), String> {
        let file = self.root.join(FILE);
        fs::write(&file, format!("# A game for Stillwood Studio\ntitle = {}\nstart = {}\n", self.title, self.start)).map_err(failed("write", &file))
    }
    /// A new project in a folder that does not exist yet, or is empty.
    pub fn create(root: &Path, title: &str) -> Result<Self, String> {
        if fs::read_dir(root).is_ok_and(|mut f| f.next().is_some()) { return Err(format!("{} is not empty", root.display())); }
        for sub in ["levels", "materials", "objects", "prefabs", "sounds", "textures", "screens", "fonts"] { let f = root.join("assets").join(sub); fs::create_dir_all(&f).map_err(failed("make", &f))?; }
        super::materials(&root.join("assets/materials")).map_err(failed("fill", root))?;
        Self { root: root.into(), title: title.into(), start: "start".into() }.save()?;
        Self::open(root)
    }
}

fn list() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(base.join("stillwood-studio/recent.txt"))
}
/// Projects opened before, the last one first.
pub fn recent() -> Vec<PathBuf> { list().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default().lines().map(PathBuf::from).filter(|p| p.join(FILE).exists()).collect() }
pub fn remember(root: &Path) {
    let Some(file) = list() else { return };
    let mut all = recent();
    all.retain(|p| p != root);
    all.insert(0, root.into());
    let text: String = all.iter().take(12).map(|p| format!("{}\n", p.display())).collect();
    if let Err(e) = file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&file, text)) { eprintln!("could not write {}: {e}", file.display()); }
}

/// From the menu of the editor.
pub fn begin_here(world: &mut World) -> String {
    let Some(name) = world.resource::<Level>().path.as_ref().and_then(|p| Some(p.file_stem()?.to_str()?.to_string())) else { return "There is no level".into() };
    let mut project = world.resource_mut::<Project>();
    project.start = name.clone();
    match project.save() { Ok(()) => format!("The game now begins with '{name}'"), Err(e) => e }
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for f in fs::read_dir(from)? {
        let f = f?;
        if f.file_name() == "trash" { continue; }
        if f.file_type()?.is_dir() { copy(&f.path(), &to.join(f.file_name()))?; } else { fs::copy(f.path(), to.join(f.file_name()))?; }
    }
    Ok(())
}

/// The game as a folder to give away: this program under another name, and the assets.
fn pack(project: &Project, program: &Path, place: &str, ending: &str) -> String {
    let name: String = project.title.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let to = project.root.join("export").join(format!("{name}{place}"));
    let result = || -> io::Result<()> {
        copy(&project.root.join("assets"), &to.join("assets"))?;
        for f in [FILE, "settings.txt", "controls.txt"] { if project.root.join(f).exists() { fs::copy(project.root.join(f), to.join(f))?; } }
        fs::copy(program, to.join(format!("{name}{ending}")))?;
        Ok(())
    };
    match result() { Ok(()) => format!("The game is in {}. Save the level first if you want the last changes in it", to.display()), Err(e) => format!("could not export to {}: {e}", to.display()) }
}
pub fn export(world: &mut World) -> String {
    match std::env::current_exe() { Ok(program) => pack(world.resource::<Project>(), &program, "", std::env::consts::EXE_SUFFIX), Err(e) => format!("could not find this program: {e}") }
}

/// An export that takes a while, and since when.
#[derive(Resource)]
pub struct Exporting(Mutex<Receiver<String>>, Instant, u64);

const WINDOWS: &str = "x86_64-pc-windows-gnu";
/// This program for Windows: one that lies beside it, or made from its own source, which only takes long the first time.
fn windows_program() -> Result<PathBuf, String> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("stillwood-studio.exe"))).filter(|p| p.exists());
    let Some(source) = Path::new(env!("CARGO_MANIFEST_DIR")).parent().filter(|p| p.join("studio/Cargo.toml").exists()) else { return beside.ok_or("Put stillwood-studio.exe beside this program first".into()) };
    let cores = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
    let made = std::process::Command::new("cargo").current_dir(source).args(["build", "--release", "-p", "stillwood_studio", "--target", WINDOWS, "-j", &cores.to_string()]).output();
    let out = match made { Ok(o) => o, Err(e) => return beside.ok_or(format!("could not start cargo: {e}")) };
    if out.status.success() { return Ok(source.join("target").join(WINDOWS).join("release/stillwood-studio.exe")); }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(if text.contains("can't find crate for `core`") || text.contains("may not be installed") { format!("Run this once in a terminal: rustup target add {WINDOWS}") }
        else if text.contains("mingw32") && text.contains("not found") { "The program mingw-w64 is needed to make games for Windows. Install it like other programs".into() }
        else { eprintln!("{text}"); format!("could not make the program for Windows: {}", text.lines().find(|l| l.starts_with("error")).unwrap_or("see the terminal")) })
}
pub fn export_windows(world: &mut World) -> String {
    if world.contains_resource::<Exporting>() { return "The last export is not done yet".into(); }
    let (project, (send, receive)) = (world.resource::<Project>().clone(), channel());
    std::thread::spawn(move || { let _ = send.send(windows_program().map_or_else(|e| e, |p| pack(&project, &p, " for Windows", ".exe"))); });
    world.insert_resource(Exporting(Mutex::new(receive), Instant::now(), 0));
    "Making the game for Windows. You can go on working".into()
}
/// Tells how it goes in the line at the bottom.
pub fn exporting(world: &mut World) {
    let Some(mut e) = world.get_resource_mut::<Exporting>() else { return };
    let text = match e.0.get_mut().unwrap().try_recv() {
        Ok(text) => { world.remove_resource::<Exporting>(); text }
        Err(TryRecvError::Disconnected) => { world.remove_resource::<Exporting>(); "The export broke off".into() }
        Err(TryRecvError::Empty) => { let s = e.1.elapsed().as_secs() / 5; if s == e.2 { return; } e.2 = s; format!("Still making the game for Windows, {} s. The first time takes long", s * 5) }
    };
    // Not a change of the level.
    world.resource_mut::<Level>().bypass_change_detection().note = Some(text);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_project_can_be_made_and_opened() {
        let root = std::env::temp_dir().join(format!("stillwood_project_{}", std::process::id()));
        let made = Project::create(&root, "My game").unwrap();
        assert_eq!((made.title.as_str(), made.start.as_str()), ("My game", "start"));
        assert_eq!(Project::open(&root).unwrap(), made);
        assert!(root.join("assets/materials/Bricks.mat").exists());
        let to = pack(&made, &root.join(FILE), " for Windows", ".exe");
        assert!(root.join("export/My game for Windows/My game.exe").exists() && root.join("export/My game for Windows/assets/materials/Bricks.mat").exists(), "{to}");
        assert!(Project::create(&root, "Other").is_err(), "never into a folder that holds something");
        fs::remove_dir_all(&root).unwrap();
    }
}
