//! Percorre niveis sozinho ate a saida: `percorre NIVEL...`.
//!
//! Primeiro a busca de uma meta por vez (rapida), por no maximo `ANTES` segundos
//! (60) com e sem as regras de elevador; se nao chegar, a exploracao por estados,
//! por `TEMPO` segundos (600) em `NUCLEOS` (2). `VERBOSO=1` mostra cada passo e
//! `ALCANCE=1` o que ficou longe.

#[path = "../tests/common/mod.rs"]
mod common;

use common::Walker;
use std::time::{Duration, Instant};

fn main() {
    let mut d = common::open().expect("MAIN.HAL");
    let number = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (before, time) = (Duration::from_secs(number("ANTES", 60)), Duration::from_secs(number("TEMPO", 600)));
    let levels: Vec<i32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    for n in levels {
        let start = Instant::now();
        let mut done = None;
        for lifts in [true, false] {
            let mut w = Walker::new(d.game(n, 1).1, false);
            w.lifts = lifts;
            w.until = Some(Instant::now() + before);
            if !before.is_zero() && w.run(80, 120_000) {
                done = Some((w, if lifts { "meta a meta" } else { "meta a meta, sem regra de elevador" }));
                break;
            }
        }
        let (w, ok, how) = match done {
            Some((w, how)) => (w, true, how),
            None => {
                let r = Walker::new(d.game(n, 1).1, false).explore(time, 200_000, number("NUCLEOS", 2) as usize);
                (r.robot, r.done, "por estados")
            }
        };
        for l in &w.log {
            println!("   {l}");
        }
        if !ok && std::env::var_os("ALCANCE").is_some() {
            reach(&w);
        }
        println!(
            "nivel {n}: {} saida {:?} em {} tiques, {how}, {:.0?}",
            if ok { "CHEGOU" } else { "PAROU" },
            w.exit,
            w.ticks,
            start.elapsed()
        );
    }
}

/// O que ficou longe de todos os lugares alcancados.
fn reach(w: &Walker) {
    let far = |q: &[i32; 3], p: [i32; 3]| (0..3).map(|k| ((q[k] - p[k]) as i64).pow(2)).sum::<i64>();
    let near = |p: [i32; 3]| w.places.iter().min_by_key(|q| far(q, p)).copied();
    for z in w.game.zones.iter().filter(|z| matches!(z.kind, 1 | 18)) {
        println!("   saida {:?} mais perto {:?}", z.center, near(z.center));
    }
    for m in w.game.movers.list.iter().filter(|m| m.state > 0) {
        println!("   movel {} estado {} {:?} mais perto {:?}", m.voxel, m.state, m.center, near(m.center));
    }
    for o in w.game.objects.iter().filter(|o| o.class == 4) {
        if w.game.script.actors[&o.actor].contents().is_some_and(|x| (8..=10).contains(&x.0)) {
            println!("   chave {} {:?} {:?} mais perto {:?}", o.actor, o.state, o.pos, near(o.pos));
        }
    }
}
