//! Escolhe o decodificador do video pelo codigo do AVI.

use crate::avi::Avi;
use crate::cinepak::Cinepak;
use crate::indeo3::Indeo3;
use crate::indeo5::Indeo5;

pub enum VideoDecoder {
    Cinepak(Cinepak),
    Indeo3(Box<Indeo3>),
    Indeo5(Box<Indeo5>),
}

impl VideoDecoder {
    /// `None` = codec sem suporte.
    pub fn for_avi(avi: &Avi) -> Option<VideoDecoder> {
        let (w, h) = (avi.width as usize, avi.height as usize);
        Some(match avi.codec.to_ascii_uppercase().as_slice() {
            b"CVID" => VideoDecoder::Cinepak(Cinepak::new(w, h)),
            b"IV31" | b"IV32" => VideoDecoder::Indeo3(Box::new(Indeo3::new(w, h))),
            b"IV50" => VideoDecoder::Indeo5(Box::new(Indeo5::new(w, h))),
            _ => return None,
        })
    }

    /// Decodifica sobre o quadro anterior. Um quadro estragado devolve erro e
    /// deixa a imagem como estava (ou pela metade); da para seguir no proximo.
    pub fn decode(&mut self, d: &[u8]) -> Result<(), String> {
        match self {
            _ if d.is_empty() => Ok(()),
            VideoDecoder::Cinepak(c) => {
                c.decode(d);
                Ok(())
            }
            VideoDecoder::Indeo3(c) => c.decode(d),
            VideoDecoder::Indeo5(c) => c.decode(d),
        }
    }

    /// Imagem atual em RGB.
    pub fn rgb(&self) -> &[u8] {
        match self {
            VideoDecoder::Cinepak(c) => &c.rgb,
            VideoDecoder::Indeo3(c) => &c.rgb,
            VideoDecoder::Indeo5(c) => &c.rgb,
        }
    }
}
