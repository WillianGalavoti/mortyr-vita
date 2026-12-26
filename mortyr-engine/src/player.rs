//! Fisica do jogador, tique a tique, como no executavel (docs/05-jogador.md).
//!
//! Ordem de um tique (40 ms): move com a velocidade anterior (0x461090), le as
//! teclas e recalcula a velocidade (0x452520) e so entao colide (0x456ad0), que
//! corta a velocidade para o proximo tique. Unidades inteiras, velocidade em
//! quartos de unidade por tique, seno e cosseno em 1/4096.

use std::sync::Arc;
use crate::camera::Camera;
use mortyr_formats::mapa::Face;
use mortyr_formats::std_text::Material;
use mortyr_formats::{Level, TxMat, TxTab};
use std::f32::consts::TAU;

/// `max_speed_boh` do IC.STD (o exe tem 6 por padrao; o CD usa 8).
pub const DEFAULT_MAX_SPEED: i32 = 8;
/// Degrau que o jogador sobe andando (0x4586d0).
pub const STEP_HEIGHT: i32 = 20;
/// Contador de pulo/queda -> velocidade vertical, em unidades por tique (0x4c2318).
pub const FALL_SPEED: [i32; 27] =
    [-7, -7, -7, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 24, 24, 24];
/// Altura do olho por passo do balanco (0x4c2388).
pub const EYE_BOB: [i32; 16] = [52, 51, 50, 49, 48, 47, 46, 45, 44, 45, 46, 47, 48, 49, 50, 51];
/// Codigos especiais que bloqueiam (tabela 0x4c1840), a partir de 1000.
const SOLID_SPECIAL: [bool; 40] = {
    let mut t = [false; 40];
    let mut i = 1;
    while i <= 20 {
        t[i] = i != 11;
        i += 1;
    }
    t[25] = true;
    t[36] = true;
    t[37] = true;
    t[38] = true;
    t[39] = true;
    t
};
/// Caixa do ator 0 no ZINF: meia-largura, meia-altura e centro acima dos pes.
const HALF: [i32; 3] = [14, 14, 32];
const CENTER_Z: i32 = -32;
/// Contador com que uma queda comeca (velocidade 2).
const FALL_START: i32 = 12;

/// Teclas do tique.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerInput {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub crouch: bool,
    /// O jogo corre por padrao; a tecla faz andar.
    pub walk: bool,
    /// Mochila voadora ligada e tecla apertada.
    pub booster: bool,
}

#[derive(Clone)]
struct SolidFace {
    /// Voxel dono da face (indice no VOXA).
    voxel: u32,
    /// Indice da face no MAPA.
    index: u32,
    /// Vertices relativos ao primeiro.
    verts: [[i32; 3]; 4],
    origin: [i32; 3],
    /// Caixa da face no mundo (campos 0x22..0x2D).
    center: [i32; 3],
    half: [i32; 3],
    sa: i32,
    ca: i32,
    sb: i32,
    cb: i32,
    angle_b: i32,
    code: i32,
    /// Aceleracao do piso (`boh_krok_tarcie`).
    friction: i32,
    /// Indice em [`CollisionWorld::materials`].
    material: u16,
    /// Esteira rolante: velocidade nos dois eixos da face.
    belt: Option<[i32; 2]>,
    /// Vertices no plano da face (0x458510).
    polygon: [[i32; 2]; 4],
    /// Vidro quebrado: nada mais encosta nela.
    gone: bool,
}

#[derive(Clone)]
struct Liquid {
    center: [i32; 3],
    half: [i32; 3],
    kind: i32,
}

/// Voxel de primeiro nivel com os filhos fixos, ou um voxel movel sozinho.
#[derive(Clone)]
struct Solid {
    voxel: usize,
    mover: bool,
    center: [i32; 3],
    half: [i32; 3],
    faces: Arc<Vec<SolidFace>>,
}

/// Lado de uma casa da grade e folga em volta dela.
const CELL: i32 = 64;
const MARGIN: i32 = 32;

/// Faces `ids[start..end]` de um [`Solid`].
#[derive(Clone, Copy)]
struct Run {
    solid: u32,
    start: u32,
    end: u32,
}

/// Grade no plano xy: cada casa lista, na ordem do arquivo, as faces fixas a
/// ate `MARGIN` dela. Uma consulta olha so a casa do centro.
#[derive(Default)]
struct Grid {
    low: [i32; 2],
    size: [i32; 2],
    /// Trechos de `runs` de cada casa (uma entrada a mais no fim).
    cells: Vec<u32>,
    runs: Vec<Run>,
    movers: Vec<Run>,
    ids: Vec<u32>,
    /// Voxels de primeiro nivel em cada casa, como `cells` e `runs`.
    room_cells: Vec<u32>,
    rooms: Vec<u32>,
}

impl Grid {
    fn build(voxels: &[Solid]) -> Grid {
        let mut g = Grid::default();
        for (i, v) in voxels.iter().enumerate().filter(|(_, v)| v.mover) {
            let start = g.ids.len() as u32;
            g.ids.extend(0..v.faces.len() as u32);
            g.movers.push(Run { solid: i as u32, start, end: g.ids.len() as u32 });
        }
        let boxes = || voxels.iter().filter(|v| !v.mover).flat_map(|v| v.faces.iter().map(|f| (f.center, f.half)).chain([(v.center, v.half)]));
        for k in 0..2 {
            g.low[k] = boxes().map(|(c, h)| c[k] - h[k] - MARGIN).min().unwrap_or(0);
            let high = boxes().map(|(c, h)| c[k] + h[k] + MARGIN).max().unwrap_or(0);
            g.size[k] = (high - g.low[k]) / CELL + 1;
        }
        let mut cells: Vec<Vec<(u32, u32)>> = vec![Vec::new(); (g.size[0] * g.size[1]) as usize];
        for (i, v) in voxels.iter().enumerate().filter(|(_, v)| !v.mover) {
            for (n, f) in v.faces.iter().enumerate() {
                let span = |k: usize| {
                    let at = |p: i32| (p - g.low[k]).div_euclid(CELL);
                    at(f.center[k] - f.half[k] - MARGIN)..=at(f.center[k] + f.half[k] + MARGIN)
                };
                for y in span(1) {
                    for x in span(0) {
                        cells[(y * g.size[0] + x) as usize].push((i as u32, n as u32));
                    }
                }
            }
        }
        let mut rooms: Vec<Vec<u32>> = vec![Vec::new(); cells.len()];
        for (i, v) in voxels.iter().enumerate().filter(|(_, v)| !v.mover) {
            let span = |k: usize| {
                let at = |p: i32| (p - g.low[k]).div_euclid(CELL);
                at(v.center[k] - v.half[k])..=at(v.center[k] + v.half[k])
            };
            for y in span(1) {
                for x in span(0) {
                    rooms[(y * g.size[0] + x) as usize].push(i as u32);
                }
            }
        }
        g.room_cells.push(0);
        for r in rooms {
            g.rooms.extend(r);
            g.room_cells.push(g.rooms.len() as u32);
        }
        g.cells.push(0);
        for c in cells {
            for part in c.chunk_by(|a, b| a.0 == b.0) {
                let start = g.ids.len() as u32;
                g.ids.extend(part.iter().map(|f| f.1));
                g.runs.push(Run { solid: part[0].0, start, end: g.ids.len() as u32 });
            }
            g.cells.push(g.runs.len() as u32);
        }
        g
    }

    /// Numero da casa de `p`.
    fn index(&self, p: [i32; 3]) -> Option<usize> {
        let [x, y] = [0, 1].map(|k| (p[k] - self.low[k]).div_euclid(CELL));
        if x < 0 || y < 0 || x >= self.size[0] || y >= self.size[1] {
            return None;
        }
        Some((y * self.size[0] + x) as usize)
    }

    /// Trechos da casa de `p`.
    fn at(&self, p: [i32; 3]) -> &[Run] {
        self.index(p).map_or(&[], |i| &self.runs[self.cells[i] as usize..self.cells[i + 1] as usize])
    }

    fn rooms_at(&self, p: [i32; 3]) -> &[u32] {
        self.index(p).map_or(&[], |i| &self.rooms[self.room_cells[i] as usize..self.room_cells[i + 1] as usize])
    }
}

/// Geometria de colisao de um nivel. As faces sao partilhadas entre copias.
#[derive(Clone)]
pub struct CollisionWorld {
    voxels: Vec<Solid>,
    grid: Arc<Grid>,
    liquids: Vec<Liquid>,
    pub materials: Vec<Material>,
    pub max_speed: i32,
}

pub(crate) fn sin_cos(a: i32) -> (i32, i32) {
    let (s, c) = ((a & 1023) as f32 / 1024.0 * TAU).sin_cos();
    ((s * 4096.0).round() as i32, (c * 4096.0).round() as i32)
}

/// Divisao por 4096 com arredondamento para zero, como no exe.
pub(crate) fn fix(v: i32) -> i32 {
    v / 4096
}

/// Onde o jogador esta; muda o efeito das teclas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Medium {
    Ground,
    Jetpack,
    /// Subindo de um pulo: controla a direcao, sem freio.
    Rising,
    Water,
    /// Sem controle, so um freio leve.
    Falling,
}

/// Um passo de `v` na direcao de `to`.
fn toward(v: i32, to: i32) -> i32 {
    v + (to - v).signum()
}

/// Leva `v` em direcao a zero em passos de `a`.
fn slow(v: i32, a: i32) -> i32 {
    if v < -a {
        v + a
    } else if v > a {
        v - a
    } else {
        0
    }
}

impl CollisionWorld {
    pub fn build(level: &Level, txtab: &TxTab, txmat: &TxMat, max_speed: i32) -> CollisionWorld {
        let block = level.stage.texture_block;
        let mut materials = txmat.materials.clone();
        if materials.is_empty() {
            materials.push(Material::default());
        }
        let vx = &level.vox.voxels;
        let mut voxels = Vec::new();
        for (i, v) in vx.iter().enumerate().filter(|(_, v)| v.is_top_level()) {
            let mut fixed = Vec::new();
            let mut moving = Vec::new();
            for (k, c) in vx.iter().enumerate().take((i + 1 + v.children as usize).min(vx.len())).skip(i) {
                let first = c.first_face.max(0) as usize;
                let faces = level.map.faces.get(c.faces()).unwrap_or(&[]).iter().enumerate().filter_map(|(n, f)| {
                    let code = f.texture as i32;
                    if code >= 1000 && !SOLID_SPECIAL.get((code - 1000) as usize).copied().unwrap_or(false) {
                        return None;
                    }
                    let base = if code < 1000 {
                        Some(code)
                    } else {
                        txtab.special_or_default(block, code).map(|s| s.texture)
                    };
                    let decl = base.and_then(|b| Some((level.atlases.get((b / 4) as usize)?, b & 3)));
                    let material = txmat.index(decl.and_then(|(d, q)| d.materials[q as usize].as_deref()));
                    Some(SolidFace::new(f, c.center, k, first + n, base.map(|_| material), &materials))
                });
                if c.is_mover() {
                    moving.push(Solid { voxel: k, mover: true, center: c.center, half: c.half, faces: Arc::new(faces.collect()) });
                } else {
                    fixed.extend(faces);
                }
            }
            voxels.push(Solid { voxel: i, mover: false, center: v.center, half: v.half, faces: Arc::new(fixed) });
            voxels.extend(moving);
        }
        let liquids = vx
            .iter()
            .filter(|v| v.unknown[5] & 3 != 0)
            .map(|v| Liquid { center: v.center, half: v.half, kind: v.unknown[5] & 3 })
            .collect();
        let grid = Arc::new(Grid::build(&voxels));
        CollisionWorld { voxels, grid, liquids, materials, max_speed }
    }

    /// Faces que podem tocar a caixa, na ordem do arquivo. Caixas de ate
    /// `MARGIN` de meia medida; as maiores usam [`Self::near_all`].
    fn near(&self, p: [i32; 3], half: [i32; 3]) -> impl Iterator<Item = &SolidFace> {
        debug_assert!(half[0] <= MARGIN && half[1] <= MARGIN);
        let (mut fixed, mut moving) = (self.grid.at(p), self.grid.movers.as_slice());
        std::iter::from_fn(move || {
            let first = |r: &[Run]| r.first().map_or(u32::MAX, |r| r.solid);
            let from = if first(fixed) < first(moving) { &mut fixed } else { &mut moving };
            let (run, rest) = from.split_first()?;
            *from = rest;
            Some(*run)
        })
        .map(|r| (&self.voxels[r.solid as usize], r))
        // As faces de uma porta podem sair da caixa dela; sao poucas, testa todas.
        .filter(move |(v, _)| v.mover || (0..3).all(|k| (v.center[k] - p[k]).abs() < v.half[k] + half[k] + 20))
        .flat_map(|(v, r)| self.grid.ids[r.start as usize..r.end as usize].iter().map(|i| &v.faces[*i as usize]))
        .filter(move |f| !f.gone && (0..3).all(|k| (f.center[k] - p[k]).abs() < f.half[k] + half[k]))
    }

    /// O mesmo sem a grade, para caixas de qualquer tamanho.
    fn near_all(&self, p: [i32; 3], half: [i32; 3]) -> impl Iterator<Item = &SolidFace> {
        self.voxels
            .iter()
            .filter(move |v| v.mover || (0..3).all(|k| (v.center[k] - p[k]).abs() < v.half[k] + half[k] + 20))
            .flat_map(|v| v.faces.iter())
            .filter(move |f| !f.gone && (0..3).all(|k| (f.center[k] - p[k]).abs() < f.half[k] + half[k]))
    }

    /// O ponto esta em algum voxel do nivel?
    pub fn contains(&self, p: [i32; 3]) -> bool {
        self.grid.rooms_at(p).iter().any(|i| {
            let v = &self.voxels[*i as usize];
            (0..3).all(|k| (v.center[k] - p[k]).abs() <= v.half[k])
        })
    }

    /// Atualiza as faces de um voxel movel depois de um passo.
    pub(crate) fn move_faces(&mut self, voxel: usize, center: [i32; 3], faces: &[Face], first: usize) {
        for s in self.voxels.iter_mut().filter(|s| s.mover && s.voxel == voxel) {
            for f in Arc::make_mut(&mut s.faces) {
                if let Some(src) = (f.index as usize).checked_sub(first).and_then(|i| faces.get(i)) {
                    f.place(src, center);
                }
            }
        }
    }

    /// Altura mergulhada (0 a 32; 32 = corpo todo) e tipo do liquido (0x49c690).
    pub(crate) fn depth(&self, p: [i32; 3]) -> (i32, i32) {
        let (mut sum, mut kind) = (0, 0);
        for l in &self.liquids {
            if (0..2).all(|k| (l.center[k] - p[k]).abs() <= l.half[k]) {
                kind = l.kind;
                let low = (l.center[2] + l.half[2]).min(p[2]);
                let high = (l.center[2] - l.half[2]).max(p[2] - 64);
                sum += (low - high).max(0);
            }
        }
        (sum / 2, kind)
    }
}

impl SolidFace {
    fn new(f: &Face, voxel_center: [i32; 3], voxel: usize, index: usize, material: Option<usize>, table: &[Material]) -> SolidFace {
        let friction = material.map_or(2, |m| table[m].friction);
        let material = material.unwrap_or(0) as u16;
        let (sa, ca) = sin_cos(f.angle_a as i32);
        let (sb, cb) = sin_cos(f.angle_b as i32);
        let code = f.texture as i32;
        let mut s = SolidFace {
            voxel: voxel as u32,
            index: index as u32,
            verts: [[0; 3]; 4],
            origin: [0; 3],
            center: [0; 3],
            half: [0; 3],
            sa,
            ca,
            sb,
            cb,
            angle_b: f.angle_b as i32 & 1023,
            code,
            friction,
            material,
            belt: match code {
                1008 => Some([-8, 0]),
                1016 => Some([8, 0]),
                1017 => Some([0, -8]),
                1018 => Some([0, 8]),
                _ => None,
            },
            polygon: [[0; 2]; 4],
            gone: false,
        };
        s.place(f, voxel_center);
        s
    }

    /// Posicao da face a partir do registro do MAPA e do centro do voxel.
    fn place(&mut self, f: &Face, voxel_center: [i32; 3]) {
        let v0 = f.verts[0].map(i32::from);
        self.verts = f.verts.map(|p| std::array::from_fn(|k| p[k] as i32 - v0[k]));
        self.origin = std::array::from_fn(|k| v0[k] + voxel_center[k]);
        self.center = std::array::from_fn(|k| f.unknown[k] as i32);
        self.half = std::array::from_fn(|k| f.unknown[k + 3] as i32);
        self.polygon = self.verts.map(|v| {
            let [u, w, _] = self.local(v);
            [u, w]
        });
    }

    /// Mundo -> face: (ao longo, ao longo do declive, normal).
    fn local(&self, d: [i32; 3]) -> [i32; 3] {
        let [x, y, z] = d;
        [
            fix(x * self.ca - y * self.sa),
            fix(z * self.cb + y * fix(self.sb * self.ca) + x * fix(self.sb * self.sa)),
            fix(y * fix(self.cb * self.ca) + x * fix(self.cb * self.sa) - z * self.sb),
        ]
    }

    /// Distancia da caixa ao poligono pela normal (0x4586d0 + 0x49eab0);
    /// `None` se nao ha contato.
    fn gap(&self, p: [i32; 3], half: [i32; 3]) -> Option<i32> {
        let d: [i32; 3] = std::array::from_fn(|k| p[k] - self.origin[k]);
        if self.local(d)[2] < -2 {
            return None;
        }
        // Contra rampas a caixa e mais estreita; contra paredes a base sobe 20,
        // e e isso que deixa subir degraus.
        let w = half[0] - fix(((half[0] >> 1) * self.sb).abs());
        let low = d[2] + half[2] - fix(half[2].min(STEP_HEIGHT) * self.cb);
        let high = d[2] - half[2];
        let ring = [[w, w], [-w, w], [-w, -w], [w, -w]];
        let corners: [[i32; 3]; 8] =
            std::array::from_fn(|i| self.local([d[0] + ring[i & 3][0], d[1] + ring[i & 3][1], if i < 4 { low } else { high }]));
        let poly = &self.polygon;
        let mut best = 15;
        for c in corners {
            if c[2] <= best && inside(poly, [c[0], c[1]]) {
                best = c[2];
            }
        }
        const EDGES: [(usize, usize); 12] =
            [(0, 1), (1, 2), (2, 3), (3, 0), (0, 4), (1, 5), (2, 6), (3, 7), (4, 5), (5, 6), (6, 7), (7, 4)];
        for (a, b) in EDGES {
            let (a, b) = (corners[a], corners[b]);
            if a[2] >= best && b[2] >= best {
                continue;
            }
            for k in 0..4 {
                if let Some(n) = crossing(a, b, poly[k], poly[(k + 1) & 3]) {
                    best = best.min(n);
                }
            }
        }
        (best < 15).then_some(best)
    }

    /// Sonda de piso: caixa de 8 unidades (0x458bc0 + 0x49eb40). Devolve quanto
    /// o piso esta acima (+) ou abaixo (-) dos pes.
    fn probe(&self, p: [i32; 3]) -> Option<i32> {
        let d: [i32; 3] = std::array::from_fn(|k| p[k] - self.origin[k]);
        if self.local(d)[2] < 0 {
            return None;
        }
        let poly = &self.polygon;
        let mut best = 21;
        for i in 0..8 {
            let s = [[8, 8], [-8, 8], [-8, -8], [8, -8]][i & 3];
            let c = self.local([d[0] + s[0], d[1] + s[1], d[2] + if i < 4 { HALF[2] } else { -HALF[2] }]);
            if c[2] < best && inside(poly, [c[0], c[1]]) {
                best = c[2];
            }
        }
        (best.abs() < 21).then_some(-best)
    }

    fn is_floor(&self) -> bool {
        (0x81..=0x100).contains(&self.angle_b)
    }
}

/// Ponto dentro do quadrilatero, com a orientacao do arquivo (0x49ebb0).
fn inside(q: &[[i32; 2]; 4], p: [i32; 2]) -> bool {
    (0..4).all(|k| {
        let (a, b) = (q[k], q[(k + 1) & 3]);
        (b[1] - a[1]) * (p[0] - a[0]) - (b[0] - a[0]) * (p[1] - a[1]) >= 0
    })
}

/// Normal da aresta `a-b` da caixa onde ela cruza o lado `c-d` (0x49e840).
fn crossing(a: [i32; 3], b: [i32; 3], c: [i32; 2], d: [i32; 2]) -> Option<i32> {
    let r = [(b[0] - a[0]) as f32, (b[1] - a[1]) as f32];
    let s = [(d[0] - c[0]) as f32, (d[1] - c[1]) as f32];
    let den = r[0] * s[1] - r[1] * s[0];
    if den == 0.0 {
        return None;
    }
    let o = [(c[0] - a[0]) as f32, (c[1] - a[1]) as f32];
    let t = (o[0] * s[1] - o[1] * s[0]) / den;
    let u = (o[0] * r[1] - o[1] * r[0]) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| (a[2] as f32 + t * (b[2] - a[2]) as f32) as i32)
}

pub(crate) const FLOOR: u8 = 1;
pub(crate) const CEILING: u8 = 2;

/// Especiais que nao barram a vista (zeros da tabela em 0x4bb638).
fn see_through(code: i32) -> bool {
    matches!(code, 1002 | 1011 | 1021..=1024 | 1026..=1035 | 1038)
}

/// Especiais que o tiro atravessa (0x4556b0): a tabela 0x4c27e0 mais o ceu, 1019 e vidro quebrado.
fn shoot_through(code: i32) -> bool {
    matches!(code, 1000 | 1011 | 1012 | 1019 | 1021..=1024 | 1026..=1035 | 1037)
}

/// Onde um raio bateu no mapa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub pos: [f32; 3],
    pub dist: f32,
    pub normal: [f32; 3],
    pub code: i32,
    /// Indice em [`CollisionWorld::materials`].
    pub material: u16,
    /// Face no MAPA e voxel dono.
    pub face: u32,
    pub voxel: u32,
}

/// Resultado do corte da velocidade contra as faces.
#[derive(Debug, Clone, Default)]
pub struct Contact {
    /// 1 chao, 2 teto.
    pub bits: u8,
    /// Limites por eixo no ultimo tique (+0x26): pares (negativo, positivo).
    pub blocked: [[bool; 2]; 3],
    /// Voxels que cortaram a velocidade neste tique (portas abrem pelo toque).
    pub touched: Vec<u32>,
}

impl Contact {
    /// Garante a velocidade minima `min` ao longo da normal da face (0x459120).
    /// `true` se cortou.
    fn clip(&mut self, vel: &mut [i32; 3], f: &SolidFace, min: i32) -> bool {
        let [u, w, n] = f.local(*vel);
        if n >= min {
            return false;
        }
        match f.angle_b {
            0x28..=0x1FF => self.bits |= FLOOR,
            0x200..=0x3D0 => self.bits |= CEILING,
            _ => {}
        }
        let new = [
            fix(f.ca * u + fix(f.cb * f.sa) * min + fix(f.sb * f.sa) * w),
            fix(fix(f.cb * f.ca) * min + fix(f.sb * f.ca) * w - f.sa * u),
            fix(f.cb * w - min * f.sb),
        ];
        for k in 0..3 {
            if new[k] == vel[k] {
                continue;
            }
            // Duas faces empurrando em sentidos opostos travam o eixo.
            let up = new[k] > vel[k];
            vel[k] = if self.blocked[k][up as usize] { 0 } else { new[k] };
            self.blocked[k][!up as usize] = true;
        }
        true
    }
}

impl CollisionWorld {
    /// Corta `vel` contra as faces que a caixa toca (0x459460) e marca os contatos.
    pub(crate) fn clip_box(&self, center: [i32; 3], half: [i32; 3], vel: &mut [i32; 3], c: &mut Contact) {
        c.blocked = [[false; 2]; 3];
        c.touched.clear();
        let small = half[0] <= MARGIN && half[1] <= MARGIN;
        let faces = small.then(|| self.near(center, half)).into_iter().flatten();
        for f in faces.chain((!small).then(|| self.near_all(center, half)).into_iter().flatten()) {
            let Some(gap) = f.gap(center, half) else { continue };
            if let Some([u, w]) = f.belt {
                vel[2] -= 2;
                vel[0] += fix(fix(f.sb * f.sa) * w + f.ca * u);
                vel[1] += fix(fix(f.sb * f.ca) * w - f.sa * u);
            }
            // Pode avancar so ate 1 unidade da face; enterrado, e empurrado a 6 por tique.
            let g = gap - 1;
            if g < 14 && c.clip(vel, f, if g < -5 { 24 } else { -4 * g }) && !c.touched.contains(&f.voxel) {
                c.touched.push(f.voxel);
            }
        }
        // Espremido entre piso e teto: freia.
        if c.blocked[2] == [true; 2] {
            for k in 0..2 {
                let b = c.blocked[k];
                if (vel[k] > 0 && b[1]) || (vel[k] < 0 && b[0]) {
                    vel[k] /= 4;
                }
            }
        }
    }

    /// O vidro quebrou: a face passa a deixar tudo passar.
    pub fn break_face(&mut self, voxel: u32, face: u32, code: i32) {
        for v in self.voxels.iter_mut() {
            if !v.faces.iter().any(|f| f.index == face && f.voxel == voxel) {
                continue;
            }
            for f in Arc::make_mut(&mut v.faces).iter_mut().filter(|f| f.index == face && f.voxel == voxel) {
                f.code = code;
                f.gone = code >= 1000 && !SOLID_SPECIAL[(code - 1000).clamp(0, 39) as usize];
            }
        }
    }

    /// Quebra todos os vidros (testes de percurso).
    pub fn break_all_glass(&mut self) {
        let materials = &self.materials;
        let glass = |f: &SolidFace| {
            matches!(f.code, 1002 | 1025)
                || f.code < 1001 && materials.get(f.material as usize).is_some_and(|m| m.fragile)
        };
        for v in self.voxels.iter_mut() {
            for f in Arc::make_mut(&mut v.faces).iter_mut().filter(|f| glass(f)) {
                f.gone = true;
            }
        }
    }

    /// Primeira face entre `from` e `from + dir * dist` (`dir` unitario).
    /// `sight` usa a tabela da vista em vez da do tiro.
    pub fn ray(&self, from: [f32; 3], dir: [f32; 3], dist: f32, sight: bool) -> Option<RayHit> {
        let mut best: Option<RayHit> = None;
        let mut limit = dist;
        for v in &self.voxels {
            // As faces de uma porta podem sair da caixa dela.
            if !v.mover && !slab(from, dir, limit, v.center, v.half) {
                continue;
            }
            for f in v.faces.iter() {
                let open = if sight { see_through(f.code) } else { shoot_through(f.code) };
                if f.gone || open || !slab(from, dir, limit, f.center, f.half) {
                    continue;
                }
                let k = |a: i32| a as f32 / 4096.0;
                let normal = [k(f.cb) * k(f.sa), k(f.cb) * k(f.ca), -k(f.sb)];
                let down = (0..3).map(|i| dir[i] * normal[i]).sum::<f32>();
                if down >= -1e-5 {
                    continue;
                }
                let t = (0..3).map(|i| (f.origin[i] as f32 - from[i]) * normal[i]).sum::<f32>() / down;
                if !(0.0..limit).contains(&t) {
                    continue;
                }
                let pos: [f32; 3] = std::array::from_fn(|i| from[i] + dir[i] * t);
                let d: [f32; 3] = std::array::from_fn(|i| pos[i] - f.origin[i] as f32);
                let u = d[0] * k(f.ca) - d[1] * k(f.sa);
                let w = d[2] * k(f.cb) + (d[1] * k(f.ca) + d[0] * k(f.sa)) * k(f.sb);
                if inside(&f.polygon, [u.round() as i32, w.round() as i32]) {
                    limit = t;
                    best = Some(RayHit { pos, dist: t, normal, code: f.code, material: f.material, face: f.index, voxel: f.voxel });
                }
            }
        }
        best
    }
}

/// O segmento passa pela caixa? (folga de 1 unidade)
fn slab(from: [f32; 3], dir: [f32; 3], dist: f32, center: [i32; 3], half: [i32; 3]) -> bool {
    let (mut a, mut b) = (0.0f32, dist);
    for k in 0..3 {
        let d = center[k] as f32 - from[k];
        let h = half[k] as f32 + 1.0;
        if dir[k].abs() < 1e-6 {
            if d.abs() > h {
                return false;
            }
            continue;
        }
        let (x, y) = ((d - h) / dir[k], (d + h) / dir[k]);
        a = a.max(x.min(y));
        b = b.min(x.max(y));
    }
    a <= b
}

#[derive(Debug, Clone)]
pub struct Player {
    /// Pes do jogador.
    pub pos: [i32; 3],
    /// Velocidade em quartos de unidade por tique.
    pub vel: [i32; 3],
    /// Velocidade pedida pelas teclas: frente e direita (0x56d860, 0x56d834).
    pub ahead: i32,
    pub side: i32,
    /// -1 no chao; senao indice em [`FALL_SPEED`] (0x754e98).
    pub air: i32,
    /// 0 em pe, 8 agachado, 9..15 levantando (0x788f30).
    pub crouch: i32,
    /// 0..32 (0x7846a8) e tipo do liquido: 1 agua, 2 acido, 3 lava.
    pub depth: i32,
    pub liquid: i32,
    /// Dano da ultima queda; o jogo tira da energia.
    pub fall_damage: i32,
    /// Deslocamento extra do proximo tique, dado por elevadores (+0x38).
    pub push: [i32; 3],
    pub contact: Contact,
    fall_ticks: i32,
    friction: i32,
    /// Material do piso, para o som dos passos.
    pub floor_material: u16,
    slope: [i32; 16],
    slope_at: usize,
    bob: usize,
    ticks: u32,
    last_eye: [f32; 3],
    eye: [f32; 3],
}

impl Player {
    pub fn new(pos: [i32; 3]) -> Player {
        let mut p = Player {
            pos,
            vel: [0; 3],
            ahead: 0,
            side: 0,
            air: -1,
            crouch: 0,
            depth: 0,
            liquid: 0,
            fall_damage: 0,
            push: [0; 3],
            contact: Contact { bits: FLOOR, ..Default::default() },
            fall_ticks: 0,
            friction: 2,
            floor_material: 0,
            slope: [0; 16],
            slope_at: 0,
            bob: 0,
            ticks: 0,
            last_eye: [0.0; 3],
            eye: [0.0; 3],
        };
        p.eye = p.eye_now();
        p.last_eye = p.eye;
        p
    }

    /// Fator de altura pelo agachamento, em 1/32.
    pub fn height_scale(&self) -> i32 {
        if self.crouch < 9 { (16 - self.crouch) * 2 } else { self.crouch * 2 }
    }

    /// Centro e metade da caixa do corpo.
    pub fn body(&self) -> ([i32; 3], [i32; 3]) {
        let s = self.height_scale();
        ([self.pos[0], self.pos[1], self.pos[2] + (CENTER_Z * s >> 5)], HALF.map(|h| h * s >> 5))
    }

    /// Balanco do olho neste tique, em unidades acima dos pes.
    pub fn bob(&self) -> i32 {
        EYE_BOB[self.bob]
    }

    fn eye_now(&self) -> [f32; 3] {
        let h = EYE_BOB[self.bob] * self.height_scale() / 32;
        [self.pos[0] as f32, self.pos[1] as f32, (self.pos[2] - h) as f32]
    }

    /// Olho entre o tique anterior e o atual (`t` de 0 a 1).
    pub fn eye(&self, t: f32) -> [f32; 3] {
        std::array::from_fn(|k| self.last_eye[k] + (self.eye[k] - self.last_eye[k]) * t)
    }

    pub fn on_ground(&self) -> bool {
        self.air < 0
    }

    /// Avanca um tique de 40 ms olhando na direcao da camera.
    pub fn tick(&mut self, world: &CollisionWorld, input: PlayerInput, look: &Camera) {
        self.advance(world.max_speed, input, look);
        self.settle(world, look);
    }

    /// Primeira metade do tique: anda e escolhe a nova velocidade.
    pub fn advance(&mut self, max_speed: i32, input: PlayerInput, look: &Camera) {
        self.last_eye = self.eye;
        for k in 0..3 {
            // Preso dos dois lados, o elevador nao empurra (0x461090).
            let push = if self.contact.blocked[k] == [true; 2] { 0 } else { self.push[k] };
            self.pos[k] += self.vel[k] / 4 + push;
        }
        self.push = [0; 3];
        self.control(max_speed, input);
        self.set_velocity(look);
    }

    /// Segunda metade: corta a velocidade contra o mapa e mede piso e liquido.
    pub fn settle(&mut self, world: &CollisionWorld, look: &Camera) {
        self.collide(world);
        self.probe_floor(world, look.game_angle() as i32);
        (self.depth, self.liquid) = world.depth(self.pos);
        self.ticks = self.ticks.wrapping_add(1);
        self.eye = self.eye_now();
    }

    /// Velocidade maxima, em quartos de unidade por tique (0x453133).
    fn max_speed(&self, base: i32, walk: bool) -> i32 {
        let s = base
            * match (walk, self.crouch != 0) {
                (false, false) => 40,
                (false, true) | (true, false) => 30,
                (true, true) => 20,
            }
            / 10;
        if self.depth > 0x15 { s * 30 / 40 } else { s }
    }

    /// Teclas -> velocidade pedida e `air`. O meio diz quanto cada tique acelera e freia.
    fn control(&mut self, base_speed: i32, i: PlayerInput) {
        let landing = self.read_contacts();
        if !i.crouch && self.crouch != 0 {
            // Levantar: desfaz o que agachou, ou termina o ciclo de 8 a 15.
            self.crouch = if self.crouch < 8 { self.crouch - 1 } else { (self.crouch + 1) % 16 };
        }
        let medium = self.medium(i.booster);
        let limit = self.max_speed(base_speed, i.walk);
        let (step, brake, top) = match medium {
            Medium::Ground => (self.friction, self.friction, limit),
            Medium::Jetpack => (1, 1, 0x18),
            Medium::Rising => (4, 0, limit),
            Medium::Water => (2, 1, limit),
            Medium::Falling => (0, i32::from(self.ticks % 4 == 0), limit),
        };
        let ahead = if i.forward { 1 } else { -i32::from(i.back) };
        let side = i32::from(i.right) - i32::from(i.left);
        for (v, key) in [(&mut self.ahead, ahead), (&mut self.side, side)] {
            if v.abs() > limit {
                *v -= 4 * v.signum();
            }
            if key == 0 || medium == Medium::Falling {
                *v = slow(*v, brake);
            } else if key * *v < top {
                *v += key * step;
            }
        }
        self.next_air(medium, i, landing);
    }

    /// Consome os contatos do tique anterior; `true` = tocou o chao no ar.
    fn read_contacts(&mut self) -> bool {
        let bits = std::mem::take(&mut self.contact.bits);
        let mut landing = false;
        match (bits & FLOOR != 0, self.air >= 0) {
            (true, true) if self.air == self.soft_fall() => self.air = -1,
            (true, true) => landing = true,
            (false, false) => (self.air, self.fall_ticks) = (FALL_START, 0),
            _ => {}
        }
        if bits & CEILING != 0 {
            if self.air < 0 {
                self.crouch = toward(self.crouch, 8);
            } else {
                self.air = self.air.max(11);
            }
        }
        landing
    }

    fn medium(&self, booster: bool) -> Medium {
        match self.air {
            ..=-1 => Medium::Ground,
            _ if booster && self.depth <= 9 => Medium::Jetpack,
            0..=7 => Medium::Rising,
            _ if self.depth >= 0x14 => Medium::Water,
            _ => Medium::Falling,
        }
    }

    /// Passo de [`FALL_SPEED`] em que a queda se estabiliza: menor dentro do liquido.
    fn last_fall(&self) -> i32 {
        23 - self.depth * 3 / 8
    }

    /// Passo em que o contato com o piso ja conta como estar no chao.
    fn soft_fall(&self) -> i32 {
        self.last_fall().min(FALL_START)
    }

    fn next_air(&mut self, medium: Medium, i: PlayerInput, landing: bool) {
        let soft = self.soft_fall();
        match medium {
            Medium::Ground if i.booster && self.depth <= 9 => self.air = 8,
            Medium::Ground if i.jump => self.air = if self.depth < 0x16 { 0 } else { 10 },
            Medium::Ground if i.crouch => self.crouch = toward(self.crouch, 8),
            Medium::Ground => {}
            // Mochila: tende a subir a 5 por tique (0x453480).
            Medium::Jetpack => (self.air, self.fall_ticks) = (toward(self.air, 6), 0),
            Medium::Water if i.jump && self.depth >= 0x16 => {
                let floor = if self.depth < 0x1C { 9 } else { 8 };
                self.air -= i32::from(self.air > floor);
            }
            Medium::Water if i.jump => {
                // Encostado na borda, sai da agua.
                let edge = self.contact.blocked.iter().flatten().any(|b| *b);
                self.air = if edge { 0 } else { toward(self.air, 10) };
            }
            Medium::Water if landing => {
                self.air = toward(self.air, soft);
                self.land();
            }
            Medium::Falling if landing && self.air < soft => self.air += 1,
            Medium::Falling if landing => {
                if self.air == 21 {
                    self.air = 18;
                }
                self.land();
                self.air -= 1;
            }
            Medium::Rising | Medium::Water => self.air = toward(self.air, self.last_fall()),
            Medium::Falling => {
                self.air = toward(self.air, self.last_fall());
                self.fall_ticks = if self.air > 21 { self.fall_ticks + 1 } else { 0 };
            }
        }
    }

    /// Dano: 6 por tique em velocidade maxima, depois dos 5 primeiros.
    fn land(&mut self) {
        if self.air > 21 && self.fall_ticks > 5 {
            self.fall_damage = (self.fall_ticks - 5) * 6;
        }
        self.fall_ticks = 0;
    }

    fn set_velocity(&mut self, look: &Camera) {
        let (s, c) = sin_cos(look.game_angle() as i32);
        let jump = if self.air >= 0 { FALL_SPEED[self.air.min(26) as usize] * 4 } else { 0 };
        if self.depth < 0x14 {
            self.vel[0] = fix(s * self.ahead + c * self.side);
            self.vel[1] = fix(c * self.ahead - s * self.side);
            self.vel[2] = if self.air >= 0 {
                jump
            } else {
                // No chao a velocidade para baixo segue o declive recente.
                match self.slope.iter().sum::<i32>().signum() {
                    1 => 2,
                    -1 => 0x20,
                    _ => 8,
                }
            };
        } else {
            let (sp, cp) = look.pitch.sin_cos();
            let flat = (self.ahead as f32 * cp) as i32;
            self.vel[0] = fix(s * flat + c * self.side);
            self.vel[1] = fix(c * flat - s * self.side);
            // Perto da superficie nao da para subir nadando.
            let limit = match self.depth {
                ..=0x15 => 0,
                0x16 | 0x17 => -4,
                0x18 | 0x19 => -12,
                _ => i32::MIN,
            };
            self.vel[2] = ((-sp * self.ahead as f32) as i32).max(limit) + jump;
        }
        if self.bob != 0 {
            self.bob = (self.bob + 1) & 15;
        } else if if self.air < 0 { self.ahead.abs() > 0x18 } else { self.air > 14 } {
            self.bob = 1;
        }
    }

    fn collide(&mut self, world: &CollisionWorld) {
        let (center, half) = self.body();
        world.clip_box(center, half, &mut self.vel, &mut self.contact);
        // Rede de seguranca do port (nao existe no jogo): numa cunha aguda as
        // correcoes se anulam e o corpo atravessaria a parede.
        let now = [self.pos[0], self.pos[1], self.pos[2] + CENTER_Z];
        let v = self.vel;
        let inside = |v: [i32; 3]| world.contains(std::array::from_fn(|k| now[k] + v[k] / 4));
        if inside(v) || !world.contains(now) {
            return;
        }
        // Tira so a parte que sai do mapa; zerar tudo prenderia o jogador onde
        // o ceu acaba sem piso (nivel 7, alem do muro da ferrovia).
        let tries = [[v[0], v[1], 0], [v[0], 0, v[2]], [0, v[1], v[2]], [v[0], 0, 0], [0, v[1], 0], [0, 0, v[2]]];
        self.vel = tries.into_iter().find(|t| inside(*t)).unwrap_or([0; 3]);
        // Caindo no vazio, o limite do mapa vale como piso.
        if v[2] > 0 && self.vel[2] == 0 {
            self.contact.bits |= FLOOR;
        }
    }

    /// Piso 16 unidades a frente (0x4570d0: segue "no chao" ao descer degraus)
    /// e declive sob o jogador (0x457250 e 0x455e60).
    fn probe_floor(&mut self, world: &CollisionWorld, angle: i32) {
        let z = self.pos[2] + CENTER_Z;
        if self.air < 0 {
            let (s, c) = sin_cos(angle);
            let p = [self.pos[0] + fix(s * 16), self.pos[1] + fix(c * 16), z];
            if world.near(p, HALF).any(|f| f.is_floor() && f.probe(p).is_some()) {
                self.contact.bits |= FLOOR;
            }
        }
        let (mut dx, mut dy) = (self.vel[0], self.vel[1]);
        for _ in 0..2 {
            if dx + dy > 20 {
                (dx, dy) = (dx / 2, dy / 2);
            }
        }
        let p = [self.pos[0] + dx, self.pos[1] + dy, z];
        let mut slope = -21;
        for f in world.near(p, HALF).filter(|f| f.is_floor()) {
            if let Some(v) = f.probe(p) {
                // O atrito vale para o ultimo piso encontrado.
                self.friction = if f.code >= 1000 && f.friction == 0 { 2 } else { f.friction };
                self.floor_material = f.material;
                slope = slope.max(v);
            }
        }
        self.slope[self.slope_at] = if slope.abs() > 20 { 0 } else { slope };
        self.slope_at = (self.slope_at + 1) & 15;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_finds_the_same_faces_in_the_same_order() {
        // Sem numeros ao acaso prontos: gerador congruente.
        let mut seed = 7u32;
        let mut roll = |low: i32, high: i32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            low + (seed >> 16) as i32 % (high - low)
        };
        let blank = Face { texture: 0, verts: [[0; 3]; 4], angle_a: 0, uv_offset: 0, uv_flags: 0, angle_b: 0, unknown: [0; 7] };
        let mut voxels = Vec::new();
        for i in 0..60 {
            let mover = i % 7 == 3;
            let center: [i32; 3] = std::array::from_fn(|_| roll(-400, 400));
            let half: [i32; 3] = std::array::from_fn(|_| roll(20, 300));
            let faces = (0..if mover { 3 } else { 30 })
                .map(|n| {
                    let mut f = SolidFace::new(&blank, center, i, n, None, &[]);
                    f.center = std::array::from_fn(|k| center[k] + roll(-half[k], half[k]));
                    f.half = std::array::from_fn(|_| roll(0, 90));
                    f.gone = roll(0, 9) == 0;
                    f
                })
                .collect();
            voxels.push(Solid { voxel: i, mover, center, half, faces: Arc::new(faces) });
        }
        let grid = Arc::new(Grid::build(&voxels));
        let w = CollisionWorld { voxels, grid, liquids: Vec::new(), materials: Vec::new(), max_speed: 8 };
        let mut found = 0;
        for _ in 0..3000 {
            let p = std::array::from_fn(|_| roll(-700, 700));
            let half = std::array::from_fn(|_| roll(1, MARGIN + 1));
            let ids = |f: &SolidFace| (f.voxel, f.index);
            let a: Vec<_> = w.near(p, half).map(ids).collect();
            assert_eq!(a, w.near_all(p, half).map(ids).collect::<Vec<_>>());
            found += a.len();
            let inside = |v: &Solid| !v.mover && (0..3).all(|k| (v.center[k] - p[k]).abs() <= v.half[k]);
            assert_eq!(w.contains(p), w.voxels.iter().any(inside));
        }
        assert!(found > 1000);
    }

    #[test]
    fn jump_reaches_49_units() {
        assert_eq!(FALL_SPEED.iter().filter(|v| **v < 0).sum::<i32>(), -49);
    }

    #[test]
    fn crossing_interpolates_the_normal() {
        assert_eq!(crossing([0, 0, 0], [10, 0, 20], [5, -5], [5, 5]), Some(10));
        assert_eq!(crossing([0, 0, 0], [10, 0, 20], [15, -5], [15, 5]), None);
    }
}
