// SPDX-License-Identifier: GPL-3.0-or-later AND LGPL-2.1-or-later
//! Decodificador Indeo 5 (`IV50`) em Rust puro, para `INTRO.AVI` e `OUTRO.AVI`.
//!
//! Cada plano (Y inteiro, U e V em 1/4) tem uma ou quatro bandas de uma wavelet
//! 5/3; cada banda e dividida em ladrilhos, macroblocos e blocos com transformada
//! inclinada ("slant"), quantizacao e movimento sobre um quadro anterior.
//! Dado ruim interrompe o quadro com erro, sem panico.
//!
//! Usa as constantes do FFmpeg (LGPL-2.1-or-later, (c) 2009-2011 Maxim Poliakovski;
//! ver `indeo_tables.rs`), e a saida foi conferida com a dele.

use crate::indeo_tables::*;
use crate::yuv::yuv410_to_rgb;

type Res<T> = Result<T, String>;

fn bad<T>(what: &str) -> Res<T> {
    Err(format!("quadro Indeo 5 estragado: {what}"))
}

/// Bits do menos para o mais significativo de cada byte.
struct Bits<'a> {
    d: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn get(&mut self, n: u32) -> Res<u32> {
        if self.at + n as usize > self.d.len() * 8 {
            return bad("acabaram os bits");
        }
        let mut v = 0u64;
        let first = self.at / 8;
        for (i, b) in self.d[first..].iter().take(5).enumerate() {
            v |= (*b as u64) << (8 * i);
        }
        let v = v >> (self.at & 7) & ((1u64 << n) - 1);
        self.at += n as usize;
        Ok(v as u32)
    }

    fn flag(&mut self) -> Res<bool> {
        Ok(self.get(1)? != 0)
    }

    fn align(&mut self) {
        self.at = self.at.next_multiple_of(8);
    }

    /// Blocos de tamanho e bytes, ate um tamanho zero.
    fn skip_extension(&mut self) -> Res<()> {
        loop {
            let n = self.get(8)?;
            if n == 0 {
                return Ok(());
            }
            for _ in 0..n {
                self.get(8)?;
            }
        }
    }
}

/// Livro de codigos: a linha vem em unario (uns ate um zero; a ultima linha nao
/// tem o zero) e a posicao nela em `extra` bits, do mais para o menos significativo.
#[derive(Clone, PartialEq)]
struct Codes {
    extra: Vec<u8>,
}

impl Codes {
    fn read(b: &mut Bits, present: bool, ready: &[&[u8]; 8]) -> Res<Codes> {
        let n = if present { b.get(3)? as usize } else { 7 };
        if n < 7 || !present {
            return Ok(Codes { extra: ready[n].to_vec() });
        }
        let rows = b.get(4)?;
        if rows == 0 {
            return bad("livro de codigos vazio");
        }
        Ok(Codes { extra: (0..rows).map(|_| b.get(4).map(|v| v as u8)).collect::<Res<_>>()? })
    }

    fn next(&self, b: &mut Bits) -> Res<u32> {
        let mut base = 0u32;
        for (row, &x) in self.extra.iter().enumerate() {
            if row + 1 < self.extra.len() && b.flag()? {
                base += 1 << x;
                continue;
            }
            let mut v = 0;
            for _ in 0..x {
                v = v << 1 | b.get(1)?;
            }
            // So existem 256 codigos.
            return if base + v < 256 { Ok(base + v) } else { bad("codigo fora do livro") };
        }
        bad("codigo fora do livro")
    }
}

/// 0, 1, -1, 2, -2...
fn signed(v: u32) -> i32 {
    let half = (v >> 1) as i32;
    if v & 1 != 0 { half + 1 } else { -half }
}

#[derive(Clone, Copy, Default)]
struct Macroblock {
    x: usize,
    y: usize,
    /// Previsto do quadro de referencia.
    inter: bool,
    /// Blocos com coeficientes, um bit por bloco.
    coded: u32,
    quant: i32,
    mv: [i32; 2],
}

#[derive(Default)]
struct Tile {
    x: usize,
    y: usize,
    w: usize,
    blocks: Vec<Macroblock>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Transform {
    #[default]
    Slant8,
    Rows8,
    Columns8,
    None8,
    Slant4,
}

#[derive(Default)]
struct Band {
    w: usize,
    h: usize,
    pitch: usize,
    /// Quadros: dois em alternancia e um para os bidirecionais.
    frames: [Vec<i16>; 3],
    tiles: Vec<Tile>,
    half_pixel: bool,
    mb: usize,
    block: usize,
    transform: Transform,
    /// Matriz de quantizacao (0 a 4; o 4x4 so tem uma).
    matrix: usize,
}

#[derive(Default)]
struct Plane {
    w: usize,
    h: usize,
    bands: Vec<Band>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Kind {
    #[default]
    Intra,
    Inter,
    /// Bidirecional: guarda-se num quadro a parte.
    Scalable,
    /// Ninguem se refere a ele.
    Loose,
    Null,
}

pub struct Indeo5 {
    pub width: usize,
    pub height: usize,
    /// Quadro atual em RGB (largura x altura x 3).
    pub rgb: Vec<u8>,
    planes: [Plane; 3],
    /// Bandas de Y e de cor e lado do ladrilho.
    layout: Option<(usize, usize, usize)>,
    kind: Kind,
    flags: u32,
    codes: Codes,
    switch: usize,
    dst: usize,
    reference: usize,
    second: usize,
    scalable_run: bool,
    /// Planos do ultimo quadro, em 8 bits.
    out: [Vec<u8>; 3],
}

impl Indeo5 {
    pub fn new(width: usize, height: usize) -> Indeo5 {
        let chroma = width.div_ceil(4) * height.div_ceil(4);
        Indeo5 {
            width,
            height,
            rgb: vec![0; width * height * 3],
            planes: Default::default(),
            layout: None,
            kind: Kind::Intra,
            flags: 0,
            codes: Codes { extra: MB_CODES[7].to_vec() },
            switch: 0,
            dst: 0,
            reference: 1,
            second: 2,
            scalable_run: false,
            out: [vec![16; width * height], vec![128; chroma], vec![128; chroma]],
        }
    }

    /// Decodifica um quadro. Erro = quadro estragado; a imagem fica como estava.
    /// Sem bytes = repete o anterior.
    pub fn decode(&mut self, d: &[u8]) -> Res<()> {
        if d.is_empty() {
            return Ok(());
        }
        let mut b = Bits { d, at: 0 };
        let last = self.kind;
        self.picture_header(&mut b)?;
        self.choose_buffers(last);
        if self.kind == Kind::Null {
            return Ok(());
        }
        for p in 0..3 {
            for n in 0..self.planes[p].bands.len() {
                self.band(&mut b, p, n)?;
            }
        }
        let y = &self.planes[0];
        if y.bands.len() > 1 {
            recompose(y, self.dst, &mut self.out[0], self.width);
        } else {
            output(&y.bands[0], self.dst, &mut self.out[0], y.w, y.h);
        }
        // No arquivo a ordem e Y, V, U.
        for (plane, out) in [(2, 1), (1, 2)] {
            let p = &self.planes[plane];
            output(&p.bands[0], self.dst, &mut self.out[out], p.w, p.h);
        }
        let c = self.width.div_ceil(4);
        let [y, u, v] = &self.out;
        yuv410_to_rgb(&mut self.rgb, self.width, self.height, (y, self.width), (u, c), (v, c), 0);
        Ok(())
    }

    /// Planos Y, U, V do ultimo quadro, emendados (testes).
    #[doc(hidden)]
    pub fn planes(&self) -> Vec<u8> {
        self.out.concat()
    }

    fn picture_header(&mut self, b: &mut Bits) -> Res<()> {
        if b.get(5)? != 0x1F {
            return bad("sem marca de inicio");
        }
        let kind = match b.get(3)? {
            0 => Kind::Intra,
            1 => Kind::Inter,
            2 => Kind::Scalable,
            3 => Kind::Loose,
            4 => Kind::Null,
            _ => return bad("tipo de quadro"),
        };
        b.get(8)?; // numero do quadro
        if kind == Kind::Intra {
            self.group_header(b)?;
        }
        if self.layout.is_none() {
            return bad("falta o quadro inicial");
        }
        if kind != Kind::Null {
            self.flags = b.get(8)?;
            if self.flags & 1 != 0 {
                b.get(24)?;
            }
            if self.flags & 0x10 != 0 {
                b.get(16)?;
            }
            if self.flags & 0x20 != 0 {
                b.skip_extension()?;
            }
            self.codes = Codes::read(b, self.flags & 0x40 != 0, &MB_CODES)?;
            b.get(3)?;
        }
        b.align();
        self.kind = kind;
        Ok(())
    }

    fn group_header(&mut self, b: &mut Bits) -> Res<()> {
        let flags = b.get(8)?;
        if flags & 1 != 0 {
            b.get(16)?;
        }
        if flags & 0x20 != 0 {
            b.get(32)?;
        }
        let tile = if flags & 0x40 != 0 { 64 << b.get(2)? } else { 0 };
        if tile > 256 {
            return bad("lado do ladrilho");
        }
        let luma = b.get(2)? as usize * 3 + 1;
        let chroma = b.get(1)? as usize * 3 + 1;
        if !matches!((luma, chroma), (1, 1) | (4, 1)) {
            return bad("divisao em bandas sem suporte");
        }
        let size = b.get(4)? as usize;
        let (w, h) = if size == 15 {
            let h = b.get(13)? as usize;
            (b.get(13)? as usize, h)
        } else {
            (PICTURE_SIZES[size * 2] as usize * 4, PICTURE_SIZES[size * 2 + 1] as usize * 4)
        };
        if (w, h) != (self.width, self.height) || flags & 2 != 0 {
            return bad("tamanho ou formato de cor");
        }
        let fresh = self.layout != Some((luma, chroma, tile));
        if fresh {
            self.planes = std::array::from_fn(|p| {
                let (w, h) = if p == 0 { (w, h) } else { (w.div_ceil(4), h.div_ceil(4)) };
                let count = if p == 0 { luma } else { chroma };
                let (bw, bh) = if count == 1 { (w, h) } else { (w.div_ceil(2), h.div_ceil(2)) };
                let align = if p == 0 { 16 } else { 8 };
                let (pitch, rows) = (bw.next_multiple_of(align), bh.next_multiple_of(align));
                let band = || Band {
                    w: bw,
                    h: bh,
                    pitch,
                    frames: std::array::from_fn(|_| vec![0; pitch * rows]),
                    ..Default::default()
                };
                Plane { w, h, bands: (0..count).map(|_| band()).collect() }
            });
        }
        let mut changed = fresh;
        for p in 0..2 {
            for n in 0..self.planes[p].bands.len() {
                let half_pixel = b.flag()?;
                let single = b.flag()?;
                let block = 8 >> b.get(1)?;
                let mb = if single { block } else { block * 2 };
                if b.flag()? {
                    return bad("transformada desconhecida");
                }
                let transform = match (p, n) {
                    (0, 0) => Transform::Slant8,
                    (0, 1) => Transform::Rows8,
                    (0, 2) => Transform::Columns8,
                    (0, _) => Transform::None8,
                    _ => Transform::Slant4,
                };
                if block != if transform == Transform::Slant4 { 4 } else { 8 } {
                    return bad("tamanho do bloco");
                }
                let matrix = if luma > 1 { n + 1 } else { 0 };
                if b.get(2)? != 0 {
                    return bad("fim da banda");
                }
                for q in if p == 0 { 0..1 } else { 1..3 } {
                    let band = &mut self.planes[q].bands[n];
                    changed |= (band.mb, band.block) != (mb, block);
                    (band.half_pixel, band.mb, band.block) = (half_pixel, mb, block);
                    (band.transform, band.matrix) = (transform, matrix);
                }
            }
        }
        if changed {
            self.make_tiles(tile)?;
        }
        self.layout = Some((luma, chroma, tile));
        if flags & 8 != 0 {
            if b.get(3)? != 0 {
                return bad("bits de alinhamento");
            }
            if b.flag()? {
                b.get(24)?; // cor transparente
            }
        }
        b.align();
        b.get(23)?;
        if b.flag()? {
            while b.get(16)? & 0x8000 != 0 {}
        }
        b.align();
        Ok(())
    }

    fn make_tiles(&mut self, side: usize) -> Res<()> {
        let mut main: Vec<usize> = Vec::new();
        for (p, plane) in self.planes.iter_mut().enumerate() {
            let split = plane.bands.len() == 4;
            let (mut tw, mut th) = if side == 0 { (self.width, self.height) } else { (side, side) };
            if p > 0 {
                (tw, th) = (tw.div_ceil(4), th.div_ceil(4));
            } else if split {
                (tw, th) = (tw.div_ceil(2), th.div_ceil(2));
            }
            for (n, band) in plane.bands.iter_mut().enumerate() {
                band.tiles.clear();
                for y in (0..band.h).step_by(th) {
                    for x in (0..band.w).step_by(tw) {
                        let (w, h) = (tw.min(band.w - x), th.min(band.h - y));
                        let count = w.div_ceil(band.mb) * h.div_ceil(band.mb);
                        band.tiles.push(Tile { x, y, w, blocks: vec![Macroblock::default(); count] });
                    }
                }
                // As outras bandas herdam dos macroblocos da primeira, um a um.
                let counts: Vec<usize> = band.tiles.iter().map(|t| t.blocks.len()).collect();
                if p == 0 && n == 0 {
                    main = counts;
                } else if counts != main {
                    return bad("ladrilhos das bandas nao combinam");
                }
            }
        }
        Ok(())
    }

    fn choose_buffers(&mut self, last: Kind) {
        match last {
            Kind::Intra | Kind::Inter => {
                self.switch ^= 1;
                (self.dst, self.reference) = (self.switch, self.switch ^ 1);
            }
            Kind::Scalable => {
                if !self.scalable_run {
                    (self.second, self.scalable_run) = (2, true);
                }
                std::mem::swap(&mut self.dst, &mut self.second);
                self.reference = self.second;
            }
            Kind::Loose | Kind::Null => {}
        }
        if self.kind == Kind::Intra {
            self.switch = 0;
        }
        if matches!(self.kind, Kind::Intra | Kind::Inter) {
            self.scalable_run = false;
            (self.dst, self.reference) = (self.switch, self.switch ^ 1);
        }
    }

    fn band(&mut self, b: &mut Bits, p: usize, n: usize) -> Res<()> {
        let flags = b.get(8)?;
        if flags & 1 != 0 {
            return bad("banda vazia");
        }
        if self.flags & 0x80 != 0 {
            b.get(24)?;
        }
        let main = p == 0 && n == 0;
        let has_quant = flags & 4 != 0;
        let mut info = BandInfo {
            inherit_mv: flags & 2 != 0,
            inherit_quant: flags & 8 != 0 || !has_quant,
            has_quant,
            main,
            quant: 0,
            runs: &RUN_VALUE[8],
            swaps: Vec::new(),
            codes: Codes { extra: Vec::new() },
            mb_codes: self.codes.clone(),
            intra_frame: self.kind == Kind::Intra,
            // Ate os macroblocos vazios da banda principal trazem quantizacao.
            quant_always: main && self.flags & 8 != 0,
            scale: 0,
        };
        if main && (info.inherit_mv || has_quant && info.inherit_quant) {
            return bad("a banda principal nao tem de quem herdar");
        }
        if flags & 0x10 != 0 {
            let count = b.get(8)?;
            if count > 61 {
                return bad("correcoes demais");
            }
            for _ in 0..count {
                info.swaps.push((b.get(8)? as u8, b.get(8)? as u8));
            }
        }
        if flags & 0x40 != 0 {
            info.runs = &RUN_VALUE[b.get(3)? as usize];
        }
        info.codes = Codes::read(b, flags & 0x80 != 0, &BLOCK_CODES)?;
        if b.flag()? {
            b.get(16)?;
        }
        info.quant = b.get(5)? as i32;
        if flags & 0x20 != 0 {
            b.align();
            b.skip_extension()?;
        }
        b.align();

        // Tabela de saltos com as trocas deste quadro.
        let r = info.runs;
        let mut runs = Runs { end: r.end, escape: r.escape, run: r.run, value: r.value };
        for &(i, j) in &info.swaps {
            runs.run.swap(i as usize, j as usize);
            runs.value.swap(i as usize, j as usize);
            for code in [&mut runs.end, &mut runs.escape] {
                if *code == i || *code == j {
                    *code ^= i ^ j;
                }
            }
        }
        info.scale = (self.planes[0].bands[0].mb >> 3) as i32 - (self.planes[p].bands[n].mb >> 3) as i32;
        let mut band = std::mem::take(&mut self.planes[p].bands[n]);
        let result = self.tiles(b, &mut band, &info, &runs);
        self.planes[p].bands[n] = band;
        b.align();
        result
    }

    fn tiles(&self, b: &mut Bits, band: &mut Band, info: &BandInfo, runs: &Runs) -> Res<()> {
        let mut start = b.at;
        let mut target = std::mem::take(&mut band.frames[self.dst]);
        let mut tiles = std::mem::take(&mut band.tiles);
        let mut result = Ok(());
        for (i, t) in tiles.iter_mut().enumerate() {
            let main = if info.main { None } else { self.planes[0].bands[0].tiles.get(i).map(|t| t.blocks.as_slice()) };
            let source = &band.frames[self.reference];
            result = tile(b, band, t, main, info, runs, source, &mut target, &mut start);
            if result.is_err() {
                break;
            }
        }
        band.tiles = tiles;
        band.frames[self.dst] = target;
        result
    }
}

struct BandInfo {
    inherit_mv: bool,
    inherit_quant: bool,
    has_quant: bool,
    main: bool,
    quant: i32,
    runs: &'static RunValue,
    swaps: Vec<(u8, u8)>,
    codes: Codes,
    mb_codes: Codes,
    intra_frame: bool,
    quant_always: bool,
    /// Deslocamento dos vetores herdados da banda principal.
    scale: i32,
}

struct Runs {
    end: u8,
    escape: u8,
    run: [u8; 256],
    value: [i8; 256],
}

/// Vetor da banda principal na escala desta.
fn scale_mv(mv: [i32; 2], scale: i32) -> [i32; 2] {
    if scale == 0 { mv } else { mv.map(|v| (v + i32::from(v > 0) + (scale - 1)) >> scale) }
}

#[allow(clippy::too_many_arguments)]
fn tile(
    b: &mut Bits,
    band: &Band,
    t: &mut Tile,
    main: Option<&[Macroblock]>,
    info: &BandInfo,
    runs: &Runs,
    source: &[i16],
    target: &mut [i16],
    start: &mut usize,
) -> Res<()> {
    let empty = b.flag()?;
    let across = t.w.div_ceil(band.mb);
    for (i, m) in t.blocks.iter_mut().enumerate() {
        (m.x, m.y) = (t.x + i % across * band.mb, t.y + i / across * band.mb);
    }
    let from = |i: usize| main.map(|m| m[i]);
    if empty {
        for (i, m) in t.blocks.iter_mut().enumerate() {
            (m.inter, m.coded) = (true, 0);
            if !info.has_quant && info.main {
                (m.quant, m.mv) = (info.quant, [0; 2]);
            }
            if let Some(r) = from(i) {
                if info.inherit_quant {
                    m.quant = r.quant;
                }
                if info.inherit_mv {
                    m.mv = scale_mv(r.mv, info.scale);
                }
            }
        }
        for m in &t.blocks {
            let mv = if info.inherit_mv { m.mv } else { [0; 2] };
            for k in 0..(band.mb / band.block).pow(2) {
                let at = block_at(band, m, k);
                motion(band, source, target, at, mv, None)?;
            }
        }
        return Ok(());
    }
    let mut size = 0;
    if b.flag()? {
        size = b.get(8)?;
        if size == 255 {
            size = b.get(24)?;
        }
    }
    b.align();
    if size == 0 {
        return bad("ladrilho sem tamanho");
    }

    let mut mv = [0i32; 2];
    for (i, m) in t.blocks.iter_mut().enumerate() {
        let r = from(i);
        let inherited = r.filter(|_| info.inherit_mv);
        (m.quant, m.coded) = (0, 0);
        if b.flag()? {
            if info.intra_frame {
                return bad("macrobloco vazio em quadro inteiro");
            }
            m.inter = true;
            if info.quant_always {
                m.quant = signed(info.mb_codes.next(b)?);
            }
            m.mv = inherited.map_or([0; 2], |r| scale_mv(r.mv, info.scale));
            continue;
        }
        m.inter = match inherited {
            Some(r) => r.inter,
            None => !info.intra_frame && b.flag()?,
        };
        m.coded = b.get(if band.mb == band.block { 1 } else { 4 })?;
        if info.has_quant {
            if info.inherit_quant {
                m.quant = r.map_or(0, |r| r.quant);
            } else if m.coded != 0 || info.quant_always {
                m.quant = signed(info.mb_codes.next(b)?);
            }
        }
        m.mv = [0; 2];
        if m.inter {
            m.mv = match inherited {
                Some(r) => scale_mv(r.mv, info.scale),
                None => {
                    mv[1] += signed(info.mb_codes.next(b)?);
                    mv[0] += signed(info.mb_codes.next(b)?);
                    mv
                }
            };
        }
    }
    b.align();

    let mut dc = 0;
    let small = band.block == 4;
    let k = band.matrix;
    for m in &t.blocks {
        let level = (info.quant + m.quant).clamp(0, 23) as usize;
        let (matrix, scale): (&[u16], u8) = match (small, m.inter) {
            (false, false) => (&QUANT_8X8_INTRA[k * 64..], SCALE_8X8_INTRA[k * 24 + level]),
            (false, true) => (&QUANT_8X8_INTER[k * 64..], SCALE_8X8_INTER[k * 24 + level]),
            (true, false) => (&QUANT_4X4_INTRA, SCALE_4X4_INTRA[level]),
            (true, true) => (&QUANT_4X4_INTER, SCALE_4X4_INTER[level]),
        };
        for k in 0..(band.mb / band.block).pow(2) {
            let at = block_at(band, m, k);
            let mut out = [0i16; 64];
            if m.coded >> k & 1 != 0 {
                coefficients(b, band, &info.codes, runs, matrix, scale as i32, (!m.inter).then_some(&mut dc), &mut out)?;
            } else if !m.inter {
                flat(band.transform, dc, &mut out);
            }
            if m.inter {
                let delta = (m.coded >> k & 1 != 0).then_some(&out);
                motion(band, source, target, at, m.mv, delta)?;
            } else {
                for y in 0..band.block {
                    let o = at + y * band.pitch;
                    target[o..o + band.block].copy_from_slice(&out[y * band.block..(y + 1) * band.block]);
                }
            }
        }
    }
    b.align();
    if (b.at - *start) / 8 != size as usize {
        return bad("tamanho do ladrilho");
    }
    *start = b.at;
    Ok(())
}

fn block_at(band: &Band, m: &Macroblock, k: usize) -> usize {
    (m.y + (k >> 1) * band.block) * band.pitch + m.x + (k & 1) * band.block
}

/// Copia o bloco do quadro de referencia, com meio ponto, e soma `delta`.
fn motion(band: &Band, source: &[i16], target: &mut [i16], at: usize, mv: [i32; 2], delta: Option<&[i16; 64]>) -> Res<()> {
    let n = band.block;
    let (mut x, mut y) = (mv[0], mv[1]);
    let (mut hx, mut hy) = (0, 0);
    if band.half_pixel {
        (hx, hy) = ((x & 1) as usize, (y & 1) as usize);
        (x, y) = (x >> 1, y >> 1);
    }
    let from = at as i64 + y as i64 * band.pitch as i64 + x as i64;
    let last = from + ((n - 1 + hy) * band.pitch + n - 1 + hx) as i64;
    if from < 0 || last >= source.len() as i64 {
        return bad("movimento para fora do quadro");
    }
    let from = from as usize;
    for row in 0..n {
        for col in 0..n {
            let s = from + row * band.pitch + col;
            let g = |dx: usize, dy: usize| source[s + dy * band.pitch + dx] as i32;
            let v = match (hx, hy) {
                (0, 0) => g(0, 0),
                (1, 0) => (g(0, 0) + g(1, 0)) >> 1,
                (0, _) => (g(0, 0) + g(0, 1)) >> 1,
                _ => (g(0, 0) + g(1, 0) + g(0, 1) + g(1, 1) + 2) >> 2,
            };
            target[at + row * band.pitch + col] = (v + delta.map_or(0, |d| d[row * n + col] as i32)) as i16;
        }
    }
    Ok(())
}

/// Le e reconstroi um bloco com coeficientes. `dc` = nivel medio acumulado dos
/// blocos sem previsao.
#[allow(clippy::too_many_arguments)]
fn coefficients(
    b: &mut Bits,
    band: &Band,
    codes: &Codes,
    runs: &Runs,
    matrix: &[u16],
    scale: i32,
    dc: Option<&mut i32>,
    out: &mut [i16; 64],
) -> Res<()> {
    let n = band.block;
    let count = n * n;
    let mut c = [0i32; 64];
    let mut at = -1i32;
    loop {
        let code = codes.next(b)? as u8;
        if code == runs.end {
            break;
        }
        let (run, value) = if code == runs.escape {
            let run = codes.next(b)? + 1;
            let low = codes.next(b)?;
            let high = codes.next(b)?;
            (run as i32, signed(high << 6 | low))
        } else {
            (runs.run[code as usize] as i32, runs.value[code as usize] as i32)
        };
        at += run;
        if at < 0 || at as usize >= count {
            return bad("coeficiente fora do bloco");
        }
        let i = at as usize;
        let pos = match band.transform {
            Transform::Slant8 => ZIGZAG[i] as usize,
            // Coluna por coluna.
            Transform::Rows8 => i % 8 * 8 + i / 8,
            Transform::Columns8 | Transform::None8 => i,
            Transform::Slant4 => DIRECT_4X4[i] as usize,
        };
        let q = (matrix[pos] as i32 * scale) >> 9;
        c[pos] = if q > 1 { value * q + value.signum() * (((q ^ 1) - 1) >> 1) } else { value };
    }
    if let Some(dc) = dc.filter(|_| matches!(band.transform, Transform::Slant8 | Transform::Slant4)) {
        *dc += c[0];
        c[0] = *dc;
    }
    let get = |c: &[i32; 64], first: usize, step: usize| -> [i32; 8] { std::array::from_fn(|k| c[first + k * step]) };
    let round = |v: i32| (v + 1) >> 1;
    match band.transform {
        Transform::Slant8 => {
            for x in 0..8 {
                for (y, v) in slant8(get(&c, x, 8)).into_iter().enumerate() {
                    c[y * 8 + x] = v;
                }
            }
            for y in 0..8 {
                for (x, v) in slant8(get(&c, y * 8, 1)).into_iter().enumerate() {
                    c[y * 8 + x] = round(v);
                }
            }
        }
        Transform::Rows8 => {
            for y in 0..8 {
                for (x, v) in slant8(get(&c, y * 8, 1)).into_iter().enumerate() {
                    c[y * 8 + x] = round(v);
                }
            }
        }
        Transform::Columns8 => {
            for x in 0..8 {
                for (y, v) in slant8(get(&c, x, 8)).into_iter().enumerate() {
                    c[y * 8 + x] = round(v);
                }
            }
        }
        Transform::None8 => {}
        Transform::Slant4 => {
            for x in 0..4 {
                for (y, v) in slant4(std::array::from_fn(|k| c[x + k * 4])).into_iter().enumerate() {
                    c[y * 4 + x] = v;
                }
            }
            for y in 0..4 {
                for (x, v) in slant4(std::array::from_fn(|k| c[y * 4 + k])).into_iter().enumerate() {
                    c[y * 4 + x] = round(v);
                }
            }
        }
    }
    for (o, v) in out.iter_mut().zip(c) {
        *o = v as i16;
    }
    Ok(())
}

/// Bloco sem coeficientes: so o nivel medio.
fn flat(t: Transform, dc: i32, out: &mut [i16; 64]) {
    let v = ((dc + 1) >> 1) as i16;
    match t {
        Transform::Slant8 | Transform::Slant4 => out.fill(v),
        Transform::Rows8 => out[..8].fill(v),
        Transform::Columns8 => (0..8).for_each(|y| out[y * 8] = v),
        Transform::None8 => out[0] = dc as i16,
    }
}

fn butterfly(a: &mut i32, b: &mut i32) {
    (*a, *b) = (*a + *b, *a - *b);
}

fn reflect(a: &mut i32, b: &mut i32) {
    let (s, t) = (*a, *b);
    *a = ((s + t * 2 + 2) >> 2) + s;
    *b = ((s * 2 - t + 2) >> 2) - t;
}

fn slant8(s: [i32; 8]) -> [i32; 8] {
    // Coeficientes na ordem do arquivo: 1, 4, 8, 5, 2, 6, 3, 7.
    let [mut t1, s4, mut t8, s5, mut t2, mut t6, mut t3, mut t7] = s;
    let mut t4 = s5 + ((s4 * 4 - s5 + 4) >> 3);
    let mut t5 = s4 + ((-s4 - s5 * 4 + 4) >> 3);
    butterfly(&mut t1, &mut t5);
    butterfly(&mut t2, &mut t6);
    butterfly(&mut t7, &mut t3);
    butterfly(&mut t4, &mut t8);
    butterfly(&mut t1, &mut t2);
    reflect(&mut t4, &mut t3);
    butterfly(&mut t5, &mut t6);
    reflect(&mut t8, &mut t7);
    butterfly(&mut t1, &mut t4);
    butterfly(&mut t2, &mut t3);
    butterfly(&mut t5, &mut t8);
    butterfly(&mut t6, &mut t7);
    [t1, t2, t3, t4, t5, t6, t7, t8]
}

fn slant4(s: [i32; 4]) -> [i32; 4] {
    // Ordem do arquivo: 1, 4, 2, 3.
    let [mut t1, mut t4, mut t2, mut t3] = s;
    butterfly(&mut t1, &mut t2);
    reflect(&mut t4, &mut t3);
    butterfly(&mut t1, &mut t4);
    butterfly(&mut t2, &mut t3);
    [t1, t2, t3, t4]
}

fn output(b: &Band, frame: usize, out: &mut [u8], w: usize, h: usize) {
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (b.frames[frame][y * b.pitch + x] as i32 + 128).clamp(0, 255) as u8;
        }
    }
}

/// Junta as quatro bandas da wavelet 5/3: a banda 0 interpola, a 1 tem o detalhe
/// vertical, a 2 o horizontal e a 3 os dois. Nas bordas a banda se repete.
fn recompose(p: &Plane, frame: usize, out: &mut [u8], width: usize) {
    let pitch = p.bands[0].pitch;
    let (last_x, last_y) = (p.bands[0].w as i32 - 1, p.bands[0].h as i32 - 1);
    let b: [&[i16]; 4] = std::array::from_fn(|k| p.bands[k].frames[frame].as_slice());
    for y in (0..p.h).step_by(2) {
        for x in (0..p.w).step_by(2) {
            let (cx, cy) = ((x / 2) as i32, (y / 2) as i32);
            let at = |k: usize, dx: i32, dy: i32| {
                let (sx, sy) = ((cx + dx).clamp(0, last_x), (cy + dy).clamp(0, last_y));
                b[k][sy as usize * pitch + sx as usize] as i32
            };
            // Filtros: passa-baixa soma os vizinhos; passa-alta e (1, -6, 1).
            let low = |k: usize, dy: i32| [at(k, 0, dy) * 2, at(k, 0, dy) + at(k, 1, dy)];
            let high = |k: usize, dy: i32| [(at(k, -1, dy) + at(k, 0, dy)), at(k, -1, dy) - at(k, 0, dy) * 6 + at(k, 1, dy)];
            let (l0, l1) = (low(0, 0), low(0, 1));
            let (v0, v1, v2) = (low(1, -1), low(1, 0), low(1, 1));
            let (h0, h1) = (high(2, 0), high(2, 1));
            let (d0, d1, d2) = (high(3, -1), high(3, 0), high(3, 1));
            for i in 0..2 {
                // Coluna par: pesos ja em dobro; coluna impar, metade.
                let hs = 1 - i as i32;
                let even = (l0[i] << 3) + ((v0[i] + v1[i]) << 2) + ((h0[i] << 2) << hs) + (((d0[i] + d1[i]) << 1) << hs);
                let odd = ((l0[i] + l1[i]) << 2) + ((v0[i] - v1[i] * 6 + v2[i]) << 1) + (((h0[i] + h1[i]) << 1) << hs) + ((d0[i] - d1[i] * 6 + d2[i]) << hs);
                for (row, v) in [(y, even), (y + 1, odd)] {
                    if row < p.h && x + i < p.w {
                        out[row * width + x + i] = ((v >> 6) + 128).clamp(0, 255) as u8;
                    }
                }
            }
        }
    }
}
