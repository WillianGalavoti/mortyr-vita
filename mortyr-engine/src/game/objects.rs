//! Objetos do POZ: 240 vagas que rodam o roteiro do ZINF (0x461090).

use super::{wrap, Cue, Effect, Game, GameEvent, Mind, NOBODY, PLAYER};
use crate::player::{fix, sin_cos, Contact, FLOOR};
use mortyr_formats::poz::EntityState;
use mortyr_formats::script::{ActorDef, AnimBlock, Code, Command};
use mortyr_formats::Level;

const MAX_OBJECTS: usize = 0xF0;
/// Objetos mais longe que isso do jogador ficam parados.
const ACTIVE_RANGE: i32 = 0x800;

const DEADLY_FALL: u32 = 8;
const TOUCHED_BY_PLAYER: u32 = 0x20;
const PUSHED_BY_ENEMY: u32 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectState {
    /// Vaga livre, reaproveitada por itens largados.
    Empty,
    Active,
    /// Emboscada: aparece quando o jogador entra na area dela.
    Hidden,
}

/// Caixa de colisao do ultimo tique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Body {
    pub center: [i32; 3],
    pub half: [i32; 3],
    pub mask: i32,
}

#[derive(Debug, Clone)]
pub struct Object {
    pub actor: i32,
    pub class: i32,
    pub pos: [i32; 3],
    /// Posicao do tique anterior, para o desenho interpolar.
    pub last_pos: [i32; 3],
    pub op: i32,
    pub next: i32,
    pub timer: i32,
    /// Contador de meios quadros.
    pub anim: i32,
    pub angle: i32,
    pub vel: [i32; 3],
    pub liquid: i32,
    pub depth: i32,
    flags: u32,
    turn: i32,
    pub contact: Contact,
    pub ai: Option<usize>,
    pub shield: i32,
    pub energy: i32,
    push: [i32; 3],
    pub state: ObjectState,
    /// Tamanho em 1/32 e como fator do desenho.
    pub scale: i32,
    pub size: f32,
    /// 0 inteiro, 1 ferido, 2 muito ferido.
    pub skin: usize,
    pub body: Option<Body>,
    /// Dano recebido e ainda nao descontado, e de quem veio.
    pub wound: i32,
    pub attacker: i32,
}

impl Object {
    fn new(actor: i32, def: Option<&ActorDef>, pos: [i32; 3], angle: i32) -> Object {
        Object {
            actor,
            class: def.map_or(0, |d| d.class),
            pos,
            last_pos: pos,
            op: 0,
            next: -1,
            timer: 0,
            anim: 0,
            angle: angle & 1023,
            vel: [0; 3],
            liquid: 0,
            depth: 0,
            flags: 0,
            turn: 0,
            contact: Contact::default(),
            ai: None,
            shield: def.map_or(0, |d| d.shield),
            energy: def.map_or(0, |d| d.energy),
            push: [0; 3],
            state: if def.is_some() { ObjectState::Active } else { ObjectState::Empty },
            scale: 32,
            size: 1.0,
            skin: 0,
            body: None,
            wound: 0,
            attacker: NOBODY,
        }
    }
}

/// Desconta o dano acumulado, com a blindagem (0x491130).
pub(super) fn apply_wound(o: &mut Object) {
    let mut dmg = std::mem::take(&mut o.wound);
    if o.shield > 0 && dmg > 0 {
        if o.shield < dmg / 2 {
            dmg -= o.shield * 2;
            o.shield = 0;
        } else {
            o.shield -= dmg / 2;
            dmg >>= 2;
        }
    }
    o.energy = (o.energy - dmg).max(0);
}

impl Game {
    pub(super) fn load_objects(&mut self, level: &Level) {
        let script = self.script.clone();
        self.objects.push(Object::new(0, script.actors.get(&0), self.player.pos, 0));
        self.objects[PLAYER].class = 1;
        let cut = self.rules.reduction[self.rules.difficulty];
        for e in level.poz.entities() {
            // `entities` pula registros vazios; os indices do WAY contam todos.
            while self.objects.len() < e.index {
                self.objects.push(Object::new(-1, None, [0; 3], 0));
            }
            let def = script.actors.get(&(e.actor as i32));
            let mut o = Object::new(e.actor as i32, def, e.pos.map(i32::from), e.angle as i32);
            o.anim = e.tick as i32;
            match e.state {
                EntityState::Dormant => o.state = ObjectState::Empty,
                EntityState::Hidden if def.is_some() => o.state = ObjectState::Hidden,
                _ => {}
            }
            let record = usize::try_from(e.object).ok().and_then(|i| Some((i, level.poz.objects.get(i)?)));
            if let (Some((i, record)), Some(d)) = (record, def) {
                let even = e.index & 1 == 0;
                let removed = if even { cut & 4 != 0 } else { cut & 3 != 0 };
                if removed && !d.no_reduction {
                    o.state = ObjectState::Empty;
                }
                o.size = 0.85 + 0.003 * self.percent() as f32;
                o.scale = (o.size * 32.0) as i32;
                o.ai = Some(self.minds.len());
                let way = level.way.as_ref().and_then(|w| w.paths.get(i)).cloned();
                self.minds.push(Mind::new(d, record, way, &script));
            }
            // Caixa inicial: o primeiro tique ja enxerga os vizinhos.
            if let Some(a) = def.and_then(|d| d.anim(0)).filter(|_| o.state == ObjectState::Active) {
                o.body = Some(body_of(&o, &a));
            }
            self.objects.push(o);
        }
    }

    /// Um tique so das animacoes, para o voo livre do visualizador.
    pub fn animate_only(&mut self) {
        for o in self.objects.iter_mut().skip(1) {
            let def = self.script.actors.get(&o.actor);
            if let Some(b) = def.and_then(|d| d.anim(o.op)) {
                o.anim = if o.anim + 1 < b.count { o.anim + 1 } else { 0 };
            }
        }
    }

    pub(super) fn spawn(&mut self, actor: i32, pos: [i32; 3], angle: i32) -> Option<usize> {
        let script = self.script.clone();
        let o = Object::new(actor, Some(script.actors.get(&actor)?), pos, angle);
        let free = self.objects.iter().skip(1).position(|o| o.state == ObjectState::Empty).map(|i| i + 1);
        match free {
            Some(i) => {
                self.objects[i] = o;
                Some(i)
            }
            None if self.objects.len() < MAX_OBJECTS => {
                self.objects.push(o);
                Some(self.objects.len() - 1)
            }
            None => None,
        }
    }

    pub(super) fn object_step(&mut self, i: usize) {
        let hero = self.player.pos;
        let o = &mut self.objects[i];
        if o.state == ObjectState::Empty {
            o.body = None;
            return;
        }
        o.last_pos = o.pos;
        if (0..2).any(|k| (o.pos[k] - hero[k]).abs() >= ACTIVE_RANGE) {
            return;
        }
        for k in 0..3 {
            let push = if o.contact.blocked[k] == [true; 2] { 0 } else { o.push[k] };
            let d = o.vel[k] / 4;
            o.pos[k] += d + push;
            if k < 2 {
                o.vel[k] -= d * 4;
            }
        }
        o.push = [0; 3];
        let script = self.script.clone();
        let Some(def) = script.actors.get(&o.actor) else { return };
        for c in def.ops.get(o.op as usize).map(Vec::as_slice).unwrap_or_default() {
            self.run(i, def, c);
            if self.objects[i].state == ObjectState::Empty {
                return;
            }
        }
        let o = &mut self.objects[i];
        o.timer += 1;
        if o.next >= 0 {
            if (o.next as usize) < def.ops.len() {
                (o.op, o.next, o.timer, o.anim) = (o.next, -1, 1, 0);
            } else {
                o.state = ObjectState::Empty;
                o.body = None;
            }
        }
    }

    fn run(&mut self, i: usize, def: &ActorDef, c: &Command) {
        let o = &mut self.objects[i];
        let a = |k: usize| c.arg(k);
        match c.code {
            Code::Animation | Code::DirectionalAnimation | Code::BarrelAnimation | Code::IconAnimation => {
                if o.state != ObjectState::Hidden {
                    if let Some(b) = c.anim() {
                        self.animate(i, def, &b);
                    }
                }
            }
            Code::Stoper if o.timer >= a(0) => o.next = a(1),
            Code::Move => {
                let (s, cs) = sin_cos(o.angle + a(1));
                o.vel[0] += fix(s * a(0) * 4);
                o.vel[1] += fix(cs * a(0) * 4);
            }
            Code::Turn => {
                if o.timer < a(1) {
                    o.angle = (o.angle + a(0)) & 1023;
                    o.turn = a(0);
                } else {
                    o.next = a(2);
                    o.turn = 0;
                }
            }
            Code::TurnTo => {
                let d = wrap(a(1) - o.angle);
                o.angle = (o.angle + d.clamp(-a(0), a(0))) & 1023;
            }
            Code::Sound if o.timer == 4 => {
                let pos = o.pos;
                self.sound(Cue::Number(a(0)), Some(pos));
            }
            Code::IfAlive if o.timer >= a(0) => {
                if o.wound < o.energy {
                    o.next = a(1);
                } else {
                    o.energy = 0;
                    o.next = a(2);
                    self.kills += o.ai.is_some() as i32;
                }
            }
            // So no jogo em rede o item volta; sozinho, a operacao seguinte nao existe.
            Code::Respawn => o.next = o.op + 1,
            Code::Quake if o.timer == 1 => self.events.push(GameEvent::Shake(a(0))),
            Code::Pickup => self.pickup(i, c),
            Code::Brain => {
                if let (Some(b), Some(m)) = (&c.brain, o.ai) {
                    self.think(i, m, def, b);
                }
            }
            Code::AimTurn => {
                let Some(m) = o.ai else { return };
                self.watch(m);
                let o = &mut self.objects[i];
                let d = wrap(self.minds[m].angle_from(o.pos) - o.angle);
                if a(4) > 0 && d.abs() < a(4) && a(2) >= 0 {
                    o.next = a(2);
                }
                if o.timer < a(1) {
                    o.angle = (o.angle + d.clamp(-a(0), a(0))) & 1023;
                } else if a(3) >= 0 {
                    o.next = a(3);
                }
            }
            Code::DirectionalShot if o.timer == a(0) => {
                let Some(m) = o.ai else { return };
                let offset = [a(2), a(3), a(4)];
                let d = wrap(self.minds[m].angle_from(o.pos) - o.angle);
                if d.abs() < a(5) && self.minds[m].ammo > 0 && self.sees(i, m, offset, false) {
                    self.enemy_shot(i, m, def, a(1), offset);
                    self.minds[m].ammo -= 1;
                }
            }
            Code::Blast => {
                let Some(b) = &c.blast else { return };
                let (pos, t) = (o.pos, o.timer);
                for [at, z, _] in b.bursts {
                    if at >= 0 && at == t {
                        self.effect(Effect::Blast { size: 96.0 }, [pos[0], pos[1], pos[2] + z].map(|c| c as f32));
                    }
                }
                if t == 2 {
                    self.sound(Cue::Event("silna_eksplozja_standard"), Some(pos));
                }
                if t > 1 && b.area[1] > 0 {
                    self.blast(pos, b.area[0], b.area[1], i, i as i32);
                }
            }
            Code::Drop if o.timer == a(0) => self.drop_supplies(i, c),
            Code::Alarm if o.timer == a(0) => {
                let pos = o.pos;
                self.noise(pos, 0x200);
                // O alarme por perto denuncia o disfarce (0x45d270).
                if (0..3).all(|k| (self.player.pos[k] - pos[k]).abs() <= 0x200) {
                    self.arsenal.cancel(super::Power::Disguise);
                }
                self.sound(Cue::Number(a(1)), Some(pos));
            }
            Code::EnemyContact if o.flags & PUSHED_BY_ENEMY != 0 => {
                o.flags &= !PUSHED_BY_ENEMY;
                o.next = a(0);
                o.angle = (o.angle + a(1)) & 1023;
            }
            // `emisja_dymu`: ponto (girado com o objeto, suposicao), velocidade e mascara de tiques.
            Code::Smoke if self.tick & a(6) == 0 => {
                let (s, c) = (o.angle as f32 / 1024.0 * std::f32::consts::TAU).sin_cos();
                let (x, y) = (a(0) as f32, a(1) as f32);
                let off = [x * c + y * s, y * c - x * s, a(2) as f32];
                let p = std::array::from_fn(|k| o.pos[k] as f32 + off[k]);
                self.effect(Effect::Steam { vel: std::array::from_fn(|k| a(3 + k) as f32) }, p);
            }
            Code::Puff | Code::SmokeBurst if self.tick & 7 == 0 => {
                let p = o.pos.map(|c| c as f32);
                self.effect(Effect::Smoke, p);
            }
            _ => {}
        }
    }

    /// Passo da animacao, queda e colisoes (0x450c00).
    fn animate(&mut self, i: usize, def: &ActorDef, b: &AnimBlock) {
        let o = &mut self.objects[i];
        o.anim = if o.anim + 1 < b.count { o.anim + 1 } else { 0 };
        match o.ai {
            None => gravity(o, def),
            Some(m) => o.vel[2] = self.minds[m].fall,
        }
        let body = body_of(o, b);
        o.body = Some(body);
        o.contact.bits = 0;
        self.collide_bodies(i);
        let o = &mut self.objects[i];
        self.world.clip_box(body.center, body.half, &mut o.vel, &mut o.contact);
        self.movers.touch(&o.contact.touched, &mut o.push, false);
        if let Some(m) = o.ai {
            self.minds[m].real_fall = o.vel[2];
        }
        (o.depth, o.liquid) = self.world.depth(o.pos);
    }

    /// Um corpo contra todos os outros (0x456ad0).
    pub(super) fn collide_bodies(&mut self, i: usize) {
        let Some(me) = self.objects[i].body.filter(|b| b.half[0] > 0 && b.half[2] > 0) else { return };
        for j in 0..self.objects.len() {
            let other = &self.objects[j];
            let Some(b) = other.body.filter(|_| j != i) else { continue };
            if (0..3).any(|k| (me.center[k] - b.center[k]).abs() > me.half[k] + b.half[k] + 20) {
                continue;
            }
            let o = &self.objects[i];
            match o.class | other.class {
                5 | 6 | 9 | 10 => {
                    let (item, who) = if o.class & 12 != 0 { (i, j) } else { (j, i) };
                    let over = (0..3).all(|k| (me.center[k] - b.center[k]).abs() <= me.half[k] + b.half[k]);
                    if over && who == PLAYER && self.objects[PLAYER].energy > 0 {
                        self.objects[item].flags |= TOUCHED_BY_PLAYER;
                    }
                }
                1 | 3 => {
                    if (other.energy > 0 || b.mask & 8 != 0) && (o.energy > 0 || me.mask & 8 != 0) {
                        self.separate(i, j, me, b);
                    }
                }
                2 => {}
                _ => self.separate(i, j, me, b),
            }
        }
    }

    /// Afasta dois corpos que se tocam (0x456000 e 0x456490).
    fn separate(&mut self, i: usize, j: usize, a: Body, b: Body) {
        let over: [i32; 3] = std::array::from_fn(|k| a.half[k] + b.half[k] - (a.center[k] - b.center[k]).abs());
        for k in [2, 0, 1] {
            let v = over[k];
            if (0..3).any(|x| x != k && over[x] <= 0) || v >= a.half[k].min(b.half[k]) || v <= -0x15 {
                continue;
            }
            let speed = if v < 9 { v * 4 } else { 0x20 };
            // `low` fica do lado negativo do eixo; em z, e quem esta em cima.
            let (low, high) = if a.center[k] < b.center[k] { (i, j) } else { (j, i) };
            if self.objects[high].vel[k] < speed {
                self.objects[high].vel[k] = speed;
                self.drag(low, high, k, speed);
            }
            if self.objects[low].vel[k] > -speed {
                self.objects[low].vel[k] = -speed;
                self.drag(low, high, k, speed);
            }
            if k == 2 && v >= 0 {
                let carrier = &self.objects[high];
                let (turn, vel) = (carrier.turn, carrier.vel);
                let top = &mut self.objects[low];
                top.angle = (top.angle + turn) & 1023;
                top.vel[0] += vel[0];
                top.vel[1] += vel[1];
                top.contact.bits |= FLOOR;
            }
        }
    }

    /// Empurrar decoracao custa velocidade aos dois, pelo `param_akt` dela (0x456820).
    fn drag(&mut self, low: usize, high: usize, k: usize, speed: i32) {
        if k == 2 || speed < 0 {
            return;
        }
        for (decor, by, sign) in [(low, high, -1), (high, low, 1)] {
            if self.objects[decor].class != 16 {
                continue;
            }
            let drag = self.script.actors.get(&self.objects[decor].actor).map_or(0, |d| d.active[3]) * sign;
            self.objects[decor].vel[k] += drag;
            self.objects[by].vel[k] += drag;
            if self.objects[by].class == 2 {
                self.objects[decor].flags |= PUSHED_BY_ENEMY;
            }
        }
    }

    /// Item recolhido pelo jogador (0x45f9a0).
    fn pickup(&mut self, i: usize, c: &Command) {
        let o = &mut self.objects[i];
        if o.flags & TOUCHED_BY_PLAYER == 0 {
            return;
        }
        o.flags &= !TOUCHED_BY_PLAYER;
        let (item, amount, ammo) = (c.arg(0), c.arg(1), c.arg(4));
        let script = self.script.clone();
        let Some(t) = script.tool_of(item) else { return };
        let tool = &script.weapons[t];
        let mut got = false;
        let mut taken = false;
        if let 0x10 | 0x11 = item {
            let hero = &mut self.objects[PLAYER];
            let v = if item == 0x11 { &mut hero.energy } else { &mut hero.shield };
            if *v < tool.max {
                *v = (*v + amount).min(tool.max);
                got = true;
            }
        } else if self.arsenal.add(&script, t, amount) {
            got = true;
            self.arsenal.picked(&script, t, c.arg(2) != 0);
            if tool.damage > 0 && t > self.arsenal.current() {
                self.arsenal.force(t);
                taken = true;
            }
        }
        if ammo > 0 && tool.ammo >= 0 {
            got |= self.arsenal.add(&script, tool.ammo as usize, ammo);
        }
        if !got {
            return;
        }
        self.objects[i].next = self.objects[i].op + 1;
        const WEAPONS: [&str; 11] = [
            "podnies_bron_a", "podnies_bron_b", "podnies_bron_c", "podnies_bron_d", "podnies_bron_e", "podnies_bron_f",
            "podnies_bron_g", "podnies_bron_h", "podnies_bron_i", "podnies_bron_j", "podnies_bron_k",
        ];
        let cue = match item {
            0x28..=0x32 => WEAPONS[(item - 0x28) as usize],
            8 => "podnies_kata_a",
            9 => "podnies_kata_b",
            10 => "podnies_kata_c",
            0x10 => "podnies_oslona",
            0x11 => "podnies_apteczka",
            _ => "podnies_inne",
        };
        self.sound(Cue::Event(cue), None);
        self.events.push(GameEvent::Message(format!("picked up: {}", tool.name)));
        if taken {
            self.events.push(GameEvent::Message(format!("selected weapon: {}", tool.name)));
        }
    }

    /// Itens largados por um inimigo morto (`emisja_zapasow`).
    fn drop_supplies(&mut self, i: usize, c: &Command) {
        let script = self.script.clone();
        let cheapest = |item: i32| {
            let amount = |a: &ActorDef| a.contents().filter(|x| a.class == 4 && x.0 == item).map(|x| x.1);
            script.actors.values().filter_map(|a| Some((amount(a)?, a.number))).min().map(|x| x.1)
        };
        let (pos, angle) = (self.objects[i].pos, self.objects[i].angle);
        let mut list = Vec::new();
        for (arg, item) in [(1, 0x11), (2, 0x10)] {
            if self.percent() < c.arg(arg) {
                list.extend(cheapest(item));
            }
        }
        if c.arg(5) > 0 {
            list.push(c.arg(5));
        }
        for actor in list {
            self.spawn(actor, [pos[0], pos[1], pos[2] - 0x20], angle);
        }
    }

    /// Explosao: todo corpo com energia no raio sofre (0x462720).
    pub(super) fn blast(&mut self, pos: [i32; 3], radius: i32, damage: i32, skip: usize, by: i32) {
        for (j, o) in self.objects.iter_mut().enumerate() {
            if j == skip || o.state != ObjectState::Active || o.energy <= 0 || !matches!(o.class, 1 | 2 | 16) {
                continue;
            }
            let c = o.body.map_or(o.pos, |b| b.center);
            let d: [i32; 3] = std::array::from_fn(|k| (c[k] - pos[k]).abs());
            if d.iter().any(|v| *v >= radius) {
                continue;
            }
            let dist = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f32).sqrt() as i32;
            if dist < radius {
                o.wound += damage * (radius - dist) / radius;
                o.attacker = by;
            }
        }
    }
}

fn body_of(o: &Object, b: &AnimBlock) -> Body {
    let s = |v: i32| (v * o.scale) >> 5;
    Body { center: std::array::from_fn(|k| o.pos[k] + s(b.add[k])), half: b.half.map(s), mask: b.mask }
}

/// Queda dos objetos sem IA (0x4508c0).
fn gravity(o: &mut Object, def: &ActorDef) {
    let [max, floats, fatal, _] = def.active;
    let v = o.vel[2];
    if fatal > 0 {
        if v > fatal {
            o.flags |= DEADLY_FALL;
        } else if v > fatal / 2 {
            o.flags &= !DEADLY_FALL;
        } else if o.flags & DEADLY_FALL != 0 {
            o.energy = 0;
        }
    }
    let toward = |goal: i32, step: i32| v + (goal - v).clamp(-step, step);
    o.vel[2] = match o.depth {
        // Seco: acelera ate a velocidade final.
        ..=13 if v < max => v + 8,
        ..=13 => v,
        // Afunda devagar; quem flutua sobe ate a superficie.
        14..=23 => toward(max / 2, 2),
        _ if floats == 0 => toward(max / 2, 2),
        24..=27 => toward(0, 4),
        _ => toward(-6, 1),
    };
}
