//! Leitor de AVI (RIFF) para os videos do CD: so o que eles usam.
//!
//! Videos do Mortyr [CONFIRMADO pelos cabecalhos]:
//! - `Interplay.avi`: 640x320, 15 q/s, Indeo 3.2 (`IV32`), PCM 22050 Hz mono.
//! - `HD.AVI`: 320x240, 30 q/s, Cinepak (`cvid`), PCM 11025 Hz mono.
//! - `MIRAGE.AVI`: 640x480, 15 q/s, Cinepak, PCM 22050 Hz estereo.
//! - `INTRO.AVI`: 400x300, 15 q/s, Indeo 5 (`IV50`), PCM 22050 Hz estereo.
//! - `OUTRO.AVI`: 512x384, 15 q/s, Indeo 5, PCM 22050 Hz mono.

use std::fmt;

#[derive(Debug)]
pub struct AviError(pub String);

impl fmt::Display for AviError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AviError {}

fn err<T>(s: &str) -> Result<T, AviError> {
    Err(AviError(s.to_string()))
}

#[derive(Debug, Clone, Default)]
pub struct AviAudio {
    pub format: u16,
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
}

#[derive(Debug, Clone)]
pub struct Avi {
    pub width: u32,
    pub height: u32,
    /// Microssegundos por quadro.
    pub frame_us: u32,
    /// Codec do video (`cvid`, `IV32`, `IV50`...).
    pub codec: [u8; 4],
    pub audio: Option<AviAudio>,
    /// Quadros de video, na ordem (vazio = repete o anterior).
    pub frames: Vec<Vec<u8>>,
    /// Audio PCM de todos os pedacos, emendado.
    pub sound: Vec<u8>,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// Percorre os pedacos de `d[from..to]`, entrando nas listas.
fn walk(d: &[u8], from: usize, to: usize, f: &mut dyn FnMut(&[u8; 4], &[u8], Option<&[u8; 4]>)) {
    let mut at = from;
    while at + 8 <= to {
        let id: [u8; 4] = d[at..at + 4].try_into().unwrap();
        let len = u32_at(d, at + 4).unwrap_or(0) as usize;
        let body = at + 8;
        let end = (body + len).min(to);
        if &id == b"LIST" && body + 4 <= end {
            let kind: [u8; 4] = d[body..body + 4].try_into().unwrap();
            f(&id, &d[body + 4..end], Some(&kind));
            walk(d, body + 4, end, f);
        } else {
            f(&id, &d[body..end], None);
        }
        at = body + len + (len & 1);
    }
}

impl Avi {
    pub fn parse(d: &[u8]) -> Result<Avi, AviError> {
        if d.get(..4) != Some(b"RIFF") || d.get(8..12) != Some(b"AVI ") {
            return err("nao e AVI");
        }
        let mut avi = Avi {
            width: 0,
            height: 0,
            frame_us: 66_666,
            codec: [0; 4],
            audio: None,
            frames: Vec::new(),
            sound: Vec::new(),
        };
        // Tipo de cada fluxo, na ordem dos `strh`.
        let mut kinds: Vec<[u8; 4]> = Vec::new();
        let mut video = None;
        let mut audio = None;
        walk(d, 12, d.len(), &mut |id, body, _| match id {
            b"avih" => {
                avi.frame_us = u32_at(body, 0).unwrap_or(66_666).max(1);
                avi.width = u32_at(body, 32).unwrap_or(0);
                avi.height = u32_at(body, 36).unwrap_or(0);
            }
            b"strh" => {
                let kind: [u8; 4] = body.get(..4).and_then(|k| k.try_into().ok()).unwrap_or([0; 4]);
                if &kind == b"vids" && video.is_none() {
                    video = Some(kinds.len());
                    avi.codec = body.get(4..8).and_then(|k| k.try_into().ok()).unwrap_or([0; 4]);
                }
                if &kind == b"auds" && audio.is_none() {
                    audio = Some(kinds.len());
                }
                kinds.push(kind);
            }
            b"strf" if kinds.last() == Some(b"auds") && avi.audio.is_none() => {
                avi.audio = Some(AviAudio {
                    format: u16_at(body, 0).unwrap_or(0),
                    channels: u16_at(body, 2).unwrap_or(1),
                    rate: u32_at(body, 4).unwrap_or(22050),
                    bits: u16_at(body, 14).unwrap_or(16),
                });
            }
            b"strf" if kinds.last() == Some(b"vids") => {
                // BITMAPINFOHEADER: biCompression em +16 vale mais que o fccHandler.
                if let Some(c) = body.get(16..20).and_then(|k| <[u8; 4]>::try_from(k).ok()) {
                    if c != [0; 4] {
                        avi.codec = c;
                    }
                }
            }
            _ => {
                // Pedacos do `movi`: "00dc", "01wb"...
                if id[0].is_ascii_digit() && id[1].is_ascii_digit() {
                    let n = ((id[0] - b'0') * 10 + (id[1] - b'0')) as usize;
                    if Some(n) == video && (id[2..] == *b"dc" || id[2..] == *b"db") {
                        avi.frames.push(body.to_vec());
                    } else if Some(n) == audio && id[2..] == *b"wb" {
                        avi.sound.extend_from_slice(body);
                    }
                }
            }
        });
        if avi.width == 0 || avi.height == 0 {
            return err("AVI sem tamanho");
        }
        Ok(avi)
    }

    pub fn codec_name(&self) -> String {
        String::from_utf8_lossy(&self.codec).into_owned()
    }
}
