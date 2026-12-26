//! Exporta um nivel para Wavefront OBJ + MTL + PNG (um por quadrante usado).
//!
//! Eixos: o motor usa z para baixo, e o sistema (x, y, z) e canhoto como o
//! jogo o mostra (x direita, y frente, z baixo). Padrao (mirror = true), Y para cima:
//!   X = x, Y = -z, Z = -y         (assim o OBJ destro aparece como no jogo)
//! Com `--sem-espelhar`:
//!   X = x, Y = -z, Z = y          (rotacao pura; o nivel sai espelhado)
//! No modo espelhado a ordem dos vertices e invertida para manter a frente das faces.
//! UV: o V do motor cresce para baixo na imagem; no OBJ cresce para cima,
//! entao vt = (u, -v). As texturas repetem (1.0 = um quadrante de 128 texels).

use mortyr_formats::mapa::TextureRef;
use mortyr_formats::{Bmp8, HalArchive, HalDir, Level, ObbModel};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::Path;

pub struct ObjOptions {
    /// Unidades OBJ por unidade do motor.
    pub scale: f32,
    pub skip_special: bool,
    pub mirror: bool,
}

pub struct ObjReport {
    pub faces: usize,
    pub skipped_orphans: usize,
    pub skipped_degenerate: usize,
    pub textures: usize,
    pub obj_path: std::path::PathBuf,
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub fn export_level<R: Read + Seek>(
    hal: &mut HalArchive<R>,
    lvl: &Level,
    dir: &Path,
    opt: &ObjOptions,
) -> Res<ObjReport> {
    let n = lvl.stage.number;
    let stem = format!("nivel{n:02}");
    let tex_dir = dir.join("texturas");
    fs::create_dir_all(&tex_dir)?;

    let owners = lvl.world_faces();
    let tf = |p: [f32; 3]| -> [f32; 3] {
        let s = opt.scale;
        if opt.mirror {
            [p[0] * s, -p[2] * s, -p[1] * s]
        } else {
            [p[0] * s, -p[2] * s, p[1] * s]
        }
    };

    // Agrupa faces por material para o OBJ ficar compacto.
    let mut by_mat: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut used_quads: BTreeSet<(u16, u8)> = BTreeSet::new();
    let mut specials: BTreeSet<i16> = BTreeSet::new();
    let (mut orphans, mut degenerate) = (0, 0);
    for (i, f) in lvl.map.faces.iter().enumerate() {
        if owners[i].0 == usize::MAX {
            orphans += 1;
            continue;
        }
        if f.polygon().len() < 3 {
            degenerate += 1;
            continue;
        }
        let mat = match f.texture_ref() {
            TextureRef::Atlas { atlas, quadrant } => {
                used_quads.insert((atlas, quadrant));
                mat_name(lvl.stage.texture_block, atlas, quadrant)
            }
            TextureRef::Special(c) => {
                if opt.skip_special {
                    continue;
                }
                specials.insert(c);
                format!("especial_{c}")
            }
            TextureRef::Invalid(_) => continue,
        };
        by_mat.entry(mat).or_default().push(i);
    }

    // Texturas: recorta cada quadrante usado do atlas 256x256.
    let mut mtl = String::new();
    writeln!(mtl, "# Mortyr - etapa {n}, blok de texturas {} (gerado por mortyr-tools)", lvl.stage.texture_block)?;
    let mut atlas_cache: BTreeMap<u16, Bmp8> = BTreeMap::new();
    for &(atlas, q) in &used_quads {
        let decl = &lvl.atlases[atlas as usize];
        if !atlas_cache.contains_key(&atlas) {
            let name = decl.main_file();
            let e = hal
                .find_in(HalDir::Gfx, name)
                .cloned()
                .ok_or_else(|| format!("textura {name} nao encontrada"))?;
            let bmp = Bmp8::parse(&hal.read(&e)?).map_err(|err| format!("{name}: {err}"))?;
            if (bmp.width, bmp.height) != (256, 256) {
                return Err(format!("{name}: atlas {}x{} (esperado 256x256)", bmp.width, bmp.height).into());
            }
            atlas_cache.insert(atlas, bmp);
        }
        let bmp = &atlas_cache[&atlas];
        let png = format!("{}.png", mat_name(lvl.stage.texture_block, atlas, q));
        write_quadrant_png(&tex_dir.join(&png), bmp, q)?;
        let m = mat_name(lvl.stage.texture_block, atlas, q);
        let material = decl.materials[q as usize].as_deref().unwrap_or("-");
        writeln!(mtl, "\n# {} quadrante {q}, material do jogo: {material}", decl.main_file())?;
        writeln!(mtl, "newmtl {m}\nKd 1 1 1\nKa 0 0 0\nKs 0 0 0\nillum 1\nmap_Kd texturas/{png}")?;
    }
    for c in &specials {
        // Codigos especiais (ceu, agua, etc.): cor lisa ate serem decodificados.
        writeln!(mtl, "\n# codigo de textura especial {c}\nnewmtl especial_{c}\nKd 0.35 0.55 0.85\nillum 1")?;
    }
    fs::write(dir.join(format!("{stem}.mtl")), mtl)?;

    // Geometria.
    let mut obj = io::BufWriter::new(fs::File::create(dir.join(format!("{stem}.obj")))?);
    writeln!(obj, "# Mortyr - etapa {n} ({} / {})", lvl.stage.map_file, lvl.stage.vox_file)?;
    writeln!(obj, "# escala {} (1 unidade OBJ = {} unidades do motor); Y para cima", opt.scale, 1.0 / opt.scale)?;
    if let Some(s) = lvl.poz.player_start() {
        let p = tf([s.pos[0] as f32, s.pos[1] as f32, s.pos[2] as f32]);
        writeln!(obj, "# inicio do jogador: {:.3} {:.3} {:.3} (angulo {})", p[0], p[1], p[2], s.angle)?;
    }
    writeln!(obj, "mtllib {stem}.mtl\no {stem}")?;
    let (mut vi, mut ti) = (1usize, 1usize);
    let mut count = 0;
    for (mat, faces) in &by_mat {
        writeln!(obj, "usemtl {mat}")?;
        for &i in faces {
            let f = &lvl.map.faces[i];
            let c = owners[i].1;
            let mut poly = f.polygon();
            if opt.mirror {
                poly.reverse();
            }
            let mut line = String::from("f");
            for v in &poly {
                let local = [v[0] as f32, v[1] as f32, v[2] as f32];
                let w = tf([local[0] + c[0] as f32, local[1] + c[1] as f32, local[2] + c[2] as f32]);
                let uv = f.uv_at(local);
                writeln!(obj, "v {:.4} {:.4} {:.4}", w[0], w[1], w[2])?;
                writeln!(obj, "vt {:.5} {:.5}", uv[0], -uv[1])?;
                write!(line, " {vi}/{ti}")?;
                vi += 1;
                ti += 1;
            }
            writeln!(obj, "{line}")?;
            count += 1;
        }
    }
    obj.flush()?;
    Ok(ObjReport {
        faces: count,
        skipped_orphans: orphans,
        skipped_degenerate: degenerate,
        textures: used_quads.len(),
        obj_path: dir.join(format!("{stem}.obj")),
    })
}

fn mat_name(block: i32, atlas: u16, q: u8) -> String {
    format!("b{block:02}_a{atlas:02}_q{q}")
}

/// Quadrantes no atlas 256x256 (linhas de cima para baixo, como o exe guarda
/// depois de inverter o BMP): 0 = sup. esq., 1 = sup. dir., 2 = inf. esq., 3 = inf. dir.
pub fn quadrant_origin(q: u8) -> (usize, usize) {
    match q {
        0 => (0, 0),
        1 => (128, 0),
        2 => (0, 128),
        _ => (128, 128),
    }
}

fn write_quadrant_png(path: &Path, bmp: &Bmp8, q: u8) -> Res<()> {
    let (x0, y0) = quadrant_origin(q);
    let mut rgb = Vec::with_capacity(128 * 128 * 3);
    for y in 0..128 {
        for x in 0..128 {
            let idx = bmp.pixels[(y0 + y) * bmp.width as usize + x0 + x];
            rgb.extend_from_slice(&bmp.palette.colors[idx as usize]);
        }
    }
    let f = io::BufWriter::new(fs::File::create(path)?);
    let mut enc = png::Encoder::new(f, 128, 128);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rgb)?;
    Ok(())
}

/// Exporta um quadro de um modelo MORS para OBJ + MTL, com um PNG por skin.
/// Mesmos eixos e espelhamento do nivel. `frame` aceita fracao (interpola).
pub fn export_model(name: &str, m: &ObbModel, frame: f32, skin: usize, dir: &Path, opt: &ObjOptions) -> Res<std::path::PathBuf> {
    let stem = name.rsplit_once('.').map_or(name, |(a, _)| a).to_ascii_lowercase();
    fs::create_dir_all(dir)?;
    let mut mtl = format!("# Mortyr - {name} (gerado por mortyr-tools)\n");
    for s in 0..m.skins {
        let Some(t) = m.texture(s) else { continue };
        let png = format!("{stem}_skin{s}.png");
        let rgb: Vec<u8> = t.pixels.iter().flat_map(|&i| t.palette.colors[i as usize]).collect();
        crate::write_png(&dir.join(&png), t.width as u32, t.height as u32, &rgb)?;
        writeln!(mtl, "\nnewmtl {stem}_skin{s}\nKd 1 1 1\nKa 0 0 0\nKs 0 0 0\nillum 1\nmap_Kd {png}")?;
    }
    fs::write(dir.join(format!("{stem}.mtl")), mtl)?;

    let label = if frame.fract() == 0.0 { format!("{:03}", frame as usize) } else { format!("{frame:.2}") };
    let path = dir.join(format!("{stem}_q{label}.obj"));
    let mut obj = io::BufWriter::new(fs::File::create(&path)?);
    writeln!(obj, "# Mortyr - {name}, quadro {frame} de {}", m.frame_count())?;
    writeln!(obj, "# escala {} (1 unidade OBJ = {} unidades do motor); Y para cima", opt.scale, 1.0 / opt.scale)?;
    writeln!(obj, "mtllib {stem}.mtl\no {stem}")?;
    let (s, zy) = (opt.scale, if opt.mirror { -opt.scale } else { opt.scale });
    for p in m.pose(frame) {
        writeln!(obj, "v {:.6} {:.6} {:.6}", p[0] * s, -p[2] * s, p[1] * zy)?;
    }
    for c in &m.uvs {
        writeln!(obj, "vt {:.6} {:.6}", c[0], -c[1])?;
    }
    writeln!(obj, "usemtl {stem}_skin{}", skin.min(m.skins.saturating_sub(1)))?;
    for f in &m.faces {
        let [a, b, c] = f.map(|i| i + 1);
        let (b, c) = if opt.mirror { (c, b) } else { (b, c) };
        writeln!(obj, "f {a}/{a} {b}/{b} {c}/{c}")?;
    }
    obj.flush()?;
    Ok(path)
}
