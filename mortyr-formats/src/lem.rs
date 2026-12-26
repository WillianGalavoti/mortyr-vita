//! `ZMAPnn.LEM`: luz ambiente dos objetos, uma grade 4x4x4 por voxel.
//!
//! ```text
//! 0x00 i32 0x29A, i32 nVox, resto do cabecalho (32 bytes)
//! 0x20 nVox x 64 x u32 0x00RRGGBB; x varia mais rapido, depois y, depois z
//! ```
//! Gerado por 0x4a27e0, consultado por 0x4a2900 (docs/04-modelos.md).

use crate::ant::{need, rd_i32, rd_u32, AntError};

pub const HEADER_SIZE: usize = 32;
pub const MAGIC: i32 = 0x29A;

#[derive(Debug, Clone)]
pub struct LemFile {
    /// Cores RGB, 64 por voxel.
    pub colors: Vec<[u8; 3]>,
}

impl LemFile {
    pub fn parse(data: &[u8], voxels: usize) -> Result<Self, AntError> {
        need(data, HEADER_SIZE)?;
        if rd_i32(data, 0) != MAGIC {
            return Err(AntError::BadTag { expected: "0x29A", found: format!("{:#x}", rd_i32(data, 0)) });
        }
        if rd_i32(data, 4) != voxels as i32 {
            return Err(AntError::Mismatch(format!("LEM para {} voxels, nivel tem {voxels}", rd_i32(data, 4))));
        }
        let end = HEADER_SIZE + voxels * 256;
        need(data, end)?;
        let colors = data[HEADER_SIZE..end]
            .chunks_exact(4)
            .map(|c| {
                let v = rd_u32(c, 0);
                [(v >> 16) as u8, (v >> 8) as u8, v as u8]
            })
            .collect();
        Ok(LemFile { colors })
    }

    /// Cor no ponto `p`, que deve estar no voxel dado (conta inteira do exe).
    ///
    /// O original tem um deslocamento: grava as celulas na ordem 0,1,2,3 e as
    /// consulta como 1,2,3,0 em cada eixo. Reproduzido para a luz sair igual.
    pub fn color_at(&self, voxel: usize, center: [i32; 3], half: [i32; 3], p: [i32; 3]) -> Option<[u8; 3]> {
        let k = |i: usize| ((p[i] - center[i] - half[i]) * 2 / (half[i] + 2) & 3) as usize;
        self.colors.get(voxel * 64 + k(0) + 4 * k(1) + 16 * k(2)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_lookup() {
        let mut d = vec![0u8; 32 + 256];
        d[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        d[4..8].copy_from_slice(&1i32.to_le_bytes());
        for i in 0..64u32 {
            d[32 + i as usize * 4..][..4].copy_from_slice(&(i | 0x0A_0B00).to_le_bytes());
        }
        let l = LemFile::parse(&d, 1).unwrap();
        let at = |p| l.color_at(0, [100, 0, 0], [64, 64, 64], p).unwrap();
        // Canto minimo: (-128*2)/66 = -3, e -3 & 3 = 1 (deslocamento do exe).
        assert_eq!(at([36, -64, -64]), [0x0A, 0x0B, 1 + 4 + 16]);
        assert_eq!(at([164, 64, 64]), [0x0A, 0x0B, 0]);
        assert!(LemFile::parse(&d, 2).is_err());
    }
}
