//! Decodifica um AVI Indeo e grava os planos Y, U, V de todos os quadros, para
//! comparar com outro decodificador: `video_yuv ENTRADA.avi SAIDA.yuv`.

use mortyr_formats::avi::Avi;
use mortyr_formats::video::VideoDecoder;
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let avi = Avi::parse(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let mut d = VideoDecoder::for_avi(&avi).expect("codec");
    for (i, f) in avi.frames.iter().enumerate() {
        if let Err(e) = d.decode(f) {
            println!("quadro {i} ({} bytes): {e}", f.len());
        }
        let planes = match &d {
            VideoDecoder::Cinepak(_) => panic!("Cinepak ja sai em RGB"),
            VideoDecoder::Indeo3(d) => d.planes(),
            VideoDecoder::Indeo5(d) => d.planes(),
        };
        out.write_all(&planes).unwrap();
    }
}
