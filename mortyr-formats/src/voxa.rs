//! `ZVOXnn.ANT` (tag `VOXA`): voxels (volumes) do nivel.
//!
//! Cabecalho: campo 0 = voxels, 1 = versao, 2 = registros de 16 bytes,
//! 3 = blocos de 32 bytes, 4 = blocos A de 40 bytes (max 32),
//! 5 = blocos B de 40 bytes (max 32, so versao >= 7).
//!
//! Ordem do corpo, como o exe le (0x47edc0):
//! - se versao > 4: [B x 40 se versao >= 7] [A x 40] [n32 x 32]
//! - voxels x 64
//! - se versao >= 3: registros x 16
//!
//! Sobram bytes no fim em varios niveis (`trailing`), que essa funcao nao le.

use crate::ant::{need, rd_i32, AntError, AntHeader, HEADER_SIZE};

pub const VOXEL_SIZE: usize = 64;
pub const BLOCK40: usize = 40;
pub const BLOCK32: usize = 32;
pub const RECORD16: usize = 16;
pub const MAX_BLOCK40: u32 = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voxel {
    /// +0x00: centro (x, y, z) no mundo.
    pub center: [i32; 3],
    /// +0x0C: meia-extensao (x, y, z).
    pub half: [i32; 3],
    /// +0x18: >= 0 em voxels de primeiro nivel: quantos voxels filhos vem logo
    /// depois; -1 nos filhos.
    pub children: i32,
    /// +0x1C: primeira face (indice no MAPA).
    pub first_face: i32,
    /// +0x20: numero de faces.
    pub face_count: i32,
    /// +0x24..+0x3F (campos 9..15). Nos voxels moveis (docs/03-mapas.md 5.1):
    /// [0] +0x24 vinculo com gatilho (& 0x1FF), [1] +0x28 curso, [2] +0x2C
    /// estado (!= 0 = voxel movel, sem LAM), [3] +0x30 contador, [4] +0x34 som,
    /// [5] +0x38 chave pedida, [6] +0x3C sub-estado.
    pub unknown: [i32; 7],
}

impl Voxel {
    fn parse(d: &[u8]) -> Voxel {
        let i = |k: usize| rd_i32(d, k * 4);
        let mut unknown = [0i32; 7];
        for (k, u) in unknown.iter_mut().enumerate() {
            *u = i(9 + k);
        }
        Voxel {
            center: [i(0), i(1), i(2)],
            half: [i(3), i(4), i(5)],
            children: i(6),
            first_face: i(7),
            face_count: i(8),
            unknown,
        }
    }

    /// Voxel filho com estado != 0: porta/elevador (o gerador do LAM o pula).
    pub fn is_mover(&self) -> bool {
        !self.is_top_level() && self.unknown[2] != 0
    }

    pub fn is_top_level(&self) -> bool {
        self.children >= 0
    }

    pub fn faces(&self) -> std::ops::Range<usize> {
        let s = self.first_face.max(0) as usize;
        s..s + self.face_count.max(0) as usize
    }
}

/// Lampada fixa do nivel (registro de 16 bytes; 0x4340f0 e 0x465870).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lamp {
    /// Posicao no mundo (no arquivo e relativa ao centro do voxel).
    pub pos: [i32; 3],
    /// Indice 0..31 na tabela de cores (`set_kolor_swiatla` do IC.STD).
    pub color: usize,
    /// Valor usado na atenuacao do LAM: `1 - valor / 40000`.
    pub strength: i32,
    /// Modo de piscar (bits 0 e 1; 0x729970).
    pub blink: u8,
    /// Sem bit 2 no arquivo: o jogo desenha um brilho na lampada.
    pub glow: bool,
}

/// Zona de 40 bytes (0x75314c): caixa que age quando o jogador entra (0x457620).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    pub center: [i32; 3],
    pub half: [i32; 3],
    /// +0x1C: gatilho disparado (& 0x1FF); -1 = nenhum.
    pub link: i32,
    /// +0x20: parametro (nivel seguinte, dano, numero da fala...).
    pub param: i32,
    /// +0x24: 1 fim de nivel, 2 segredo, 3 explosao, 4/6 passaros, 10/11 dano
    /// por tique, 16 fala, 18 fim do jogo; -1 = gasta.
    pub kind: i32,
}

/// Gatilho de 32 bytes (0x70b8cc).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Trigger {
    pub active: bool,
    /// +0x08: gatilho ligado quando este dispara; -1 = nenhum.
    pub next: i32,
    /// +0x0C: o voxel movel espera este gatilho em vez do toque.
    pub waits: bool,
}

#[derive(Debug, Clone)]
pub struct VoxaFile {
    pub header: AntHeader,
    pub version: u32,
    pub voxels: Vec<Voxel>,
    pub blocks_b40: Vec<[u8; BLOCK40]>,
    pub blocks_a40: Vec<[u8; BLOCK40]>,
    pub blocks_32: Vec<[u8; BLOCK32]>,
    pub records16: Vec<[u8; RECORD16]>,
    pub trailing: usize,
}

impl VoxaFile {
    pub fn parse(data: &[u8]) -> Result<Self, AntError> {
        let header = AntHeader::parse(data)?;
        if &header.tag != b"VOXA" {
            return Err(AntError::BadTag { expected: "VOXA", found: header.tag_str() });
        }
        let f = header.fields;
        let (n_vox, version, n16) = (f[0] as usize, f[1], f[2] as usize);
        let mut pos = HEADER_SIZE;
        let mut take = |n: usize, size: usize| -> Result<std::ops::Range<usize>, AntError> {
            let r = pos..pos + n * size;
            need(data, r.end)?;
            pos = r.end;
            Ok(r)
        };
        let (mut b40, mut a40, mut b32) = (Vec::new(), Vec::new(), Vec::new());
        if version > 4 {
            if version >= 7 {
                if f[5] > MAX_BLOCK40 {
                    return Err(AntError::Limit { what: "blocos B do VOXA", value: f[5], max: MAX_BLOCK40 });
                }
                b40 = chunks(&data[take(f[5] as usize, BLOCK40)?]);
            }
            if f[4] > MAX_BLOCK40 {
                return Err(AntError::Limit { what: "blocos A do VOXA", value: f[4], max: MAX_BLOCK40 });
            }
            a40 = chunks(&data[take(f[4] as usize, BLOCK40)?]);
            b32 = chunks(&data[take(f[3] as usize, BLOCK32)?]);
        }
        if version < 2 {
            return Err(AntError::Mismatch(format!("versao de VOXA {version} < 2 nao suportada")));
        }
        let voxels = data[take(n_vox, VOXEL_SIZE)?].chunks_exact(VOXEL_SIZE).map(Voxel::parse).collect();
        let records16 = if version >= 3 { chunks(&data[take(n16, RECORD16)?]) } else { Vec::new() };
        Ok(VoxaFile {
            header,
            version,
            voxels,
            blocks_b40: b40,
            blocks_a40: a40,
            blocks_32: b32,
            records16,
            trailing: data.len() - pos,
        })
    }

    /// Volumes de luz ligados (blocos B): centro e meios eixos do elipsoide.
    pub fn light_volumes(&self) -> Vec<([i32; 3], [i32; 3])> {
        self.blocks_b40
            .iter()
            .filter(|b| rd_i32(*b, 36) > 0)
            .map(|b| (std::array::from_fn(|k| rd_i32(b, k * 4)), std::array::from_fn(|k| rd_i32(b, 12 + k * 4))))
            .collect()
    }

    /// Liquido do voxel (+0x38 & 3): 1 agua, 2 acido, 3 lava.
    pub fn liquid(&self, voxel: usize) -> i32 {
        self.voxels.get(voxel).filter(|v| v.is_top_level()).map_or(0, |v| v.unknown[5] & 3)
    }

    pub fn zones(&self) -> Vec<Zone> {
        self.blocks_a40
            .iter()
            .map(|b| {
                let i = |k: usize| rd_i32(b, k * 4);
                Zone { center: [i(0), i(1), i(2)], half: [i(3), i(4), i(5)], link: i(7), param: i(8), kind: i(9) }
            })
            .collect()
    }

    pub fn triggers(&self) -> Vec<Trigger> {
        self.blocks_32
            .iter()
            .map(|b| Trigger { active: rd_i32(b, 0) > 0, next: rd_i32(b, 8), waits: rd_i32(b, 12) != 0 })
            .collect()
    }

    /// Lampadas do voxel: registros `[campo 10, campo 12)`.
    pub fn lamps(&self, voxel: usize) -> Vec<Lamp> {
        let Some(v) = self.voxels.get(voxel).filter(|v| v.is_top_level()) else { return Vec::new() };
        let (a, b) = (v.unknown[1].max(0) as usize, v.unknown[3].max(0) as usize);
        let Some(list) = self.records16.get(a..b) else { return Vec::new() };
        list.iter()
            .map(|r| {
                let w = rd_i32(r, 12);
                Lamp {
                    pos: std::array::from_fn(|k| rd_i32(r, k * 4) + v.center[k]),
                    color: (w >> 3 & 0x1F) as usize,
                    strength: w >> 8,
                    blink: (w & 3) as u8,
                    glow: w & 4 == 0,
                }
            })
            .collect()
    }

    /// Voxel que contem a face `face`, se houver.
    pub fn voxel_of_face(&self, face: usize) -> Option<&Voxel> {
        self.voxels.iter().find(|v| v.faces().contains(&face))
    }
}

fn chunks<const N: usize>(d: &[u8]) -> Vec<[u8; N]> {
    d.chunks_exact(N).map(|c| c.try_into().unwrap()).collect()
}
