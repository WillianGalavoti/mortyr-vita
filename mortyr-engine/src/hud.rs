//! Painel do jogo (0x446260): icones e algarismos do `panel.bmp`.
//!
//! A folha tem 8x8 casas de 32 pixels; a primeira linha sao os algarismos, 16
//! por linha. Tudo e aditivo, entao o preto nao aparece.

use crate::game::{Game, Target, PLAYER};
use crate::scene::Vertex;
use crate::sprite::{quad, rect, Blend, SpriteRenderer, Texture};
use std::collections::VecDeque;

const ENERGY_ICON: i32 = 8;
const SHIELD_ICON: i32 = 9;
const WHITE: [u8; 4] = [255; 4];
/// Cor do valor baixo (0x46d290).
const LOW: [u8; 4] = [255, 10, 10, 255];

pub struct Hud {
    pub panel: Texture,
    pub place: HudPlace,
}

/// Onde fica o painel (0x789094).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HudPlace {
    Off,
    #[default]
    Bottom,
    Top,
}

impl HudPlace {
    pub const ALL: [HudPlace; 3] = [HudPlace::Off, HudPlace::Bottom, HudPlace::Top];

    /// Altura da linha principal e da linha do efeito em uso, em pixels do original.
    fn rows(self, height: f32) -> Option<[f32; 2]> {
        match self {
            HudPlace::Off => None,
            HudPlace::Bottom => Some([height - 40.0, height - 80.0]),
            HudPlace::Top => Some([8.0, 48.0]),
        }
    }
}

/// Pixels da tela por pixel do original. O jogo desenha o painel, a mira e os
/// textos em pixels reais, sem escala; o video de referencia esta em 1024x768.
/// Telas mais altas crescem na mesma proporcao [escolha].
pub fn ui_scale(viewport: (i32, i32)) -> f32 {
    (viewport.1 as f32 / 768.0).max(1.0)
}

/// Valor, limite de aviso e se ele pisca.
struct Gauge {
    icon: i32,
    value: Option<i32>,
    low: i32,
    blinks: bool,
    /// Posicao em meias larguras de tela.
    at: f32,
}

impl Hud {
    /// Linha do painel (0x446260).
    pub fn vertices(&self, game: &Game, viewport: (i32, i32)) -> Vec<Vertex> {
        let s = ui_scale(viewport);
        let half = viewport.0 as f32 / 2.0;
        let Some([y, second]) = self.place.rows(viewport.1 as f32 / s).map(|r| r.map(|y| y * s)) else { return Vec::new() };
        let script = &game.script;
        let hero = &game.objects[PLAYER];
        let a = &game.arsenal;
        let weapon = script.weapons.get(a.current());
        let mut out = Vec::new();
        let gauges = [
            Gauge { icon: ENERGY_ICON, value: Some(hero.energy), low: 20, blinks: true, at: 0.5 },
            Gauge { icon: weapon.map_or(-1, |w| w.icon), value: a.ammo(script), low: 10, blinks: false, at: 1.0 },
            Gauge { icon: SHIELD_ICON, value: Some(hero.shield), low: 20, blinks: true, at: 1.5 },
        ];
        for g in gauges {
            let x = half * g.at;
            icon(&mut out, g.icon, x, y, s);
            let Some(v) = g.value else { continue };
            if v <= g.low && g.blinks && game.tick & 8 != 0 {
                continue;
            }
            number(&mut out, v, x - 2.0 * s, y, s, if v > g.low { WHITE } else { LOW });
        }
        // Item escolhido no bolso, so o icone; o efeito em uso fica na outra linha.
        let x = half * 1.7;
        if let Some((tool, _)) = a.item() {
            icon(&mut out, script.weapons[tool].icon, x, y, s);
        }
        if let Some((tool, n)) = a.active(script) {
            let y = second;
            icon(&mut out, script.weapons[tool].icon, x, y, s);
            if n > 5 || game.tick & 8 == 0 {
                number(&mut out, n, x - 2.0 * s, y, s, if n > 5 { WHITE } else { LOW });
            }
        }
        out
    }

    pub fn draw(&self, sprites: &SpriteRenderer, game: &Game, viewport: (i32, i32)) {
        // Dor: a tela toda fica vermelha por um instante.
        if game.pain > 0 {
            let (w, h) = (viewport.0 as f32, viewport.1 as f32);
            let mut v = Vec::new();
            rect(&mut v, 0.0, 0.0, w, h, [0.0, 0.0, 1.0, 1.0], [(game.pain / 3) as u8, 0, 0, 255]);
            sprites.draw_screen(viewport, 0, Blend::Additive, &v);
        }
        sprites.draw_screen(viewport, self.panel, Blend::Additive, &self.vertices(game, viewport));
    }
}

fn icon(out: &mut Vec<Vertex>, n: i32, x: f32, y: f32, s: f32) {
    if n < 0 {
        return;
    }
    let (u, v) = ((n % 8) as f32 / 8.0, (n / 8) as f32 / 8.0);
    rect(out, x, y, 32.0 * s, 32.0 * s, [u, v, u + 0.125, v + 0.125], WHITE);
}

/// Algarismos de 16x32, alinhados a direita em `x`.
fn number(out: &mut Vec<Vertex>, n: i32, x: f32, y: f32, s: f32, color: [u8; 4]) {
    let text = n.to_string();
    for (i, c) in text.bytes().rev().enumerate() {
        let d = if c == b'-' { 10 } else { c - b'0' };
        let u = d as f32 / 16.0;
        let left = x - 16.0 * s * (i + 1) as f32;
        rect(out, left, y, 16.0 * s, 32.0 * s, [u, 0.0, u + 1.0 / 16.0, 0.125], color);
    }
}

/// Fonte do jogo: `zfont.tab` leva o caractere ao desenho e `zfont.dat` guarda
/// 60 desenhos de 8 bytes (7 linhas e, no ultimo byte, o avanco em pixels).
pub struct GameFont {
    texture: Texture,
    map: Vec<u8>,
    widths: Vec<u8>,
}

const FONT_CELLS: usize = 64;

impl GameFont {
    pub fn new(sprites: &mut SpriteRenderer, glyphs: &[u8], map: &[u8]) -> GameFont {
        let mut rgba = vec![0u8; FONT_CELLS * 8 * 8 * 4];
        for (g, rows) in glyphs.chunks_exact(8).take(FONT_CELLS).enumerate() {
            for (y, row) in rows[..7].iter().enumerate() {
                for x in (0..8).filter(|x| row >> (7 - x) & 1 == 1) {
                    let o = (y * FONT_CELLS * 8 + g * 8 + x) * 4;
                    rgba[o..o + 4].fill(255);
                }
            }
        }
        let texture = sprites.add(FONT_CELLS as u32 * 8, 8, &rgba);
        sprites.set_nearest(texture);
        GameFont {
            texture,
            map: map.to_vec(),
            widths: glyphs.chunks_exact(8).map(|g| g[7] & 15).collect(),
        }
    }

    fn glyph(&self, c: char) -> usize {
        *self.map.get(c as usize).or(self.map.get(32)).unwrap_or(&0) as usize
    }

    pub fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.widths.get(self.glyph(c)).copied().unwrap_or(0) as f32).sum()
    }

    /// Escreve uma linha sem sombra a partir de `x`, como o registro do jogo.
    pub fn draw_left(&self, sprites: &SpriteRenderer, viewport: (i32, i32), text: &str, x: f32, y: f32, s: f32) {
        let mut v = Vec::new();
        self.push(&mut v, text, x, y, s, WHITE);
        sprites.draw_screen(viewport, self.texture, Blend::Alpha, &v);
    }

    fn push(&self, v: &mut Vec<Vertex>, text: &str, mut at: f32, y: f32, s: f32, color: [u8; 4]) {
        for c in text.chars() {
            let g = self.glyph(c);
            let u = g as f32 / FONT_CELLS as f32;
            rect(v, at, y, 8.0 * s, 8.0 * s, [u, 0.0, u + 1.0 / FONT_CELLS as f32, 1.0], color);
            at += self.widths.get(g).copied().unwrap_or(0) as f32 * s;
        }
    }

    /// Escreve uma linha com sombra; `x` e o centro.
    pub fn draw(&self, sprites: &SpriteRenderer, viewport: (i32, i32), text: &str, x: f32, y: f32, s: f32, color: [u8; 4]) {
        let mut v = Vec::new();
        for (shift, color) in [(s, [0, 0, 0, color[3]]), (0.0, color)] {
            self.push(&mut v, text, x - self.width(text) * s / 2.0 + shift, y + shift, s, color);
        }
        sprites.draw_screen(viewport, self.texture, Blend::Alpha, &v);
    }
}

/// Tiques de cada linha do registro (0x44c730): 16 segundos.
const LINE_LIFE: i32 = 400;
const LINES: usize = 8;
const LINE_HEIGHT: i32 = 8;

struct Line {
    text: String,
    life: i32,
    /// Letras ja escritas: duas por tique.
    shown: usize,
}

/// Registro de mensagens no canto superior esquerdo (0x44cb90): a mais antiga em
/// cima; quando ela some, as outras sobem um pixel por tique.
#[derive(Default)]
pub struct MessageLog {
    lines: VecDeque<Line>,
    /// Pixels que as linhas ainda tem de subir.
    slide: i32,
}

impl MessageLog {
    pub fn push(&mut self, text: String) {
        if self.lines.len() == LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(Line { text, life: LINE_LIFE, shown: 2 });
    }

    pub fn clear(&mut self) {
        *self = MessageLog::default();
    }

    pub fn tick(&mut self) {
        self.slide = (self.slide - 1).max(0);
        for l in &mut self.lines {
            l.life -= 1;
            l.shown += 2;
        }
        while self.lines.front().is_some_and(|l| l.life <= 0) {
            self.lines.pop_front();
            self.slide = if self.lines.is_empty() { 0 } else { self.slide + LINE_HEIGHT };
        }
    }

    /// Texto visivel e altura de cada linha, em pixels do original.
    pub fn rows(&self) -> impl Iterator<Item = (String, i32)> + '_ {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.text.chars().take(l.shown).collect(), 6 + i as i32 * LINE_HEIGHT + self.slide))
    }

    pub fn draw(&self, sprites: &SpriteRenderer, font: &GameFont, viewport: (i32, i32)) {
        // Escala inteira: a fonte tem letras de 6 pixels.
        let s = ui_scale(viewport).floor();
        for (text, y) in self.rows() {
            font.draw_left(sprites, viewport, &text, 8.0 * s, y as f32 * s, s);
        }
    }
}

/// Mira (0x40a720): linhas de um pixel, somadas a imagem.
pub struct Crosshair {
    /// 0 = sem mira, 1 cruz larga, 2 cruz pontilhada, 3 canto.
    pub kind: u8,
    pub target: Target,
    /// Arma na mao: da 11 em diante o jogo nao desenha a mira, menos na 20.
    pub weapon: usize,
}

impl Crosshair {
    /// Riscos em pixels do original, a partir do centro da mira.
    fn lines(&self) -> Vec<[f32; 4]> {
        const WIDE: [[f32; 4]; 4] =
            [[-24.0, 0.0, -8.0, 0.0], [24.0, 0.0, 8.0, 0.0], [0.0, -12.0, 0.0, -4.0], [0.0, 12.0, 0.0, 4.0]];
        const RING: [[f32; 2]; 8] = [
            [-24.0, -16.0],
            [24.0, -16.0],
            [32.0, -8.0],
            [32.0, 8.0],
            [24.0, 16.0],
            [-24.0, 16.0],
            [-32.0, 8.0],
            [-32.0, -8.0],
        ];
        match (self.kind, self.weapon) {
            (0, _) => Vec::new(),
            (_, 20) => {
                let ring = (0..8).map(|i| [RING[i][0], RING[i][1], RING[(i + 1) % 8][0], RING[(i + 1) % 8][1]]);
                WIDE.into_iter().chain(ring).collect()
            }
            (_, 11..) => Vec::new(),
            (1, _) => WIDE.to_vec(),
            (2, _) => vec![[-8.0, 0.0, -4.0, 0.0], [8.0, 0.0, 4.0, 0.0], [0.0, -8.0, 0.0, -4.0], [0.0, 8.0, 0.0, 4.0]],
            _ => vec![[8.0, 0.0, 0.0, 0.0], [0.0, 4.0, 0.0, 0.0]],
        }
    }

    /// Cor pelo que esta na mira (tabela 0x4bb2c0).
    fn color(&self) -> [u8; 4] {
        match self.target {
            _ if self.weapon == 20 => [255, 0, 0, 255],
            Target::Nothing => [0x00, 0x80, 0x00, 255],
            Target::Wall => [0x80, 0x80, 0x00, 255],
            Target::Body => [0xFF, 0x40, 0x40, 255],
        }
    }

    /// `at` = pixels da tela a partir do centro.
    pub fn draw(&self, sprites: &SpriteRenderer, viewport: (i32, i32), at: [f32; 2]) {
        let s = ui_scale(viewport);
        let thick = s.floor().max(1.0) / 2.0;
        let c = [(viewport.0 as f32 / 2.0 + at[0]).floor() + 0.5, (viewport.1 as f32 / 2.0 + at[1]).floor() + 0.5];
        let mut v = Vec::new();
        for [x0, y0, x1, y1] in self.lines() {
            let (dx, dy) = ((x1 - x0) / 2.0 * s, (y1 - y0) / 2.0 * s);
            let len = dx.hypot(dy);
            let mid = [c[0] + (x0 + x1) / 2.0 * s, c[1] + (y0 + y1) / 2.0 * s, 0.0];
            quad(&mut v, mid, [dx, dy, 0.0], [-dy / len * thick, dx / len * thick, 0.0], [0.0; 4], self.color());
        }
        sprites.draw_screen(viewport, 0, Blend::Alpha, &v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_typed_and_slide_up() {
        let mut log = MessageLog::default();
        log.push("picked up: health".into());
        log.tick();
        assert_eq!(log.rows().collect::<Vec<_>>(), [("pick".to_string(), 6)]);
        for _ in 0..100 {
            log.tick();
        }
        log.push("b".into());
        for _ in 101..400 {
            log.tick();
        }
        // A primeira saiu: a segunda comeca onde estava e sobe um pixel por tique.
        assert_eq!(log.rows().collect::<Vec<_>>(), [("b".to_string(), 14)]);
        log.tick();
        assert_eq!(log.rows().next().unwrap().1, 13);
        for _ in 0..20 {
            log.tick();
        }
        assert_eq!(log.rows().next().unwrap().1, 6);
    }

    #[test]
    fn panel_rows_follow_the_exe() {
        assert_eq!(HudPlace::ALL.map(|p| p.rows(480.0)), [None, Some([440.0, 400.0]), Some([8.0, 48.0])]);
    }

    #[test]
    fn crosshair_follows_the_exe_table() {
        let mira = |kind, weapon| Crosshair { kind, weapon, target: Target::Wall }.lines().len();
        assert_eq!([mira(0, 2), mira(1, 2), mira(2, 2), mira(3, 2)], [0, 4, 4, 2]);
        assert_eq!([mira(1, 11), mira(2, 20)], [0, 12]);
    }
}
