//! Testes contra o MAIN.HAL real do jogador (v1.10).
//!
//! Caminho: variavel MORTYR_MAIN_HAL, ou `MAIN.HAL`
//! na raiz do repositorio. Se o arquivo nao existir o teste e pulado com aviso
//! (o repositorio nao contem dados do jogo).

use mortyr_formats::{Bmp8, HalArchive, HalDir};
use std::collections::BTreeMap;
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

#[test]
fn main_hal_layout() {
    let Some(path) = main_hal_path() else { return };
    let hal = HalArchive::open(&path).unwrap();

    assert_eq!(hal.len(), 2170, "numero de entradas");
    assert_eq!(hal.file_len(), 435_858_837, "tamanho do arquivo");
    assert_eq!(hal.data_start(), 69_472);

    let rep = hal.validate();
    assert!(rep.gaps.is_empty(), "lacunas: {:?}", rep.gaps);
    assert!(rep.overlaps.is_empty(), "sobreposicoes: {:?}", rep.overlaps);
    assert_eq!(rep.data_end, hal.file_len(), "dados devem terminar no fim do arquivo");
    assert!(rep.is_contiguous());
    assert!(rep.duplicate_names.is_empty(), "nomes repetidos: {:?}", rep.duplicate_names);
    assert!(rep.nonzero_reserved.is_empty(), "campo +0x0C != 0: {:?}", rep.nonzero_reserved);
    assert!(!rep.header_padding_nonzero);

    // O diretorio esta na mesma ordem dos dados.
    let offsets: Vec<u32> = hal.entries().iter().map(|e| e.offset).collect();
    assert!(offsets.windows(2).all(|w| w[0] < w[1]), "diretorio fora da ordem dos dados");
}

#[test]
fn main_hal_dirs_and_extensions() {
    let Some(path) = main_hal_path() else { return };
    let hal = HalArchive::open(&path).unwrap();

    let mut per_dir: BTreeMap<u32, usize> = BTreeMap::new();
    for e in hal.entries() {
        *per_dir.entry(e.dir.as_u32()).or_default() += 1;
        assert!(e.dir.path().is_some(), "{} tem dir desconhecido {:?}", e.name, e.dir);
    }
    // So os diretorios 0,1,2,3,4,7 aparecem.
    assert_eq!(per_dir.keys().copied().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 7]);

    for e in hal.entries() {
        match e.extension().to_ascii_uppercase().as_str() {
            "WAV" => assert_eq!(e.dir, HalDir::Sound, "{}", e.name),
            "OBB" => assert_eq!(e.dir, HalDir::Obkts, "{}", e.name),
            "ANT" | "LAM" | "LEM" | "WAY" => assert_eq!(e.dir, HalDir::Maps, "{}", e.name),
            _ => {}
        }
    }
    assert_eq!(hal.entries().iter().filter(|e| e.extension().eq_ignore_ascii_case("BMP")).count(), 1421);
}

#[test]
fn main_hal_reads_on_demand() {
    let Some(path) = main_hal_path() else { return };
    let mut hal = HalArchive::open(&path).unwrap();

    // Primeiro e ultimo arquivo, mais um BMP e um WAV de magic conhecido.
    let first = hal.entries()[0].clone();
    let last = hal.entries().last().unwrap().clone();
    assert_eq!(hal.read(&first).unwrap().len(), first.size as usize);
    assert_eq!(hal.read(&last).unwrap().len(), last.size as usize);

    let tex = hal.find_in(HalDir::Gfx, "obra0326.bmp").expect("OBRA0326.BMP").clone();
    let bmp = Bmp8::parse(&hal.read(&tex).unwrap()).unwrap();
    assert_eq!((bmp.width, bmp.height), (256, 256));

    let wav = hal.entries().iter().find(|e| e.dir == HalDir::Sound).unwrap().clone();
    let mut head = [0u8; 12];
    hal.read_at(&wav, 0, &mut head).unwrap();
    assert_eq!(&head[0..4], b"RIFF");
    assert_eq!(&head[8..12], b"WAVE");
}

#[test]
fn main_hal_all_bmps_parse() {
    let Some(path) = main_hal_path() else { return };
    let mut hal = HalArchive::open(&path).unwrap();
    let bmps: Vec<_> =
        hal.entries().iter().filter(|e| e.extension().eq_ignore_ascii_case("BMP")).cloned().collect();
    // So os nomes OBRAnnnn/OBRBnnnn (4 digitos) seguem a regra fixa de tamanho;
    // OBRB00.BMP e a serie ZBR* misturam tamanhos.
    let four_digits = |n: &str, p: &str| {
        let u = n.to_ascii_uppercase();
        u.len() == 12 && u.starts_with(p) && u[4..8].bytes().all(|c| c.is_ascii_digit()) && u.ends_with(".BMP")
    };
    let (mut n_a, mut n_b) = (0, 0);
    for e in bmps {
        let data = hal.read(&e).unwrap();
        let b = Bmp8::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        if four_digits(&e.name, "OBRA") {
            assert_eq!((b.width, b.height), (256, 256), "{}", e.name);
            n_a += 1;
        }
        if four_digits(&e.name, "OBRB") {
            assert_eq!((b.width, b.height), (128, 128), "{}", e.name);
            n_b += 1;
        }
    }
    assert_eq!((n_a, n_b), (660, 660));
}
