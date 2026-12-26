//! Camera livre no espaco do jogo.
//!
//! Convencoes do Mortyr (docs/03-mapas.md, secao "Camera"):
//! - x = direita, y = frente (com angulo 0), z = **baixo**;
//! - angulo do jogador `a` em unidades de 1/1024 de volta; frente = (sin a, cos a, 0);
//!   direita = (cos a, -sin a, 0). Esse sistema e canhoto, como o jogo o mostra.

use crate::math::{self, Mat4};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Altura do olho acima do `z` do registro de inicio (tabela 0x4c2388, indice 0).
pub const EYE_HEIGHT: f32 = 52.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pos: [f32; 3],
    /// Angulo horizontal em radianos (0 = +y; cresce de +y para +x).
    pub yaw: f32,
    /// Inclinacao em radianos (positivo = olhar para cima).
    pub pitch: f32,
}

impl Camera {
    /// Camera na posicao/angulo de inicio do jogador (angulo em 1/1024 de volta).
    pub fn from_player_start(pos: [i16; 3], angle: u16) -> Camera {
        Camera {
            pos: [pos[0] as f32, pos[1] as f32, pos[2] as f32 - EYE_HEIGHT],
            yaw: (angle as f32 / 1024.0) * TAU,
            pitch: 0.0,
        }
    }

    pub fn forward(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [sy * cp, cy * cp, -sp]
    }

    pub fn forward_flat(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        [sy, cy, 0.0]
    }

    pub fn right(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        [cy, -sy, 0.0]
    }

    pub fn up(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [-sy * sp, -cy * sp, -cp]
    }

    pub fn turn(&mut self, dyaw: f32, dpitch: f32) {
        self.yaw = (self.yaw + dyaw).rem_euclid(TAU);
        self.pitch = (self.pitch + dpitch).clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    }

    pub fn translate(&mut self, d: [f32; 3]) {
        for (p, v) in self.pos.iter_mut().zip(d) {
            *p += v;
        }
    }

    /// Visao do jogo: direita -> +X da tela, cima -> +Y, frente -> -Z.
    pub fn view(&self) -> Mat4 {
        math::view_from_basis(self.right(), self.up(), self.forward(), self.pos)
    }

    /// Angulo no formato do jogo (1/1024 de volta).
    pub fn game_angle(&self) -> u32 {
        ((self.yaw / TAU * 1024.0).round() as i64).rem_euclid(1024) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn basis_follows_game_convention() {
        let c = Camera::from_player_start([0, 0, 100], 0);
        assert!(close(c.forward(), [0.0, 1.0, 0.0]));
        assert!(close(c.right(), [1.0, 0.0, 0.0]));
        assert!(close(c.up(), [0.0, 0.0, -1.0]));
        assert_eq!(c.pos[2], 100.0 - EYE_HEIGHT);
        // 256/1024 de volta: frente = +x.
        let c = Camera::from_player_start([0, 0, 0], 256);
        assert!(close(c.forward(), [1.0, 0.0, 0.0]));
        assert!(close(c.right(), [0.0, -1.0, 0.0]));
    }

    #[test]
    fn view_maps_axes() {
        let c = Camera::from_player_start([0, 0, 0], 0);
        let v = c.view();
        let p = math::transform_point(&v, [0.0, 10.0, 0.0]);
        assert!((p[2] + 10.0).abs() < 1e-4, "frente vira -Z: {p:?}");
        let p = math::transform_point(&v, [5.0, 0.0, 0.0]);
        assert!((p[0] - 5.0).abs() < 1e-4, "direita vira +X: {p:?}");
        let p = math::transform_point(&v, [0.0, 0.0, -3.0 - EYE_HEIGHT]);
        assert!((p[1] - 3.0).abs() < 1e-4, "-z vira +Y: {p:?}");
    }

    #[test]
    fn basis_is_orthonormal_with_pitch() {
        let mut c = Camera::from_player_start([0, 0, 0], 100);
        c.turn(0.3, 0.4);
        let (f, r, u) = (c.forward(), c.right(), c.up());
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        assert!(dot(f, r).abs() < 1e-5 && dot(f, u).abs() < 1e-5 && dot(r, u).abs() < 1e-5);
        assert!(u[2] < 0.0, "cima continua apontando para -z");
    }
}
