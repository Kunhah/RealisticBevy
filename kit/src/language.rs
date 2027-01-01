//! Games in several languages. Each is a table in `assets/languages`, such as `Deutsch.csv`, with the words as the game has
//! them and the translation beside them. Words are translated at the last moment before they are drawn, wherever they come
//! from: screens, talks, the bag, the settings, or your own `Text`.
use crate::{boxes::Boxes, items::Book, logic::{Say, Signal, Usable}, region::part, screen::{self, Screen}, script::Script, sheet::Sheet, talk::Talk};
use bevy::{prelude::*, ui::UiSystems, world_serialization::DynamicEntity};
use std::{collections::BTreeMap, path::PathBuf};
use stillwood::{level, prelude::*};

/// The name of a language in itself, its code, and its number on Windows.
pub const KNOWN: [(&str, &str, u16); 14] = [
    ("English", "en", 0x09), ("Deutsch", "de", 0x07), ("Español", "es", 0x0a), ("Français", "fr", 0x0c), ("Português", "pt", 0x16), ("Italiano", "it", 0x10), ("Nederlands", "nl", 0x13), ("Polski", "pl", 0x15),
    ("Türkçe", "tr", 0x1f), ("Русский", "ru", 0x19), ("Українська", "uk", 0x22), ("日本語", "ja", 0x11), ("한국어", "ko", 0x12), ("中文", "zh", 0x04),
];
/// What the windows of the kit say, in English, German, Spanish, French and Portuguese.
const OWN: [[&str; 5]; 69] = [
    ["Open", "Öffnen", "Abrir", "Ouvrir", "Abrir"], ["Take {n} {item}", "{n} {item} nehmen", "Coger {n} {item}", "Prendre {n} {item}", "Pegar {n} {item}"], ["Take {item}", "{item} nehmen", "Coger {item}", "Prendre {item}", "Pegar {item}"],
    ["Buy at {who}", "Kaufen: {who}", "Comprar: {who}", "Acheter : {who}", "Comprar: {who}"], ["Work at the {place}", "Arbeiten: {place}", "Trabajar: {place}", "Travailler : {place}", "Trabalhar: {place}"], ["Talk to {who}", "Mit {who} sprechen", "Hablar con {who}", "Parler à {who}", "Falar com {who}"],
    ["Get in", "Einsteigen", "Subir", "Monter", "Entrar"], ["Get on", "Aufsteigen", "Subir", "Monter", "Subir"], ["Get off", "Absteigen", "Bajar", "Descendre", "Descer"], ["Mount", "Aufsitzen", "Montar", "Monter", "Montar"],
    ["You are well already", "Dir geht es schon gut", "Ya estás bien", "Tu vas déjà bien", "Você já está bem"], ["Locked. It needs: {item}", "Verschlossen. Nötig: {item}", "Cerrado. Hace falta: {item}", "Fermé. Il faut : {item}", "Trancado. Precisa de: {item}"], ["Empty", "Leer", "Vacío", "Vide", "Vazio"],
    ["Not enough coins", "Nicht genug Münzen", "No hay monedas suficientes", "Pas assez de pièces", "Moedas insuficientes"], ["Nothing yet", "Noch nichts", "Nada todavía", "Rien pour l'instant", "Nada ainda"], ["Bag", "Tasche", "Bolsa", "Sac", "Bolsa"],
    ["Put away", "Wegstecken", "Guardar", "Ranger", "Guardar"], ["Take in hand", "In die Hand", "Empuñar", "Prendre en main", "Empunhar"], ["Take off", "Ablegen", "Quitar", "Enlever", "Tirar"], ["Wear", "Anlegen", "Poner", "Porter", "Vestir"], ["Use", "Benutzen", "Usar", "Utiliser", "Usar"], ["Drop", "Fallen lassen", "Soltar", "Lâcher", "Largar"],
    ["Sell for {n}", "Für {n} verkaufen", "Vender por {n}", "Vendre pour {n}", "Vender por {n}"], ["Buy for {n}", "Für {n} kaufen", "Comprar por {n}", "Acheter pour {n}", "Comprar por {n}"], ["Costs {n}", "Kostet {n}", "Cuesta {n}", "Coûte {n}", "Custa {n}"], ["({n} left)", "(noch {n})", "(quedan {n})", "(reste {n})", "(restam {n})"],
    ["You have nothing that is wanted here", "Du hast nichts, was hier gebraucht wird", "No tienes nada que interese aquí", "Tu n'as rien qui intéresse ici", "Você não tem nada que interesse aqui"], ["Sold out", "Ausverkauft", "Agotado", "Épuisé", "Esgotado"], ["Buy", "Kaufen", "Comprar", "Acheter", "Comprar"], ["Sell", "Verkaufen", "Vender", "Vendre", "Vender"],
    ["Make", "Herstellen", "Fabricar", "Fabriquer", "Fabricar"], ["Missing", "Fehlt", "Falta", "Manque", "Falta"], ["Nothing can be made here", "Hier lässt sich nichts herstellen", "Aquí no se puede fabricar nada", "On ne peut rien fabriquer ici", "Nada pode ser feito aqui"],
    ["New quest: {quest}", "Neue Aufgabe: {quest}", "Nueva misión: {quest}", "Nouvelle quête : {quest}", "Nova missão: {quest}"], ["Quest failed: {quest}", "Aufgabe gescheitert: {quest}", "Misión fallida: {quest}", "Quête échouée : {quest}", "Missão falhou: {quest}"], ["Quest done: {quest}", "Aufgabe erfüllt: {quest}", "Misión cumplida: {quest}", "Quête accomplie : {quest}", "Missão cumprida: {quest}"],
    ["Quests", "Aufgaben", "Misiones", "Quêtes", "Missões"], ["No quests yet", "Noch keine Aufgaben", "Aún no hay misiones", "Pas encore de quêtes", "Ainda não há missões"], ["(done)", "(erfüllt)", "(cumplida)", "(accomplie)", "(cumprida)"], ["(failed)", "(gescheitert)", "(fallida)", "(échouée)", "(falhou)"], ["You", "Du", "Tú", "Toi", "Você"],
    ["No {item} left", "{item}: nichts mehr da", "No queda: {item}", "Plus de : {item}", "Acabou: {item}"], ["Saved", "Gespeichert", "Guardado", "Sauvegardé", "Salvo"], ["Loaded", "Geladen", "Cargado", "Chargé", "Carregado"], ["Yes", "Ja", "Sí", "Oui", "Sim"], ["No", "Nein", "No", "Non", "Não"],
    ["Play", "Spielen", "Jugar", "Jouer", "Jogar"], ["Continue", "Weiter", "Continuar", "Continuer", "Continuar"], ["Go on", "Weiter", "Continuar", "Continuer", "Continuar"], ["New game", "Neues Spiel", "Nueva partida", "Nouvelle partie", "Novo jogo"], ["Settings", "Einstellungen", "Ajustes", "Réglages", "Configurações"], ["Quit", "Beenden", "Salir", "Quitter", "Sair"], ["Save", "Speichern", "Guardar", "Sauvegarder", "Salvar"], ["Load", "Laden", "Cargar", "Charger", "Carregar"], ["Back", "Zurück", "Atrás", "Retour", "Voltar"],
    ["Language", "Sprache", "Idioma", "Langue", "Idioma"], ["Language: {language}", "Sprache: {language}", "Idioma: {language}", "Langue : {language}", "Idioma: {language}"], ["Shop", "Laden", "Tienda", "Boutique", "Loja"], ["Trader", "Händler", "Mercader", "Marchand", "Mercador"], ["Forge", "Schmiede", "Forja", "Forge", "Forja"],
    ["Harm {much}", "Schaden {much}", "Daño {much}", "Dégâts {much}", "Dano {much}"], ["{much} a second", "{much} je Sekunde", "{much} por segundo", "{much} par seconde", "{much} por segundo"], ["Needs {item}", "Braucht {item}", "Necesita {item}", "Demande {item}", "Precisa de {item}"], ["Takes away {much}%", "Hält {much}% ab", "Quita un {much}%", "Arrête {much}%", "Tira {much}%"], ["Health +{much}", "Leben +{much}", "Vida +{much}", "Vie +{much}", "Vida +{much}"],
    // Things of the starter set, the last ones here.
    ["coins", "Münzen", "monedas", "pièces", "moedas"], ["Sword", "Schwert", "Espada", "Épée", "Espada"], ["Health potion", "Heiltrank", "Poción de vida", "Potion de soin", "Poção de vida"], ["Bow", "Bogen", "Arco", "Arc", "Arco"],
];
const OWN_IN: [&str; 5] = ["English", "Deutsch", "Español", "Français", "Português"];

/// A translation, as it is in its file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Language { pub name: String, pub words: BTreeMap<String, String>, /** A font with its letters, for all texts. Without one, texts in the plain font get `FULL`, as the plain one has no accents. */ pub font: String }
/// Comes with new projects.
const FULL: &str = "fonts/Ubuntu-Light.ttf";
/// The row of a table that names the font.
const FONT: &str = "~font";

/// Words with places for others, such as "Take {item}".
#[derive(Clone, Debug)]
struct Pattern { between: Vec<String>, names: Vec<String>, to: String }
impl Pattern {
    fn read(from: &str, to: &str) -> Option<Self> {
        let (mut between, mut names, mut rest) = (Vec::new(), Vec::new(), from);
        while let Some((before, after)) = rest.split_once('{') { let (name, after) = after.split_once('}')?; between.push(before.to_string()); names.push(name.to_string()); rest = after; }
        between.push(rest.to_string());
        // A place alone would fit everything.
        (!names.is_empty() && between.iter().any(|b| b.chars().any(char::is_alphabetic) || b.contains('('))).then(|| Self { between, names, to: to.into() })
    }
    /// What stands in the places of this text.
    fn fits<'a>(&self, text: &'a str) -> Option<Vec<&'a str>> {
        let mut rest = text.strip_prefix(self.between[0].as_str())?;
        let mut out = Vec::new();
        for (i, b) in self.between.iter().enumerate().skip(1) {
            let last = i + 1 == self.between.len();
            let at = if last { if b.is_empty() { rest.len() } else { rest.len().checked_sub(b.len()).filter(|_| rest.ends_with(b.as_str()))? } } else { rest.find(b.as_str())? };
            if at == 0 { return None; }
            out.push(&rest[..at]);
            rest = &rest[at + b.len()..];
        }
        Some(out)
    }
}
/// A language made ready for use.
#[derive(Clone, Debug, Default)]
pub struct Table { exact: bevy::platform::collections::HashMap<String, String>, patterns: Vec<Pattern> }
impl Table {
    pub fn new(l: &Language) -> Self {
        let mut t = Self::default();
        // What is in the file counts before what the kit brings.
        let own = OWN_IN.iter().position(|n| *n == l.name).filter(|i| *i > 0).into_iter().flat_map(|i| OWN.iter().map(move |w| (w[0], w[i])));
        for (from, to) in l.words.iter().map(|(a, b)| (a.as_str(), b.as_str())).filter(|w| !w.1.trim().is_empty()).chain(own) {
            if from.contains('{') { t.patterns.extend(Pattern::read(from, to)); }
            t.exact.entry(from.trim().to_string()).or_insert_with(|| to.to_string());
        }
        // The longest words first: "Take {n} {item}" before "Take {item}".
        t.patterns.sort_by_key(|p| std::cmp::Reverse((p.between.iter().map(String::len).sum::<usize>(), p.names.len())));
        t
    }
    /// None if nothing of it is known.
    pub fn say(&self, text: &str) -> Option<String> { self.go(text, 0) }
    fn go(&self, text: &str, deep: u32) -> Option<String> {
        let core = text.trim();
        if core.is_empty() || deep > 6 || !core.chars().any(char::is_alphabetic) { return None; }
        let around = |new: String| { let at = text.find(core).unwrap_or(0); format!("{}{new}{}", &text[..at], &text[at + core.len()..]) };
        if let Some(t) = self.exact.get(core).filter(|_| !core.contains('{')) { return Some(around(t.clone())); }
        for p in &self.patterns {
            let Some(found) = p.fits(core) else { continue };
            // "Take 3 Herb" is not "Take" with something called "3 Herb".
            if p.names.iter().zip(&found).any(|(n, f)| matches!(n.as_str(), "n") && f.parse::<f64>().is_err()) { continue; }
            let mut out = p.to.clone();
            for (n, f) in p.names.iter().zip(found) { out = out.replace(&format!("{{{n}}}"), &self.go(f, deep + 1).unwrap_or_else(|| f.to_string())); }
            return Some(around(out));
        }
        // Lists, and what the kit writes before and behind: "[E]  Open", "Bow  x3".
        for by in ["\n", "   ", "  ", ", "] {
            if !core.contains(by) { continue; }
            let parts: Vec<(&str, Option<String>)> = core.split(by).map(|p| (p, self.go(p, deep + 1))).collect();
            if parts.iter().any(|p| p.1.is_some()) { return Some(around(parts.into_iter().map(|(p, new)| new.unwrap_or_else(|| p.into())).collect::<Vec<_>>().join(by))); }
        }
        // "Herb 1/2"
        let (first, last) = core.rsplit_once(' ')?;
        if last.chars().all(|c| !c.is_alphabetic()) { return Some(around(format!("{} {last}", self.go(first, deep + 1)?))); }
        None
    }
}

/// All languages of the game, and which one is spoken.
#[derive(Resource, Default)]
pub struct Languages {
    pub list: Vec<Language>,
    /// None is the one the game was written in.
    now: Option<String>,
    table: Option<Table>,
    font: String,
    /// Where the player's choice is kept.
    file: Option<PathBuf>,
    /// Goes up with each change.
    count: u32,
}
impl Languages {
    pub fn now(&self) -> Option<&str> { self.now.as_deref() }
    /// Speak another one, by its name. An unknown name is the language the game was written in.
    pub fn choose(&mut self, name: &str) {
        let l = self.list.iter().find(|l| l.name == name);
        (self.now, self.table, self.font) = (l.map(|l| l.name.clone()), l.map(Table::new), l.map(|l| l.font.clone()).unwrap_or_default());
        self.count += 1;
    }
    /// After words were changed.
    pub fn again(&mut self) { let now = self.now.clone().unwrap_or_default(); self.choose(&now); }
}
/// What the game was written in.
pub fn original(book: &Book) -> &str { if book.language.is_empty() { "English" } else { &book.language } }
/// These words in the language that is spoken now. Texts are translated by themselves; this is for what is shown letter by letter.
pub fn say(world: &World, text: String) -> String { if *world.resource::<State<Mode>>().get() != Mode::Play { return text; } world.get_resource::<Languages>().and_then(|l| l.table.as_ref()?.say(&text)).unwrap_or(text) }

// ---------------------------------------------------------------- files

pub fn folder(world: &World) -> PathBuf { world.get_resource::<Engine>().map_or_else(|| "assets".into(), |e| e.assets.clone()).join("languages") }
pub fn to_csv(l: &Language) -> String {
    let cell = |s: &str| if s.contains([',', '"', '\n', ';']) || s.trim() != s { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    // The mark tells spreadsheets that letters such as ä are meant.
    let mut out = String::from("\u{feff}Original,Translation\n");
    if !l.font.is_empty() { out += &format!("{FONT},{}\n", cell(&l.font)); }
    for (a, b) in &l.words { out += &format!("{},{}\n", cell(a), cell(b)); }
    out
}
/// Also as other spreadsheets write it, with ; or tabs between.
pub fn from_csv(name: &str, text: &str) -> Language {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let by = [',', ';', '\t'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap();
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => { cell.push('"'); it.next(); }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)); }
            c if c == by && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    let mut words: BTreeMap<String, String> = rows.into_iter().skip(1).filter(|r: &Vec<String>| r.len() > 1 && !r[0].trim().is_empty()).map(|mut r| { let b = r.swap_remove(1); (r.swap_remove(0), b) }).collect();
    let font = words.remove(FONT).unwrap_or_default();
    Language { name: name.into(), words, font }
}
pub fn write(world: &World, l: &Language) -> Result<(), String> {
    let (folder, tell) = (folder(world), |e: std::io::Error| format!("could not write the language {}: {e}", l.name));
    std::fs::create_dir_all(&folder).map_err(tell)?;
    let (file, half) = (folder.join(format!("{}.csv", l.name)), folder.join(format!("{}.new", l.name)));
    std::fs::write(&half, to_csv(l)).and_then(|_| std::fs::rename(&half, &file)).map_err(tell)
}
fn read(world: &World) -> Vec<Language> {
    let mut list: Vec<Language> = std::fs::read_dir(folder(world)).into_iter().flatten().flatten().filter_map(|f| {
        let name = f.file_name().to_str()?.strip_suffix(".csv")?.to_string();
        match std::fs::read(f.path()) { Ok(b) => Some(from_csv(&name, &String::from_utf8_lossy(&b))), Err(e) => { error!("could not read {}: {e}", f.path().display()); None } }
    }).collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// What the computer speaks, as a name of `KNOWN`.
fn system() -> Option<&'static str> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" { fn GetUserDefaultUILanguage() -> u16; }
        // It takes nothing and cannot fail.
        let id = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
        KNOWN.iter().find(|k| k.2 == id).map(|k| k.0)
    }
    #[cfg(not(windows))]
    {
        let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty())?;
        KNOWN.iter().find(|k| set.split(['_', '.', '-']).next() == Some(k.1)).map(|k| k.0)
    }
}
fn begin(world: &mut World) {
    let list = read(world);
    let editor = world.contains_resource::<stillwood::EditorPresent>();
    let mut l = world.resource_mut::<Languages>();
    l.list = list;
    // The editor plays in the language that is chosen there.
    if editor { return; }
    let chosen = l.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| t.trim().to_string());
    if let Some(name) = chosen.or_else(|| system().map(String::from)) { l.choose(&name); }
}
/// `language:Deutsch` chooses one, `language:next` the next.
fn hear(mut signals: MessageReader<Signal>, mut l: ResMut<Languages>, editor: Option<Res<stillwood::EditorPresent>>) {
    for s in signals.read() {
        let Some(name) = s.name.strip_prefix("language:") else { continue };
        let name = if name == "next" { let i = l.now.as_ref().and_then(|n| l.list.iter().position(|x| x.name == *n)).map_or(0, |i| i + 1); l.list.get(i).map(|x| x.name.clone()).unwrap_or_default() } else { name.to_string() };
        l.choose(&name);
        if editor.is_none() && let Some(f) = &l.file && let Err(e) = f.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(f, l.now.as_deref().unwrap_or("original"))) { error!("could not write {}: {e}", f.display()); }
    }
}

// ---------------------------------------------------------------- on the screen

/// Texts hold their own words while the game runs, and the translation only while they are laid out and drawn. So nobody who
/// writes or compares them has to know of languages.
#[derive(Component)]
struct Said { own: String, new: String, shown: bool }
trait Words: Component<Mutability = bevy::ecs::component::Mutable> { fn words(&mut self) -> &mut String; }
impl Words for Text { fn words(&mut self) -> &mut String { &mut self.0 } }
impl Words for TextSpan { fn words(&mut self) -> &mut String { &mut self.0 } }

fn translate<T: Words>(mut commands: Commands, l: Res<Languages>, mode: Res<State<Mode>>, mut texts: Query<(Entity, &mut T, Option<&mut Said>)>, mut last: Local<u32>) {
    let table = l.table.as_ref().filter(|_| *mode.get() == Mode::Play);
    let state = if table.is_some() { l.count } else { 0 };
    let again = std::mem::replace(&mut *last, state) != state;
    if table.is_none() && !again { return; }
    for (e, mut t, said) in &mut texts {
        if !again && !t.is_changed() {
            if let Some(mut s) = said && !s.shown { t.bypass_change_detection().words().clone_from(&s.new); s.shown = true; }
            continue;
        }
        match (table.and_then(|x| x.say(t.bypass_change_detection().words())), said) {
            (Some(new), said) => {
                let own = std::mem::replace(t.words(), new.clone());
                if let Some(mut s) = said { *s = Said { own, new, shown: true }; } else { commands.entity(e).try_insert(Said { own, new, shown: true }); }
            }
            (None, Some(_)) => { t.set_changed(); commands.entity(e).try_remove::<Said>(); }
            _ => {}
        }
    }
}
fn restore<T: Words>(mut texts: Query<(&mut T, &mut Said)>) { for (mut t, mut s) in &mut texts { if s.shown { s.shown = false; let t = t.bypass_change_detection().words(); /* Or someone wrote something else meanwhile. */ if *t == s.new { t.clone_from(&s.own); } } } }

/// The font a text has otherwise.
#[derive(Component)]
struct Usual(FontSource);
fn letters(mut commands: Commands, l: Res<Languages>, mode: Res<State<Mode>>, engine: Option<Res<Engine>>, server: Res<AssetServer>, mut texts: Query<(Entity, &mut TextFont, Option<&Usual>)>, (mut last, mut font): (Local<u32>, Local<Option<Handle<Font>>>)) {
    let on = l.table.is_some() && *mode.get() == Mode::Play;
    let state = if on { l.count } else { 0 };
    let again = std::mem::replace(&mut *last, state) != state;
    if again {
        let file = if l.font.is_empty() { FULL } else { &l.font };
        *font = (on && (!l.font.is_empty() || engine.is_some_and(|e| e.assets.join(FULL).exists()))).then(|| server.load(file.to_string()));
        for (e, mut t, usual) in &mut texts { if let Some(u) = usual { t.font = u.0.clone(); commands.entity(e).try_remove::<Usual>(); } }
    }
    let Some(font) = &*font else { return };
    for (e, mut t, _) in &mut texts {
        if !again && !t.is_changed() || t.font == FontSource::Handle(font.clone()) || l.font.is_empty() && t.font != FontSource::default() { continue; }
        let usual = std::mem::replace(&mut t.font, FontSource::Handle(font.clone()));
        commands.entity(e).try_insert(Usual(usual));
    }
}

// ---------------------------------------------------------------- what there is to translate

fn worth(text: &str) -> bool { let mut deep = 0; text.chars().any(|c| { match c { '{' => deep += 1, '}' => deep -= 1, _ => {} } deep == 0 && c.is_alphabetic() }) }
fn in_talk(s: &Sheet, add: &mut dyn FnMut(&str)) {
    for n in &s.nodes { match n.kind.as_str() {
        "Says" => { add(n.get(crate::talk::SPECS, "Text")); let who = n.get(crate::talk::SPECS, "Who"); if who != "me" { add(who); } }
        "Answers" => for f in ["First", "Second", "Third", "Fourth"] { add(n.get(crate::talk::SPECS, f)); },
        _ => {}
    } }
}
fn in_script(s: &Sheet, add: &mut dyn FnMut(&str)) { for n in &s.nodes { if n.kind == "Words" { add(n.get(crate::script::SPECS, "Text")); } } }
fn in_object(o: &DynamicEntity, add: &mut dyn FnMut(&str)) {
    if let Some(s) = part::<Say>(o) { add(&s.text); }
    if let Some(u) = part::<Usable>(o) { add(&u.prompt); }
    if let Some(s) = part::<crate::items::Shop>(o) { add(&s.title); }
    if let Some(w) = part::<crate::items::Workbench>(o) { add(&w.place); }
    if let Some(s) = part::<Script>(o) { in_script(&s.sheet, add); }
    if let Some(t) = part::<Talk>(o) { if t.name.is_empty() { if let Some(n) = part::<Name>(o) { add(crate::foe::kind(&n)); } } else { add(&t.name); } in_talk(&t.sheet, add); }
}
fn in_screen(s: &Screen, add: &mut dyn FnMut(&str)) { fn go(parts: &[screen::Part], add: &mut dyn FnMut(&str)) { for p in parts { add(&p.text); go(&p.parts, add); } } go(&s.parts, add); }

/// All words of the game, each with where it was found first.
pub fn gather(world: &mut World) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut known: std::collections::HashSet<String> = default();
    let mut add = |text: &str, from: &str| { let t = text.trim(); if worth(t) && known.insert(t.into()) { found.push((t.into(), from.into())); } };
    let files = |folder: PathBuf| { let mut l: Vec<(String, String)> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| Some((f.file_name().to_str()?.strip_suffix(".ron")?.to_string(), std::fs::read_to_string(f.path()).ok()?))).collect(); l.sort(); l };
    let assets = world.resource::<Engine>().assets.clone();
    let (registry, server) = (world.resource::<AppTypeRegistry>().clone(), world.resource::<AssetServer>().clone());
    // The open level as it is now, and the others from their files.
    let open = world.resource::<Level>().path.clone();
    let name = open.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut texts = vec![(name.clone(), level::to_text(world))];
    texts.extend(files(world.get_resource::<crate::save::Folders>().map_or_else(|| assets.join("levels"), |f| f.levels.clone())).into_iter().filter(|l| l.0 != name));
    texts.extend(files(assets.join("prefabs")));
    for (from, text) in texts { for o in level::read_text(&registry, &server, &text).unwrap_or_default() { in_object(&o, &mut |t| add(t, &from)); } }
    if let Some(b) = world.get_resource::<Boxes>() { for (name, s) in &b.0 { in_script(s, &mut |t| add(t, name)); } }
    for (from, text) in files(assets.join("screens")) { if let Ok(s) = Screen::read(&text) { in_screen(&s, &mut |t| add(t, &from)); } }
    if let Some(b) = world.get_resource::<Book>() {
        for i in &b.items { add(&i.name, "items"); add(&i.about, "items"); }
        for r in &b.recipes { add(&r.place, "recipes"); }
        for q in &b.quests { add(&q.name, "quests"); add(&q.about, "quests"); for s in &q.steps { add(&s.text, "quests"); } }
    }
    for w in &OWN[..OWN.len() - 4] { add(w[0], "windows"); }
    for e in stillwood::settings::ENTRIES { add(e.label, "settings"); if let stillwood::settings::Control::Choice(options) = e.control { for o in options { add(o.0, "settings"); } } }
    for g in stillwood::settings::Group::ALL { add(g.name(), "settings"); }
    for w in ["Quality preset", "Up/Down: choose   Left/Right: change   Tab: next page   Esc: close", "low", "medium", "high", "ultra", "custom"] { add(w, "settings"); }
    found
}
/// What the kit itself knows for these words.
pub fn ready(language: &str, text: &str) -> Option<&'static str> { let i = OWN_IN.iter().position(|n| *n == language).filter(|i| *i > 0)?; OWN.iter().find(|w| w[0] == text).map(|w| w[i]) }

pub(crate) struct LanguagePlugin { pub file: Option<PathBuf> }
impl Plugin for LanguagePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Languages { file: self.file.clone(), ..default() }).add_systems(Startup, begin).add_systems(Update, hear.after(crate::KitSystems::React))
            .add_systems(First, (restore::<Text>, restore::<TextSpan>)).add_systems(PostUpdate, (translate::<Text>, translate::<TextSpan>, letters).before(UiSystems::Prepare));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn german() -> Table { Table::new(&Language { name: "Deutsch".into(), words: [("Herb", "Kraut"), ("Find 3 herbs: {item:Herb} of 3", "Finde 3 Kräuter: {item:Herb} von 3"), ("Bow", "Langbogen"), ("Not done", "")].map(|(a, b)| (a.to_string(), b.to_string())).into(), ..default() }) }
    #[test]
    fn words_are_found_in_what_is_shown() {
        let t = german();
        for (from, to) in [
            ("Herb", "Kraut"), ("[E]  Take Herb", "[E]  Kraut nehmen"), ("Take 3 Herb", "3 Kraut nehmen"), ("Find 3 herbs: 2 of 3", "Finde 3 Kräuter: 2 von 3"), (">  Find 3 herbs: 0 of 3", ">  Finde 3 Kräuter: 0 von 3"), ("Bow  x3", "Langbogen  x3"), ("Herb 1/2,   Bow 0/1", "Kraut 1/2,   Langbogen 0/1"),
            ("Bow  (3 left)", "Langbogen  (noch 3)"), ("Talk to Trader", "Mit Händler sprechen"), ("Unknown\n   Herb", "Unknown\n   Kraut"), (" Yes ", " Ja "),
        ] { assert_eq!(t.say(from).as_deref(), Some(to), "{from}"); }
        for text in ["Something else", "12", "", "Not done"] { assert_eq!(t.say(text), None, "{text}"); }
    }
    #[test]
    fn tables_survive_spreadsheets() {
        let l = Language { name: "Deutsch".into(), words: [("Hello, you", "Hallo, du"), ("He said \"no\"", "Er sagte \"nein\""), ("Two\nlines", "Zwei\nZeilen"), ("Plain", "ä")].map(|(a, b)| (a.to_string(), b.to_string())).into(), font: "fonts/A.ttf".into() };
        assert_eq!(from_csv("Deutsch", &to_csv(&l)), l);
        let other = from_csv("x", "Original;Translation\r\nHello;Hallo\r\n\"a;b\";c\r\n");
        assert_eq!(other.words.into_iter().collect::<Vec<_>>(), [("Hello".to_string(), "Hallo".to_string()), ("a;b".into(), "c".into())]);
        assert!(!worth("{coins}") && !worth("12 / 3") && worth("{coins} coins"));
    }
}
