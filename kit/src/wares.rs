//! How items look without a model of their own: simple shapes that are built here, and small pictures of them for bags
//! and shops. Whatever is held has its grip at the middle. Blades point up, along +Y, guns and bows ahead, along +Z.
use crate::mesh::Builder;
use bevy::{asset::RenderAssetUsages, mesh::VertexAttributeValues, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[reflect(Default)]
pub enum Ware { #[default] Box, Sword, Dagger, Axe, Hammer, Spear, Staff, Bow, Pistol, Rifle, Launcher, Shield, Armor, Helmet, Potion, Food, Key, Coin, Gem, Scroll, Arrow, Bullets, Ore, Wood, Herb }
impl Ware {
    pub const ALL: [Self; 25] = [Self::Box, Self::Sword, Self::Dagger, Self::Axe, Self::Hammer, Self::Spear, Self::Staff, Self::Bow, Self::Pistol, Self::Rifle, Self::Launcher, Self::Shield, Self::Armor, Self::Helmet, Self::Potion, Self::Food, Self::Key, Self::Coin, Self::Gem, Self::Scroll, Self::Arrow, Self::Bullets, Self::Ore, Self::Wood, Self::Herb];
    /// Points ahead instead of up.
    pub fn aims(self) -> bool { matches!(self, Self::Bow | Self::Pistol | Self::Rifle | Self::Launcher) }
    /// From the grip to the end, in metres.
    pub fn length(self) -> f32 { match self { Self::Sword => 0.95, Self::Dagger => 0.35, Self::Axe | Self::Hammer => 0.7, Self::Spear => 1.3, Self::Staff => 1.0, Self::Pistol => 0.24, Self::Rifle => 0.75, Self::Launcher => 0.8, Self::Bow => 0.2, _ => 0.2 } }

    pub fn build(self, color: Color) -> Builder {
        let mut b = Builder::default();
        let (steel, wood, dark, gold) = (Color::srgb(0.72, 0.74, 0.78), Color::srgb(0.36, 0.23, 0.13), Color::srgb(0.09, 0.09, 0.1), Color::srgb(0.85, 0.65, 0.25));
        let v = Vec3::new;
        let rod = |b: &mut Builder, from: Vec3, to: Vec3, r: f32, c: Color| ends(b, &[from, to], &[r, r], 10, c);
        // A flat blade with an edge on both sides: rows of half width and height.
        let blade = |b: &mut Builder, rows: &[(f32, f32)], thick: f32, c: Color| for w in rows.windows(2) {
            let ((ya, a), (yb, z)) = (w[0], w[1]);
            for s in [1.0, -1.0] {
                let (p, q, r, t) = (v(0.0, ya, a * s), v(0.0, yb, z * s), v(thick, yb, 0.0), v(thick, ya, 0.0));
                let (rr, tt) = (r * v(-1.0, 1.0, 1.0), t * v(-1.0, 1.0, 1.0));
                if s > 0.0 { b.face(&[t, r, q, p], c); b.face(&[p, q, rr, tt], c); } else { b.face(&[p, q, r, t], c); b.face(&[tt, rr, q, p], c); }
            }
        };
        match self {
            Self::Box => { b.block(v(-0.16, 0.0, -0.12), v(0.16, 0.2, 0.12), color); b.block(v(-0.165, 0.085, -0.125), v(0.165, 0.115, 0.125), dark); }
            Self::Sword => { blade(&mut b, &[(0.1, 0.028), (0.82, 0.022), (0.95, 0.0)], 0.006, steel); b.block(v(-0.015, 0.075, -0.1), v(0.015, 0.1, 0.1), gold); rod(&mut b, v(0.0, -0.1, 0.0), v(0.0, 0.08, 0.0), 0.014, color); ends(&mut b, &[v(0.0, -0.13, 0.0), v(0.0, -0.11, 0.0), v(0.0, -0.09, 0.0)], &[0.012, 0.024, 0.012], 8, gold); }
            Self::Dagger => { blade(&mut b, &[(0.06, 0.022), (0.24, 0.018), (0.35, 0.0)], 0.005, steel); b.block(v(-0.012, 0.045, -0.05), v(0.012, 0.062, 0.05), gold); rod(&mut b, v(0.0, -0.07, 0.0), v(0.0, 0.05, 0.0), 0.014, color); }
            Self::Axe => { rod(&mut b, v(0.0, -0.18, 0.0), v(0.0, 0.7, 0.0), 0.016, wood); for s in [1.0] { let (a, c, d, e) = (v(0.018, 0.66, 0.0), v(0.004, 0.74, 0.2 * s), v(0.004, 0.44, 0.19 * s), v(0.018, 0.55, 0.0)); let m = |p: Vec3| p * v(-1.0, 1.0, 1.0); b.face(&[a, c, d, e], steel); b.face(&[m(e), m(d), m(c), m(a)], steel); b.face(&[a, m(a), m(c), c], steel); b.face(&[m(e), e, d, m(d)], steel); b.face(&[c, m(c), m(d), d], color); } b.block(v(-0.025, 0.54, -0.05), v(0.025, 0.67, 0.02), dark); }
            Self::Hammer => { rod(&mut b, v(0.0, -0.18, 0.0), v(0.0, 0.7, 0.0), 0.017, wood); b.block(v(-0.06, 0.6, -0.12), v(0.06, 0.74, 0.12), color); b.block(v(-0.065, 0.63, -0.13), v(0.065, 0.71, -0.12), steel); b.block(v(-0.065, 0.63, 0.12), v(0.065, 0.71, 0.13), steel); }
            Self::Spear => { rod(&mut b, v(0.0, -0.7, 0.0), v(0.0, 1.1, 0.0), 0.014, wood); blade(&mut b, &[(1.08, 0.01), (1.14, 0.032), (1.32, 0.0)], 0.007, steel); b.block(v(-0.02, 1.05, -0.02), v(0.02, 1.09, 0.02), color); }
            Self::Staff => { rod(&mut b, v(0.0, -0.75, 0.0), v(0.0, 0.85, 0.0), 0.017, wood); for i in 0..4 { let a = i as f32 * TAU / 4.0; let o = v(a.cos(), 0.0, a.sin()); ends(&mut b, &[v(0.0, 0.83, 0.0), v(0.0, 0.9, 0.0) + o * 0.05, v(0.0, 0.98, 0.0) + o * 0.05, v(0.0, 1.04, 0.0) + o * 0.02], &[0.012, 0.011, 0.009, 0.003], 6, gold); } ball(&mut b, v(0.0, 0.94, 0.0), 0.04, color); }
            Self::Bow => {
                let points: Vec<Vec3> = (0..=14).map(|i| { let t = i as f32 / 7.0 - 1.0; v(0.0, t * 0.6, 0.05 - 0.2 * t * t) }).collect();
                let r: Vec<f32> = (0..=14).map(|i| 0.016 - (i as f32 / 7.0 - 1.0).abs() * 0.009).collect();
                ends(&mut b, &points, &r, 8, color);
                rod(&mut b, points[0], points[14], 0.002, Color::srgb(0.85, 0.82, 0.75));
            }
            Self::Pistol => { b.block(v(-0.016, 0.03, -0.05), v(0.016, 0.075, 0.2), color); rod(&mut b, v(0.0, 0.055, 0.2), v(0.0, 0.055, 0.225), 0.01, dark); b.stick(v(0.0, 0.035, -0.02), v(0.0, -0.08, -0.05), Vec2::new(0.03, 0.05), Vec3::Z, dark); b.block(v(-0.005, 0.0, 0.03), v(0.005, 0.006, 0.08), dark); b.block(v(-0.003, 0.075, 0.18), v(0.003, 0.084, 0.19), dark); }
            Self::Rifle => { b.block(v(-0.022, 0.03, -0.12), v(0.022, 0.1, 0.25), color); rod(&mut b, v(0.0, 0.075, 0.25), v(0.0, 0.075, 0.72), 0.011, dark); b.block(v(-0.02, 0.045, 0.25), v(0.02, 0.09, 0.5), wood); b.stick(v(0.0, 0.05, -0.1), v(0.0, 0.0, -0.38), Vec2::new(0.035, 0.09), Vec3::Y, wood); b.stick(v(0.0, 0.04, -0.03), v(0.0, -0.07, -0.07), Vec2::new(0.03, 0.045), Vec3::Z, dark); b.stick(v(0.0, 0.03, 0.12), v(0.0, -0.11, 0.15), Vec2::new(0.025, 0.05), Vec3::Z, dark); b.block(v(-0.004, 0.1, 0.02), v(0.004, 0.125, 0.06), dark); }
            Self::Launcher => { rod(&mut b, v(0.0, 0.08, -0.35), v(0.0, 0.08, 0.75), 0.05, color); rod(&mut b, v(0.0, 0.08, 0.7), v(0.0, 0.08, 0.78), 0.06, dark); rod(&mut b, v(0.0, 0.08, -0.42), v(0.0, 0.08, -0.33), 0.06, dark); b.stick(v(0.0, 0.04, 0.0), v(0.0, -0.08, -0.04), Vec2::new(0.03, 0.045), Vec3::Z, dark); b.stick(v(0.0, 0.04, 0.25), v(0.0, -0.07, 0.25), Vec2::new(0.03, 0.04), Vec3::Z, dark); }
            Self::Shield => {
                let row = |y: f32, w: f32| [v(-w, y, 0.0), v(-w * 0.5, y, 0.05), v(0.0, y, 0.07), v(w * 0.5, y, 0.05), v(w, y, 0.0)];
                let rows = [row(0.3, 0.22), row(0.1, 0.23), row(-0.12, 0.18), row(-0.34, 0.01)];
                for r in rows.windows(2) { for i in 0..4 { let f = [r[1][i], r[1][i + 1], r[0][i + 1], r[0][i]]; b.face(&f, if i == 1 || i == 2 { color } else { steel }); b.face(&[f[3], f[2], f[1], f[0]].map(|p| p - Vec3::Z * 0.008), wood); } }
                ball(&mut b, v(0.0, 0.08, 0.075), 0.04, gold);
            }
            Self::Armor => { b.block(v(-0.18, 0.0, -0.1), v(0.18, 0.42, 0.1), color); b.block(v(-0.27, 0.32, -0.08), v(-0.17, 0.44, 0.08), steel); b.block(v(0.17, 0.32, -0.08), v(0.27, 0.44, 0.08), steel); b.block(v(-0.185, 0.04, -0.105), v(0.185, 0.08, 0.105), dark); b.block(v(-0.02, 0.1, 0.1), v(0.02, 0.4, 0.115), gold); }
            Self::Helmet => { ends(&mut b, &[v(0.0, 0.0, 0.0), v(0.0, 0.12, 0.0), v(0.0, 0.2, 0.0), v(0.0, 0.25, 0.0), v(0.0, 0.265, 0.0)], &[0.125, 0.13, 0.11, 0.06, 0.01], 14, color); b.block(v(-0.09, 0.07, 0.09), v(0.09, 0.1, 0.135), dark); b.block(v(-0.012, 0.0, 0.1), v(0.012, 0.24, 0.142), steel); }
            Self::Potion => { ends(&mut b, &[v(0.0, 0.0, 0.0), v(0.0, 0.02, 0.0), v(0.0, 0.08, 0.0), v(0.0, 0.13, 0.0), v(0.0, 0.16, 0.0)], &[0.05, 0.07, 0.075, 0.045, 0.024], 14, color); rod(&mut b, v(0.0, 0.16, 0.0), v(0.0, 0.2, 0.0), 0.022, Color::srgb(0.75, 0.82, 0.85)); rod(&mut b, v(0.0, 0.2, 0.0), v(0.0, 0.23, 0.0), 0.018, wood); }
            Self::Food => { ball(&mut b, v(0.0, 0.07, 0.0), 0.075, color); rod(&mut b, v(0.0, 0.135, 0.0), v(0.012, 0.18, 0.0), 0.005, wood); b.face(&[v(0.01, 0.16, 0.0), v(0.045, 0.165, 0.02), v(0.07, 0.185, 0.0), v(0.04, 0.18, -0.02)], Color::srgb(0.25, 0.5, 0.15)); b.face(&[v(0.04, 0.18, -0.02), v(0.07, 0.185, 0.0), v(0.045, 0.165, 0.02), v(0.01, 0.16, 0.0)], Color::srgb(0.25, 0.5, 0.15)); }
            Self::Key => { let ring: Vec<Vec3> = (0..14).map(|i| { let a = i as f32 / 14.0 * TAU; v(a.sin() * 0.045, 0.2 + a.cos() * 0.045, 0.0) }).collect(); b.tube(&ring, |_| 0.01, 8, true, color); rod(&mut b, v(0.0, 0.0, 0.0), v(0.0, 0.155, 0.0), 0.01, color); b.block(v(0.0, 0.005, -0.006), v(0.05, 0.025, 0.006), color); b.block(v(0.0, 0.04, -0.006), v(0.038, 0.058, 0.006), color); }
            Self::Coin => { ends(&mut b, &[v(0.0, 0.08, -0.01), v(0.0, 0.08, 0.01)], &[0.08, 0.08], 20, color); ends(&mut b, &[v(0.0, 0.08, -0.013), v(0.0, 0.08, 0.013)], &[0.05, 0.05], 20, gold); }
            Self::Gem => { let (top, mid, low) = (0.14, 0.1, 0.0); let p = |r: f32, y: f32, i: usize| { let a = i as f32 / 8.0 * TAU; v(a.cos() * r, y, a.sin() * r) }; let light = color.mix(&Color::WHITE, 0.25); for i in 0..8 { b.face(&[p(0.07, mid, i), p(0.045, top, i), p(0.045, top, i + 1), p(0.07, mid, i + 1)], if i % 2 == 0 { color } else { light }); b.face(&[p(0.07, mid, i + 1), v(0.0, low, 0.0), p(0.07, mid, i)], if i % 2 == 0 { light } else { color }); } b.face(&(0..8).rev().map(|i| p(0.045, top, i)).collect::<Vec<_>>(), light); }
            Self::Scroll => { rod(&mut b, v(-0.13, 0.04, 0.0), v(0.13, 0.04, 0.0), 0.032, Color::srgb(0.85, 0.78, 0.6)); for s in [-1.0, 1.0] { rod(&mut b, v(0.13 * s, 0.04, 0.0), v(0.16 * s, 0.04, 0.0), 0.014, wood); } b.block(v(-0.02, 0.005, -0.035), v(0.02, 0.075, 0.035), color); }
            Self::Arrow => { for i in 0..3 { let x = (i as f32 - 1.0) * 0.03; rod(&mut b, v(x, 0.0, 0.0), v(x, 0.5, 0.0), 0.005, wood); ends(&mut b, &[v(x, 0.5, 0.0), v(x, 0.56, 0.0)], &[0.014, 0.0005], 6, steel); for t in 0..2 { let o = if t == 0 { v(0.016, 0.0, 0.0) } else { v(0.0, 0.0, 0.016) }; let q = [v(x, 0.02, 0.0) - o, v(x, 0.02, 0.0) + o, v(x, 0.11, 0.0) + o, v(x, 0.11, 0.0) - o]; b.face(&q, color); b.face(&[q[3], q[2], q[1], q[0]], color); } } }
            Self::Bullets => for i in 0..5 { let (x, z) = ((i % 3) as f32 * 0.04 - 0.04, (i / 3) as f32 * 0.04 + if i / 3 == 1 { 0.0 } else { -0.02 }); let x = if i / 3 == 1 { x + 0.02 } else { x }; rod(&mut b, v(x, 0.0, z), v(x, 0.07, z), 0.015, gold); ends(&mut b, &[v(x, 0.07, z), v(x, 0.09, z), v(x, 0.105, z)], &[0.014, 0.01, 0.002], 8, color); },
            Self::Ore => for (i, (at, r)) in [(v(0.0, 0.07, 0.0), 0.09), (v(0.09, 0.05, 0.04), 0.06), (v(-0.07, 0.045, 0.05), 0.055)].into_iter().enumerate() { rough(&mut b, at, r, i as u32, Color::srgb(0.32, 0.31, 0.3), color); },
            Self::Wood => for (i, p) in [v(0.0, 0.05, -0.055), v(0.0, 0.05, 0.055), v(0.0, 0.14, 0.0)].into_iter().enumerate() { let o = Vec3::X * (0.2 + i as f32 * 0.01); rod(&mut b, p - o, p + o, 0.05, color); rod(&mut b, p - o * 1.01, p + o * 1.01, 0.04, Color::srgb(0.75, 0.58, 0.38)); },
            Self::Herb => for i in 0..7 { let a = i as f32 * 2.4; let o = v(a.cos(), 0.0, a.sin()); let h = 0.12 + (i % 3) as f32 * 0.04; let (p, q, t) = (o * 0.01, o * 0.045 + Vec3::Y * h * 0.6, o * 0.09 + Vec3::Y * h); let s = o.cross(Vec3::Y) * 0.018; for f in [[p - s * 0.3, p + s * 0.3, q + s, q - s], [q - s, q + s, t, t]] { b.face(&f, color); b.face(&[f[3], f[2], f[1], f[0]], color); } if i % 3 == 0 { ball(&mut b, t, 0.014, Color::srgb(0.9, 0.5, 0.65)); } },
        }
        b
    }
}

/// A round body along points with its ends closed.
pub(crate) fn ends(b: &mut Builder, points: &[Vec3], r: &[f32], sides: u32, color: Color) {
    b.tube(points, |i| r[i], sides, false, color);
    let n = points.len();
    let side = (points[1] - points[0]).normalize_or(Vec3::Z).any_orthonormal_vector();
    for (i, out) in [(0, points[0] - points[1]), (n - 1, points[n - 1] - points[n - 2])] {
        if r[i] < 0.001 { continue; }
        let out = out.normalize_or(Vec3::Y);
        let side = (side - out * side.dot(out)).normalize_or(out.any_orthonormal_vector());
        let other = out.cross(side);
        b.face(&(0..sides).map(|k| { let a = k as f32 / sides as f32 * TAU; points[i] + (side * a.cos() + other * a.sin()) * r[i] }).collect::<Vec<_>>(), color);
    }
}
pub(crate) fn ball(b: &mut Builder, at: Vec3, r: f32, color: Color) { egg(b, at, Vec3::splat(r), color); }
/// A ball with a radius for each side.
pub(crate) fn egg(b: &mut Builder, at: Vec3, r: Vec3, color: Color) {
    let (rows, sides) = (8u32, 12u32);
    let (first, c) = (b.pos.len() as u32, color.to_linear().to_f32_array());
    for i in 0..=rows { for k in 0..=sides {
        let (up, round) = (i as f32 / rows as f32 * PI, k as f32 / sides as f32 * TAU);
        let n = Vec3::new(up.sin() * round.cos(), up.cos(), up.sin() * round.sin());
        b.pos.push((at + n * r).to_array()); b.nor.push((n / r).normalize_or(Vec3::Y).to_array()); b.uv.push([k as f32 / sides as f32, i as f32 / rows as f32]); b.color.push(c);
    } }
    for i in 0..rows { for k in 0..sides { let (a, d) = (first + i * (sides + 1) + k, first + (i + 1) * (sides + 1) + k); b.index.extend([a, a + 1, d, d, a + 1, d + 1]); } }
}
fn rough(b: &mut Builder, at: Vec3, r: f32, seed: u32, color: Color, vein: Color) {
    let p = |i: u32, k: u32| { let (up, round) = (i as f32 / 4.0 * PI, (k % 6) as f32 / 6.0 * TAU); let s = r * if i == 0 || i == 4 { 0.85 } else { 0.8 + 0.4 * crate::sheet::chance(seed, i, k % 6) }; at + Vec3::new(up.sin() * round.cos(), up.cos() * 0.8, up.sin() * round.sin()) * s };
    for i in 0..4 { for k in 0..6 { let c = if crate::sheet::chance(seed + 9, i, k) < 0.3 { vein } else { color }; let q = [p(i, k), p(i, k + 1), p(i + 1, k + 1), p(i + 1, k)]; if i == 0 { b.face(&[q[0], q[2], q[3]], c); } else if i == 3 { b.face(&[q[0], q[1], q[2]], c); } else { b.face(&[q[0], q[1], q[2]], c); b.face(&[q[0], q[2], q[3]], c); } } }
}

/// A picture of a mesh, seen a little from above, without the help of the graphics card.
pub(crate) fn photograph(mesh: &Mesh, turn: Quat, side: usize) -> Option<Image> {
    let read = |a: bevy::mesh::MeshVertexAttribute| match mesh.try_attribute_option(a).ok()?? { VertexAttributeValues::Float32x3(v) => Some(v.clone()), _ => None };
    let (pos, nor) = (read(Mesh::ATTRIBUTE_POSITION)?, read(Mesh::ATTRIBUTE_NORMAL)?);
    let colors = match mesh.try_attribute_option(Mesh::ATTRIBUTE_COLOR).ok()? { Some(VertexAttributeValues::Float32x4(c)) => Some(c.clone()), _ => None };
    let index: Vec<usize> = mesh.try_indices_option().ok()??.iter().collect();
    // Long thin things are drawn thicker, or nothing of them could be seen.
    let own = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(Vec3::from(*p)), b.max(Vec3::from(*p))));
    let own = own.1 - own.0;
    let fat = (own.y / own.x.max(own.z).max(1e-3) / 7.0).clamp(1.0, 4.0);
    let view: Vec<Vec3> = pos.iter().map(|p| turn * (Vec3::from(*p) * Vec3::new(fat, 1.0, fat))).collect();
    let (low, high) = view.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let size = (high - low).truncate().max_element().max(1e-4);
    // Four samples for each pixel make the edges smooth.
    let n = side * 2;
    let scale = n as f32 * 0.86 / size;
    let middle = (low + high) * 0.5;
    let light = Vec3::new(-0.45, 0.7, 0.6).normalize();
    let mut depth = vec![f32::MIN; n * n];
    let mut out = vec![[0.0f32; 4]; n * n];
    for t in index.chunks_exact(3) {
        let p: Vec<Vec3> = t.iter().map(|i| { let q = (view[*i] - middle) * scale; Vec3::new(q.x + n as f32 * 0.5, n as f32 * 0.5 - q.y, q.z) }).collect();
        let area = (p[1] - p[0]).truncate().perp_dot((p[2] - p[0]).truncate());
        // On paper y runs down, so what faces the viewer runs the other way round.
        if area >= -1e-6 { continue; }
        let normal = (turn * (Vec3::from(nor[t[0]]) + Vec3::from(nor[t[1]]) + Vec3::from(nor[t[2]]))).normalize_or(Vec3::Z);
        let shade = 0.38 + 0.75 * normal.dot(light).max(0.0) + 0.35 * normal.dot(Vec3::new(0.3, 0.55, 0.78)).max(0.0).powi(24);
        let c = colors.as_ref().map_or([0.7, 0.7, 0.7, 1.0], |c| c[t[0]]);
        let (x0, x1) = (p.iter().map(|q| q.x).fold(f32::MAX, f32::min).max(0.0) as usize, p.iter().map(|q| q.x).fold(0.0, f32::max).min(n as f32 - 1.0) as usize);
        let (y0, y1) = (p.iter().map(|q| q.y).fold(f32::MAX, f32::min).max(0.0) as usize, p.iter().map(|q| q.y).fold(0.0, f32::max).min(n as f32 - 1.0) as usize);
        for y in y0..=y1 { for x in x0..=x1 {
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w = |a: Vec3, b: Vec3| (b - a).truncate().perp_dot(at - a.truncate()) / area;
            let (a, b, c2) = (w(p[1], p[2]), w(p[2], p[0]), w(p[0], p[1]));
            if a < 0.0 || b < 0.0 || c2 < 0.0 { continue; }
            let z = p[0].z * a + p[1].z * b + p[2].z * c2;
            if z <= depth[y * n + x] { continue; }
            depth[y * n + x] = z;
            out[y * n + x] = [c[0] * shade, c[1] * shade, c[2] * shade, 1.0];
        } }
    }
    let mut data = Vec::with_capacity(side * side * 4);
    for y in 0..side { for x in 0..side {
        let mut s = [0.0; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { for (k, v) in out[(y * 2 + dy) * n + x * 2 + dx].iter().enumerate() { s[k] += v; } }
        let a = s[3].max(1.0);
        data.extend(LinearRgba::new((s[0] / a).min(1.0), (s[1] / a).min(1.0), (s[2] / a).min(1.0), s[3] / 4.0).to_u8_array_srgb());
    } }
    Some(Image::new(Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD))
}
trait Bytes { fn to_u8_array_srgb(self) -> [u8; 4]; }
impl Bytes for LinearRgba { fn to_u8_array_srgb(self) -> [u8; 4] { Color::LinearRgba(self).to_srgba().to_u8_array() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_shape_is_closed_and_makes_a_picture() {
        for w in Ware::ALL {
            let b = w.build(Color::srgb(0.7, 0.2, 0.2));
            assert!(!b.is_empty() && b.pos.iter().all(|p| p.iter().all(|v| v.is_finite() && v.abs() < 1.5)), "{w:?}");
            let i = photograph(&b.mesh(), Quat::from_euler(EulerRot::XYZ, 0.4, -0.6, 0.0), 32).unwrap();
            let seen = i.data.unwrap().chunks(4).filter(|p| p[3] > 0).count();
            assert!(seen > 20, "{w:?} fills {seen} pixels");
        }
    }
}
