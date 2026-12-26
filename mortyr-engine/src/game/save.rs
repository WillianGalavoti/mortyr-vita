//! Jogo gravado no formato do port [DERIVADO].
//!
//! O original grava uma copia das suas tabelas na memoria (`gameNN.sav`, 1,3 MB,
//! 0x46b2d0), que so serve para aquele exe. O port grava o nivel, a dificuldade,
//! o que o jogador trouxe ao entrar e os comandos de cada tique: como `Game` e
//! deterministico, carregar = refazer os tiques a partir do comeco do nivel.
//!
//! Arquivo (inteiros em little-endian):
//! `MORTYRSV` | versao u32 | nome (u32 + bytes) | nivel i32 | dificuldade u32 |
//! tem_carga u32 | carga (u32 n + n i32) | tiques u32 | corridas u32 |
//! corridas de (repeticoes u32, registro de 28 bytes).

use super::{Arsenal, GameInput, Loadout, Power};
use crate::camera::Camera;
use crate::player::PlayerInput;

const MAGIC: &[u8; 8] = b"MORTYRSV";
pub const SAVE_VERSION: u32 = 1;

/// Comandos e camera de um tique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickRecord {
    pub input: GameInput,
    pub look: Camera,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SaveGame {
    /// Texto mostrado no menu.
    pub name: String,
    pub level: i32,
    pub difficulty: usize,
    pub carry: Option<Loadout>,
    pub ticks: Vec<TickRecord>,
}

fn flags(i: &GameInput) -> u32 {
    let w = &i.walk;
    [w.forward, w.back, w.left, w.right, w.jump, w.crouch, w.walk, w.booster, i.fire, i.kick, i.use_item]
        .iter()
        .enumerate()
        .map(|(k, b)| (*b as u32) << k)
        .sum()
}

fn encode_tick(t: &TickRecord, out: &mut Vec<u8>) {
    let i = &t.input;
    out.extend(flags(i).to_le_bytes()[..2].iter());
    out.push(i.select.map_or(255, |s| s.min(254) as u8));
    out.push(i.toggle.map_or(0, |p| p as u8));
    out.push(i.wheel.clamp(-128, 127) as i8 as u8);
    out.push(i.item_step.clamp(-128, 127) as i8 as u8);
    out.extend([0, 0]);
    for f in [t.look.pos[0], t.look.pos[1], t.look.pos[2], t.look.yaw, t.look.pitch] {
        out.extend(f.to_bits().to_le_bytes());
    }
}

const TICK_BYTES: usize = 28;

fn decode_tick(b: &[u8]) -> TickRecord {
    let fl = u16::from_le_bytes([b[0], b[1]]) as u32;
    let bit = |k: u32| fl >> k & 1 == 1;
    let f = |o: usize| f32::from_bits(u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]));
    TickRecord {
        input: GameInput {
            walk: PlayerInput {
                forward: bit(0),
                back: bit(1),
                left: bit(2),
                right: bit(3),
                jump: bit(4),
                crouch: bit(5),
                walk: bit(6),
                booster: bit(7),
            },
            fire: bit(8),
            kick: bit(9),
            use_item: bit(10),
            select: (b[2] != 255).then_some(b[2] as usize),
            toggle: Power::from_item(b[3] as i32),
            wheel: b[4] as i8 as i32,
            item_step: b[5] as i8 as i32,
        },
        look: Camera { pos: [f(8), f(12), f(16)], yaw: f(20), pitch: f(24) },
    }
}

impl Loadout {
    pub fn to_words(&self) -> Vec<i32> {
        let mut w = vec![self.energy, self.shield];
        w.extend(self.arsenal.to_words());
        w
    }

    pub fn from_words(w: &[i32]) -> Option<Loadout> {
        let mut it = w.iter().copied();
        let energy = it.next()?;
        let shield = it.next()?;
        let arsenal = Arsenal::from_words(&mut it)?;
        Some(Loadout { energy, shield, arsenal })
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.at..self.at + n).ok_or("arquivo gravado cortado")?;
        self.at += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
}

impl SaveGame {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = MAGIC.to_vec();
        let u = |o: &mut Vec<u8>, v: u32| o.extend(v.to_le_bytes());
        u(&mut o, SAVE_VERSION);
        u(&mut o, self.name.len() as u32);
        o.extend(self.name.as_bytes());
        u(&mut o, self.level as u32);
        u(&mut o, self.difficulty as u32);
        match &self.carry {
            Some(c) => {
                let w = c.to_words();
                u(&mut o, 1);
                u(&mut o, w.len() as u32);
                for x in w {
                    o.extend(x.to_le_bytes());
                }
            }
            None => u(&mut o, 0),
        }
        u(&mut o, self.ticks.len() as u32);
        // Corridas de tiques iguais: parado ou correndo reto repete muito.
        let mut runs: Vec<(u32, &TickRecord)> = Vec::new();
        for t in &self.ticks {
            match runs.last_mut() {
                Some((n, last)) if *last == t => *n += 1,
                _ => runs.push((1, t)),
            }
        }
        u(&mut o, runs.len() as u32);
        for (n, t) in runs {
            u(&mut o, n);
            encode_tick(t, &mut o);
        }
        o
    }

    pub fn from_bytes(b: &[u8]) -> Result<SaveGame, String> {
        let mut r = Reader { b, at: 0 };
        if r.take(8)? != MAGIC {
            return Err("nao e um jogo gravado do port".into());
        }
        let v = r.u32()?;
        if v != SAVE_VERSION {
            return Err(format!("versao {v} do arquivo gravado; esperava {SAVE_VERSION}"));
        }
        let n = r.u32()? as usize;
        let name = String::from_utf8_lossy(r.take(n.min(256))?).into_owned();
        let level = r.u32()? as i32;
        let difficulty = r.u32()? as usize;
        let carry = if r.u32()? != 0 {
            let n = r.u32()? as usize;
            let words: Result<Vec<i32>, String> = (0..n.min(4096)).map(|_| r.u32().map(|x| x as i32)).collect();
            Some(Loadout::from_words(&words?).ok_or("carga invalida")?)
        } else {
            None
        };
        let total = r.u32()? as usize;
        let runs = r.u32()?;
        let mut ticks = Vec::with_capacity(total.min(1 << 22));
        for _ in 0..runs {
            let n = r.u32()? as usize;
            let t = decode_tick(r.take(TICK_BYTES)?);
            if ticks.len() + n > total {
                return Err("tiques a mais no arquivo gravado".into());
            }
            ticks.extend(std::iter::repeat(t).take(n));
        }
        if ticks.len() != total {
            return Err("tiques a menos no arquivo gravado".into());
        }
        Ok(SaveGame { name, level, difficulty: difficulty.min(3), carry, ticks })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_round_trip() {
        let mut t = TickRecord {
            input: GameInput::default(),
            look: Camera { pos: [1.5, -2.25, 3.0], yaw: 0.7, pitch: -0.1 },
        };
        let mut ticks = vec![t; 5];
        t.input.walk.forward = true;
        t.input.fire = true;
        t.input.select = Some(3);
        t.input.wheel = -1;
        t.input.toggle = Some(Power::Flashlight);
        ticks.push(t);
        let s = SaveGame { name: "nivel 1".into(), level: 1, difficulty: 2, carry: None, ticks };
        let back = SaveGame::from_bytes(&s.to_bytes()).unwrap();
        assert_eq!(back, s);
    }
}
