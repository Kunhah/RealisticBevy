//! Files from elsewhere on the computer: dropped on the window, pasted, or picked in a small window.
use crate::{Editor, assets::Tab, stage::Thing};
use bevy::{prelude::*, window::FileDragAndDrop};
use bevy_egui::egui;
use std::{fs, path::{Path, PathBuf}};
use stillwood::Engine;

/// The folder that is shown, and what is picked in it.
#[derive(Default)]
pub struct Picker { at: Option<PathBuf>, picked: Vec<PathBuf>, last: Option<PathBuf> }
impl Picker { pub fn open(&mut self) { self.at = self.last.clone().or_else(|| std::env::home_dir()).or_else(|| Some("/".into())); self.picked.clear(); } }

/// Where a kind of file belongs.
fn home(end: &str) -> Option<&'static str> {
    Some(match end { "glb" | "gltf" => "objects", "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" => "textures", "ogg" | "wav" => "sounds", "ttf" | "otf" => "fonts", "mat" => "materials", _ => return None })
}
/// What to do with those that cannot be read.
fn advice(end: &str) -> &'static str {
    match end {
        "fbx" | "obj" | "blend" | "dae" | "3ds" | "stl" | "usd" | "usdz" => "open it in Blender and export it as .glb",
        "mp3" | "flac" | "m4a" | "aac" => "save it as .ogg or .wav, for example with Audacity",
        "gif" | "svg" | "psd" | "xcf" | "tif" | "tiff" => "save it as .png",
        _ => "this kind of file is not used here",
    }
}
fn ending(p: &Path) -> String { p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }

/// The place for a new file: the same one if it is there already, and never over another.
fn place(folder: &Path, name: &str, end: &str, data: &[u8]) -> PathBuf {
    std::iter::once(format!("{name}.{end}")).chain((2..).map(|i| format!("{name} {i}.{end}"))).map(|n| folder.join(n)).find(|p| !p.exists() || fs::read(p).is_ok_and(|d| d == data)).unwrap()
}
/// Files a `.gltf` needs beside it.
fn beside(text: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(text);
    text.split("\"uri\"").skip(1).filter_map(|r| r.split('"').nth(1)).filter(|u| !u.starts_with("data:") && !u.contains("..") && !u.starts_with('/') && !u.contains("://")).map(|u| u.replace("%20", " ")).collect()
}

/// Copies files into the asset folder. Returns what can be put into the level, and what went wrong.
pub fn bring(assets: &Path, files: &[PathBuf]) -> (Vec<Thing>, Vec<String>) {
    let (mut things, mut wrong, mut list) = (Vec::new(), Vec::new(), files.to_vec());
    list.reverse();
    let mut seen = 0;
    while let Some(file) = list.pop() {
        let shown = file.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        if file.is_dir() {
            let mut inside: Vec<PathBuf> = fs::read_dir(&file).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_dir() || home(&ending(p)).is_some()).collect();
            inside.sort();
            list.extend(inside.into_iter().rev());
            continue;
        }
        seen += 1;
        if seen > 500 { wrong.push("more than 500 files: only the first ones were copied".into()); break; }
        let mut end = ending(&file);
        let Some(folder) = home(&end) else { wrong.push(format!("{shown}: {}", advice(&end))); continue };
        let mut one = || -> Result<PathBuf, String> {
            let mut data = fs::read(&file).map_err(|e| e.to_string())?;
            // Pictures are kept in the two kinds the engine reads.
            if matches!(end.as_str(), "webp" | "bmp" | "tga") {
                let image = image::load_from_memory_with_format(&data, image::ImageFormat::from_extension(&end).ok_or("unknown")?).map_err(|e| e.to_string())?;
                data.clear();
                image.write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png).map_err(|e| e.to_string())?;
                end = "png".into();
            }
            let name = file.file_stem().map_or("file".into(), |n| n.to_string_lossy().replace(['"', '#', '?'], "_"));
            let mut to = assets.join(folder);
            // Several files that belong together get a folder.
            let parts = if end == "gltf" { beside(&data) } else { vec![] };
            if !parts.is_empty() { to = to.join(&name); }
            if to.starts_with(file.parent().unwrap_or(Path::new("/"))) && file.starts_with(assets) { return Ok(file.clone()); }
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            for p in parts {
                let (from, there) = (file.parent().unwrap_or(Path::new(".")).join(&p), to.join(&p));
                if there.exists() { continue; }
                if let Some(f) = there.parent() { fs::create_dir_all(f).map_err(|e| e.to_string())?; }
                fs::copy(&from, &there).map_err(|e| format!("needs {p}: {e}"))?;
            }
            let there = place(&to, &name, &end, &data);
            if !there.exists() { fs::write(&there, &data).map_err(|e| e.to_string())?; }
            Ok(there)
        };
        match one() {
            Err(e) => wrong.push(format!("{shown}: {e}")),
            Ok(there) => {
                let path = there.strip_prefix(assets).unwrap_or(&there).to_string_lossy().replace('\\', "/");
                match folder { "objects" => things.push(Thing::Model(path)), "textures" => things.push(Thing::Picture(path)), "sounds" => things.push(Thing::Sound(path)), "materials" => things.push(Thing::Material(there.file_stem().unwrap().to_string_lossy().into_owned())), _ => {} }
            }
        }
    }
    (things, wrong)
}

fn take(world: &mut World, files: &[PathBuf]) -> String {
    let assets = world.resource::<Engine>().assets.clone();
    let (things, wrong) = bring(&assets, files);
    let mut editor = world.resource_mut::<Editor>();
    if let Some(first) = things.first() {
        editor.browser.tab = match first { Thing::Model(_) => Tab::Models, Thing::Picture(_) => Tab::Pictures, Thing::Sound(_) => Tab::Sounds, _ => Tab::Materials };
        editor.browser.find(if things.len() == 1 { crate::short_name(match first { Thing::Model(n) | Thing::Picture(n) | Thing::Sound(n) | Thing::Material(n) => n, _ => "" }) } else { String::new() });
        // One new thing is wanted in the level, most likely.
        if things.len() == 1 && !matches!(first, Thing::Material(_)) { editor.start_placing(first.clone()); }
    }
    let good = files.len().max(things.len()) - wrong.len().min(files.len());
    match (things.len(), wrong.is_empty()) {
        (1, true) => "It is here. Click where it shall be".into(),
        (n, true) if n > 0 => format!("{n} files are in the browser below"),
        (_, true) if good > 0 => "Copied".into(),
        (0, false) => wrong.join(". "),
        (n, _) => format!("{n} files are in the browser below. Not: {}", wrong.join(". ")),
    }
}

/// From the clipboard of a file manager: one path on each line.
fn paths(text: &str) -> Vec<PathBuf> {
    let list: Vec<PathBuf> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && *l != "copy" && *l != "cut").map(|l| {
        let Some(l) = l.strip_prefix("file://") else { return PathBuf::from(l) };
        let (mut out, bytes, mut i) = (Vec::new(), l.as_bytes(), 0);
        while i < bytes.len() {
            if bytes[i] == b'%' && let Some(b) = l.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(b); i += 3; } else { out.push(bytes[i]); i += 1; }
        }
        PathBuf::from(String::from_utf8_lossy(&out).into_owned())
    }).collect();
    if list.iter().all(|p| p.is_absolute() && p.exists()) { list } else { vec![] }
}

/// Files that are dropped on the window. They arrive one by one.
pub fn dropped(mut files: MessageReader<FileDragAndDrop>, mut editor: ResMut<Editor>, mut hold: Local<(Vec<PathBuf>, u8)>) {
    for f in files.read() { if let FileDragAndDrop::DroppedFile { path_buf, .. } = f { hold.0.push(path_buf.clone()); hold.1 = 3; } }
    if hold.0.is_empty() { return; }
    hold.1 = hold.1.saturating_sub(1);
    if hold.1 == 0 { let all = std::mem::take(&mut hold.0); editor.later(move |world| take(world, &all)); }
}

pub fn draw(editor: &mut Editor, ctx: &egui::Context) {
    let pasted: Vec<PathBuf> = if ctx.memory(|m| m.focused().is_some()) { vec![] } else { ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Paste(t) = e { Some(paths(t)) } else { None }).flatten().collect()) };
    if !pasted.is_empty() { editor.later(move |world| take(world, &pasted)); }
    let Some(at) = editor.picker.at.clone() else { return };
    let (mut go, mut done, mut keep) = (None, false, true);
    let closed = egui::Modal::new("bring in".into()).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.strong("Bring in files");
        ui.weak("Models (.glb, .gltf), pictures, sounds (.ogg, .wav), fonts. They are copied into the project. Dropping files on the window or pasting them does the same");
        ui.horizontal_wrapped(|ui| {
            if let Some(h) = std::env::home_dir() {
                if ui.button("Home").clicked() { go = Some(h.clone()); }
                for n in ["Downloads", "Documents", "Pictures", "Music", "Desktop"] { let p = h.join(n); if p.is_dir() && ui.button(n).clicked() { go = Some(p); } }
            }
            ui.separator();
            if let Some(up) = at.parent() && ui.button("⏶ Up").clicked() { go = Some(up.into()); }
        });
        ui.label(at.display().to_string());
        let mut list: Vec<(bool, String, PathBuf)> = fs::read_dir(&at).into_iter().flatten().flatten().map(|f| (!f.path().is_dir(), f.file_name().to_string_lossy().into_owned(), f.path())).filter(|f| !f.1.starts_with('.') && (!f.0 || home(&ending(&f.2)).is_some())).collect();
        list.sort_by_key(|f| (f.0, f.1.to_lowercase()));
        egui::ScrollArea::vertical().max_height(320.0).min_scrolled_height(320.0).auto_shrink(false).show(ui, |ui| {
            if list.is_empty() { ui.weak("Nothing here that can be used"); }
            for (file, name, path) in &list {
                let on = editor.picker.picked.contains(path);
                let r = ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| ui.selectable_label(on, if *file { name.clone() } else { format!("🗀 {name}") })).inner;
                if !file { if r.clicked() { go = Some(path.clone()); } continue; }
                if r.clicked() { if on { editor.picker.picked.retain(|p| p != path); } else { editor.picker.picked.push(path.clone()); } }
                if r.double_clicked() { editor.picker.picked = vec![path.clone()]; done = true; }
            }
        });
        ui.horizontal(|ui| {
            let n = editor.picker.picked.len();
            done |= ui.add_enabled(n > 0, egui::Button::new(if n > 1 { format!("Bring in {n} files") } else { "Bring in".into() })).clicked();
            keep = !ui.button("Cancel").clicked();
        });
    }).should_close();
    if let Some(p) = go { editor.picker.at = Some(p); }
    if done { let all = std::mem::take(&mut editor.picker.picked); editor.later(move |world| take(world, &all)); }
    if done || closed || !keep { editor.picker.last = editor.picker.at.take(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_find_their_place() {
        let base = std::env::temp_dir().join(format!("stillwood_bring_{}", std::process::id()));
        let (from, assets) = (base.join("my files"), base.join("assets"));
        fs::create_dir_all(from.join("deep/tex")).unwrap();
        fs::write(from.join("Chair.GLB"), b"one").unwrap();
        fs::write(from.join("deep/ship.gltf"), br#"{"buffers":[{"uri":"ship.bin"}],"images":[{"uri" : "tex/hull%20a.png"},{"uri":"data:xx"}]}"#).unwrap();
        fs::write(from.join("deep/ship.bin"), b"b").unwrap();
        fs::write(from.join("deep/tex/hull a.png"), b"p").unwrap();
        fs::write(from.join("song.mp3"), b"x").unwrap();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 8, 7, 255])).save(from.join("leaf.bmp")).unwrap();
        let (things, wrong) = bring(&assets, &[from.join("Chair.GLB"), from.join("deep/ship.gltf"), from.join("song.mp3"), from.join("leaf.bmp")]);
        assert_eq!(things, [Thing::Model("objects/Chair.glb".into()), Thing::Model("objects/ship/ship.gltf".into()), Thing::Picture("textures/leaf.png".into())]);
        assert!(assets.join("objects/ship/tex/hull a.png").exists() && assets.join("objects/ship/ship.bin").exists());
        assert!(wrong.len() == 1 && wrong[0].contains("ogg"), "{wrong:?}");
        // The same file again is no second one, another of that name is.
        bring(&assets, &[from.join("Chair.GLB")]);
        assert_eq!(fs::read_dir(assets.join("objects")).unwrap().count(), 2);
        fs::write(from.join("Chair.GLB"), b"two").unwrap();
        assert_eq!(bring(&assets, &[from.join("Chair.GLB")]).0, [Thing::Model("objects/Chair 2.glb".into())]);
        assert_eq!(fs::read(assets.join("objects/Chair.glb")).unwrap(), b"one");
        let url = format!("copy\nfile://{}", from.join("Chair.GLB").display().to_string().replace(' ', "%20"));
        assert_eq!(paths(&url), [from.join("Chair.GLB")]);
        assert!(paths("just some words").is_empty());
        fs::remove_dir_all(base).unwrap();
    }
}
