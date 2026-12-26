//! Armas e bolsos do jogador (0x46d290, 0x454650, 0x451cf0).

use crate::camera::Camera;
use super::{Cue, Game, GameEvent, GameInput, PLAYER};
use mortyr_formats::script::{Script, Shot as ShotDef, WeaponDef};

/// Tiques da troca de arma; a nova aparece na metade.
const SWAP: i32 = 0x21;
const SWAP_HALF: i32 = 0x10;
/// Duracao do chute (ferramenta 0).
const KICK: i32 = 0x20;

/// Pose do modelo na mao.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandPose {
    pub anim: i32,
    /// Meio quadro.
    pub tick: i32,
    /// 0 = em posicao, 1 = fora da tela (troca de arma).
    pub lowered: f32,
}

/// Bolsos (`bohater_ma` de cada ferramenta) e estado da arma na mao.
#[derive(Debug, Clone, PartialEq)]
pub struct Arsenal {
    pub(super) owned: Vec<i32>,
    current: usize,
    /// Arma que entra na metade da troca.
    wanted: usize,
    swap: i32,
    /// Negativo = esperando a cadencia; positivo = rajada em andamento.
    trigger: i32,
    /// Tiques da animacao de tiro; -1 = nenhuma.
    firing: i32,
    kicking: i32,
    idle: i32,
    walk: i32,
    idle_b: bool,
    pub(super) pocket: super::items::Pocket,
}

impl Arsenal {
    /// Todos os campos em inteiros, para gravar (`save.rs`).
    pub fn to_words(&self) -> Vec<i32> {
        let mut w = vec![self.owned.len() as i32];
        w.extend(&self.owned);
        w.extend([self.current as i32, self.wanted as i32, self.swap, self.trigger]);
        w.extend([self.firing, self.kicking, self.idle, self.walk, self.idle_b as i32]);
        w.extend(self.pocket.to_words());
        w
    }

    /// Inverso de [`Arsenal::to_words`]; `None` se faltar dado.
    pub fn from_words(w: &mut impl Iterator<Item = i32>) -> Option<Arsenal> {
        let n = w.next()?;
        if !(0..=1024).contains(&n) {
            return None;
        }
        let owned: Option<Vec<i32>> = (0..n).map(|_| w.next()).collect();
        let mut next = || w.next();
        Some(Arsenal {
            owned: owned?,
            current: next()? as usize,
            wanted: next()? as usize,
            swap: next()?,
            trigger: next()?,
            firing: next()?,
            kicking: next()?,
            idle: next()?,
            walk: next()?,
            idle_b: next()? != 0,
            pocket: super::items::Pocket::from_words(w)?,
        })
    }

    pub fn new(script: &Script) -> Arsenal {
        let owned: Vec<i32> = script.weapons.iter().map(|w| w.initial).collect();
        let mut a = Arsenal {
            owned,
            current: 1,
            wanted: 1,
            swap: SWAP,
            trigger: 0,
            firing: -1,
            kicking: -1,
            idle: 0,
            walk: 0,
            idle_b: false,
            pocket: Default::default(),
        };
        a.begin(script);
        a
    }

    /// Esvazia os bolsos; sobram a faca e o chute.
    pub(super) fn clear(&mut self) {
        for (i, n) in self.owned.iter_mut().enumerate() {
            *n = i32::from(i < 2);
        }
        self.current = 1;
    }

    /// Comeco de nivel: arma parada na mao; chaves nao passam de um nivel ao outro.
    pub(super) fn begin(&mut self, script: &Script) {
        self.owned.resize(script.weapons.len(), 0);
        self.pocket = Default::default();
        for (n, w) in self.owned.iter_mut().zip(&script.weapons) {
            if matches!(w.item, 8..=10) {
                *n = w.initial;
            }
        }
        (self.wanted, self.swap) = (self.current, SWAP);
        (self.trigger, self.firing, self.kicking, self.idle) = (0, -1, -1, 0);
    }

    pub fn has(&self, tool: usize) -> i32 {
        self.owned.get(tool).copied().unwrap_or(0)
    }

    /// Enche todos os bolsos (tecla de teste do port).
    pub fn fill(&mut self, script: &Script) {
        for (n, w) in self.owned.iter_mut().zip(&script.weapons) {
            if (0x28..=0x30).contains(&w.item) || (0..8).contains(&w.item) || (0x12..=0x1B).contains(&w.item) {
                *n = w.max.max(1);
            }
        }
    }

    pub fn current(&self) -> usize {
        self.current
    }

    /// Municao da arma na mao; `None` se ela nao gasta.
    pub fn ammo(&self, script: &Script) -> Option<i32> {
        let n = script.weapons.get(self.current)?.ammo;
        usize::try_from(n).ok().map(|n| self.has(n))
    }

    /// Guarda `amount` respeitando o maximo; `false` se ja estava cheio.
    pub(super) fn add(&mut self, script: &Script, tool: usize, amount: i32) -> bool {
        let max = script.weapons.get(tool).map_or(0, |w| w.max);
        match self.owned.get_mut(tool) {
            Some(n) if *n < max => {
                *n = (*n + amount).min(max);
                true
            }
            _ => false,
        }
    }

    /// Tem na mao uma chave do tipo dado (8, 9 ou 10)?
    pub fn has_key(&self, script: &Script, key: i32) -> bool {
        script.tool_of(key).and_then(|t| self.owned.get(t)).is_some_and(|n| *n > 0)
    }

    /// Gasta uma chave do tipo dado (8, 9 ou 10).
    pub(super) fn take_key(&mut self, script: &Script, key: i32) -> bool {
        let Some(n) = script.tool_of(key).and_then(|t| self.owned.get_mut(t)).filter(|n| **n > 0) else {
            return false;
        };
        *n -= 1;
        true
    }

    /// Troca sem perguntar (arma recem-recolhida).
    pub(super) fn force(&mut self, tool: usize) {
        (self.wanted, self.swap) = (tool, 0);
    }

    fn loaded(&self, w: &WeaponDef) -> bool {
        usize::try_from(w.ammo).map_or(true, |n| self.has(n) > 0)
    }

    fn usable(&self, script: &Script, t: usize) -> bool {
        // 0 e o chute, que tem botao proprio.
        t > 0 && script.weapons.get(t).is_some_and(|w| w.damage > 0 && self.has(t) > 0 && self.loaded(w))
    }

    /// Proxima arma utilizavel na direcao da roda.
    fn cycle(&self, script: &Script, step: i32) -> Option<usize> {
        let n = script.weapons.len() as i32;
        let from = self.wanted as i32;
        (1..n).map(|k| (from + k * step.signum()).rem_euclid(n) as usize).find(|t| self.usable(script, *t))
    }

    /// Melhor arma com municao que nao exploda na cara.
    fn best(&self, script: &Script) -> usize {
        (1..script.weapons.len()).rev().find(|t| self.usable(script, *t) && script.weapons[*t].blast < 1).unwrap_or(1)
    }

    pub fn pose(&self, script: &Script) -> Option<HandPose> {
        if self.kicking >= 0 {
            let w = script.weapons.first()?;
            return Some(HandPose { anim: w.anim, tick: self.kicking.min(KICK - 1), lowered: 0.0 });
        }
        let w = script.weapons.get(self.current)?;
        let [still, walk, a, a_len, b, b_len, shot, delay] = w.frames;
        let tick = if self.firing >= 0 {
            shot + self.firing
        } else if self.idle > delay {
            let (start, len) = if self.idle_b { (b, b_len) } else { (a, a_len) };
            start + (self.idle - delay).min(len - 1)
        } else {
            still + if walk > 0 { self.walk % walk } else { 0 }
        };
        let d = (self.swap - SWAP_HALF).abs() as f32 / SWAP_HALF as f32;
        Some(HandPose { anim: w.anim, tick, lowered: 1.0 - d.min(1.0) })
    }

    /// Contadores das animacoes de andar e de espera.
    fn animate(&mut self, script: &Script, moving: bool) {
        let Some(w) = script.weapons.get(self.current) else { return };
        let [_, walk, _, a_len, _, b_len, _, delay] = w.frames;
        if moving || self.walk % walk.max(1) != 0 {
            self.walk += 1;
            if !moving && self.walk % walk.max(1) == 0 {
                self.walk = 0;
            }
        }
        self.idle += 1;
        if moving || self.firing >= 0 {
            self.idle = 0;
        } else if self.idle > delay + if self.idle_b { b_len } else { a_len } {
            self.idle = 0;
            self.idle_b = !self.idle_b;
        }
    }
}

impl Game {
    /// Troca, gatilho e disparos do jogador.
    pub(super) fn arsenal_step(&mut self, input: GameInput) {
        let script = self.script.clone();
        if let Some(t) = input.select {
            self.select(t);
        } else if input.wheel != 0 {
            if let Some(t) = self.arsenal.cycle(&script, input.wheel) {
                self.select(t);
            }
        }
        let a = &mut self.arsenal;
        if a.swap < SWAP {
            a.swap += 1;
            if a.swap == SWAP_HALF {
                (a.current, a.firing, a.trigger) = (a.wanted, -1, 0);
            }
        }
        if a.kicking >= 0 {
            a.kicking += 1;
            if a.kicking == KICK {
                a.kicking = -1;
            }
        } else if input.kick && a.trigger <= 0 && a.swap >= SWAP {
            a.kicking = 0;
        }
        if self.arsenal.kicking == 1 {
            self.fire_weapon(0, 0);
        }
        let Some(gun) = script.weapons.get(self.arsenal.current) else { return };
        let a = &mut self.arsenal;
        if a.trigger < 0 {
            a.trigger += 1;
        }
        let ready = a.trigger == 0 && a.firing < 0 && a.swap >= SWAP && a.kicking < 0;
        if input.fire && ready {
            if a.loaded(gun) {
                (a.firing, a.trigger) = (0, 1);
                let quiet = a.power(super::Power::Silencer) > 0;
                self.sound(if quiet { Cue::Quiet(gun.sound) } else { Cue::Number(gun.sound) }, None);
            } else {
                let best = a.best(&script);
                self.sound(Cue::Number(4), None);
                self.select(best);
            }
        }
        let t = self.arsenal.firing;
        if t >= 0 {
            for k in (0..gun.shots.len()).filter(|k| gun.shots[*k].delay == t) {
                if self.arsenal.loaded(gun) {
                    self.fire_weapon(self.arsenal.current, k);
                }
            }
            let a = &mut self.arsenal;
            a.firing += 1;
            if a.firing >= gun.cooldown {
                (a.firing, a.trigger) = (-1, 0);
                if !a.loaded(gun) {
                    let best = a.best(&script);
                    self.select(best);
                } else if gun.reload > 0 {
                    // A arma desce e volta carregada.
                    let spent = a.ammo(&script).unwrap_or(1);
                    if gun.reload == 1 || spent % gun.reload == 0 {
                        a.force(a.current);
                    }
                }
            }
        }
        let moving = self.player.ahead.abs() > 0x10 || self.player.side.abs() > 0x10;
        self.arsenal.animate(&script, moving);
    }

    fn select(&mut self, t: usize) {
        let script = self.script.clone();
        let a = &mut self.arsenal;
        if t == a.wanted || a.swap < SWAP || a.kicking >= 0 {
            return;
        }
        let Some(w) = script.weapons.get(t).filter(|w| w.damage > 0) else { return };
        let msg = if a.has(t) < 1 {
            format!("not available: {}", w.name)
        } else if !a.loaded(w) {
            format!("no ammo for: {}", w.name)
        } else {
            a.force(t);
            format!("selected weapon: {}", w.name)
        };
        self.events.push(GameEvent::Message(msg));
    }

    /// Boca da arma, ou o olho se houver parede entre os dois.
    pub(super) fn muzzle(&self, look: &Camera, shot: &ShotDef) -> [f32; 3] {
        let (f, r, u) = (look.forward(), look.right(), look.up());
        let scale = self.player.height_scale() as f32 / 32.0;
        let [x, y, z] = shot.pos.map(|v| v as f32);
        let p = self.player.pos.map(|c| c as f32);
        // A altura e medida dos pes; o resto gira com a camera.
        let eye = self.player.bob() as f32;
        let rise = (-z - eye) * scale;
        let eye_pos = [p[0], p[1], p[2] - eye * scale];
        let muzzle: [f32; 3] = std::array::from_fn(|i| eye_pos[i] + r[i] * x + f[i] * y + u[i] * rise);
        let (to, dist) = super::unit(std::array::from_fn(|i| muzzle[i] - eye_pos[i]));
        if self.world.ray(eye_pos, to, dist, false).is_some() {
            eye_pos
        } else {
            muzzle
        }
    }

    /// Um projetil da rajada (0x452520): sai da boca da arma na direcao do olhar.
    fn fire_weapon(&mut self, weapon: usize, k: usize) {
        let script = self.script.clone();
        let gun = &script.weapons[weapon];
        let Some(shot) = gun.shots.get(k) else { return };
        if weapon == 0 {
            self.sound(Cue::Number(gun.sound), None);
        }
        let look = self.look;
        let (f, u) = (look.forward(), look.up());
        let from = self.muzzle(&look, shot);
        let j = self.jitter();
        let spread = gun.player_spread;
        let lift = shot.rise as f32 / 4096.0;
        let dir = std::array::from_fn(|i| f[i] + u[i] * lift + j[i] * spread);
        self.shoot(PLAYER, weapon, from, dir);
        if let Ok(n) = usize::try_from(gun.ammo) {
            if let Some(n) = self.arsenal.owned.get_mut(n) {
                *n = (*n - 1).max(0);
            }
        }
        self.player.ahead -= gun.recoil * 4;
    }
}
