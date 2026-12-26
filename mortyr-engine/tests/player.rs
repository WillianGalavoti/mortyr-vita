//! Anda sozinho pelos 42 niveis do MAIN.HAL real e confere que o jogador nao
//! atravessa o mapa.

#[allow(dead_code)]
mod common;

use mortyr_engine::player::DEFAULT_MAX_SPEED;
use mortyr_engine::{Camera, CollisionWorld, Player, PlayerInput};
use mortyr_formats::{HalArchive, Level, LevelIndex};
use std::path::PathBuf;

#[test]
fn random_walk_stays_inside_all_levels() {
    let path = std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"));
    if !path.is_file() {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", path.display());
        return;
    }
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    let mut bad = Vec::new();
    for n in 1..=42 {
        let level = Level::load(&mut hal, &index, n).unwrap();
        let world = CollisionWorld::build(&level, &index.txtab, &index.txmat, DEFAULT_MAX_SPEED);
        let start = level.poz.player_start().unwrap();
        let mut seed = 12345u32 + n as u32;
        let mut rand = |m: u32| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 16) % m
        };
        let (mut p, mut look) = (Player::new(start.pos.map(i32::from)), Camera::from_player_start(start.pos, start.angle));
        let (mut far, mut input) = (0, PlayerInput::default());
        for t in 0..20_000 {
            if t % 25 == 0 {
                look.turn(rand(628) as f32 / 100.0 * if rand(3) == 0 { 1.0 } else { 0.1 }, 0.0);
                input = PlayerInput {
                    forward: rand(8) != 0,
                    left: rand(6) == 0,
                    right: rand(6) == 0,
                    crouch: rand(10) == 0,
                    walk: rand(5) == 0,
                    ..Default::default()
                };
            }
            input.jump = rand(40) == 0;
            p.tick(&world, input, &look);
            far = far.max((0..3).map(|k| (p.pos[k] - start.pos[k] as i32).abs()).max().unwrap());
            // O corpo pode encostar na borda; basta que o meio dele esteja em algum voxel.
            if !world.contains([p.pos[0], p.pos[1], p.pos[2] - 32]) {
                bad.push(format!("nivel {n} tique {t}: fora do mapa em {:?} vel {:?}", p.pos, p.vel));
                break;
            }
        }
        eprintln!("nivel {n}: {} voxels, foi ate {far} do inicio, terminou em {:?}, chao {}", level.vox.voxels.len(), p.pos, p.on_ground());
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// No nivel 7 o ceu acaba sem piso alem do muro: da para andar e pular ali.
#[test]
fn edge_of_the_sky_does_not_trap() {
    let Some(mut d) = common::open() else { return };
    let (_, mut g) = d.game(7, 0);
    g.player.pos = [4440, -2184, -700];
    let look = common::look(0.0);
    for _ in 0..40 {
        g.step(Default::default(), &look);
    }
    assert!(g.player.on_ground(), "{:?}", g.player.pos);
    let from = g.player.pos;
    let mut input = mortyr_engine::game::GameInput::default();
    input.walk.forward = true;
    for k in 0..4 {
        g.player.pos = from;
        for _ in 0..20 {
            g.step(input.clone(), &common::look(k as f32 * std::f32::consts::FRAC_PI_2));
        }
        if (0..2).any(|k| (g.player.pos[k] - from[k]).abs() > 40) {
            return;
        }
    }
    panic!("preso em {from:?}");
}
