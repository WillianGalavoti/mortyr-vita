//! `ZMAPnn.ANT` (tag `MAPA`): faces do nivel.
//!
//! Cabecalho: campo 0 = numero de faces, campo 1 = versao (2 ou 3),
//! campo 2 = numero de blocos extras de 128 bytes (so lido se versao > 2, max 64).
//! Corpo: `faces x 48` bytes, depois `extras x 128` bytes.
//!
//! Os vertices de uma face sao relativos ao centro do voxel que a contem
//! (ver [`crate::voxa`]). Detalhes e grau de certeza em `docs/03-mapas.md`.

use crate::ant::{need, rd_i16, rd_i32, rd_u16, AntError, AntHeader, HEADER_SIZE};

pub const FACE_SIZE: usize = 48;
pub const EXTRA_SIZE: usize = 128;
pub const MAX_EXTRAS: u32 = 64;
/// Codigos de textura a partir deste valor sao especiais (ceu, agua...).
pub const SPECIAL_TEXTURE_BASE: i16 = 1000;

/// Uma volta completa nos angulos do motor.
pub const ANGLE_UNITS: u32 = 1024;
/// Unidades de mundo por repeticao de textura (escala 1).
pub const TEXEL_WORLD: f32 = 128.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureRef {
    /// Quadrante `quadrant` (0..3) do atlas `atlas` do bloco do nivel.
    Atlas { atlas: u16, quadrant: u8 },
    /// Codigo especial (>= 1000).
    Special(i16),
    /// Codigo negativo (nao observado nos dados v1.10).
    Invalid(i16),
}

/// Face de 48 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    /// +0x00: codigo de textura.
    pub texture: i16,
    /// +0x02: 4 vertices (x, y, z) relativos ao centro do voxel.
    pub verts: [[i16; 3]; 4],
    /// +0x1A: angulo de projecao A (1024 = volta).
    pub angle_a: u16,
    /// +0x1C: deslocamento U (byte baixo) e V (byte alto), em 1/128.
    pub uv_offset: u16,
    /// +0x1E: escala, rotacao, espelhos e modo de projecao.
    pub uv_flags: u16,
    /// +0x20: angulo de projecao B.
    pub angle_b: u16,
    /// +0x22..+0x2F: 7 words ainda nao decodificadas.
    pub unknown: [i16; 7],
}

impl Face {
    pub fn parse(d: &[u8]) -> Face {
        let mut verts = [[0i16; 3]; 4];
        for (k, v) in verts.iter_mut().enumerate() {
            for (a, c) in v.iter_mut().enumerate() {
                *c = rd_i16(d, 2 + (k * 3 + a) * 2);
            }
        }
        let mut unknown = [0i16; 7];
        for (i, u) in unknown.iter_mut().enumerate() {
            *u = rd_i16(d, 0x22 + i * 2);
        }
        Face {
            texture: rd_i16(d, 0),
            verts,
            angle_a: rd_u16(d, 0x1A),
            uv_offset: rd_u16(d, 0x1C),
            uv_flags: rd_u16(d, 0x1E),
            angle_b: rd_u16(d, 0x20),
            unknown,
        }
    }

    pub fn texture_ref(&self) -> TextureRef {
        match self.texture {
            t if t >= SPECIAL_TEXTURE_BASE => TextureRef::Special(t),
            t if t < 0 => TextureRef::Invalid(t),
            t => TextureRef::Atlas { atlas: (t as u16) / 4, quadrant: (t as u16 % 4) as u8 },
        }
    }

    /// Vertices sem repeticoes consecutivas (triangulos tem um vertice repetido).
    pub fn polygon(&self) -> Vec<[i16; 3]> {
        let mut out: Vec<[i16; 3]> = Vec::with_capacity(4);
        for v in self.verts {
            if out.last() != Some(&v) {
                out.push(v);
            }
        }
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        out
    }

    /// Normal nao normalizada (v1-v0) x (v2-v0); aponta para o lado visivel.
    pub fn normal(&self) -> [f32; 3] {
        let p = self.polygon();
        if p.len() < 3 {
            return [0.0; 3];
        }
        let f = |v: [i16; 3]| [v[0] as f32, v[1] as f32, v[2] as f32];
        let (a, b, c) = (f(p[0]), f(p[1]), f(p[2]));
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
    }

    /// Escala de textura (1.0 = 128 unidades por repeticao).
    pub fn uv_scale(&self) -> f32 {
        let k = (self.uv_flags & 0xF) as f32;
        let mut s = if k < 8.0 { (8.0 - k) / 8.0 } else { (k - 3.0) / 4.0 };
        match self.texture {
            1014 | 1015 | 1020 => s *= 2.0,
            1019 => s *= 0.5,
            _ => {}
        }
        s
    }

    /// Coordenada de textura de um ponto `p` no espaco do voxel.
    ///
    /// 1.0 = uma repeticao do quadrante (128 texels). Implementacao propria a
    /// partir da descricao em `docs/03-mapas.md`, secao 4; conferida contra as
    /// UV gravadas nos `.LAM`.
    pub fn uv_at(&self, p: [f32; 3]) -> [f32; 2] {
        let o = self.verts[0];
        let d = [p[0] - o[0] as f32, p[1] - o[1] as f32, p[2] - o[2] as f32];
        let s = self.uv_scale() / TEXEL_WORLD;
        let su = if self.uv_flags & 0x100 != 0 { -s } else { s };
        let sv = if self.uv_flags & 0x200 != 0 { -s } else { s };

        // Coordenadas no plano da textura antes da rotacao (p ao longo de U, q ao longo de V).
        let (p_axis, q_axis) = match (self.uv_flags >> 10) & 3 {
            0 => {
                // Os angulos da face sao negados antes de virar seno/cosseno.
                let (sa, ca) = sin_cos(neg_angle(self.angle_a));
                let (sb, cb) = sin_cos(neg_angle(self.angle_b));
                let along = d[0] * ca + d[1] * sa;
                let across = sb * (d[0] * sa - d[1] * ca) + d[2] * cb;
                (along * su, across)
            }
            1 => (d[0] * su, d[1]),
            2 => (d[0] * su, d[2]),
            _ => (d[1] * su, d[2]),
        };
        let rot = (((self.uv_flags >> 4) & 0xF) as u32) * (ANGLE_UNITS / 16);
        let (sr, cr) = sin_cos(rot);
        let off_u = (self.uv_offset & 0xFF) as f32 / TEXEL_WORLD;
        let off_v = (self.uv_offset >> 8) as f32 / TEXEL_WORLD;
        [
            p_axis * cr + q_axis * sv * sr + off_u,
            q_axis * sv * cr - p_axis * sr + off_v,
        ]
    }
}

fn neg_angle(a: u16) -> u32 {
    (ANGLE_UNITS - (a as u32 % ANGLE_UNITS)) % ANGLE_UNITS
}

fn sin_cos(a: u32) -> (f32, f32) {
    let r = (a % ANGLE_UNITS) as f32 * std::f32::consts::TAU / ANGLE_UNITS as f32;
    r.sin_cos()
}

/// Feixe de luz translucido (janelas): um tronco de 4 lados (0x40abb0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beam {
    /// Cores 0x00RRGGBB na janela e na ponta.
    pub colors: [u32; 2],
    /// Cantos no mundo: 4 na janela e 4 na ponta.
    pub near: [[i32; 3]; 4],
    pub far: [[i32; 3]; 4],
}

#[derive(Debug, Clone)]
pub struct MapaFile {
    pub header: AntHeader,
    pub version: u32,
    pub faces: Vec<Face>,
    /// Blocos de 128 bytes apos as faces (versao > 2): feixes de luz.
    pub extras: Vec<[u8; EXTRA_SIZE]>,
    /// Bytes apos o que o exe le (0 em todos os niveis v1.10).
    pub trailing: usize,
}

impl MapaFile {
    pub fn parse(data: &[u8]) -> Result<Self, AntError> {
        let header = AntHeader::parse(data)?;
        if &header.tag != b"MAPA" {
            return Err(AntError::BadTag { expected: "MAPA", found: header.tag_str() });
        }
        let n = header.fields[0] as usize;
        let version = header.fields[1];
        let n_extra = if version > 2 { header.fields[2] } else { 0 };
        if n_extra > MAX_EXTRAS {
            return Err(AntError::Limit { what: "extras do MAPA", value: n_extra, max: MAX_EXTRAS });
        }
        let faces_end = HEADER_SIZE + n * FACE_SIZE;
        let end = faces_end + n_extra as usize * EXTRA_SIZE;
        need(data, end)?;
        let faces = data[HEADER_SIZE..faces_end].chunks_exact(FACE_SIZE).map(Face::parse).collect();
        let extras = data[faces_end..end].chunks_exact(EXTRA_SIZE).map(|c| c.try_into().unwrap()).collect();
        Ok(MapaFile { header, version, faces, extras, trailing: data.len() - end })
    }

    /// Feixes: centro em +0x04, cores em +0x1C e +0x20, 8 cantos em +0x40.
    pub fn beams(&self) -> Vec<Beam> {
        let corner = |b: &[u8], i: usize| std::array::from_fn(|k| rd_i32(b, 4 + k * 4) + rd_i16(b, 0x40 + (i * 3 + k) * 2) as i32);
        self.extras
            .iter()
            .map(|b| Beam {
                colors: [rd_i32(b, 0x1C) as u32, rd_i32(b, 0x20) as u32],
                near: std::array::from_fn(|i| corner(b, i)),
                far: std::array::from_fn(|i| corner(b, i + 4)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(texture: i16, verts: [[i16; 3]; 4], a: u16, off: u16, flags: u16, b: u16) -> Face {
        Face { texture, verts, angle_a: a, uv_offset: off, uv_flags: flags, angle_b: b, unknown: [0; 7] }
    }

    #[test]
    fn uv_matches_lam_floor_sample() {
        // Face 1 do ZMAP01 e UV gravadas no ZMAP01.LAM (valores observados).
        let f = face(98, [[160, -320, -160], [320, -320, -160], [320, -256, -160], [160, -256, -160]], 0, 96, 0, 768);
        let uv = f.uv_at([320.0, -256.0, -160.0]);
        assert!((uv[0] - 2.0).abs() < 1e-4 && (uv[1] + 0.5).abs() < 1e-4, "{uv:?}");
        let uv = f.uv_at([160.0, -320.0, -160.0]);
        assert!((uv[0] - 0.75).abs() < 1e-4 && uv[1].abs() < 1e-4, "{uv:?}");
    }

    #[test]
    fn uv_matches_lam_wall_sample() {
        // Face 5 do ZMAP01: parede em x constante.
        let f = face(33, [[64, -320, 168], [64, -264, 168], [64, -264, -8], [64, -320, -8]], 768, 48, 0, 0);
        let uv = f.uv_at([64.0, -264.0, 64.0]);
        assert!((uv[0] - 0.8125).abs() < 1e-3 && (uv[1] + 0.8125).abs() < 1e-3, "{uv:?}");
    }

    #[test]
    fn beam_corners_are_in_the_world() {
        let mut d = vec![0u8; HEADER_SIZE + EXTRA_SIZE];
        d[..4].copy_from_slice(b"MAPA");
        (d[8], d[12]) = (3, 1);
        let b = &mut d[HEADER_SIZE..];
        for (at, v) in [(4, -2416i32), (8, 3436), (12, -168), (0x1C, 0x40_4040), (0x20, 0x10), (0x38, -1)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        for (at, v) in [(0x40, -72i16), (0x44, -192), (0x5A, -108)] {
            b[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        let beams = MapaFile::parse(&d).unwrap().beams();
        assert_eq!(beams.len(), 1);
        assert_eq!(beams[0].colors, [0x40_4040, 0x10]);
        assert_eq!(beams[0].near[0], [-2488, 3436, -360]);
        assert_eq!(beams[0].far[0], [-2416, 3328, -168]);
    }

    #[test]
    fn texture_ref_and_polygon() {
        let f = face(75, [[0, 0, 0], [1, 0, 0], [1, 1, 0], [1, 1, 0]], 0, 0, 0, 0);
        assert_eq!(f.texture_ref(), TextureRef::Atlas { atlas: 18, quadrant: 3 });
        assert_eq!(f.polygon().len(), 3);
        assert_eq!(face(1012, f.verts, 0, 0, 0, 0).texture_ref(), TextureRef::Special(1012));
    }
}
