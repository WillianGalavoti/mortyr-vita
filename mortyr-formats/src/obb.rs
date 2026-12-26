//! Modelos animados `.OBB` (tag MORS) de `DATA\OBKTS`.
//!
//! Ver `docs/04-modelos.md`. O arquivo tem um cabecalho de 16 bytes, um corpo
//! enderecado em palavras de 32 bits (`p[..]`) e, depois dele, as texturas de
//! cada skin (indices + paleta BGR). Cada quadro guarda a posicao de todos os
//! vertices.

use crate::ant::{need, rd_f32, rd_i32, rd_u32, AntError};
use crate::pal::Palette;

/// Limite do jogo (0x47dd50) para vertices por quadro.
pub const MAX_VERTS: usize = 1800;
/// Niveis de detalhe da textura guardados por skin.
pub const LEVELS: usize = 4;

/// Tipo do arquivo, pela tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObbKind {
    /// Malha com um conjunto de vertices por quadro (160 arquivos).
    Mors,
    /// Modelo articulado por partes (NUKE).
    Morf,
    /// Estrelas (STAR, STARBIG).
    Star,
}

impl ObbKind {
    pub fn of(data: &[u8]) -> Option<Self> {
        match data.get(..4)? {
            b"MORS" => Some(ObbKind::Mors),
            b"MORF" => Some(ObbKind::Morf),
            b"STAR" => Some(ObbKind::Star),
            _ => None,
        }
    }
}

/// Um nivel de textura: indices de 8 bits e a paleta propria.
#[derive(Debug, Clone)]
pub struct ObbTexture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub palette: Palette,
}

impl ObbTexture {
    /// RGBA opaco, na ordem em que as linhas estao no arquivo.
    pub fn to_rgba(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|&i| {
                let [r, g, b] = self.palette.colors[i as usize];
                [r, g, b, 255]
            })
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct ObbModel {
    pub version: i32,
    /// Corpo marcado "CODY" (senao "BODY").
    pub cody: bool,
    /// Numero de quadros como esta no arquivo; 0 nos modelos estaticos.
    pub raw_frames: i32,
    pub verts_per_frame: usize,
    /// `frame_count() * verts_per_frame` posicoes.
    pub positions: Vec<[f32; 3]>,
    /// Indice de cada vertice na tabela global de normais do executavel.
    pub normal_index: Vec<i32>,
    /// Triangulos, ja com o indice do vertice (no arquivo e 2 x o vertice).
    pub faces: Vec<[u16; 3]>,
    /// Angulos (A, B) da normal de cada face, por quadro.
    pub face_normals: Vec<[u16; 2]>,
    /// UV por vertice; v e negativo no arquivo e fica como esta.
    pub uvs: Vec<[f32; 2]>,
    pub skins: usize,
    /// Dimensoes (largura, altura) dos 4 niveis; 0 = nivel ausente.
    pub level_size: [(usize, usize); LEVELS],
    /// `textures[skin][nivel]`.
    pub textures: Vec<[Option<ObbTexture>; LEVELS]>,
    /// Bytes que sobraram no fim do arquivo (0 em todos os MORS do CD).
    pub trailing: usize,
}

/// Vetor da tabela global de normais (0x526290, montada em 0x4308xx):
/// 128 x 128 direcoes, `indice = b * 128 + a`.
pub fn normal_vector(index: i32) -> [f32; 3] {
    let step = std::f32::consts::TAU / 128.0;
    let (sa, ca) = ((index & 127) as f32 * step).sin_cos();
    let (sb, cb) = ((index >> 7 & 127) as f32 * step).sin_cos();
    [-sa * cb, -ca * cb, sb]
}

impl ObbModel {
    pub fn parse(data: &[u8]) -> Result<Self, AntError> {
        need(data, 16)?;
        if &data[..4] != b"MORS" {
            return Err(AntError::BadTag { expected: "MORS", found: String::from_utf8_lossy(&data[..4]).into_owned() });
        }
        let cody = match &data[12..16] {
            b"BODY" => false,
            b"CODY" => true,
            t => return Err(AntError::BadTag { expected: "BODY/CODY", found: String::from_utf8_lossy(t).into_owned() }),
        };
        let size = count("tamanho do corpo", rd_i32(data, 4), i32::MAX as usize)?;
        need(data, 16 + size)?;
        let version = rd_i32(data, 8);
        let p = &data[16..16 + size];
        need(p, 24 * 4)?;
        let w = |i: usize| rd_i32(p, i * 4);

        let raw_frames = w(0);
        let frames = count("quadros", raw_frames, 10_000)?.max(1);
        let nv = count("vertices", w(8), MAX_VERTS)?;
        let nf = count("faces", w(9), 100_000)?;

        let verts = block(p, "vertices", w(3), frames * nv * 4)?;
        let mut positions = Vec::with_capacity(frames * nv);
        let mut normal_index = Vec::with_capacity(frames * nv);
        for r in verts.chunks_exact(16) {
            positions.push([rd_f32(r, 0), rd_f32(r, 4), rd_f32(r, 8)]);
            normal_index.push(rd_i32(r, 12));
        }

        let face_normals = block(p, "normais das faces", w(4), frames * nf)?
            .chunks_exact(4)
            .map(|r| {
                let v = rd_u32(r, 0);
                [v as u16, (v >> 16) as u16]
            })
            .collect();

        let mut faces = Vec::with_capacity(nf);
        for (i, r) in block(p, "faces", w(10), nf * 3)?.chunks_exact(12).enumerate() {
            let mut f = [0u16; 3];
            for (k, out) in f.iter_mut().enumerate() {
                let idx = rd_i32(r, k * 4);
                if idx < 0 || idx % 2 != 0 || idx as usize / 2 >= nv {
                    return Err(AntError::Mismatch(format!("face {i}: indice {idx} invalido ({nv} vertices)")));
                }
                *out = (idx / 2) as u16;
            }
            faces.push(f);
        }

        let uvs = block(p, "UV", w(11), nv * 2)?
            .chunks_exact(8)
            .map(|r| [rd_f32(r, 0), rd_f32(r, 4)])
            .collect();

        let skins = count("skins", w(17), 64)?;
        let mut level_size = [(0, 0); LEVELS];
        for (l, s) in level_size.iter_mut().enumerate() {
            let k = if l == 0 { 14 } else { 16 + l * 2 };
            *s = (count("largura da textura", w(k), 4096)?, count("altura da textura", w(k + 1), 4096)?);
        }

        let mut at = 16 + size;
        let mut textures = Vec::with_capacity(skins);
        for _ in 0..skins {
            let mut levels: [Option<ObbTexture>; LEVELS] = Default::default();
            for (slot, &(width, height)) in levels.iter_mut().zip(&level_size) {
                let n = width * height;
                if n == 0 {
                    continue;
                }
                need(data, at + n + Palette::FILE_SIZE)?;
                let mut palette = Palette::from_pal(&data[at + n..at + n + Palette::FILE_SIZE])
                    .ok_or_else(|| AntError::Mismatch("paleta da textura invalida".into()))?;
                // Ao contrario dos .PAL, a paleta do .OBB esta em B, G, R.
                palette.colors.iter_mut().for_each(|c| c.swap(0, 2));
                *slot = Some(ObbTexture { width, height, pixels: data[at..at + n].to_vec(), palette });
                at += n + Palette::FILE_SIZE;
            }
            textures.push(levels);
        }

        Ok(ObbModel {
            version,
            cody,
            raw_frames,
            verts_per_frame: nv,
            positions,
            normal_index,
            faces,
            face_normals,
            uvs,
            skins,
            level_size,
            textures,
            trailing: data.len() - at,
        })
    }

    /// Quadros utilizaveis (modelos estaticos tem 0 no arquivo e 1 pose).
    pub fn frame_count(&self) -> usize {
        self.raw_frames.max(1) as usize
    }

    /// Vertices do quadro `k` (fora do intervalo volta ao 0, como no jogo).
    pub fn frame(&self, k: usize) -> &[[f32; 3]] {
        let k = if k < self.frame_count() { k } else { 0 };
        &self.positions[k * self.verts_per_frame..][..self.verts_per_frame]
    }

    /// Pose na posicao `t` (em quadros), com interpolacao linear. No ultimo
    /// quadro nao ha interpolacao, como em 0x438330 (que so conhece meios
    /// quadros; aqui `t` pode ser qualquer fracao).
    pub fn pose(&self, t: f32) -> Vec<[f32; 3]> {
        self.pose_between(t.max(0.0) as usize, t.max(0.0) as usize + 1, t.max(0.0).fract())
    }

    /// Mistura dos quadros `a` e `b`; util para repetir uma sequencia em ciclo.
    pub fn pose_between(&self, a: usize, b: usize, f: f32) -> Vec<[f32; 3]> {
        let fa = self.frame(a);
        if f <= 0.0 || b >= self.frame_count() {
            return fa.to_vec();
        }
        fa.iter()
            .zip(self.frame(b))
            .map(|(p, q)| std::array::from_fn(|i| p[i] + (q[i] - p[i]) * f))
            .collect()
    }

    /// Melhor textura da skin (o menor nivel presente); a skin e limitada ao
    /// numero existente. `None` nos modelos sem textura (KLUCZ).
    pub fn texture(&self, skin: usize) -> Option<&ObbTexture> {
        self.textures.get(skin.min(self.skins.saturating_sub(1)))?.iter().flatten().next()
    }

    /// Caixa (minimo, maximo) do quadro `k`.
    pub fn bounds(&self, k: usize) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for v in self.frame(k) {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        (lo, hi)
    }
}

fn count(what: &'static str, v: i32, max: usize) -> Result<usize, AntError> {
    if v < 0 || v as usize > max {
        return Err(AntError::Limit { what, value: v as u32, max: max as u32 });
    }
    Ok(v as usize)
}

/// Bloco de `words` palavras a partir da palavra `off` do corpo.
fn block<'a>(p: &'a [u8], what: &str, off: i32, words: usize) -> Result<&'a [u8], AntError> {
    let start = off as i64 * 4;
    let end = start + words as i64 * 4;
    if off < 0 || end > p.len() as i64 {
        return Err(AntError::Mismatch(format!("{what}: bloco {start}..{end} fora do corpo de {} bytes", p.len())));
    }
    Ok(&p[start as usize..end as usize])
}
