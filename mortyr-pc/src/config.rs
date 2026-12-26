//! Configuracao do jogador: `mortyr.cfg` ao lado do executavel (ou `MORTYR_CFG`).
//!
//! Texto simples, uma opcao por linha (`chave = valor`); linhas desconhecidas
//! sao ignoradas, opcoes ausentes ficam no padrao.

use mortyr_engine::hud::HudPlace;
use mortyr_engine::ZoomMode;
use sdl2::keyboard::Scancode;
use std::path::PathBuf;

/// Acoes que o jogador pode trocar de tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Crouch,
    Walk,
    Booster,
    Fire,
    Kick,
    UseItem,
    PrevItem,
    NextItem,
    Flashlight,
    NightVision,
    Infrared,
    Jetpack,
    Zoom,
}

pub const ACTS: [Act; 18] = [
    Act::Forward,
    Act::Back,
    Act::Left,
    Act::Right,
    Act::Jump,
    Act::Crouch,
    Act::Walk,
    Act::Booster,
    Act::Fire,
    Act::Kick,
    Act::UseItem,
    Act::PrevItem,
    Act::NextItem,
    Act::Flashlight,
    Act::NightVision,
    Act::Infrared,
    Act::Jetpack,
    Act::Zoom,
];

impl Act {
    /// Nome no arquivo e na tela (os do exe quando existem, 0x4bb9f4).
    pub fn name(self) -> &'static str {
        match self {
            Act::Forward => "walk forward",
            Act::Back => "backpedal",
            Act::Left => "step left",
            Act::Right => "step right",
            Act::Jump => "jump",
            Act::Crouch => "crouch",
            Act::Walk => "walk/run",
            Act::Booster => "booster",
            Act::Fire => "attack",
            Act::Kick => "kick",
            Act::UseItem => "use item",
            Act::PrevItem => "prev item",
            Act::NextItem => "next item",
            Act::Flashlight => "flashlight",
            Act::NightVision => "night vision",
            Act::Infrared => "infrared",
            Act::Jetpack => "jetpack",
            Act::Zoom => "zooming",
        }
    }

    fn default_key(self) -> Scancode {
        match self {
            Act::Forward => Scancode::W,
            Act::Back => Scancode::S,
            Act::Left => Scancode::A,
            Act::Right => Scancode::D,
            Act::Jump => Scancode::Space,
            Act::Crouch => Scancode::C,
            Act::Walk => Scancode::LShift,
            Act::Booster => Scancode::V,
            Act::Fire => Scancode::RCtrl,
            Act::Kick => Scancode::X,
            Act::UseItem => Scancode::Return,
            Act::PrevItem => Scancode::LeftBracket,
            Act::NextItem => Scancode::RightBracket,
            Act::Flashlight => Scancode::L,
            Act::NightVision => Scancode::N,
            Act::Infrared => Scancode::I,
            Act::Jetpack => Scancode::J,
            Act::Zoom => Scancode::Tab,
        }
    }
}

/// Resolucoes oferecidas na tela de modos (janela).
pub const MODES: [(u32, u32); 7] = [(640, 480), (800, 600), (1024, 768), (1280, 720), (1280, 960), (1600, 900), (1920, 1080)];

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub hal: Option<PathBuf>,
    pub size: (u32, u32),
    pub fullscreen: bool,
    /// `false` = imagem 4:3 com faixas, como o original.
    pub widescreen: bool,
    /// 1..10; 5 = o padrao antigo do port.
    pub sensitivity: u32,
    pub invert_mouse: bool,
    /// 0..10.
    pub volume: u32,
    /// Tipo da mira: 0 sem, 1 cruz larga, 2 cruz pontilhada, 3 canto.
    pub crosshair: u8,
    /// `true` = a mira segue o ponto de impacto, como o exe com "aim on";
    /// `false` = presa no centro da tela ("aim off").
    pub moving_aim: bool,
    /// `true` = zoom gradual do exe, de 1x a 16x; `false` = entra e sai na hora.
    pub slow_zoom: bool,
    /// Aproximacao do zoom instantaneo, em decimos.
    pub zoom_max: u32,
    /// Pisos espelhados refletem a cena (desenha o nivel duas vezes).
    pub reflections: bool,
    pub hud: HudPlace,
    pub fog: bool,
    /// Chuva e neve.
    pub weather: bool,
    /// Nivela a visao ao andar sem mexer o mouse.
    pub lookspring: bool,
    /// Controle parental: sem sangue.
    pub parent_lock: bool,
    /// Senha que destrava o controle parental; vazia = sem senha.
    pub password: String,
    pub keys: Vec<Scancode>,
}

/// Limites do `zoom_maximo`, em decimos: o maior e o do original.
const ZOOM_MIN: u32 = 20;
const ZOOM_TOP: u32 = 160;
/// 60% dos 16x do original.
const ZOOM_DEFAULT: u32 = 96;
/// Passo do menu, em decimos.
const ZOOM_STEP: u32 = 4;

/// Letras da senha no original.
pub const PASSWORD_LEN: usize = 10;

impl Default for Config {
    fn default() -> Self {
        Config {
            hal: None,
            size: (1280, 720),
            fullscreen: false,
            widescreen: true,
            sensitivity: 5,
            invert_mouse: false,
            volume: 6,
            crosshair: 2,
            moving_aim: false,
            slow_zoom: false,
            zoom_max: ZOOM_DEFAULT,
            // No Vita o piso espelhado (que desenha a cena duas vezes) comeca desligado.
            reflections: !crate::platform::VITA,
            hud: HudPlace::Bottom,
            fog: true,
            weather: true,
            lookspring: false,
            parent_lock: false,
            password: String::new(),
            keys: ACTS.iter().map(|a| a.default_key()).collect(),
        }
    }
}

fn on(v: &str) -> bool {
    matches!(v.trim(), "1" | "sim" | "on" | "true")
}

impl Config {
    pub fn path() -> PathBuf {
        if let Ok(p) = std::env::var("MORTYR_CFG") {
            return p.into();
        }
        crate::platform::home().join("mortyr.cfg")
    }

    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "hal" if !v.is_empty() => c.hal = Some(v.into()),
                "tamanho" => {
                    if let Some((w, h)) = v.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.trim().parse(), h.trim().parse()) {
                            c.size = (w, h);
                        }
                    }
                }
                "tela_cheia" => c.fullscreen = on(v),
                "widescreen" => c.widescreen = on(v),
                "sensibilidade" => c.sensitivity = v.parse().unwrap_or(5u32).clamp(1, 10),
                "inverter_mouse" => c.invert_mouse = on(v),
                "volume" => c.volume = v.parse().unwrap_or(6u32).min(10),
                "mira_tipo" => c.crosshair = v.parse().unwrap_or(2u8).min(3),
                "mira" => c.moving_aim = v == "original",
                "zoom" => c.slow_zoom = v == "original",
                "zoom_maximo" => {
                    let x: f32 = v.trim_end_matches('x').replace(',', ".").parse().unwrap_or(f32::NAN);
                    c.zoom_max = if x.is_finite() { ((x * 10.0).round() as u32).clamp(ZOOM_MIN, ZOOM_TOP) } else { ZOOM_DEFAULT };
                }
                "reflexos" => c.reflections = on(v),
                "painel" => c.hud = v.parse().ok().and_then(|i: usize| HudPlace::ALL.get(i).copied()).unwrap_or_default(),
                "neblina" => c.fog = on(v),
                "chuva_neve" => c.weather = on(v),
                "nivelar_visao" => c.lookspring = on(v),
                "sem_sangue" => c.parent_lock = on(v),
                "senha" => c.password = v.chars().take(PASSWORD_LEN).collect(),
                _ => {
                    if let Some(name) = k.strip_prefix("tecla ") {
                        if let (Some(i), Some(sc)) = (ACTS.iter().position(|a| a.name() == name), Scancode::from_name(v)) {
                            c.keys[i] = sc;
                        }
                    }
                }
            }
        }
        c
    }

    pub fn load() -> Config {
        std::fs::read_to_string(Self::path()).map(|t| Config::parse(&t)).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut s = String::from("# mortyr-pc: opcoes do jogador (o menu reescreve este arquivo)\n");
        s += &format!("hal = {}\n", self.hal.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        s += &format!("tamanho = {}x{}\n", self.size.0, self.size.1);
        s += &format!("tela_cheia = {}\nwidescreen = {}\n", b(self.fullscreen), b(self.widescreen));
        s += &format!("sensibilidade = {}\ninverter_mouse = {}\n", self.sensitivity, b(self.invert_mouse));
        s += &format!("volume = {}\nmira_tipo = {}\nreflexos = {}\n", self.volume, self.crosshair, b(self.reflections));
        s += "# mira: fixa (no centro da tela) ou original (segue o ponto de impacto)\n";
        s += &format!("mira = {}\n", if self.moving_aim { "original" } else { "fixa" });
        s += "# zoom: rapido (na hora, ate zoom_maximo) ou original (aos poucos, ate 16)\n";
        s += &format!("zoom = {}\nzoom_maximo = {}\n", if self.slow_zoom { "original" } else { "rapido" }, self.zoom_text());
        s += &format!("painel = {}\nneblina = {}\nchuva_neve = {}\n", self.hud as u8, b(self.fog), b(self.weather));
        s += &format!("nivelar_visao = {}\nsem_sangue = {}\nsenha = {}\n", b(self.lookspring), b(self.parent_lock), self.password);
        for (a, k) in ACTS.iter().zip(&self.keys) {
            s += &format!("tecla {} = {}\n", a.name(), k.name());
        }
        s
    }

    pub fn save(&self) {
        if let Err(e) = std::fs::write(Self::path(), self.to_text()) {
            eprintln!("nao gravei {}: {e}", Self::path().display());
        }
    }

    pub fn key(&self, a: Act) -> Scancode {
        self.keys[ACTS.iter().position(|x| *x == a).unwrap_or(0)]
    }

    /// Itens da tela "advanced options", na ordem dela; `None` = nao se aplica ao port.
    pub fn advanced(&mut self) -> [Option<&mut bool>; 9] {
        let c = self;
        [None, Some(&mut c.lookspring), Some(&mut c.fog), Some(&mut c.reflections), Some(&mut c.weather), None, None, None, None]
    }

    /// Item "adult mode" (0x46b2d0): travar e livre; destravar pede a senha, se
    /// houver. Devolve `true` quando falta digitar.
    pub fn toggle_lock(&mut self) -> bool {
        if self.parent_lock && !self.password.is_empty() {
            return true;
        }
        self.parent_lock = !self.parent_lock;
        false
    }

    /// Senha digitada: destrava (item 0) ou, se ainda nao ha uma, vira a senha (item 1).
    pub fn password_typed(&mut self, item: usize, text: &str) {
        if item == 0 {
            self.parent_lock &= text != self.password;
        } else if self.password.is_empty() {
            self.password = text.to_string();
        }
    }

    /// Acao desta tecla, se houver.
    pub fn act_of(&self, sc: Scancode) -> Option<Act> {
        self.keys.iter().position(|k| *k == sc).map(|i| ACTS[i])
    }

    pub fn zoom_mode(&self) -> ZoomMode {
        if self.slow_zoom { ZoomMode::Original } else { ZoomMode::Instant(self.zoom_max as f32 / 10.0) }
    }

    pub fn zoom_text(&self) -> String {
        format!("{}.{}", self.zoom_max / 10, self.zoom_max % 10)
    }

    /// Linha da tela da mira e do zoom, para um lado ou para o outro.
    pub fn adjust_aim(&mut self, line: usize, d: i32) {
        match line {
            0 => self.crosshair = (self.crosshair as i32 + d).rem_euclid(4) as u8,
            1 => self.moving_aim = !self.moving_aim,
            2 => self.slow_zoom = !self.slow_zoom,
            _ => {
                let z = self.zoom_max as i32 + d * ZOOM_STEP as i32;
                self.zoom_max = z.clamp(ZOOM_MIN as i32, ZOOM_TOP as i32) as u32;
            }
        }
    }

    /// Radianos por pixel do mouse.
    pub fn mouse_rad(&self) -> f32 {
        0.0025 * self.sensitivity as f32 / 5.0
    }

    /// Liga a tecla a uma acao; quem tinha essa tecla fica com a antiga desta.
    pub fn bind(&mut self, i: usize, sc: Scancode) {
        if let Some(j) = self.keys.iter().position(|k| *k == sc) {
            self.keys[j] = self.keys[i];
        }
        self.keys[i] = sc;
    }

    /// Area da imagem: 4:3 centrado sem widescreen. (x, y, largura, altura)
    pub fn view(&self, w: i32, h: i32) -> (i32, i32, i32, i32) {
        if self.widescreen || w * 3 <= h * 4 {
            return (0, 0, w, h);
        }
        let vw = h * 4 / 3;
        ((w - vw) / 2, 0, vw, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_swap() {
        let mut c = Config::default();
        c.hal = Some(r"D:\Data\MAIN.HAL".into());
        c.size = (800, 600);
        c.widescreen = false;
        c.crosshair = 3;
        c.reflections = false;
        c.hud = HudPlace::Top;
        (c.fog, c.weather, c.lookspring, c.parent_lock) = (false, false, true, true);
        c.password = "abc1".into();
        c.bind(0, Scancode::Up);
        c.bind(1, Scancode::Up);
        assert_eq!(c.key(Act::Back), Scancode::Up);
        assert_eq!(c.key(Act::Forward), Scancode::S, "trocou com a antiga");
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(c.view(1600, 900), (200, 0, 1200, 900));
    }

    #[test]
    fn aim_and_zoom_start_the_way_the_player_chose() {
        let old = Config::parse("mira_tipo = 1\nvolume = 3\n");
        assert!(!old.moving_aim, "arquivo da 1.0 ganha a mira fixa");
        assert_eq!(old.zoom_mode(), ZoomMode::Instant(9.6));
        let c = Config::parse("mira = original\nzoom = original\nzoom_maximo = 6,5");
        assert!(c.moving_aim);
        assert_eq!((c.zoom_mode(), c.zoom_max), (ZoomMode::Original, 65));
        assert_eq!(Config::parse(&c.to_text()), c);
        let max = |v: &str| Config::parse(&format!("zoom_maximo = {v}")).zoom_max;
        assert_eq!([max("99"), max("0"), max("-3"), max("abc"), max("12x")], [160, 20, 20, 96, 120]);
    }

    #[test]
    fn aim_screen_adjusts_each_line() {
        let mut c = Config::default();
        c.adjust_aim(0, 1);
        c.adjust_aim(1, 1);
        c.adjust_aim(2, -1);
        c.adjust_aim(3, 1);
        assert_eq!((c.crosshair, c.moving_aim, c.slow_zoom, c.zoom_max), (3, true, true, 100));
        (0..100).for_each(|_| c.adjust_aim(3, 1));
        assert_eq!(c.zoom_max, 160);
    }

    #[test]
    fn unlocking_needs_the_password() {
        let mut c = Config::default();
        assert!(!c.toggle_lock() && c.parent_lock, "travar e livre");
        assert!(!c.toggle_lock() && !c.parent_lock, "sem senha, destrava");
        c.password_typed(1, "geheim");
        c.password_typed(1, "outra");
        assert_eq!(c.password, "geheim", "senha so se define uma vez");
        assert!(!c.toggle_lock());
        assert!(c.toggle_lock() && c.parent_lock, "pede a senha");
        c.password_typed(0, "errada");
        assert!(c.parent_lock);
        c.password_typed(0, "geheim");
        assert!(!c.parent_lock);
    }
}
