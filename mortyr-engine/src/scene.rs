//! Monta, sem OpenGL, a geometria e as texturas de um nivel prontas para a GPU.
//!
//! - Geometria: os vertices de render do `.LAM` (face subdividida, UV e cor de luz
//!   por vertice). Sem LAM (nivel 22) usa o poligono da face do MAPA, UV pela
//!   formula e luz branca.
//! - Texturas: so os atlas usados pelo nivel sao lidos; cada quadrante usado vira
//!   uma textura 128x128 propria, para que a repeticao (GL_REPEAT) funcione sem
//!   truques de shader em OpenGL ES 2.0.

use crate::movers::Movers;
use mortyr_formats::geom;
use mortyr_formats::lam::unpack_rgb;
use mortyr_formats::mapa::{Face, TextureRef};
use mortyr_formats::std_text::{SpecialKind, TxTab};
use mortyr_formats::poz::Pvs;
use mortyr_formats::{Bmp8, HalArchive, HalDir, Level};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

/// Efeito de render de um lote de faces.
///
/// No caminho Direct3D do jogo (0x40e100) toda face e `textura x cor do vertice`
/// (TEXTUREMAPBLEND = MODULATE, 1x) e o codigo especial escolhe so a mistura
/// com o fundo pela tabela estatica 0x4ba698: tipo 0 = aditiva (ONE, ONE),
/// tipo 1 = opaca (ONE, ZERO). [CONFIRMADO no exe]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effect {
    /// Opaca, modulada pela luz do LAM.
    Lit,
    /// Agua (1011, 1021-1024): aditiva; textura deslizando (escolha).
    Water,
    /// Lava (1031-1035): aditiva; deslizando (escolha).
    Lava,
    /// Acido (1026-1030): aditivo; deslizando (escolha).
    Acid,
    /// Vidro e vidro blindado (1002, 1038): aditivo.
    Glass,
    /// Ceu (1012): cor em gradiente e textura presas a camera (0x41ab00).
    Sky,
    /// Piso espelhado (1036): somado ao reflexo da cena (0x41c640).
    Mirror,
    /// Andaime/ventilador: opaco no exe, mas com pixels pretos recortados
    /// (alpha test). O exe so liga o color key para codigos 500-699 e nunca o
    /// desliga; se ele vale aqui e [SUPOSICAO]. Escolha visual.
    Cutout,
}

/// Codigo do ceu. O 1019, do mesmo comando, e uma face comum.
const SKY: i32 = 1012;

impl Effect {
    pub fn for_special(code: i32, kind: SpecialKind) -> Effect {
        use SpecialKind::*;
        match kind {
            Niebo if code == SKY => Effect::Sky,
            Woda => Effect::Water,
            Lawa => Effect::Lava,
            Kwas => Effect::Acid,
            Szyba | SzybaPanc => Effect::Glass,
            Rusztowanie | Wentyl => Effect::Cutout,
            Lustro => Effect::Mirror,
            Niebo | Swiatlo | Okno | Film | Klaws | Podloga | Plakat => Effect::Lit,
        }
    }

    /// Mistura aditiva (ONE, ONE), sem escrita de profundidade.
    pub fn is_blended(self) -> bool {
        matches!(self, Effect::Water | Effect::Glass | Effect::Acid | Effect::Lava)
    }

    /// Deslocamento de UV por segundo. Escolha (o exe ainda nao foi lido nisso).
    pub fn scroll(self) -> [f32; 2] {
        match self {
            Effect::Water => [0.06, 0.035],
            Effect::Lava => [0.025, 0.015],
            Effect::Acid => [0.04, 0.02],
            _ => [0.0, 0.0],
        }
    }

    pub fn alpha(self) -> f32 {
        1.0
    }

    pub fn uses_light(self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub struct Vertex {
    /// Posicao no mundo (x direita, y frente, z baixo).
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// Cor da luz (RGBA, 255 = sem atenuacao).
    pub color: [u8; 4],
}

/// Triangulos de uma textura com um efeito.
#[derive(Debug, Clone)]
pub struct Batch {
    /// Codigo normal da textura (4*atlas + quadrante), ou `None` = cor lisa.
    pub texture: Option<i32>,
    pub effect: Effect,
    pub vertices: Vec<Vertex>,
    /// Faixas contiguas de `vertices` por voxel de primeiro nivel (para o
    /// recorte por visibilidade), em ordem crescente de voxel.
    pub ranges: Vec<ChunkRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRange {
    /// Indice do voxel de primeiro nivel (no VOXA).
    pub chunk: u32,
    pub start: u32,
    pub count: u32,
}

/// Caixa de um voxel de primeiro nivel.
#[derive(Debug, Clone, Copy)]
pub struct ChunkBox {
    pub index: u32,
    pub center: [i32; 3],
    pub half: [i32; 3],
}

/// Imagem RGBA 128x128 de um quadrante.
#[derive(Debug, Clone)]
pub struct TextureImage {
    pub code: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct SceneStats {
    pub faces: usize,
    pub triangles: usize,
    pub orphan_faces: usize,
    pub unresolved_specials: usize,
    pub atlases_loaded: usize,
}

pub struct LevelScene {
    pub batches: Vec<Batch>,
    pub textures: Vec<TextureImage>,
    pub stats: SceneStats,
    /// Voxels de primeiro nivel (caixas).
    pub chunks: Vec<ChunkBox>,
    /// Numero total de voxels (tamanho do vetor de visibilidade).
    pub voxel_count: usize,
    /// PVS do POZ (ausente no nivel 22).
    pub pvs: Option<Pvs>,
    /// Faces dos voxels moveis, pelo indice no MAPA.
    pub mover_looks: BTreeMap<usize, MoverLook>,
    pub mover_lights: Vec<MoverLight>,
    /// Onde cada face do MAPA ficou nos lotes.
    pub spans: BTreeMap<u32, FaceSpan>,
    /// Pisos espelhados: voxel de primeiro nivel, altura e centro.
    pub mirrors: Vec<MirrorFloor>,
    /// Faces que trocaram de textura durante o jogo (vidro quebrado).
    broken: BTreeMap<(Option<i32>, Effect), Vec<(u32, Vec<Vertex>, u32)>>,
}

/// Trecho de um lote ocupado por uma face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceSpan {
    pub texture: Option<i32>,
    pub effect: Effect,
    pub start: u32,
    pub count: u32,
    /// Voxel de primeiro nivel.
    pub chunk: u32,
}

/// Face espelhada virada para cima.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorFloor {
    pub chunk: u32,
    pub z: f32,
    pub center: [f32; 2],
}

/// Vidro quebrado: o codigo que substitui a face (0x462360).
pub const BROKEN_GLASS: i32 = 1037;

pub const QUADRANT: usize = 128;

/// Aparencia de uma face de voxel movel; a forma vem de [`Mover`].
pub struct MoverLook {
    pub texture: Option<i32>,
    pub effect: Effect,
}

/// Luz de um voxel movel. O LAM nao tem essas faces; usa a luz dos objetos
/// (LEM no centro + lampadas do voxel pai). Escolha do port.
pub struct MoverLight {
    pub voxel: usize,
    pub ambient: [u8; 3],
    /// Posicao no mundo e numero da cor (`set_kolor_swiatla`).
    pub lamps: Vec<([f32; 3], usize)>,
}

/// Triangulos que mudam a cada quadro.
pub struct DynamicBatch {
    pub texture: Option<i32>,
    pub effect: Effect,
    pub vertices: Vec<Vertex>,
}

impl LevelScene {
    pub fn build<R: Read + Seek>(hal: &mut HalArchive<R>, level: &Level, txtab: &TxTab) -> Result<LevelScene, String> {
        let block = level.stage.texture_block;
        let mut stats = SceneStats::default();
        let mut groups: BTreeMap<(Option<i32>, Effect), BTreeMap<u32, Vec<Vertex>>> = BTreeMap::new();
        let owners = level.world_faces();
        // Voxel de primeiro nivel dono de cada voxel (filhos vem logo depois do pai).
        let mut parent = vec![0u32; level.vox.voxels.len()];
        let mut chunks = Vec::new();
        let mut cur = 0u32;
        for (vi, v) in level.vox.voxels.iter().enumerate() {
            if v.is_top_level() {
                cur = vi as u32;
                chunks.push(ChunkBox { index: cur, center: v.center, half: v.half });
            }
            parent[vi] = cur;
        }

        let mut mover_looks = BTreeMap::new();
        let mut spans: BTreeMap<u32, FaceSpan> = BTreeMap::new();
        for (i, face) in level.map.faces.iter().enumerate() {
            let (vox, center) = owners[i];
            if vox == usize::MAX {
                stats.orphan_faces += 1;
                continue;
            }
            let mover = level.vox.voxels[vox].is_mover();
            let (texture, effect) = match face.texture_ref() {
                TextureRef::Atlas { .. } => (Some(face.texture as i32), Effect::Lit),
                TextureRef::Special(c) => match txtab.special_or_default(block, c as i32) {
                    Some(s) => {
                        if txtab.special(block, c as i32).is_none() {
                            stats.unresolved_specials += 1;
                        }
                        (Some(s.texture), Effect::for_special(c as i32, s.kind))
                    }
                    None => {
                        stats.unresolved_specials += 1;
                        (None, Effect::Lit)
                    }
                },
                TextureRef::Invalid(_) => continue,
            };
            if mover {
                mover_looks.insert(i, MoverLook { texture, effect });
                continue;
            }
            let out = groups.entry((texture, effect)).or_default().entry(parent[vox]).or_default();
            let before = out.len();
            push_face(out, level, i, center);
            if out.len() > before {
                stats.faces += 1;
                let (start, count) = (before as u32, (out.len() - before) as u32);
                spans.insert(i as u32, FaceSpan { texture, effect, start, count, chunk: parent[vox] });
            }
        }

        let mut batches = Vec::new();
        let mut starts: BTreeMap<(Option<i32>, Effect, u32), u32> = BTreeMap::new();
        for ((texture, effect), per_chunk) in groups {
            let mut vertices = Vec::new();
            let mut ranges = Vec::new();
            for (chunk, v) in per_chunk {
                if v.is_empty() {
                    continue;
                }
                let base = vertices.len() as u32;
                starts.insert((texture, effect, chunk), base);
                ranges.push(ChunkRange { chunk, start: base, count: v.len() as u32 });
                vertices.extend(v);
            }
            if vertices.is_empty() {
                continue;
            }
            stats.triangles += vertices.len() / 3;
            batches.push(Batch { texture, effect, vertices, ranges });
        }

        let mut mirrors = Vec::new();
        for (i, s) in spans.iter().filter(|(_, s)| s.effect == Effect::Mirror) {
            let f = &level.map.faces[*i as usize];
            let (p, c, n) = (f.polygon(), owners[*i as usize].1, f.normal());
            let flat = p.iter().all(|v| v[2] == p[0][2]);
            if flat && n[2] < 0.0 {
                let mid = |k: usize| p.iter().map(|v| v[k] as f32).sum::<f32>() / p.len() as f32 + c[k] as f32;
                mirrors.push(MirrorFloor { chunk: s.chunk, z: (p[0][2] as i32 + c[2]) as f32, center: [mid(0), mid(1)] });
            }
        }

        for s in spans.values_mut() {
            s.start += starts[&(s.texture, s.effect, s.chunk)];
        }

        // Texturas: so os atlas que o nivel usa, mais o vidro quebrado e o ceu.
        let codes: BTreeSet<i32> = batches
            .iter()
            .map(|b: &Batch| b.texture)
            .chain(mover_looks.values().map(|l: &MoverLook| l.texture))
            .flatten()
            .chain(txtab.special(block, BROKEN_GLASS).map(|s| s.texture))
            // A segunda camada do ceu e a textura seguinte (0x40dd20).
            .chain(txtab.special(block, SKY).map(|s| s.texture + 1).filter(|c| level.atlases.len() as i32 > c / 4))
            .collect();
        let atlases: BTreeSet<i32> = codes.iter().map(|c| c / 4).collect();
        let mut textures = Vec::new();
        for atlas in atlases {
            let decl = level
                .atlases
                .get(atlas as usize)
                .ok_or_else(|| format!("atlas {atlas} nao existe no blok {block}"))?;
            let name = decl.main_file();
            let entry = hal
                .find_in(HalDir::Gfx, name)
                .cloned()
                .ok_or_else(|| format!("textura {name} nao encontrada no pacote"))?;
            let data = hal.read(&entry).map_err(|e| format!("{name}: {e}"))?;
            let bmp = Bmp8::parse(&data).map_err(|e| format!("{name}: {e}"))?;
            if (bmp.width, bmp.height) != (256, 256) {
                return Err(format!("{name}: atlas {}x{}, esperado 256x256", bmp.width, bmp.height));
            }
            stats.atlases_loaded += 1;
            for q in 0..4 {
                let code = atlas * 4 + q;
                if codes.contains(&code) {
                    textures.push(extract_quadrant(&bmp, code));
                }
            }
        }
        let mover_lights = level
            .vox
            .voxels
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_mover())
            .map(|(i, v)| {
                let p = parent[i] as usize;
                let pv = &level.vox.voxels[p];
                let ambient = level.lem.as_ref().and_then(|l| l.color_at(p, pv.center, pv.half, v.center));
                let lamps = level.vox.lamps(p).iter().map(|l| (l.pos.map(|c| c as f32), l.color)).collect();
                MoverLight { voxel: i, ambient: ambient.unwrap_or([255; 3]), lamps }
            })
            .collect();
        Ok(LevelScene {
            mover_looks,
            mover_lights,
            spans,
            mirrors,
            broken: BTreeMap::new(),
            batches,
            textures,
            stats,
            chunks,
            voxel_count: level.vox.voxels.len(),
            pvs: level.poz.pvs.clone(),
        })
    }

    /// Geometria atual das portas e elevadores visiveis.
    pub fn mover_batches(&self, movers: &Movers, visible: Option<&[bool]>, lamp_colors: &[[u8; 3]]) -> Vec<DynamicBatch> {
        let mut out: BTreeMap<(Option<i32>, Effect), Vec<Vertex>> = BTreeMap::new();
        for m in &movers.list {
            if !visible.map_or(true, |v| v.get(m.parent).copied().unwrap_or(true)) {
                continue;
            }
            let light = self.mover_lights.iter().find(|l| l.voxel == m.voxel);
            for (k, f) in m.faces.iter().enumerate() {
                let Some(look) = self.mover_looks.get(&(m.first_face + k)) else { continue };
                let v = out.entry((look.texture, look.effect)).or_default();
                let start = v.len();
                push_face_polygon(v, f, m.center.map(|c| c as f32));
                let Some(light) = light else { continue };
                let n = f.normal();
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1.0);
                for x in &mut v[start..] {
                    x.color = light.at(x.pos, n.map(|c| c / len), lamp_colors);
                }
            }
        }
        for (key, list) in &self.broken {
            for (chunk, v, _) in list {
                if visible.map_or(true, |vis| vis.get(*chunk as usize).copied().unwrap_or(true)) {
                    out.entry(*key).or_default().extend(v);
                }
            }
        }
        out.into_iter().map(|((texture, effect), vertices)| DynamicBatch { texture, effect, vertices }).collect()
    }

    /// Troca o codigo de uma face durante o jogo. Devolve o trecho que some do
    /// lote fixo; a nova aparencia (se houver) passa a sair em `mover_batches`.
    pub fn change_face(&mut self, level: &Level, txtab: &TxTab, face: u32, code: i32) -> Option<FaceSpan> {
        let look = txtab
            .special(level.stage.texture_block, code)
            .map(|s| (Some(s.texture), Effect::for_special(code, s.kind)));
        if let Some(l) = self.mover_looks.get_mut(&(face as usize)) {
            match look {
                Some((texture, effect)) => *l = MoverLook { texture, effect },
                None => drop(self.mover_looks.remove(&(face as usize))),
            }
            return None;
        }
        for list in self.broken.values_mut() {
            list.retain(|b| b.2 != face);
        }
        let span = self.spans.remove(&face);
        if let Some(key) = look {
            let (voxel, center) = *level.world_faces().get(face as usize)?;
            let chunk = (0..=voxel).rev().find(|v| level.vox.voxels[*v].is_top_level())? as u32;
            let mut v = Vec::new();
            push_face(&mut v, level, face as usize, center);
            self.broken.entry(key).or_default().push((chunk, v, face));
        }
        span
    }

    /// Altura do piso espelhado visivel mais perto da camera e abaixo dela. O
    /// jogo reflete num plano so por quadro.
    pub fn mirror_plane(&self, cam: [f32; 3], visible: Option<&[bool]>) -> Option<f32> {
        let seen = |c: u32| visible.map_or(true, |v| v.get(c as usize).copied().unwrap_or(true));
        self.mirrors
            .iter()
            .filter(|m| m.z > cam[2] && seen(m.chunk))
            .min_by(|a, b| {
                let d = |m: &MirrorFloor| (m.center[0] - cam[0]).powi(2) + (m.center[1] - cam[1]).powi(2) + (m.z - cam[2]).powi(2);
                d(a).total_cmp(&d(b))
            })
            .map(|m| m.z)
    }

    /// Triangulos que seriam desenhados com a visibilidade dada.
    pub fn triangles_visible(&self, visible: Option<&[bool]>) -> usize {
        self.batches
            .iter()
            .flat_map(|b| b.ranges.iter())
            .filter(|r| visible.map_or(true, |v| v.get(r.chunk as usize).copied().unwrap_or(true)))
            .map(|r| r.count as usize / 3)
            .sum()
    }

    /// Voxel de primeiro nivel que contem o ponto (o menor, se houver varios).
    pub fn chunk_at(&self, p: [f32; 3]) -> Option<&ChunkBox> {
        self.chunks
            .iter()
            .filter(|c| (0..3).all(|k| (p[k] - c.center[k] as f32).abs() <= c.half[k] as f32))
            .min_by_key(|c| c.half[0] as i64 * c.half[1] as i64 * c.half[2] as i64)
    }

    /// Visibilidade como o jogo faz com o PVS (0x463310): o voxel da camera e
    /// os voxels da lista do seu quadrante. `None` = desenhar tudo (sem PVS ou
    /// camera fora do mapa).
    pub fn visible_chunks(&self, cam: [f32; 3]) -> Option<Vec<bool>> {
        let pvs = self.pvs.as_ref()?;
        let c = self.chunk_at(cam)?;
        let q = Pvs::quadrant([cam[0] as i32, cam[1] as i32, cam[2] as i32], c.center);
        let list = pvs.visible(c.index as usize, q)?;
        let mut vis = vec![false; self.voxel_count];
        vis[c.index as usize] = true;
        for v in list {
            if let Some(x) = vis.get_mut(v as usize) {
                *x = true;
            }
        }
        Some(vis)
    }
}

impl MoverLight {
    /// Mesma atenuacao dos objetos (0x439250), medida do vertice.
    fn at(&self, p: [f32; 3], normal: [f32; 3], lamp_colors: &[[u8; 3]]) -> [u8; 4] {
        let mut c = self.ambient.map(f32::from);
        for (pos, color) in &self.lamps {
            let d: [f32; 3] = std::array::from_fn(|k| pos[k] - p[k]);
            let len2 = d.iter().map(|v| v * v).sum::<f32>().max(1.0);
            let dot = (0..3).map(|k| d[k] * normal[k]).sum::<f32>() / len2.sqrt();
            if dot > 0.0 {
                let w = 64.0 / (len2 / 512.0 + 2.0) * (dot * 0.9 + 0.1);
                let rgb = lamp_colors.get(*color).copied().unwrap_or([255; 3]);
                for k in 0..3 {
                    c[k] += rgb[k] as f32 * w;
                }
            }
        }
        let [r, g, b] = c.map(|v| v.min(255.0) as u8);
        [r, g, b, 255]
    }
}

/// Triangulos da face `i`, com a luz do LAM se houver.
fn push_face(out: &mut Vec<Vertex>, level: &Level, i: usize, center: [i32; 3]) {
    let c = [center[0] as f32, center[1] as f32, center[2] as f32];
    match level.lam.as_ref().filter(|l| l.spans.get(i).is_some_and(|s| s.1 > 0)) {
        Some(lam) => {
            let verts = lam.vertices(i);
            for poly in lam.polygons(i) {
                let idx = poly.indices();
                let pts: Vec<[f64; 3]> = idx
                    .iter()
                    .map(|&j| {
                        let p = verts[j as usize].pos;
                        [p[0] as f64, p[1] as f64, p[2] as f64]
                    })
                    .collect();
                for tri in geom::triangulate(&pts) {
                    for &j in &tri.map(|t| idx[t]) {
                        let v = &verts[j as usize];
                        let [r, g, b] = unpack_rgb(v.color);
                        out.push(Vertex {
                            pos: [v.pos[0] + c[0], v.pos[1] + c[1], v.pos[2] + c[2]],
                            uv: v.uv,
                            color: [r, g, b, 255],
                        });
                    }
                }
            }
        }
        None => push_face_polygon(out, &level.map.faces[i], c),
    }
}

/// Fallback sem LAM: poligono da face do MAPA em leque, UV pela formula do jogo.
fn push_face_polygon(out: &mut Vec<Vertex>, face: &Face, c: [f32; 3]) {
    let poly = face.polygon();
    let vert = |p: [i16; 3]| {
        let local = [p[0] as f32, p[1] as f32, p[2] as f32];
        Vertex {
            pos: [local[0] + c[0], local[1] + c[1], local[2] + c[2]],
            uv: face.uv_at(local),
            color: [255, 255, 255, 255],
        }
    };
    let pts: Vec<[f64; 3]> = poly.iter().map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]).collect();
    for tri in geom::triangulate(&pts) {
        for t in tri {
            out.push(vert(poly[t]));
        }
    }
}

/// Quadrante q do atlas (linhas de cima para baixo): 0 sup. esq., 1 sup. dir.,
/// 2 inf. esq., 3 inf. dir. Pixels pretos puros recebem alpha 0 (usado so
/// pelos efeitos com recorte).
pub fn extract_quadrant(bmp: &Bmp8, code: i32) -> TextureImage {
    let q = (code % 4) as usize;
    let (x0, y0) = ((q % 2) * QUADRANT, (q / 2) * QUADRANT);
    let mut rgba = Vec::with_capacity(QUADRANT * QUADRANT * 4);
    for y in 0..QUADRANT {
        for x in 0..QUADRANT {
            let idx = bmp.pixels[(y0 + y) * bmp.width as usize + x0 + x];
            let [r, g, b] = bmp.palette.colors[idx as usize];
            let a = if r == 0 && g == 0 && b == 0 { 0 } else { 255 };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    TextureImage { code, width: QUADRANT as u32, height: QUADRANT as u32, rgba }
}
