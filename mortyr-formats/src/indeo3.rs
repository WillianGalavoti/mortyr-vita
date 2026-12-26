// SPDX-License-Identifier: GPL-3.0-or-later AND LGPL-2.1-or-later
//! Decodificador Indeo 3 (`IV31`/`IV32`) em Rust puro, para o `Interplay.avi`.
//!
//! Cada plano (Y inteiro, U e V em 1/4) e dividido em celulas por uma arvore
//! binaria. Uma celula copia o quadro anterior (com movimento) ou soma deltas de
//! uma tabela a linha de cima (intra) ou ao quadro anterior (inter). Os pontos
//! tem 7 bits. Dado ruim interrompe o quadro com erro, sem panico.
//!
//! Usa as constantes do FFmpeg (LGPL-2.1-or-later, (c) 2009-2011 Maxim Poliakovski;
//! ver `indeo_tables.rs`), e a saida foi conferida com a dele.

use crate::indeo_tables::DELTAS;
use crate::yuv::yuv410_to_rgb;

/// Largura das faixas da arvore, em blocos de 4 pontos: Y e cores.
const STRIP: [usize; 2] = [40, 10];
const MAX_DEPTH: u32 = 20;

struct Plane {
    width: usize,
    height: usize,
    pitch: usize,
    /// Dois quadros; cada um tem uma linha extra em cima com 0x40 (previsao da borda).
    pixels: [Vec<u8>; 2],
}

impl Plane {
    fn new(width: usize, height: usize) -> Plane {
        let (pitch, rows) = (width.next_multiple_of(16), height.next_multiple_of(4) + 1);
        let mut one = vec![0u8; pitch * rows];
        one[..pitch].fill(0x40);
        Plane { width, height, pitch, pixels: [one.clone(), one] }
    }
}

pub struct Indeo3 {
    pub width: usize,
    pub height: usize,
    /// Quadro atual em RGB (largura x altura x 3).
    pub rgb: Vec<u8>,
    /// Y, U, V.
    planes: [Plane; 3],
    /// Quadro mostrado (0 ou 1).
    shown: usize,
    /// Plano requantizado: pontos de 7 bits por passo (indices 8 a 15).
    requant: [[u8; 128]; 8],
}

/// Celula da arvore, em blocos de 4x4.
#[derive(Clone, Copy)]
struct Cell {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    /// Ja passou da arvore de movimento para a de dados.
    data: bool,
    /// Vetor (y, x) quando a celula vem do quadro anterior.
    motion: Option<(i32, i32)>,
}

fn u16_at(d: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize)
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

fn requant_table() -> [[u8; 128]; 8] {
    const OFFSET: [i32; 8] = [1, 1, 2, -3, -3, 3, 4, 4];
    const DELTA: [i32; 8] = [0, 1, 0, 4, 4, 1, 0, 1];
    let mut t: [[u8; 128]; 8] = std::array::from_fn(|i| {
        let step = i as i32 + 2;
        std::array::from_fn(|j| ((j as i32 + OFFSET[i]) / step * step + DELTA[i]) as u8)
    });
    // Valores que passariam de 127, e dois que o decodificador da Intel trata a parte.
    t[0][127] = 126;
    t[1][119..=120].fill(118);
    t[2][126..=127].fill(124);
    t[6][124..=127].fill(120);
    (t[1][7], t[4][8]) = (10, 10);
    t
}

/// Leitor da arvore: codigos de 2 bits (do bit alto para o baixo) intercalados
/// com bytes de dados, que comecam no byte seguinte ao dos codigos.
struct Tree<'a> {
    d: &'a [u8],
    bit: usize,
    /// Onde estao os proximos bytes de dados, se ja houve algum neste byte.
    data: Option<usize>,
}

impl Tree<'_> {
    fn code(&mut self) -> Option<u8> {
        if self.bit & 7 == 0 {
            if let Some(at) = self.data.take() {
                self.bit = at * 8;
            }
        }
        let b = *self.d.get(self.bit / 8)?;
        let c = b >> (6 - (self.bit & 7)) & 3;
        self.bit += 2;
        Some(c)
    }

    fn data_at(&self) -> usize {
        self.data.unwrap_or(self.bit.div_ceil(8))
    }
}

struct PlaneJob<'a> {
    plane: &'a mut Plane,
    tree: Tree<'a>,
    vectors: &'a [u8],
    strip: usize,
    /// Quadro que esta sendo escrito (0 ou 1); o outro e a referencia.
    dst: usize,
    book_offset: usize,
    alt_quant: &'a [u8],
    requant: &'a [[u8; 128]; 8],
}

/// Metade de `n`, arredondada para um numero par de blocos.
fn half(n: usize) -> usize {
    if n > 2 { (n + 2) / 4 * 2 } else { 1 }
}

impl PlaneJob<'_> {
    /// Le a arvore a partir da celula `c`.
    fn cells(&mut self, mut c: Cell, depth: u32) -> Option<()> {
        if depth == 0 {
            return None;
        }
        loop {
            match self.tree.code()? {
                split @ (0 | 1) => {
                    let mut first = c;
                    if split == 0 {
                        first.h = half(c.h);
                        c.y += first.h;
                        c.h = c.h.checked_sub(first.h)?;
                    } else {
                        first.w = match c.w {
                            w if w > self.strip * 2 => self.strip * 2,
                            w if w > self.strip => self.strip,
                            w => half(w),
                        };
                        c.x += first.w;
                        c.w = c.w.checked_sub(first.w)?;
                    }
                    self.cells(first, depth - 1)?;
                }
                2 if !c.data => (c.motion, c.data) = (None, true),
                2 => {
                    if self.tree.code()? >= 2 {
                        return None;
                    }
                    return self.copy(&c);
                }
                _ if !c.data => {
                    let at = self.tree.data_at();
                    let i = *self.tree.d.get(at)? as usize * 2;
                    let v = self.vectors.get(i..i + 2)?;
                    (c.motion, c.data) = (Some((v[0] as i8 as i32, v[1] as i8 as i32)), true);
                    self.tree.data = Some(at + 1);
                }
                _ => {
                    let at = self.tree.data_at();
                    let used = self.decode(&c, at)?;
                    self.tree.data = Some(at + used);
                    return Some(());
                }
            }
        }
    }

    /// Canto da celula no quadro escrito e na referencia, conferindo os limites.
    fn place(&self, c: &Cell) -> Option<(usize, usize)> {
        let p = &self.plane;
        let at = (c.y * 4 + 1) * p.pitch + c.x * 4;
        let rows = p.pixels[0].len() / p.pitch;
        if c.w == 0 || c.h == 0 || (c.x + c.w) * 4 > p.pitch || (c.y + c.h) * 4 + 1 > rows {
            return None;
        }
        let (my, mx) = c.motion.unwrap_or((0, 0));
        let (x, y) = ((c.x * 4) as i32 + mx, (c.y * 4) as i32 + my);
        if x < 0 || y < 0 || x as usize + c.w * 4 > p.pitch || y as usize + c.h * 4 + 1 > rows {
            return None;
        }
        Some((at, (y as usize + 1) * p.pitch + x as usize))
    }

    fn copy(&mut self, c: &Cell) -> Option<()> {
        let (at, from) = self.place(c)?;
        let (a, b) = self.plane.pixels.split_at_mut(1);
        let (dst, src) = if self.dst == 0 { (&mut a[0], &b[0]) } else { (&mut b[0], &a[0]) };
        for y in 0..c.h * 4 {
            let o = y * self.plane.pitch;
            dst[at + o..at + o + c.w * 4].copy_from_slice(&src[from + o..from + o + c.w * 4]);
        }
        Some(())
    }

    /// Celula com dados; devolve os bytes usados.
    fn decode(&mut self, c: &Cell, start: usize) -> Option<usize> {
        let d = self.tree.d;
        let mut pos = start;
        let mut next = || {
            pos += 1;
            d.get(pos - 1).copied()
        };
        let head = next()?;
        let (mode, book) = (head >> 4, (head & 15) as usize);
        let inter = c.motion.is_some();
        let (at, from) = self.place(c)?;
        let pitch = self.plane.pitch;
        // Livros das linhas pares e impares.
        let books = if mode == 1 || mode == 4 {
            let q = *self.alt_quant.get(book)? as usize;
            [(q & 15) + self.book_offset, (q >> 4) + self.book_offset]
        } else {
            [book + self.book_offset; 2]
        };
        let tables = [DELTAS.get(books[0])?, DELTAS.get(books[1])?];
        if mode >= 10 && inter {
            // A previsao vai primeiro para o lugar; os deltas somam sobre ela.
            self.copy(c)?;
        }
        // Os modos 0 a 4 inter leem do outro quadro; o resto, da linha de cima.
        let from_other = inter && mode < 10;
        let shown = if from_other { self.dst ^ 1 } else { self.dst };
        let above = if from_other { from } else { at - pitch };
        // So conta o livro da celula, sem os alternativos.
        let level = if mode == 1 || mode == 4 { book } else { books[0] };
        if level >= 8 && !(mode >= 10 && inter) {
            let t = &self.requant[level & 7];
            for v in &mut self.plane.pixels[shown][above..above + c.w * 4] {
                *v = t[(*v & 127) as usize];
            }
        }
        let (zx, zy) = match (mode, inter) {
            (0 | 1, _) => (1, 1),
            (3 | 4, false) => (1, 2),
            (10, _) => (2, 2),
            (11, true) => (1, 2),
            _ => return None,
        };
        if c.w % zx != 0 || c.h % zy != 0 {
            return None;
        }
        let wide = 4 * zx;
        // Blocos seguintes que repetem a previsao, e se ficam como estao.
        let (mut repeat, mut skip) = (0u32, false);
        for by in (0..c.h).step_by(zy) {
            for bx in (0..c.w).step_by(zx) {
                let o = by * 4 * pitch + bx * 4;
                let first_row = by == 0;
                let mut b = Block {
                    px: &mut self.plane.pixels,
                    dst: self.dst,
                    src: shown,
                    at: at + o,
                    from: above + o,
                    pitch,
                    wide,
                    zy,
                    image_top: c.y == 0,
                };
                if repeat > 0 {
                    repeat -= 1;
                    if mode <= 4 && (inter || !skip) {
                        b.repeat(0, 4);
                    } else if mode == 10 && !inter {
                        b.repeat_wide(0, 4, first_row);
                    }
                    continue;
                }
                let mut line = 0;
                while line < 4 {
                    let k = if mode <= 4 { line & 1 } else { 1 };
                    let (deltas, quads) = (tables[k].0, tables[k].1 as usize);
                    let code = next()? as usize;
                    if code < 248 {
                        let (mut left, mut right);
                        if code < deltas.len() {
                            (left, right) = (next()? as usize, code);
                        } else {
                            let q = code - deltas.len();
                            (left, right) = (q / quads, q % quads);
                            if books[k] >= 16 {
                                std::mem::swap(&mut left, &mut right);
                            }
                        }
                        let pair = [*deltas.get(left)?, *deltas.get(right)?];
                        let top = first_row && line == 0;
                        match (mode, inter) {
                            (0..=4, _) => b.add(line, pair, top),
                            (10, false) => b.add_wide(line, pair, top),
                            _ => b.add_in_place(line, pair),
                        }
                        line += 1;
                        continue;
                    }
                    let mut lines = 4 - line;
                    let copies = match code {
                        252..=255 => {
                            if code == 252 {
                                (skip, repeat) = (false, 1);
                            } else {
                                lines = (257 - code).checked_sub(line).filter(|n| *n > 0)?;
                            }
                            if code == 252 {
                                lines = 4 - line;
                            }
                            true
                        }
                        251 => {
                            let n = next()?;
                            repeat = u32::from(n & 0x1F).checked_sub(1)?;
                            if n >= 64 {
                                return None;
                            }
                            skip = n & 0x20 != 0;
                            inter || !skip
                        }
                        249 | 250 => {
                            if line != 0 {
                                return None;
                            }
                            if code == 249 {
                                (skip, repeat) = (true, 1);
                            }
                            inter
                        }
                        _ => return None,
                    };
                    if copies && mode <= 4 {
                        b.repeat(line, lines);
                    } else if copies && mode == 10 && !inter {
                        b.repeat_wide(line, lines, first_row);
                    }
                    line += lines;
                }
            }
        }
        Some(pos - start)
    }
}

/// Um bloco sendo escrito: 4 linhas de codigo, cada uma com `zy` linhas de pontos.
struct Block<'a> {
    px: &'a mut [Vec<u8>; 2],
    dst: usize,
    src: usize,
    at: usize,
    from: usize,
    pitch: usize,
    wide: usize,
    zy: usize,
    /// A celula encosta no alto da imagem.
    image_top: bool,
}

impl Block<'_> {
    fn read<const N: usize>(&self, frame: usize, at: usize) -> [u8; N] {
        self.px[frame][at..at + N].try_into().unwrap()
    }

    fn write(&mut self, at: usize, v: &[u8]) {
        self.px[self.dst][at..at + v.len()].copy_from_slice(v);
    }

    /// Linhas iguais a previsao (a de cima, ou as do quadro anterior).
    fn repeat(&mut self, line: usize, lines: usize) {
        for y in line * self.zy..(line + lines) * self.zy {
            let v: [u8; 4] = self.read(self.src, self.from + y * self.pitch);
            self.write(self.at + y * self.pitch, &v);
        }
    }

    /// O mesmo no modo 10 intra (8 pontos): na primeira linha da celula os pontos
    /// sao dobrados.
    fn repeat_wide(&mut self, line: usize, lines: usize, first_row: bool) {
        let from = self.from + line * 2 * self.pitch;
        let at = self.at + line * 2 * self.pitch;
        let above: [u8; 8] = self.read(self.src, from);
        let top = first_row && line == 0;
        let v = if top { std::array::from_fn(|i| above[i & !1]) } else { above };
        for y in usize::from(top)..lines * 2 {
            self.write(at + y * self.pitch, &v);
        }
        if top {
            self.average(at, &above, &v);
        }
    }

    fn average(&mut self, at: usize, a: &[u8], b: &[u8]) {
        for i in 0..a.len() {
            self.px[self.dst][at + i] = ((a[i] as u16 + b[i] as u16) / 2) as u8 & 0x7F;
        }
    }

    fn add(&mut self, line: usize, pair: [i16; 2], top: bool) {
        let o = line * self.zy * self.pitch;
        let above: [u8; 4] = self.read(self.src, self.from + o);
        let v = add2(above, pair);
        let last = self.at + o + (self.zy - 1) * self.pitch;
        self.write(last, &v);
        if self.zy == 2 {
            self.between(self.at + o, &above, &v, top);
        }
    }

    fn add_wide(&mut self, line: usize, pair: [i16; 2], top: bool) {
        let o = line * 2 * self.pitch;
        let above: [u8; 8] = self.read(self.src, self.from + o);
        let base: [u8; 8] = if top { std::array::from_fn(|i| above[i & !1]) } else { above };
        let v = add4(base, pair);
        self.write(self.at + o + self.pitch, &v);
        self.between(self.at + o, &above, &v, top);
    }

    /// A linha que nao vem no codigo: media das vizinhas, ou copia no alto da imagem.
    fn between(&mut self, at: usize, above: &[u8], below: &[u8], top: bool) {
        if top && self.image_top {
            self.write(at, below);
        } else {
            self.average(at, above, below);
        }
    }

    /// Modos 10 e 11 inter: a previsao ja esta no lugar.
    fn add_in_place(&mut self, line: usize, pair: [i16; 2]) {
        for y in 0..2 {
            let at = self.at + (line * 2 + y) * self.pitch;
            if self.wide == 8 {
                let v = add4(self.read(self.dst, at), pair);
                self.write(at, &v);
            } else {
                let v = add2(self.read(self.dst, at), pair);
                self.write(at, &v);
            }
        }
    }
}

/// Soma um par de deltas a cada dois pontos, com o "vai um" do original.
fn add2(v: [u8; 4], pair: [i16; 2]) -> [u8; 4] {
    let mut out = [0; 4];
    for k in 0..2 {
        let n = u16::from_le_bytes([v[k * 2], v[k * 2 + 1]]).wrapping_add(pair[k] as u16) & 0x7F7F;
        out[k * 2..k * 2 + 2].copy_from_slice(&n.to_le_bytes());
    }
    out
}

/// O mesmo com os pontos dobrados na horizontal.
fn add4(v: [u8; 8], pair: [i16; 2]) -> [u8; 8] {
    let mut out = [0; 8];
    for k in 0..2 {
        let low = pair[k] as i8 as i32;
        let high = (pair[k] as i32 - low) >> 8;
        let delta = high.wrapping_mul(0x0101_0000).wrapping_add(low.wrapping_mul(0x0101));
        let n = u32::from_le_bytes(v[k * 4..k * 4 + 4].try_into().unwrap()).wrapping_add(delta as u32) & 0x7F7F_7F7F;
        out[k * 4..k * 4 + 4].copy_from_slice(&n.to_le_bytes());
    }
    out
}

impl Indeo3 {
    pub fn new(width: usize, height: usize) -> Indeo3 {
        let (cw, ch) = (width.div_ceil(4).next_multiple_of(4), height.div_ceil(4).next_multiple_of(4));
        Indeo3 {
            width,
            height,
            rgb: vec![0; width * height * 3],
            planes: [Plane::new(width, height), Plane::new(cw, ch), Plane::new(cw, ch)],
            shown: 0,
            requant: requant_table(),
        }
    }

    /// Decodifica um quadro sobre o anterior. Erro = quadro estragado; a imagem
    /// fica como estava.
    pub fn decode(&mut self, d: &[u8]) -> Result<(), String> {
        self.frame(d).ok_or_else(|| "quadro Indeo 3 estragado".into())
    }

    fn frame(&mut self, d: &[u8]) -> Option<()> {
        let words = [u32_at(d, 0)?, u32_at(d, 4)?, u32_at(d, 8)?, u32_at(d, 12)?];
        if words.iter().fold(0, |a, b| a ^ b) != u32::from_be_bytes(*b"FRMH") {
            return None;
        }
        let h = &d[16..];
        let flags = u16_at(h, 2)?;
        let bits = u32_at(h, 4)?;
        // Quadro so de sincronia: repete o anterior.
        if bits == 0x80 {
            return Some(());
        }
        let (height, width) = (u16_at(h, 12)?, u16_at(h, 14)?);
        if u16_at(h, 0)? != 32 || (width, height) != (self.width, self.height) {
            return None;
        }
        let dst = flags >> 9 & 1;
        let alt_quant = h.get(32..48)?;
        // No cabecalho a ordem e Y, V, U.
        for (plane, at) in [(0, 16), (1, 24), (2, 20)] {
            let start = u32_at(h, at)? as usize;
            let body = h.get(start..)?;
            let count = u32_at(body, 0)? as usize;
            if count > 256 {
                return None;
            }
            let p = &mut self.planes[plane];
            let cell = Cell { x: 0, y: 0, w: p.width.div_ceil(4), h: p.height.div_ceil(4), data: false, motion: None };
            let mut job = PlaneJob {
                plane: p,
                tree: Tree { d: body.get(4 + count * 2..)?, bit: 0, data: None },
                vectors: &body[4..4 + count * 2],
                strip: STRIP[usize::from(plane > 0)],
                dst,
                book_offset: h[8] as usize,
                alt_quant,
                requant: &self.requant,
            };
            job.cells(cell, MAX_DEPTH)?;
        }
        self.shown = dst;
        let [y, u, v] = std::array::from_fn(|i| {
            let p = &self.planes[i];
            (&p.pixels[dst][p.pitch..], p.pitch)
        });
        yuv410_to_rgb(&mut self.rgb, self.width, self.height, y, u, v, 1);
        Some(())
    }

    /// Planos Y, U, V do quadro mostrado, em 8 bits (testes).
    #[doc(hidden)]
    pub fn planes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, p) in self.planes.iter().enumerate() {
            let (w, h) = if i == 0 { (self.width, self.height) } else { (self.width.div_ceil(4), self.height.div_ceil(4)) };
            for y in 0..h {
                let o = (y + 1) * p.pitch;
                out.extend(p.pixels[self.shown][o..o + w].iter().map(|v| (v & 0x7F) << 1));
            }
        }
        out
    }
}
