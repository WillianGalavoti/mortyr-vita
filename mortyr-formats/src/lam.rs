//! `ZMAPnn.LAM`: geometria de render pre-calculada (faces subdivididas com UV).
//!
//! O exe gera o arquivo se ele faltar ou nao bater com o nivel (0x431520).
//!
//! Cabecalho (8 x u32):
//! - 0: versao (>= 0x3D32; v1.10 grava 0x3D33)
//! - 1: numero de faces (tem que ser igual ao do MAPA)
//! - 2: tamanho do array de dados em palavras de 4 bytes
//! - 3: base de subdivisao (tem que ser igual a `podstawa_lamanej`, 128)
//! - 4, 7: desconhecidos
//! - 5: blocos de 64 bytes de chuva/precipitacao (gerados so em niveis com chuva)
//! - 6: palavras da tabela final
//!
//! Corpo: faces x (u32 inicio, u32 vertices) | dados | se campo 5 > 0:
//! gotas x 64 | voxels x 8 | campo 6 x 4.
//!
//! Para cada face, `vertices` registros de 6 palavras (x, y, z, u, v: f32;
//! cor 0x00RRGGBB) comecam em `inicio`. Logo depois: `nPoligonos`, uma palavra
//! desconhecida, e `nPoligonos` registros de 8 palavras:
//! `[nIndices (3 a 6), ?, i0, ..., i5]` (indices nos vertices da face; as
//! posicoes alem de nIndices ficam 0).

use crate::ant::{need, rd_u32, AntError};

pub const HEADER_SIZE: usize = 32;
pub const VERTEX_WORDS: usize = 6;
pub const LIGHT_SIZE: usize = 64;
pub const POLY_WORDS: usize = 8;
pub const MAX_POLY_INDICES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LamPolygon {
    pub count: u8,
    /// Ate 6 indices (o registro tem 8 palavras: contagem, ?, 6 indices).
    pub indices: [u16; MAX_POLY_INDICES],
    /// Palavra 1 do registro (0 nos dados observados).
    pub flag: u32,
}

impl LamPolygon {
    pub fn indices(&self) -> &[u16] {
        &self.indices[..self.count as usize]
    }
}

/// Cor 0x00RRGGBB -> [r, g, b].
pub fn unpack_rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LamVertex {
    /// Posicao no espaco do voxel da face.
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// Cor da luz no vertice, 0x00RRGGBB (6a palavra; 0 = escuro).
    pub color: u32,
}

/// Queda de chuva ou neve (bloco de 64 bytes): cai de `pos` por `length` unidades.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drop {
    pub pos: [f32; 3],
    pub length: f32,
    /// Atraso do ciclo, em quadros.
    pub phase: i32,
}

/// Precipitacao do nivel: quedas e quais voxels as mostram.
#[derive(Debug, Clone, Default)]
pub struct Rain {
    pub drops: Vec<Drop>,
    /// Quedas de cada voxel: `[inicio, fim)`.
    pub by_voxel: Vec<(u32, u32)>,
    /// Lista de voxels com queda vistos de cada voxel (pares de limites e depois a lista).
    pub seen: Vec<u32>,
}

impl Rain {
    /// Quedas vistas do voxel `from` (0x43c4c0).
    pub fn visible(&self, from: usize) -> impl Iterator<Item = &Drop> + '_ {
        let word = |i: usize| self.seen.get(i).copied().unwrap_or(0) as usize;
        let list = self.seen.get(word(from * 2)..word(from * 2 + 1)).unwrap_or(&[]);
        list.iter()
            .filter_map(|v| self.by_voxel.get(*v as usize))
            .filter_map(|&(a, b)| self.drops.get(a as usize..b as usize))
            .flatten()
    }
}

#[derive(Debug, Clone)]
pub struct LamFile {
    pub header: [u32; 8],
    pub spans: Vec<(u32, u32)>,
    /// Array de dados como palavras brutas (floats e indices misturados).
    pub words: Vec<u32>,
    /// Blocos de 64 bytes de precipitacao (chuva): posicao, raio, cor, face, voxel.
    pub rain_blocks: usize,
    pub voxel_count: usize,
    pub tail_words: usize,
    pub rain: Rain,
}

impl LamFile {
    pub const VERSION: u32 = 0x3D33;

    /// `voxel_count` vem do VOXA do mesmo nivel (o tamanho do bloco por voxel depende dele).
    pub fn parse(data: &[u8], voxel_count: usize) -> Result<Self, AntError> {
        need(data, HEADER_SIZE)?;
        let mut header = [0u32; 8];
        for (i, h) in header.iter_mut().enumerate() {
            *h = rd_u32(data, i * 4);
        }
        if header[0] < 0x3D32 {
            return Err(AntError::Mismatch(format!("versao de LAM {:#x} antiga", header[0])));
        }
        let n_faces = header[1] as usize;
        let n_words = header[2] as usize;
        let spans_end = HEADER_SIZE + n_faces * 8;
        let words_end = spans_end + n_words * 4;
        let mut end = words_end;
        if header[5] > 0 {
            end += header[5] as usize * LIGHT_SIZE + voxel_count * 8 + header[6] as usize * 4;
        }
        need(data, end)?;
        if data.len() != end {
            return Err(AntError::Mismatch(format!("LAM tem {} bytes, esperado {end}", data.len())));
        }
        let spans = (0..n_faces).map(|i| (rd_u32(data, HEADER_SIZE + i * 8), rd_u32(data, HEADER_SIZE + i * 8 + 4))).collect();
        let words = (0..n_words).map(|i| rd_u32(data, spans_end + i * 4)).collect();
        let mut rain = Rain::default();
        if header[5] > 0 {
            let f = |o: usize| f32::from_bits(rd_u32(data, o));
            let voxels = words_end + header[5] as usize * LIGHT_SIZE;
            let list = voxels + voxel_count * 8;
            rain.drops = (words_end..voxels)
                .step_by(LIGHT_SIZE)
                .map(|o| Drop { pos: [f(o), f(o + 4), f(o + 8)], length: f(o + 12), phase: rd_u32(data, o + 16) as i32 })
                .collect();
            rain.by_voxel = (voxels..list).step_by(8).map(|o| (rd_u32(data, o), rd_u32(data, o + 4))).collect();
            rain.seen = (list..end).step_by(4).map(|o| rd_u32(data, o)).collect();
        }
        Ok(LamFile {
            rain,
            header,
            spans,
            words,
            rain_blocks: header[5] as usize,
            voxel_count,
            tail_words: header[6] as usize,
        })
    }

    pub fn face_count(&self) -> usize {
        self.spans.len()
    }

    /// Poligonos de render da face `i` (indices em [`Self::vertices`]).
    pub fn polygons(&self, i: usize) -> Vec<LamPolygon> {
        let (start, count) = self.spans[i];
        if count == 0 {
            // Span (0, 0): face sem geometria de render (ex.: faces orfas).
            return Vec::new();
        }
        let base = start as usize + count as usize * VERTEX_WORDS;
        let Some(&n) = self.words.get(base) else { return Vec::new() };
        (0..n as usize)
            .filter_map(|k| {
                let o = base + 2 + k * POLY_WORDS;
                let w = self.words.get(o..o + POLY_WORDS)?;
                let cnt = (w[0] as usize).min(MAX_POLY_INDICES);
                let mut idx = [0u16; MAX_POLY_INDICES];
                for j in 0..cnt {
                    idx[j] = w[2 + j] as u16;
                }
                Some(LamPolygon { count: cnt as u8, indices: idx, flag: w[1] })
            })
            .collect()
    }

    /// Vertices de render da face `i`.
    pub fn vertices(&self, i: usize) -> Vec<LamVertex> {
        let (start, count) = self.spans[i];
        (0..count as usize)
            .filter_map(|k| {
                let o = start as usize + k * VERTEX_WORDS;
                let w = self.words.get(o..o + VERTEX_WORDS)?;
                let f = |j: usize| f32::from_bits(w[j]);
                Some(LamVertex { pos: [f(0), f(1), f(2)], uv: [f(3), f(4)], color: w[5] })
            })
            .collect()
    }
}
