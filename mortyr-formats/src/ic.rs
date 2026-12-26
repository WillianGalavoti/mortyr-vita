//! `IC.STD`: configuracao geral do jogo em texto (`comando [=] numeros`).
//!
//! So os comandos usados pelo port tem acesso proprio; os demais ficam em
//! [`IcFile::values`].

/// Cores das 32 lampadas do editor embutidas no exe (0x4bb338), em R, G, B.
/// O `IC.STD` do CD redefine quase todas.
const DEFAULT_LAMPS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [64, 255, 255],
    [255, 64, 64],
    [32, 32, 255],
    [0, 0, 255],
    [0, 255, 0],
    [255, 0, 0],
    [255, 64, 32],
];

#[derive(Debug, Clone, Default)]
pub struct IcFile {
    lines: Vec<(String, Vec<f32>)>,
}

impl IcFile {
    pub fn parse(data: &[u8]) -> IcFile {
        let text = String::from_utf8_lossy(data);
        let lines = text
            .lines()
            .map(|l| l.split("//").next().unwrap_or(""))
            .filter_map(|l| {
                let mut words = l.split(|c: char| c.is_whitespace() || c == '=').filter(|w| !w.is_empty());
                let key = words.next()?.to_ascii_lowercase();
                if key == "rem" {
                    return None;
                }
                Some((key, words.map_while(|w| w.parse().ok()).collect()))
            })
            .collect();
        IcFile { lines }
    }

    /// Numeros de cada linha com o comando `key`, na ordem do arquivo.
    pub fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a [f32]> + 'a {
        self.lines.iter().filter(move |l| l.0 == key).map(|l| l.1.as_slice())
    }

    /// Nivel onde o jogo comeca (`poziom = 41 50`: "First Steps").
    pub fn first_level(&self) -> i32 {
        self.values("poziom").next().and_then(|v| v.first()).map_or(1, |n| *n as i32)
    }

    /// `zamglenie_*` em R, G, B 0..1 (no arquivo B, G, R).
    pub fn fog_color(&self, key: &str) -> [f32; 3] {
        match self.values(key).next() {
            Some([b, g, r, ..]) => [*r, *g, *b].map(|c| c / 255.0),
            _ => [0.0; 3],
        }
    }

    /// Cores das 32 lampadas, em R, G, B (no arquivo estao em B, G, R).
    pub fn lamp_colors(&self) -> [[u8; 3]; 32] {
        let mut out = [[255; 3]; 32];
        out[..8].copy_from_slice(&DEFAULT_LAMPS);
        for v in self.values("set_kolor_swiatla") {
            if let [n, b, g, r, ..] = *v {
                if let Some(c) = out.get_mut(n as usize) {
                    *c = [r as u8, g as u8, b as u8];
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_colors_are_bgr_and_override_defaults() {
        let ic = IcFile::parse(b"rem set_kolor_swiatla 1 = 9 9 9\r\n set_kolor_swiatla  12 =  255 10 0\r\n");
        let c = ic.lamp_colors();
        assert_eq!(c[12], [0, 10, 255]);
        assert_eq!(c[1], [64, 255, 255]);
        assert_eq!(c[31], [255; 3]);
    }
}
