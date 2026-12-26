//! Le todos os modelos MORS do MAIN.HAL real (ver `main_hal.rs`).

use mortyr_formats::{HalArchive, HalDir, ObbKind, ObbModel, Zinf};
use std::path::PathBuf;

#[test]
fn all_mors_models() {
    let path = std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"));
    if !path.is_file() {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", path.display());
        return;
    }
    let mut hal = HalArchive::open(&path).unwrap();
    let entries: Vec<_> = hal
        .entries()
        .iter()
        .filter(|e| e.dir == HalDir::Obkts && e.extension().eq_ignore_ascii_case("OBB"))
        .cloned()
        .collect();
    assert_eq!(entries.len(), 163);

    let (mut mors, mut morf, mut star) = (0, 0, 0);
    let mut variants = std::collections::BTreeMap::new();
    let mut uv = [f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY];
    let mut uv_out = Vec::new();
    let mut max_normal = 0;
    for e in &entries {
        let data = hal.read(e).unwrap();
        match ObbKind::of(&data).unwrap_or_else(|| panic!("{}: tag", e.name)) {
            ObbKind::Morf => {
                morf += 1;
                let m = mortyr_formats::morf::parse_special(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
                assert_eq!(m.trailing, 0, "{}: sobram bytes", e.name);
                continue;
            }
            ObbKind::Star => {
                star += 1;
                let m = mortyr_formats::morf::parse_special(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
                assert_eq!(m.trailing, 0, "{}: sobram bytes", e.name);
                continue;
            }
            ObbKind::Mors => mors += 1,
        }
        // Indices e blocos fora do lugar sao erro dentro do parse.
        let m = ObbModel::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        assert_eq!(m.trailing, 0, "{}: sobram bytes", e.name);
        *variants.entry((m.version, m.cody)).or_insert(0) += 1;

        assert!(!m.faces.is_empty() && m.verts_per_frame > 0, "{}", e.name);
        assert_eq!(m.positions.len(), m.frame_count() * m.verts_per_frame, "{}", e.name);
        assert_eq!(m.face_normals.len(), m.frame_count() * m.faces.len(), "{}", e.name);
        assert!(m.positions.iter().flatten().all(|c| c.is_finite() && c.abs() < 32768.0), "{}: posicao", e.name);
        max_normal = max_normal.max(*m.normal_index.iter().max().unwrap());
        assert!(m.normal_index.iter().all(|&i| i >= 0), "{}: normal", e.name);
        assert!(m.normal_index.iter().all(|&i| i < 128 * 128), "{}: normal", e.name);

        for c in &m.uvs {
            assert!(c[0].is_finite() && c[1].is_finite(), "{}: UV", e.name);
            uv = [uv[0].min(c[0]), uv[1].max(c[0]), uv[2].min(c[1]), uv[3].max(c[1])];
        }
        // A textura repete: varios modelos passam de 0..1 (KRATA vai a +-9,7).
        if m.uvs.iter().flatten().any(|c| c.abs() > 10.0) {
            uv_out.push(e.name.clone());
        }

        assert_eq!(m.textures.len(), m.skins);
        if e.name.eq_ignore_ascii_case("KLUCZ.OBB") {
            assert!(m.texture(0).is_none(), "KLUCZ nao tem textura");
            continue;
        }
        assert!(m.skins >= 1, "{}: skins", e.name);
        for (s, levels) in m.textures.iter().enumerate() {
            assert!(levels.iter().any(|l| l.is_some()), "{}: skin {s} sem textura", e.name);
            for (l, t) in levels.iter().enumerate() {
                let (w, h) = m.level_size[l];
                assert_eq!(t.is_some(), w * h > 0, "{}: skin {s} nivel {l}", e.name);
                if let Some(t) = t {
                    assert_eq!(t.pixels.len(), w * h);
                    assert!(w.is_power_of_two() && h.is_power_of_two(), "{}: {w}x{h}", e.name);
                }
            }
        }
    }
    eprintln!("variantes {variants:?}; UV {uv:?}; alem de 10: {uv_out:?}; maior normal {max_normal}");
    assert_eq!((mors, morf, star), (160, 1, 2));
    assert_eq!(variants.into_iter().collect::<Vec<_>>(), vec![((4, false), 5), ((4, true), 16), ((5, false), 37), ((5, true), 102)]);
    assert!(uv_out.is_empty(), "UV fora do esperado: {uv_out:?} {uv:?}");
}

#[test]
fn zinf_matches_models() {
    let path = std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"));
    if !path.is_file() {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", path.display());
        return;
    }
    let mut hal = HalArchive::open(&path).unwrap();
    let e = hal.find_in(HalDir::Obkts, "ZINF.STD").unwrap().clone();
    let z = Zinf::parse(&hal.read(&e).unwrap());
    eprintln!("{} plik_anim, {} atores", z.files.len(), z.actors.len());

    let mut frames = std::collections::HashMap::new();
    for f in &z.files {
        let e = hal.find_in(HalDir::Obkts, &f.file).unwrap_or_else(|| panic!("{} nao existe", f.file)).clone();
        let data = hal.read(&e).unwrap();
        if ObbKind::of(&data) == Some(ObbKind::Mors) {
            frames.insert(f.anim, ObbModel::parse(&data).unwrap().frame_count());
        }
    }
    let (mut ok, mut over) = (0, Vec::new());
    for a in z.actors.values() {
        for op in &a.operations {
            for an in &op.animations {
                let Some(&n) = frames.get(&an.anim) else {
                    over.push(format!("ator {} op {}: anim {} sem modelo", a.number, op.number, an.anim));
                    continue;
                };
                let last = (an.start + (an.count - 1).max(0)) / 2;
                if last as usize >= n {
                    over.push(format!("ator {} {} op {}: {}+{} em {n} quadros", a.number, a.name, op.number, an.start, an.count));
                } else {
                    ok += 1;
                }
            }
        }
    }
    eprintln!("{ok} animacoes dentro do modelo; fora: {over:#?}");
    assert_eq!(z.actors.len(), 133);
    assert!(ok > 500 && over.len() < 40);
}
