//! Portas e elevadores dos 42 niveis: tocados, abrem, voltam e terminam no
//! mesmo lugar.

use mortyr_engine::player::DEFAULT_MAX_SPEED;
use mortyr_engine::{Camera, CollisionWorld, MoverEvent, Movers, Player, PlayerInput};
use mortyr_formats::{HalArchive, Level, LevelIndex};
use std::path::PathBuf;

fn open() -> Option<(HalArchive<std::io::BufReader<std::fs::File>>, LevelIndex)> {
    let path = std::env::var_os("MORTYR_MAIN_HAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../MAIN.HAL"));
    if !path.is_file() {
        eprintln!("AVISO: MAIN.HAL nao encontrado em {}; teste pulado", path.display());
        return None;
    }
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    Some((hal, index))
}

#[test]
fn touched_movers_go_and_come_back() {
    let Some((mut hal, index)) = open() else { return };
    for n in 1..=42 {
        let level = Level::load(&mut hal, &index, n).unwrap();
        let mut world = CollisionWorld::build(&level, &index.txtab, &index.txmat, DEFAULT_MAX_SPEED);
        let fresh = Movers::new(&level);
        for i in 0..fresh.list.len() {
            let mut movers = fresh.clone();
            let voxel = fresh.list[i].voxel as u32;
            let (first, faces) = (fresh.list[i].state, fresh.list[i].faces.clone());
            let (mut moved, mut back, mut events) = (false, false, Vec::new());
            for _ in 0..6000 {
                movers.touch(&[voxel], &mut [0; 3], true);
                for t in &mut movers.triggers {
                    t.active = true;
                }
                movers.tick(&mut world, &mut |_| true, &mut events);
                let m = movers.get(voxel as usize).unwrap();
                // Algumas fechaduras tem curso 0: so disparam o gatilho.
                moved |= (m.faces != faces || level.vox.voxels[voxel as usize].unknown[1] == 0) && m.state != first;
                // A porta 74 do nivel 29 volta no estado 58 (sem chave), como no exe.
                if moved && (m.state == first || (first == 74 && m.state == 58)) {
                    assert_eq!(m.faces, faces, "nivel {n} voxel {voxel}: nao voltou ao lugar");
                    back = true;
                    break;
                }
            }
            if first == 82 {
                assert!(events.iter().any(|e| matches!(e, MoverEvent::Note(_))), "nivel {n} voxel {voxel}: papel");
            } else {
                assert!(back, "nivel {n} voxel {voxel} estado {first}: nao voltou");
            }
        }
    }
}

#[test]
fn player_opens_first_door_of_level_1() {
    let Some((mut hal, index)) = open() else { return };
    let level = Level::load(&mut hal, &index, 1).unwrap();
    let mut world = CollisionWorld::build(&level, &index.txtab, &index.txmat, DEFAULT_MAX_SPEED);
    let mut movers = Movers::new(&level);
    let d = movers.get(122).unwrap().clone();
    // Porta em x = -88, de 8 de espessura: comeca 60 unidades a oeste, olhando para +x.
    for (side, yaw) in [(-60, 256u16), (60, 768)] {
        let pos = [d.center[0] + side, d.center[1], d.center[2] + d.half[2]];
        let mut p = Player::new(pos);
        let look = Camera::from_player_start(pos.map(|c| c as i16), yaw);
        for _ in 0..400 {
            p.tick(&world, PlayerInput { forward: true, ..Default::default() }, &look);
            movers.touch_player(&mut p);
            movers.tick(&mut world, &mut |_| false, &mut Vec::new());
        }
        eprintln!("lado {side}: terminou em {:?}, porta estado {}", p.pos, movers.get(122).unwrap().state);
        assert!((p.pos[0] - d.center[0]) * side < 0, "nao passou pela porta: {:?}", p.pos);
    }
}
