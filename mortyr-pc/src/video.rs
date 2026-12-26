//! Videos de abertura e de fim (`front_logo` do IC.STD), lidos da pasta do MAIN.HAL.
//!
//! Cinepak, Indeo 3.2 e Indeo 5 tem decodificador proprio (docs/08 §6); qualquer
//! outro codec e pulado com aviso.

use crate::audio::Audio;
use crate::Res;
use mortyr_engine::sprite::{rect, Blend, SpriteRenderer};
use mortyr_engine::{Clip, GlFlavor, RenderOptions, Renderer};
use mortyr_formats::avi::Avi;
use mortyr_formats::video::VideoDecoder;
use sdl2::event::Event;
use sdl2::video::Window;
use sdl2::EventPump;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Nomes dos `front_logo` do IC.STD, na ordem.
pub fn front_logos(ic_text: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(ic_text)
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next()? == "front_logo").then(|| w.next().map(str::to_string)).flatten()
        })
        .collect()
}

/// Acha o arquivo sem ligar para maiusculas.
pub fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name)))
}

fn pcm_clip(avi: &Avi) -> Option<Clip> {
    let a = avi.audio.as_ref().filter(|a| a.format == 1)?;
    let n = a.channels.max(1) as usize;
    let all: Vec<f32> = match a.bits {
        8 => avi.sound.iter().map(|b| (*b as f32 - 128.0) / 128.0).collect(),
        16 => avi.sound.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
        _ => return None,
    };
    let samples = all.chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32).collect();
    Some(Clip { rate: a.rate, samples })
}

/// Toca um video; qualquer tecla ou clique pula. Devolve `false` se a janela fechou.
pub fn play(
    path: &Path,
    flavor: GlFlavor,
    window: &Window,
    events: &mut EventPump,
    renderer: &Renderer,
    audio: &mut Audio,
) -> Res<bool> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let avi = Avi::parse(&std::fs::read(path)?)?;
    let Some(mut dec) = VideoDecoder::for_avi(&avi) else {
        println!("video {name}: codec {} sem decodificador no port; pulado", avi.codec_name());
        return Ok(true);
    };
    let (w, h) = (avi.width as usize, avi.height as usize);
    let mut sprites = SpriteRenderer::new(flavor)?;
    let tex = sprites.add(w as u32, h as u32, &vec![0; w * h * 4]);
    if let Some(c) = pcm_clip(&avi) {
        audio.play_clip(Arc::new(c));
    }
    let frame = Duration::from_micros(avi.frame_us as u64);
    let start = Instant::now();
    let mut rgba = vec![255u8; w * h * 4];
    let mut shown = usize::MAX;
    let mut done = 0;
    while done < avi.frames.len() {
        for ev in events.poll_iter() {
            match ev {
                Event::Quit { .. } => {
                    audio.silence();
                    return Ok(false);
                }
                Event::KeyDown { repeat: false, .. } | Event::MouseButtonDown { .. } | Event::ControllerButtonDown { .. } => {
                    audio.silence();
                    return Ok(true);
                }
                _ => {}
            }
        }
        // O relogio manda: atrasou, decodifica os quadros que faltam sem mostrar.
        let want = ((start.elapsed().as_micros() / avi.frame_us.max(1) as u128) as usize).min(avi.frames.len() - 1);
        while done <= want {
            if let Err(e) = dec.decode(&avi.frames[done]) {
                eprintln!("video {name}, quadro {done}: {e}");
            }
            done += 1;
        }
        if shown != want {
            shown = want;
            for (o, c) in rgba.chunks_exact_mut(4).zip(dec.rgb().chunks_exact(3)) {
                o[..3].copy_from_slice(c);
            }
            sprites.update(tex, &rgba);
        }
        let (ww, wh) = window.drawable_size();
        let size = (ww as i32, wh as i32);
        renderer.clear(size, &RenderOptions { clear_color: [0.0; 3], ..Default::default() });
        let s = (ww as f32 / w as f32).min(wh as f32 / h as f32);
        let (dw, dh) = (w as f32 * s, h as f32 * s);
        let mut v = Vec::new();
        rect(&mut v, (ww as f32 - dw) / 2.0, (wh as f32 - dh) / 2.0, dw, dh, [0.0, 0.0, 1.0, 1.0], [255; 4]);
        unsafe {
            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
        }
        sprites.draw_screen(size, tex, Blend::Alpha, &v);
        window.gl_swap_window();
        std::thread::sleep(frame.min(Duration::from_millis(5)));
    }
    // Deixa o ultimo quadro um instante.
    let end = start + frame * avi.frames.len() as u32;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    audio.silence();
    Ok(true)
}
