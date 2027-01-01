//! The start screen. The asset folder of a program is fixed once it runs, so a project opens in a new one.
use crate::project::{self, Project};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use std::path::PathBuf;
use stillwood_editor::LevelKind;

#[derive(Resource)]
struct Form { kind: LevelKind, name: String, folder: String, open: String, recent: Vec<PathBuf>, error: String }

const KINDS: [(LevelKind, &str, &str); 4] = [(LevelKind::Deep, "3D", "3d"), (LevelKind::Adventure, "3D adventure", "adventure"), (LevelKind::Side, "2D, from the side", "side"), (LevelKind::Above, "2D, from above", "above")];

pub fn run() {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    App::new().add_plugins((DefaultPlugins.set(WindowPlugin { primary_window: Some(Window { title: "Stillwood Studio".into(), resolution: bevy::window::WindowResolution::new(720, 520), ..default() }), ..default() }), EguiPlugin::default()))
        .insert_resource(ClearColor(Color::srgb(0.1, 0.105, 0.115)))
        .insert_resource(Form { kind: LevelKind::Deep, name: "My game".into(), folder: PathBuf::from(home).join("Games").to_string_lossy().into(), open: String::new(), recent: project::recent(), error: String::new() })
        .add_systems(Startup, |mut commands: Commands| { commands.spawn(Camera2d); })
        .add_systems(EguiPrimaryContextPass, draw).run();
}

fn draw(mut contexts: EguiContexts, mut form: ResMut<Form>, mut exit: MessageWriter<AppExit>) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let form = &mut *form;
    let mut chosen = None;
    egui::Window::new("welcome").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([600.0, 420.0]).show(&ctx, |ui| {
        ui.heading("Stillwood Studio");
        ui.add_space(8.0);
        ui.strong("New project");
        for (text, value) in [("Name", &mut form.name), ("Inside the folder", &mut form.folder)] {
            ui.horizontal(|ui| {
                ui.add_sized([120.0, 20.0], egui::Label::new(text).halign(egui::Align::Min));
                ui.add(egui::TextEdit::singleline(value).desired_width(420.0));
            });
        }
        ui.horizontal(|ui| {
            ui.add_sized([120.0, 20.0], egui::Label::new("Kind").halign(egui::Align::Min));
            for (kind, name, _) in KINDS { ui.radio_value(&mut form.kind, kind, name); }
        });
        if ui.add_enabled(stillwood::graph::good_name(&form.name), egui::Button::new("Create")).clicked() {
            match Project::create(&PathBuf::from(&form.folder).join(form.name.trim()), form.name.trim()) { Ok(p) => chosen = Some(p.root), Err(e) => form.error = e }
        }
        ui.separator();
        ui.strong("Open a project");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut form.open).hint_text("Folder").desired_width(470.0));
            if ui.button("Open").clicked() { chosen = Some(form.open.trim().into()); }
        });
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| for p in &form.recent {
            if ui.button(format!("{}   {}", p.file_name().map_or("".into(), |n| n.to_string_lossy()), p.display())).clicked() { chosen = Some(p.clone()); }
        });
        if !form.error.is_empty() { ui.colored_label(egui::Color32::from_rgb(255, 120, 100), &form.error); }
    });
    if let Some(folder) = chosen {
        // It only matters for a project that has no level yet.
        let kind = KINDS.iter().find(|k| k.0 == form.kind).map_or("3d", |k| k.2);
        let started = Project::open(&folder).and_then(|p| std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(p.root).args(["--kind", kind]).spawn()).map_err(|e| e.to_string()));
        match started { Ok(_) => { exit.write(AppExit::Success); } Err(e) => form.error = e }
    }
    Ok(())
}
