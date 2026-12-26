//! Ferramenta de desenvolvimento (`--procurar-quadros PASTA`): acha onde um quadro
//! de video foi gravado, comparando-o com a cena vista de muitos pontos do nivel.
//!
//! Cada quadro e um arquivo `.rgb` de 48x36 pontos (RGB de 8 bits, sem cabecalho).

use crate::viewer::Viewer;
use crate::Res;
use mortyr_engine::camera::EYE_HEIGHT;
use mortyr_engine::{Camera, RenderOptions, Renderer};
use std::f32::consts::TAU;
use std::path::Path;

const W: usize = 48;
const H: usize = 36;
/// Distancia entre os pontos testados, em unidades do jogo.
const GRID: i32 = 100;
const YAWS: usize = 32;
const PITCHES: [f32; 4] = [0.0, 0.3, -0.25, -0.5];
/// Lugares guardados por quadro para o ajuste fino.
const KEEP: usize = 12;

/// Pontos que nao mostram a cena: registro, painel, legenda do quadro e arma.
fn masked(x: usize, y: usize) -> bool {
    y >= 32 || y < 3 && x < 16 || x >= 22 && y >= 20
}

/// Raiz da cor, sem a media e com norma 1: o produto interno e a correlacao.
fn feature(rgb: &[u8]) -> Vec<f32> {
    let mut v = Vec::with_capacity(W * H * 3);
    for y in 0..H {
        for x in (0..W).filter(|x| !masked(*x, y)) {
            let o = (y * W + x) * 3;
            v.extend(rgb[o..o + 3].iter().map(|c| (*c as f32).sqrt()));
        }
    }
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    v.iter_mut().for_each(|x| *x -= mean);
    let len = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.0);
    v.iter_mut().for_each(|x| *x /= len);
    v
}

fn shot(v: &mut Viewer, r: &mut Renderer, opt: &RenderOptions, c: Camera) -> Vec<f32> {
    v.camera = c;
    let vis = v.visible(true);
    let (w, h) = (W * 2, H * 2);
    v.draw(r, (w as i32, h as i32), opt, vis.as_deref());
    let big = r.read_pixels(w as i32, h as i32);
    let mut small = vec![0u8; W * H * 3];
    for (i, s) in small.iter_mut().enumerate() {
        let (x, y, k) = (i / 3 % W, i / 3 / W, i % 3);
        let at = |dx: usize, dy: usize| big[((y * 2 + dy) * w + x * 2 + dx) * 3 + k] as u32;
        *s = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
    }
    feature(&small)
}

pub fn run(v: &mut Viewer, r: &mut Renderer, opt: &RenderOptions, dir: &Path) -> Res<()> {
    let mut frames = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "rgb") {
            let raw = std::fs::read(&p)?;
            if raw.len() != W * H * 3 {
                return Err(format!("{}: esperava {W}x{H} RGB", p.display()).into());
            }
            frames.push((p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), feature(&raw), Vec::<(f32, Camera)>::new()));
        }
    }
    frames.sort_by(|a, b| a.0.cmp(&b.0));
    v.show_objects = false;
    let mut eyes: Vec<[f32; 3]> = Vec::new();
    for c in &v.scene.chunks {
        let steps = |k: usize| {
            let n = (c.half[k] * 2 / GRID).max(1);
            (0..n).map(move |i| c.center[k] - c.half[k] + (2 * i + 1) * c.half[k] / n)
        };
        for x in steps(0) {
            for y in steps(1) {
                let top = [x as f32, y as f32, c.center[2] as f32];
                if let Some(h) = v.game.world.ray(top, [0.0, 0.0, 1.0], c.half[2] as f32 * 2.0 + 64.0, true) {
                    eyes.push([h.pos[0], h.pos[1], h.pos[2] - EYE_HEIGHT]);
                }
            }
        }
    }
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    for eye in &eyes {
        for i in 0..YAWS {
            for pitch in PITCHES {
                let c = Camera { pos: *eye, yaw: i as f32 * TAU / YAWS as f32, pitch };
                let f = shot(v, r, opt, c);
                for (_, want, best) in frames.iter_mut() {
                    let s = dot(&f, want);
                    if best.len() < KEEP || s > best[KEEP - 1].0 {
                        best.push((s, c));
                        best.sort_by(|a, b| b.0.total_cmp(&a.0));
                        best.truncate(KEEP);
                    }
                }
            }
        }
    }
    for (name, want, best) in frames.iter_mut() {
        for (s, c) in best.iter_mut() {
            let (mut step, mut turn) = (GRID as f32 / 2.0, 0.13);
            while step > 2.0 {
                let mut better = false;
                for k in 0..10 {
                    let mut d = *c;
                    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                    match k / 2 {
                        a @ 0..=2 => d.pos[a] += sign * step,
                        3 => d.yaw += sign * turn,
                        _ => d.pitch += sign * turn,
                    }
                    let n = dot(&shot(v, r, opt, d), want);
                    if n > *s {
                        (*s, *c, better) = (n, d, true);
                    }
                }
                if !better {
                    (step, turn) = (step / 2.0, turn / 2.0);
                }
            }
        }
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (s, c) = best[0];
        println!(
            "quadro {name} nivel {} nota {s:.3} --pos {:.0},{:.0},{:.0} --ang {} --incl {:.1}",
            v.level_no, c.pos[0], c.pos[1], c.pos[2], c.game_angle(), c.pitch.to_degrees()
        );
    }
    println!("nivel {}: {} pontos", v.level_no, eyes.len());
    Ok(())
}
