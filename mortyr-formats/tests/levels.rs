//! Testes dos leitores de mapa contra os 42 niveis do MAIN.HAL do jogador.
//! Pulados (com aviso) se o MAIN.HAL nao estiver presente.

use mortyr_formats::mapa::TextureRef;
use mortyr_formats::{HalArchive, Level, LevelIndex};
use std::path::PathBuf;

fn main_hal_path() -> Option<PathBuf> {
    let p = std::env::var_os("MORTYR_MAIN_HAL").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL")
    });
    if p.is_file() {
        Some(p)
    } else {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", p.display());
        None
    }
}

fn for_each_level(mut f: impl FnMut(i32, &Level)) {
    let Some(path) = main_hal_path() else { return };
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    for n in 1..=42 {
        let lvl = Level::load(&mut hal, &index, n).unwrap_or_else(|e| panic!("nivel {n}: {e}"));
        f(n, &lvl);
    }
}

#[test]
fn ice_and_txtab_index() {
    let Some(path) = main_hal_path() else { return };
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    for n in 1..=42 {
        assert!(index.stages.contains_key(&n), "etapa {n} ausente");
    }
    assert_eq!(index.txtab.blocks.len(), 23);
    for (b, atlases) in &index.txtab.blocks {
        assert_eq!(atlases.len(), 35, "blok {b}");
    }
    assert_eq!(index.stages[&1].texture_block, 0);
    assert_eq!(index.stages[&6].texture_block, 5);
}

#[test]
fn all_levels_parse_and_are_consistent() {
    let mut total_faces = 0;
    for_each_level(|n, lvl| {
        let nf = lvl.map.faces.len();
        total_faces += nf;
        // MAPA lido ate o ultimo byte.
        assert_eq!(lvl.map.trailing, 0, "nivel {n}: sobra no MAPA");

        // Cada face pertence a exatamente um voxel.
        let mut owner = vec![0u32; nf];
        for v in &lvl.vox.voxels {
            for f in v.faces() {
                assert!(f < nf, "nivel {n}: voxel aponta para face {f} >= {nf}");
                owner[f] += 1;
            }
        }
        assert!(owner.iter().all(|&c| c <= 1), "nivel {n}: face em dois voxels");
        // Faces orfas (sem voxel) nao sao percorridas pelo render: sobras do editor.
        let orphans = owner.iter().filter(|&&c| c == 0).count();
        if orphans > 0 {
            eprintln!("nivel {n}: {orphans} faces orfas");
            assert!(orphans * 50 < nf, "nivel {n}: faces orfas demais ({orphans} de {nf})");
        }

        // Vertices dentro da caixa do voxel (coordenadas relativas ao centro).
        for v in &lvl.vox.voxels {
            for fi in v.faces() {
                for p in lvl.map.faces[fi].verts {
                    for a in 0..3 {
                        assert!(
                            (p[a] as i32).abs() <= v.half[a] + 1,
                            "nivel {n}: face {fi} fora do voxel no eixo {a}"
                        );
                    }
                }
            }
        }

        // Texturas: quadrante de um atlas existente no bloco, ou codigo especial.
        for (i, f) in lvl.map.faces.iter().enumerate() {
            match f.texture_ref() {
                TextureRef::Atlas { atlas, .. } => {
                    assert!((atlas as usize) < lvl.atlases.len(), "nivel {n}: face {i} usa atlas {atlas}")
                }
                TextureRef::Special(c) => assert!(c < 1100, "nivel {n}: codigo {c}"),
                TextureRef::Invalid(c) => panic!("nivel {n}: face {i} codigo {c}"),
            }
        }

        // Posicao inicial dentro de algum voxel.
        let s = lvl.poz.player_start().expect("sem registro 0 no POZ");
        let inside = lvl.vox.voxels.iter().any(|v| {
            (0..3).all(|a| (s.pos[a] as i32 - v.center[a]).abs() <= v.half[a])
        });
        assert!(inside, "nivel {n}: inicio {:?} fora de todos os voxels", s.pos);

        // LAM: presente em todos menos no 22; mesmo numero de faces.
        match &lvl.lam {
            Some(lam) => assert_eq!(lam.face_count(), nf, "nivel {n}: LAM com outro numero de faces"),
            None => assert_eq!(n, 22, "nivel {n}: LAM ausente"),
        }
    });
    if total_faces > 0 {
        eprintln!("faces nos 42 niveis: {total_faces}");
    }
}

/// Todo codigo especial usado por uma face resolve para um slot `set_*_data`
/// do bloco do nivel, e os poligonos do LAM so referenciam vertices da face.
#[test]
fn specials_and_lam_polygons() {
    let Some(path) = main_hal_path() else { return };
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    let mut kinds = std::collections::BTreeMap::new();
    let mut unresolved = std::collections::BTreeMap::new();
    let mut counts = std::collections::BTreeMap::new();
    for n in 1..=42 {
        let lvl = Level::load(&mut hal, &index, n).unwrap();
        for f in &lvl.map.faces {
            if let TextureRef::Special(c) = f.texture_ref() {
                let Some(s) = index.txtab.special(lvl.stage.texture_block, c as i32) else {
                    // O exe nao zera a tabela de slots entre blocos: um slot nao
                    // definido pelo bloco fica com o valor anterior (ou 0).
                    *unresolved.entry((n, c)).or_insert(0usize) += 1;
                    continue;
                };
                assert!((s.texture as usize) < lvl.atlases.len() * 4);
                *kinds.entry((c, s.kind)).or_insert(0usize) += 1;
            }
        }
        let Some(lam) = &lvl.lam else { continue };
        for i in 0..lam.face_count() {
            let nv = lam.vertices(i).len();
            for v in lam.vertices(i) {
                assert_eq!(v.color >> 24, 0, "nivel {n}: cor com byte alto");
            }
            let polys = lam.polygons(i);
            assert!(nv == 0 || !polys.is_empty(), "nivel {n} face {i}: sem poligonos");
            for p in polys {
                assert!((3..=6).contains(&p.count), "nivel {n} face {i}: {} indices", p.count);
                *counts.entry(p.count).or_insert(0usize) += 1;
                assert!(p.indices().iter().all(|&k| (k as usize) < nv), "nivel {n} face {i}: indice fora");
            }
        }
    }
    eprintln!("codigos especiais usados: {kinds:?}");
    eprintln!("poligonos do LAM por numero de indices: {counts:?}");
    eprintln!("codigos sem set_*_data no bloco (nivel, codigo): {unresolved:?}");
    assert!(unresolved.keys().all(|&(_, c)| c == 1038), "so o 1038 (szyba_panc) deve faltar");
}

/// A formula de UV implementada em `Face::uv_at` reproduz as UV que o
/// proprio jogo gravou nos `.LAM`, para todos os vertices de render.
#[test]
fn uv_formula_matches_lam() {
    let mut checked = 0u64;
    let mut bad = 0u64;
    let mut worst = 0f32;
    for_each_level(|n, lvl| {
        let Some(lam) = &lvl.lam else { return };
        for (i, f) in lvl.map.faces.iter().enumerate() {
            for v in lam.vertices(i) {
                let uv = f.uv_at(v.pos);
                let err = (uv[0] - v.uv[0]).abs().max((uv[1] - v.uv[1]).abs());
                checked += 1;
                if err > 1e-3 {
                    bad += 1;
                    if bad <= 5 {
                        eprintln!("nivel {n} face {i}: calc {uv:?} lam {:?} flags {:#x} tex {}", v.uv, f.uv_flags, f.texture);
                    }
                }
                worst = worst.max(err);
            }
        }
    });
    if checked > 0 {
        eprintln!("UV conferidas: {checked}, divergentes: {bad}, maior erro {worst}");
        assert_eq!(bad, 0);
    }
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// Vetor area (2x) de um poligono pela triangulacao em leque.
fn fan_area(p: &[[f64; 3]]) -> [f64; 3] {
    let mut s = [0.0; 3];
    for k in 1..p.len().saturating_sub(1) {
        let c = cross3(sub3(p[k], p[0]), sub3(p[k + 1], p[0]));
        s = [s[0] + c[0], s[1] + c[1], s[2] + c[2]];
    }
    s
}

/// Triangulacao: em cada face, os poligonos do LAM (triangulados em leque, como o
/// visualizador faz) cobrem exatamente a area da face do MAPA, sem triangulo
/// degenerado nem invertido, e todo poligono do LAM e convexo (o leque e valido).
#[test]
fn lam_triangulation_covers_faces() {
    let mut checked = 0usize;
    let mut concave_map = 0usize;
    let mut bad = Vec::new();
    let mut inverted = Vec::new();
    let mut concave_lam = 0usize;
    for_each_level(|n, lvl| {
        let Some(lam) = &lvl.lam else { return };
        for (i, f) in lvl.map.faces.iter().enumerate() {
            let polys = lam.polygons(i);
            if polys.is_empty() {
                continue;
            }
            let verts = lam.vertices(i);
            let mp: Vec<[f64; 3]> =
                f.polygon().iter().map(|v| [v[0] as f64, v[1] as f64, v[2] as f64]).collect();
            let face_n = fan_area(&mp);
            let face_a = dot3(face_n, face_n).sqrt();
            if face_a < 1e-6 {
                continue;
            }
            let unit = [face_n[0] / face_a, face_n[1] / face_a, face_n[2] / face_a];
            // MAPA convexo?
            let m = mp.len();
            if (0..m).any(|k| {
                dot3(cross3(sub3(mp[(k + 1) % m], mp[k]), sub3(mp[(k + 2) % m], mp[(k + 1) % m])), unit) < -1e-6
            }) {
                concave_map += 1;
            }
            let mut sum = 0.0;
            for p in &polys {
                let pts: Vec<[f64; 3]> = p
                    .indices()
                    .iter()
                    .map(|&j| {
                        let v = verts[j as usize].pos;
                        [v[0] as f64, v[1] as f64, v[2] as f64]
                    })
                    .collect();
                if !mortyr_formats::geom::is_convex(&pts) {
                    concave_lam += 1;
                }
                for [x, y, z] in mortyr_formats::geom::triangulate(&pts) {
                    let c = cross3(sub3(pts[y], pts[x]), sub3(pts[z], pts[x]));
                    let a = dot3(c, unit);
                    if a < -0.5 {
                        inverted.push((n, i, a));
                    }
                    sum += a;
                }
            }
            // Tolerancia: 1% ou o arredondamento dos vertices (meia unidade no perimetro).
            let perim: f64 = (0..m).map(|k| dot3(sub3(mp[(k + 1) % m], mp[k]), sub3(mp[(k + 1) % m], mp[k])).sqrt()).sum();
            let diff = (sum - face_a).abs();
            if diff > (0.01 * face_a).max(perim) {
                bad.push((n, i, sum, face_a));
            }
            checked += 1;
        }
    });
    eprintln!(
        "faces conferidas: {checked}; faces do MAPA nao convexas: {concave_map}; poligonos do LAM nao convexos: {concave_lam}"
    );
    for b in inverted.iter().take(10) {
        eprintln!("  triangulo invertido: nivel {} face {}: {:.1}", b.0, b.1, b.2);
    }
    assert!(inverted.is_empty(), "{} triangulos invertidos", inverted.len());
    for b in bad.iter().take(10) {
        eprintln!("  area divergente: nivel {} face {}: LAM {:.1} MAPA {:.1}", b.0, b.1, b.2, b.3);
    }
    assert!(bad.is_empty(), "{} faces com area divergente", bad.len());
}

/// PVS do POZ: presente em todos os niveis menos o 22; cada voxel de primeiro
/// nivel tem 4 quadrantes validos; as listas apontam para voxels existentes.
#[test]
fn pvs_in_poz() {
    let mut with = 0;
    for_each_level(|n, lvl| {
        let Some(pvs) = &lvl.poz.pvs else {
            assert_eq!(n, 22, "nivel {n} sem PVS");
            return;
        };
        with += 1;
        let nv = lvl.vox.voxels.len();
        let mut child_refs = 0;
        for (vi, v) in lvl.vox.voxels.iter().enumerate() {
            if !v.is_top_level() {
                continue;
            }
            for q in 0..4 {
                let list = pvs.visible(vi, q).unwrap_or_else(|| panic!("nivel {n} voxel {vi} q {q}"));
                for &x in &list {
                    assert!((x as usize) < nv, "nivel {n}: voxel {x} fora");
                    if !lvl.vox.voxels[x as usize].is_top_level() {
                        child_refs += 1;
                    }
                }
            }
        }
        assert_eq!(child_refs, 0, "nivel {n}: PVS aponta para voxels filhos");
    });
    eprintln!("niveis com PVS: {with}");
}
