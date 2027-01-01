//! The command line.
use bevy::prelude::*;
use std::path::PathBuf;
use stillwood::{capture::{Action, Motion, Task}, prelude::*};

#[derive(Resource, Clone, Debug)]
pub struct Options {
    /// Changes to the engine's settings, applied on top of the settings file.
    pub changes: Vec<(String, String)>,
    pub preset: Option<Preset>,
    /// Settings file. Without one, the usual file is used, or none for unattended runs.
    pub file: Option<PathBuf>,
    /// Another level file than the usual one.
    pub level: Option<PathBuf>,
    pub size: (u32, u32),
    pub view: usize,
    pub style: Style,
    pub task: Option<Task>,
}

const USAGE: &str = "\
realistic_bevy [--style photo|anime] [--quality low|medium|high|ultra] [--set KEY=VALUE]... [--settings FILE] [--level FILE] [--size WxH] [--view 0-5]
               [--bench [--seconds N]] [--shot FILE.png] [--script 'Escape;click 200 300;wait 1;shot a.png']
               [--motion DIR [--steps N] [--stride METRES] [--samples N] [--from 0-1]]

Settings for --set, with their defaults:
";

fn fail(message: &str) -> ! {
    eprintln!("{message}\n\n{USAGE}{}", Settings::default().to_text());
    std::process::exit(2)
}

fn number<T: std::str::FromStr>(arg: &str, value: String) -> T {
    value.parse().unwrap_or_else(|_| fail(&format!("{arg} needs a number")))
}

impl Options {
    pub fn from_args() -> Self {
        let mut o = Self { changes: Vec::new(), preset: None, file: None, level: None, size: (1920, 1080), view: 0, style: Style::Photo, task: None };
        let (mut motion, mut seconds) = (Motion::default(), 30.0);
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || args.next().unwrap_or_else(|| fail(&format!("{arg} needs a value")));
            match arg.as_str() {
                "--quality" => {
                    let name = value();
                    o.preset = Some(Preset::from_name(&name).unwrap_or_else(|| fail(&format!("unknown quality '{name}'"))));
                }
                "--style" => o.style = match value().as_str() {
                    "photo" => Style::Photo,
                    "anime" => Style::Anime,
                    other => fail(&format!("unknown style '{other}', expected photo or anime")),
                },
                "--set" => {
                    let text = value();
                    let (k, v) = text.split_once('=').unwrap_or_else(|| fail("--set takes KEY=VALUE"));
                    if let Err(e) = Settings::default().set(k, v) { fail(&e); }
                    o.changes.push((k.into(), v.into()));
                }
                "--size" => {
                    let text = value();
                    o.size = text.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                        .unwrap_or_else(|| fail(&format!("bad size '{text}', expected e.g. 1920x1080")));
                }
                "--settings" => o.file = Some(value().into()),
                "--level" => o.level = Some(value().into()),
                "--view" => o.view = number(&arg, value()),
                "--bench" => o.task = Some(Task::Bench { seconds }),
                "--seconds" => seconds = number(&arg, value()),
                "--shot" => o.task = Some(Task::Shot { file: value().into() }),
                "--script" => o.task = Some(Task::Script(Action::parse(&value()).unwrap_or_else(|e| fail(&e)))),
                "--motion" => { motion.folder = value().into(); o.task = Some(Task::Motion(motion.clone())); }
                "--steps" => motion.steps = number(&arg, value()),
                "--stride" => motion.stride = number(&arg, value()),
                "--samples" => motion.samples = number::<u32>(&arg, value()).max(1),
                "--from" => motion.from = number(&arg, value()),
                "--help" | "-h" => { println!("{USAGE}{}", Settings::default().to_text()); std::process::exit(0) }
                _ => fail(&format!("unknown option '{arg}'")),
            }
        }
        // The details may come in any order.
        match &mut o.task {
            Some(Task::Bench { seconds: s }) => *s = seconds,
            Some(Task::Motion(m)) => *m = motion,
            _ => {}
        }
        o
    }

    pub fn apply(&self, settings: &mut Settings) {
        if let Some(p) = self.preset { settings.apply(p); }
        for (k, v) in &self.changes { settings.set(k, v).expect("checked while reading"); }
    }
}
