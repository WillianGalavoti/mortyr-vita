//! `ZPOZnn.ANT` (tag `POZC` ou `POZB`): posicoes (jogador, objetos).
//!
//! Leitura do exe (0x47dea0):
//! - campo 0 = registros de 64 bytes (max 240); o registro 0 e o inicio do jogador;
//! - campo 1 = objetos (max 200): POZB = 200 bytes cada, POZC = 328 bytes cada;
//! - campo 2 = P: a funcao 0x4aaf60 le `P x 64` bytes logo depois dos objetos
//!   (conteudo ainda nao analisado);
//! - depois, opcional, o **PVS** pre-calculado: `[0x4D3, nPalavras]`,
//!   `[n, ?]`, `n x 32` bytes pulados pelo exe, e `nPalavras` palavras i32.
//!
//! PVS (uso em 0x463310): `palavras[voxel*4 + q]` e o deslocamento (em
//! palavras) de um bloco `[c0..c7, lista0 (c0 voxels), ..., lista7]`, com
//! `q = (cam.x > voxel.x) + 2*(cam.y > voxel.y)` (centro do voxel). O conjunto
//! visivel e a uniao das 8 listas.

use crate::ant::{need, rd_i16, rd_u16, AntError, AntHeader, HEADER_SIZE};

pub const ENTRY_SIZE: usize = 64;
pub const MAX_ENTRIES: u32 = 240;
pub const MAX_OBJECTS: u32 = 200;
pub const OBJECT_SIZE_B: usize = 200;
pub const OBJECT_SIZE_C: usize = 328;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerStart {
    /// Posicao no mundo (z aponta para baixo).
    pub pos: [i16; 3],
    /// Angulo de direcao (1024 = volta), campo +0x10 do registro 0.
    pub angle: u16,
}

/// Presenca do objeto no inicio da etapa (campo +0x3E).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityState {
    /// 0: guardado; um gatilho da etapa o cria depois (ou registro vazio).
    Dormant,
    /// 1: presente e desenhado.
    Active,
    /// 2: existe, mas nao e desenhado ate ser ativado (0x450c00).
    Hidden,
}

/// Um registro de 64 bytes do POZ (menos o 0, que e o jogador).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entity {
    pub index: usize,
    /// Numero do ator no ZINF (+0x00).
    pub actor: i16,
    /// Posicao no mundo (+0x02..+0x06); z aponta para baixo.
    pub pos: [i16; 3],
    /// Contador de meios quadros da animacao (+0x0E).
    pub tick: i16,
    /// Angulo (+0x10), 1024 = volta; pode vir negativo no arquivo.
    pub angle: i16,
    /// Inimigo/objeto com IA: indice em `objects` (+0x28), -1 = nenhum.
    pub object: i16,
    /// Energia (+0x2E).
    pub energy: i16,
    pub state: EntityState,
}

#[derive(Debug, Clone)]
pub struct PozFile {
    pub header: AntHeader,
    pub entries: Vec<[u8; ENTRY_SIZE]>,
    pub objects: Vec<Vec<u8>>,
    /// Bytes depois dos objetos (lidos por outra funcao do exe).
    pub rest: usize,
    /// Visibilidade pre-calculada (ausente no nivel 22).
    pub pvs: Option<Pvs>,
}

pub const PVS_MAGIC: i32 = 0x4D3;

/// Conjuntos de voxels potencialmente visiveis, por voxel e quadrante.
#[derive(Debug, Clone)]
pub struct Pvs {
    pub words: Vec<i32>,
}

impl Pvs {
    /// Quadrante da camera em relacao ao centro do voxel (como 0x463310).
    pub fn quadrant(cam: [i32; 3], voxel_center: [i32; 3]) -> usize {
        (cam[0] > voxel_center[0]) as usize + 2 * (cam[1] > voxel_center[1]) as usize
    }

    /// Voxels visiveis a partir de `voxel` no quadrante `q` (sem o proprio).
    /// `None` se o indice ou o bloco estiverem fora do arquivo.
    pub fn visible(&self, voxel: usize, q: usize) -> Option<Vec<u32>> {
        let off = *self.words.get(voxel * 4 + q)?;
        let off = usize::try_from(off).ok()?;
        let counts = self.words.get(off..off + 8)?;
        let total: usize = counts.iter().map(|&c| c.max(0) as usize).sum();
        let list = self.words.get(off + 8..off + 8 + total)?;
        Some(list.iter().map(|&v| v as u32).collect())
    }
}

impl PozFile {
    pub fn parse(data: &[u8]) -> Result<Self, AntError> {
        let header = AntHeader::parse(data)?;
        let obj_size = match &header.tag {
            b"POZC" => OBJECT_SIZE_C,
            b"POZB" => OBJECT_SIZE_B,
            _ => return Err(AntError::BadTag { expected: "POZC/POZB", found: header.tag_str() }),
        };
        let (n_ent, n_obj) = (header.fields[0], header.fields[1]);
        if n_ent > MAX_ENTRIES {
            return Err(AntError::Limit { what: "registros do POZ", value: n_ent, max: MAX_ENTRIES });
        }
        if n_obj > MAX_OBJECTS {
            return Err(AntError::Limit { what: "objetos do POZ", value: n_obj, max: MAX_OBJECTS });
        }
        let ent_end = HEADER_SIZE + n_ent as usize * ENTRY_SIZE;
        let obj_end = ent_end + n_obj as usize * obj_size;
        need(data, obj_end)?;
        let p_end = obj_end + header.fields[2] as usize * 64;
        let mut pvs = None;
        if data.len() >= p_end + 16 {
            let w = |o: usize| i32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            if w(p_end) == PVS_MAGIC {
                let n_words = w(p_end + 4).max(0) as usize;
                let skip = w(p_end + 8).max(0) as usize * 32;
                let start = p_end + 16 + skip;
                need(data, start + n_words * 4)?;
                pvs = Some(Pvs { words: data[start..start + n_words * 4].chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect() });
            }
        }
        Ok(PozFile {
            header,
            entries: data[HEADER_SIZE..ent_end].chunks_exact(ENTRY_SIZE).map(|c| c.try_into().unwrap()).collect(),
            objects: data[ent_end..obj_end].chunks_exact(obj_size).map(|c| c.to_vec()).collect(),
            rest: data.len() - obj_end,
            pvs,
        })
    }

    /// Objetos do nivel; registros vazios sao omitidos. A operacao inicial e
    /// sempre a 0: o jogo zera +0x08 ao carregar (0x47dea0).
    pub fn entities(&self) -> Vec<Entity> {
        self.entries
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, e)| rd_i16(&e[..], 0) != 0)
            .map(|(index, e)| {
                let f = |o: usize| rd_i16(&e[..], o);
                Entity {
                    index,
                    actor: f(0),
                    pos: [f(2), f(4), f(6)],
                    tick: f(0x0E),
                    angle: f(0x10),
                    object: f(0x28),
                    energy: f(0x2E),
                    state: match f(0x3E) {
                        1 => EntityState::Active,
                        2 => EntityState::Hidden,
                        _ => EntityState::Dormant,
                    },
                }
            })
            .collect()
    }

    pub fn player_start(&self) -> Option<PlayerStart> {
        let e = self.entries.first()?;
        Some(PlayerStart { pos: [rd_i16(e, 2), rd_i16(e, 4), rd_i16(e, 6)], angle: rd_u16(e, 0x10) & 0x3FF })
    }
}
