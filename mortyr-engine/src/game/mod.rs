//! Regras do jogo: um passo de 40 ms do nivel inteiro (laco em 0x44e0a0).
//!
//! Ordem do tique: jogador, objetos, portas e elevadores, projeteis.
//! Nada aqui desenha nem toca som; tudo sai como [`GameEvent`].

mod ai;
mod items;
mod objects;
mod save;
mod shots;
mod weapons;

pub use ai::Mind;
pub use items::Power;
pub use objects::{Body, Object, ObjectState};
pub use save::{SaveGame, TickRecord, SAVE_VERSION};
pub use shots::{Flash, Shot, Target};
pub use weapons::{Arsenal, HandPose};

use crate::movers::{fire, MoverEvent, MoverSound, Movers};
use crate::player::{CollisionWorld, Player, PlayerInput};
use crate::Camera;
use mortyr_formats::script::Script;
use mortyr_formats::voxa::Zone;
use mortyr_formats::{IcFile, Level};
use std::rc::Rc;

/// Objeto 0 e sempre o jogador.
pub const PLAYER: usize = 0;
/// Dano sem dono (fogo, queda, agua).
pub const NOBODY: i32 = -1;

/// Tiques da queda da camera na morte e espera ate aceitar o reinicio (0x452520).
const DEATH_FALL: i32 = 32;
const DEATH_WAIT: i32 = 65;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// Evento do GLOS.STD (`boh_rana`...).
    Event(&'static str),
    Number(i32),
    /// Numero, com metade do volume (tiro com silenciador).
    Quiet(i32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// Poeira e faisca na parede.
    Wall { normal: [f32; 3] },
    Blood,
    /// Explosao; tamanho em unidades.
    Blast { size: f32 },
    /// Clarao na boca da arma.
    Muzzle,
    Splinters,
    Smoke,
    /// Fumaca de `emisja_dymu`; velocidade por tique.
    Steam { vel: [f32; 3] },
    /// Lingua de fogo do lanca-chamas.
    Flame,
}

/// Avisos centrais: desenhos de 160x100 de `GFX\MENU`, na ordem em que o jogo
/// os escolhe quando ha mais de um.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Banner {
    Secret,
    GoldenKey,
    SilverKey,
    BlueKey,
}

impl Banner {
    pub const ALL: [Banner; 4] = [Banner::Secret, Banner::GoldenKey, Banner::SilverKey, Banner::BlueKey];

    pub fn file(self) -> &'static str {
        match self {
            Banner::Secret => "menu_s.bmp",
            Banner::GoldenKey => "menu_ka.bmp",
            Banner::SilverKey => "menu_kb.bmp",
            Banner::BlueKey => "menu_kc.bmp",
        }
    }

    /// Chave que falta, pelo `typ_przedmiotu` (0x468160).
    fn for_key(item: i32) -> Option<Banner> {
        match item {
            8 => Some(Banner::GoldenKey),
            9 => Some(Banner::SilverKey),
            10 => Some(Banner::BlueKey),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    /// Sem posicao = toca igual nos dois lados.
    Sound { cue: Cue, pos: Option<[i32; 3]> },
    /// Linha do registro no canto da tela (textos do TEXT.STD).
    Message(String),
    /// Aviso vermelho no centro (0x44ed10).
    Banner(Banner),
    /// Mostrar `noteNNN.bmp`.
    Note(i32),
    Effect { effect: Effect, pos: [f32; 3] },
    /// A face do MAPA mudou de textura (vidro quebrado).
    Glass { face: u32, code: i32 },
    /// Ir para o nivel dado.
    EndLevel(i32),
    EndGame,
    /// Depois de morto o jogador pediu para recomecar.
    Restart,
    Shake(i32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GameInput {
    pub walk: PlayerInput,
    pub fire: bool,
    pub kick: bool,
    /// Arma pedida pelas teclas numericas.
    pub select: Option<usize>,
    /// Passos da roda do mouse.
    pub wheel: i32,
    /// Usar o item escolhido; `item_step` troca de item.
    pub use_item: bool,
    pub item_step: i32,
    /// Liga e desliga lanterna, mochila ou oculos direto.
    pub toggle: Option<Power>,
}

/// Parametros do IC.STD por dificuldade (0 facil .. 3 dificil).
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub difficulty: usize,
    /// `redukcja_zaludnienia`: quais inimigos saem do nivel.
    pub reduction: [i32; 4],
    /// `rozrzut_pociskow`: dispersao dos tiros inimigos.
    pub spread: [f32; 4],
}

impl Rules {
    pub fn new(ic: &IcFile, difficulty: usize) -> Rules {
        let row = |key: &str, default: [f32; 4]| -> [f32; 4] {
            let found = ic.values(key).next();
            std::array::from_fn(|i| found.as_ref().and_then(|v| v.get(i)).map_or(default[i], |v| *v as f32))
        };
        Rules {
            difficulty: difficulty.min(3),
            reduction: row("redukcja_zaludnienia", [4.0, 2.0, 1.0, 0.0]).map(|v| v as i32),
            spread: row("rozrzut_pociskow", [700.0, 450.0, 200.0, 60.0]).map(|v| v * 0.01),
        }
    }
}

/// O que o jogador leva de um nivel para o outro.
#[derive(Debug, Clone, PartialEq)]
pub struct Loadout {
    pub energy: i32,
    pub shield: i32,
    pub arsenal: Arsenal,
}

#[derive(Clone)]
pub struct Game {
    pub script: Rc<Script>,
    pub rules: Rules,
    pub world: CollisionWorld,
    pub movers: Movers,
    pub player: Player,
    pub arsenal: Arsenal,
    /// Objeto 0 = jogador.
    pub objects: Vec<Object>,
    pub minds: Vec<Mind>,
    pub shots: Vec<Shot>,
    /// Claroes de tiro e de impacto (0x754ef0, 8 lugares em roda).
    flashes: [shots::Flash; 8],
    flash_at: usize,
    pub zones: Vec<Zone>,
    pub events: Vec<GameEvent>,
    pub tick: i32,
    pub kills: i32,
    /// Segredos achados e total do nivel.
    pub secrets: (i32, i32),
    /// Clarao vermelho de dor, 0..0xF0.
    pub pain: i32,
    /// Tiques desde a morte; 0 = vivo.
    pub dead: i32,
    /// O nivel acabou: nada mais anda.
    pub finished: bool,
    /// `warunek`: ator que precisa morrer ou item que falta, e a mensagem.
    condition: Option<(i32, i32, String)>,
    /// Ultimo tique na zona de saida sem cumprir o `warunek`.
    warned: i32,
    seed: u32,
    /// Posicao na tabela de dispersao (0x788ad0).
    jitter_at: usize,
    drowning: i32,
    /// Tiques seguidos em acido ou lava.
    burning: i32,
    stride: i32,
    hurt_sound: i32,
    /// Camera deste tique.
    look: Camera,
}

impl Game {
    /// `carry` = o que veio do nivel anterior; `None` = jogo novo.
    pub fn new(level: &Level, script: Rc<Script>, world: CollisionWorld, rules: Rules, carry: Option<&Loadout>) -> Game {
        let start = level.poz.player_start();
        let pos = start.map_or([0; 3], |s| s.pos.map(i32::from));
        let mut arsenal = match carry {
            Some(c) => c.arsenal.clone(),
            None => Arsenal::new(&script),
        };
        if level.stage.empty_pockets {
            arsenal.clear();
        }
        arsenal.begin(&script);
        let zones = level.vox.zones();
        let secrets = zones.iter().filter(|z| z.kind == 2).count() as i32;
        let mut g = Game {
            rules,
            world,
            movers: Movers::new(level),
            player: Player::new(pos),
            arsenal,
            objects: Vec::new(),
            minds: Vec::new(),
            shots: Vec::new(),
            flashes: Default::default(),
            flash_at: 0,
            zones,
            events: Vec::new(),
            tick: 0,
            kills: 0,
            secrets: (0, secrets),
            pain: 0,
            dead: 0,
            finished: false,
            condition: level.stage.condition.clone(),
            warned: -1000,
            seed: 0x1234,
            jitter_at: 0,
            drowning: 0,
            burning: 0,
            stride: 0,
            hurt_sound: -100,
            look: start
                .map_or(Camera { pos: [0.0; 3], yaw: 0.0, pitch: 0.0 }, |s| Camera::from_player_start(s.pos, s.angle)),
            script,
        };
        g.load_objects(level);
        if let Some(c) = carry {
            g.objects[PLAYER].energy = c.energy;
            g.objects[PLAYER].shield = c.shield;
        }
        g
    }

    pub fn loadout(&self) -> Loadout {
        let p = &self.objects[PLAYER];
        Loadout { energy: p.energy, shield: p.shield, arsenal: self.arsenal.clone() }
    }

    pub fn energy(&self) -> i32 {
        self.objects[PLAYER].energy
    }

    pub fn shield(&self) -> i32 {
        self.objects[PLAYER].shield
    }

    fn sound(&mut self, cue: Cue, pos: Option<[i32; 3]>) {
        if !matches!(cue, Cue::Number(-1) | Cue::Quiet(-1)) {
            self.events.push(GameEvent::Sound { cue, pos });
        }
    }

    fn effect(&mut self, effect: Effect, pos: [f32; 3]) {
        self.events.push(GameEvent::Effect { effect, pos });
    }

    /// Sorteio do exe (0x4a2350), de 0 a 99.
    fn percent(&mut self) -> i32 {
        self.seed = (self.seed ^ 0x2512)
            .wrapping_mul(0x4C23)
            .wrapping_add(0x5291)
            .wrapping_add((self.tick as u32).wrapping_mul(0x3591) ^ 0x2512);
        (((self.seed & 0xFFFF) * 100) >> 16) as i32
    }

    /// Um tique de 40 ms olhando na direcao da camera.
    pub fn step(&mut self, input: GameInput, look: &Camera) {
        if self.finished {
            return;
        }
        self.tick += 1;
        self.look = *look;
        self.flashes_step();
        self.player_step(input);
        for i in 1..self.objects.len() {
            self.object_step(i);
        }
        let Game { movers, world, arsenal, script, events, .. } = self;
        let mut moved = Vec::new();
        movers.tick(world, &mut |key| arsenal.take_key(script, key), &mut moved);
        for e in moved {
            events.push(match e {
                MoverEvent::Sound { sound, pos } => GameEvent::Sound {
                    cue: match sound {
                        MoverSound::Door => Cue::Event("drzwi_standard"),
                        MoverSound::Lift => Cue::Event("winda_standard"),
                        MoverSound::Number(n) => Cue::Number(n),
                    },
                    pos: Some(pos),
                },
                MoverEvent::NeedKey(k) => {
                    let Some(b) = Banner::for_key(k) else { continue };
                    GameEvent::Banner(b)
                }
                MoverEvent::Note(n) => GameEvent::Note(n),
            });
        }
        self.shots_step();
    }

    /// Inclinacao da camera na queda da morte, em 1/1024 de volta.
    pub fn fallen_pitch(&self) -> Option<f32> {
        (self.dead > 0).then(|| -(self.dead.min(DEATH_FALL) * 16).min(0x78) as f32)
    }

    fn player_step(&mut self, input: GameInput) {
        self.take_damage();
        let mut walk = input.walk;
        if self.dead > 0 {
            self.dead += 1;
            walk = PlayerInput { crouch: true, ..Default::default() };
            if self.dead > DEATH_WAIT && input.fire {
                self.events.push(GameEvent::Restart);
                self.finished = true;
                return;
            }
        }
        walk.booster &= self.arsenal.power(Power::Jetpack) > 0;
        let was = (self.player.air, self.player.depth);
        let look = self.look;
        self.player.advance(self.world.max_speed, walk, &look);
        self.sync_player();
        if self.dead == 0 {
            self.items_step(input);
            self.arsenal_step(input);
        }
        self.collide_bodies(PLAYER);
        self.player.vel = self.objects[PLAYER].vel;
        // Em cima de um corpo tambem e chao.
        self.player.contact.bits |= self.objects[PLAYER].contact.bits;
        self.objects[PLAYER].contact.bits = 0;
        self.player.settle(&self.world, &look);
        self.movers.touch_player(&mut self.player);
        self.objects[PLAYER].vel = self.player.vel;
        self.player_noises(was);
        self.zones_step();
    }

    /// Espelha a fisica do jogador no objeto 0, onde os outros o enxergam.
    fn sync_player(&mut self) {
        let (center, half) = self.player.body();
        let p = &self.player;
        let o = &mut self.objects[PLAYER];
        o.last_pos = o.pos;
        (o.pos, o.vel, o.depth, o.liquid) = (p.pos, p.vel, p.depth, p.liquid);
        o.angle = self.look.game_angle() as i32;
        o.body = Some(Body { center, half, mask: if o.energy > 0 { 5 } else { 0 } });
    }

    /// Dano acumulado, liquidos, queda e morte (0x452520).
    fn take_damage(&mut self) {
        self.pain = (self.pain - 8).max(0);
        // Corpos empurram o jogador entre um tique e outro.
        self.player.vel = self.objects[PLAYER].vel;
        if self.dead > 0 {
            self.objects[PLAYER].wound = 0;
            return;
        }
        let p = &mut self.player;
        // Queda, acido e falta de ar tiram energia direto, sem passar pela armadura.
        let fall = std::mem::take(&mut p.fall_damage);
        let fell = fall > 0;
        // O traje zera o contador; sem ele o acido morde 5 tiques depois de entrar.
        let suit = p.liquid == 2 && self.arsenal.power(Power::AcidSuit) > 0;
        self.burning = if p.depth > 4 && p.liquid > 1 && !suit { self.burning + 1 } else { 0 };
        let mut drown = if self.burning & 31 == 5 { if p.liquid == 2 { 15 } else { 30 } } else { 0 };
        // Corpo todo debaixo d'agua: comeca a se afogar depois de 24 s.
        let burnt = drown > 0;
        if p.depth >= 0x1D && p.liquid == 1 && self.arsenal.power(Power::Oxygen) <= 0 {
            self.drowning += 1;
            drown += match self.drowning {
                600 => 2,
                660 => 4,
                690 => 8,
                720 => 16,
                n if n > 720 && n & 31 == 0 => 20,
                _ => 0,
            };
        } else {
            self.drowning = 0;
        }
        if fell {
            self.sound(Cue::Event("boh_upadek"), None);
        }
        let drowned = drown > 0 && !burnt;
        let o = &mut self.objects[PLAYER];
        // 0x491130: a protecao total corta o dano pela metade.
        if self.arsenal.power(Power::OmniProtection) > 0 {
            o.wound /= 2;
        }
        let before = o.energy;
        objects::apply_wound(o);
        o.energy = (o.energy - drown - fall).max(0);
        let lost = before - o.energy;
        if lost <= 0 {
            return;
        }
        self.pain = (self.pain + lost * 32).min(0xF0);
        if self.energy() <= 0 {
            self.dead = 1;
            self.player.side += 0x20;
            self.sound(Cue::Event(if drowned { "boh_tonacy" } else { "boh_umiera" }), None);
        } else if self.tick - self.hurt_sound >= 16 {
            self.hurt_sound = self.tick;
            self.sound(Cue::Event(if drowned { "boh_tonacy" } else { "boh_rana" }), None);
        }
    }

    /// Passos, pulo, entrada e saida da agua.
    fn player_noises(&mut self, (was_air, was_deep): (i32, i32)) {
        if self.dead > 0 {
            return;
        }
        let p = &self.player;
        let speed = p.ahead.abs().max(p.side.abs());
        let (air, depth, liquid, material) = (p.air, p.depth, p.liquid, p.floor_material);
        if was_air < 0 && air == 0 {
            self.sound(Cue::Event("boh_podskok"), None);
        }
        if was_deep < 14 && depth >= 14 {
            let cue = ["boh_do_wody", "boh_do_kwasu", "boh_do_lawy"][(liquid - 1).clamp(0, 2) as usize];
            self.sound(Cue::Event(cue), None);
        } else if was_deep >= 14 && depth < 14 {
            self.sound(Cue::Event("boh_z_wody"), None);
        }
        if air >= 0 || depth > 13 {
            return;
        }
        let before = self.stride;
        self.stride += speed * 2;
        let foot = if before < 600 && self.stride >= 600 {
            0
        } else if self.stride >= 1200 {
            self.stride -= 1200;
            1
        } else {
            return;
        };
        let n = self.world.materials.get(material as usize).map_or(-1, |m| m.steps[foot]);
        self.sound(if n >= 0 { Cue::Number(n) } else { Cue::Event(["boh_krok_lewy", "boh_krok_prawy"][foot]) }, None);
    }

    /// Zonas de 40 bytes: agem quando o corpo do jogador encosta (0x457460).
    fn zones_step(&mut self) {
        if self.dead > 0 {
            return;
        }
        let (center, half) = self.player.body();
        for i in 0..self.zones.len() {
            let z = self.zones[i];
            if z.kind < 0 || (0..3).any(|k| (z.center[k] - center[k]).abs() >= z.half[k] + half[k]) {
                continue;
            }
            match z.kind {
                1 | 18 => {
                    if let Some(msg) = self.missing_condition() {
                        if self.tick - self.warned > 100 {
                            self.events.push(GameEvent::Message(msg));
                        }
                        self.warned = self.tick;
                        continue;
                    }
                    self.zones[i].kind = -1;
                    self.finished = true;
                    self.events.push(if z.kind == 1 { GameEvent::EndLevel(z.param) } else { GameEvent::EndGame });
                }
                2 => {
                    self.secrets.0 += 1;
                    self.events.push(GameEvent::Banner(Banner::Secret));
                    self.sound(Cue::Event("sekret_standard"), Some(z.center));
                    self.zones[i].kind = -1;
                }
                4 | 6 => self.scare_birds(i),
                10 | 11 => {
                    if z.kind == 10 {
                        fire(&mut self.movers.triggers, z.link);
                        self.zones[i].kind = 11;
                    }
                    self.objects[PLAYER].wound += z.param;
                }
                16 => {
                    fire(&mut self.movers.triggers, z.link);
                    self.zones[i].kind = 17;
                    self.sound(Cue::Number(z.param), None);
                }
                _ => {}
            }
        }
    }

    /// Passaros levantam voo (4) ou somem com um estouro (6); os dois disparam o gatilho da zona.
    fn scare_birds(&mut self, i: usize) {
        let z = self.zones[i];
        fire(&mut self.movers.triggers, z.link);
        if z.kind == 4 {
            self.zones[i].kind = 5;
            self.zones[i].param = self.tick;
            self.sound(Cue::Event("start_ptakow"), Some(z.center));
        } else {
            self.zones[i].kind = -1;
            self.sound(Cue::Event("szklo_standard"), Some(z.center));
            self.effect(Effect::Splinters, z.center.map(|c| c as f32));
        }
    }

    /// Objetos que ainda trancam a saida (`warunek` do ICE.STD).
    pub fn exit_blockers(&self) -> Vec<usize> {
        let Some((actor, _, _)) = self.condition.as_ref() else { return Vec::new() };
        let alive = |o: &Object| o.state != ObjectState::Empty && o.actor == *actor && o.energy > 0;
        (1..self.objects.len()).filter(|i| alive(&self.objects[*i])).collect()
    }

    /// Mensagem do `warunek` ainda nao cumprido (0x457ad0).
    fn missing_condition(&self) -> Option<String> {
        let (actor, item, msg) = self.condition.as_ref()?;
        let alive =
            self.objects.iter().skip(1).any(|o| o.state != ObjectState::Empty && o.actor == *actor && o.energy > 0);
        let missing = *item >= 0 && self.script.tool_of(*item).is_some_and(|t| self.arsenal.has(t) < 1);
        (alive || missing).then(|| msg.clone())
    }

    /// Barulho (0x490f40): alerta os inimigos e espanta os passaros.
    fn noise(&mut self, pos: [i32; 3], radius: i32) {
        for o in &self.objects {
            if let Some(m) = o.ai.filter(|_| o.state == ObjectState::Active) {
                if (0..3).all(|k| (o.pos[k] - pos[k]).abs() < radius) {
                    self.minds[m].alert = true;
                }
            }
        }
        for i in 0..self.zones.len() {
            let z = self.zones[i];
            if matches!(z.kind, 4 | 6) && (0..3).all(|k| (z.center[k] - pos[k]).abs() < radius + z.half[k]) {
                self.scare_birds(i);
            }
        }
    }
}

/// Vetor unitario e comprimento.
fn unit(d: [f32; 3]) -> ([f32; 3], f32) {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len > 0.0 {
        (d.map(|c| c / len), len)
    } else {
        ([0.0; 3], 0.0)
    }
}

/// Diferenca de angulos, de -511 a 512.
fn wrap(d: i32) -> i32 {
    let d = d.rem_euclid(1024);
    if d > 512 {
        d - 1024
    } else {
        d
    }
}

/// Angulo do vetor (x, y): 0 = +y, cresce para +x (0x460d80).
fn heading(x: i32, y: i32) -> i32 {
    ((x as f32).atan2(y as f32) / std::f32::consts::TAU * 1024.0).round() as i32 & 1023
}
