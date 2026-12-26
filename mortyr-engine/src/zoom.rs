//! Zoom da tecla Tab: serve para qualquer arma, sem luneta desenhada.
//!
//! Dois jeitos: o do exe (0x46e4d0), gradual de 1x a 16x, e o escolhido pelo
//! usuario, que entra e sai na hora.

const NEAR: i32 = 0x80;
const FAR: i32 = 0x800;

/// Como a tecla do zoom age.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomMode {
    /// O do exe: aproxima e afasta aos poucos, ate 16x.
    Original,
    /// Vai direto a esta aproximacao e volta direto a 1x.
    Instant(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Off,
    In,
    Held,
    Out,
}

/// Distancia focal em 1/128: 128 = normal, 2048 = 16 vezes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    focus: i32,
    state: State,
    mode: ZoomMode,
}

impl Default for Zoom {
    fn default() -> Zoom {
        Zoom { focus: NEAR, state: State::Off, mode: ZoomMode::Original }
    }
}

impl Zoom {
    pub fn new(mode: ZoomMode) -> Zoom {
        Zoom { mode, ..Zoom::default() }
    }

    /// Troca o jeito do zoom; se mudou, volta a 1x.
    pub fn set_mode(&mut self, mode: ZoomMode) {
        if self.mode != mode {
            *self = Zoom::new(mode);
        }
    }

    /// Volta a 1x sem trocar o jeito.
    pub fn reset(&mut self) {
        *self = Zoom::new(self.mode);
    }

    /// No original a tecla passa de parado a aproximando, parado longe, afastando
    /// e parado. No instantaneo, liga e desliga.
    pub fn press(&mut self) {
        if let ZoomMode::Instant(_) = self.mode {
            self.state = if self.state == State::Off { State::Held } else { State::Off };
            return;
        }
        self.state = match self.state {
            State::Off => State::In,
            State::In => State::Held,
            State::Held => State::Out,
            State::Out => State::Off,
        };
    }

    pub fn tick(&mut self) {
        let step = 8 + self.focus / 64;
        match self.state {
            State::In => {
                self.focus = (self.focus + step).min(FAR);
                if self.focus == FAR {
                    self.state = State::Held;
                }
            }
            State::Out => {
                self.focus = (self.focus - step).max(NEAR);
                if self.focus == NEAR {
                    self.state = State::Off;
                }
            }
            State::Off | State::Held => {}
        }
    }

    /// 1..16. O mouse gira dividido por este valor (0x4c2244 = 0x20000 / foco).
    pub fn factor(&self) -> f32 {
        match self.mode {
            ZoomMode::Original => self.focus as f32 / NEAR as f32,
            ZoomMode::Instant(max) if self.state != State::Off => max,
            ZoomMode::Instant(_) => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_zoom_toggles_without_steps() {
        let mut z = Zoom::new(ZoomMode::Instant(9.6));
        assert_eq!(z.factor(), 1.0);
        z.press();
        assert_eq!(z.factor(), 9.6, "entra antes de qualquer tique");
        z.tick();
        assert_eq!(z.factor(), 9.6);
        z.set_mode(ZoomMode::Instant(9.6));
        assert_eq!(z.factor(), 9.6, "a mesma opcao nao tira o zoom");
        z.press();
        assert_eq!(z.factor(), 1.0, "sai antes de qualquer tique");
        z.press();
        z.reset();
        assert_eq!(z, Zoom::new(ZoomMode::Instant(9.6)));
        z.press();
        z.set_mode(ZoomMode::Original);
        assert_eq!(z, Zoom::default());
    }

    #[test]
    fn tab_cycles_in_hold_out() {
        let mut z = Zoom::default();
        assert_eq!(z.factor(), 1.0);
        z.press();
        for _ in 0..200 {
            z.tick();
        }
        assert_eq!((z.factor(), z.state), (16.0, State::Held));
        z.press();
        z.tick();
        assert_eq!(z.focus, 0x800 - 40);
        for _ in 0..200 {
            z.tick();
        }
        assert_eq!(z, Zoom::default());
        // Apertar no meio do caminho para onde estiver.
        z.press();
        z.tick();
        z.press();
        z.tick();
        assert_eq!(z.focus, 0x80 + 10);
    }
}
