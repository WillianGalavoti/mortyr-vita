//! `MAPAnnn.WAY`: caminhos pre-calculados de cada objeto com IA (0x4a4780).
//!
//! ```text
//! cabecalho 32 bytes: magico 0x2D92, numero de caminhos, total de palavras
//! caminho (0x9040 bytes):
//!   64 bytes de estado (so o primeiro i32, numero de pontos, interessa)
//!   128 pontos de 32 bytes: x, y, z, item de vida, item de municao, peso, ...
//!   tabela 128 x 128 de i16: proximo ponto de [origem] para [destino]
//! ```

use crate::ant::AntError;

pub const MAGIC: i32 = 0x2D92;
const HEADER: usize = 32;
const PATH_SIZE: usize = 0x9040;
const MAX_POINTS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayPoint {
    pub pos: [i32; 3],
    /// Registros do POZ junto do ponto: vida ou colete, arma ou municao (<1 = nenhum).
    pub items: [i32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct WayPath {
    pub points: Vec<WayPoint>,
    /// `next[origem * n + destino]`; -1 = sem caminho.
    next: Vec<i16>,
    /// Quantos pontos vieram da patrulha do POZ (campo +0x14).
    pub patrol: usize,
}

impl WayPath {
    pub fn next(&self, from: usize, to: usize) -> Option<usize> {
        let n = self.points.len();
        let v = *self.next.get(from * n + to).filter(|_| to < n)?;
        (v >= 0 && (v as usize) < n).then_some(v as usize)
    }
}

/// Um caminho por registro de IA do POZ, na mesma ordem.
#[derive(Debug, Clone, Default)]
pub struct WayFile {
    pub paths: Vec<WayPath>,
}

impl WayFile {
    pub fn parse(data: &[u8]) -> Result<WayFile, AntError> {
        crate::ant::need(data, HEADER)?;
        let i32_at = |o: usize| i32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        if i32_at(0) != MAGIC {
            return Err(AntError::BadTag { expected: "0x2D92", found: format!("{:#x}", i32_at(0)) });
        }
        let count = i32_at(4).max(0) as usize;
        crate::ant::need(data, HEADER + count * PATH_SIZE)?;
        let paths = (0..count)
            .map(|k| {
                let base = HEADER + k * PATH_SIZE;
                let n = (i32_at(base).max(0) as usize).min(MAX_POINTS);
                let points = (0..n)
                    .map(|i| {
                        let o = base + 0x40 + i * 32;
                        WayPoint {
                            pos: [i32_at(o), i32_at(o + 4), i32_at(o + 8)],
                            items: [i32_at(o + 12), i32_at(o + 16)],
                        }
                    })
                    .collect();
                let cell = |from: usize, to: usize| {
                    let o = base + 0x1040 + (from * MAX_POINTS + to) * 2;
                    i16::from_le_bytes([data[o], data[o + 1]])
                };
                let next = (0..n * n).map(|i| cell(i / n, i % n)).collect();
                WayPath { points, next, patrol: i32_at(base + 0x14).max(0) as usize }
            })
            .collect();
        Ok(WayFile { paths })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_points_and_table() {
        let mut d = vec![0u8; HEADER + PATH_SIZE];
        let mut put = |o: usize, v: i32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0, MAGIC);
        put(4, 1);
        put(32, 2);
        put(32 + 0x60, -7);
        put(32 + 0x1040, 0x0001_FFFF);
        let w = WayFile::parse(&d).unwrap();
        assert_eq!(w.paths[0].points[1].pos, [-7, 0, 0]);
        assert_eq!((w.paths[0].next(0, 0), w.paths[0].next(0, 1)), (None, Some(1)));
        assert!(WayFile::parse(&d[..100]).is_err());
    }
}
