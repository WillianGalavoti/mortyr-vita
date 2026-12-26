//! Portas, elevadores e plataformas: voxels filhos com estado != 0
//! (docs/03-mapas.md, secao 5).
//!
//! Cada estado e uma funcao da tabela 0x5672a0 do executavel, chamada uma vez
//! por tique (0x464da0). Os estados pares esperam (toque, chave ou gatilho) e
//! os impares movem o voxel e passam a espera seguinte.

use crate::player::{CollisionWorld, Player};
use mortyr_formats::mapa::Face;
use mortyr_formats::voxa::Trigger;
use mortyr_formats::Level;

/// Sub-estados (+0x3C).
const MOVING: i32 = 2;
const WAITING: i32 = 3;
const TOUCHED: i32 = 4;

/// Flutuacao (0x4c2660) e balanco fraco (0x4c26e0), unidades por tique.
const FLOAT: [i32; 32] = [
    -2, -2, -1, -1, -1, -1, -1, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 1, 1, 1, 1, 1, 0, 0, -1, -1, -1, -1, -1, -2, -2,
];
const SWAY: [i32; 32] =
    [0, 0, 0, 0, -1, -1, -1, -1, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, -1, -1, -1, -1];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoverSound {
    /// Sons padrao do GLOS.STD.
    Door,
    Lift,
    Number(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoverEvent {
    Sound { sound: MoverSound, pos: [i32; 3] },
    /// Tocou numa porta trancada sem ter a chave (tipo 8, 9 ou 10).
    NeedKey(i32),
    /// Leu um papel: mostrar `noteNNN.bmp`.
    Note(i32),
}

#[derive(Debug, Clone)]
pub struct Mover {
    pub voxel: usize,
    /// Voxel de primeiro nivel que o contem (visibilidade).
    pub parent: usize,
    pub center: [i32; 3],
    pub half: [i32; 3],
    pub first_face: usize,
    /// Faces com os vertices e a caixa ja movidos.
    pub faces: Vec<Face>,
    link: i32,
    travel: i32,
    pub state: i32,
    pub counter: i32,
    sound: i32,
    pub key: i32,
    pub sub: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Movers {
    pub list: Vec<Mover>,
    pub triggers: Vec<Trigger>,
}

/// Dispara um gatilho: apaga o proprio e liga o seguinte.
pub fn fire(triggers: &mut [Trigger], link: i32) {
    if link < 0 {
        return;
    }
    let Some(t) = triggers.get_mut(link as usize & 0x1FF) else { return };
    t.active = false;
    let next = t.next;
    if next >= 0 {
        if let Some(n) = triggers.get_mut(next as usize & 0x1FF) {
            n.active = true;
        }
    }
}

/// O que um estado faz.
#[derive(Clone, Copy)]
enum Step {
    /// Espera o toque ou o gatilho e passa ao estado dado.
    Wait(i32),
    /// Espera tambem a chave.
    Locked(i32),
    /// Espera de elevador; com balanco ele volta sozinho.
    LiftWait(i32, bool),
    /// Espera balancando (plataformas sobre agua).
    SwayWait(i32),
    /// Move o voxel inteiro no eixo, com arranque e freada.
    Slide { axis: usize, sign: i32, next: i32 },
    /// Estica ou encolhe a porta: so a ponta anda.
    Stretch { axis: usize, sign: i32, next: i32 },
    /// Idem, 1 unidade por tique (portas pesadas).
    Heavy { axis: usize, sign: i32, next: i32 },
    /// Porta que sobe (-8) ou desce (+8) dobrando as bordas.
    Fold { side: usize, sign: i32, next: i32 },
    Lift { speed: i32, next: i32 },
    Float,
    /// Flutua 150 tiques e parte.
    FloatThen(i32),
    /// Viagem longa: ticks, velocidade maxima, inicio da freada.
    Ride { axis: usize, sign: i32, ticks: i32, max: i32, brake: i32, next: i32 },
    Paper,
    Nothing,
}

fn step(state: i32) -> Step {
    use Step::*;
    match state {
        1 => Float,
        2 => SwayWait(3),
        3 => Ride { axis: 0, sign: 1, ticks: 0x87, max: 0x18, brake: 0x6F, next: 4 },
        4 => SwayWait(5),
        5 => Ride { axis: 0, sign: -1, ticks: 0x87, max: 0x18, brake: 0x6F, next: 2 },
        6 | 8 | 10 | 12 | 16 | 18 | 20 | 22 | 32 | 34 | 36 | 38 | 40 | 42 | 44 | 46 => Wait(state + 1),
        7 => Slide { axis: 0, sign: -1, next: 8 },
        9 => Slide { axis: 0, sign: 1, next: 6 },
        11 => Slide { axis: 1, sign: 1, next: 12 },
        13 => Slide { axis: 1, sign: -1, next: 10 },
        14 => FloatThen(15),
        15 => Ride { axis: 1, sign: -1, ticks: 0x55, max: 0x10, brake: 0x45, next: 1 },
        17 => Fold { side: 1, sign: -1, next: 18 },
        19 => Fold { side: 1, sign: 1, next: 16 },
        21 => Fold { side: 0, sign: -1, next: 22 },
        23 => Fold { side: 0, sign: 1, next: 20 },
        24 | 28 => LiftWait(state + 1, true),
        26 | 30 => LiftWait(state + 1, false),
        25 => Lift { speed: 4, next: 26 },
        27 => Lift { speed: -4, next: 24 },
        29 => Lift { speed: 8, next: 30 },
        31 => Lift { speed: -8, next: 28 },
        33 => Stretch { axis: 1, sign: 1, next: 34 },
        35 => Stretch { axis: 1, sign: -1, next: 32 },
        37 => Stretch { axis: 1, sign: -1, next: 38 },
        39 => Stretch { axis: 1, sign: 1, next: 36 },
        41 => Stretch { axis: 0, sign: 1, next: 42 },
        43 => Stretch { axis: 0, sign: -1, next: 40 },
        45 => Stretch { axis: 0, sign: -1, next: 46 },
        47 => Stretch { axis: 0, sign: 1, next: 44 },
        // 48 (superficie de agua ondulando) nao aparece nos 42 niveis.
        // Portas pesadas: grupos de 4 (abre/fecha), de 50 a 81.
        50..=81 if state % 2 == 0 => {
            // O exe manda o 76 para o 61 em vez do 77: a porta com chave do nivel 29
            // volta ao lugar e dai em diante abre sem chave.
            let next = if state == 76 { 61 } else { state + 1 };
            if state < 66 { Wait(next) } else { Locked(next) }
        }
        51..=81 => {
            let k = (state - 51) % 16 / 2;
            let sign = [1, -1, -1, 1][(k % 4) as usize];
            // Cada par vai e volta: o primeiro leva a espera seguinte, o segundo a anterior.
            let next = if k % 2 == 0 { state + 1 } else { state - 3 };
            Heavy { axis: if k < 4 { 1 } else { 0 }, sign, next }
        }
        82 => Wait(83),
        83 => Paper,
        _ => Nothing,
    }
}

impl Movers {
    pub fn new(level: &Level) -> Movers {
        let vx = &level.vox.voxels;
        let mut parent = 0;
        let mut list = Vec::new();
        for (i, v) in vx.iter().enumerate() {
            if v.is_top_level() {
                parent = i;
            }
            if !v.is_mover() {
                continue;
            }
            let u = v.unknown;
            list.push(Mover {
                voxel: i,
                parent,
                center: v.center,
                half: v.half,
                first_face: v.faces().start,
                faces: level.map.faces.get(v.faces()).unwrap_or(&[]).to_vec(),
                link: u[0],
                travel: u[1],
                state: u[2],
                counter: u[3],
                sound: u[4],
                key: u[5],
                sub: u[6],
            });
        }
        Movers { list, triggers: level.vox.triggers() }
    }

    /// Movel parado cujo gatilho ja disparou: vai partir.
    pub fn called(&self, m: &Mover) -> bool {
        m.sub != MOVING && self.triggers.get(m.link.max(0) as usize).is_some_and(|t| m.link >= 0 && t.waits && t.active)
    }

    pub fn get(&self, voxel: usize) -> Option<&Mover> {
        self.list.iter().find(|m| m.voxel == voxel)
    }

    /// Um tique de todos os voxels moveis. `take_key` consome uma chave do tipo
    /// dado, se o jogador a tiver.
    pub fn tick(
        &mut self,
        world: &mut CollisionWorld,
        take_key: &mut dyn FnMut(i32) -> bool,
        events: &mut Vec<MoverEvent>,
    ) {
        for m in &mut self.list {
            if m.tick(&mut self.triggers, take_key, events) {
                world.move_faces(m.voxel, m.center, &m.faces, m.first_face);
            }
        }
    }

    /// O corpo encostou nestes voxels (0x459460): elevadores empurram qualquer
    /// um; so o jogador ativa.
    pub fn touch(&mut self, voxels: &[u32], push: &mut [i32; 3], is_player: bool) {
        for v in voxels {
            let Some(m) = self.list.iter_mut().find(|m| m.voxel == *v as usize && m.state > 0) else { continue };
            if let Some((axis, d)) = m.push() {
                push[axis] = d;
            }
            if is_player && m.sub == WAITING {
                m.sub = TOUCHED;
            }
        }
    }

    /// Tiro num voxel com chave -1: vale como ativacao (0x462360 grava -2).
    pub fn shot(&mut self, voxel: u32) {
        if let Some(m) = self.list.iter_mut().find(|m| m.voxel == voxel as usize && m.key == -1) {
            m.key = -2;
        }
    }

    pub fn touch_player(&mut self, p: &mut Player) {
        let touched = std::mem::take(&mut p.contact.touched);
        self.touch(&touched, &mut p.push, true);
        p.contact.touched = touched;
    }
}

impl Mover {
    /// Gatilho ligado (-1 = nenhum).
    pub fn link(&self) -> i32 {
        self.link
    }

    /// Gatilho ligado e curso, para diagnostico.
    pub fn describe(&self) -> String {
        format!("gatilho {} curso {}", self.link, self.travel)
    }

    /// Passo com arranque e freada: 4 por tique no meio (0x4667e0).
    fn ramp(&self) -> Option<i32> {
        let t = self.travel / 4;
        let c = self.counter;
        (c < t + 3).then(|| if c > t - 1 { t + 3 - c } else { c.min(4) })
    }

    fn ride(&self, ticks: i32, max: i32, brake: i32) -> i32 {
        if self.counter > brake { ticks - self.counter } else { self.counter.min(max) }
    }

    /// Deslocamento imposto a quem encosta (tabela 0x70a04c): (eixo, unidades).
    fn push(&self) -> Option<(usize, i32)> {
        let c = self.counter;
        match step(self.state) {
            Step::Float | Step::FloatThen(_) => Some((2, FLOAT[c as usize & 31])),
            Step::SwayWait(_) if c < 0x80 => Some((2, SWAY[c as usize & 31])),
            Step::Ride { axis, sign, ticks, max, brake, .. } if c < ticks => Some((axis, sign * self.ride(ticks, max, brake))),
            Step::LiftWait(_, true) => Some((2, if c < 4 { 1 } else if c < 0x3C { 0 } else { -1 })),
            Step::Lift { speed, .. } if c < self.travel / speed.abs() => Some((2, speed)),
            // Portas pesadas empurram ao voltar, so no comeco (0x49dc90...).
            Step::Heavy { axis, sign, .. } if c < 15 && (self.state - 51) % 4 == 2 => Some((axis, 2 * sign)),
            _ => None,
        }
    }

    fn go(&mut self, state: i32) {
        self.state = state;
        self.counter = 0;
    }

    fn play(&self, at: i32, default: Option<MoverSound>, events: &mut Vec<MoverEvent>) {
        if self.counter != at || self.sound <= -2 {
            return;
        }
        let sound = if self.sound >= 0 { Some(MoverSound::Number(self.sound)) } else { default };
        events.extend(sound.map(|sound| MoverEvent::Sound { sound, pos: self.center }));
    }

    /// Move o voxel inteiro (centro e caixa das faces).
    fn shift(&mut self, axis: usize, d: i32) -> bool {
        self.center[axis] += d;
        for f in &mut self.faces {
            f.unknown[axis] += d as i16;
        }
        d != 0
    }

    /// Anda so com a ponta da porta (0x468260): a face 0 inteira e dois
    /// vertices de cada uma das quatro laterais.
    fn stretch(&mut self, axis: usize, d: i32) -> bool {
        for (i, f) in self.faces.iter_mut().take(5).enumerate() {
            for v in &mut f.verts[..if i == 0 { 4 } else { 2 }] {
                v[axis] += d as i16;
            }
            f.unknown[axis] += d as i16;
        }
        // 0x468360: a caixa do voxel cresce para cobrir os vertices.
        for v in self.faces.iter().flat_map(|f| &f.verts) {
            for k in 0..3 {
                self.half[k] = self.half[k].max((v[k] as i32).abs());
            }
        }
        d != 0
    }

    /// Porta que sobe dobrando: a borda muda 1 para o lado a cada 8 de altura.
    /// No eixo x (estados 20-23, sem uso nos niveis) os sinais sao [SUPOSICAO].
    fn fold(&mut self, side: usize, sign: i32) -> bool {
        const SIDES: [[i32; 4]; 5] = [[1, -1, -1, 1], [-1, 1, 0, 0], [1, 1, 0, 0], [1, -1, 0, 0], [-1, -1, 0, 0]];
        for (i, f) in self.faces.iter_mut().take(5).enumerate() {
            for (k, v) in f.verts.iter_mut().enumerate().take(if i == 0 { 4 } else { 2 }) {
                v[side] -= (SIDES[i][k] * sign) as i16;
                v[2] += (8 * sign) as i16;
            }
            f.unknown[2] += (8 * sign) as i16;
        }
        true
    }

    /// Esperas 0x467dd0, 0x467f10 (com chave) e 0x467c30 (elevador).
    #[allow(clippy::too_many_arguments)]
    fn wait(
        &mut self,
        window: std::ops::RangeInclusive<i32>,
        end: i32,
        next: i32,
        (locked, bob): (bool, bool),
        triggers: &mut [Trigger],
        take_key: &mut dyn FnMut(i32) -> bool,
        events: &mut Vec<MoverEvent>,
    ) -> bool {
        let c = self.counter;
        if !window.contains(&c) {
            if c >= end {
                fire(triggers, self.link);
                self.go(next);
                return false;
            }
            self.sub = MOVING;
            self.counter += 1;
            return bob && self.shift(2, if c < 4 { 1 } else if c < 0x3C { 0 } else { -1 });
        }
        let trigger = (self.link >= 0).then(|| triggers.get(self.link as usize & 0x1FF).copied()).flatten();
        if let Some(t) = trigger.filter(|t| t.waits) {
            if t.active {
                self.counter += 1;
            }
            return false;
        }
        if locked && self.key < -1 {
            self.key = -1;
            self.counter = window.end() + 1;
            return false;
        }
        if self.sub != TOUCHED {
            self.sub = WAITING;
            if bob {
                self.counter += 1;
            }
            return false;
        }
        if locked {
            if self.key > 0 && take_key(self.key) {
                self.key = 0;
            } else if self.key != 0 {
                if self.key > 0 {
                    events.push(MoverEvent::NeedKey(self.key));
                }
                self.sub = WAITING;
                return false;
            }
        }
        self.counter = window.end() + 1;
        false
    }

    /// `true` se as faces mudaram.
    fn tick(
        &mut self,
        triggers: &mut [Trigger],
        take_key: &mut dyn FnMut(i32) -> bool,
        events: &mut Vec<MoverEvent>,
    ) -> bool {
        let c = self.counter;
        let door = Some(MoverSound::Door);
        match step(self.state) {
            Step::Wait(next) => self.wait(0x11..=0x1B, 0x20, next, (false, false), triggers, take_key, events),
            Step::Locked(next) => self.wait(0x11..=0x1B, 0x20, next, (true, false), triggers, take_key, events),
            Step::LiftWait(next, bob) => self.wait(0x31..=0x3B, 0x40, next, (false, bob), triggers, take_key, events),
            Step::SwayWait(next) => {
                let moved = c < 0x80 && self.shift(2, SWAY[c as usize & 31]);
                let held = (0x11..0x7C).contains(&c)
                    && self.link >= 0
                    && triggers.get(self.link as usize & 0x1FF).is_some_and(|t| t.waits && !t.active);
                if c >= 0x80 {
                    fire(triggers, self.link);
                    self.go(next);
                } else if !held {
                    self.counter += 1;
                }
                moved
            }
            Step::Slide { axis, sign, next } | Step::Stretch { axis, sign, next } => {
                self.play(2, door, events);
                let Some(d) = self.ramp() else {
                    self.go(next);
                    return false;
                };
                self.counter += 1;
                match step(self.state) {
                    Step::Slide { .. } => self.shift(axis, sign * d),
                    _ => self.stretch(axis, sign * d),
                }
            }
            Step::Heavy { axis, sign, next } => {
                self.play(1, door, events);
                if c >= self.travel {
                    self.go(next);
                    return false;
                }
                self.counter += 1;
                self.stretch(axis, sign)
            }
            Step::Fold { side, sign, next } => {
                self.play(2, door, events);
                if c >= self.travel / 8 {
                    self.go(next);
                    return false;
                }
                self.counter += 1;
                self.fold(side, sign)
            }
            Step::Lift { speed, next } => {
                self.play(4, Some(MoverSound::Lift), events);
                if c >= self.travel / speed.abs() {
                    self.go(next);
                    return false;
                }
                self.counter += 1;
                self.shift(2, speed)
            }
            Step::Float => {
                self.counter = (c + 1) & 31;
                self.shift(2, FLOAT[c as usize & 31])
            }
            Step::FloatThen(next) => {
                if c >= 0x96 {
                    self.go(next);
                    return false;
                }
                self.counter += 1;
                self.shift(2, FLOAT[c as usize & 31])
            }
            Step::Ride { axis, sign, ticks, max, brake, next } => {
                self.play(if axis == 0 { 2 } else { 1 }, None, events);
                if c >= ticks {
                    self.go(next);
                    return false;
                }
                let d = sign * self.ride(ticks, max, brake);
                self.counter += 1;
                self.shift(axis, d)
            }
            Step::Paper => {
                if c == 4 {
                    events.push(MoverEvent::Note(self.travel));
                }
                self.counter = (c + 1).min(0x14);
                false
            }
            Step::Nothing => false,
        }
    }
}
