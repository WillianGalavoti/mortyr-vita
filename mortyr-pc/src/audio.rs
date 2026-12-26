//! Saida de som: o mixer do motor num dispositivo do SDL2.

use mortyr_engine::game::Cue;
use mortyr_engine::{Camera, Clip, Mixer};
use mortyr_formats::glos::SoundTable;
use mortyr_formats::{HalArchive, HalDir, Level};
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::Arc;

/// Primeiro numero dos sons de ambiente da etapa.
const AMBIENT: i32 = 0x74;

struct Output(Mixer);

impl AudioCallback for Output {
    type Channel = f32;
    fn callback(&mut self, out: &mut [f32]) {
        self.0.fill(out);
    }
}

pub struct Audio {
    /// `None` = maquina sem som; o resto do jogo segue igual.
    device: Option<AudioDevice<Output>>,
    table: SoundTable,
    /// Sons ja lidos, pelo nome do arquivo.
    clips: HashMap<String, Option<Arc<Clip>>>,
    /// Imprime cada som (roteiros de teste).
    pub trace: bool,
}

impl Audio {
    pub fn new(sdl: &sdl2::Sdl, table: SoundTable) -> Audio {
        let want = AudioSpecDesired { freq: Some(44100), channels: Some(2), samples: Some(1024) };
        let device = sdl
            .audio()
            .and_then(|a| a.open_playback(None, &want, |spec| Output(Mixer::new(spec.freq as u32))))
            .inspect_err(|e| eprintln!("sem som: {e}"))
            .ok();
        if let Some(d) = &device {
            d.resume();
        }
        Audio { device, table, clips: HashMap::new(), trace: false }
    }

    pub fn listen(&mut self, c: &Camera) {
        if let Some(d) = &mut self.device {
            d.lock().0.listen(c.pos, c.right());
        }
    }

    /// De vez em quando soa ao longe um dos sons de ambiente da etapa. Quem os
    /// dispara no exe nao foi achado: intervalo e distancia sao escolha.
    pub fn ambience<R: Read + Seek>(&mut self, hal: &mut HalArchive<R>, level: &Level, tick: i32, ear: [f32; 3]) {
        const EVERY: i32 = 300;
        if tick % EVERY != EVERY / 3 || level.stage.ambient.is_empty() {
            return;
        }
        let turn = (tick / EVERY) as usize;
        let n = level.stage.ambient.keys().nth(turn * 5 % level.stage.ambient.len()).copied().unwrap_or(0);
        let (s, c) = (turn as f32 * 2.4).sin_cos();
        self.play(hal, level, Cue::Number(AMBIENT + n), Some([ear[0] + s * 300.0, ear[1] + c * 300.0, ear[2]].map(|v| v as i32)));
    }

    /// 0..1.
    pub fn set_volume(&mut self, v: f32) {
        if let Some(d) = &mut self.device {
            d.lock().0.volume = v;
        }
    }

    /// Som sem lugar no mundo (videos).
    pub fn play_clip(&mut self, clip: Arc<Clip>) {
        if let Some(d) = &mut self.device {
            d.lock().0.play(-1000, clip, None, 1.0);
        }
    }

    pub fn silence(&mut self) {
        if let Some(d) = &mut self.device {
            d.lock().0.stop_all();
        }
    }

    pub fn play<R: Read + Seek>(&mut self, hal: &mut HalArchive<R>, level: &Level, cue: Cue, pos: Option<[i32; 3]>) {
        let id = match cue {
            Cue::Event(name) => self.table.event(name),
            Cue::Number(n) | Cue::Quiet(n) => n,
        };
        let volume = if matches!(cue, Cue::Quiet(_)) { 0.5 } else { 1.0 };
        let def = self.table.sounds.get(&id);
        // `glos N arquivo` da etapa ocupa o numero 116 + N (0x495990).
        let local = level.stage.ambient.get(&(id - AMBIENT));
        let Some(file) = local.or(def.map(|d| &d.file)).cloned() else { return };
        let range = def.map_or(100.0, |d| d.range);
        if self.trace {
            println!("som: {id} {file} {pos:?}");
        }
        let clip = self.clips.entry(file.to_uppercase()).or_insert_with(|| {
            let e = hal.find_in(HalDir::Sound, &file).cloned()?;
            Clip::parse(&hal.read(&e).ok()?).map(Arc::new)
        });
        if let (Some(d), Some(c)) = (&mut self.device, clip) {
            d.lock().0.play(id, c.clone(), pos.map(|p| (p.map(|c| c as f32), range)), volume);
        } else if self.trace {
            println!("som: {file} nao foi lido");
        }
    }
}
