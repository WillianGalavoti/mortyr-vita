//! BMP Windows de 8 bpp sem compressao (texturas e telas do Mortyr).
//!
//! Cada BMP traz a propria tabela de cores. Alguns usam `biClrUsed` < 256
//! (tabela menor e offset de pixels diferente de 1078), entao o offset e o
//! tamanho da tabela sempre vem do cabecalho.

use crate::pal::Palette;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BmpError {
    TooShort,
    BadMagic,
    UnsupportedHeader(u32),
    UnsupportedBpp(u16),
    Compressed(u32),
    BadDimensions(i32, i32),
    Truncated,
}

impl fmt::Display for BmpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BmpError::TooShort => write!(f, "arquivo curto demais para um BMP"),
            BmpError::BadMagic => write!(f, "nao comeca com \"BM\""),
            BmpError::UnsupportedHeader(s) => write!(f, "cabecalho DIB de {s} bytes nao suportado"),
            BmpError::UnsupportedBpp(b) => write!(f, "{b} bpp nao suportado (so 8 bpp)"),
            BmpError::Compressed(c) => write!(f, "compressao {c} nao suportada"),
            BmpError::BadDimensions(w, h) => write!(f, "dimensoes invalidas {w}x{h}"),
            BmpError::Truncated => write!(f, "dados de pixel truncados"),
        }
    }
}

impl std::error::Error for BmpError {}

/// Imagem indexada de 8 bits, linhas de cima para baixo, sem padding.
#[derive(Debug, Clone)]
pub struct Bmp8 {
    pub width: u32,
    pub height: u32,
    /// `width * height` indices.
    pub pixels: Vec<u8>,
    /// Tabela de cores do proprio BMP (entradas alem de `biClrUsed` ficam pretas).
    pub palette: Palette,
    /// Numero de cores presentes na tabela do arquivo.
    pub palette_len: usize,
}

impl Bmp8 {
    pub fn parse(data: &[u8]) -> Result<Self, BmpError> {
        if data.len() < 54 {
            return Err(BmpError::TooShort);
        }
        if &data[0..2] != b"BM" {
            return Err(BmpError::BadMagic);
        }
        let pix_off = u32_le(data, 10) as usize;
        let hdr_size = u32_le(data, 14);
        if hdr_size < 40 {
            return Err(BmpError::UnsupportedHeader(hdr_size));
        }
        let w = i32_le(data, 18);
        let h = i32_le(data, 22);
        let bpp = u16_le(data, 28);
        let comp = u32_le(data, 30);
        let clr_used = u32_le(data, 46) as usize;
        if bpp != 8 {
            return Err(BmpError::UnsupportedBpp(bpp));
        }
        if comp != 0 {
            return Err(BmpError::Compressed(comp));
        }
        if w <= 0 || h == 0 || w > 16384 || h.unsigned_abs() > 16384 {
            return Err(BmpError::BadDimensions(w, h));
        }
        let width = w as u32;
        let height = h.unsigned_abs();
        let top_down = h < 0;

        let pal_off = 14 + hdr_size as usize;
        let mut palette_len = if clr_used == 0 { 256 } else { clr_used.min(256) };
        // Nao deixa a tabela invadir os pixels.
        palette_len = palette_len.min(pix_off.saturating_sub(pal_off) / 4);
        let mut colors = [[0u8; 3]; 256];
        for (i, c) in colors.iter_mut().enumerate().take(palette_len) {
            let o = pal_off + i * 4;
            let q = data.get(o..o + 4).ok_or(BmpError::Truncated)?;
            *c = [q[2], q[1], q[0]]; // BGRx -> RGB
        }

        let stride = (width as usize + 3) & !3;
        let need = pix_off + stride * (height as usize - 1) + width as usize;
        if data.len() < need {
            return Err(BmpError::Truncated);
        }
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height as usize {
            let src_row = if top_down { y } else { height as usize - 1 - y };
            let s = pix_off + src_row * stride;
            pixels.extend_from_slice(&data[s..s + width as usize]);
        }

        Ok(Bmp8 { width, height, pixels, palette: Palette { colors }, palette_len })
    }

    /// Converte para RGB8 usando a paleta dada (ou a do proprio BMP).
    pub fn to_rgb(&self, palette: Option<&Palette>) -> Vec<u8> {
        let pal = palette.unwrap_or(&self.palette);
        let mut out = Vec::with_capacity(self.pixels.len() * 3);
        for &i in &self.pixels {
            out.extend_from_slice(&pal.colors[i as usize]);
        }
        out
    }
}

fn u16_le(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn u32_le(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
fn i32_le(d: &[u8], o: usize) -> i32 {
    u32_le(d, o) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bmp(w: u32, h: i32, clr_used: u32, rows: &[&[u8]]) -> Vec<u8> {
        let ncol = if clr_used == 0 { 256 } else { clr_used } as usize;
        let stride = (w as usize + 3) & !3;
        let pix_off = 54 + ncol * 4;
        let mut d = Vec::new();
        d.extend_from_slice(b"BM");
        d.extend_from_slice(&((pix_off + stride * rows.len()) as u32).to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&(pix_off as u32).to_le_bytes());
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&(w as i32).to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&8u16.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&[0u8; 8]);
        d.extend_from_slice(&clr_used.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        for i in 0..ncol {
            d.extend_from_slice(&[i as u8, 0, 255 - i as u8, 0]); // B,G,R,x
        }
        for r in rows {
            let mut row = r.to_vec();
            row.resize(stride, 0);
            d.extend_from_slice(&row);
        }
        d
    }

    #[test]
    fn bottom_up_with_padding() {
        // Arquivo bottom-up: a primeira linha gravada e a de baixo.
        let d = make_bmp(3, 2, 0, &[&[4, 5, 6], &[1, 2, 3]]);
        let b = Bmp8::parse(&d).unwrap();
        assert_eq!((b.width, b.height), (3, 2));
        assert_eq!(b.pixels, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(b.palette.colors[1], [254, 0, 1]);
        assert_eq!(b.to_rgb(None).len(), 18);
    }

    #[test]
    fn short_color_table() {
        let d = make_bmp(4, -1, 11, &[&[0, 1, 10, 3]]);
        let b = Bmp8::parse(&d).unwrap();
        assert_eq!(b.palette_len, 11);
        assert_eq!(b.pixels, vec![0, 1, 10, 3]);
        assert_eq!(b.palette.colors[11], [0, 0, 0]);
    }
}
