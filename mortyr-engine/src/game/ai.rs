//! Inteligencia dos inimigos: `sternik` (0x45ba20) e caminhos WAY (0x4a4a20).

use super::{heading, objects, unit, wrap, Cue, Game, ObjectState, PLAYER};
use crate::player::{fix, sin_cos};
use mortyr_formats::script::{ActorDef, Brain, Script};
use mortyr_formats::way::WayPath;

/// Distancia (|dx| + |dy|) em que o inimigo nota o jogador mesmo sem ve-lo, por dificuldade.
const NOTICE: [i32; 4] = [0xC0, 0x100, 0x140, 0x180];
/// Um ponto do caminho foi alcancado a menos disso.
const ARRIVED: i64 = 12 * 12;
const FAR: i64 = 650_000_000;

/// Velocidades de queda: a normal e a que mata.
const CALM_FALL: i32 = 0x10;
const FREE_FALL: i32 = 0x50;
/// Profundidade em que a cabeca fica debaixo do liquido.
const DIVED: i32 = 0x18;

const FLEE: u32 = 1;
const WANT_HEALTH: u32 = 0x10;
const WANT_AMMO: u32 = 0x20;

/// Busca do melhor ponto do caminho, um oitavo por tique.
#[derive(Debug, Clone)]
struct Search {
    slice: usize,
    /// Melhor ponto longe do jogador, e melhor ponto perto demais.
    far: (Option<usize>, i64),
    near: (Option<usize>, i64),
    item: bool,
    fallback: Option<usize>,
    target: Option<usize>,
    visited: [Option<usize>; 2],
    penalty: Vec<i64>,
}

/// Nota de um ponto do caminho: quanto menor, melhor.
enum Grade {
    /// Tem o item procurado: ganha de qualquer outro.
    Item(i64),
    Far(i64),
    Near(i64),
}

impl Search {
    /// Guarda o ponto `i` se ele for o melhor do seu tipo.
    fn offer(&mut self, i: usize, grade: Grade) {
        match grade {
            Grade::Item(v) if !self.item || v < self.far.1 => {
                self.item = true;
                self.far = (Some(i), v);
            }
            Grade::Far(v) if !self.item && v < self.far.1 => {
                if self.visited.contains(&Some(i)) {
                    self.fallback = Some(i);
                } else {
                    self.far = (Some(i), v);
                }
            }
            Grade::Near(v) if !self.item && v < self.near.1 => self.near = (Some(i), v),
            _ => {}
        }
    }

    /// Fim da volta: escolhe o destino e recomeca.
    fn finish(&mut self) {
        self.target = self.far.0.or(self.near.0).or(self.fallback);
        (self.far, self.near) = ((None, FAR), (None, FAR));
        (self.slice, self.item) = (0, false);
    }
}

/// Estado de um inimigo (registro de 476 bytes em 0x672088).
#[derive(Debug, Clone)]
pub struct Mind {
    /// Caminho atual: ponto e numero dele no WAY.
    pub path: Vec<([i32; 3], usize)>,
    pub current: usize,
    previous: usize,
    way: WayPath,
    search: Search,
    pub alert: bool,
    again: i32,
    drowning: i32,
    /// Velocidade de queda pedida e a que sobrou depois da colisao.
    pub(super) fall: i32,
    pub(super) real_fall: i32,
    keep2: i64,
    pub ammo: i32,
    /// Tipo da arma e da municao dela, para recolher itens.
    supplies: [i32; 2],
    want: u32,
    wanted: u32,
    target: [i32; 3],
    target_energy: i32,
    ambush: ([i32; 3], [i32; 3]),
    /// Arma trocada pelo editor de niveis; 0 = a do roteiro.
    weapon: i32,
}

impl Mind {
    pub(super) fn new(def: &ActorDef, record: &[u8], way: Option<WayPath>, script: &Script) -> Mind {
        let int = |i: usize| record.get(i * 4..i * 4 + 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()));
        let n = int(0).clamp(0, 16) as usize;
        let way = way.unwrap_or_default();
        let weapon = int(57);
        let gun = script.weapon(if weapon > 0 { weapon } else { def.weapon });
        let ammo = gun.and_then(|g| script.weapons.get(usize::try_from(g.ammo).ok()?)).map_or(-1, |a| a.item);
        Mind {
            path: (0..n).map(|i| ([int(2 + i), int(18 + i), int(34 + i)], i)).collect(),
            current: usize::from(n > 1),
            previous: 0,
            search: Search {
                slice: 0,
                far: (None, FAR),
                near: (None, FAR),
                item: false,
                fallback: None,
                target: None,
                visited: [None; 2],
                penalty: vec![0; way.points.len()],
            },
            way,
            alert: false,
            again: 0,
            drowning: 0,
            fall: 0x10,
            real_fall: 0x10,
            keep2: (def.keep_distance as i64 * 32).pow(2),
            ammo: def.ammo,
            supplies: [gun.map_or(-1, |g| g.item), ammo],
            want: 0,
            wanted: 0,
            target: [0; 3],
            target_energy: 0,
            ambush: ([int(50), int(51), int(52)], [int(53), int(54), int(55)]),
            weapon,
        }
    }

    /// Angulo de `p` ate o alvo.
    pub(super) fn angle_from(&self, p: [i32; 3]) -> i32 {
        heading(self.target[0] - p[0], self.target[1] - p[1])
    }

    /// Ponto mais perto de `p` no caminho atual.
    fn nearest(&self, p: [i32; 3]) -> (usize, i64) {
        let d2 = |q: &[i32; 3]| (0..2).map(|k| ((q[k] - p[k]) as i64).pow(2)).sum::<i64>();
        self.path.iter().enumerate().map(|(i, q)| (i, d2(&q.0))).min_by_key(|x| x.1).unwrap_or((0, 0))
    }

    /// Um oitavo da busca (0x4a4b10, 0x4a4bd0, 0x4a4ce0). `useful` diz se o
    /// item de um ponto ainda esta la.
    fn search_step(&mut self, me: [i32; 3], useful: &dyn Fn(i32) -> bool) {
        let n = self.way.points.len();
        let slice = self.search.slice;
        for i in slice * n / 8..(slice + 1) * n / 8 {
            let grade = self.grade(i, me, useful);
            self.search.offer(i, grade);
            let penalty = &mut self.search.penalty[i];
            if self.want & FLEE == 0 && *penalty > 0 {
                *penalty -= 50_000;
            }
        }
        self.search.slice += 1;
        if self.search.slice == 8 {
            self.search.finish();
            self.want = self.wanted;
        }
    }

    /// Nota do ponto `i` para o que o inimigo quer agora.
    fn grade(&self, i: usize, me: [i32; 3], useful: &dyn Fn(i32) -> bool) -> Grade {
        let p = &self.way.points[i];
        let from = |q: [i32; 3]| (0..3).map(|k| ((p.pos[k] - q[k]) as i64).pow(2)).sum::<i64>();
        let to_target = from(self.target);
        if self.want & FLEE != 0 {
            // Longe do jogador, mas sem passar por ele.
            return if to_target > from(me) { Grade::Far(-to_target) } else { Grade::Near(-to_target) };
        }
        let score = to_target + self.search.penalty[i];
        let item = if self.want & WANT_HEALTH != 0 {
            Some(p.items[0])
        } else if self.want & WANT_AMMO != 0 {
            Some(p.items[1])
        } else {
            None
        };
        match item {
            Some(item) if useful(item) => Grade::Item(score),
            _ if score > self.keep2 => Grade::Far(score),
            _ => Grade::Near(score),
        }
    }

    /// Passa ao trecho seguinte rumo ao ponto escolhido (0x4a4f30).
    fn follow_way(&mut self, node: usize) -> bool {
        let s = &mut self.search;
        let Some(goal) = s.target else { return false };
        let Some(next) = self.way.next(node, goal) else { return false };
        let point = |i: usize| (self.way.points[i].pos, i);
        self.path = vec![point(node), point(next)];
        (self.current, self.previous) = (1, 0);
        if next == goal {
            s.visited = [Some(goal), s.visited[0]];
        }
        if s.penalty[node] < 4_000_000 {
            s.penalty[node] += 1_000_000;
        }
        true
    }

    /// Escolhe o ponto do caminho para onde andar (0x45d360).
    fn waypoint(&mut self, me: [i32; 3]) -> Option<[i32; 3]> {
        let (near, dist) = self.nearest(me);
        if !self.path.is_empty() && dist < ARRIVED {
            let mut dir = self.current as i32 - self.previous as i32;
            if self.alert {
                if self.follow_way(self.path[near].1) {
                    return Some(self.path[self.current].0);
                }
                dir = self.nearest(self.target).0 as i32 - near as i32;
            }
            let last = self.path.len() - 1;
            self.previous = near;
            self.current = match (dir > 0, near) {
                (true, n) if n < last => n + 1,
                (true, n) => n.saturating_sub(1),
                (false, 0) => last.min(1),
                (false, n) => n - 1,
            };
        }
        self.path.get(self.current).map(|p| p.0)
    }

    /// Queda do inimigo (0x45b410); devolve o dano do liquido e se morreu.
    fn fall_step(&mut self, depth: i32, liquid: i32) -> (i32, bool) {
        if depth < 1 {
            self.drowning = 0;
            return (0, self.fall_in_air());
        }
        let burn = if liquid > 1 { 2 } else { 0 };
        if depth <= DIVED {
            self.fall = if self.fall < 0 { 4 } else { (self.fall + 4).min(CALM_FALL) };
            return (burn, false);
        }
        self.drowning += 1;
        match self.drowning {
            // Com folego: boia para cima.
            ..=0xEF if depth > 0x1C && self.fall >= -0xF => self.fall -= 8,
            ..=0xEF => self.fall -= i32::from(self.fall > 0),
            // Sem ar: afunda e se machuca.
            0x105.. if liquid == 1 => {
                self.fall = (self.fall + 1).min(0x40);
                return (burn + 1, false);
            }
            _ => {}
        }
        (burn, false)
    }

    /// Acelera ate a queda livre; parar de repente depois dela mata.
    fn fall_in_air(&mut self) -> bool {
        if self.fall >= FREE_FALL {
            let crashed = self.real_fall < FREE_FALL / 2;
            if crashed {
                self.fall = CALM_FALL;
            }
            return crashed;
        }
        self.fall += if self.fall < CALM_FALL {
            4
        } else if self.fall < self.real_fall * 2 {
            8
        } else {
            -8
        };
        false
    }
}

/// Giro suave: devolve o quanto girar e a fracao da velocidade (0x45d590).
fn steer(d: i32) -> (i32, i32) {
    let d = wrap(d);
    match d.abs() {
        0..=16 => (d, 8),
        17..=64 => (16 * d.signum(), 4),
        _ => (d / 4, 2),
    }
}

impl Game {
    /// Atualiza onde a mente `m` sabe que o jogador esta.
    pub(super) fn watch(&mut self, m: usize) {
        self.minds[m].target = self.player.body().0;
        self.minds[m].target_energy = self.objects[PLAYER].energy;
    }

    /// Linha de visao ate o jogador (0x45eec0), com a origem deslocada dos pes.
    pub(super) fn sees(&self, i: usize, m: usize, offset: [i32; 3], bodies: bool) -> bool {
        let mind = &self.minds[m];
        if mind.target_energy < 1 {
            return false;
        }
        let o = &self.objects[i];
        // Disfarcado, so os de `dobry_wzrok` reconhecem (0x45eec0).
        let sharp = self.script.actors.get(&o.actor).is_some_and(|d| d.sharp_eyes);
        if self.arsenal.power(super::Power::Disguise) > 0 && !sharp {
            return false;
        }
        let from: [f32; 3] = std::array::from_fn(|k| (o.pos[k] + offset[k]) as f32);
        let (dir, dist) = unit(std::array::from_fn(|k| mind.target[k] as f32 - from[k]));
        self.world.ray(from, dir, dist, true).is_none()
            && !(bodies && self.body_on_ray(from, dir, dist, i, PLAYER).is_some())
    }

    fn shout(&mut self, i: usize, m: usize, def: &ActorDef) {
        if !def.auto_alarm {
            return;
        }
        let pos = self.objects[i].pos;
        if def.sounds > 1 {
            const CALLS: [&str; 4] =
                ["przeciwnik_wolanie_1", "przeciwnik_wolanie_2", "przeciwnik_wolanie_3", "przeciwnik_wolanie_4"];
            self.sound(Cue::Event(CALLS[(self.tick as usize + m) & 3]), Some(pos));
        }
        self.noise(pos, 0x200);
    }

    /// Um tique do `sternik`.
    pub(super) fn think(&mut self, i: usize, m: usize, def: &ActorDef, b: &Brain) {
        if self.objects[i].state == ObjectState::Hidden {
            let (c, h) = self.minds[m].ambush;
            let p = self.player.pos;
            if (0..3).all(|k| (p[k] - c[k] - if k == 2 { 32 } else { 0 }).abs() <= h[k]) {
                self.objects[i].state = ObjectState::Active;
                self.minds[m].alert = true;
            }
            return;
        }
        self.fall_and_look(i, m, b);
        let eye = [b.weapon[1], b.weapon[2], b.weapon[3]];
        let o = &self.objects[i];
        let (timer, anim, pos) = (o.timer, o.anim, o.pos);
        let aim = wrap(self.minds[m].angle_from(pos) - o.angle);
        let mut next = -1;
        if self.minds[m].target_energy < 1 && self.minds[m].alert {
            next = 0;
            self.minds[m].alert = false;
        }
        if b.timeout[1] >= 0 && timer >= b.timeout[0] {
            next = b.timeout[1];
        }
        if b.in_sight[1] >= 0 && timer == b.in_sight[0] && self.sees(i, m, eye, false) {
            next = b.in_sight[1];
        }
        if timer == b.random[0] {
            for k in [1, 3] {
                if self.percent() < b.random[k] {
                    next = b.random[k + 1];
                    break;
                }
            }
        }
        if b.sees[2] >= 0 {
            if !self.minds[m].alert && aim.abs() <= 0x7F && self.sees(i, m, eye, false) {
                self.shout(i, m, def);
                self.minds[m].alert = true;
            }
            if self.minds[m].alert && (anim - b.sees[0]).abs() < b.sees[1] {
                next = b.sees[2];
            }
        }
        if b.change[0] != 0 && timer == b.change[1] {
            let op = if self.minds[m].ammo > 0 { b.change[2] } else { b.change[3] };
            if op >= 0 {
                next = op;
            }
        }
        // Novo tiro da mesma posicao, cada vez menos provavel.
        let luck = ((((self.jitter_at as i32 + self.tick) >> 2) + m as i32) & 0xF) - self.rules.difficulty as i32;
        let mind = &mut self.minds[m];
        if b.again[1] >= 0 && timer >= b.again[0] && luck + mind.again <= b.again[2] {
            next = b.again[1];
            mind.again += 2;
        } else {
            mind.again = 0;
        }
        if next >= 0 {
            self.objects[i].next = next;
        }
        self.feel(i, m, def, b);
        self.attack(i, m, def, b, aim);
        self.walk(i, m, b);
    }

    fn fall_and_look(&mut self, i: usize, m: usize, b: &Brain) {
        let o = &mut self.objects[i];
        let mind = &mut self.minds[m];
        if b.mode & 8 == 0 {
            let (hurt, dead) = mind.fall_step(o.depth, o.liquid);
            o.wound += hurt;
            if dead {
                o.energy = 0;
            }
        } else {
            mind.fall = 0;
        }
        self.watch(m);
        let Game { minds, objects, script, .. } = self;
        let supplies = minds[m].supplies;
        let useful = |slot: i32| {
            objects.get(slot.max(0) as usize).is_some_and(|o| {
                let item = script.actors.get(&o.actor).and_then(|a| a.contents()).map_or(-1, |c| c.0);
                slot > 0
                    && o.state == ObjectState::Active
                    && o.op == 0
                    && (matches!(item, 0x10 | 0x11) || supplies.contains(&item))
            })
        };
        let pos = objects[i].pos;
        minds[m].search_step(pos, &useful);
        self.collect(i, m);
    }

    /// O inimigo recolhe o item do ponto onde esta (0x47e3b0).
    fn collect(&mut self, i: usize, m: usize) {
        let mind = &self.minds[m];
        let (near, dist) = mind.nearest(self.objects[i].pos);
        if !mind.alert || dist >= ARRIVED {
            return;
        }
        let Some(p) = mind.path.get(near).and_then(|p| mind.way.points.get(p.1)) else { return };
        let script = self.script.clone();
        for slot in p.items.into_iter().filter(|s| *s > 0) {
            let Some(o) = self.objects.get(slot as usize) else { continue };
            let contents = script.actors.get(&o.actor).and_then(|a| a.contents());
            let Some((item, amount, ammo)) = contents.filter(|_| o.state == ObjectState::Active && o.op == 0) else {
                continue;
            };
            let mind = &mut self.minds[m];
            match item {
                0x10 => self.objects[i].shield += amount,
                0x11 => self.objects[i].energy += amount,
                _ if item == mind.supplies[0] => mind.ammo += ammo,
                _ if item == mind.supplies[1] => mind.ammo += amount,
                _ => continue,
            }
            mind.wanted &= if matches!(item, 0x10 | 0x11) { !WANT_HEALTH } else { !WANT_AMMO };
            self.objects[slot as usize].next = 1;
            break;
        }
    }

    /// Dor, fuga e morte.
    fn feel(&mut self, i: usize, m: usize, def: &ActorDef, b: &Brain) {
        let o = &mut self.objects[i];
        if o.wound <= 0 && o.energy > 0 {
            return;
        }
        if def.vulnerable != 0 {
            o.skin = if o.energy - o.wound <= def.energy / 2 { 2 } else { o.skin.max(1) };
        }
        let mind = &mut self.minds[m];
        if o.energy < def.panic {
            mind.wanted |= FLEE;
        }
        if o.energy < def.seek_health {
            mind.wanted |= WANT_HEALTH;
        }
        if mind.target_energy > 0 {
            mind.alert = true;
        }
        let mut op = -1;
        if self.percent() <= def.hurt_chance {
            op = if b.hurt[1] >= 0 && (b.hurt[0] < 0 || self.tick & 7 < 4) { b.hurt[1] } else { b.hurt[0] };
        }
        let o = &mut self.objects[i];
        if b.hurt[2] >= 0 && o.energy <= o.wound {
            op = b.hurt[2];
            self.kills += 1;
        }
        objects::apply_wound(o);
        if op < 0 {
            return;
        }
        o.next = op;
        let (pos, depth) = (o.pos, o.depth);
        if depth < 0x18 && def.sounds > 1 {
            const CRIES: [&str; 4] =
                ["przeciwnik_rana_1", "przeciwnik_rana_2", "przeciwnik_rana_3", "przeciwnik_rana_4"];
            self.sound(Cue::Event(CRIES[(self.tick as usize + m) & 3]), Some(pos));
        }
    }

    /// Proximidade, alcance e disparo (0x45e3d0).
    fn attack(&mut self, i: usize, m: usize, def: &ActorDef, b: &Brain, aim: i32) {
        let o = &self.objects[i];
        let (pos, anim, timer) = (o.pos, o.anim, o.timer);
        let eye = [b.weapon[1], b.weapon[2], b.weapon[3]];
        let mind = &self.minds[m];
        let d: [i32; 3] = std::array::from_fn(|k| mind.target[k] - pos[k]);
        if mind.target_energy > 0
            && !mind.alert
            && b.sees[2] >= 0
            && mind.nearest(mind.target).0 != mind.current
            && d[0].abs() + d[1].abs() < NOTICE[self.rules.difficulty]
        {
            self.shout(i, m, def);
            self.minds[m].alert = true;
        }
        let d2 = d.iter().map(|v| (*v as i64).pow(2)).sum::<i64>();
        let cone = (self.rules.difficulty as i32 * 5 + 20) * if self.minds[m].alert { 16 } else { 8 };
        for (r, range) in [(b.melee, (def.melee as i64).pow(2)), (b.shoot, i64::MAX)] {
            if r[2] < 0 || (anim - r[0]).abs() >= r[1] {
                continue;
            }
            if self.minds[m].ammo <= 0 {
                self.minds[m].wanted |= if def.seek_ammo != 0 { WANT_AMMO } else { FLEE };
                continue;
            }
            if d2 > range || aim.abs() >= cone || !self.sees(i, m, eye, true) {
                continue;
            }
            if !self.minds[m].alert {
                self.shout(i, m, def);
                self.minds[m].alert = true;
            }
            self.objects[i].next = r[2];
            break;
        }
        if b.weapon[0] >= 0 && timer == b.weapon[4] && aim.abs() < 0x10 && self.minds[m].ammo > 0 {
            let w = self.minds[m].weapon;
            self.enemy_shot(i, m, def, if w > 0 { w } else { b.weapon[0] }, eye);
            self.minds[m].ammo -= 1;
        }
    }

    /// Giro e passo conforme o `tryb_pracy`.
    fn walk(&mut self, i: usize, m: usize, b: &Brain) {
        let pos = self.objects[i].pos;
        let mut rate = 1;
        match b.mode & 7 {
            mode @ (1 | 3) => {
                if mode == 3 {
                    self.minds[m].alert = false;
                }
                let Some(p) = self.minds[m].waypoint(pos) else { return };
                let o = &mut self.objects[i];
                let d = wrap(heading(p[0] - pos[0], p[1] - pos[1]) - o.angle);
                let (turn, r) = match (mode, d) {
                    (1, _) => steer(d),
                    (_, -0x20..=0x20) => (d, 8),
                    _ => (2 * d.signum(), 8),
                };
                o.angle = (o.angle + turn) & 1023;
                rate = r;
            }
            2 => {
                let a = self.minds[m].angle_from(pos);
                let o = &mut self.objects[i];
                let (turn, r) = steer(a - o.angle);
                o.angle = (o.angle + turn) & 1023;
                rate = r;
            }
            _ => {}
        }
        if b.speed != 0 {
            let o = &mut self.objects[i];
            let (s, c) = sin_cos(o.angle);
            o.vel[0] += fix(s * b.speed * rate / 8);
            o.vel[1] += fix(c * b.speed * rate / 8);
        }
    }

    /// Centro do corpo do alvo da mente `m`.
    pub(super) fn target_of(&self, m: usize) -> [i32; 3] {
        self.minds[m].target
    }
}
