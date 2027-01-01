//! Sounds made by the program itself, so that a new game is not silent: "~Rain" and the like in the place of a file.
//! They never repeat, and need no files.
use std::f32::consts::TAU;

pub const RATE: u32 = 32_000;
/// All of them, with what they are.
pub const MADE: [(&str, &str); 16] = [
    ("~Rain", "Goes on"), ("~Wind", "Goes on"), ("~Stream", "Water that flows. Goes on"), ("~Fire", "Crackles. Goes on"), ("~Night", "Crickets. Goes on"), ("~Engine", "Goes on"), ("~Machine", "A deep hum. Goes on"),
    ("~Thunder", "Once"), ("~Step", "A foot on the ground. Once"), ("~Thud", "Something heavy falls. Once"), ("~Clang", "Metal on metal. Once"), ("~Coin", "Once"), ("~Chime", "Something good. Once"), ("~Swish", "A blow through the air. Once"),
    ("~Calm music", "Slow chords. Goes on"), ("~Danger music", "Drums and a low tone. Goes on"),
];
pub fn known(name: &str) -> bool { MADE.iter().any(|m| m.0 == name) }
/// Whether it goes on by itself.
pub fn endless(name: &str) -> bool { MADE.iter().any(|m| m.0 == name && m.1.contains("Goes on")) }

pub struct Noise { kind: usize, n: u64, seed: u32, low: [f32; 6], hits: Vec<(f64, f32, f32)> }
impl Noise {
    pub fn new(name: &str, seed: u32) -> Self { Self { kind: MADE.iter().position(|m| m.0 == name).unwrap_or(0), n: 0, seed: seed | 1, low: [0.0; 6], hits: Vec::new() } }
    fn random(&mut self) -> f32 { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5; self.seed as f32 / u32::MAX as f32 }
    fn white(&mut self) -> f32 { self.random() * 2.0 - 1.0 }
    /// Only what is slower than so many vibrations per second.
    fn soft(&mut self, k: usize, x: f32, hz: f32) -> f32 { let a = 1.0 - (-TAU * hz / RATE as f32).exp(); self.low[k] += (x - self.low[k]) * a; self.low[k] }
    /// Short tones that die away: when they began, their pitch and how strong.
    fn ring(&mut self, t: f64, fade: f32) -> f32 {
        self.hits.retain(|h| ((t - h.0) as f32) < 6.0 / fade);
        self.hits.iter().map(|(at, hz, much)| { let s = (t - at) as f32; (s * hz * TAU).sin() * (-s * fade).exp() * much }).sum()
    }
}
fn slow(t: f32, k: f32) -> f32 { ((t * 0.23 * k).sin() + (t * 0.37 * k + 1.3).sin() + (t * 0.61 * k + 4.0).sin()) / 6.0 + 0.5 }

impl Iterator for Noise {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // Fine enough for high tones also after hours.
        let (dt, long) = (1.0 / RATE as f32, self.n as f64 / RATE as f64);
        let t = long as f32;
        self.n += 1;
        let w = self.white();
        let once = |seconds: f32| t < seconds;
        let round = |hz: f32| (long * hz as f64).fract() as f32;
        let tone = |hz: f32| (round(hz) * TAU).sin();
        let out = match MADE[self.kind].0 {
            "~Rain" => { let l = self.soft(0, w, 5000.0); let d = self.soft(1, w, 700.0); if self.random() < 260.0 * dt { let (p, v) = (900.0 + self.random() * 3000.0, self.random() * 0.12); self.hits.push((long, p, v)); } (l - d) * 0.3 + d * 0.25 + self.ring(long, 160.0) }
            "~Wind" => { let g = slow(t, 1.0); let a = self.soft(0, w, 260.0 + 500.0 * g); let b = self.soft(1, a, 260.0 + 500.0 * g); let c = self.soft(2, b, 60.0); (b - c) * (0.5 + 2.6 * g * g) }
            "~Stream" => { let a = self.soft(0, w, 1300.0 + 500.0 * slow(t, 9.0)); let b = self.soft(1, a, 300.0); if self.random() < 45.0 * dt { let (p, v) = (350.0 + self.random() * 900.0, 0.05 + self.random() * 0.08); self.hits.push((long, p, v)); } (a - b) * 0.55 + self.ring(long, 35.0) }
            "~Fire" => { let a = self.soft(0, w, 220.0); if self.random() < 14.0 * dt { let v = self.random(); self.low[3] = v * v; } self.low[3] *= 1.0 - 420.0 * dt; a * (0.9 + 0.5 * slow(t, 14.0)) + w * self.low[3] * 0.55 }
            "~Night" => { let p = |o: f32, hz: f32| { let k = (long * 0.9 + o as f64).fract() as f32; if k < 0.42 { (t * 32.0).sin().abs().powi(2) * tone(hz) * (k * 7.5).sin().abs() } else { 0.0 } }; p(0.0, 4150.0) * 0.05 + p(0.37, 4620.0) * 0.035 + p(0.71, 3900.0) * 0.03 + self.soft(0, w, 300.0) * 0.05 }
            "~Engine" => { let f = 46.0 + 3.0 * slow(t, 3.0); self.low[5] = (self.low[5] + f * dt).fract(); let x = self.low[5]; let saw = (x - 0.5) * 0.9 + if x < 0.12 { 0.8 } else { 0.0 }; let a = self.soft(0, saw + w * 0.12, 420.0); self.soft(1, a, 700.0) * 0.6 }
            "~Machine" => (tone(50.0) * 0.4 + tone(100.0) * 0.22 + tone(151.0) * 0.1) * (0.8 + 0.2 * slow(t, 5.0)) + self.soft(0, w, 400.0) * 0.1,
            "~Thunder" => { if !once(7.0) { return None; } let a = self.soft(0, w, 60.0 + 900.0 * (-t * 3.0).exp()); let b = self.soft(1, a, 1200.0); let roll = (-t * 0.75).exp() * (0.55 + 0.45 * slow(t + self.kind as f32, 16.0)); b * roll * 3.4 * (t * 30.0).min(1.0) }
            "~Step" => { if !once(0.22) { return None; } let a = self.soft(0, w, 900.0); let b = self.soft(1, a, 140.0); ((a - b) * 0.5 * (-t * 38.0).exp() + (t * 85.0 * TAU).sin() * 0.35 * (-t * 45.0).exp()) * (t * 400.0).min(1.0) }
            "~Thud" => { if !once(0.7) { return None; } let a = self.soft(0, w, 300.0); (TAU * (70.0 * t - 28.0 * t * t)).sin() * 0.8 * (-t * 9.0).exp() + a * 1.2 * (-t * 16.0).exp() }
            "~Clang" => { if !once(1.4) { return None; } [(1.0, 0.3), (2.76, 0.22), (5.4, 0.16), (8.93, 0.1)].iter().map(|(k, v)| (t * 523.0 * k * TAU).sin() * v * (-t * (4.0 + k)).exp()).sum::<f32>() + w * 0.25 * (-t * 70.0).exp() }
            "~Coin" => { if !once(0.5) { return None; } let hz = if t < 0.07 { 1319.0 } else { 1976.0 }; ((t * hz * TAU).sin() * 0.3 + (t * hz * 2.0 * TAU).sin() * 0.08) * (-(if t < 0.07 { t } else { t - 0.07 }) * 9.0).exp() }
            "~Chime" => { if !once(2.2) { return None; } [523.25, 659.25, 783.99, 1046.5].iter().enumerate().map(|(i, hz)| { let s = t - i as f32 * 0.1; if s < 0.0 { 0.0 } else { ((s * hz * TAU).sin() + 0.3 * (s * hz * 3.0 * TAU).sin()) * 0.17 * (-s * 3.0).exp() } }).sum() }
            "~Swish" => { if !once(0.32) { return None; } let p = (t / 0.32 * std::f32::consts::PI).sin(); let a = self.soft(0, w, 500.0 + 2600.0 * p); let b = self.soft(1, a, 400.0); (a - b) * p * p * 0.9 }
            "~Calm music" => {
                const CHORDS: [[f32; 4]; 4] = [[130.81, 196.0, 261.63, 329.63], [110.0, 164.81, 261.63, 329.63], [87.31, 174.61, 220.0, 349.23], [98.0, 146.83, 246.94, 293.66]];
                let (bar, at) = ((long / 8.0) as usize % 4, (long % 8.0) as f32);
                let swell = |at: f32| (at * 0.6).min(1.0) * ((8.0 - at) * 0.9).clamp(0.0, 1.0);
                let pad: f32 = CHORDS[bar].iter().enumerate().map(|(i, hz)| { let v = 1.0 + 0.002 * (t * 4.4 + i as f32).sin(); (tone(*hz) + 0.35 * tone(hz * 2.0) * v + 0.15 * tone(hz * 3.003)) * 0.055 }).sum::<f32>() * swell(at);
                // A few single notes above, never quite the same.
                if (self.n - 1) % (RATE as u64 / 2) == 0 && self.random() < 0.42 { let i = (self.random() * 4.0) as usize % 4; let v = 0.05 + self.random() * 0.05; let up = if self.random() < 0.5 { 2.0 } else { 4.0 }; self.hits.push((long, CHORDS[bar][i] * up, v)); }
                pad + self.ring(long, 1.6)
            }
            _ => {
                let beat = 0.42;
                let (n, at) = ((long / beat) as usize, (long % beat) as f32);
                let drum = if [0, 3, 4, 6].contains(&(n % 8)) { (TAU * (62.0 * at - 60.0 * at * at)).sin() * (-at * 11.0).exp() * if n % 8 == 0 { 0.75 } else { 0.45 } } else { 0.0 };
                let root = [55.0, 55.0, 58.27, 51.91][n / 16 % 4];
                let x = round(root) - 0.5 + round(root * 1.006) - 0.5;
                let drone = self.soft(0, x, 180.0 + 240.0 * slow(t, 2.0));
                let tick = self.soft(1, w, 6000.0) * (-((long % (beat * 0.5)) as f32) * 60.0).exp() * 0.13;
                drum + drone * 0.33 + tick
            }
        };
        Some((out * 0.8).clamp(-1.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn made_sounds_are_heard_and_end() {
        for (name, about) in MADE {
            let all: Vec<f32> = Noise::new(name, 7).take(RATE as usize * 9).collect();
            let loud = (all.iter().map(|v| v * v).sum::<f32>() / all.len() as f32).sqrt();
            assert!(all.iter().all(|v| v.is_finite()) && loud > 0.004 && loud < 0.5, "{name}: {loud}");
            assert_eq!(all.len() == RATE as usize * 9, about.contains("Goes on"), "{name}");
        }
    }
}
