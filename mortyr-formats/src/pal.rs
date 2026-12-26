//! Paletas `.PAL`: 768 bytes = 256 x RGB, 8 bits por canal.
//!
//! Os valores vao ate 252 no MAIN.HAL v1.10 (nao e a escala VGA 0..63).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub colors: [[u8; 3]; 256],
}

impl Palette {
    pub const FILE_SIZE: usize = 768;

    pub fn from_pal(data: &[u8]) -> Option<Self> {
        if data.len() != Self::FILE_SIZE {
            return None;
        }
        let mut colors = [[0u8; 3]; 256];
        for (i, c) in data.chunks_exact(3).enumerate() {
            colors[i] = [c[0], c[1], c[2]];
        }
        Some(Palette { colors })
    }

    pub fn grayscale() -> Self {
        let mut colors = [[0u8; 3]; 256];
        for (i, c) in colors.iter_mut().enumerate() {
            *c = [i as u8; 3];
        }
        Palette { colors }
    }
}
