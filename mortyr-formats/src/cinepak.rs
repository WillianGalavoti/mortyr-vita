//! Decodificador Cinepak (`cvid`) em Rust puro, para `HD.AVI` e `MIRAGE.AVI`.
//!
//! Formato publico (Radius/SuperMac): quadro = faixas horizontais; cada faixa
//! traz livros de codigos (v4 e v1, 256 entradas de 2x2 pixels em YUV) e blocos
//! de 4x4 que usam uma entrada v1 ampliada ou quatro entradas v4.

/// 4 pixels RGB: canto superior esquerdo, superior direito, inferior esquerdo, inferior direito.
type Entry = [[u8; 3]; 4];

#[derive(Clone)]
struct Strip {
    v4: Box<[Entry; 256]>,
    v1: Box<[Entry; 256]>,
}

impl Default for Strip {
    fn default() -> Self {
        Strip { v4: Box::new([[[0; 3]; 4]; 256]), v1: Box::new([[[0; 3]; 4]; 256]) }
    }
}

pub struct Cinepak {
    pub width: usize,
    pub height: usize,
    /// Quadro atual em RGB (largura x altura x 3).
    pub rgb: Vec<u8>,
    strips: Vec<Strip>,
}

fn be16(d: &[u8], o: usize) -> usize {
    d.get(o..o + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize)
}

fn be24(d: &[u8], o: usize) -> usize {
    d.get(o..o + 3).map_or(0, |b| (b[0] as usize) << 16 | (b[1] as usize) << 8 | b[2] as usize)
}

fn be32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

fn clip(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// Le um livro de codigos; ids com bit 0x04 = so luminancia, 0x01 = so as entradas marcadas.
fn codebook(book: &mut [Entry; 256], id: u8, d: &[u8]) {
    let n = if id & 0x04 != 0 { 4 } else { 6 };
    let selective = id & 0x01 != 0;
    let (mut at, mut flag, mut mask) = (0usize, 0u32, 0u32);
    for e in book.iter_mut() {
        if selective {
            mask >>= 1;
            if mask == 0 {
                let Some(f) = be32(d, at) else { return };
                (flag, mask) = (f, 0x8000_0000);
                at += 4;
            }
        }
        if selective && flag & mask == 0 {
            continue;
        }
        let Some(v) = d.get(at..at + n) else { return };
        at += n;
        let (u, w) = if n == 6 { (v[4] as i8 as i32, v[5] as i8 as i32) } else { (0, 0) };
        for k in 0..4 {
            let y = v[k] as i32;
            e[k] = [clip(y + w * 2), clip(y - u / 2 - w), clip(y + u * 2)];
        }
    }
}

impl Cinepak {
    pub fn new(width: usize, height: usize) -> Cinepak {
        Cinepak { width, height, rgb: vec![0; width * height * 3], strips: Vec::new() }
    }

    fn put(&mut self, x: usize, y: usize, c: [u8; 3]) {
        if x < self.width && y < self.height {
            let o = (y * self.width + x) * 3;
            self.rgb[o..o + 3].copy_from_slice(&c);
        }
    }

    /// Decodifica um quadro sobre o anterior. Dado ruim para no meio, sem panico.
    pub fn decode(&mut self, d: &[u8]) {
        if d.len() < 10 {
            return;
        }
        let flags = d[0];
        let count = be16(d, 8);
        if self.strips.len() < count {
            self.strips.resize(count, Strip::default());
        }
        let mut at = 10;
        let mut y0 = 0;
        for i in 0..count {
            let Some(h) = d.get(at..at + 12) else { return };
            let size = be24(h, 1).saturating_sub(12);
            let (top, bottom) = if be16(h, 4) == 0 { (y0, y0 + be16(h, 8)) } else { (be16(h, 4), be16(h, 8)) };
            at += 12;
            let end = (at + size).min(d.len());
            if i > 0 && flags & 0x01 == 0 {
                let prev = self.strips[i - 1].clone();
                self.strips[i] = prev;
            }
            self.strip(i, &d[at..end], top, bottom);
            at = end;
            y0 = bottom;
        }
    }

    fn strip(&mut self, i: usize, d: &[u8], top: usize, bottom: usize) {
        let mut at = 0;
        while at + 4 <= d.len() {
            let id = d[at];
            let size = be24(d, at + 1).saturating_sub(4);
            let body = &d[at + 4..(at + 4 + size).min(d.len())];
            match id {
                0x20 | 0x21 | 0x24 | 0x25 => codebook(&mut self.strips[i].v4, id, body),
                0x22 | 0x23 | 0x26 | 0x27 => codebook(&mut self.strips[i].v1, id, body),
                0x30..=0x32 => {
                    self.vectors(i, id, body, top, bottom);
                    return;
                }
                _ => {}
            }
            at += 4 + size;
        }
    }

    fn vectors(&mut self, i: usize, id: u8, d: &[u8], top: usize, bottom: usize) {
        let (mut at, mut flag, mut mask) = (0usize, 0u32, 0u32);
        let next_flag = |at: &mut usize, flag: &mut u32, mask: &mut u32| -> bool {
            *mask >>= 1;
            if *mask == 0 {
                let Some(f) = be32(d, *at) else { return false };
                (*flag, *mask) = (f, 0x8000_0000);
                *at += 4;
            }
            true
        };
        let strip = self.strips[i].clone();
        for by in (top..bottom).step_by(4) {
            for bx in (0..self.width).step_by(4) {
                if id & 0x01 != 0 {
                    if !next_flag(&mut at, &mut flag, &mut mask) {
                        return;
                    }
                    if flag & mask == 0 {
                        continue; // bloco igual ao do quadro anterior
                    }
                }
                let v1 = if id & 0x02 != 0 {
                    true
                } else {
                    if !next_flag(&mut at, &mut flag, &mut mask) {
                        return;
                    }
                    flag & mask == 0
                };
                if v1 {
                    let Some(&k) = d.get(at) else { return };
                    at += 1;
                    let e = strip.v1[k as usize];
                    for dy in 0..4 {
                        for dx in 0..4 {
                            self.put(bx + dx, by + dy, e[(dy / 2) * 2 + dx / 2]);
                        }
                    }
                } else {
                    let Some(ks) = d.get(at..at + 4) else { return };
                    at += 4;
                    for (q, &k) in ks.iter().enumerate() {
                        let e = strip.v4[k as usize];
                        let (qx, qy) = (bx + (q & 1) * 2, by + (q >> 1) * 2);
                        for p in 0..4 {
                            self.put(qx + (p & 1), qy + (p >> 1), e[p]);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quadro 4x4 de uma faixa: livro v1 cinza (Y=100) e um bloco v1.
    #[test]
    fn one_v1_block() {
        let mut f = vec![0x00, 0, 0, 0, 0, 4, 0, 4, 0, 1];
        let book: Vec<u8> = vec![0x26, 0, 0, 8, 100, 100, 100, 100];
        let vec = vec![0x32, 0, 0, 5, 0];
        let size = 12 + book.len() + vec.len();
        f.extend([0x10, 0, (size >> 8) as u8, size as u8, 0, 0, 0, 0, 0, 4, 0, 4]);
        f.extend(book);
        f.extend(vec);
        let mut c = Cinepak::new(4, 4);
        c.decode(&f);
        assert!(c.rgb.iter().all(|&v| v == 100), "{:?}", &c.rgb[..12]);
    }
}
