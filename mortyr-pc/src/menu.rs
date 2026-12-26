//! Menus do jogo, com as telas de `GFX\MENU` (320x200, texto ja desenhado).
//!
//! As linhas dos itens foram medidas nas imagens [DERIVADO]; o codigo do menu
//! no exe (0x489300 carrega as telas) nao foi lido por inteiro.

use crate::config::PASSWORD_LEN;
use mortyr_engine::sprite::{rect, Blend, SpriteRenderer, Texture};
use mortyr_engine::hud::ui_scale;
use mortyr_engine::GameFont;
use mortyr_formats::{Bmp8, HalArchive, HalDir};
use std::io::{Read, Seek};

/// Telas do menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Main,
    Skill,
    Options,
    Load,
    Save,
    Quit,
    /// Controles (klawisz.bmp): inverter mouse e teclas das acoes.
    Keys,
    /// Modos de video (modes.bmp).
    Modes,
    /// Controle parental (menu_d.bmp).
    Adult,
    /// Opcoes avancadas (advanc.bmp).
    Advanced,
    /// Mira e zoom: tela do port, sobre o fundo da de modos.
    Aim,
}

/// O que o menu pede ao jogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    /// Comeca o primeiro nivel nesta dificuldade (0 facil .. 3 dificil).
    NewGame(usize),
    /// Fecha o menu e volta ao jogo.
    Resume,
    Load(usize),
    Save(usize),
    /// Item do menu de opcoes (0..7, na ordem da tela).
    Option(usize),
    /// Seta esquerda/direita num item de opcoes.
    Adjust(usize, i32),
    /// Linha da tela de controles.
    Bind(usize),
    /// Linha da tela de modos de video.
    Mode(usize),
    /// Item da tela do controle parental: 0 liga e desliga, 1 define a senha.
    Adult(usize),
    /// Senha confirmada (em `MenuState::typed`), pedida pelo item dado.
    Password(usize),
    /// Item da tela de opcoes avancadas.
    Advanced(usize),
    /// Linha da tela da mira e do zoom, para a esquerda ou para a direita.
    Aim(usize, i32),
    Quit,
}

/// Teclas que o menu entende (teclado, mouse ou controle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Back,
    Yes,
    No,
    /// Mouse sobre o item n.
    Point(usize),
}

/// Quantos lugares de gravacao (`game00..11.sav` no original).
pub const SLOTS: usize = 12;

/// Itens de cada tela: imagem, x do texto e centro de cada linha, em pixels de 320x200.
fn layout(s: Screen, list_len: usize) -> (f32, Vec<f32>) {
    match s {
        Screen::Main => (101.0, vec![58.0, 73.0, 90.0, 106.0, 122.0, 138.0]),
        Screen::Skill => (87.0, vec![64.0, 81.0, 101.0, 120.0]),
        Screen::Options => (42.0, vec![36.0, 50.5, 66.0, 80.5, 95.5, 112.5, 125.5, 140.5]),
        Screen::Load | Screen::Save => (40.0, SLOT_ROWS.to_vec()),
        Screen::Keys => (40.0, (0..list_len).map(|i| 34.0 + i as f32 * 8.5).collect()),
        Screen::Modes => (60.0, (0..list_len).map(|i| 44.0 + i as f32 * 12.0).collect()),
        Screen::Aim => (60.0, (0..list_len).map(|i| 50.0 + i as f32 * 16.0).collect()),
        Screen::Adult => (58.0, vec![60.0, 77.0]),
        Screen::Advanced => (52.0, vec![38.0, 53.0, 68.0, 83.0, 98.0, 113.0, 128.0, 143.0, 158.0]),
        Screen::Quit => (0.0, Vec::new()),
    }
}

const SLOT_ROWS: [f32; SLOTS] = [44.0, 55.0, 66.0, 77.0, 88.0, 99.0, 110.0, 121.0, 132.0, 143.0, 154.0, 165.0];

/// Estado do menu, sem nada de desenho (testavel).
#[derive(Debug, Clone)]
pub struct MenuState {
    /// `None` = menu fechado.
    pub screen: Option<Screen>,
    pub sel: usize,
    /// Ha jogo em andamento por tras (o menu e a pausa).
    pub in_game: bool,
    /// Frase sorteada da tela de sair (0..7).
    pub quit_line: usize,
    /// Lugares ocupados, para "carregar" pular os vazios.
    pub used: [bool; SLOTS],
    /// Linhas das telas de lista (controles, modos).
    pub list_len: usize,
    /// Valor de cada item das telas com on/off; `None` = nao se aplica.
    pub flags: Vec<Option<bool>>,
    /// Digitando a senha.
    pub typing: bool,
    pub typed: String,
}

impl MenuState {
    pub fn new() -> MenuState {
        MenuState {
            screen: Some(Screen::Main),
            sel: 0,
            in_game: false,
            quit_line: 0,
            used: [false; SLOTS],
            list_len: 0,
            flags: Vec::new(),
            typing: false,
            typed: String::new(),
        }
    }

    pub fn open(&mut self, s: Screen) {
        self.screen = Some(s);
        self.sel = 0;
        self.typing = false;
    }

    /// Comeca a digitar a senha.
    pub fn ask_password(&mut self) {
        self.typing = true;
        self.typed.clear();
    }

    /// Letra digitada na senha; '\u{8}' apaga.
    pub fn type_char(&mut self, c: char) {
        if c == '\u{8}' {
            self.typed.pop();
        } else if c.is_ascii_alphanumeric() && self.typed.len() < PASSWORD_LEN {
            self.typed.push(c.to_ascii_lowercase());
        }
    }

    fn count(&self) -> usize {
        self.screen.map_or(0, |s| layout(s, self.list_len).1.len())
    }

    /// "Salvar" so com jogo em andamento; "multijogador" fica fora do port.
    fn enabled(&self, s: Screen, i: usize) -> bool {
        match s {
            Screen::Main => !(i == 2 && !self.in_game || i == 3),
            Screen::Load => self.used[i],
            Screen::Advanced => self.flags.get(i).is_none_or(|f| f.is_some()),
            _ => true,
        }
    }

    fn step(&mut self, d: isize) {
        let (Some(s), n) = (self.screen, self.count()) else { return };
        for _ in 0..n {
            self.sel = (self.sel as isize + d).rem_euclid(n as isize) as usize;
            if self.enabled(s, self.sel) {
                return;
            }
        }
    }

    pub fn key(&mut self, k: MenuKey) -> Action {
        let Some(s) = self.screen else { return Action::None };
        if self.typing {
            self.typing = !matches!(k, MenuKey::Enter | MenuKey::Back);
            return if k == MenuKey::Enter { Action::Password(self.sel) } else { Action::None };
        }
        match k {
            MenuKey::Up => self.step(-1),
            MenuKey::Down => self.step(1),
            MenuKey::Left | MenuKey::Right if s == Screen::Options => {
                return Action::Adjust(self.sel, if k == MenuKey::Left { -1 } else { 1 });
            }
            MenuKey::Left | MenuKey::Right if s == Screen::Aim => {
                return Action::Aim(self.sel, if k == MenuKey::Left { -1 } else { 1 });
            }
            MenuKey::Left | MenuKey::Right => {}
            MenuKey::Point(i) if i < self.count() && self.enabled(s, i) => self.sel = i,
            MenuKey::Point(_) => {}
            MenuKey::Back | MenuKey::No => return self.back(),
            MenuKey::Yes if s == Screen::Quit => return Action::Quit,
            MenuKey::Yes => {}
            MenuKey::Enter => return self.choose(s),
        }
        Action::None
    }

    fn back(&mut self) -> Action {
        match self.screen {
            Some(Screen::Main) if self.in_game => {
                self.screen = None;
                Action::Resume
            }
            Some(Screen::Main) => {
                self.quit_line = (self.quit_line + 3) % 8;
                self.open(Screen::Quit);
                Action::None
            }
            _ => {
                let option = match self.screen {
                    Some(Screen::Keys) => Some(0),
                    Some(Screen::Modes) => Some(1),
                    Some(Screen::Aim) => Some(5),
                    Some(Screen::Adult) => Some(6),
                    Some(Screen::Advanced) => Some(7),
                    _ => None,
                };
                if let Some(back_to) = option {
                    self.open(Screen::Options);
                    self.sel = back_to;
                    return Action::None;
                }
                let back_to = match self.screen {
                    Some(Screen::Skill) => 0,
                    Some(Screen::Load) => 1,
                    Some(Screen::Save) => 2,
                    Some(Screen::Options) => 4,
                    _ => 5,
                };
                self.open(Screen::Main);
                self.sel = back_to;
                Action::None
            }
        }
    }

    fn choose(&mut self, s: Screen) -> Action {
        let i = self.sel;
        if !self.enabled(s, i) {
            return Action::None;
        }
        match (s, i) {
            (Screen::Main, 0) => {
                self.open(Screen::Skill);
                self.sel = 1;
            }
            (Screen::Main, 1) => {
                self.open(Screen::Load);
                self.sel = self.used.iter().position(|u| *u).unwrap_or(0);
            }
            (Screen::Main, 2) => self.open(Screen::Save),
            (Screen::Main, 4) => self.open(Screen::Options),
            (Screen::Main, 5) => {
                self.quit_line = (self.quit_line + 3) % 8;
                self.open(Screen::Quit);
            }
            (Screen::Skill, d) => {
                self.screen = None;
                return Action::NewGame(d);
            }
            (Screen::Load, n) => {
                self.screen = None;
                return Action::Load(n);
            }
            (Screen::Save, n) => {
                self.screen = None;
                return Action::Save(n);
            }
            (Screen::Options, 0) => self.open(Screen::Keys),
            (Screen::Options, 1) => self.open(Screen::Modes),
            (Screen::Options, 5) => self.open(Screen::Aim),
            (Screen::Options, 6) => self.open(Screen::Adult),
            (Screen::Options, 7) => {
                self.open(Screen::Advanced);
                self.sel = 1;
            }
            (Screen::Options, n) => return Action::Option(n),
            (Screen::Adult, n) => return Action::Adult(n),
            (Screen::Advanced, n) => return Action::Advanced(n),
            (Screen::Keys, n) => return Action::Bind(n),
            (Screen::Modes, n) => return Action::Mode(n),
            (Screen::Aim, n) => return Action::Aim(n, 1),
            (Screen::Quit, _) => return Action::Quit,
            _ => {}
        }
        Action::None
    }

    /// Item sob o ponto (x, y) em pixels de 320x200.
    pub fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        let (x0, rows) = layout(self.screen?, self.list_len);
        if x < x0 - 30.0 || x > 300.0 {
            return None;
        }
        let half = if self.screen == Some(Screen::Keys) { 4.25 } else { 7.5 };
        rows.iter().position(|r| (y - r).abs() <= half)
    }
}

/// BMP com a cor do pixel (0, 0) transparente (fundo dos cursores).
pub fn keyed<R: Read + Seek>(sprites: &mut SpriteRenderer, hal: &mut HalArchive<R>, name: &str) -> Result<Option<Texture>, String> {
    let Some(e) = hal.find_in(HalDir::GfxMenu, name).cloned() else { return Ok(None) };
    let bmp = Bmp8::parse(&hal.read(&e).map_err(|e| e.to_string())?).map_err(|e| format!("{name}: {e}"))?;
    let key = bmp.pixels.first().copied().unwrap_or(0);
    let rgb = bmp.to_rgb(None);
    let rgba: Vec<u8> = rgb
        .chunks_exact(3)
        .zip(&bmp.pixels)
        .flat_map(|(c, &i)| [c[0], c[1], c[2], if i == key { 0 } else { 255 }])
        .collect();
    Ok(Some(sprites.add(bmp.width, bmp.height, &rgba)))
}

/// Imagens e desenho do menu.
pub struct Menu {
    pub state: MenuState,
    sprites: SpriteRenderer,
    font: GameFont,
    main: Option<Texture>,
    skill: Option<Texture>,
    options: Option<Texture>,
    load: Option<Texture>,
    save: Option<Texture>,
    quit: Option<Texture>,
    keys_pic: Option<Texture>,
    modes_pic: Option<Texture>,
    adult: Option<Texture>,
    advanced: Option<Texture>,
    /// Palavras on, off, high... em linhas de 15 pixels (option2.bmp).
    words: Option<Texture>,
    cursor: Option<Texture>,
    small_cursor: Option<Texture>,
    /// Linhas das telas de controles e de modos.
    pub lines: Vec<String>,
    /// Nomes dos lugares de gravacao.
    pub slot_names: Vec<String>,
    /// Textos do TEXT.STD (linhas).
    pub texts: Vec<String>,
    /// Linha extra no pe da tela (ex.: valor da opcao).
    pub footer: String,
    t: f32,
}

impl Menu {
    pub fn new<R: Read + Seek>(flavor: mortyr_engine::GlFlavor, hal: &mut HalArchive<R>) -> Result<Menu, String> {
        let mut sprites = SpriteRenderer::new(flavor)?;
        let mut pic = |name: &str| sprites.load(hal, HalDir::GfxMenu, name);
        let (main, skill, options) = (pic("menu.bmp")?, pic("menu_t.bmp")?, pic("option.bmp")?);
        let (load, save, quit) = (pic("loadg.bmp")?, pic("saveg.bmp")?, pic("quit.bmp")?);
        let (keys_pic, modes_pic) = (pic("klawisz.bmp")?, pic("modes.bmp")?);
        let (adult, advanced) = (pic("menu_d.bmp")?, pic("advanc.bmp")?);
        let words = keyed(&mut sprites, hal, "option2.bmp")?;
        let (cursor, small_cursor) = (keyed(&mut sprites, hal, "menu_z.bmp")?, keyed(&mut sprites, hal, "menu_x.bmp")?);
        let read = |hal: &mut HalArchive<R>, dir, name: &str| -> Result<Vec<u8>, String> {
            let e = hal.find_in(dir, name).cloned().ok_or(format!("{name} nao existe"))?;
            hal.read(&e).map_err(|e| e.to_string())
        };
        let glyphs = read(hal, HalDir::Data, "ZFONT.DAT")?;
        let map = read(hal, HalDir::Data, "ZFONT.TAB")?;
        let font = GameFont::new(&mut sprites, &glyphs, &map);
        let texts = read(hal, HalDir::GfxMenu, "TEXT.STD")
            .map(|b| String::from_utf8_lossy(&b).lines().map(|l| l.trim_end_matches('\r').to_string()).collect())
            .unwrap_or_default();
        Ok(Menu {
            state: MenuState::new(),
            sprites,
            font,
            main,
            skill,
            options,
            load,
            save,
            quit,
            keys_pic,
            modes_pic,
            adult,
            advanced,
            words,
            lines: Vec::new(),
            cursor,
            small_cursor,
            slot_names: vec![String::new(); SLOTS],
            texts,
            footer: String::new(),
            t: 0.0,
        })
    }

    pub fn advance(&mut self, dt: f32) {
        self.t += dt;
    }

    /// Texto do TEXT.STD que comeca com `start`.
    pub fn text(&self, start: &str) -> String {
        self.texts.iter().find(|l| l.starts_with(start)).cloned().unwrap_or_else(|| start.to_string())
    }

    /// Escala e canto da area 320x200 (4:3 dentro da janela, com faixas).
    pub fn frame(viewport: (i32, i32)) -> (f32, f32, f32, f32) {
        let (w, h) = (viewport.0 as f32, viewport.1 as f32);
        // A tela do jogo era 320x200 esticada para 4:3.
        let (fw, fh) = if w / h > 4.0 / 3.0 { (h * 4.0 / 3.0, h) } else { (w, w * 3.0 / 4.0) };
        let (sx, sy) = (fw / 320.0, fh / 200.0);
        ((w - fw) / 2.0, (h - fh) / 2.0, sx, sy)
    }

    /// Area da tela atual. A carta da dificuldade nao cobre o jogo: fica em
    /// pixels reais, no alto e no centro.
    fn area(&self, viewport: (i32, i32)) -> (f32, f32, f32, f32) {
        if self.state.screen != Some(Screen::Skill) {
            return Self::frame(viewport);
        }
        let s = ui_scale(viewport);
        let (w, h) = (viewport.0 as f32, viewport.1 as f32);
        (((w - 320.0 * s) / 2.0).floor(), ((h - 480.0 * s) / 2.0).max(0.0).floor(), s, s)
    }

    /// Ponto da janela em pixels de 320x200.
    pub fn to_menu(&self, viewport: (i32, i32), x: i32, y: i32) -> (f32, f32) {
        let (ox, oy, sx, sy) = self.area(viewport);
        ((x as f32 - ox) / sx, (y as f32 - oy) / sy)
    }

    pub fn draw(&self, viewport: (i32, i32), dim_behind: bool) {
        let Some(s) = self.state.screen else { return };
        let (ox, oy, sx, sy) = self.area(viewport);
        let at = |x: f32, y: f32| (ox + x * sx, oy + y * sy);
        let white = [255, 255, 255, 255];
        let full = |t: Option<Texture>, alpha: u8| {
            let Some(t) = t else { return };
            let mut v = Vec::new();
            rect(&mut v, ox, oy, 320.0 * sx, 200.0 * sy, [0.0, 0.0, 1.0, 1.0], [255, 255, 255, alpha]);
            self.sprites.draw_screen(viewport, t, Blend::Alpha, &v);
        };
        unsafe {
            gl::Disable(gl::DEPTH_TEST);
            gl::Disable(gl::CULL_FACE);
        }
        if s != Screen::Skill && (dim_behind || !self.state.in_game) {
            let mut v = Vec::new();
            let a = if self.state.in_game { 160 } else { 255 };
            rect(&mut v, 0.0, 0.0, viewport.0 as f32, viewport.1 as f32, [0.0; 4], [0, 0, 0, a]);
            self.sprites.draw_screen(viewport, 0, Blend::Alpha, &v);
        }
        match s {
            Screen::Main => full(self.main, 255),
            Screen::Skill => full(self.skill, 255),
            Screen::Options => full(self.options, 255),
            Screen::Load => full(self.load, 255),
            Screen::Save => full(self.save.or(self.load), 255),
            Screen::Keys => full(self.keys_pic.or(self.options), 255),
            Screen::Modes | Screen::Aim => full(self.modes_pic.or(self.options), 255),
            Screen::Adult => full(self.adult.or(self.options), 255),
            Screen::Advanced => full(self.advanced.or(self.options), 255),
            Screen::Quit => {
                // quit.bmp: 8 frases de 200x40, uma embaixo da outra.
                if let Some(t) = self.quit {
                    let i = self.state.quit_line as f32;
                    let mut v = Vec::new();
                    let (x, y) = at(60.0, 70.0);
                    rect(&mut v, x, y, 200.0 * sx, 40.0 * sy, [0.0, i / 8.0, 1.0, (i + 1.0) / 8.0], white);
                    self.sprites.draw_screen(viewport, t, Blend::Alpha, &v);
                }
                let (x, y) = at(160.0, 125.0);
                let q = format!("{} / {}", self.text("yes"), self.text("no"));
                self.font.draw(&self.sprites, viewport, &q, x, y, sy * 1.5, [230, 40, 30, 255]);
                return;
            }
        }
        if let (Screen::Aim, Some(t)) = (s, self.modes_pic) {
            // O fundo e o da tela de modos: um pedaco liso do papel cobre o titulo dela.
            let mut v = Vec::new();
            let (x, y) = at(8.0, 6.0);
            rect(&mut v, x, y, 200.0 * sx, 24.0 * sy, [8.0 / 320.0, 110.0 / 200.0, 208.0 / 320.0, 134.0 / 200.0], white);
            self.sprites.draw_screen(viewport, t, Blend::Alpha, &v);
            let (x, y) = at(100.0, 14.0);
            self.font.draw(&self.sprites, viewport, "crosshair and zoom", x, y, sy * 1.5, [40, 20, 10, 255]);
        }
        let (x0, rows) = layout(s, self.state.list_len);
        let rows = &rows[..];
        if matches!(s, Screen::Keys | Screen::Modes | Screen::Aim) {
            for (i, r) in rows.iter().enumerate() {
                let line = self.lines.get(i).cloned().unwrap_or_default();
                let (x, y) = at(x0, r - 3.5);
                let x = x + self.font.width(&line) * sy * 0.5;
                let c = if i == self.state.sel { [40, 20, 10, 255] } else { [90, 80, 70, 255] };
                self.font.draw(&self.sprites, viewport, &line, x, y, sy, c);
            }
        }
        if matches!(s, Screen::Load | Screen::Save) {
            let empty = self.text("empty slot");
            for (i, r) in rows.iter().enumerate() {
                let name = self.slot_names.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| empty.clone());
                let line = format!("{:2}. {name}", i + 1);
                let (x, y) = at(x0 + 4.0, r - 4.0);
                let x = x + self.font.width(&line) * sy * 0.5;
                let c = if i == self.state.sel { [40, 20, 10, 255] } else { [90, 80, 70, 255] };
                self.font.draw(&self.sprites, viewport, &line, x, y, sy, c);
            }
        }
        if matches!(s, Screen::Adult | Screen::Advanced) {
            for (r, on) in rows.iter().zip(&self.state.flags).filter_map(|(r, f)| Some((r, (*f)?))) {
                let Some(t) = self.words else { break };
                let v0 = if on { 0.0 } else { 0.1 };
                let mut v = Vec::new();
                let (x, y) = at(168.0, r - 8.0);
                rect(&mut v, x, y, 80.0 * sx, 15.0 * sy, [0.0, v0, 1.0, v0 + 0.1], white);
                self.sprites.draw_screen(viewport, t, Blend::Alpha, &v);
            }
        }
        if self.state.typing {
            let (x, y) = at(80.0, 120.0);
            let line = format!("{} {}", self.text("password:").trim_end(), "-".repeat(self.state.typed.len()));
            let x = x + self.font.width(&line) * sy * 0.5;
            self.font.draw(&self.sprites, viewport, &line, x, y, sy, [40, 20, 10, 255]);
        }
        // Itens desligados ficam riscados de leve.
        for (i, r) in rows.iter().enumerate() {
            if !self.state.enabled(s, i) && matches!(s, Screen::Main | Screen::Advanced) {
                let mut v = Vec::new();
                let (x, y) = at(x0 - 2.0, r - 0.5);
                rect(&mut v, x, y, 84.0 * sx, 1.5 * sy, [0.0; 4], [120, 30, 20, 200]);
                self.sprites.draw_screen(viewport, 0, Blend::Alpha, &v);
            }
        }
        // Cursor girando (8 quadros de 24x24 no menu_z, de 12x12 no menu_x).
        let Some(r) = rows.get(self.state.sel) else { return };
        let frame = (self.t * 12.0) as usize % 8;
        let small = matches!(s, Screen::Options | Screen::Keys | Screen::Modes | Screen::Aim | Screen::Adult | Screen::Advanced);
        let (tex, size) = match (small, s) {
            (true, Screen::Keys) => (self.small_cursor, 8.0),
            (true, _) => (self.small_cursor, 12.0),
            _ => (self.cursor, 24.0),
        };
        if let Some(t) = tex.or(self.cursor) {
            let u = frame as f32 / 8.0;
            let mut v = Vec::new();
            let (x, y) = at(x0 - size - 3.0, r - size / 2.0);
            rect(&mut v, x, y, size * sx, size * sy, [u, 0.0, u + 0.125, 0.5], white);
            self.sprites.draw_screen(viewport, t, Blend::Alpha, &v);
        }
        if !self.footer.is_empty() {
            let (x, y) = at(160.0, 186.0);
            self.font.draw(&self.sprites, viewport, &self.footer, x, y, sy, [40, 20, 10, 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_game_goes_through_skill() {
        let mut m = MenuState::new();
        assert_eq!(m.key(MenuKey::Enter), Action::None);
        assert_eq!(m.screen, Some(Screen::Skill));
        assert_eq!(m.sel, 1);
        m.key(MenuKey::Down);
        assert_eq!(m.key(MenuKey::Enter), Action::NewGame(2));
        assert_eq!(m.screen, None);
    }

    #[test]
    fn save_and_multiplayer_are_skipped_outside_a_game() {
        let mut m = MenuState::new();
        m.key(MenuKey::Down);
        assert_eq!(m.sel, 1);
        m.key(MenuKey::Down);
        assert_eq!(m.sel, 4, "salvar e multijogador pulados");
        m.in_game = true;
        m.key(MenuKey::Up);
        assert_eq!(m.sel, 2, "com jogo, salvar vale");
    }

    #[test]
    fn escape_pauses_and_resumes() {
        let mut m = MenuState::new();
        m.in_game = true;
        assert_eq!(m.key(MenuKey::Back), Action::Resume);
        assert_eq!(m.screen, None);
        m.open(Screen::Options);
        m.key(MenuKey::Back);
        assert_eq!((m.screen, m.sel), (Some(Screen::Main), 4));
    }

    #[test]
    fn quit_asks_first() {
        let mut m = MenuState::new();
        assert_eq!(m.key(MenuKey::Back), Action::None);
        assert_eq!(m.screen, Some(Screen::Quit));
        assert_eq!(m.key(MenuKey::No), Action::None);
        assert_eq!(m.screen, Some(Screen::Main));
        m.sel = 5;
        m.key(MenuKey::Enter);
        assert_eq!(m.key(MenuKey::Yes), Action::Quit);
    }

    #[test]
    fn options_open_keys_and_modes_and_adjust() {
        let mut m = MenuState::new();
        m.open(Screen::Options);
        assert_eq!(m.key(MenuKey::Enter), Action::None);
        assert_eq!(m.screen, Some(Screen::Keys));
        m.list_len = 18;
        m.key(MenuKey::Down);
        assert_eq!(m.key(MenuKey::Enter), Action::Bind(1));
        m.key(MenuKey::Back);
        assert_eq!((m.screen, m.sel), (Some(Screen::Options), 0));
        m.key(MenuKey::Down);
        m.key(MenuKey::Enter);
        assert_eq!(m.screen, Some(Screen::Modes));
        m.key(MenuKey::Back);
        m.sel = 2;
        assert_eq!(m.key(MenuKey::Left), Action::Adjust(2, -1));
    }

    #[test]
    fn crosshair_opens_the_aim_screen() {
        let mut m = MenuState::new();
        m.open(Screen::Options);
        m.sel = 5;
        assert_eq!(m.key(MenuKey::Right), Action::Adjust(5, 1), "a seta ainda troca o tipo");
        m.key(MenuKey::Enter);
        assert_eq!(m.screen, Some(Screen::Aim));
        m.list_len = 4;
        m.key(MenuKey::Down);
        assert_eq!(m.key(MenuKey::Enter), Action::Aim(1, 1));
        assert_eq!(m.key(MenuKey::Left), Action::Aim(1, -1));
        m.key(MenuKey::Back);
        assert_eq!((m.screen, m.sel), (Some(Screen::Options), 5));
    }

    #[test]
    fn password_is_typed_and_confirmed() {
        let mut m = MenuState::new();
        m.open(Screen::Options);
        m.sel = 6;
        m.key(MenuKey::Enter);
        assert_eq!(m.screen, Some(Screen::Adult));
        m.key(MenuKey::Down);
        assert_eq!(m.key(MenuKey::Enter), Action::Adult(1));
        m.ask_password();
        "Geheim-1x\u{8}1234567".chars().for_each(|c| m.type_char(c));
        assert_eq!(m.typed, "geheim1123");
        assert_eq!(m.key(MenuKey::Enter), Action::Password(1));
        m.ask_password();
        assert_eq!(m.key(MenuKey::Back), Action::None, "Esc so cancela a digitacao");
        assert_eq!((m.screen, m.typing), (Some(Screen::Adult), false));
        m.key(MenuKey::Back);
        assert_eq!((m.screen, m.sel), (Some(Screen::Options), 6));
    }

    #[test]
    fn advanced_skips_what_the_port_does_not_have() {
        let mut m = MenuState::new();
        m.open(Screen::Options);
        m.sel = 7;
        m.key(MenuKey::Enter);
        m.flags = crate::config::Config::default().advanced().map(|f| f.map(|b| *b)).to_vec();
        assert_eq!(m.key(MenuKey::Enter), Action::Advanced(1));
        m.key(MenuKey::Up);
        assert_eq!(m.sel, 4);
    }

    #[test]
    fn mouse_points_at_rows() {
        let m = MenuState::new();
        assert_eq!(m.item_at(120.0, 90.0), Some(2));
        assert_eq!(m.item_at(120.0, 30.0), None);
    }
}
