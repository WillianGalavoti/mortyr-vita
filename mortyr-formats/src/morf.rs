//! Os dois formatos raros de .OBB: `MORF` (NUKE) e `STAR` (STAR, STARBIG).
//!
//! Nenhum nivel do CD os coloca no mapa; sao convertidos em [`ObbModel`] so
//! para inspecao. Ver `docs/04-modelos.md`.

use crate::ant::{need, rd_f32, rd_i32, AntError};
use crate::obb::{ObbModel, ObbTexture, LEVELS};
use crate::pal::Palette;

const MAX: i32 = 10_000;

fn word(p: &[u8], i: usize) -> Result<usize, AntError> {
    need(p, (i + 1) * 4)?;
    let v = rd_i32(p, i * 4);
    if !(0..=MAX * 10).contains(&v) {
        return Err(AntError::Mismatch(format!("campo {i} do OBB invalido: {v}")));
    }
    Ok(v as usize)
}

/// Le um MORF ou STAR; outros tipos dao erro de tag.
pub fn parse_special(data: &[u8]) -> Result<ObbModel, AntError> {
    need(data, 16)?;
    let p = &data[16..];
    match &data[..4] {
        b"MORF" => morf(p),
        b"STAR" => star(p),
        t => Err(AntError::BadTag { expected: "MORF/STAR", found: String::from_utf8_lossy(t).into_owned() }),
    }
}

/// MORF: cada quadro tem seus vertices (posicao + normal) e seus quadrilateros
/// de 17 palavras (4 indices `vertice * 6 + 3`, 5 campos, 4 pares de UV).
fn morf(p: &[u8]) -> Result<ObbModel, AntError> {
    let (frames, verts_at, faces_at, nv, nf) = (word(p, 0)?, word(p, 3)?, word(p, 4)?, word(p, 8)?, word(p, 9)?);
    need(p, (verts_at + frames * nv * 6) * 4)?;
    let end = (faces_at + frames * nf * 17) * 4;
    need(p, end)?;
    let mut positions = Vec::with_capacity(frames * nf * 4);
    let mut uvs = Vec::with_capacity(nf * 4);
    for f in 0..frames {
        for q in 0..nf {
            let at = (faces_at + (f * nf + q) * 17) * 4;
            for c in 0..4 {
                let idx = rd_i32(p, at + c * 4) - 3;
                if idx < 0 || idx % 6 != 0 || idx as usize / 6 >= nv {
                    return Err(AntError::Mismatch(format!("MORF: indice de vertice {} invalido", idx + 3)));
                }
                let v = (verts_at + (f * nv + idx as usize / 6) * 6) * 4;
                positions.push([rd_f32(p, v), rd_f32(p, v + 4), rd_f32(p, v + 8)]);
                if f == 0 {
                    uvs.push([rd_f32(p, at + 36 + c * 8), rd_f32(p, at + 40 + c * 8)]);
                }
            }
        }
    }
    let faces = (0..nf as u16).flat_map(|q| [[q * 4, q * 4 + 1, q * 4 + 2], [q * 4, q * 4 + 2, q * 4 + 3]]).collect();
    Ok(mesh(frames, positions, uvs, faces, None, p.len() - end))
}

/// STAR: por quadro, `p[8]` estrelas de 6 palavras (x, y, z, cor RGB, 1, 0).
/// Cada estrela vira um octaedro pequeno com a cor do quadro 0.
fn star(p: &[u8]) -> Result<ObbModel, AntError> {
    let (frames, at, n) = (word(p, 0)?, word(p, 3)?, word(p, 8)?);
    let end = (at + frames * n * 6) * 4;
    need(p, end)?;
    if n == 0 || n > 256 {
        return Err(AntError::Mismatch(format!("STAR com {n} estrelas")));
    }
    let point = |i: usize| -> [f32; 3] { std::array::from_fn(|k| rd_f32(p, (at + i * 6 + k) * 4)) };
    let reach = (0..frames * n).flat_map(point).fold(0f32, |a, v| a.max(v.abs()));
    let r = reach * 0.008;
    let mut positions = Vec::with_capacity(frames * n * 6);
    for i in 0..frames * n {
        let c = point(i);
        for k in 0..6 {
            let mut v = c;
            v[k / 2] += if k % 2 == 0 { r } else { -r };
            positions.push(v);
        }
    }
    let uvs = (0..n * 6).map(|i| [((i / 6) as f32 + 0.5) / 256.0, 0.5]).collect();
    let mut faces = Vec::with_capacity(n * 8);
    for s in 0..n as u16 {
        for o in 0..8u16 {
            let (x, y, z) = (s * 6 + (o & 1), s * 6 + 2 + (o >> 1 & 1), s * 6 + 4 + (o >> 2));
            // Um eixo invertido troca o sentido do triangulo.
            faces.push(if o.count_ones() % 2 == 0 { [x, y, z] } else { [x, z, y] });
        }
    }
    let mut pal = vec![0u8; Palette::FILE_SIZE];
    for s in 0..n {
        let c = rd_i32(p, (at + s * 6 + 3) * 4) as u32;
        pal[s * 3..s * 3 + 3].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    let palette = Palette::from_pal(&pal).ok_or_else(|| AntError::Mismatch("cores das estrelas".into()))?;
    let texture = ObbTexture { width: 256, height: 1, pixels: (0..=255).collect(), palette };
    Ok(mesh(frames, positions, uvs, faces, Some(texture), p.len() - end))
}

fn mesh(
    frames: usize,
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    faces: Vec<[u16; 3]>,
    texture: Option<ObbTexture>,
    trailing: usize,
) -> ObbModel {
    let size = texture.as_ref().map_or((0, 0), |t| (t.width, t.height));
    let mut level_size = [(0, 0); LEVELS];
    level_size[0] = size;
    ObbModel {
        version: 4,
        cody: false,
        raw_frames: frames as i32,
        verts_per_frame: uvs.len(),
        normal_index: vec![0; positions.len()],
        face_normals: vec![[0, 0]; frames * faces.len()],
        positions,
        faces,
        uvs,
        skins: texture.is_some() as usize,
        level_size,
        textures: texture
            .map(|t| {
                let mut l: [Option<ObbTexture>; LEVELS] = Default::default();
                l[0] = Some(t);
                vec![l]
            })
            .unwrap_or_default(),
        trailing,
    }
}
