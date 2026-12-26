//! Modo visualizador de modelos (F8 ou `--modelos`).
//!
//! Setas esquerda/direita trocam o modelo, cima/baixo a acao do ZINF, S a
//! skin, o mouse gira, a roda aproxima, Espaco pausa, `,`/`.` andam meio quadro.

use mortyr_engine::entities::{load_model, TICKS_PER_SECOND};
use mortyr_engine::{Camera, GlFlavor, ModelInstance, ModelRenderer, RenderOptions};
use mortyr_formats::{HalArchive, HalDir, ObbModel, Zinf};
use sdl2::keyboard::Keycode;
use std::f32::consts::TAU;
use std::io::{Read, Seek};

/// Trecho da animacao, em meios quadros.
struct Clip {
    label: String,
    start: i32,
    count: i32,
}

pub struct ModelViewer {
    gpu: ModelRenderer,
    files: Vec<String>,
    current: usize,
    model: Option<ObbModel>,
    note: String,
    clips: Vec<Clip>,
    clip: usize,
    skin: usize,
    /// Posicao no trecho, em meios quadros.
    tick: f32,
    playing: bool,
    yaw: f32,
    pitch: f32,
    zoom: f32,
}

impl ModelViewer {
    pub fn new<R: Read + Seek>(flavor: GlFlavor, hal: &HalArchive<R>) -> Result<Self, String> {
        let mut files: Vec<String> = hal
            .entries()
            .iter()
            .filter(|e| e.dir == HalDir::Obkts && e.extension().eq_ignore_ascii_case("OBB"))
            .map(|e| e.name.to_ascii_uppercase())
            .collect();
        files.sort();
        Ok(ModelViewer {
            gpu: ModelRenderer::new(flavor)?,
            files,
            current: 0,
            model: None,
            note: String::new(),
            clips: Vec::new(),
            clip: 0,
            skin: 0,
            tick: 0.0,
            playing: true,
            // De frente para o modelo, um pouco de lado e de cima.
            yaw: 0.6 * TAU,
            pitch: -0.15,
            zoom: 1.0,
        })
    }

    pub fn select_file(&mut self, name: &str) -> bool {
        let want = name.to_ascii_uppercase();
        let want = if want.contains('.') { want } else { format!("{want}.OBB") };
        match self.files.iter().position(|f| *f == want) {
            Some(i) => {
                self.current = i;
                true
            }
            None => false,
        }
    }

    pub fn load<R: Read + Seek>(&mut self, hal: &mut HalArchive<R>, zinf: &Zinf) {
        let file = &self.files[self.current];
        self.gpu.clear();
        self.model = None;
        self.clips.clear();
        (self.clip, self.skin, self.tick, self.zoom) = (0, 0, 0.0, 1.0);
        self.note.clear();
        match load_model(hal, file) {
            Ok(Some(m)) => {
                self.gpu.add(&m);
                let frames = m.frame_count() as i32;
                self.clips.push(Clip { label: "todos os quadros".into(), start: 0, count: (frames * 2 - 1).max(1) });
                for (actor, op, a) in zinf.actions_of(file) {
                    let name = actor.action_name(op);
                    let mark = if name.inferred { " (deduzido)" } else { "" };
                    let out = if (a.start + (a.count - 1).max(0)) / 2 >= frames { " [fora do modelo]" } else { "" };
                    self.clips.push(Clip {
                        label: format!("{} {} op {}: {}{mark}{out}", actor.number, actor.name, op.number, name.text),
                        start: a.start,
                        count: a.count.max(1),
                    });
                }
                self.model = Some(m);
            }
            Ok(None) => self.note = "tipo MORF/STAR: ver docs/04-modelos.md".into(),
            Err(e) => self.note = e,
        }
    }

    /// Escolhe a primeira acao cujo rotulo contem o texto, ou pelo numero.
    pub fn select_clip(&mut self, what: &str) -> bool {
        let found = match what.parse::<usize>() {
            Ok(n) => (n < self.clips.len()).then_some(n),
            Err(_) => self.clips.iter().position(|c| c.label.contains(what)),
        };
        if let Some(i) = found {
            self.clip = i;
            self.tick = 0.0;
        }
        found.is_some()
    }

    pub fn set_skin(&mut self, n: usize) {
        self.skin = n;
    }

    pub fn set_tick(&mut self, t: f32) {
        self.tick = t;
        self.playing = false;
    }

    pub fn set_yaw(&mut self, degrees: f32) {
        self.yaw = degrees.to_radians();
    }

    pub fn rotate(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx * 0.008).rem_euclid(TAU);
        self.pitch = (self.pitch - dy * 0.005).clamp(-1.5, 1.5);
    }

    pub fn wheel(&mut self, y: i32) {
        self.zoom = (self.zoom * 0.88f32.powi(y)).clamp(0.15, 6.0);
    }

    /// `true` se a tecla foi usada.
    pub fn key<R: Read + Seek>(&mut self, k: Keycode, hal: &mut HalArchive<R>, zinf: &Zinf) -> bool {
        let n = self.files.len();
        let c = self.clips.len().max(1);
        match k {
            Keycode::Right | Keycode::Left => {
                self.current = (self.current + if k == Keycode::Right { 1 } else { n - 1 }) % n;
                self.load(hal, zinf);
            }
            Keycode::Down | Keycode::Up => {
                self.clip = (self.clip + if k == Keycode::Down { 1 } else { c - 1 }) % c;
                self.tick = 0.0;
            }
            Keycode::S => self.skin = (self.skin + 1) % self.model.as_ref().map_or(1, |m| m.skins.max(1)),
            Keycode::Space => self.playing = !self.playing,
            Keycode::Comma | Keycode::Period => {
                self.playing = false;
                self.tick = self.tick.floor() + if k == Keycode::Period { 1.0 } else { -1.0 };
            }
            _ => return false,
        }
        true
    }

    /// Avanca `dt` segundos.
    pub fn advance(&mut self, dt: f32) {
        if self.playing {
            self.tick += dt * TICKS_PER_SECOND;
        }
        if let Some(c) = self.clips.get(self.clip) {
            self.tick = self.tick.rem_euclid(c.count as f32);
        }
    }

    fn frame(&self) -> f32 {
        self.clips.get(self.clip).map_or(0.0, |c| (c.start as f32 + self.tick) / 2.0)
    }

    pub fn draw(&self, viewport: (i32, i32), opt: &RenderOptions) {
        let Some(m) = &self.model else { return };
        // Enquadra pela caixa do primeiro quadro do trecho.
        // MORF e STAR sao explosoes: enquadra o maior quadro, nao o primeiro.
        let special = m.textures.is_empty() || m.level_size[0] == (256, 1);
        let first = if special { m.frame_count() - 1 } else { self.clips[self.clip].start.max(0) as usize / 2 };
        let (lo, hi) = m.bounds(first);
        let mid: [f32; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0);
        let radius = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f32>().sqrt().max(4.0) / 2.0;
        let mut cam = Camera { pos: mid, yaw: self.yaw, pitch: self.pitch };
        let back = cam.forward().map(|v| -v * radius * 1.9 * self.zoom);
        cam.translate(back);
        self.gpu.draw(
            &cam,
            viewport,
            opt,
            &[ModelInstance {
                model: 0,
                skin: self.skin,
                frame: self.frame(),
                pos: [0.0; 3],
                angle: 0.0,
                tilt: 0.0,
                scale: 1.0,
                color: [1.0; 3],
                lamps: Vec::new(),
            }],
        );
    }

    pub fn hud(&self) -> Vec<String> {
        let mut out = vec![format!("{} ({}/{})", self.files[self.current], self.current + 1, self.files.len())];
        match &self.model {
            Some(m) => {
                let c = &self.clips[self.clip];
                let (w, h) = m.texture(self.skin).map_or((0, 0), |t| (t.width, t.height));
                out.push(format!(
                    "{} vertices, {} faces, {} quadros, skin {}/{} ({w}x{h})",
                    m.verts_per_frame,
                    m.faces.len(),
                    m.frame_count(),
                    self.skin + 1,
                    m.skins
                ));
                out.push(format!("acao {}/{}: {}", self.clip, self.clips.len() - 1, c.label));
                out.push(format!(
                    "quadro {:.2} (trecho {:.1} a {:.1}){}",
                    self.frame(),
                    c.start as f32 / 2.0,
                    (c.start + c.count - 1) as f32 / 2.0,
                    if self.playing { "" } else { " PAUSADO" }
                ));
            }
            None => out.push(self.note.clone()),
        }
        out.push(String::new());
        out.push("esq/dir modelo  cima/baixo acao  S skin  mouse gira  roda zoom  espaco pausa  F8 volta".into());
        out
    }
}
