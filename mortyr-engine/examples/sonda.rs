//! Diagnostico: poe o jogador num lugar, toca voxels e acompanha moveis.
//! `sonda NIVEL x,y,z TOQUE[,TOQUE] OLHA[,OLHA] [TIQUES]`
#[path = "../tests/common/mod.rs"]
mod common;
use mortyr_engine::game::GameInput;
use mortyr_engine::{Player, PlayerInput};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let list = |s: &str| s.split(',').filter_map(|x| x.parse::<i32>().ok()).collect::<Vec<_>>();
    let mut d = common::open().unwrap();
    let (_, mut g) = d.game(a[1].parse().unwrap(), 1);
    let p = list(&a[2]);
    g.player = Player::new([p[0], p[1], p[2]]);
    let touch: Vec<u32> = list(&a[3]).iter().map(|v| *v as u32).collect();
    let watch = list(&a[4]);
    let ticks: u32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(600);
    for t in 0..ticks {
        if (20..40).contains(&t) || (400..420).contains(&t) {
            g.movers.touch(&touch, &mut [0; 3], true);
        }
        g.objects[0].energy = 100;
        g.step(GameInput { walk: PlayerInput::default(), ..Default::default() }, &common::look(0.0));
        if t % 20 == 0 {
            let ms: Vec<String> = watch.iter().filter_map(|v| g.movers.get(*v as usize)).map(|m| format!("{}:{} s{} c{} {:?}", m.voxel, m.state, m.sub, m.counter, m.center)).collect();
            println!("{t:4} jogador {:?} {}", g.player.pos, ms.join(" | "));
        }
        for e in std::mem::take(&mut g.events) { if !format!("{e:?}").starts_with("Effect") && !format!("{e:?}").starts_with("Sound") { println!("     {e:?}"); } }
    }
    if std::env::var_os("BUSCA").is_some() {
        let mut w = common::Walker::new(g, false);
        let ok = w.run(40, 120000);
        println!("busca: {} saida {:?} tiques {}", ok, w.exit, w.ticks);
    }
}
