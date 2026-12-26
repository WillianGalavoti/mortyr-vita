//! Projeteis: todo tiro do jogo e um ponto veloz que anda a cada tique (0x4618b0).

use super::{unit, Cue, Effect, Game, GameEvent, Power, PLAYER};
use crate::camera::Camera;
use crate::player::{fix, sin_cos, RayHit};
use mortyr_formats::script::ActorDef;

/// Tabela de dispersao (0x56260c).
const JITTER: [f32; 8] = [-0.02, 0.02, -0.03, 0.01, 0.02, -0.02, 0.03, -0.01];
const LIFE: i32 = 0x40;
const MAX_SHOTS: usize = 64;

const DROPS: i32 = 1;
const RICOCHETS: i32 = 2;
const ONE_TICK: i32 = 4;
const CURVES: i32 = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub pos: [f32; 3],
    pub last_pos: [f32; 3],
    pub dir: [f32; 3],
    pub speed: f32,
    age: i32,
    motion: i32,
    /// Objeto que atirou.
    pub owner: usize,
    /// Indice em `Script::weapons`.
    pub weapon: usize,
    /// Dano, tambem o da explosao no fim do voo.
    pub damage: i32,
    /// O clarao da boca ja saiu.
    fresh: bool,
}

/// Clarao (0x754ef0): vive 16 tiques, desce 2 por tique e enfraquece 5% por tique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flash {
    pub age: i32,
    pub pos: [f32; 3],
    pub intensity: f32,
    pub kind: i32,
}

impl Default for Flash {
    fn default() -> Flash {
        Flash { age: FLASH_LIFE, pos: [0.0; 3], intensity: 0.0, kind: 0 }
    }
}

const FLASH_LIFE: i32 = 16;

/// Cor RGB 0..1 do tipo de luz: a mesma tabela das lampadas (0x4bb338), que o
/// IC.STD redefine com `set_kolor_swiatla`.
pub fn light_color(colors: &[[u8; 3]], kind: i32) -> [f32; 3] {
    colors.get(kind as usize).copied().unwrap_or([255; 3]).map(|c| c as f32 / 255.0)
}

/// Lanterna (0x455380): alcance do raio e tipo da luz que ela acende.
const TORCH_REACH: f32 = 1536.0;
const TORCH_COLOR: i32 = 1;
/// Luz do reforco de arma: tipo 12 e altura acima dos pes (escolha: a da arma).
const BOOST_COLOR: i32 = 12;
const BOOST_HEIGHT: f32 = 32.0;
/// Altura de onde sai o raio da lanterna.
const TORCH_HEIGHT: f32 = 50.0;
/// Alcance da mira (0x454470).
const AIM_REACH: f32 = 4096.0;

/// Para onde a arma aponta: o que muda a cor da mira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Nothing,
    Wall,
    Body,
}

/// Distancia da entrada do raio na caixa.
fn ray_box(from: [f32; 3], dir: [f32; 3], center: [i32; 3], half: [i32; 3]) -> Option<f32> {
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    for k in 0..3 {
        let d = center[k] as f32 - from[k];
        let h = half[k] as f32;
        if dir[k].abs() < 1e-6 {
            if d.abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((d - h) / dir[k], (d + h) / dir[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far && far >= 0.0).then_some(near.max(0.0))
}

impl Game {
    /// Primeiro corpo no caminho (0x4629d0), fora `a` e `b`.
    pub(super) fn body_on_ray(
        &self,
        from: [f32; 3],
        dir: [f32; 3],
        dist: f32,
        a: usize,
        b: usize,
    ) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (j, o) in self.objects.iter().enumerate() {
            if j == a || j == b || !matches!(o.class, 1 | 2 | 16) {
                continue;
            }
            let Some(body) = o.body.filter(|b| b.half[0] > 0 && b.half[2] > 0) else { continue };
            let Some(t) = ray_box(from, dir, body.center, body.half) else { continue };
            if t <= dist && best.is_none_or(|x| t < x.1) {
                best = Some((j, t));
            }
        }
        best
    }

    /// Cria o projetil da arma `w` e gasta o barulho dela.
    pub(super) fn shoot(&mut self, owner: usize, w: usize, from: [f32; 3], dir: [f32; 3]) {
        let script = self.script.clone();
        let gun = &script.weapons[w];
        if gun.motion < 0 {
            return;
        }
        if self.shots.len() >= MAX_SHOTS {
            self.shots.remove(0);
        }
        if let Some(f) = gun.flash {
            self.flash(from, f);
        }
        self.shots.push(Shot {
            pos: from,
            last_pos: from,
            dir: unit(dir).0,
            speed: gun.speed as f32,
            age: 0,
            motion: gun.motion,
            owner,
            weapon: w,
            // O reforco de arma vale quatro vezes o dano (0x454650, bit 8).
            damage: if owner == PLAYER && self.arsenal.power(Power::WeaponBoost) > 0 { gun.damage << 2 } else { gun.damage },
            fresh: true,
        });
        // Com o silenciador ninguem ouve o tiro (0x454650, bit 4).
        if owner != PLAYER || self.arsenal.power(Power::Silencer) <= 0 {
            self.noise(from.map(|c| c as i32), 0x200);
        }
    }

    /// Proximos tres desvios da tabela.
    pub(super) fn jitter(&mut self) -> [f32; 3] {
        let a = (self.tick & 7) as usize;
        let b = (a + self.jitter_at) & 7;
        let out = [JITTER[a], JITTER[b], JITTER[(self.jitter_at + 2 + b) & 7]];
        self.jitter_at += 1 + ((self.tick >> 2) & 3) as usize;
        out
    }

    /// Tiro de inimigo (0x454c30): mira o centro do corpo, com dispersao.
    pub(super) fn enemy_shot(&mut self, i: usize, m: usize, def: &ActorDef, weapon: i32, offset: [i32; 3]) {
        let script = self.script.clone();
        let Some(w) = script.weapons.iter().position(|w| w.number == weapon) else { return };
        let o = &self.objects[i];
        let (s, c) = sin_cos(o.angle);
        let [x, y, z] = offset.map(|v| (v * o.scale) >> 5);
        let pos = o.pos;
        let from = [pos[0] + fix(c * x + s * y), pos[1] + fix(c * y - s * x), pos[2] + z].map(|v| v as f32);
        let target = self.target_of(m).map(|v| v as f32);
        let (dir, dist) = unit(std::array::from_fn(|k| target[k] - from[k]));
        // Um companheiro na frente quase sempre segura o tiro.
        if self.tick & 7 != 0 && self.body_on_ray(from, dir, dist, i, PLAYER).is_some() {
            return;
        }
        let spread = def.accuracy * script.weapons[w].enemy_spread * self.rules.spread[self.rules.difficulty];
        let j = self.jitter();
        self.shoot(i, w, from, std::array::from_fn(|k| dir[k] + j[k] * spread));
        if def.sounds > 0 {
            self.sound(Cue::Number(script.weapons[w].sound), Some(pos));
        }
    }

    /// Acende um clarao: `[tipo, forca]`, forca em centesimos; tipo < 0 = nenhum.
    pub(super) fn flash(&mut self, pos: [f32; 3], [kind, force]: [i32; 2]) {
        if kind < 0 {
            return;
        }
        self.flashes[self.flash_at] = Flash { age: 0, pos, intensity: force as f32 * 0.01, kind };
        self.flash_at = (self.flash_at + 1) & 7;
    }

    /// 0x462e60: envelhece os claroes.
    pub(super) fn flashes_step(&mut self) {
        for f in self.flashes.iter_mut().filter(|f| f.age < FLASH_LIFE) {
            f.age += 1;
            f.pos[2] += 2.0;
        }
    }

    /// Luzes deste quadro: claroes (forca x (1 - 0,05 x idade), 0x4c2610) e
    /// projeteis em voo (0x4618b0, `swiatlo_w_locie`). As mais perto de `eye` primeiro.
    pub fn lights(&self, look: &Camera, colors: &[[u8; 3]]) -> Vec<crate::render::DynLight> {
        let eye = look.pos;
        let light = |pos: [f32; 3], intensity: f32, kind: i32| crate::render::DynLight {
            pos,
            intensity,
            color: light_color(colors, kind),
        };
        let mut out: Vec<_> = self
            .flashes
            .iter()
            .filter(|f| f.age < FLASH_LIFE && f.intensity > 0.0)
            .map(|f| light(f.pos, f.intensity * (1.0 - 0.05 * f.age as f32), f.kind))
            .collect();
        for s in &self.shots {
            if let Some([kind, force]) = self.script.weapons[s.weapon].glow.filter(|g| g[0] >= 0 && g[1] > 0) {
                out.push(light(s.pos, force as f32 * 0.01, kind));
            }
        }
        if self.arsenal.power(Power::Flashlight) > 0 {
            out.push(light(self.torch_spot(look), 1.0, TORCH_COLOR));
        }
        // Reforco de arma: luz azul junto da arma (0x462cc0).
        if self.arsenal.power(Power::WeaponBoost) > 0 {
            let p = self.player.pos.map(|c| c as f32);
            out.push(light([p[0], p[1], p[2] - BOOST_HEIGHT], 2.0, BOOST_COLOR));
        }
        let d2 = |p: &[f32; 3]| (0..3).map(|k| (p[k] - eye[k]).powi(2)).sum::<f32>();
        out.sort_by(|a, b| d2(&a.pos).total_cmp(&d2(&b.pos)));
        out
    }

    /// Onde a lanterna bate: uma luz comum nesse ponto, nao um cone.
    fn torch_spot(&self, look: &Camera) -> [f32; 3] {
        let p = self.player.pos.map(|c| c as f32);
        let (from, dir) = ([p[0], p[1], p[2] - TORCH_HEIGHT], look.forward());
        let d = self.world.ray(from, dir, TORCH_REACH, false).map_or(TORCH_REACH, |h| h.dist);
        std::array::from_fn(|k| from[k] + dir[k] * d)
    }

    /// Onde o proximo tiro bateria, olhando por `look`.
    pub fn aim(&self, look: &Camera) -> ([f32; 3], Target) {
        let shot = self.script.weapons.get(self.arsenal.current()).and_then(|w| w.shots.first());
        let from = shot.map_or(self.player.eye(1.0), |s| self.muzzle(look, s));
        let lift = shot.map_or(0.0, |s| s.rise as f32 / 4096.0);
        let (f, u) = (look.forward(), look.up());
        let dir = unit(std::array::from_fn(|k| f[k] + u[k] * lift)).0;
        let wall = self.world.ray(from, dir, AIM_REACH, false).map(|h| h.dist);
        let reach = wall.unwrap_or(AIM_REACH);
        let (d, target) = match (self.body_on_ray(from, dir, reach, PLAYER, PLAYER), wall) {
            (Some((_, d)), _) => (d, Target::Body),
            (None, Some(d)) => (d, Target::Wall),
            (None, None) => (AIM_REACH, Target::Nothing),
        };
        (std::array::from_fn(|k| from[k] + dir[k] * d), target)
    }

    pub(super) fn shots_step(&mut self) {
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|s| self.fly(s));
        shots.append(&mut self.shots);
        self.shots = shots;
    }

    /// Um tique de voo; `false` = acabou.
    fn fly(&mut self, s: &mut Shot) -> bool {
        let script = self.script.clone();
        let gun = &script.weapons[s.weapon];
        s.last_pos = s.pos;
        if std::mem::take(&mut s.fresh) && gun.flash.is_some() && s.owner != PLAYER {
            self.effect(Effect::Muzzle, s.pos);
        }
        let reach = s.speed + 4.0;
        let wall = self.world.ray(s.pos, s.dir, reach, false);
        let limit = wall.map_or(reach, |h| h.dist);
        // O proprio dono nunca e acertado (nem pela granada que volta).
        let body = self.body_on_ray(s.pos, s.dir, limit, s.owner, s.owner);
        let at = |t: f32| -> [f32; 3] { std::array::from_fn(|k| s.pos[k] + s.dir[k] * t) };
        let mut done = s.age >= LIFE - 1 || s.motion & ONE_TICK != 0;
        let mut end = at(s.speed);
        if let Some((j, t)) = body {
            end = at(t);
            let o = &mut self.objects[j];
            o.wound += s.damage;
            o.attacker = s.owner as i32;
            let flesh = o.energy > 0 && o.class != 16;
            self.sound(Cue::Number(gun.body_sound), Some(end.map(|c| c as i32)));
            // Parede logo atras recebe o respingo; aqui basta o efeito no corpo.
            let kind = gun.impact[if flesh { 2 } else { 1 }];
            if kind >= 0 || flesh {
                self.effect(if flesh { Effect::Blood } else { Effect::Splinters }, end);
            }
            done = true;
        } else if let Some(h) = wall {
            let p = h.pos.map(|c| c as i32);
            self.movers.shot(h.voxel);
            if self.break_glass(&h) {
                end = h.pos;
                done = true;
            } else if s.motion & RICOCHETS != 0 {
                // Quica perdendo parte da velocidade (0x436810).
                let down: f32 = (0..3).map(|k| s.dir[k] * h.normal[k]).sum();
                let mirrored = std::array::from_fn(|k| s.dir[k] - 1.8 * down * h.normal[k]);
                s.dir = unit(mirrored).0;
                end = std::array::from_fn(|k| h.pos[k] + h.normal[k]);
                if s.speed >= 4.0 {
                    s.speed *= 0.6;
                }
                self.sound(Cue::Number(gun.wall_sound), Some(p));
            } else {
                end = h.pos;
                done = true;
                let n = usize::try_from(gun.wall_kind).ok();
                let sound = self.world.materials.get(h.material as usize).zip(n).map_or(-1, |(m, n)| m.impact[n & 7]);
                self.sound(Cue::Number(sound), Some(p));
                if gun.impact[0] >= 0 {
                    self.effect(Effect::Wall { normal: h.normal }, end);
                }
            }
        }
        s.pos = end;
        // `napalm` e `dymienie`: fogo e rastro de fumaca (forma e escolha do port).
        if gun.napalm {
            self.effect(Effect::Flame, end);
        } else if gun.smoke > 0 && self.tick & 1 == 0 {
            self.effect(Effect::Smoke, end);
        }
        if !done {
            let fall = match s.motion {
                m if m & DROPS != 0 => {
                    if s.speed > 2.0 {
                        s.speed -= 1.0;
                    }
                    0.1
                }
                m if m & CURVES != 0 => 0.01,
                _ => 0.0,
            };
            s.dir[2] += fall;
            s.dir = unit(s.dir).0;
            s.age += 1;
            return true;
        }
        if let Some(f) = gun.end_flash {
            self.flash(end, f);
        }
        let p = end.map(|c| c as i32);
        self.noise(p, 0x200);
        if gun.blast > 0 {
            self.blast(p, gun.blast, s.damage, usize::MAX, s.owner as i32);
            self.effect(Effect::Blast { size: gun.blast as f32 * 0.6 }, end);
            self.sound(Cue::Event("silna_eksplozja_standard"), Some(p));
            self.events.push(GameEvent::Shake(0x20));
        }
        false
    }

    /// Vidro quebra com qualquer tiro (0x462360).
    fn break_glass(&mut self, h: &RayHit) -> bool {
        let fragile = h.code < 1001 && self.world.materials.get(h.material as usize).is_some_and(|m| m.fragile);
        let code = match h.code {
            1002 => 1000,
            1025 => 1037,
            _ if fragile => 1037,
            _ => return false,
        };
        self.world.break_face(h.voxel, h.face, code);
        self.events.push(GameEvent::Glass { face: h.face, code });
        self.effect(Effect::Splinters, h.pos);
        self.sound(Cue::Event("szklo_standard"), Some(h.pos.map(|c| c as i32)));
        true
    }
}
