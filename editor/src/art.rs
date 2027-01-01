//! Pictures to begin a flat game with. They are drawn here, dot by dot, and written into the game as ordinary files that
//! can be painted over.
use std::path::Path;

type Dot = [u8; 4];
const NONE: Dot = [0; 4];
const fn c(r: u8, g: u8, b: u8) -> Dot { [r, g, b, 255] }
const INK: Dot = c(34, 32, 52);
const EARTH: Dot = c(143, 92, 62);
const SOIL: Dot = c(112, 68, 52);
const GRASS: Dot = c(106, 180, 62);
const MOSS: Dot = c(64, 138, 74);
const STONE: Dot = c(132, 140, 158);
const SLATE: Dot = c(98, 104, 126);
const LIGHT: Dot = c(178, 188, 202);
const SAND: Dot = c(222, 190, 128);
const DUNE: Dot = c(196, 160, 100);
const WOOD: Dot = c(168, 116, 66);
const BARK: Dot = c(120, 78, 48);
const GOLD: Dot = c(250, 206, 62);
const AMBER: Dot = c(214, 142, 40);
const SNOW: Dot = c(240, 244, 250);
const ROSE: Dot = c(222, 72, 92);
const WINE: Dot = c(160, 40, 66);
const SEA: Dot = c(76, 142, 222);
const DEEP: Dot = c(54, 108, 188);

struct Sheet { w: usize, h: usize, dots: Vec<Dot> }
impl Sheet {
    fn new(w: usize, h: usize) -> Self { Self { w, h, dots: vec![NONE; w * h] } }
    fn set(&mut self, x: i32, y: i32, d: Dot) { if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h { self.dots[y as usize * self.w + x as usize] = d; } }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, d: Dot) { for b in y..y + h { for a in x..x + w { self.set(a, b, d); } } }
    /// A filled box with a line around it.
    fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, d: Dot) { self.rect(x, y, w, h, INK); self.rect(x + 1, y + 1, w - 2, h - 2, d); }
    fn oval(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, d: Dot) {
        for y in (cy - ry) as i32 - 1..=(cy + ry) as i32 + 1 { for x in (cx - rx) as i32 - 1..=(cx + rx) as i32 + 1 {
            let (a, b) = ((x as f32 + 0.5 - cx) / rx.max(0.1), (y as f32 + 0.5 - cy) / ry.max(0.1));
            if a * a + b * b <= 1.0 { self.set(x, y, d); }
        } }
    }
    fn letters(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (j, row) in rows.iter().enumerate() { for (i, l) in row.chars().enumerate() {
            let d = match l {
                'k' => INK, 'h' => c(110, 62, 48), 's' => c(240, 198, 158), 'r' => ROSE, 'R' => WINE, 'b' => c(84, 120, 226), 'B' => c(58, 66, 132), 'g' => GRASS, 'G' => MOSS, 'w' => SNOW,
                'y' => GOLD, 'Y' => AMBER, 'o' => WOOD, 'O' => BARK, 'c' => LIGHT, 'd' => STONE, 'D' => SLATE, _ => continue,
            };
            self.set(x + i as i32, y + j as i32, d);
        } }
    }
    fn save(&self, file: &Path) -> Result<(), String> {
        let bytes: Vec<u8> = self.dots.iter().flatten().copied().collect();
        image::save_buffer(file, &bytes, self.w as u32, self.h as u32, image::ColorType::Rgba8).map_err(|e| format!("could not write {}: {e}", file.display()))
    }
}
/// The same for the same place, in every run.
fn noise(x: i32, y: i32) -> u32 { let mut n = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263); n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177); n ^ (n >> 16) }

const SIDE: [&str; 12] = ["................", ".....kkkkkk.....", "....khhhhhhk....", "...khhhhhhhhk...", "...khhhsssssk...", "...khhsskskssk..", "...khhsssssssk..", "....khsssssskk..", ".....krrrrrk....", "....kbbbbbbk....", "....kbbssbbk....", "....kbbbbbbk...."];
const FRONT: [&str; 12] = ["................", ".....kkkkkk.....", "....khhhhhhk....", "...khhhhhhhhk...", "...khhsssshhk...", "...khsksskshk...", "...khsssssshk...", "....kssssssk....", ".....krrrrk.....", "....kbbbbbbk....", "...ksbbbbbbsk...", "....kbbbbbbk...."];
const BACK: [&str; 12] = ["................", ".....kkkkkk.....", "....khhhhhhk....", "...khhhhhhhhk...", "...khhhhhhhhk...", "...khhhhhhhhk...", "...khhhhhhhhk...", "....khhhhhhk....", ".....krrrrk.....", "....kbbbbbbk....", "...ksbbbbbbsk...", "....kbbbbbbk...."];
type Legs = [&'static str; 4];
const STAND: Legs = ["....kBBBBBBk....", "....kBBkkBBk....", "....kBBkkBBk....", "....kkkkkkkkk..."];
const STRIDE: Legs = ["....kBBBBBBk....", "...kBBBkBBBk....", "..kBBkk.kBBk....", "..kkkk...kkkk..."];
const PASS: Legs = ["....kBBBBBBk....", "....kBBBBBk.....", ".....kBBBk......", ".....kkkkkk....."];
const OTHER: Legs = ["....kBBBBBBk....", "....kBBBkBBBk...", "...kBBk..kBBk...", "...kkkkk..kkkk.."];
const TUCK: Legs = ["....kBBBBBBk....", "...kBBBkkBBBk...", "...kkkkk.kkkkk..", "................"];
const SPREAD: Legs = ["....kBBBBBBk....", "...kBBk.kBBk....", "..kBBk...kBBk...", "..kkkk....kkkk.."];
const LEFT: Legs = ["....kBBBBBBk....", "....kBBkkBBk....", "....kBBkkkkk....", "....kkkk........"];
const RIGHT: Legs = ["....kBBBBBBk....", "....kBBkkBBk....", "....kkkkkBBk....", "........kkkk...."];

fn figure(s: &mut Sheet, column: i32, row: i32, body: &[&str], legs: &Legs, low: i32) { s.letters(column * 16, row * 16 + 12, legs); s.letters(column * 16, row * 16 + low, body); }

fn hero() -> Sheet {
    let mut s = Sheet::new(128, 16);
    for (i, (legs, low)) in [(&STAND, 0), (&STAND, 1), (&STRIDE, 0), (&PASS, 1), (&OTHER, 0), (&PASS, 1), (&TUCK, 0), (&SPREAD, 0)].into_iter().enumerate() { figure(&mut s, i as i32, 0, &SIDE, legs, low); }
    s
}
fn hero_above() -> Sheet {
    let mut s = Sheet::new(64, 48);
    for (row, body, steps) in [(0, &SIDE, [&STAND, &STRIDE, &STAND, &OTHER]), (1, &FRONT, [&STAND, &LEFT, &STAND, &RIGHT]), (2, &BACK, [&STAND, &LEFT, &STAND, &RIGHT])] {
        for (i, legs) in steps.into_iter().enumerate() { figure(&mut s, i as i32, row, body, legs, (i % 2) as i32); }
    }
    s
}
fn slime() -> Sheet {
    let mut s = Sheet::new(64, 16);
    for (i, (rx, ry)) in [(7.0, 5.5), (7.4, 5.0), (7.9, 4.2), (7.4, 5.0)].into_iter().enumerate() {
        let (x, y) = (i as f32 * 16.0 + 8.0, 16.0 - ry);
        s.oval(x, y, rx, ry, INK);
        s.oval(x, y, rx - 1.0, ry - 1.0, c(120, 84, 200));
        s.oval(x - 0.5, y - 0.8, rx - 2.5, ry - 2.2, c(152, 116, 226));
        for e in [0.0, 4.0] { s.rect((x + e) as i32 - 1, y as i32 - 2, 2, 2, SNOW); s.set((x + e) as i32, y as i32 - 1, INK); }
    }
    s
}
fn coin() -> Sheet {
    let mut s = Sheet::new(64, 16);
    for (i, r) in [6.0, 4.0, 1.5, 4.0].into_iter().enumerate() {
        let x = i as f32 * 16.0 + 8.0;
        s.oval(x, 8.0, r + 0.5, 6.5, INK);
        s.oval(x, 8.0, (r - 0.5f32).max(0.6), 5.5, GOLD);
        if r > 3.0 { s.oval(x, 8.0, r - 2.4, 3.4, AMBER); s.oval(x - 0.5, 7.5, (r - 3.2f32).max(0.7), 2.6, GOLD); s.rect((x - r * 0.45) as i32, 4, 1, 3, SNOW); }
    }
    s
}
fn heart() -> Sheet {
    let mut s = Sheet::new(16, 16);
    s.letters(1, 2, &["..kkk...kkk...", ".krrrk.krrrk..", "krwwrrkrrrrrk.", "krwrrrrrrrrrk.", "krrrrrrrrrrrk.", "krrrrrrrrrrRk.", ".krrrrrrrrRk..", "..krrrrrrRk...", "...krrrrRk....", "....krrRk.....", ".....kRk......", "......k......."]);
    s
}

/// One of nine tiles that make a block of any size: `i` and `j` from 0 to 2, for left or top, middle, right or bottom.
fn block(s: &mut Sheet, at: (i32, i32), (i, j): (i32, i32), body: Dot, dark: Dot, top: Option<(Dot, Dot)>) {
    let (x, y) = (at.0 * 16, at.1 * 16);
    for b in 0..16 { for a in 0..16 {
        let n = noise(a + i * 16 + at.0 * 7, b + j * 16) % 23;
        s.set(x + a, y + b, if n == 0 || n == 1 && noise(a + 1, b) % 2 == 0 { dark } else { body });
    } }
    if let Some((fresh, shade)) = top && j == 0 {
        for a in 0..16 { let deep = 4 + (noise(a / 2 + i * 8, at.0) % 3) as i32; s.rect(x + a, y, 1, deep, fresh); s.set(x + a, y + deep, shade); }
        s.rect(x, y + 1, 16, 1, c(fresh[0].saturating_add(40), fresh[1].saturating_add(30), fresh[2].saturating_add(30)));
    }
    let line = |s: &mut Sheet, a: i32, b: i32, w: i32, h: i32| s.rect(x + a, y + b, w, h, INK);
    if j == 0 { line(s, 0, 0, 16, 1); }
    if j == 2 { line(s, 0, 15, 16, 1); }
    if i == 0 { line(s, 0, 0, 1, 16); }
    if i == 2 { line(s, 15, 0, 1, 16); }
    // Round corners.
    for (ci, cj, a, b) in [(0, 0, 0, 0), (2, 0, 15, 0), (0, 2, 0, 15), (2, 2, 15, 15)] {
        if (i, j) == (ci, cj) { s.set(x + a, y + b, NONE); s.set(x + a + if a == 0 { 1 } else { -1 }, y + b + if b == 0 { 1 } else { -1 }, INK); }
    }
}
/// Ground seen from above, with the other ground around it.
fn patch(s: &mut Sheet, at: (i32, i32), (i, j): (i32, i32), inner: (Dot, Dot), outer: (Dot, Dot), line: Dot) {
    let (x, y) = (at.0 * 16, at.1 * 16);
    for b in 0..16 { for a in 0..16 {
        let (ga, gb) = (i * 16 + a, j * 16 + b);
        let wave = (noise(ga / 3 + gb / 3 * 5, 9) % 2) as i32;
        let edge = [(i == 0, a), (i == 2, 15 - a), (j == 0, b), (j == 2, 15 - b)].into_iter().filter(|e| e.0).map(|e| e.1).min().unwrap_or(16) - 3 - wave;
        let both = if edge < 0 { outer } else { inner };
        s.set(x + a, y + b, if edge == 0 { line } else if noise(ga, gb) % 19 == 0 { both.1 } else { both.0 });
    } }
}

fn tiles() -> Sheet {
    let mut s = Sheet::new(128, 128);
    for j in 0..3 { for i in 0..3 {
        block(&mut s, (i, j), (i, j), EARTH, SOIL, Some((GRASS, MOSS)));
        block(&mut s, (3 + i, j), (i, j), STONE, SLATE, Some((LIGHT, SLATE)));
        patch(&mut s, (i, 3 + j), (i, j), (SAND, DUNE), (GRASS, MOSS), DUNE);
        patch(&mut s, (3 + i, 3 + j), (i, j), (SEA, DEEP), (GRASS, MOSS), c(196, 226, 250));
    } }
    let full = |s: &mut Sheet, at: i32, a: Dot, b: Dot| for y in 0..16 { for x in 0..16 { s.set(at % 8 * 16 + x, at / 8 * 16 + y, if noise(x + at, y) % 17 == 0 { b } else { a }); } };
    let at = |t: i32| (t % 8 * 16, t / 8 * 16);
    // 6: a plank to stand on. 7: bricks. 14: ice. 15: sand. 22 and 23: water with and without waves.
    let (x, y) = at(6); s.boxed(x, y, 16, 6, WOOD); s.rect(x, y + 1, 16, 1, c(204, 156, 100)); s.rect(x + 5, y + 2, 1, 3, BARK); s.rect(x + 11, y + 2, 1, 3, BARK); s.rect(x, y + 1, 1, 4, WOOD); s.rect(x + 15, y + 1, 1, 4, WOOD);
    let (x, y) = at(7); s.rect(x, y, 16, 16, c(120, 52, 48));
    for r in 0..4 { let off = if r % 2 == 0 { 0 } else { 4 }; for k in -1..3 { let from = (k * 8 + off).max(0); let to = (k * 8 + off + 7).min(16); if to > from { s.rect(x + from, y + r * 4, to - from, 3, c(186, 88, 70)); s.rect(x + from, y + r * 4, to - from, 1, c(212, 116, 92)); } } }
    full(&mut s, 14, c(176, 220, 246), c(226, 244, 255)); let (x, y) = at(14); s.rect(x, y, 16, 2, SNOW); for k in 0..4 { s.set(x + 4 + k, y + 9 - k, SNOW); s.set(x + 10 + k, y + 13 - k, SNOW); }
    full(&mut s, 15, SAND, DUNE);
    full(&mut s, 23, DEEP, SEA); full(&mut s, 22, DEEP, SEA); let (x, y) = at(22); s.rect(x, y, 16, 3, NONE); for k in 0..16 { let h = if k / 4 % 2 == 0 { 2 } else { 3 }; s.rect(x + k, y + h, 1, 2, c(196, 226, 250)); }
    // Seen from above. 30 and 31: grass. 38: flagstones. 39: boards. 46: a hedge. 47: a wall.
    full(&mut s, 30, GRASS, MOSS); full(&mut s, 31, GRASS, MOSS); let (x, y) = at(31); for (a, b, d) in [(3, 4, SNOW), (11, 3, ROSE), (7, 10, GOLD), (13, 12, SNOW)] { s.rect(x + a, y + b, 2, 2, d); s.set(x + a, y + b, GOLD); }
    full(&mut s, 38, STONE, SLATE); let (x, y) = at(38); for (a, b, w, h) in [(0, 7, 16, 1), (0, 15, 16, 1), (7, 0, 1, 8), (12, 8, 1, 8), (3, 8, 1, 8)] { s.rect(x + a, y + b, w, h, SLATE); }
    full(&mut s, 39, WOOD, BARK); let (x, y) = at(39); for b in [3, 7, 11, 15] { s.rect(x, y + b, 16, 1, BARK); }
    let (x, y) = at(46); s.boxed(x, y, 16, 16, MOSS); for k in 0..40 { let n = noise(k, 77); s.rect(x + 1 + (n % 13) as i32, y + 1 + (n / 16 % 13) as i32, 2, 1, GRASS); }
    let (x, y) = at(47); s.rect(x, y, 16, 16, SLATE); s.rect(x, y, 16, 9, LIGHT); s.rect(x, y + 9, 16, 1, INK); for (a, b) in [(4, 10), (11, 10), (7, 13), (14, 13), (1, 13)] { s.rect(x + a, y + b, 1, 3, INK); } s.rect(x, y + 12, 16, 1, INK);
    // Things. 48: spikes, 49: a crate, 50: a flower, 51: grass, 52: a gate, 53: a lever, 54: a flag, 55: a way out.
    let (x, y) = at(48); for k in 0..4 { for h in 0..9 { let w = (9 - h) / 3; s.rect(x + k * 4 + 2 - w, y + 7 + 8 - h, w * 2, 1, if h > 6 { SNOW } else { LIGHT }); s.set(x + k * 4 + 2 - w, y + 15 - h, SLATE); } }
    let (x, y) = at(49); s.boxed(x, y, 16, 16, WOOD); s.rect(x + 3, y + 3, 10, 10, BARK); for k in 0..10 { s.rect(x + 3 + k, y + 3 + k, 1, 1, WOOD); s.rect(x + 12 - k, y + 3 + k, 1, 1, WOOD); } for (a, b) in [(2, 2), (13, 2), (2, 13), (13, 13)] { s.set(x + a, y + b, INK); }
    let (x, y) = at(50); s.rect(x + 7, y + 8, 1, 8, MOSS); s.rect(x + 5, y + 11, 2, 1, GRASS); s.oval(x as f32 + 7.5, y as f32 + 5.5, 3.6, 3.6, ROSE); s.rect(x + 7, y + 5, 2, 2, GOLD);
    let (x, y) = at(51); for (a, h) in [(2, 4), (4, 7), (6, 5), (9, 8), (11, 5), (13, 3)] { s.rect(x + a, y + 16 - h, 1, h, if h > 5 { GRASS } else { MOSS }); }
    let (x, y) = at(52); s.boxed(x + 2, y, 12, 16, BARK); for k in [4, 7, 10] { s.rect(x + k, y + 1, 2, 14, WOOD); } s.rect(x + 3, y + 4, 10, 1, SLATE); s.rect(x + 3, y + 11, 10, 1, SLATE);
    let (x, y) = at(53); s.boxed(x + 3, y + 11, 10, 5, STONE); for k in 0..8 { s.rect(x + 7 - k / 2, y + 11 - k, 2, 1, BARK); } s.oval(x as f32 + 4.5, y as f32 + 3.5, 2.2, 2.2, ROSE);
    let (x, y) = at(54); s.rect(x + 3, y, 2, 16, BARK); s.rect(x + 3, y, 1, 16, WOOD); for k in 0..8 { s.rect(x + 5, y + 1 + k, 9 - (k - 4i32).abs().min(4) / 2 * 2, 1, if k < 4 { GRASS } else { MOSS }); }
    let (x, y) = at(55); s.oval(x as f32 + 8.0, y as f32 + 8.0, 7.0, 8.0, INK); s.rect(x + 1, y + 8, 14, 8, INK); s.oval(x as f32 + 8.0, y as f32 + 8.0, 5.6, 6.6, c(106, 74, 190)); s.rect(x + 3, y + 8, 10, 8, c(106, 74, 190)); s.oval(x as f32 + 8.0, y as f32 + 9.5, 3.4, 4.6, c(190, 160, 250)); s.oval(x as f32 + 8.0, y as f32 + 10.0, 1.6, 2.6, SNOW);
    // 56: a sign, 57: a bush, 58: a rock, 59: a mushroom, 60: a fence, 61: a chest, 62: a key, 63: a torch.
    let (x, y) = at(56); s.rect(x + 7, y + 9, 2, 7, BARK); s.boxed(x + 1, y + 2, 14, 8, WOOD); s.rect(x + 4, y + 4, 8, 1, BARK); s.rect(x + 4, y + 7, 6, 1, BARK);
    let (x, y) = at(57); s.oval(x as f32 + 8.0, y as f32 + 11.0, 7.8, 5.4, INK); s.oval(x as f32 + 8.0, y as f32 + 11.0, 6.8, 4.4, MOSS); s.oval(x as f32 + 6.0, y as f32 + 9.5, 3.6, 2.2, GRASS); for (a, b) in [(4, 11), (10, 9), (12, 12)] { s.rect(x + a, y + b, 2, 2, ROSE); }
    let (x, y) = at(58); s.oval(x as f32 + 8.0, y as f32 + 11.0, 7.0, 5.0, INK); s.oval(x as f32 + 8.0, y as f32 + 11.0, 6.0, 4.0, STONE); s.oval(x as f32 + 6.5, y as f32 + 9.5, 3.0, 1.6, LIGHT);
    let (x, y) = at(59); s.boxed(x + 5, y + 8, 6, 8, SNOW); s.oval(x as f32 + 8.0, y as f32 + 7.0, 7.4, 5.4, INK); s.oval(x as f32 + 8.0, y as f32 + 7.0, 6.4, 4.4, ROSE); s.rect(x + 4, y + 5, 2, 2, SNOW); s.rect(x + 9, y + 4, 3, 2, SNOW); s.rect(x + 1, y + 10, 14, 1, INK); s.rect(x + 1, y + 11, 4, 2, NONE); s.rect(x + 11, y + 11, 4, 2, NONE);
    let (x, y) = at(60); for a in [2, 11] { s.boxed(x + a, y + 3, 4, 13, WOOD); } for b in [6, 11] { s.rect(x, y + b, 16, 2, WOOD); s.rect(x, y + b + 2, 16, 1, BARK); }
    let (x, y) = at(61); s.boxed(x + 1, y + 4, 14, 12, WOOD); s.rect(x + 2, y + 8, 12, 1, INK); s.rect(x + 2, y + 5, 12, 1, c(204, 156, 100)); s.boxed(x + 6, y + 7, 4, 4, GOLD); s.rect(x + 3, y + 5, 1, 10, AMBER); s.rect(x + 12, y + 5, 1, 10, AMBER);
    let (x, y) = at(62); s.oval(x as f32 + 5.0, y as f32 + 8.0, 4.0, 4.0, GOLD); s.oval(x as f32 + 5.0, y as f32 + 8.0, 1.6, 1.6, NONE); s.rect(x + 8, y + 7, 7, 2, GOLD); s.rect(x + 11, y + 9, 1, 2, GOLD); s.rect(x + 14, y + 9, 1, 3, GOLD); s.rect(x + 8, y + 9, 3, 1, AMBER);
    let (x, y) = at(63); s.rect(x + 7, y + 8, 2, 8, BARK); s.oval(x as f32 + 8.0, y as f32 + 5.0, 3.2, 4.6, c(240, 120, 50)); s.oval(x as f32 + 8.0, y as f32 + 6.0, 1.8, 2.8, GOLD);
    s
}

/// Two rows of hills. The left side goes on where the right one ends.
fn hills() -> Sheet {
    let (w, h) = (320, 128);
    let mut s = Sheet::new(w, h);
    let turn = |x: i32, n: f32, p: f32| (x as f32 / w as f32 * std::f32::consts::TAU * n + p).sin();
    for x in 0..w as i32 {
        let far = 46.0 - turn(x, 2.0, 0.6) * 16.0 - turn(x, 5.0, 2.0) * 7.0;
        let near = 82.0 - turn(x, 3.0, 2.4) * 11.0 - turn(x, 7.0, 0.3) * 4.0;
        for y in 0..h as i32 {
            if y >= near as i32 { s.set(x, y, if y < near as i32 + 3 { c(128, 196, 122) } else { c(102, 172, 112) }); }
            else if y >= far as i32 { s.set(x, y, if y < far as i32 + 3 { c(158, 208, 206) } else { c(132, 188, 192) }); }
        }
    }
    s
}

/// Write those that are not there yet. What someone has painted over stays.
pub fn write(assets: &Path) -> Result<(), String> {
    let folder = assets.join(stillwood_kit::flat::ready::FOLDER);
    std::fs::create_dir_all(&folder).map_err(|e| format!("could not make {}: {e}", folder.display()))?;
    for (name, draw) in [("hero", hero as fn() -> Sheet), ("hero_above", hero_above), ("slime", slime), ("coin", coin), ("heart", heart), ("tiles", tiles), ("hills", hills)] {
        let file = folder.join(format!("{name}.png"));
        if !file.exists() { draw().save(&file)?; }
    }
    Ok(())
}

/// The letters that screens are written in. Those of the engine itself know no accents.
pub const FONT: &str = "fonts/Ubuntu-Light.ttf";
pub fn write_font(assets: &Path) -> Result<(), String> {
    let file = assets.join(FONT);
    if file.exists() { return Ok(()); }
    std::fs::create_dir_all(assets.join("fonts")).and_then(|_| std::fs::write(&file, epaint_default_fonts::UBUNTU_LIGHT)).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    // Its licence has to go along.
    std::fs::write(assets.join("fonts/Ubuntu-Light licence.txt"), concat!("Ubuntu-Light.ttf: Copyright 2010-2011 Canonical Ltd.\n\n", include_str!("UFL.txt"))).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_fit_their_frames() {
        for rows in [&SIDE, &FRONT, &BACK] { for r in rows { assert_eq!(r.len(), 16, "{r}"); } }
        for legs in [STAND, STRIDE, PASS, OTHER, TUCK, SPREAD, LEFT, RIGHT] { for r in legs { assert_eq!(r.len(), 16, "{r}"); } }
    }
    #[test]
    fn hills_go_on_at_the_sides() {
        let s = hills();
        let top = |x: usize| (0..s.h).find(|y| s.dots[y * s.w + x] != NONE).unwrap() as i32;
        assert!((top(0) - top(s.w - 1)).abs() <= 2);
    }
    #[test]
    fn what_is_there_stays() {
        let folder = std::env::temp_dir().join(format!("stillwood_art_{}", std::process::id()));
        write(&folder).unwrap();
        let file = folder.join("textures/starter/coin.png");
        assert_eq!(image::image_dimensions(&file).unwrap(), (64, 16));
        std::fs::write(&file, "mine").unwrap();
        write(&folder).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"mine");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
