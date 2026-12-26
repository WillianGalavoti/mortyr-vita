//! Monta a cena (sem GPU) dos 42 niveis a partir do MAIN.HAL do jogador.
//! Pulado com aviso se o MAIN.HAL nao estiver presente.

use mortyr_engine::LevelScene;
use mortyr_formats::{HalArchive, Level, LevelIndex};
use std::path::PathBuf;

#[test]
fn all_level_scenes_build() {
    let p = std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"));
    if !p.is_file() {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", p.display());
        return;
    }
    let mut hal = HalArchive::open(&p).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    for n in 1..=42 {
        let lvl = Level::load(&mut hal, &index, n).unwrap();
        let scene = LevelScene::build(&mut hal, &lvl, &index.txtab).unwrap_or_else(|e| panic!("nivel {n}: {e}"));
        let s = &scene.stats;
        assert!(s.triangles > 0, "nivel {n}: sem triangulos");
        // Toda textura referenciada por um lote foi carregada.
        for b in &scene.batches {
            if let Some(c) = b.texture {
                assert!(scene.textures.iter().any(|t| t.code == c), "nivel {n}: textura {c} nao carregada");
            }
            assert_eq!(b.vertices.len() % 3, 0);
        }
        for t in &scene.textures {
            assert_eq!(t.rgba.len(), 128 * 128 * 4);
        }
        // Faces sem geometria no LAM (span vazio) sao desenhadas pelo poligono do MAPA.
        let expected = lvl.map.faces.len() - s.orphan_faces - scene.mover_looks.len();
        assert_eq!(s.faces, expected, "nivel {n}: {} sem LAM", count_empty(&lvl));
    }
}

/// Faces que existem num voxel mas nao tem geometria de render (span vazio no LAM).
fn count_empty(lvl: &Level) -> usize {
    let owners = lvl.world_faces();
    match &lvl.lam {
        Some(lam) => (0..lam.face_count())
            .filter(|&i| owners[i].0 != usize::MAX && (lam.spans[i].1 == 0 || lam.polygons(i).is_empty()))
            .count(),
        None => 0,
    }
}
