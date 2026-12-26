//! Exploracao por estados: de cada estado do jogo uma inundacao acha todas as
//! metas ao alcance, e cada meta vira um estado novo, jogado de verdade. O robo
//! pode voltar a um estado anterior, mas o caminho final e um so, continuo.
use super::*;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::{Duration, Instant};

/// Espalha a chave de 64 bits de [`pack`].
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100_0000_01B3);
        }
    }
    fn write_u64(&mut self, v: u64) {
        let v = (v ^ v >> 31).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = v ^ v >> 29;
    }
}

type Cells = HashSet<u64, BuildHasherDefault<Mix>>;

fn pack(p: &Player) -> u64 {
    cell(p).iter().fold(0, |a, c| a << 21 | (c + (1 << 20)) as u64)
}

fn unpack(c: u64) -> [i32; 3] {
    std::array::from_fn(|k| (((c >> (21 * (2 - k))) & 0x1F_FFFF) as i32 - (1 << 20)) * 24)
}

/// O que uma inundacao precisa, sem o `Rc` do roteiro.
struct Scene<'a> {
    world: &'a CollisionWorld,
    movers: &'a mortyr_engine::Movers,
    spots: Spots,
    /// Zonas que ligam gatilhos (10) e segredos (2).
    zones: Vec<(usize, [i32; 3], [i32; 3])>,
    /// Enfeites solidos (grades, mesas): param o jogador, mas nao estao no mapa.
    solids: Vec<([i32; 3], [i32; 3])>,
    /// Interruptores que so o tiro aciona.
    targets: Vec<(u32, [i32; 3])>,
}

/// Um passo tentado: o jogador depois dele e as metas tocadas (com o tique).
struct Try {
    player: Player,
    by: Move,
    goals: Vec<(Goal, u32)>,
}

impl Scene<'_> {
    /// Quanto o corpo entra no enfeite mais fundo.
    fn inside(&self, p: &Player) -> i32 {
        let (c, h) = p.body();
        self.solids.iter().map(|s| (0..3).map(|k| s.1[k] + h[k] - (s.0[k] - c[k]).abs()).min().unwrap()).max().unwrap_or(0)
    }

    fn goals(&self, p: &Player) -> Vec<Goal> {
        let mut out = goals_at(self.movers, false, &self.spots, p);
        let (c, h) = p.body();
        let inside = |z: &&(usize, [i32; 3], [i32; 3])| (0..3).all(|k| (z.1[k] - c[k]).abs() < z.2[k] + h[k]);
        out.extend(self.zones.iter().filter(inside).map(|z| Goal::Zone(z.0)));
        out
    }

    /// Interruptores de tiro a vista.
    fn in_sight(&self, p: &Player) -> Vec<Goal> {
        let eye = p.eye(1.0);
        let seen = |(v, c): &&(u32, [i32; 3])| {
            let d: [f32; 3] = std::array::from_fn(|k| c[k] as f32 - eye[k]);
            let len = d.iter().map(|c| c * c).sum::<f32>().sqrt().max(1.0);
            len < 1200.0 && self.world.ray(eye, d.map(|c| c / len), len + 8.0, false).is_some_and(|h| h.voxel == *v)
        };
        self.targets.iter().filter(seen).map(|t| Goal::Shoot(t.0)).collect()
    }

    fn expand(&self, from: &Player, seen: &Cells) -> Vec<Try> {
        let mut out = Vec::new();
        let deep = self.inside(from).max(4);
        let mut blocked = [false; 16];
        // Pular so interessa onde andando nao se passa ou se cai.
        let mut leap = [false; 16];
        let burning = from.liquid > 2 && from.depth > 0;
        for (jump, crouch) in [(false, false), (true, false), (false, true)] {
            if jump && !from.on_ground() && from.depth < 20 {
                continue;
            }
            for heading in (0..16u8).step_by(2).chain((1..16).step_by(2)) {
                let h = heading as usize;
                // Em campo aberto bastam 8 direcoes; as outras, perto de paredes.
                if h & 1 == 1 && !blocked[h - 1] && !blocked[(h + 1) & 15] {
                    continue;
                }
                if crouch && !blocked[h] && from.crouch == 0 || jump && !leap[h] && from.depth == 0 {
                    continue;
                }
                let ticks = if jump { 16 } else if crouch { 12 } else { 5 };
                let mut by = Move { heading, jump, crouch, swim: jump && from.depth >= 16, ticks, to: [0; 3] };
                let l = look(by.yaw());
                let mut p = from.clone();
                let (mut deadly, mut stuck) = (false, false);
                let mut goals: Vec<(Goal, u32)> = Vec::new();
                for t in 0..ticks {
                    p.tick(self.world, by.input(t), &l);
                    deadly |= !burning && p.liquid > 2 && p.depth > 8 || p.fall_damage > 30;
                    stuck = self.inside(&p) > deep;
                    if deadly || stuck {
                        break;
                    }
                    for g in self.goals(&p) {
                        if goals.iter().all(|x| x.0 != g) {
                            goals.push((g, t + 1));
                        }
                    }
                }
                if !jump && !crouch {
                    let moved = (0..2).map(|k| (p.pos[k] - from.pos[k]).abs()).max().unwrap();
                    blocked[h] = moved < 12 || stuck;
                    leap[h] = deadly || moved < 28 || !p.on_ground() || p.pos[2] - from.pos[2] > 12;
                }
                deadly |= stuck;
                if deadly && goals.is_empty() || goals.is_empty() && seen.contains(&pack(&p)) {
                    continue;
                }
                by.to = if deadly { [i32::MAX; 3] } else { p.pos };
                out.push(Try { player: p, by, goals });
            }
        }
        out
    }
}

/// Um estado a explorar.
struct Branch {
    robot: Walker,
    /// Vezes que a ultima meta ja tinha sido usada em outros estados.
    worn: i32,
    /// Chaves pegas e fechaduras abertas.
    progress: i32,
    age: usize,
    /// Quanto o estado anterior abriu de novo (log2).
    opened: i32,
    /// Meta que levou a este estado.
    by: Option<Goal>,
}

pub struct Report {
    pub robot: Walker,
    pub done: bool,
    pub floods: usize,
    pub places: usize,
}

/// Metas ja vistas a partir do estado a que cada meta levou: a memoria de por
/// onde se chega a uma fechadura.
#[derive(Default)]
struct Memory(HashMap<Goal, HashSet<Option<Goal>>>);

impl Memory {
    /// Quantas metas faltam, apos cada uma, para tocar uma fechadura com chave na mao.
    fn ways(&self, locks: &[u32]) -> HashMap<Option<Goal>, i32> {
        let mut out = HashMap::new();
        let mut line: Vec<Goal> = locks.iter().map(|v| Goal::Mover(*v)).collect();
        for far in 1..=6 {
            let from: Vec<Option<Goal>> = line.iter().filter_map(|g| self.0.get(g)).flatten().copied().collect();
            line.clear();
            for g in from {
                if !out.contains_key(&g) {
                    out.insert(g, far);
                    line.extend(g);
                }
            }
        }
        out
    }
}

/// Estado do mapa sem o jogador: moveis, gatilhos, chaves e zonas.
fn signature(g: &Game) -> Vec<i32> {
    let mut s = Vec::new();
    for m in &g.movers.list {
        s.extend([m.state, i32::from(m.sub == 2), m.key]);
        s.extend(m.center.map(|c| c / 8));
        s.extend(m.half);
    }
    s.extend(g.movers.triggers.iter().map(|t| t.active as i32));
    s.extend(g.objects.iter().skip(1).filter(|o| o.class == 4 || o.class == 2 || o.ai.is_some()).map(|o| (o.state != ObjectState::Empty && (o.class == 4 || o.energy > 0)) as i32));
    s.extend(g.zones.iter().map(|z| z.kind));
    s
}

impl Walker {
    fn progress(&self) -> i32 {
        let g = &self.game;
        let keys = g.objects.iter().skip(1).filter(|o| {
            o.state != ObjectState::Empty
                && g.script.actors.get(&o.actor).and_then(|a| a.contents()).is_some_and(|x| (8..=10).contains(&x.0))
        });
        let locks = g.movers.list.iter().filter(|m| (8..=10).contains(&m.key));
        // Chave com inimigo vivo tambem falta: mata-lo nao piora a conta.
        let held = g.objects.iter().skip(1).filter(|o| o.energy > 0 && o.state == ObjectState::Active && carries(&g.script, o.actor));
        -((keys.count() + held.count()) as i32) * 2 - locks.count() as i32
    }

    /// Fechaduras que as chaves na mao abrem.
    fn openable(&self) -> Vec<u32> {
        let g = &self.game;
        g.movers.list.iter().filter(|m| (8..=10).contains(&m.key) && g.arsenal.has_key(&g.script, m.key)).map(|m| m.voxel as u32).collect()
    }

    /// Elevadores parados na altura dos pes, a poucos passos.
    fn lifts_here(&self) -> Vec<usize> {
        let p = self.game.player.pos;
        let here = |m: &&mortyr_engine::Mover| {
            (24..32).contains(&m.state)
                && m.state % 2 == 0
                && (0..2).all(|k| (m.center[k] - p[k]).abs() < m.half[k] + 150)
                && (m.center[2] - m.half[2] - p[2]).abs() < 24
        };
        self.game.movers.list.iter().filter(here).map(|m| m.voxel).collect()
    }

    /// Todas as metas ao alcance com o mapa parado, cada uma com o caminho.
    fn flood(&self, limit: usize, threads: usize) -> (Vec<(Goal, Vec<Move>)>, Cells) {
        let g = &self.game;
        let scene = Scene {
            world: &g.world,
            movers: &g.movers,
            spots: self.spots(),
            zones: g.zones.iter().enumerate().filter(|(_, z)| matches!(z.kind, 2 | 10)).map(|(i, z)| (i, z.center, z.half)).collect(),
            solids: g.objects.iter().skip(1).filter(|o| o.class == 16 && o.state == ObjectState::Active).filter_map(|o| o.body).filter(|b| b.half[0] > 0 && b.half[2] > 0).map(|b| (b.center, b.half)).collect(),
            targets: g.movers.list.iter().filter(|m| m.key == -1).map(|m| (m.voxel as u32, m.center)).collect(),
        };
        let still = Move { heading: 0, jump: false, crouch: false, swim: false, ticks: 0, to: [0; 3] };
        let mut seen = Cells::default();
        seen.insert(pack(&g.player));
        let mut nodes = vec![Node { player: g.player.clone(), from: 0, by: still }];
        let mut found: Vec<(Goal, usize, Move)> = Vec::new();
        let mut layer = 0..1;
        while !layer.is_empty() && nodes.len() < limit && !found.iter().any(|f| f.0 == Goal::Exit) {
            let ids: Vec<usize> = layer.collect();
            let part = ids.len().div_ceil(threads).max(16);
            let (scene, view, known) = (&scene, &nodes, &seen);
            let work = |ids: &[usize]| -> Vec<(usize, Vec<Try>, Vec<Goal>)> {
                ids.iter().map(|i| (*i, scene.expand(&view[*i].player, known), scene.in_sight(&view[*i].player))).collect()
            };
            let results: Vec<_> = if ids.len() <= part {
                vec![work(&ids)]
            } else {
                std::thread::scope(|s| {
                    let jobs: Vec<_> = ids.chunks(part).map(|c| s.spawn(|| work(c))).collect();
                    jobs.into_iter().map(|j| j.join().unwrap()).collect()
                })
            };
            let start = nodes.len();
            for (i, tries, sight) in results.into_iter().flatten() {
                let mut add = |goal: Goal, by: Move| {
                    if found.iter().all(|f| f.0 != goal) {
                        found.push((goal, i, by));
                    }
                };
                for goal in sight {
                    add(goal, still);
                }
                for t in tries {
                    for (goal, ticks) in t.goals {
                        add(goal, Move { ticks, ..t.by });
                    }
                    if t.by.to[0] != i32::MAX && seen.insert(pack(&t.player)) {
                        nodes.push(Node { player: t.player, from: i, by: t.by });
                    }
                }
            }
            layer = start..nodes.len();
        }
        let path = |mut id: usize, last: Move| {
            let mut p = vec![last];
            while id != 0 {
                p.push(nodes[id].by);
                id = nodes[id].from;
            }
            p.reverse();
            p
        };
        (found.into_iter().map(|(g, id, by)| (g, path(id, by))).collect(), seen)
    }

    /// Espera ate nada se mexer por 120 tiques e guarda cada momento em que os
    /// moveis pararam: porta aberta, elevador embaixo, tudo de volta.
    fn stops(&mut self, out: &mut Vec<Walker>) {
        let shape = |g: &Game| g.movers.list.iter().map(|m| (m.center, m.half)).collect::<Vec<_>>();
        let (mut quiet, mut moved) = (0, true);
        for _ in 0..800 {
            let before = shape(&self.game);
            self.step(PlayerInput::default(), 0.0);
            quiet = if before == shape(&self.game) { quiet + 1 } else { 0 };
            moved |= quiet == 0;
            if self.exit.is_some() {
                break;
            }
            if quiet == 5 && moved && out.len() < 6 {
                moved = false;
                out.push(self.clone());
            }
            if quiet > 120 {
                return;
            }
        }
        out.push(self.clone());
    }

    /// Vai ate a meta e devolve os momentos que vale explorar.
    fn attempt(&self, goal: Goal, path: &[Move]) -> Vec<Walker> {
        let mut w = self.clone();
        w.log.push(format!("{goal:?} em {} passos a partir de {:?}", path.len(), w.game.player.pos));
        if w.walk(path) {
            return vec![w];
        }
        match goal {
            Goal::Carrier(i) => {
                w.game.objects[i].wound = 100_000;
                for t in 0..600 {
                    if t >= 80 && w.game.objects[i].energy <= 0 || w.exit.is_some() {
                        break;
                    }
                    w.step(PlayerInput::default(), 0.0);
                }
                vec![w]
            }
            Goal::Mover(_) | Goal::Ride(_) | Goal::Shoot(_) | Goal::Zone(_) => {
                if let Goal::Shoot(v) = goal {
                    w.game.movers.shot(v);
                }
                let mut out = Vec::new();
                // Um elevador foi chamado: ha 1,6 s para correr ate ele. O
                // gatilho acende alguns tiques depois do toque.
                for _ in 0..14 {
                    w.step(PlayerInput::default(), 0.0);
                    if w.exit.is_some() {
                        return vec![w];
                    }
                    let ms = &w.game.movers;
                    let link = |m: &mortyr_engine::Mover| ms.triggers.get(m.link().max(0) as usize).is_some_and(|t| m.link() >= 0 && t.waits && t.active);
                    if ms.list.iter().any(|m| (24..32).contains(&m.state) && link(m)) {
                        out.push(w.clone());
                        break;
                    }
                }
                w.stops(&mut out);
                out
            }
            _ => {
                w.step(PlayerInput::default(), 0.0);
                vec![w]
            }
        }
    }

    /// Explora ate achar a saida ou acabar o tempo.
    pub fn explore(mut self, time: Duration, limit: usize, threads: usize) -> Report {
        let clock = Instant::now();
        let verbose = std::env::var_os("VERBOSO").is_some();
        for _ in 0..4 {
            self.step(PlayerInput::default(), 0.0);
        }
        // Lugares ja alcancados em cada estado do mapa.
        let mut reached: HashMap<Vec<i32>, Cells> = HashMap::new();
        let mut everywhere = Cells::default();
        // Com outras chaves na mao, a mesma meta vale de novo.
        let mut used: HashMap<(Goal, i32), i32> = HashMap::new();
        // Buscas ja feitas a partir de cada canto com as mesmas chaves.
        let mut visits: HashMap<(i32, [i32; 3]), i32> = HashMap::new();
        let mut last = self.clone();
        let mut open = vec![Branch { progress: self.progress(), robot: self, worn: 0, age: 0, opened: 0, by: None }];
        let mut memory = Memory::default();
        let (mut floods, mut age) = (0, 0);
        while clock.elapsed() < time && !open.is_empty() {
            // Meta pouco usada e mais chaves primeiro; as vezes o mais antigo.
            let corner = |b: &Branch| (b.progress, b.robot.game.player.pos.map(|c| c.div_euclid(192)));
            // Com a chave na mao, volta pelo caminho conhecido ate a fechadura.
            let mut ways: HashMap<Vec<u32>, HashMap<Option<Goal>, i32>> = HashMap::new();
            for b in &open {
                let locks = b.robot.openable();
                if !locks.is_empty() && !ways.contains_key(&locks) {
                    let way = memory.ways(&locks);
                    ways.insert(locks, way);
                }
            }
            let near = |b: &Branch| ways.get(&b.robot.openable()).and_then(|w| w.get(&b.by)).map_or(0, |far| 28 - 4 * far);
            let score = |b: &Branch| b.worn - near(b) - 40 * b.progress - b.opened + 3 * visits.get(&corner(b)).copied().unwrap_or(0);
            let next = if floods % 5 == 4 {
                (0..open.len()).min_by_key(|i| open[*i].age)
            } else {
                (0..open.len()).min_by_key(|i| (score(&open[*i]), Reverse(open[*i].age)))
            };
            let b = open.swap_remove(next.unwrap());
            let sig = signature(&b.robot.game);
            if reached.get(&sig).is_some_and(|c| c.contains(&pack(&b.robot.game.player))) {
                continue;
            }
            *visits.entry(corner(&b)).or_insert(0) += 1;
            let begin = Instant::now();
            let (goals, cells) = b.robot.flood(limit, threads);
            floods += 1;
            let fresh = cells.iter().filter(|c| !everywhere.contains(c)).count();
            everywhere.extend(&cells);
            let opened = (fresh as f32 / 100.0).max(1.0).log2() as i32;
            if verbose {
                println!(
                    "{floods}: em {:?} {} lugares, {fresh} novos, {} metas, chaves {}, fila {}, {:.1?} apos {}",
                    b.robot.game.player.pos,
                    cells.len(),
                    goals.len(),
                    b.progress,
                    open.len(),
                    begin.elapsed(),
                    b.robot.log.iter().rev().find(|l| l.contains(" passos ")).map_or("inicio", |l| l)
                );
            }
            reached.entry(sig).or_default().extend(cells);
            let before = b.robot.lifts_here();
            for (goal, _) in &goals {
                memory.0.entry(*goal).or_default().insert(b.by);
            }
            for (goal, path) in goals {
                let worn = *used.entry((goal, b.progress)).and_modify(|n| *n += 1).or_insert(0);
                let photos = b.robot.attempt(goal, &path);
                let floor = photos.first().map_or(0, |w| w.game.player.pos[2]);
                for (n, robot) in photos.into_iter().enumerate() {
                    if robot.exit.is_some() {
                        return Report { robot, done: true, floods, places: everywhere.len() };
                    }
                    let here = pack(&robot.game.player);
                    if robot.game.dead > 0 || reached.get(&signature(&robot.game)).is_some_and(|c| c.contains(&here)) {
                        continue;
                    }
                    age += 1;
                    let far = i32::from(!everywhere.contains(&here)) * 2;
                    // Elevador que chegou, ou que levou o robo a outro andar.
                    let rode = (robot.game.player.pos[2] - floor).abs() > 64;
                    let lift = i32::from(rode || robot.lifts_here().iter().any(|v| !before.contains(v))) * 8;
                    if verbose && std::env::var_os("FILHOS").is_some() {
                        println!("      {goal:?} foto {n}: {:?} gasto {worn} longe {far} elevador {lift}", robot.game.player.pos);
                    }
                    open.push(Branch { progress: robot.progress(), worn: worn - far - lift + (n as i32).min(1), age, opened, by: Some(goal), robot });
                }
            }
            last = b.robot;
        }
        // Centro aproximado de cada lugar, para o relatorio do que ficou longe.
        last.places = everywhere.iter().map(|c| unpack(*c)).collect();
        Report { robot: last, done: false, floods, places: everywhere.len() }
    }
}
