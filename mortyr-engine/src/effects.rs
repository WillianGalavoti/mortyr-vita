//! Efeitos passageiros: explosoes, fumaca, sangue, clarao e marcas nas paredes.
//!
//! Os recortes vem do BLIKI.STD (folhas 997 = `zbra000`, 998 = `zbra001`) e das
//! `plamka` do TXTAB.STD. Duracao e espalhamento das particulas sao escolha do
//! port, menos a fumaca de `emisja_dymu` (0x40c730) e o brilho das lampadas
//! (0x41e920), que seguem o exe.

use crate::camera::Camera;
use crate::game::Effect;
use crate::render::RenderOptions;
use crate::scene::Vertex;
use crate::sprite::{quad, Blend, SpriteRenderer, Texture};
use mortyr_formats::mapa::Beam;
use mortyr_formats::{HalArchive, HalDir, Level};
use std::collections::HashMap;
use std::io::{Read, Seek};

/// Marcas de bala guardadas ao mesmo tempo e duracao (0x4a2f50).
const MAX_MARKS: usize = 0x80;
const MARK_LIFE: i32 = 0x100;
const MAX_PARTICLES: usize = 400;
/// Vida da fumaca de `emisja_dymu`, em tiques.
const STEAM_LIFE: i32 = 250;
/// Meio lado do brilho da lampada, em pixels de uma tela de 640 (blik 95 e 96).
const GLOW: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    /// Os 16 quadros de 64 pixels da explosao.
    Fire,
    Smoke,
    /// Fase inicial do balanco, em 64 avos de volta.
    Steam { phase: i32 },
    Blood,
    Spark,
}

/// Lampada com brilho desenhado (bit 2 apagado no VOXA).
struct Glow {
    pos: [f32; 3],
    /// 0 = branco, 1 = colorido, 2 = chama pequena, 3 = chama grande.
    kind: u8,
    chunk: usize,
}

#[derive(Debug, Clone)]
struct Particle {
    look: Look,
    pos: [f32; 3],
    /// Unidades por tique.
    vel: [f32; 3],
    fall: f32,
    size: f32,
    grow: f32,
    /// Negativo = ainda nao apareceu.
    age: i32,
    life: i32,
}

struct Mark {
    pos: [f32; 3],
    u: [f32; 3],
    v: [f32; 3],
    age: i32,
}

#[derive(Default)]
pub struct Effects {
    fire: Texture,
    sheet: Texture,
    /// Chamas (folha 818 = `zbra004`).
    torch: Texture,
    loaded: HashMap<String, Texture>,
    glows: Vec<Glow>,
    /// Poeira dos feixes (folha 813, em `zbra002`) e os feixes prontos.
    dust: Texture,
    beams: Vec<Vertex>,
    particles: Vec<Particle>,
    marks: Vec<Mark>,
    seed: u32,
    /// Controle parental ligado: nada de sangue (0x789018).
    pub no_blood: bool,
}

impl Effects {
    pub fn new() -> Effects {
        Effects { seed: 7, ..Default::default() }
    }

    /// Folhas do bloco de texturas do nivel (`zbra001`, `zbra001g`, ...) e as lampadas que brilham.
    pub fn enter<R: Read + Seek>(&mut self, sprites: &mut SpriteRenderer, hal: &mut HalArchive<R>, level: &Level) -> Result<(), String> {
        self.clear();
        let mut get = |base: &str| -> Result<Texture, String> {
            let own = level.atlases.iter().map(|a| a.main_file().to_ascii_lowercase()).find(|f| f.starts_with(base));
            let name = own.unwrap_or_else(|| format!("{base}.bmp"));
            if let Some(&t) = self.loaded.get(&name) {
                return Ok(t);
            }
            let t = sprites.load(hal, HalDir::Gfx, &name)?.unwrap_or(0);
            self.loaded.insert(name, t);
            Ok(t)
        };
        (self.fire, self.sheet, self.torch) = (get("zbra000")?, get("zbra001")?, get("zbra004")?);
        self.dust = get("zbra002")?;
        self.beams = level.map.beams().iter().flat_map(beam).collect();
        self.glows = (0..level.vox.voxels.len())
            .flat_map(|chunk| level.vox.lamps(chunk).into_iter().map(move |l| (chunk, l)))
            .filter(|(_, l)| l.glow)
            .map(|(chunk, l)| Glow { pos: l.pos.map(|c| c as f32), kind: l.blink, chunk })
            .collect();
        Ok(())
    }

    /// Folha 998, usada tambem pela chuva e pela neve.
    pub fn sheet(&self) -> Texture {
        self.sheet
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.marks.clear();
    }

    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (self.seed >> 16 & 0x7FFF) as f32 / 16384.0 - 1.0
    }

    fn scatter(&mut self, by: f32) -> [f32; 3] {
        std::array::from_fn(|_| self.random() * by)
    }

    pub fn spawn(&mut self, effect: Effect, pos: [f32; 3]) {
        let base = Particle { look: Look::Smoke, pos, vel: [0.0; 3], fall: 0.0, size: 4.0, grow: 0.5, age: 0, life: 12 };
        match effect {
            Effect::Wall { normal } => {
                self.mark(pos, normal);
                let off: [f32; 3] = std::array::from_fn(|k| pos[k] + normal[k] * 3.0);
                for i in 0..3 {
                    let j = self.scatter(0.4);
                    let vel = std::array::from_fn(|k| normal[k] * 1.2 + j[k]);
                    self.particles.push(Particle { pos: off, vel, age: -2 * i, ..base });
                }
                for _ in 0..3 {
                    let j = self.scatter(3.0);
                    let vel = std::array::from_fn(|k| normal[k] * 3.0 + j[k]);
                    let spark = Particle { look: Look::Spark, size: 1.5, grow: 0.0, fall: 0.6, life: 8, ..base };
                    self.particles.push(Particle { pos: off, vel, ..spark });
                }
            }
            Effect::Blood if self.no_blood => {}
            Effect::Blood => {
                for _ in 0..6 {
                    let vel = self.scatter(2.5);
                    let drop = Particle { look: Look::Blood, size: 2.5, grow: 0.3, fall: 0.5, ..base };
                    self.particles.push(Particle { vel, ..drop });
                }
            }
            Effect::Splinters => {
                for _ in 0..8 {
                    let vel = self.scatter(4.0);
                    let chip = Particle { look: Look::Spark, size: 2.0, grow: 0.0, fall: 0.8, life: 16, ..base };
                    self.particles.push(Particle { vel, ..chip });
                }
            }
            Effect::Blast { size } => {
                self.particles.push(Particle { look: Look::Fire, size, grow: 0.0, life: 16, ..base });
                for i in 1..4 {
                    let j = self.scatter(size * 0.5);
                    let p = std::array::from_fn(|k| pos[k] + j[k]);
                    let late = Particle { look: Look::Fire, size: size * 0.6, grow: 0.0, life: 16, ..base };
                    self.particles.push(Particle { pos: p, age: -2 * i, ..late });
                }
            }
            Effect::Muzzle => {
                self.particles.push(Particle { look: Look::Fire, size: 8.0, grow: 0.0, age: 1, life: 3, ..base });
            }
            Effect::Flame => {
                let vel = self.scatter(1.0);
                self.particles.push(Particle { look: Look::Fire, vel, size: 6.0, grow: 2.0, life: 14, ..base });
            }
            Effect::Steam { vel } => {
                let look = Look::Steam { phase: ((self.random() + 1.0) * 32.0) as i32 };
                self.particles.push(Particle { look, vel, grow: 0.032, life: STEAM_LIFE, ..base });
            }
            Effect::Smoke => {
                self.particles.push(Particle { vel: [0.0, 0.0, -1.0], life: 32, ..base });
            }
        }
        let extra = self.particles.len().saturating_sub(MAX_PARTICLES);
        self.particles.drain(..extra);
    }

    fn mark(&mut self, pos: [f32; 3], n: [f32; 3]) {
        // Dois eixos no plano da parede; o quadro de 12x12 fica um pouco a frente.
        let side = if n[2].abs() > 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        let u = cross(side, n);
        let len = u.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-3);
        let u = u.map(|c| c / len * 6.0);
        let v = cross(n, u);
        if self.marks.len() >= MAX_MARKS {
            self.marks.remove(0);
        }
        self.marks.push(Mark { pos: std::array::from_fn(|k| pos[k] + n[k] * 0.8), u, v, age: 0 });
    }

    /// Um tique de 40 ms.
    pub fn tick(&mut self) {
        for p in &mut self.particles {
            p.age += 1;
            if p.age > 0 {
                for k in 0..3 {
                    p.pos[k] += p.vel[k];
                }
                p.vel[2] += p.fall;
                p.size += p.grow;
                if let Look::Steam { phase } = p.look {
                    steam_drift(p, phase);
                }
            }
        }
        self.particles.retain(|p| p.age < p.life);
        self.marks.iter_mut().for_each(|m| m.age += 1);
        self.marks.retain(|m| m.age < MARK_LIFE);
    }

    /// `t` = fracao do tique atual.
    pub fn draw(&self, sprites: &SpriteRenderer, camera: &Camera, viewport: (i32, i32), opt: &RenderOptions, t: f32) {
        let (right, down) = (camera.right(), camera.up().map(|c| -c));
        let (mut fire, mut sheet) = (Vec::new(), Vec::new());
        for m in &self.marks {
            let k = (255 * (MARK_LIFE - m.age) / MARK_LIFE) as u8;
            quad(&mut sheet, m.pos, m.u, m.v, pixels([0.0, 0.0, 16.0, 16.0]), [k, k, k, 255]);
        }
        for p in self.particles.iter().filter(|p| p.age >= 0) {
            let life = if matches!(p.look, Look::Steam { .. }) { 255 } else { p.life };
            let left = 1.0 - (p.age as f32 + t) / life as f32;
            let k = (left.clamp(0.0, 1.0) * 255.0) as u8;
            let pos = std::array::from_fn(|a| p.pos[a] + p.vel[a] * t);
            let (u, v) = (right.map(|c| c * p.size), down.map(|c| c * p.size));
            let (out, cut, color): (&mut Vec<Vertex>, _, _) = match p.look {
                Look::Fire => {
                    let f = p.age.clamp(0, 15);
                    let (x, y) = ((f % 4 * 64) as f32, (f / 4 * 64) as f32);
                    (&mut fire, [x + 0.5, y + 0.5, x + 63.5, y + 63.5], [255; 4])
                }
                Look::Smoke => (&mut sheet, [0.0, 48.0, 32.0, 80.0], [k / 2, k / 2, k / 2, 255]),
                Look::Steam { .. } => (&mut sheet, [0.0, 48.0, 32.0, 80.0], [k, k, k, 255]),
                Look::Blood => (&mut sheet, [0.0, 80.0, 32.0, 112.0], [k, 0, 0, 255]),
                Look::Spark => (&mut sheet, [96.0, 32.0, 111.0, 47.0], [k, k, k / 2, 255]),
            };
            quad(out, pos, u, v, pixels(cut), color);
        }
        sprites.draw_world(camera, viewport, opt, self.sheet, Blend::Additive, &sheet);
        sprites.draw_world(camera, viewport, opt, self.fire, Blend::Additive, &fire);
    }

    /// Brilho e chamas das lampadas nos voxels visiveis (0x42fc00 a 0x42fd60).
    pub fn draw_glows(
        &self,
        sprites: &SpriteRenderer,
        camera: &Camera,
        viewport: (i32, i32),
        opt: &RenderOptions,
        tick: i32,
        visible: Option<&[bool]>,
    ) {
        let (right, down, ahead) = (camera.right(), camera.up().map(|c| -c), camera.forward());
        let tint = opt.sight.tint(false).0.map(|c| (c.min(1.0) * if opt.mirror.is_some() { 127.0 } else { 255.0 }) as u8);
        let color = [tint[0], tint[1], tint[2], 255];
        let eye = [camera.pos[0], camera.pos[1], opt.mirror.map_or(camera.pos[2], |m| 2.0 * m - camera.pos[2])];
        let up = if opt.mirror.is_some() { -1.0 } else { 1.0 };
        let (mut sheet, mut torch) = (Vec::new(), Vec::new());
        for g in &self.glows {
            if !visible.map_or(true, |v| v.get(g.chunk).copied().unwrap_or(true)) {
                continue;
            }
            if g.kind < 2 {
                let d: [f32; 3] = std::array::from_fn(|k| g.pos[k] - eye[k]);
                let depth = d[0] * ahead[0] + d[1] * ahead[1] + d[2] * ahead[2] * up;
                if depth <= 16.0 {
                    continue;
                }
                // Tamanho fixo na tela: x = X * 320 / (w * tan * aspecto).
                let size = GLOW * glow_scale(opt, depth);
                let x = g.kind as f32 * 128.0;
                let v = [down[0], down[1], down[2] * up].map(|c| c * size);
                quad(&mut sheet, g.pos, [right[0], right[1], right[2] * up].map(|c| c * size), v, pixels([x, 128.0, x + 128.0, 256.0]), color);
            } else {
                let (half, base, cut) = flame(g.kind, tick);
                let c = [g.pos[0], g.pos[1], g.pos[2] + base - 24.0];
                quad(&mut torch, c, right.map(|c| c * half), [0.0, 0.0, 24.0], pixels(cut), color);
            }
        }
        sprites.draw_world(camera, viewport, opt, self.sheet, Blend::Additive, &sheet);
        sprites.draw_world(camera, viewport, opt, self.torch, Blend::Additive, &torch);
        sprites.draw_world(camera, viewport, opt, self.dust, Blend::Additive, &self.beams);
    }
}

/// Os 4 lados do feixe (0x4bb2e0). A textura e a casa 12 da folha; o ultimo
/// lado a repete 3 vezes, como no exe.
fn beam(b: &Beam) -> Vec<Vertex> {
    let mut out = Vec::new();
    let [near, far] = b.colors.map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    for side in 0..4 {
        let next = (side + 1) % 4;
        let parts = if side == 3 { 3 } else { 1 };
        let at = |p: &[[i32; 3]; 4], k: i32| -> [f32; 3] {
            std::array::from_fn(|a| p[side][a] as f32 + (p[next][a] - p[side][a]) as f32 * k as f32 / parts as f32)
        };
        for k in 0..parts {
            let (u0, u1) = if side == 3 { (63.5, 0.5) } else { (0.5, 63.5) };
            let v = |pos, u: f32, v: f32, color| Vertex { pos, uv: [u / 256.0, v / 256.0], color };
            let (a, c) = (v(at(&b.near, k), u0, 192.5, near), v(at(&b.near, k + 1), u1, 192.5, near));
            let (d, e) = (v(at(&b.far, k), u0, 255.5, far), v(at(&b.far, k + 1), u1, 255.5, far));
            out.extend([a, c, e, a, e, d]);
        }
    }
    out
}

/// Unidades do mundo por pixel de uma tela de 640 nesta profundidade.
fn glow_scale(opt: &RenderOptions, depth: f32) -> f32 {
    let (back, tan) = crate::render::lens(opt);
    (depth + back) * tan / 240.0
}

/// Chama da lampada: meia largura, base abaixo dela e recorte (bliki 97 a 112 e 113 a 136).
fn flame(kind: u8, tick: i32) -> (f32, f32, [f32; 4]) {
    if kind == 2 {
        let f = tick & 15;
        let (x, y) = ((f % 8 * 32) as f32, (128 + f / 8 * 32) as f32);
        (32.0, 0.0, [x, y, x + 32.0, y + 32.0])
    } else {
        let f = (tick & 0xFFF) % 24;
        let x = [0.0, 43.0, 86.0, 128.0, 171.0, 214.0][(f % 6) as usize];
        let y = (f / 6 * 32) as f32;
        (16.0, 12.0, [x, y, x + 41.0, y + 32.0])
    }
}

/// Balanco e subida da fumaca, por tique (0x40c730).
fn steam_drift(p: &mut Particle, phase: i32) {
    let sway = 0.2 - p.age as f32 * 0.0004;
    // Os dois eixos seguem a mesma onda de 64 tiques, com 13 de atraso.
    for (axis, lag) in [(0, 0), (1, 13)] {
        let turn = (phase - p.age / 2 + lag).rem_euclid(64) as f32 / 64.0;
        p.pos[axis] += sway * (turn * std::f32::consts::TAU).sin();
        p.vel[axis] *= 0.8;
    }
    // A subida se acomoda entre 0,25 e 0,3 por tique.
    p.vel[2] += match p.vel[2] {
        v if v > -0.25 => -0.05,
        v if v < -0.3 => 0.05,
        _ => 0.0,
    };
}

fn pixels(p: [f32; 4]) -> [f32; 4] {
    p.map(|v| v / 256.0)
}
