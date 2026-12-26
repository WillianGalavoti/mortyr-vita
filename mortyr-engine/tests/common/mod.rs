//! Jogador automatico: acha o caminho ate a saida com a propria fisica do jogo.
//!
//! Busca em largura a partir do jogador, com portas e elevadores parados no
//! lugar; anda de verdade ate o alvo, espera o que se mexeu e busca de novo.
#![allow(dead_code)]

pub mod explore;

use mortyr_engine::game::{Game, GameEvent, GameInput, ObjectState, Rules};
use mortyr_engine::{Camera, CollisionWorld, Player, PlayerInput};
use mortyr_formats::script::Code;
use mortyr_formats::{level::load_script, HalArchive, HalDir, IcFile, Level, LevelIndex};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, BinaryHeap};
use std::fs::File;
use std::io::BufReader;
use std::rc::Rc;

pub struct Data {
    pub hal: HalArchive<BufReader<File>>,
    pub index: LevelIndex,
    pub ic: IcFile,
}

/// `None` = sem o MAIN.HAL nesta maquina.
pub fn open() -> Option<Data> {
    let path = std::env::var("MORTYR_MAIN_HAL")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../MAIN.HAL").into());
    let mut hal = HalArchive::open(&path).ok()?;
    let index = LevelIndex::load(&mut hal).unwrap();
    let e = hal.find_in(HalDir::Data, "IC.STD").cloned().unwrap();
    let ic = IcFile::parse(&hal.read(&e).unwrap());
    Some(Data { hal, index, ic })
}

impl Data {
    pub fn game(&mut self, n: i32, difficulty: usize) -> (Level, Game) {
        self.game_with(n, difficulty, None)
    }

    #[allow(dead_code)]
    pub fn game_with(&mut self, n: i32, difficulty: usize, carry: Option<&mortyr_engine::game::Loadout>) -> (Level, Game) {
        let level = Level::load(&mut self.hal, &self.index, n).unwrap();
        let script = Rc::new(load_script(&mut self.hal, &level.stage).unwrap());
        let world = CollisionWorld::build(&level, &self.index.txtab, &self.index.txmat, 8);
        let g = Game::new(&level, script, world, Rules::new(&self.ic, difficulty), carry);
        (level, g)
    }
}

pub fn look(yaw: f32) -> Camera {
    Camera { pos: [0.0; 3], yaw, pitch: 0.0 }
}

#[derive(Clone, Copy)]
struct Move {
    heading: u8,
    jump: bool,
    crouch: bool,
    /// Na agua o pulo fica apertado.
    swim: bool,
    ticks: u32,
    /// Onde a busca terminou este passo.
    to: [i32; 3],
}

impl Move {
    fn yaw(self) -> f32 {
        self.heading as f32 * std::f32::consts::TAU / 16.0
    }

    fn input(self, t: u32) -> PlayerInput {
        PlayerInput { forward: true, jump: self.jump && (t < 2 || self.swim), crouch: self.crouch, ..Default::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Goal {
    Exit,
    /// Objeto do tipo chave.
    Key(usize),
    /// Inimigo que larga uma chave.
    Carrier(usize),
    /// Porta, elevador ou interruptor.
    Mover(u32),
    /// Em cima de um elevador ou plataforma.
    Ride(u32),
    /// Lugar que nenhuma busca anterior alcancou.
    New,
    /// Lugar mais longe, quando nada mais resta.
    Far,
    /// Zona que liga um gatilho, ou segredo.
    Zone(usize),
    /// Interruptor de tiro.
    Shoot(u32),
}

/// Metas paradas de uma busca (centro e meia medida).
#[derive(Default)]
struct Spots {
    exits: Vec<([i32; 3], [i32; 3])>,
    keys: Vec<(usize, [i32; 3], [i32; 3])>,
    carriers: Vec<(usize, [i32; 3])>,
}

struct Node {
    player: Player,
    from: usize,
    by: Move,
}

#[derive(Clone)]
pub struct Walker {
    pub game: Game,
    tries: HashMap<Goal, u32>,
    /// Replanejamentos por desvio de cada meta: depois de 2, segue o caminho
    /// mesmo desviado (corrente, inimigo, portao que ainda vai abrir).
    swerves: HashMap<Goal, u32>,
    /// Regras de elevador chamado por botao (niveis 2 e 3); `false` = o robo
    /// antigo, que chega em outros (34, 39).
    pub lifts: bool,
    /// A busca de uma meta por vez para depois deste instante.
    pub until: Option<std::time::Instant>,
    known: HashSet<[i32; 3]>,
    pub ticks: u32,
    /// Tempo gasto nas buscas.
    pub searching: std::time::Duration,
    pub reached: usize,
    /// Lugares da maior busca.
    pub places: Vec<[i32; 3]>,
    pub exit: Option<i32>,
    pub log: Vec<String>,
}

fn carries(script: &mortyr_formats::Script, actor: i32) -> bool {
    let ops = script.actors.get(&actor).map(|d| d.ops.as_slice()).unwrap_or_default();
    let key = |a: i32| script.actors.get(&a).and_then(|d| d.contents()).is_some_and(|x| (8..=10).contains(&x.0));
    ops.iter().flatten().any(|c| c.code == Code::Drop && key(c.arg(5)))
}

fn cell(p: &Player) -> [i32; 3] {
    [p.pos[0].div_euclid(24), p.pos[1].div_euclid(24), p.pos[2].div_euclid(24)]
}

/// Metas que o jogador toca em `p`.
fn goals_at(movers: &mortyr_engine::Movers, lifts: bool, spots: &Spots, p: &Player) -> Vec<Goal> {
    let (c, h) = p.body();
    let mut out = Vec::new();
    for (center, half) in &spots.exits {
        if (0..3).all(|k| (center[k] - c[k]).abs() < half[k] + h[k]) {
            out.push(Goal::Exit);
        }
    }
    for (i, center, half) in &spots.keys {
        if (0..3).all(|k| (center[k] - c[k]).abs() <= half[k] + h[k]) {
            out.push(Goal::Key(*i));
        }
    }
    for (i, pos) in &spots.carriers {
        if (0..3).all(|k| (pos[k] - p.pos[k]).abs() < [140, 140, 60][k]) {
            out.push(Goal::Carrier(*i));
        }
    }
    if p.contact.touched.is_empty() {
        return out;
    }
    // Botao que chama o elevador onde se esta so o leva de volta.
    let under: Vec<i32> = movers.list.iter().filter(|m| {
        m.state > 0 && m.half[0] > 24 && m.half[1] > 24
            && (0..2).all(|k| (p.pos[k] - m.center[k]).abs() <= m.half[k] + 4)
            && (p.pos[2] - (m.center[2] - m.half[2])).abs() < 8
    }).map(|m| m.link()).filter(|l| *l >= 0).collect();
    let calls_under = |b: &mortyr_engine::Mover| {
        lifts && b.link() >= 0 && movers.triggers.get(b.link() as usize & 0x1FF).is_some_and(|t| under.contains(&t.next))
    };
    for v in &p.contact.touched {
        if let Some(m) = movers.get(*v as usize).filter(|m| m.state > 0 && !calls_under(m)) {
            let wide = m.half[0] > 24 && m.half[1] > 24;
            if wide && p.on_ground() && p.pos[2] <= m.center[2] - m.half[2] + 2 {
                out.push(Goal::Ride(*v));
            }
            out.push(Goal::Mover(*v));
        }
    }
    out
}

impl Walker {
    /// `fight` = inimigos presentes; senao o caminho e testado sozinho.
    pub fn new(mut game: Game, fight: bool) -> Walker {
        if !fight {
            let script = game.script.clone();
            let blockers = game.exit_blockers();
            for (i, o) in game.objects.iter_mut().enumerate() {
                if o.ai.is_some() && !carries(&script, o.actor) && !blockers.contains(&i) {
                    o.state = ObjectState::Empty;
                }
            }
        }
        // Quem joga atira nos vidros.
        game.world.break_all_glass();
        Walker { game, tries: HashMap::new(), swerves: HashMap::new(), lifts: true, known: HashSet::new(), ticks: 0, searching: Default::default(), reached: 0, places: Vec::new(), exit: None, until: None, log: Vec::new() }
    }

    fn step(&mut self, input: PlayerInput, yaw: f32) {
        self.game.objects[0].energy = 100;
        self.game.step(GameInput { walk: input, ..Default::default() }, &look(yaw));
        self.ticks += 1;
        for e in std::mem::take(&mut self.game.events) {
            match e {
                GameEvent::EndLevel(n) => self.exit = Some(n),
                GameEvent::EndGame => self.exit = Some(0),
                GameEvent::Message(m) => self.log.push(m),
                GameEvent::Banner(b) => self.log.push(format!("aviso {b:?}")),
                GameEvent::Note(n) => self.log.push(format!("papel {n}")),
                _ => {}
            }
        }
        if self.ticks % 8 == 0 {
            self.shoot_switches();
        }
    }

    /// Interruptores de tiro a vista do jogador sao acertados na hora.
    fn shoot_switches(&mut self) {
        let eye = self.game.player.eye(1.0);
        let hits: Vec<u32> = self.game.movers.list.iter().filter(|m| m.key == -1).filter_map(|m| {
            let d: [f32; 3] = std::array::from_fn(|k| m.center[k] as f32 - eye[k]);
            let len = d.iter().map(|c| c * c).sum::<f32>().sqrt().max(1.0);
            let hit = self.game.world.ray(eye, d.map(|c| c / len), len + 8.0, false)?;
            (hit.voxel as usize == m.voxel).then_some(hit.voxel)
        }).collect();
        for v in hits {
            self.game.movers.shot(v);
            self.log.push(format!("tiro no interruptor {v}"));
        }
    }

    /// Metas que nao mudam durante uma busca, com o custo ja calculado.
    fn spots(&self) -> Spots {
        let g = &self.game;
        let blockers = g.exit_blockers();
        let mut out = Spots::default();
        if blockers.is_empty() {
            out.exits = g.zones.iter().filter(|z| matches!(z.kind, 1 | 18)).map(|z| (z.center, z.half)).collect();
        }
        for (i, o) in g.objects.iter().enumerate().skip(1) {
            if let Some(b) = o.body.filter(|_| o.class == 4) {
                let key = g.script.actors[&o.actor].contents().is_some_and(|x| (8..=10).contains(&x.0));
                if key || blockers.contains(&i) {
                    out.keys.push((i, b.center, b.half));
                }
            }
            if o.energy > 0 && o.state == ObjectState::Active
                && (carries(&g.script, o.actor) || o.class == 2 && blockers.contains(&i))
            {
                out.carriers.push((i, o.pos));
            }
        }
        out
    }

    /// Tentativas ja feitas; botao que so chama elevador comeca com uma, para
    /// que explorar o lugar novo venha antes de mandar o elevador embora.
    fn cost(&self, g: Goal) -> u32 {
        let n = self.tries.get(&g).copied().unwrap_or(0);
        let call = match g {
            Goal::Mover(b) if self.lifts => self.game.movers.get(b as usize).is_some_and(|b| {
                let ms = &self.game.movers;
                b.link() >= 0
                    && ms.triggers.get(b.link() as usize & 0x1FF).is_some_and(|t| {
                        t.next >= 0 && ms.list.iter().any(|e| e.link() == t.next && e.half[0] > 24 && e.half[1] > 24)
                    })
            }),
            _ => false,
        };
        n + u32::from(call)
    }

    /// Saidas, chaves e botoes ainda nao tentados.
    fn targets(&self) -> Vec<[i32; 3]> {
        let new = |g: Goal| !self.tries.contains_key(&g);
        let g = &self.game;
        let blockers = g.exit_blockers();
        let mut out: Vec<_> = blockers.iter().map(|i| g.objects[*i].pos).collect();
        out.extend(g.zones.iter().filter(|z| blockers.is_empty() && matches!(z.kind, 1 | 18)).map(|z| z.center));
        for (i, o) in g.objects.iter().enumerate().skip(1).filter(|(_, o)| o.state == ObjectState::Active) {
            let key = g.script.actors.get(&o.actor).and_then(|a| a.contents()).is_some_and(|x| (8..=10).contains(&x.0));
            if key && new(Goal::Key(i)) || o.energy > 0 && carries(&g.script, o.actor) && new(Goal::Carrier(i)) {
                out.push(o.pos);
            }
        }
        out.extend(g.movers.list.iter().filter(|m| m.state > 0 && new(Goal::Mover(m.voxel as u32))).map(|m| m.center));
        out
    }

    /// Menor numero de tentativas primeiro; em empate, o mais perto.
    fn search(&mut self, limit: usize) -> Option<(Goal, Vec<Move>)> {
        let start = self.game.player.clone();
        let still = Move { heading: 0, jump: false, crouch: false, swim: false, ticks: 0, to: [0; 3] };
        let mut seen = HashSet::from([cell(&start)]);
        let mut nodes = vec![Node { player: start, from: 0, by: still }];
        let targets = self.targets();
        let spots = self.spots();
        // Passos andados mais a distancia ao alvo mais proximo, com peso.
        let guess = |p: &Player| {
            let d = |t: &[i32; 3]| (0..3).map(|k| (t[k] - p.pos[k]).abs()).max().unwrap();
            targets.iter().map(d).min().unwrap_or(0) * 2
        };
        let mut walked = vec![0];
        let mut queue = BinaryHeap::from([Reverse((guess(&nodes[0].player), 0usize))]);
        let mut best: Option<(u32, Goal, usize)> = None;
        'all: while let Some(Reverse((_, i))) = queue.pop() {
            let mut blocked = [false; 16];
            for (jump, crouch) in [(false, false), (true, false), (false, true)] {
                for heading in 0..16 {
                    // Agachar so interessa onde em pe nao se passa.
                    if crouch && !blocked[heading as usize] && nodes[i].player.crouch == 0 {
                        continue;
                    }
                    let m = Move { heading, jump, crouch, swim: jump && nodes[i].player.depth >= 16, ticks: if jump { 16 } else if crouch { 12 } else { 5 }, to: [0; 3] };
                    let mut p = nodes[i].player.clone();
                    if jump && !p.on_ground() && p.depth < 20 {
                        continue;
                    }
                    let l = look(m.yaw());
                    let mut goal = None;
                    let mut deadly = false;
                    let burning = nodes[i].player.liquid > 2 && nodes[i].player.depth > 0;
                    let mut ticks = m.ticks;
                    for t in 0..m.ticks {
                        p.tick(&self.game.world, m.input(t), &l);
                        // Elevador ou agua empurram; parede movel conta como toque.
                        deadly |= !burning && p.liquid > 2 && p.depth > 8 || p.fall_damage > 30;
                        let g = goals_at(&self.game.movers, self.lifts, &spots, &p);
                        if let Some(g) = g.into_iter().min_by_key(|g| (*g != Goal::Exit, self.cost(*g))) {
                            let n = if g == Goal::Exit { 0 } else { self.cost(g) };
                            if best.as_ref().is_none_or(|b| n < b.0 || g == Goal::Exit && b.1 != Goal::Exit) {
                                goal = Some((n, g));
                                ticks = t + 1;
                                break;
                            }
                        }
                    }
                    if deadly {
                        continue;
                    }
                    if !jump && !crouch {
                        let from = nodes[i].player.pos;
                        blocked[heading as usize] = (0..2).all(|k| (p.pos[k] - from[k]).abs() < 12);
                    }
                    let fresh = seen.insert(cell(&p));
                    if !fresh && goal.is_none() {
                        continue;
                    }
                    walked.push(walked[i] + if jump { 128 } else { 40 });
                    let to = p.pos;
                    nodes.push(Node { player: p, from: i, by: Move { ticks, to, ..m } });
                    let id = nodes.len() - 1;
                    if let Some((n, g)) = goal {
                        best = Some((n, g, id));
                        // Algo novo por perto vale mais que a saida la longe.
                        if n == 0 {
                            break 'all;
                        }
                    }
                    if fresh && nodes.len() < limit {
                        queue.push(Reverse((walked[id] + guess(&nodes[id].player), id)));
                    }
                }
            }
        }
        if nodes.len() > self.reached {
            self.reached = nodes.len();
            self.places = nodes.iter().map(|n| n.player.pos).collect();
        }
        // Depois de tudo tentado, vale mais o que se abriu de novo.
        let fresh: Vec<usize> = (0..nodes.len()).filter(|i| !self.known.contains(&cell(&nodes[*i].player))).collect();
        self.known.extend(seen);
        if let (Some((1.., g, _)), Some(id)) = (best, fresh.last().filter(|_| fresh.len() > 20)) {
            if g != Goal::Exit {
                best = Some((0, Goal::New, *id));
            }
        }
        let (_, goal, mut id) = best.unwrap_or((0, Goal::Far, nodes.len() - 1));
        let mut path = Vec::new();
        while id != 0 {
            path.push(nodes[id].by);
            id = nodes[id].from;
        }
        path.reverse();
        Some((goal, path))
    }

    /// Caminho curto ate o primeiro estado em que `done` vale (busca A* simples).
    fn search_for(&self, done: &dyn Fn(&Player) -> bool, target: [i32; 3], limit: usize) -> Option<Vec<Move>> {
        let start = self.game.player.clone();
        let still = Move { heading: 0, jump: false, crouch: false, swim: false, ticks: 0, to: [0; 3] };
        let guess = |p: &Player| (0..3).map(|k| (target[k] - p.pos[k]).abs()).max().unwrap() * 2;
        let mut seen = HashSet::from([cell(&start)]);
        let mut walked = vec![0];
        let mut queue = BinaryHeap::from([Reverse((guess(&start), 0usize))]);
        let mut nodes = vec![Node { player: start, from: 0, by: still }];
        let mut found = None;
        'all: while let Some(Reverse((_, i))) = queue.pop() {
            for jump in [false, true] {
                for heading in 0..16 {
                    let m = Move { heading, jump, crouch: false, swim: jump && nodes[i].player.depth >= 16, ticks: if jump { 16 } else { 5 }, to: [0; 3] };
                    let mut p = nodes[i].player.clone();
                    if jump && !p.on_ground() && p.depth < 20 {
                        continue;
                    }
                    let l = look(m.yaw());
                    let mut ticks = m.ticks;
                    let mut hit = false;
                    for t in 0..m.ticks {
                        p.tick(&self.game.world, m.input(t), &l);
                        if done(&p) {
                            ticks = t + 1;
                            hit = true;
                            break;
                        }
                    }
                    if p.fall_damage > 30 {
                        continue;
                    }
                    if !seen.insert(cell(&p)) && !hit {
                        continue;
                    }
                    walked.push(walked[i] + if jump { 128 } else { 40 });
                    let to = p.pos;
                    nodes.push(Node { player: p, from: i, by: Move { ticks, to, ..m } });
                    let id = nodes.len() - 1;
                    if hit {
                        found = Some(id);
                        break 'all;
                    }
                    if nodes.len() < limit {
                        queue.push(Reverse((walked[id] + guess(&nodes[id].player), id)));
                    }
                }
            }
        }
        let mut id = found?;
        let mut path = Vec::new();
        while id != 0 {
            path.push(nodes[id].by);
            id = nodes[id].from;
        }
        path.reverse();
        Some(path)
    }

    fn walk(&mut self, path: &[Move]) -> bool {
        for m in path {
            for t in 0..m.ticks {
                self.step(m.input(t), m.yaw());
                if self.exit.is_some() {
                    return true;
                }
            }
        }
        false
    }

    /// Elevador parado que espera um gatilho apagado: so parte com um botao de fora.
    fn needs_call(&self, v: u32) -> bool {
        let g = &self.game;
        g.movers.get(v as usize).is_some_and(|m| {
            m.link() >= 0 && g.movers.triggers.get(m.link() as usize & 0x1FF).is_some_and(|t| t.waits && !t.active)
        })
    }

    /// Em cima do elevador `v` parado: corre ao botao que o chama, volta para cima
    /// dele antes de ele partir (uns 20 tiques) e espera a viagem.
    fn call_and_ride(&mut self, v: u32) -> bool {
        let g = &self.game;
        let Some(m) = g.movers.get(v as usize) else { return false };
        let (center, half, link) = (m.center, m.half, m.link());
        let mut buttons: Vec<(u32, [i32; 3])> = g
            .movers
            .list
            .iter()
            .filter(|b| b.voxel as u32 != v && b.state > 0 && b.link() >= 0)
            .filter(|b| g.movers.triggers.get(b.link() as usize & 0x1FF).is_some_and(|t| t.next == link))
            .map(|b| (b.voxel as u32, b.center))
            .collect();
        let me = g.player.pos;
        buttons.sort_by_key(|(_, c)| (0..3).map(|k| (c[k] - me[k]).abs()).sum::<i32>());
        let verbose = std::env::var_os("VERBOSO").is_some();
        if verbose {
            println!("  botoes de {v}: {buttons:?}");
        }
        for (b, bc) in buttons {
            let touch = move |p: &Player| p.contact.touched.contains(&b);
            let Some(go) = self.search_for(&touch, bc, 4000) else {
                if verbose {
                    println!("  sem caminho ate o botao {b}");
                }
                continue;
            };
            if go.iter().map(|m| m.ticks).sum::<u32>() > 300 {
                continue;
            }
            if self.walk(&go) {
                return true;
            }
            let top = center[2] - half[2];
            let on = move |p: &Player| p.on_ground() && p.contact.touched.contains(&v) && p.pos[2] <= top + 2;
            let Some(back) = self.search_for(&on, [center[0], center[1], top], 4000) else {
                if verbose {
                    println!("  sem caminho de volta ao elevador {v}");
                }
                continue;
            };
            self.log.push(format!("chama o elevador {v} pelo botao {b} e sobe em {} passos", back.len()));
            if self.walk(&back) {
                return true;
            }
            if verbose {
                println!("  chamou {v} pelo botao {b}, volta em {} passos", back.len());
            }
            // Espera partir e parar de novo.
            let (mut last, mut moved, mut quiet) = (self.game.movers.get(v as usize).unwrap().center, false, 0);
            for _ in 0..1500 {
                self.step(PlayerInput::default(), 0.0);
                if self.exit.is_some() {
                    return true;
                }
                let c = self.game.movers.get(v as usize).unwrap().center;
                quiet = if c == last { quiet + 1 } else { 0 };
                moved |= c != last;
                last = c;
                if moved && quiet > 10 || !moved && quiet > 120 {
                    break;
                }
            }
            return true;
        }
        false
    }

    /// Joga ate sair ou esgotar as rodadas.
    pub fn run(&mut self, rounds: u32, limit: usize) -> bool {
        for _ in 0..4 {
            self.step(PlayerInput::default(), 0.0);
        }
        for _ in 0..rounds {
            let clock = std::time::Instant::now();
            if self.until.is_some_and(|t| clock > t) {
                return false;
            }
            let Some((goal, path)) = self.search(limit) else { return false };
            self.searching += clock.elapsed();
            let n = self.tries.entry(goal).or_default();
            *n += 1;
            // Nada novo depois de varias voltas: desiste.
            if *n > 8 && goal != Goal::New {
                return false;
            }
            let line = format!("{goal:?} em {} passos a partir de {:?}, {} lugares", path.len(), self.game.player.pos, self.reached);
            if std::env::var_os("VERBOSO").is_some() {
                println!("{line}");
            }
            self.log.push(line);
            for m in path {
                for t in 0..m.ticks {
                    self.step(m.input(t), m.yaw());
                    if self.exit.is_some() {
                        return true;
                    }
                }
                // Algo mudou no caminho (porta fechou, elevador saiu): replaneja.
                let at = self.game.player.pos;
                // Desligado por padrao: ajudou pouco (18) e atrapalhou 15 e 24.
                let replan = std::env::var_os("REPLANEJA").is_some();
                let pushed = self.game.player.push != [0; 3];
                if replan && !pushed && (0..3).any(|k| (at[k] - m.to[k]).abs() > 40) {
                    let n = self.swerves.entry(goal).or_default();
                    *n += 1;
                    if *n > 2 {
                        continue;
                    }
                    if std::env::var_os("VERBOSO").is_some() {
                        println!("  desviou em {at:?}, esperava {:?}", m.to);
                    }
                    break;
                }
            }
            if let Goal::Ride(v) = goal {
                if std::env::var_os("VERBOSO").is_some() {
                    let m = self.game.movers.get(v as usize).unwrap();
                    let t = self.game.movers.triggers.get(m.link().max(0) as usize).copied();
                    println!("  em cima de {v}: estado {} sub {} c {} gatilho {:?} chamar {}", m.state, m.sub, m.counter, t, self.needs_call(v));
                }
                if self.lifts && self.needs_call(v) && self.call_and_ride(v) {
                    if self.exit.is_some() {
                        return true;
                    }
                    continue;
                }
            }
            if let Goal::Key(_) = goal {
                // Com a chave na mao, as fechaduras valem de novo.
                self.tries.retain(|g, _| !matches!(g, Goal::Mover(_) | Goal::Ride(_)));
            }
            if let Goal::Carrier(i) = goal {
                // O tanque do nivel 24 so confere o dano no fim de cada operacao.
                self.game.objects[i].wound = 100_000;
                for t in 0..600 {
                    if t >= 80 && self.game.objects[i].energy <= 0 {
                        break;
                    }
                    self.step(PlayerInput::default(), 0.0);
                }
            }
            // Botao de elevador: na primeira vez corre para cima dele.
            // O botao chamou um elevador: ha 1,6 s para subir nele.
            if matches!(goal, Goal::Mover(_)) {
                for _ in 0..12 {
                    self.step(PlayerInput::default(), 0.0);
                    let movers = &self.game.movers;
                    let called: Vec<u32> =
                        movers.list.iter().filter(|m| (24..32).contains(&m.state) && movers.called(m)).map(|m| m.voxel as u32).collect();
                    if !called.is_empty() {
                        for v in called {
                            // Nas voltas pares fica de fora, para ele descer vazio.
                            if self.tries[&goal] % 2 == 1 {
                                self.tries.remove(&Goal::Ride(v));
                            }
                        }
                        break;
                    }
                }
            }
            // Ja em cima de um (nivel 33: a fechadura fica na borda), espera a subida.
            let feet = self.game.player.pos;
            let lifted = self.game.movers.list.iter().any(|m| {
                m.state > 0
                    && m.half[0] > 24
                    && m.half[1] > 24
                    && (0..2).all(|k| (feet[k] - m.center[k]).abs() <= m.half[k] + 14)
                    && (feet[2] - (m.center[2] - m.half[2])).abs() < 24
            });
            if matches!(goal, Goal::Mover(_)) && !lifted && self.tries[&goal] % 2 == 1 {
                continue;
            }
            // Espera parado a porta abrir ou o elevador chegar.
            let moving = |g: &Game| g.movers.list.iter().map(|m| (m.center, m.half)).collect::<Vec<_>>();
            let mut quiet = 0;
            // O elevador pisado leva 2 s para partir.
            let patience = if lifted || matches!(goal, Goal::Ride(_)) { 120 } else { 12 };
            for _ in 0..600 {
                let before = moving(&self.game);
                self.step(PlayerInput::default(), 0.0);
                quiet = if before == moving(&self.game) { quiet + 1 } else { 0 };
                if self.exit.is_some() {
                    return true;
                }
                if quiet > patience {
                    break;
                }
            }
        }
        false
    }
}

/// Resultado da ronda por um nivel.
#[derive(Default, Debug)]
pub struct Patrol {
    pub enemies: usize,
    /// Sem nenhum ponto de caminho, embora o roteiro ande por caminhos.
    pub pathless: Vec<String>,
    pub outside: Vec<String>,
    pub stuck: Vec<String>,
    pub shots: usize,
}

/// Leva o jogador de inimigo em inimigo, com todos alertados e o jogador imortal.
pub fn patrol(g: &mut Game, stay: u32) -> Patrol {
    let mut out = Patrol::default();
    let script = g.script.clone();
    // Fora do mapa desde o comeco = cenario (avioes).
    let inside = |g: &Game, i: usize| {
        let o = &g.objects[i];
        let z = o.body.map_or(o.pos[2] - 32, |b| b.center[2]);
        g.world.contains([o.pos[0], o.pos[1], z])
    };
    let active = |g: &Game, i: usize| g.objects[i].ai.is_some() && g.objects[i].state == ObjectState::Active;
    let list: Vec<usize> = (1..g.objects.len()).filter(|i| active(g, *i) && inside(g, *i)).collect();
    out.enemies = list.len();
    let name = |g: &Game, i: usize| {
        let o = &g.objects[i];
        format!("{i} {} em {:?}", script.actors[&o.actor].name, o.pos)
    };
    for &i in &list {
        let o = &g.objects[i];
        let walks = script.actors[&o.actor].ops.iter().flatten().filter_map(|c| c.brain.as_ref()).any(|b| b.mode & 7 == 1 && b.speed > 0);
        if walks && g.minds[o.ai.unwrap()].path.is_empty() {
            out.pathless.push(name(g, i));
        }
    }
    let mut gone = HashSet::new();
    let mut frozen: HashSet<usize> = HashSet::new();
    for &i in &list {
        if !active(g, i) {
            continue;
        }
        // Encosta o jogador num ponto do caminho dele, ou onde ele esta.
        let m = g.objects[i].ai.unwrap();
        let spot = g.minds[m].path.last().map_or(g.objects[i].pos, |p| p.0);
        g.player = Player::new(spot);
        let begin = g.objects[i].pos;
        let (mut moved, mut walking) = (0, 0);
        for t in 0..stay {
            g.objects[0].energy = 100;
            g.objects[0].wound = 0;
            for m in g.minds.iter_mut() {
                m.alert = true;
            }
            g.step(GameInput::default(), &look(t as f32 * 0.02));
            out.shots += g.events.drain(..).filter(|e| matches!(e, GameEvent::Effect { effect: mortyr_engine::game::Effect::Muzzle, .. })).count();
            let o = &g.objects[i];
            let d = (0..2).map(|k| (o.pos[k] - begin[k]).abs()).max().unwrap();
            moved = moved.max(d);
            let op = script.actors.get(&o.actor).and_then(|d| d.ops.get(o.op as usize));
            walking += op.into_iter().flatten().filter_map(|c| c.brain.as_ref()).any(|b| b.mode & 7 == 1 && b.speed > 0) as u32;
            for &j in &list {
                if active(g, j) && !inside(g, j) && gone.insert(j) {
                    out.outside.push(name(g, j));
                }
            }
        }
        // Encostado no jogador, que ocupa o ponto final dele, nao e travar.
        let close = (0..2).all(|k| (g.objects[i].pos[k] - g.player.pos[k]).abs() < 40);
        if active(g, i) && !close && walking > stay * 3 / 4 && moved < 8 && frozen.insert(i) {
            let mind = &g.minds[m];
            let way: Vec<_> = mind.path.iter().map(|p| p.0).collect();
            out.stuck.push(format!("{} jogador {:?} ponto {} de {way:?} op {}", name(g, i), g.player.pos, mind.current, g.objects[i].op));
        }
    }
    out
}
