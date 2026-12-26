//! Mixer em Rust puro: soma as vozes em estereo `f32`. Quem abre o dispositivo
//! (SDL2 no PC e no Vita) so chama [`Mixer::fill`].
//!
//! Como no jogo, cada numero de som tem um unico buffer: tocar de novo
//! recomeca o som (0x4947a0). A atenuacao e a do DirectSound3D com distancia
//! minima 1 sobre a posicao dividida pelo alcance do GLOS.STD.

use std::sync::Arc;

/// Som decodificado, mono.
pub struct Clip {
    pub rate: u32,
    pub samples: Vec<f32>,
}

impl Clip {
    /// WAV PCM de 8 ou 16 bits; `None` se o formato for outro.
    pub fn parse(d: &[u8]) -> Option<Clip> {
        let u16_at = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?));
        let u32_at = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?));
        if d.get(..4)? != b"RIFF" || d.get(8..12)? != b"WAVE" {
            return None;
        }
        let (mut at, mut format) = (12, None);
        loop {
            let len = u32_at(at + 4)? as usize;
            let body = at + 8;
            match d.get(at..at + 4)? {
                b"fmt " => format = Some((u16_at(body)?, u16_at(body + 2)?, u32_at(body + 4)?, u16_at(body + 14)?)),
                b"data" => {
                    let (1, channels, rate, bits) = format? else { return None };
                    let raw = &d[body.min(d.len())..(body + len).min(d.len())];
                    let all: Vec<f32> = match bits {
                        8 => raw.iter().map(|b| (*b as f32 - 128.0) / 128.0).collect(),
                        16 => raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
                        _ => return None,
                    };
                    let n = channels.max(1) as usize;
                    let samples = all.chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32).collect();
                    return (rate > 0).then_some(Clip { rate, samples });
                }
                _ => {}
            }
            at = body + len + (len & 1);
        }
    }
}

struct Voice {
    id: i32,
    clip: Arc<Clip>,
    at: f64,
    /// Posicao no mundo e alcance; `None` = igual nos dois lados.
    place: Option<([f32; 3], f32)>,
    volume: f32,
    gain: [f32; 2],
}

pub struct Mixer {
    rate: f64,
    pub volume: f32,
    voices: Vec<Voice>,
    ear: [f32; 3],
    right: [f32; 3],
}

impl Mixer {
    pub fn new(rate: u32) -> Mixer {
        Mixer { rate: rate as f64, volume: 0.6, voices: Vec::new(), ear: [0.0; 3], right: [1.0, 0.0, 0.0] }
    }

    pub fn play(&mut self, id: i32, clip: Arc<Clip>, place: Option<([f32; 3], f32)>, volume: f32) {
        self.voices.retain(|v| v.id != id);
        let gain = self.gain(place).map(|g| g * volume);
        self.voices.push(Voice { id, clip, at: 0.0, place, volume, gain });
    }

    pub fn stop_all(&mut self) {
        self.voices.clear();
    }

    pub fn playing(&self) -> usize {
        self.voices.len()
    }

    /// Ouvido do jogador: posicao e direcao da direita.
    pub fn listen(&mut self, ear: [f32; 3], right: [f32; 3]) {
        (self.ear, self.right) = (ear, right);
    }

    /// Ganho esquerdo e direito.
    fn gain(&self, place: Option<([f32; 3], f32)>) -> [f32; 2] {
        let Some((pos, range)) = place else { return [1.0; 2] };
        let d: [f32; 3] = std::array::from_fn(|k| pos[k] - self.ear[k]);
        let dist = d.iter().map(|c| c * c).sum::<f32>().sqrt();
        let volume = (range / dist.max(1.0)).min(1.0);
        // Perto do ouvido o lado deixa de importar.
        let side = (0..3).map(|k| d[k] * self.right[k]).sum::<f32>() / dist.max(range * 0.5).max(1.0);
        [volume * (1.0 - side.max(0.0) * 0.8), volume * (1.0 + side.min(0.0) * 0.8)]
    }

    /// Preenche amostras intercaladas (esquerda, direita).
    pub fn fill(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let frames = (out.len() / 2).max(1) as f32;
        for i in 0..self.voices.len() {
            let goal = self.gain(self.voices[i].place).map(|g| g * self.voices[i].volume);
            let v = &mut self.voices[i];
            let step = v.clip.rate as f64 / self.rate;
            // O ganho desliza ao longo do bloco para nao estalar.
            let slide = [(goal[0] - v.gain[0]) / frames, (goal[1] - v.gain[1]) / frames];
            for f in out.chunks_exact_mut(2) {
                let k = v.at as usize;
                let Some(a) = v.clip.samples.get(k) else { break };
                let b = v.clip.samples.get(k + 1).unwrap_or(a);
                let s = (a + (b - a) * v.at.fract() as f32) * self.volume;
                for c in 0..2 {
                    v.gain[c] += slide[c];
                    f[c] += s * v.gain[c];
                }
                v.at += step;
            }
        }
        self.voices.retain(|v| (v.at as usize) < v.clip.samples.len());
        out.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(bits: u16, data: &[u8]) -> Vec<u8> {
        let mut d = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        d.extend(1000u32.to_le_bytes());
        d.extend([0; 4]);
        d.extend([bits as u8 / 8, 0, bits as u8, 0]);
        d.extend(b"data");
        d.extend((data.len() as u32).to_le_bytes());
        d.extend(data);
        d
    }

    #[test]
    fn wav_of_8_and_16_bits() {
        assert_eq!(Clip::parse(&wav(8, &[128, 192, 0])).unwrap().samples, [0.0, 0.5, -1.0]);
        assert_eq!(Clip::parse(&wav(16, &[0, 0x40, 0, 0x80])).unwrap().samples, [0.5, -1.0]);
        assert!(Clip::parse(b"RIFF").is_none());
    }

    #[test]
    fn distance_and_side() {
        let mut m = Mixer::new(1000);
        m.volume = 1.0;
        let clip = Arc::new(Clip { rate: 1000, samples: vec![0.5; 64] });
        // A 200 unidades para a direita, com alcance 100: metade do volume, mais forte na direita.
        m.play(1, clip.clone(), Some(([200.0, 0.0, 0.0], 100.0)), 1.0);
        let mut out = [0.0; 32];
        m.fill(&mut out);
        assert!((out[1] - 0.25).abs() < 1e-4 && out[0] < out[1] * 0.3, "{out:?}");
        // O mesmo numero recomeca em vez de somar.
        m.play(1, clip, None, 1.0);
        m.fill(&mut out);
        assert_eq!((out[0], out[1], m.playing()), (0.5, 0.5, 1));
        m.fill(&mut [0.0; 256]);
        assert_eq!(m.playing(), 0);
    }
}
