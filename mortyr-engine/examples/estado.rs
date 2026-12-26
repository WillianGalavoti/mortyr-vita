//! Lista inimigos, itens, zonas e portas de um nivel: `estado NIVEL [DIFICULDADE]`.

use mortyr_engine::game::{Game, ObjectState, Rules};
use mortyr_engine::CollisionWorld;
use mortyr_formats::{level::load_script, HalArchive, HalDir, IcFile, Level, LevelIndex};
use std::rc::Rc;

fn main() {
    let arg = |i: usize, d: i32| std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let path = std::env::var("MORTYR_MAIN_HAL")
        .unwrap_or_else(|_| "MAIN.HAL".into());
    let mut hal = HalArchive::open(&path).unwrap();
    let index = LevelIndex::load(&mut hal).unwrap();
    let level = Level::load(&mut hal, &index, arg(1, 1)).unwrap();
    let script = Rc::new(load_script(&mut hal, &level.stage).unwrap());
    let e = hal.find_in(HalDir::Data, "IC.STD").cloned().unwrap();
    let ic = IcFile::parse(&hal.read(&e).unwrap());
    let world = CollisionWorld::build(&level, &index.txtab, &index.txmat, 8);
    let g = Game::new(&level, script, world, Rules::new(&ic, arg(2, 1) as usize), None);
    println!("inicio {:?}", level.poz.player_start());
    for (i, o) in g.objects.iter().enumerate().skip(1).filter(|(_, o)| o.state != ObjectState::Empty) {
        let d = &g.script.actors[&o.actor];
        let what = if o.ai.is_some() { "IA".into() } else { format!("{:?}", d.contents()) };
        println!("{i:3} {:?} ator {} {} classe {} {what} pos {:?} ang {}", o.state, o.actor, d.name, o.class, o.pos, o.angle);
    }
    for m in &g.movers.list {
        println!(
            "movel {} estado {} sub {} chave {} centro {:?} meio {:?} {}",
            m.voxel, m.state, m.sub, m.key, m.center, m.half, m.describe()
        );
    }
    for z in &g.zones {
        println!("{z:?}");
    }
    for (i, t) in g.movers.triggers.iter().enumerate() {
        println!("gatilho {i} ativo {} espera {} seguinte {}", t.active, t.waits, t.next);
    }
}
