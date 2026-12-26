//! Chuva e neve (0x43bfa0, 0x43c610): as quedas vem prontas do LAM.
//!
//! Cada queda parte de um ponto do ceu, desce na mesma direcao ate bater em algo
//! e recomeca; `phase` espalha as quedas no ciclo.

use crate::camera::Camera;
use crate::scene::Vertex;
use crate::sprite::quad;
use mortyr_formats::lam::{Drop, Rain};

/// Direcao da queda (0x4b8..: 0,2357 0,2357 0,9428).
const DIR: [f32; 3] = [0.2357022, 0.2357022, 0.942809];
/// Comprimento do risco de chuva.
const STREAK: f32 = 96.0;
/// Meia largura do risco, em unidades (escolha: o valor do exe so existe em memoria).
const STREAK_HALF: f32 = 0.6;

/// `opad` do ICE.STD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Snow,
    Rain,
}

impl Weather {
    pub fn from_stage(n: i32) -> Option<Weather> {
        match n {
            1 => Some(Weather::Snow),
            2 => Some(Weather::Rain),
            _ => None,
        }
    }

    /// Quadros do ciclo e unidades por quadro.
    fn cycle(self) -> (i32, f32) {
        match self {
            Weather::Snow => (256, 4.0),
            Weather::Rain => (64, 32.0),
        }
    }

    /// Distancia ja caida; `None` = ja bateu e espera o proximo ciclo.
    pub fn fallen(self, d: &Drop, tick: i32, t: f32) -> Option<f32> {
        let (n, step) = self.cycle();
        let f = ((d.phase.wrapping_add(tick)) & (n - 1)) as f32 + t;
        Some(f * step).filter(|f| *f <= d.length)
    }
}

/// Floco: quadrado de 4 unidades da folha 998, uv (0, 0,125)-(0,0625, 0,1875).
/// Riscos e respingos da chuva.
#[derive(Default)]
pub struct Drops {
    /// Com a folha 998 (`zbra001`).
    pub sheet: Vec<Vertex>,
    /// Sem textura.
    pub lines: Vec<Vertex>,
}

fn at(d: &Drop, f: f32) -> [f32; 3] {
    std::array::from_fn(|k| d.pos[k] + DIR[k] * f)
}

/// Quedas vistas do voxel `from`. Tudo e somado a imagem.
pub fn build(kind: Weather, rain: &Rain, from: usize, cam: &Camera, tick: i32, t: f32) -> Drops {
    let mut out = Drops::default();
    let (fwd, right, down) = (cam.forward(), cam.right(), cam.up().map(|c| -c));
    let depth = |p: &[f32; 3]| (0..3).map(|k| (p[k] - cam.pos[k]) * fwd[k]).sum::<f32>();
    for d in rain.visible(from) {
        let Some(f) = kind.fallen(d, tick, t) else { continue };
        let p = at(d, f);
        let z = depth(&p);
        match kind {
            Weather::Snow if z > 16.0 => {
                let (u, v) = (right.map(|c| c * 2.0), down.map(|c| c * 2.0));
                quad(&mut out.sheet, p, u, v, [0.0, 0.125, 0.0625, 0.1875], [255; 4]);
            }
            Weather::Rain if z <= 1240.0 => {
                let tail: [f32; 3] = std::array::from_fn(|k| p[k] + DIR[k] * STREAK);
                if z < 0.0 && depth(&tail) < 0.0 {
                    continue;
                }
                let (a, b) = if z >= 960.0 {
                    ([0x09, 0x0D, 0x0B, 255], [0x11, 0x1B, 0x16, 255])
                } else {
                    ([0x11, 0x1B, 0x16, 255], [0x22, 0x36, 0x2C, 255])
                };
                // Largura de lado para a camera.
                let to: [f32; 3] = std::array::from_fn(|k| p[k] - cam.pos[k]);
                let s = [DIR[1] * to[2] - DIR[2] * to[1], DIR[2] * to[0] - DIR[0] * to[2], DIR[0] * to[1] - DIR[1] * to[0]];
                let len = s.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-3);
                let v = |c: [f32; 3], side: f32, color| Vertex {
                    pos: std::array::from_fn(|k| c[k] + s[k] / len * STREAK_HALF * side),
                    uv: [0.0; 2],
                    color,
                };
                out.lines.extend([v(p, 0.0, a), v(tail, -1.0, b), v(tail, 1.0, b)]);
                // Respingo no fim da queda (blik 0, `woda plusk`).
                if d.length - 64.0 < f && z > 0.0 && z < 960.0 {
                    let (u, v) = (right.map(|c| c * 4.0), down.map(|c| c * 4.0));
                    quad(&mut out.sheet, at(d, d.length - 2.0), u, v, [0.125, 0.125, 47.0 / 256.0, 0.1875], [96; 4]);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_fall_and_wait_for_the_next_cycle() {
        let d = Drop { pos: [0.0; 3], length: 100.0, phase: 250 };
        assert_eq!(Weather::Snow.fallen(&d, 6, 0.0), Some(0.0), "256 recomeca");
        assert_eq!(Weather::Snow.fallen(&d, 31, 0.0), Some(100.0));
        assert_eq!(Weather::Snow.fallen(&d, 32, 0.0), None);
        assert_eq!(Weather::Rain.fallen(&Drop { phase: 0, ..d }, 3, 0.0), Some(96.0));
    }
}
