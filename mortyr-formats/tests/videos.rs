//! Videos do CD (pasta do MAIN.HAL). Pulado se os arquivos nao existem.

use mortyr_formats::avi::Avi;
use mortyr_formats::video::VideoDecoder;
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

#[test]
fn the_cd_videos_parse_and_decode() {
    let expect = [
        ("Interplay.avi", "IV32", 640, 239),
        ("HD.AVI", "cvid", 320, 165),
        ("MIRAGE.AVI", "cvid", 640, 270),
        ("INTRO.AVI", "IV50", 400, 2084),
        ("OUTRO.AVI", "IV50", 512, 501),
    ];
    for (name, codec, w, frames) in expect {
        let Ok(d) = std::fs::read(data_dir().join(name)) else {
            eprintln!("AVISO: {name} nao encontrado; pulado");
            continue;
        };
        let avi = Avi::parse(&d).unwrap();
        assert_eq!(avi.codec_name().to_lowercase(), codec.to_lowercase(), "{name}");
        assert_eq!(avi.width, w, "{name}");
        assert_eq!(avi.frames.len(), frames, "{name}");
        assert!(avi.audio.as_ref().is_some_and(|a| a.format == 1), "{name}: audio PCM");
        assert!(!avi.sound.is_empty(), "{name}");
        let mut dec = VideoDecoder::for_avi(&avi).expect(codec);
        let mut lit = 0;
        // O INTRO inteiro demora sem otimizacao; o comeco ja passa por todos os casos.
        for (i, f) in avi.frames.iter().take(400).enumerate() {
            dec.decode(f).unwrap_or_else(|e| panic!("{name}, quadro {i}: {e}"));
            if i == frames.min(400) / 2 {
                lit = dec.rgb().iter().filter(|&&v| v > 16).count();
            }
        }
        assert!(lit > dec.rgb().len() / 20, "{name}: quadro do meio quase preto ({lit})");
    }
}

/// Soma de controle dos planos Y, U, V. Os valores esperados sao os de quadros
/// iguais, ponto a ponto, aos do ffmpeg 9.1 (docs/08 §6).
#[test]
fn indeo_matches_the_reference_decoder() {
    for (name, count, want) in [("Interplay.avi", 239, 0x30aeeb7ebd85d0ebu64), ("INTRO.AVI", 400, 0x911dd38f3a7d9020), ("OUTRO.AVI", 501, 0x74c3e5df6ab51368)] {
        let Ok(d) = std::fs::read(data_dir().join(name)) else { continue };
        let avi = Avi::parse(&d).unwrap();
        let mut dec = VideoDecoder::for_avi(&avi).unwrap();
        let mut sum = 0xcbf2_9ce4_8422_2325u64;
        for f in avi.frames.iter().take(count) {
            dec.decode(f).unwrap();
            let planes = match &dec {
                VideoDecoder::Indeo3(d) => d.planes(),
                VideoDecoder::Indeo5(d) => d.planes(),
                VideoDecoder::Cinepak(_) => unreachable!(),
            };
            for c in planes.chunks(8) {
                let mut b = [0; 8];
                b[..c.len()].copy_from_slice(c);
                sum = (sum ^ u64::from_le_bytes(b)).wrapping_mul(0x100_0000_01b3).rotate_left(23);
            }
        }
        assert_eq!(sum, want, "{name}: {sum:#x}");
    }
}

/// Dados cortados ou trocados dao erro, nunca panico nem leitura fora do lugar.
#[test]
fn damaged_frames_do_not_panic() {
    for name in ["Interplay.avi", "OUTRO.AVI"] {
        let Ok(d) = std::fs::read(data_dir().join(name)) else { continue };
        let avi = Avi::parse(&d).unwrap();
        let mut dec = VideoDecoder::for_avi(&avi).unwrap();
        let mut seed = 1u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for f in avi.frames.iter().filter(|f| !f.is_empty()).take(60) {
            for _ in 0..4 {
                let mut bad = f.clone();
                for _ in 0..3 {
                    // O cabecalho do Indeo 3 tem conferencia propria: estraga depois dele.
                    let at = 48 + random() % bad.len().saturating_sub(48).max(1);
                    if let Some(b) = bad.get_mut(at) {
                        *b = random() as u8;
                    }
                }
                let _ = dec.decode(&bad);
                bad.truncate(random() % f.len());
                let _ = dec.decode(&bad);
            }
            let _ = dec.decode(f);
        }
    }
}
