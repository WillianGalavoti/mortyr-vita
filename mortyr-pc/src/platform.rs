//! O que muda entre o PC e o PS Vita: pastas, inicio do programa e botoes.

// O Vita nao tem terminal: o que o programa imprime vai para o log.txt.
#[cfg(target_os = "vita")]
macro_rules! println {
    ($($a:tt)*) => { $crate::platform::log(format_args!($($a)*)) };
}
#[cfg(target_os = "vita")]
macro_rules! eprintln {
    ($($a:tt)*) => { $crate::platform::log(format_args!($($a)*)) };
}

use mortyr_engine::game::Power;
use sdl2::controller::Button;
use std::path::{Path, PathBuf};

pub const VITA: bool = cfg!(target_os = "vita");

/// Tela do Vita.
pub const VITA_SIZE: (u32, u32) = (960, 544);

/// Pasta do jogo: a do executavel no PC, `ux0:data/mortyr` no Vita (o pacote
/// instalado e so de leitura).
pub fn home() -> PathBuf {
    if VITA {
        return "ux0:data/mortyr".into();
    }
    let exe = std::env::current_exe().ok();
    exe.as_deref().and_then(Path::parent).unwrap_or(Path::new(".")).into()
}

/// O que um botao do controle faz ao ser apertado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PadAct {
    Menu,
    UseItem,
    /// Passos da roda do mouse.
    Weapon(i32),
    Item(i32),
    Zoom,
    Toggle(Power),
}

/// O Vita nao tem gatilhos nem botoes nos analogicos: L e R fazem o papel deles.
pub fn pad_press(b: Button, vita: bool) -> Option<PadAct> {
    use Button::*;
    Some(match (b, vita) {
        (Start, _) => PadAct::Menu,
        (X, _) => PadAct::UseItem,
        (Back, false) => PadAct::Menu,
        (Y, false) => PadAct::Weapon(-1),
        (LeftShoulder, false) => PadAct::Item(-1),
        (RightShoulder, false) => PadAct::Item(1),
        (DPadUp, false) => PadAct::Zoom,
        (Back, true) => PadAct::Toggle(Power::Flashlight),
        (LeftShoulder, true) => PadAct::Zoom,
        (DPadUp, true) => PadAct::Weapon(-1),
        (DPadDown, true) => PadAct::Weapon(1),
        (DPadLeft, true) => PadAct::Item(-1),
        (DPadRight, true) => PadAct::Item(1),
        _ => return None,
    })
}

/// O que vale enquanto o botao esta apertado.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadHeld {
    pub jump: bool,
    pub crouch: bool,
    pub walk: bool,
    pub booster: bool,
    pub fire: bool,
    pub kick: bool,
}

/// `stick` = quanto o analogico esquerdo esta inclinado, 0..1; `jetpack` = mochila ligada.
pub fn pad_held(down: impl Fn(Button) -> bool, stick: f32, jetpack: bool, vita: bool) -> PadHeld {
    let (jump, crouch) = (down(Button::A), down(Button::B));
    if vita {
        PadHeld {
            jump,
            crouch,
            // Inclinar pouco = andar devagar.
            walk: stick < 0.75,
            booster: jump && jetpack,
            fire: down(Button::RightShoulder),
            kick: down(Button::Y),
        }
    } else {
        PadHeld { jump, crouch, walk: down(Button::LeftStick), booster: down(Button::RightStick), ..Default::default() }
    }
}

/// Botoes do Vita, para a tela "customize controls".
pub const VITA_KEYS: [&str; 13] = [
    "left stick: walk (tilt a little: slow)",
    "right stick: look",
    "r: attack",
    "l: zoom",
    "cross: jump, jetpack up",
    "circle: crouch",
    "square: use item",
    "triangle: kick",
    "up, down: weapon",
    "left, right: item",
    "select: flashlight",
    "start: menu",
    "cross closes a note",
];

#[cfg(target_os = "vita")]
mod vita {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// Memoria do programa (o resto fica com o vitaGL) e pilha da thread principal,
    /// lidas pelo carregador do sistema.
    #[used]
    #[no_mangle]
    pub static _newlib_heap_size_user: u32 = 192 * 1024 * 1024;
    #[used]
    #[no_mangle]
    pub static sceUserMainThreadStackSize: u32 = 4 * 1024 * 1024;

    /// `struct mallinfo` da newlib: dez inteiros; o primeiro e o total ja pedido.
    #[repr(C)]
    struct MallInfo {
        arena: usize,
        _rest: [usize; 9],
    }

    extern "C" {
        fn scePowerSetArmClockFrequency(mhz: i32) -> i32;
        fn scePowerSetBusClockFrequency(mhz: i32) -> i32;
        fn scePowerSetGpuClockFrequency(mhz: i32) -> i32;
        fn scePowerSetGpuXbarClockFrequency(mhz: i32) -> i32;
        fn mallinfo() -> MallInfo;
    }

    /// Maior tanto de memoria que o programa ja ocupou, em MB.
    pub fn heap_mb() -> usize {
        unsafe { mallinfo().arena >> 20 }
    }

    /// Depois do vitaGL a caixa de mensagem do sistema nao abre mais.
    pub static GL_UP: AtomicBool = AtomicBool::new(false);

    static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

    pub fn log(text: std::fmt::Arguments) {
        if let Some(f) = LOG.lock().ok().as_mut().and_then(|l| l.as_mut()) {
            let _ = writeln!(f, "{text}");
        }
    }

    /// Abre `ux0:data/mortyr/log.txt` e sobe os relogios.
    pub fn start() {
        let home = super::home();
        let _ = std::fs::create_dir_all(&home);
        if let Ok(mut l) = LOG.lock() {
            *l = std::fs::File::create(home.join("log.txt")).ok();
        }
        std::panic::set_hook(Box::new(|p| log(format_args!("{p}"))));
        println!("Mortyr {} no Vita", env!("CARGO_PKG_VERSION"));
        unsafe {
            scePowerSetArmClockFrequency(444);
            scePowerSetBusClockFrequency(222);
            scePowerSetGpuClockFrequency(222);
            scePowerSetGpuXbarClockFrequency(166);
        }
        sdl2::hint::set("SDL_TOUCH_MOUSE_EVENTS", "0");
    }

    /// O vitaGL compila os shaders com esta biblioteca da Sony, que nao pode vir no pacote.
    pub fn check() -> Result<(), String> {
        let places = ["ur0:data/libshacccg.suprx", "ur0:data/external/libshacccg.suprx"];
        if places.iter().any(|p| std::path::Path::new(p).is_file()) {
            return Ok(());
        }
        Err("Falta o libshacccg.suprx em ur0:data. Instale o ShaRKBR33D, abra-o uma vez e tente de novo.".into())
    }

    pub fn can_show_box() -> bool {
        !GL_UP.load(Ordering::Relaxed)
    }

    pub fn gl_is_up() {
        GL_UP.store(true, Ordering::Relaxed);
    }
}
#[cfg(target_os = "vita")]
pub use vita::*;

#[cfg(not(target_os = "vita"))]
mod pc {
    pub fn start() {}
    pub fn check() -> Result<(), String> {
        Ok(())
    }
    pub fn can_show_box() -> bool {
        true
    }
    pub fn gl_is_up() {}
    pub fn heap_mb() -> usize {
        0
    }
}
#[cfg(not(target_os = "vita"))]
pub use pc::*;

#[cfg(test)]
mod tests {
    use super::*;

    const VITA_BUTTONS: [Button; 12] = [
        Button::A,
        Button::B,
        Button::X,
        Button::Y,
        Button::LeftShoulder,
        Button::RightShoulder,
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
        Button::Start,
        Button::Back,
    ];

    /// Cada botao do Vita faz uma coisa so, e todos fazem alguma.
    #[test]
    fn every_vita_button_does_one_thing() {
        for b in VITA_BUTTONS {
            let held = pad_held(|x| x == b, 1.0, false, true) != PadHeld::default();
            assert!(held != pad_press(b, true).is_some(), "{b:?}");
        }
        assert!(pad_held(|b| b == Button::A, 1.0, true, true).booster, "pular sobe com a mochila");
        assert!(pad_held(|_| false, 0.5, false, true).walk);
    }

    #[test]
    fn the_pc_pad_did_not_change() {
        assert_eq!(pad_press(Button::DPadUp, false), Some(PadAct::Zoom));
        assert_eq!(pad_press(Button::Back, false), Some(PadAct::Menu));
        assert!(pad_held(|b| b == Button::RightStick, 1.0, false, false).booster);
        assert!(!pad_held(|_| false, 0.0, false, false).walk);
    }
}
