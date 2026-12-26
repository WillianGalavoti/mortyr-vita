//! `GLOS.STD`: numero -> arquivo WAV e evento do jogo -> numero do som.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub file: String,
    /// Distancia em que o som ainda toca no volume cheio (divide a posicao em 0x4947a0).
    pub range: f32,
}

#[derive(Debug, Clone, Default)]
pub struct SoundTable {
    pub sounds: BTreeMap<i32, SoundDef>,
    events: BTreeMap<String, i32>,
}

impl SoundTable {
    pub fn parse(data: &[u8]) -> SoundTable {
        let text = String::from_utf8_lossy(data);
        let mut t = SoundTable::default();
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            let w: Vec<&str> =
                code.split(|c: char| c.is_whitespace() || c == '=' || c == ';').filter(|s| !s.is_empty()).collect();
            match w.as_slice() {
                ["end" | "eof", ..] => break,
                ["odglos", n, file, range, ..] => {
                    if let (Ok(n), Ok(range)) = (n.parse(), range.parse::<f32>()) {
                        t.sounds.insert(n, SoundDef { file: file.to_string(), range: range.max(1.0) });
                    }
                }
                [event, n] => {
                    if let Ok(n) = n.parse() {
                        t.events.insert(event.to_string(), n);
                    }
                }
                _ => {}
            }
        }
        t
    }

    /// Som do evento; -1 = nenhum.
    pub fn event(&self, name: &str) -> i32 {
        self.events.get(name).copied().unwrap_or(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_and_files() {
        let t = SoundTable::parse(b" // x\n boh_rana = 26 // y\n podnies_bron_a = 5;\n odglos  2 butla.wav 200 // *\n end\n");
        assert_eq!((t.event("boh_rana"), t.event("podnies_bron_a"), t.event("nada")), (26, 5, -1));
        assert_eq!(t.sounds[&2], SoundDef { file: "butla.wav".into(), range: 200.0 });
    }
}
