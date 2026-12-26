//! Cabecalho comum dos arquivos `.ANT` (MAPA, VOXA, POZC/POZB).
//!
//! ```text
//! 0x00 char[4] tag ("MAPA", "VOXA", "POZC", "POZB")
//! 0x04 u32[6]  campos cujo significado depende da tag
//! 0x1C char[4] "BODY"
//! ```
//! Ver `docs/03-mapas.md`.

use std::fmt;

pub const HEADER_SIZE: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntHeader {
    pub tag: [u8; 4],
    pub fields: [u32; 6],
    pub body_tag: [u8; 4],
}

impl AntHeader {
    pub fn parse(data: &[u8]) -> Result<Self, AntError> {
        if data.len() < HEADER_SIZE {
            return Err(AntError::TooShort { need: HEADER_SIZE, have: data.len() });
        }
        let mut fields = [0u32; 6];
        for (i, f) in fields.iter_mut().enumerate() {
            *f = rd_u32(data, 4 + i * 4);
        }
        Ok(AntHeader {
            tag: data[0..4].try_into().unwrap(),
            fields,
            body_tag: data[28..32].try_into().unwrap(),
        })
    }

    pub fn tag_str(&self) -> String {
        String::from_utf8_lossy(&self.tag).into_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AntError {
    TooShort { need: usize, have: usize },
    BadTag { expected: &'static str, found: String },
    Limit { what: &'static str, value: u32, max: u32 },
    Mismatch(String),
}

impl fmt::Display for AntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AntError::TooShort { need, have } => write!(f, "arquivo curto: precisa de {need} bytes, tem {have}"),
            AntError::BadTag { expected, found } => write!(f, "tag {found:?}, esperado {expected}"),
            AntError::Limit { what, value, max } => write!(f, "{what} = {value} excede o limite {max}"),
            AntError::Mismatch(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for AntError {}

pub(crate) fn rd_u32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
pub(crate) fn rd_f32(d: &[u8], o: usize) -> f32 {
    f32::from_bits(rd_u32(d, o))
}

pub(crate) fn rd_i32(d: &[u8], o: usize) -> i32 {
    rd_u32(d, o) as i32
}
pub(crate) fn rd_i16(d: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([d[o], d[o + 1]])
}
pub(crate) fn rd_u16(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}

/// Garante que `data` tem pelo menos `end` bytes.
pub(crate) fn need(data: &[u8], end: usize) -> Result<(), AntError> {
    if data.len() < end {
        Err(AntError::TooShort { need: end, have: data.len() })
    } else {
        Ok(())
    }
}
